//! Pure-Rust Multi-File In-Memory SQL Analytics Engine (powered by bundled SQLite 3 via `rusqlite`).
//!
//! Mounts multiple heterogeneous datasets (CSV, TSV, JSON, JSONL, XLSX, Markdown, SQLite) as
//! named tables in one ephemeral bounded-cache `:memory:` SQLite session, supporting full ANSI SQL:
//! CTEs (`WITH RECURSIVE`), Window Functions (`OVER`, `PARTITION BY`, `LAG`, `LEAD`, `ROW_NUMBER`),
//! `JOIN`, `GROUP BY`, `HAVING`, `JSON1`, and strict read-only query safety guards (zero regex).

use crate::constants::{
    MAX_SQL_RESULT_ROWS, MAX_SQL_STEPS, SQL_FORBIDDEN_KEYWORDS, SQLITE_TEMP_CACHE_KIB,
};
use crate::error::{ZDataError, ZDataResult};
use crate::frame::{DataFrame, Scalar, quote_sqlite_ident, sanitize_table_ident};
use rusqlite::{Connection, types::Value as SqlValue};
use std::sync::atomic::{AtomicI32, Ordering};

/// Validates that `sql` is a strictly read-only single statement (`SELECT`, `WITH`, `VALUES`,
/// or `EXPLAIN`) using a deterministic zero-regex SQL comment/string scanner.
pub fn validate_readonly_sql(sql: &str) -> ZDataResult<()> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Err(ZDataError::invalid_arg(
            "SQL query is empty",
            "Pass a read-only `SELECT` or `WITH ... SELECT` query.",
        ));
    }

    let tokens = scan_sql_top_level_tokens(trimmed);
    let Some(first) = tokens.first() else {
        return Err(ZDataError::invalid_arg(
            "SQL query contains no executable tokens",
            "Pass a read-only `SELECT` or `WITH ... SELECT` query.",
        ));
    };

    if !matches!(
        first.as_str(),
        "SELECT" | "WITH" | "VALUES" | "EXPLAIN"
    ) {
        return Err(ZDataError::sql(format!(
            "only read-only SELECT / WITH / VALUES / EXPLAIN queries are permitted (found leading `{first}`)"
        )));
    }

    // Block multi-statement injections (any non-trailing semicolon outside quotes/comments)
    if has_non_trailing_semicolon(trimmed) {
        return Err(ZDataError::sql(
            "multi-statement SQL (`;`) is not allowed; run one query per call",
        ));
    }

    for tok in &tokens {
        if SQL_FORBIDDEN_KEYWORDS.contains(&tok.as_str()) {
            return Err(ZDataError::sql(format!(
                "forbidden mutating/privileged SQL keyword `{tok}` in read-only query"
            )));
        }
    }
    Ok(())
}

/// Loads `df` into `conn` under `table_name` inside a single fast transaction.
pub fn load_dataframe_into_sqlite(
    conn: &Connection,
    table_name: &str,
    df: &DataFrame,
) -> ZDataResult<String> {
    let clean_name = sanitize_table_ident(table_name);
    let q_table = quote_sqlite_ident(&clean_name);

    if df.columns.is_empty() {
        conn.execute(&format!("CREATE TABLE {q_table} (\"_empty\" TEXT)"), [])
            .map_err(|e| ZDataError::sql(format!("CREATE TABLE failed: {e}")))?;
        return Ok(clean_name);
    }

    let col_defs: Vec<String> = df
        .columns
        .iter()
        .map(|c| format!("{} {}", quote_sqlite_ident(&c.name), c.dtype.sqlite_affinity()))
        .collect();
    let create_sql = format!("CREATE TABLE {q_table} ({})", col_defs.join(", "));
    conn.execute(&create_sql, [])
        .map_err(|e| ZDataError::sql(format!("CREATE TABLE `{clean_name}` failed: {e}")))?;

    let placeholders: Vec<&str> = vec!["?"; df.ncols()];
    let insert_sql = format!(
        "INSERT INTO {q_table} VALUES ({})",
        placeholders.join(", ")
    );

    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|e| ZDataError::sql(format!("BEGIN failed: {e}")))?;
    {
        let mut stmt = conn
            .prepare(&insert_sql)
            .map_err(|e| ZDataError::sql(format!("INSERT prepare failed: {e}")))?;
        let mut row_params: Vec<SqlValue> = Vec::with_capacity(df.ncols());
        for r in 0..df.nrows {
            row_params.clear();
            for col in &df.columns {
                let sv = match &col.values[r] {
                    Scalar::Null => SqlValue::Null,
                    Scalar::Bool(b) => SqlValue::Integer(i64::from(*b)),
                    Scalar::Int(i) => SqlValue::Integer(*i),
                    Scalar::Float(f) if f.is_finite() => SqlValue::Real(*f),
                    Scalar::Float(_) => SqlValue::Null,
                    Scalar::Text(s) => SqlValue::Text(s.clone()),
                };
                row_params.push(sv);
            }
            stmt.execute(rusqlite::params_from_iter(row_params.iter()))
                .map_err(|e| ZDataError::sql(format!("INSERT row {r} failed: {e}")))?;
        }
    }
    conn.execute_batch("COMMIT;")
        .map_err(|e| ZDataError::sql(format!("COMMIT failed: {e}")))?;

    Ok(clean_name)
}

/// Mounts all `(alias, DataFrame)` inputs in an isolated `:memory:` SQLite 3 database, enforces
/// read-only query & step-budget guards, executes `sql`, and returns the typed `DataFrame`.
pub fn execute_sql_on_tables(
    tables: &[(String, DataFrame)],
    sql: &str,
    max_rows: Option<usize>,
) -> ZDataResult<(DataFrame, Vec<String>)> {
    if tables.is_empty() {
        return Err(ZDataError::invalid_arg(
            "at least one input dataset is required for SQL execution",
            "Provide `path` or `tables: { alias: \"path.csv\", ... }`.",
        ));
    }
    validate_readonly_sql(sql)?;

    let conn = Connection::open_in_memory()
        .map_err(|e| ZDataError::sql(format!("in-memory SQLite init failed: {e}")))?;
    let _ = conn.execute_batch(&format!(
        "PRAGMA cache_size = {SQLITE_TEMP_CACHE_KIB}; PRAGMA temp_store = MEMORY; PRAGMA synchronous = OFF;"
    ));

    let mut mounted_names = Vec::with_capacity(tables.len() + 1);
    if tables.len() == 1 {
        let (alias, df) = &tables[0];
        let stem = sanitize_table_ident(alias);
        // Mount single-file inputs directly as real table `"data"` so SQLite `rowid` works
        // natively on `FROM data`, and alias `<stem>` as a zero-RAM TEMP VIEW when distinct.
        load_dataframe_into_sqlite(&conn, "data", df)?;
        if stem != "data" {
            let q_stem = quote_sqlite_ident(&stem);
            let _ = conn.execute(
                &format!("CREATE TEMP VIEW IF NOT EXISTS {q_stem} AS SELECT * FROM \"data\""),
                [],
            );
            mounted_names.push(stem);
        }
        mounted_names.push("data".to_string());
    } else {
        for (alias, df) in tables {
            let mounted = load_dataframe_into_sqlite(&conn, alias, df)?;
            mounted_names.push(mounted);
        }
    }

    // Lock the connection strictly read-only & attach a deterministic step-budget circuit breaker!
    let _ = conn.execute_batch("PRAGMA query_only = ON;");
    let steps = AtomicI32::new(0);
    conn.progress_handler(10_000, Some(move || {
        let cur = steps.fetch_add(10_000, Ordering::Relaxed) + 10_000;
        cur > MAX_SQL_STEPS
    }));

    let cap = max_rows.unwrap_or(MAX_SQL_RESULT_ROWS).min(MAX_SQL_RESULT_ROWS);
    let result = DataFrame::from_sqlite_query(&conn, sql, "query_result", cap)?;
    Ok((result, mounted_names))
}

// ── Zero-Regex SQL Lexical Scanner ───────────────────────────────────────────

fn scan_sql_top_level_tokens(sql: &str) -> Vec<String> {
    let b = sql.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        // Whitespace
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment `-- ... \n`
        if c == b'-' && b.get(i + 1) == Some(&b'-') {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment `/* ... */`
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        // Single-quoted string literal
        if c == b'\'' {
            i += 1;
            while i < b.len() {
                if b[i] == b'\'' {
                    if b.get(i + 1) == Some(&b'\'') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Double-quoted identifier
        if c == b'"' {
            i += 1;
            while i < b.len() {
                if b[i] == b'"' {
                    if b.get(i + 1) == Some(&b'"') {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Identifier / keyword
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(sql[start..i].to_ascii_uppercase());
            continue;
        }
        i += 1;
    }
    out
}

fn has_non_trailing_semicolon(sql: &str) -> bool {
    let b = sql.as_bytes();
    let mut i = 0usize;
    let mut saw_semi = false;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'-' && b.get(i + 1) == Some(&b'-') {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        if saw_semi {
            return true;
        }
        if c == b'\'' || c == b'"' {
            let quote = c;
            i += 1;
            while i < b.len() {
                if b[i] == quote {
                    if b.get(i + 1) == Some(&quote) {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == b';' {
            saw_semi = true;
            i += 1;
            continue;
        }
        i += 1;
    }
    false
}
