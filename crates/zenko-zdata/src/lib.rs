//! Zenko ZData — 100% Pure-Rust Local Data Science, Multi-File SQL Analytics,
//! Statistical Profiling, Deterministic PII Redaction & Declarative ETL Engine.
//!
//! Zero external Python/Node runtimes, zero regex, zero production `.unwrap()`/`.expect()`/`panic!`.

pub mod constants;
pub mod error;
pub mod frame;
pub mod pii;
pub mod profile;
pub mod sql;
pub mod transform;

pub use constants::{
    DEFAULT_HISTOGRAM_BINS, DEFAULT_PREVIEW_ROWS, DEFAULT_TOP_K_VALUES, DataFormat,
    MAX_DATA_COLS, MAX_DATA_FILE_BYTES, MAX_DATA_ROWS, MAX_PREVIEW_ROWS, MAX_SQL_RESULT_ROWS,
    MAX_SQL_STEPS, SUPPORTED_DATA_FORMATS,
};
pub use error::{ZDataError, ZDataResult};
pub use frame::{Column, DataFrame, DataType, Scalar, quote_sqlite_ident, sanitize_table_ident};
pub use pii::{
    ColumnPiiFinding, PiiKind, PiiRedactReceipt, PiiScanReport, RedactMode, classify_pii_cell,
    luhn_valid, mask_pii_value, redact_dataframe_pii, scan_dataframe_pii,
};
pub use profile::{
    ColumnProfile, DatasetProfile, HistogramBin, NumericSummary, ValueFrequency,
    profile_dataframe, quantile_sorted,
};
pub use sql::{execute_sql_on_tables, load_dataframe_into_sqlite, validate_readonly_sql};
pub use transform::{
    CellDiffEntry, DatasetDiffReport, DeriveOp, FillStrategy, FilterOperator, PivotAggOp,
    TransformOp, TransformReceipt, apply_transforms, diff_datasets,
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn csv_rfc4180_auto_delimiter_bom_and_types() {
        // Semicolon CSV with UTF-8 BOM, quoted semicolons, escaped quotes, nulls, and dates
        let raw = "\u{FEFF}id;name;amount;active;joined\r\n1;\"Acme; \"\"Core\"\"\";$1,250.50;true;2026-01-15\r\n2;Beta;N/A;false;2026-02-20\r\n3;Gamma;500;yes;2026-03-01\r\n";
        let df = DataFrame::from_csv_bytes(raw.as_bytes(), "sales", None, true).unwrap();
        assert_eq!(df.nrows, 3);
        assert_eq!(df.ncols(), 5);
        assert_eq!(df.column("id").unwrap().dtype, DataType::Int);
        assert_eq!(df.column("amount").unwrap().dtype, DataType::Float);
        assert_eq!(df.column("active").unwrap().dtype, DataType::Bool);
        assert_eq!(df.column("joined").unwrap().dtype, DataType::Date);
        assert_eq!(
            df.column("name").unwrap().values[0],
            Scalar::Text("Acme; \"Core\"".to_string())
        );
        assert_eq!(df.column("amount").unwrap().values[0], Scalar::Float(1250.5));
        assert_eq!(df.column("amount").unwrap().values[1], Scalar::Null);
        assert_eq!(df.column("active").unwrap().values[2], Scalar::Bool(true));

        // Round-trip CSV export/import
        let csv_out = df.to_csv_string(b',');
        let df2 = DataFrame::from_csv_bytes(csv_out.as_bytes(), "sales2", None, true).unwrap();
        assert_eq!(df2.nrows, 3);
        assert_eq!(
            df2.column("name").unwrap().values[0],
            Scalar::Text("Acme; \"Core\"".to_string())
        );
    }

    #[test]
    fn json_wrapper_dot_flatten_and_ndjson_roundtrip() {
        let payload = r#"{
            "data": [
                {"id": 1, "user": {"name": "Alice", "tier": "pro"}, "spend": 120.5},
                {"id": 2, "user": {"name": "Bob", "tier": "free"}, "spend": 0}
            ]
        }"#;
        let df = DataFrame::from_json_bytes(payload.as_bytes(), "users").unwrap();
        assert_eq!(df.nrows, 2);
        assert!(df.column("user.name").is_ok());
        assert_eq!(df.column("spend").unwrap().dtype, DataType::Float);

        let jsonl = df.to_jsonl_string().unwrap();
        let df2 = DataFrame::from_json_bytes(jsonl.as_bytes(), "users_jl").unwrap();
        assert_eq!(df2.nrows, 2);
        assert_eq!(
            df2.column("user.name").unwrap().values[1],
            Scalar::Text("Bob".to_string())
        );
    }

    #[test]
    fn xlsx_markdown_and_sqlite_roundtrips() {
        let csv = "sku,region,revenue\nA1,US,100.5\nB2,EU,250\nC3,APAC,175.25\n";
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "orders", None, true).unwrap();

        // XLSX via zenko-zcraft
        let xlsx = df.to_xlsx_bytes(Some("Orders"), None).unwrap();
        let df_xlsx = DataFrame::from_xlsx_bytes(&xlsx, "orders_x", None).unwrap();
        assert_eq!(df_xlsx.nrows, 3);
        assert_eq!(df_xlsx.column("revenue").unwrap().values[0].as_f64(), Some(100.5));

        // Markdown pipe table
        let md = df.to_markdown_table(10);
        let df_md = DataFrame::from_markdown_bytes(md.as_bytes(), "orders_md").unwrap();
        assert_eq!(df_md.nrows, 3);
        assert_eq!(df_md.column("sku").unwrap().values[2], Scalar::Text("C3".into()));

        // SQLite file round-trip
        let sqlite_bytes = df.to_sqlite_bytes().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "zenko_zdata_test_rt_{}.sqlite",
            std::process::id()
        ));
        std::fs::write(&tmp, &sqlite_bytes).unwrap();
        let tables = DataFrame::list_sqlite_tables(&tmp).unwrap();
        assert_eq!(tables, vec!["orders".to_string()]);
        let df_sql = DataFrame::from_sqlite_file(&tmp, Some("orders"), 100).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(df_sql.nrows, 3);
        assert_eq!(df_sql.column("revenue").unwrap().values[1].as_f64(), Some(250.0));
    }

    #[test]
    fn profile_welford_quantiles_duplicates_and_warnings() {
        let csv = "id,score,const_col,email\n\
                   1,10,same,alice@example.com\n\
                   2,20,same,bob@example.org\n\
                   3,30,same,carol@corp.io\n\
                   4,40,same,dave@acme.dev\n\
                   5,100,same,eve@zenko.ai\n\
                   5,100,same,eve@zenko.ai\n";
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "scores", None, true).unwrap();
        let prof = profile_dataframe(&df);
        assert_eq!(prof.rows, 6);
        assert_eq!(prof.duplicate_rows, 1);
        assert!(prof.warnings.iter().any(|w| w.contains("duplicate")));
        assert!(prof.warnings.iter().any(|w| w.contains("constant")));
        assert!(prof.warnings.iter().any(|w| w.contains("PII")));

        let score_col = prof.columns.iter().find(|c| c.name == "score").unwrap();
        let num = score_col.numeric.as_ref().unwrap();
        assert!((num.min - 10.0).abs() < 1e-9);
        assert!((num.max - 100.0).abs() < 1e-9);
        assert!((num.mean - 50.0).abs() < 1e-9);
        assert!((num.median - 35.0).abs() < 1e-9);
        assert_eq!(num.histogram.len(), DEFAULT_HISTOGRAM_BINS);
    }

    #[test]
    fn pii_scanner_and_redactor_luhn_and_modes() {
        // 4532-0151-1283-0366 is a valid Luhn test Visa; 4532-0151-1283-0367 fails Luhn
        assert!(luhn_valid(b"4532015112830366"));
        assert!(!luhn_valid(b"4532015112830367"));

        let csv = "email,card,bad_card,ssn,phone,ip,secret\n\
                   alice@example.com,4532-0151-1283-0366,4532-0151-1283-0367,123-45-6789,+1 (415) 555-0192,192.168.1.42,sk_live_abcdefgh12345678\n";
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "pii_test", None, true).unwrap();
        let report = scan_dataframe_pii(&df);
        assert_eq!(report.total_findings, 6);
        assert!(!report.affected_columns.iter().any(|c| c.column == "bad_card"));

        // Mask mode
        let mut masked = df.clone();
        let rec_mask = redact_dataframe_pii(&mut masked, RedactMode::Mask, None, None);
        assert_eq!(rec_mask.cells_redacted, 6);
        assert!(masked.column("email").unwrap().values[0].to_display_string().contains("***@example.com"));
        assert!(masked.column("card").unwrap().values[0].to_display_string().ends_with("0366"));

        // Hash mode
        let mut hashed = df.clone();
        let rec_hash = redact_dataframe_pii(&mut hashed, RedactMode::Hash, Some(&["email".into()]), None);
        assert_eq!(rec_hash.cells_redacted, 1);
        let hashed_email = hashed.column("email").unwrap().values[0].to_display_string();
        assert!(hashed_email.starts_with("email_") && hashed_email.len() == 18);

        // Redact placeholder mode
        let mut redacted = df.clone();
        let _ = redact_dataframe_pii(&mut redacted, RedactMode::Redact, Some(&["ssn".into()]), None);
        assert_eq!(
            redacted.column("ssn").unwrap().values[0],
            Scalar::Text("[REDACTED_SSN]".into())
        );

        // Drop column mode
        let mut dropped = df.clone();
        let rec_drop = redact_dataframe_pii(&mut dropped, RedactMode::DropColumn, Some(&["secret".into()]), None);
        assert_eq!(rec_drop.columns_dropped, vec!["secret".to_string()]);
        assert!(dropped.column("secret").is_err());
    }

    #[test]
    fn multi_table_sql_join_cte_window_and_injection_guards() {
        let orders = DataFrame::from_csv_bytes(
            b"order_id,cust_id,amount\n101,1,120\n102,1,80\n103,2,300\n",
            "orders",
            None,
            true,
        )
        .unwrap();
        let customers = DataFrame::from_json_bytes(
            br#"[{"id":1,"region":"US"},{"id":2,"region":"EU"}]"#,
            "customers",
        )
        .unwrap();

        let sql = "
            WITH totals AS (
                SELECT c.region, SUM(o.amount) AS total_rev
                FROM orders o
                JOIN customers c ON o.cust_id = c.id
                GROUP BY c.region
            )
            SELECT region, total_rev,
                   ROW_NUMBER() OVER (ORDER BY total_rev DESC) AS rk
            FROM totals
            ORDER BY rk ASC
        ";
        let (res, mounted) = execute_sql_on_tables(
            &[("orders".into(), orders.clone()), ("customers".into(), customers.clone())],
            sql,
            Some(50),
        )
        .unwrap();
        assert_eq!(mounted, vec!["orders".to_string(), "customers".to_string()]);
        assert_eq!(res.nrows, 2);
        assert_eq!(res.column("region").unwrap().values[0], Scalar::Text("EU".into()));
        assert_eq!(res.column("total_rev").unwrap().values[0].as_f64(), Some(300.0));
        assert_eq!(res.column("rk").unwrap().values[0].as_i64(), Some(1));

        // Single-table ergonomic `FROM data` view alias (zero row duplication)
        let (single_res, _) = execute_sql_on_tables(
            &[("orders".into(), orders)],
            "SELECT COUNT(*) AS cnt, SUM(amount) AS total FROM data",
            Some(10),
        )
        .unwrap();
        assert_eq!(single_res.column("cnt").unwrap().values[0].as_i64(), Some(3));
        assert_eq!(single_res.column("total").unwrap().values[0].as_f64(), Some(500.0));

        // Strict read-only SQL guards (zero-regex lexical scanner)
        assert!(validate_readonly_sql("DROP TABLE orders").is_err());
        assert!(validate_readonly_sql("SELECT 1; DELETE FROM orders").is_err());
        assert!(validate_readonly_sql("/* sneaky */ ATTACH DATABASE 'x.db' AS x").is_err());
        assert!(validate_readonly_sql("PRAGMA table_info(orders)").is_err());
        assert!(validate_readonly_sql("SELECT 'DROP TABLE ok_in_string' AS msg;").is_ok());
    }

    #[test]
    fn transform_pipeline_and_dataset_diff() {
        let csv = "id,region,date,rev,cost\n\
                   1,US,2026-01-10,100,40\n\
                   2,US,2026-02-12,,50\n\
                   2,US,2026-02-12,,50\n\
                   3,EU,2026-03-05,200,80\n";
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "fin", None, true).unwrap();

        let ops = vec![
            TransformOp::Dedup {
                subset: Some(vec!["id".into()]),
                keep_last: false,
            },
            TransformOp::FillNull {
                column: "rev".into(),
                strategy: FillStrategy::Median,
                value: None,
            },
            TransformOp::Derive {
                name: "profit".into(),
                kind: DeriveOp::Sub,
                column: "rev".into(),
                other_column: Some("cost".into()),
                constant: None,
                decimals: None,
            },
            TransformOp::Derive {
                name: "month".into(),
                kind: DeriveOp::Month,
                column: "date".into(),
                other_column: None,
                constant: None,
                decimals: None,
            },
            TransformOp::Sort {
                by: vec!["profit".into()],
                descending: true,
            },
        ];

        let (cleaned, rec) = apply_transforms(&df, &ops).unwrap();
        assert_eq!(rec.rows_before, 4);
        assert_eq!(rec.rows_after, 3);
        assert_eq!(cleaned.column("profit").unwrap().values[0].as_f64(), Some(120.0));
        assert_eq!(cleaned.column("rev").unwrap().values[1].as_f64(), Some(150.0));
        assert_eq!(
            cleaned.column("month").unwrap().values[0],
            Scalar::Int(3)
        );

        // Pivot test
        let (pivoted, _) = apply_transforms(
            &cleaned,
            &[TransformOp::Pivot {
                index: "region".into(),
                columns: "month".into(),
                values: "profit".into(),
                agg: PivotAggOp::Sum,
            }],
        )
        .unwrap();
        assert_eq!(pivoted.nrows, 2);

        // Rename + Filter test
        let mut rename_map = BTreeMap::new();
        rename_map.insert("rev".to_string(), "revenue".to_string());
        let (filtered, _) = apply_transforms(
            &cleaned,
            &[
                TransformOp::Rename { mapping: rename_map },
                TransformOp::Filter {
                    column: "revenue".into(),
                    operator: FilterOperator::Gte,
                    value: Some(json!(150)),
                },
            ],
        )
        .unwrap();
        assert_eq!(filtered.nrows, 2);

        // Diff test (key-based)
        let before = DataFrame::from_csv_bytes(b"id,val\n1,10\n2,20\n3,30\n", "a", None, true).unwrap();
        let after = DataFrame::from_csv_bytes(b"id,val,extra\n1,10,x\n2,25,y\n4,40,z\n", "b", None, true).unwrap();
        let diff = diff_datasets(&before, &after, Some("id"), 10).unwrap();
        assert_eq!(diff.added_columns, vec!["extra".to_string()]);
        assert_eq!(diff.added_rows, 1);
        assert_eq!(diff.removed_rows, 1);
        assert_eq!(diff.modified_rows, 1);
        assert_eq!(diff.sample_changes.len(), 1);
        assert_eq!(diff.sample_changes[0].numeric_delta, Some(5.0));
    }
}
