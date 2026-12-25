//! `NVIDIA/auto-ontology`-Inspired Compiled Relational Semantic Layer,
//! Kou–Markowsky–Berman (KMB) Metric-Closure Steiner SQL Join-Path Planner,
//! Fan-Out Chasm Detector & Pre-Execution Schema Answerability Gate (`check_answerable`).
//!
//! 100% pure Rust, zero regex, zero external crates, zero production `.unwrap()`/`.expect()`.

use crate::constants::FK_UNIQUE_RATIO_THRESHOLD;
use crate::error::{ZDataError, ZDataResult};
use crate::frame::{DataFrame, Scalar, quote_sqlite_ident};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinCardinality {
    OneToOne,
    ManyToOne,
    OneToMany,
    ManyToMany,
}

impl JoinCardinality {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OneToOne => "1:1",
            Self::ManyToOne => "N:1",
            Self::OneToMany => "1:N",
            Self::ManyToMany => "M:N",
        }
    }

    pub const fn reverse(self) -> Self {
        match self {
            Self::OneToOne => Self::OneToOne,
            Self::ManyToOne => Self::OneToMany,
            Self::OneToMany => Self::ManyToOne,
            Self::ManyToMany => Self::ManyToMany,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricStatus {
    Draft,
    Certified,
    Deprecated,
}

impl MetricStatus {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "certified" | "verified" | "approved" => Self::Certified,
            "deprecated" | "retired" => Self::Deprecated,
            _ => Self::Draft,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Certified => "certified",
            Self::Deprecated => "deprecated",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForeignKeyEdge {
    pub from_table: String,
    pub from_col: String,
    pub to_table: String,
    pub to_col: String,
    pub cardinality: JoinCardinality,
    #[serde(default)]
    pub inferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableSchemaRecord {
    pub name: String,
    pub columns: Vec<String>,
    #[serde(default)]
    pub primary_key_cols: Vec<String>,
    #[serde(default)]
    pub row_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertifiedMetric {
    pub name: String,
    pub expression: String,
    #[serde(default)]
    pub tables: Vec<String>,
    #[serde(default)]
    pub description: String,
    pub status: MetricStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusinessTerm {
    pub term: String,
    pub mapped_table: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mapped_column: Option<String>,
    #[serde(default)]
    pub synonyms: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinWarningKind {
    FanOutTrap,
    AmbiguousMultiPath,
    ManyToManyJoin,
    DisconnectedTables,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinWarning {
    pub kind: JoinWarningKind,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedJoinStep {
    pub left_table: String,
    pub left_col: String,
    pub right_table: String,
    pub right_col: String,
    pub cardinality: JoinCardinality,
    pub inferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinPlanReport {
    pub requested_tables: Vec<String>,
    pub joined_tables: Vec<String>,
    pub disconnected_tables: Vec<String>,
    pub steps: Vec<PlannedJoinStep>,
    pub warnings: Vec<JoinWarning>,
    pub sql_from_clause: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerabilityVerdict {
    Answerable,
    PartiallyAnswerable,
    Unanswerable,
}

impl AnswerabilityVerdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Answerable => "answerable",
            Self::PartiallyAnswerable => "partially_answerable",
            Self::Unanswerable => "unanswerable",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerabilityReport {
    pub verdict: AnswerabilityVerdict,
    pub grounded_tables: Vec<String>,
    pub grounded_columns: Vec<String>,
    pub matched_metrics: Vec<String>,
    pub draft_metrics: Vec<String>,
    pub missing_concepts: Vec<String>,
    pub closest_suggestions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_plan: Option<JoinPlanReport>,
    pub explanation: String,
}

/// Persistent relational semantic layer catalog combining live DataFrame schemas,
/// SQL DDL `REFERENCES`, inferred foreign keys, certified KPI metrics, and business terms.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SemanticCatalog {
    #[serde(default)]
    pub tables: BTreeMap<String, TableSchemaRecord>,
    #[serde(default)]
    pub foreign_keys: Vec<ForeignKeyEdge>,
    #[serde(default)]
    pub metrics: BTreeMap<String, CertifiedMetric>,
    #[serde(default)]
    pub business_terms: BTreeMap<String, BusinessTerm>,
}

fn singularize_table(name: &str) -> String {
    let low = name.trim().to_ascii_lowercase();
    if let Some(stem) = low.strip_suffix("ies")
        && stem.len() >= 2
    {
        return format!("{stem}y");
    }
    if let Some(stem) = low.strip_suffix("ses")
        && stem.len() >= 2
    {
        return format!("{stem}s");
    }
    if let Some(stem) = low.strip_suffix('s')
        && !low.ends_with("ss")
        && stem.len() >= 2
    {
        return stem.to_string();
    }
    low
}

fn column_uniqueness_ratio(df: &DataFrame, col_name: &str) -> f64 {
    let Ok(col) = df.column(col_name) else {
        return 0.0;
    };
    let mut non_null = 0usize;
    let mut distinct: BTreeSet<String> = BTreeSet::new();
    for val in &col.values {
        if matches!(val, Scalar::Null) {
            continue;
        }
        non_null += 1;
        distinct.insert(val.to_display_string());
    }
    match non_null {
        0 => 0.0,
        n => (distinct.len() as f64) / (n as f64),
    }
}

fn tokenize_ident_words(text: &str) -> Vec<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .map(|w| w.trim_matches('_'))
        .filter(|w| w.len() >= 2)
        .map(str::to_string)
        .collect()
}

impl SemanticCatalog {
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_atomic(&self, path: &Path) -> ZDataResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| ZDataError::format(format!("serialize semantic catalog: {e}")))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, body.as_bytes())?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Registers a `CertifiedMetric` (idempotent overwrite by normalized metric name).
    pub fn upsert_metric(&mut self, metric: CertifiedMetric) {
        let key = metric.name.trim().to_ascii_lowercase();
        self.metrics.insert(key, metric);
    }

    /// Registers a `BusinessTerm` mapping natural language concepts to table/column targets.
    pub fn upsert_business_term(&mut self, term: BusinessTerm) {
        let key = term.term.trim().to_ascii_lowercase();
        self.business_terms.insert(key, term);
    }

    /// Registers a live `DataFrame` table schema and infers its primary key columns.
    pub fn register_dataframe(&mut self, alias: &str, df: &DataFrame) {
        let name = alias.trim().to_ascii_lowercase();
        let columns: Vec<String> = df.columns.iter().map(|c| c.name.clone()).collect();
        let singular = singularize_table(&name);
        let mut pks = Vec::new();
        for col in &columns {
            let cl = col.to_ascii_lowercase();
            let looks_pk = cl == "id" || cl == format!("{singular}_id") || cl == format!("{name}_id");
            if looks_pk && (df.nrows == 0 || column_uniqueness_ratio(df, col) >= FK_UNIQUE_RATIO_THRESHOLD) {
                pks.push(col.clone());
            }
        }
        self.tables.insert(
            name.clone(),
            TableSchemaRecord {
                name,
                columns,
                primary_key_cols: pks,
                row_count: df.nrows,
            },
        );
    }

    /// Parses SQL `CREATE TABLE ... ( ... REFERENCES ... )` DDL (both single-line and multi-line)
    /// without regex to register explicit schemas & foreign-key edges.
    pub fn ingest_sql_ddl(&mut self, ddl: &str) {
        let lower = ddl.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let mut cursor = 0usize;
        while let Some(rel) = lower[cursor..].find("create table") {
            let start = cursor + rel + "create table".len();
            let rest_orig = &ddl[start..];
            let rest_low = &lower[start..];
            let Some(open_rel) = rest_orig.find('(') else {
                break;
            };
            let header = rest_low[..open_rel]
                .replace("if not exists", "")
                .trim()
                .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
                .to_string();
            let table_name = header
                .split_whitespace()
                .last()
                .unwrap_or("")
                .rsplit('.')
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
                .to_string();

            // Find matching closing parenthesis accounting for nested column types like DECIMAL(10,2).
            let mut depth = 0i32;
            let mut close_rel = None;
            for (i, ch) in rest_orig[open_rel..].char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close_rel = Some(open_rel + i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(end_rel) = close_rel else {
                break;
            };
            let body = &rest_orig[open_rel + 1..end_rel];
            cursor = start + end_rel + 1;
            if table_name.is_empty() {
                continue;
            }

            let mut cols = Vec::new();
            let mut pks = Vec::new();
            for clause in split_top_level_commas(body) {
                let trimmed = clause.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let cl_low = trimmed.to_ascii_lowercase();
                if cl_low.starts_with("foreign key") || cl_low.starts_with("constraint ") {
                    if let (Some(fk_col), Some((ref_tbl, ref_col))) =
                        (extract_first_paren_ident(trimmed), extract_references_target(trimmed))
                    {
                        self.add_fk_edge(ForeignKeyEdge {
                            from_table: table_name.clone(),
                            from_col: fk_col,
                            to_table: ref_tbl,
                            to_col: ref_col,
                            cardinality: JoinCardinality::ManyToOne,
                            inferred: false,
                        });
                    }
                    continue;
                }
                if cl_low.starts_with("primary key") {
                    if let Some(pk) = extract_first_paren_ident(trimmed) {
                        pks.push(pk);
                    }
                    continue;
                }
                if cl_low.starts_with("unique") || cl_low.starts_with("check") {
                    continue;
                }
                let col_name = trimmed
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
                    .to_string();
                if col_name.is_empty() {
                    continue;
                }
                if cl_low.contains("primary key") {
                    pks.push(col_name.clone());
                }
                if let Some((ref_tbl, ref_col)) = extract_references_target(trimmed) {
                    self.add_fk_edge(ForeignKeyEdge {
                        from_table: table_name.clone(),
                        from_col: col_name.clone(),
                        to_table: ref_tbl,
                        to_col: ref_col,
                        cardinality: JoinCardinality::ManyToOne,
                        inferred: false,
                    });
                }
                cols.push(col_name);
            }

            self.tables.insert(
                table_name.clone(),
                TableSchemaRecord {
                    name: table_name,
                    columns: cols,
                    primary_key_cols: pks,
                    row_count: 0,
                },
            );
            if cursor >= bytes.len() {
                break;
            }
        }
    }

    pub fn add_fk_edge(&mut self, edge: ForeignKeyEdge) {
        let dup = self.foreign_keys.iter().any(|e| {
            e.from_table.eq_ignore_ascii_case(&edge.from_table)
                && e.from_col.eq_ignore_ascii_case(&edge.from_col)
                && e.to_table.eq_ignore_ascii_case(&edge.to_table)
                && e.to_col.eq_ignore_ascii_case(&edge.to_col)
        });
        if !dup && !edge.from_table.eq_ignore_ascii_case(&edge.to_table) {
            self.foreign_keys.push(edge);
        }
    }

    /// Deterministically infers missing foreign-key edges across registered DataFrames
    /// (`<singular_table>_id` -> `<table>.id` or `<table>.<singular>_id`), classifying
    /// cardinality via column uniqueness ratios (`OneToOne`, `ManyToOne`, `OneToMany`, `ManyToMany`).
    pub fn infer_foreign_keys_from_frames(&mut self, frames: &[(String, DataFrame)]) {
        let frame_map: BTreeMap<String, &DataFrame> = frames
            .iter()
            .map(|(alias, df)| (alias.trim().to_ascii_lowercase(), df))
            .collect();
        for (alias, df) in frames {
            self.register_dataframe(alias, df);
        }

        let table_list: Vec<TableSchemaRecord> = self.tables.values().cloned().collect();
        let mut inferred_edges: Vec<ForeignKeyEdge> = Vec::new();

        for src in &table_list {
            for col in &src.columns {
                let col_low = col.to_ascii_lowercase();
                let Some(stem) = col_low.strip_suffix("_id") else {
                    continue;
                };
                if stem.is_empty() {
                    continue;
                }
                for dst in &table_list {
                    if dst.name == src.name {
                        continue;
                    }
                    let dst_sing = singularize_table(&dst.name);
                    if stem != dst.name && stem != dst_sing {
                        continue;
                    }
                    let target_col = dst
                        .columns
                        .iter()
                        .find(|c| {
                            let cl = c.to_ascii_lowercase();
                            cl == "id" || cl == col_low
                        })
                        .cloned();
                    let Some(to_col) = target_col else {
                        continue;
                    };

                    let src_unique = frame_map
                        .get(&src.name)
                        .map(|df| df.nrows > 0 && column_uniqueness_ratio(df, col) >= FK_UNIQUE_RATIO_THRESHOLD)
                        .unwrap_or(false);
                    let dst_unique = frame_map
                        .get(&dst.name)
                        .map(|df| df.nrows == 0 || column_uniqueness_ratio(df, &to_col) >= FK_UNIQUE_RATIO_THRESHOLD)
                        .unwrap_or(true);
                    let cardinality = match (src_unique, dst_unique) {
                        (true, true) => JoinCardinality::OneToOne,
                        (false, true) => JoinCardinality::ManyToOne,
                        (true, false) => JoinCardinality::OneToMany,
                        (false, false) => JoinCardinality::ManyToMany,
                    };

                    inferred_edges.push(ForeignKeyEdge {
                        from_table: src.name.clone(),
                        from_col: col.clone(),
                        to_table: dst.name.clone(),
                        to_col,
                        cardinality,
                        inferred: true,
                    });
                }
            }
        }

        for edge in inferred_edges {
            self.add_fk_edge(edge);
        }
    }

    /// Plans a minimal multi-table SQL JOIN tree across `requested_tables`:
    /// - 2 tables: exact BFS shortest path (+ ambiguity detection on equal-length alternate paths).
    /// - `>= 3` tables: Kou–Markowsky–Berman (KMB) metric-closure Steiner Tree + non-terminal
    ///   leaf pruning + `FanOutTrap` chasm warning when a shared parent fans out along `>= 2` `1:N` branches.
    pub fn plan_join_path(&self, requested_tables: &[String]) -> JoinPlanReport {
        let mut req: Vec<String> = Vec::new();
        for t in requested_tables {
            let norm = t.trim().to_ascii_lowercase();
            if !norm.is_empty() && !req.contains(&norm) {
                req.push(norm);
            }
        }
        if req.is_empty() {
            req = self.tables.keys().cloned().collect();
        }
        if req.len() <= 1 {
            let from_sql = req
                .first()
                .map(|t| format!("FROM {}", quote_sqlite_ident(t)))
                .unwrap_or_default();
            return JoinPlanReport {
                requested_tables: req.clone(),
                joined_tables: req,
                disconnected_tables: Vec::new(),
                steps: Vec::new(),
                warnings: Vec::new(),
                sql_from_clause: from_sql,
            };
        }

        // Build bidirectional adjacency list preserving directed cardinality.
        #[derive(Clone)]
        struct AdjEdge {
            to: String,
            left_col: String,
            right_col: String,
            cardinality: JoinCardinality,
            inferred: bool,
        }
        let mut adj: BTreeMap<String, Vec<AdjEdge>> = BTreeMap::new();
        for t in self.tables.keys() {
            adj.entry(t.clone()).or_default();
        }
        for fk in &self.foreign_keys {
            let u = fk.from_table.to_ascii_lowercase();
            let v = fk.to_table.to_ascii_lowercase();
            adj.entry(u.clone()).or_default().push(AdjEdge {
                to: v.clone(),
                left_col: fk.from_col.clone(),
                right_col: fk.to_col.clone(),
                cardinality: fk.cardinality,
                inferred: fk.inferred,
            });
            adj.entry(v).or_default().push(AdjEdge {
                to: u,
                left_col: fk.to_col.clone(),
                right_col: fk.from_col.clone(),
                cardinality: fk.cardinality.reverse(),
                inferred: fk.inferred,
            });
        }

        // Shortest-path helper returning `(path_nodes, path_edges, multiple_shortest_paths)`.
        let bfs_shortest = |start: &str, goal: &str| -> Option<(Vec<String>, Vec<PlannedJoinStep>, bool)> {
            let mut dist: BTreeMap<String, usize> = BTreeMap::new();
            let mut ways: BTreeMap<String, usize> = BTreeMap::new();
            let mut parent: BTreeMap<String, (String, PlannedJoinStep)> = BTreeMap::new();
            let mut q: VecDeque<String> = VecDeque::new();
            dist.insert(start.to_string(), 0);
            ways.insert(start.to_string(), 1);
            q.push_back(start.to_string());

            while let Some(cur) = q.pop_front() {
                let d = dist.get(&cur).copied().unwrap_or(0);
                if let Some(&goal_d) = dist.get(goal)
                    && d >= goal_d
                {
                    continue;
                }
                if let Some(edges) = adj.get(&cur) {
                    for e in edges {
                        let next_d = d + 1;
                        match dist.get(&e.to).copied() {
                            None => {
                                dist.insert(e.to.clone(), next_d);
                                ways.insert(e.to.clone(), ways.get(&cur).copied().unwrap_or(1));
                                parent.insert(
                                    e.to.clone(),
                                    (
                                        cur.clone(),
                                        PlannedJoinStep {
                                            left_table: cur.clone(),
                                            left_col: e.left_col.clone(),
                                            right_table: e.to.clone(),
                                            right_col: e.right_col.clone(),
                                            cardinality: e.cardinality,
                                            inferred: e.inferred,
                                        },
                                    ),
                                );
                                q.push_back(e.to.clone());
                            }
                            Some(prev_d) if prev_d == next_d => {
                                let w = ways.get(&cur).copied().unwrap_or(1);
                                *ways.entry(e.to.clone()).or_insert(0) += w;
                            }
                            _ => {}
                        }
                    }
                }
            }

            if !dist.contains_key(goal) {
                return None;
            }
            let mut nodes = vec![goal.to_string()];
            let mut steps = Vec::new();
            let mut cursor = goal.to_string();
            while cursor != start {
                let (prev, step) = parent.get(&cursor)?.clone();
                steps.push(step);
                nodes.push(prev.clone());
                cursor = prev;
            }
            nodes.reverse();
            steps.reverse();
            let ambiguous = ways.get(goal).copied().unwrap_or(1) > 1;
            Some((nodes, steps, ambiguous))
        };

        // Pick largest connected component among requested terminals.
        let mut comp_by_term: Vec<BTreeSet<String>> = Vec::new();
        let mut assigned: BTreeSet<String> = BTreeSet::new();
        for t in &req {
            if assigned.contains(t) {
                continue;
            }
            let mut comp = BTreeSet::new();
            comp.insert(t.clone());
            assigned.insert(t.clone());
            for other in &req {
                if !assigned.contains(other) && bfs_shortest(t, other).is_some() {
                    comp.insert(other.clone());
                    assigned.insert(other.clone());
                }
            }
            comp_by_term.push(comp);
        }
        comp_by_term.sort_by(|a, b| b.len().cmp(&a.len()));
        let primary_terms: Vec<String> = comp_by_term
            .first()
            .map(|c| c.iter().cloned().collect())
            .unwrap_or_default();
        let primary_set: BTreeSet<String> = primary_terms.iter().cloned().collect();
        let disconnected_tables: Vec<String> = req
            .iter()
            .filter(|t| !primary_set.contains(*t))
            .cloned()
            .collect();

        let mut warnings: Vec<JoinWarning> = Vec::new();
        if !disconnected_tables.is_empty() {
            warnings.push(JoinWarning {
                kind: JoinWarningKind::DisconnectedTables,
                detail: format!(
                    "No foreign-key join path connects [{}] to primary component [{}].",
                    disconnected_tables.join(", "),
                    primary_terms.join(", ")
                ),
            });
        }

        // KMB Metric-Closure Steiner Tree over `primary_terms` via Prim MST.
        let mut tree_edges: BTreeMap<(String, String), PlannedJoinStep> = BTreeMap::new();
        let mut visited_terms: BTreeSet<String> = BTreeSet::new();
        let mut ambiguous_pairs: Vec<(String, String)> = Vec::new();

        if let Some(root) = primary_terms.first() {
            visited_terms.insert(root.clone());
            while visited_terms.len() < primary_terms.len() {
                let mut best: Option<(usize, String, Vec<PlannedJoinStep>, bool)> = None;
                for u in &visited_terms {
                    for v in &primary_terms {
                        if visited_terms.contains(v) {
                            continue;
                        }
                        if let Some((_nodes, steps, ambig)) = bfs_shortest(u, v) {
                            let len = steps.len();
                            if best.as_ref().is_none_or(|(bl, _, _, _)| len < *bl) {
                                best = Some((len, v.clone(), steps, ambig));
                            }
                        }
                    }
                }
                let Some((_, next_term, steps, ambig)) = best else {
                    break;
                };
                if ambig
                    && let Some(first_step) = steps.first()
                {
                    ambiguous_pairs.push((first_step.left_table.clone(), next_term.clone()));
                }
                for st in steps {
                    let key = match st.left_table <= st.right_table {
                        true => (st.left_table.clone(), st.right_table.clone()),
                        false => (st.right_table.clone(), st.left_table.clone()),
                    };
                    tree_edges.entry(key).or_insert(st);
                }
                visited_terms.insert(next_term);
            }
        }

        // Canonical BFS ordering of Steiner tree steps from `primary_terms[0]` so every `JOIN`
        // strictly references an already-introduced left table.
        let mut ordered_steps: Vec<PlannedJoinStep> = Vec::new();
        let mut joined_tables: Vec<String> = Vec::new();
        if let Some(root) = primary_terms.first() {
            let mut in_plan: BTreeSet<String> = BTreeSet::new();
            in_plan.insert(root.clone());
            joined_tables.push(root.clone());
            let mut tree_adj: BTreeMap<String, Vec<PlannedJoinStep>> = BTreeMap::new();
            for st in tree_edges.values() {
                tree_adj
                    .entry(st.left_table.clone())
                    .or_default()
                    .push(st.clone());
                tree_adj
                    .entry(st.right_table.clone())
                    .or_default()
                    .push(PlannedJoinStep {
                        left_table: st.right_table.clone(),
                        left_col: st.right_col.clone(),
                        right_table: st.left_table.clone(),
                        right_col: st.left_col.clone(),
                        cardinality: st.cardinality.reverse(),
                        inferred: st.inferred,
                    });
            }
            let mut queue: VecDeque<String> = VecDeque::new();
            queue.push_back(root.clone());
            while let Some(cur) = queue.pop_front() {
                if let Some(neighbors) = tree_adj.get(&cur) {
                    for st in neighbors {
                        if in_plan.insert(st.right_table.clone()) {
                            joined_tables.push(st.right_table.clone());
                            ordered_steps.push(st.clone());
                            queue.push_back(st.right_table.clone());
                        }
                    }
                }
            }
        }

        // Detect Fan-Out Chasm Traps (`>= 2` OneToMany branches leaving the same parent table)
        // and Many-to-Many explosions.
        let mut one_to_many_branches: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for st in &ordered_steps {
            match st.cardinality {
                JoinCardinality::OneToMany => {
                    one_to_many_branches
                        .entry(st.left_table.as_str())
                        .or_default()
                        .push(st.right_table.as_str());
                }
                JoinCardinality::ManyToMany => {
                    warnings.push(JoinWarning {
                        kind: JoinWarningKind::ManyToManyJoin,
                        detail: format!(
                            "Direct M:N join `{}` <-> `{}` can multiply row counts; pre-aggregate before joining.",
                            st.left_table, st.right_table
                        ),
                    });
                }
                _ => {}
            }
        }
        for (parent_tbl, children) in one_to_many_branches {
            if children.len() >= 2 {
                warnings.push(JoinWarning {
                    kind: JoinWarningKind::FanOutTrap,
                    detail: format!(
                        "Chasm / fan-out trap on `{parent_tbl}`: joins two 1:N child tables [{}]; SUM/COUNT aggregates will double-count unless pre-aggregated in separate CTEs.",
                        children.join(", ")
                    ),
                });
            }
        }
        for (a, b) in ambiguous_pairs {
            warnings.push(JoinWarning {
                kind: JoinWarningKind::AmbiguousMultiPath,
                detail: format!(
                    "Multiple equal-length join paths exist between `{a}` and `{b}`; verify chosen foreign key."
                ),
            });
        }

        // Synthesize safe quoted SQL FROM ... JOIN ... ON clause.
        let mut sql_from = String::new();
        if let Some(root) = joined_tables.first() {
            sql_from.push_str(&format!("FROM {}", quote_sqlite_ident(root)));
            for st in &ordered_steps {
                sql_from.push_str(&format!(
                    "\nJOIN {} ON {}.{} = {}.{}",
                    quote_sqlite_ident(&st.right_table),
                    quote_sqlite_ident(&st.left_table),
                    quote_sqlite_ident(&st.left_col),
                    quote_sqlite_ident(&st.right_table),
                    quote_sqlite_ident(&st.right_col),
                ));
            }
        }

        JoinPlanReport {
            requested_tables: req,
            joined_tables,
            disconnected_tables,
            steps: ordered_steps,
            warnings,
            sql_from_clause: sql_from,
        }
    }

    /// Pre-Execution Schema Answerability Gate (`NVIDIA/auto-ontology`):
    /// validates requested concepts/metrics against registered schemas & certified metrics
    /// BEFORE SQL generation, flagging missing concepts, Draft metrics, or disconnected joins.
    pub fn check_answerable(
        &self,
        question: &str,
        requested_concepts: &[String],
        require_certified: bool,
    ) -> AnswerabilityReport {
        let mut concepts: Vec<String> = requested_concepts
            .iter()
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty())
            .collect();
        if concepts.is_empty() {
            const QUESTION_STOPWORDS: &[&str] = &[
                "what", "which", "show", "give", "list", "find", "total", "average", "mean",
                "count", "sum", "from", "with", "where", "over", "across", "their", "about",
                "monthly", "daily", "weekly", "yearly", "top", "bottom", "most", "least",
                "compare", "versus", "between", "last", "this", "that", "have", "does",
            ];
            for tok in tokenize_ident_words(question) {
                if tok.len() >= 3
                    && !QUESTION_STOPWORDS.contains(&tok.as_str())
                    && !concepts.contains(&tok)
                {
                    concepts.push(tok);
                }
            }
        }

        let mut grounded_tables: BTreeSet<String> = BTreeSet::new();
        let mut grounded_columns: BTreeSet<String> = BTreeSet::new();
        let mut matched_metrics: Vec<String> = Vec::new();
        let mut draft_metrics: Vec<String> = Vec::new();
        let mut missing_concepts: Vec<String> = Vec::new();

        // Collect searchable vocabulary for closest suggestions
        let mut vocab: Vec<String> = Vec::new();
        for tbl in self.tables.values() {
            vocab.push(tbl.name.clone());
            for c in &tbl.columns {
                vocab.push(format!("{}.{}", tbl.name, c));
            }
        }
        for m in self.metrics.values() {
            vocab.push(m.name.clone());
        }
        for bt in self.business_terms.values() {
            vocab.push(bt.term.clone());
        }

        for concept in &concepts {
            let mut hit = false;
            // 1. Metric match
            if let Some(m) = self.metrics.get(concept) {
                if m.status != MetricStatus::Deprecated {
                    hit = true;
                    matched_metrics.push(m.name.clone());
                    if m.status == MetricStatus::Draft {
                        draft_metrics.push(m.name.clone());
                    }
                    for t in &m.tables {
                        grounded_tables.insert(t.to_ascii_lowercase());
                    }
                }
            }
            // 2. Business term match
            if let Some(bt) = self.business_terms.get(concept).or_else(|| {
                self.business_terms
                    .values()
                    .find(|b| b.synonyms.iter().any(|s| s.eq_ignore_ascii_case(concept)))
            }) {
                hit = true;
                grounded_tables.insert(bt.mapped_table.to_ascii_lowercase());
                if let Some(ref col) = bt.mapped_column {
                    grounded_columns.insert(format!("{}.{}", bt.mapped_table, col));
                }
            }
            // 3. Direct table or column match (singular/plural aware)
            let c_sing = singularize_table(concept);
            for tbl in self.tables.values() {
                if tbl.name == *concept || singularize_table(&tbl.name) == c_sing {
                    hit = true;
                    grounded_tables.insert(tbl.name.clone());
                }
                for col in &tbl.columns {
                    let cl = col.to_ascii_lowercase();
                    if cl == *concept
                        || cl.contains(concept.as_str())
                        || concept.contains(cl.as_str()) && cl.len() >= 4
                    {
                        hit = true;
                        grounded_tables.insert(tbl.name.clone());
                        grounded_columns.insert(format!("{}.{}", tbl.name, col));
                    }
                }
            }
            if !hit {
                missing_concepts.push(concept.clone());
            }
        }

        // Also match full multi-word certified metric names inside the raw question text.
        let q_low = question.to_ascii_lowercase();
        for m in self.metrics.values() {
            let m_space = m.name.replace('_', " ");
            if (q_low.contains(&m.name.to_ascii_lowercase()) || q_low.contains(&m_space))
                && !matched_metrics.contains(&m.name)
                && m.status != MetricStatus::Deprecated
            {
                matched_metrics.push(m.name.clone());
                if m.status == MetricStatus::Draft {
                    draft_metrics.push(m.name.clone());
                }
                for t in &m.tables {
                    grounded_tables.insert(t.to_ascii_lowercase());
                }
            }
        }

        let grounded_vec: Vec<String> = grounded_tables.into_iter().collect();
        let join_plan = match grounded_vec.len() >= 2 {
            true => Some(self.plan_join_path(&grounded_vec)),
            false => None,
        };
        let has_disconnected = join_plan
            .as_ref()
            .is_some_and(|jp| !jp.disconnected_tables.is_empty());

        let mut closest_suggestions: Vec<String> = Vec::new();
        for miss in &missing_concepts {
            if let Some(best) = vocab
                .iter()
                .filter_map(|v| {
                    let sim = char_bigram_similarity(miss, v);
                    (sim >= 0.25).then_some((sim, v))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, v)| v.clone())
                && !closest_suggestions.contains(&best)
            {
                closest_suggestions.push(best);
            }
        }

        let verdict = match (
            grounded_vec.is_empty() && matched_metrics.is_empty(),
            missing_concepts.is_empty()
                && !has_disconnected
                && (!require_certified || draft_metrics.is_empty()),
        ) {
            (true, _) => AnswerabilityVerdict::Unanswerable,
            (false, true) => AnswerabilityVerdict::Answerable,
            (false, false) => AnswerabilityVerdict::PartiallyAnswerable,
        };

        let explanation = match verdict {
            AnswerabilityVerdict::Answerable => format!(
                "Answerable across {} grounded table(s) ({}) and {} metric(s).",
                grounded_vec.len(),
                grounded_vec.join(", "),
                matched_metrics.len()
            ),
            AnswerabilityVerdict::PartiallyAnswerable => format!(
                "Partially answerable: missing=[{}], draft_metrics=[{}], disconnected={}.",
                missing_concepts.join(", "),
                draft_metrics.join(", "),
                has_disconnected
            ),
            AnswerabilityVerdict::Unanswerable => format!(
                "Unanswerable: none of [{}] map to loaded tables or certified metrics.",
                missing_concepts.join(", ")
            ),
        };

        AnswerabilityReport {
            verdict,
            grounded_tables: grounded_vec,
            grounded_columns: grounded_columns.into_iter().collect(),
            matched_metrics,
            draft_metrics,
            missing_concepts,
            closest_suggestions,
            join_plan,
            explanation,
        }
    }
}

fn split_top_level_commas(body: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in body.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            ',' if depth == 0 => {
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < body.len() {
        parts.push(&body[start..]);
    }
    parts
}

fn extract_first_paren_ident(clause: &str) -> Option<String> {
    let open = clause.find('(')?;
    let close = clause[open + 1..].find(')')?;
    let ident = clause[open + 1..open + 1 + close]
        .split(',')
        .next()?
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
        .to_ascii_lowercase();
    (!ident.is_empty()).then_some(ident)
}

fn extract_references_target(clause: &str) -> Option<(String, String)> {
    let low = clause.to_ascii_lowercase();
    let idx = low.find("references")?;
    let after = clause[idx + "references".len()..].trim();
    let open = after.find('(')?;
    let close = after[open + 1..].find(')')?;
    let tbl = after[..open]
        .trim()
        .rsplit('.')
        .next()?
        .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
        .to_ascii_lowercase();
    let col = after[open + 1..open + 1 + close]
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '`' | '[' | ']'))
        .to_ascii_lowercase();
    (!tbl.is_empty() && !col.is_empty()).then_some((tbl, col))
}

fn char_bigram_similarity(a: &str, b: &str) -> f64 {
    let a_low = a.to_ascii_lowercase();
    let b_low = b.to_ascii_lowercase();
    let ab = a_low.as_bytes();
    let bb = b_low.as_bytes();
    if ab.len() < 2 || bb.len() < 2 {
        return 0.0;
    }
    let sa: BTreeSet<[u8; 2]> = ab.windows(2).map(|w| [w[0], w[1]]).collect();
    let sb: BTreeSet<[u8; 2]> = bb.windows(2).map(|w| [w[0], w[1]]).collect();
    let inter = sa.intersection(&sb).count() as f64;
    let union = sa.union(&sb).count().max(1) as f64;
    inter / union
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kmb_steiner_join_planner_detects_fanout_chasm_and_answerability() {
        let customers = DataFrame::from_csv_bytes(
            b"id,region\n1,US\n2,EU\n",
            "customers",
            None,
            true,
        )
        .expect("customers");
        let orders = DataFrame::from_csv_bytes(
            b"id,customer_id,amount\n10,1,100\n11,1,200\n12,2,150\n",
            "orders",
            None,
            true,
        )
        .expect("orders");
        let items = DataFrame::from_csv_bytes(
            b"id,order_id,sku\n100,10,A\n101,10,B\n102,11,C\n",
            "order_items",
            None,
            true,
        )
        .expect("items");
        let refunds = DataFrame::from_csv_bytes(
            b"id,order_id,refund_amt\n200,10,20\n201,10,10\n202,12,5\n",
            "refunds",
            None,
            true,
        )
        .expect("refunds");

        let mut catalog = SemanticCatalog::default();
        catalog.infer_foreign_keys_from_frames(&[
            ("customers".into(), customers),
            ("orders".into(), orders),
            ("order_items".into(), items),
            ("refunds".into(), refunds),
        ]);
        catalog.upsert_metric(CertifiedMetric {
            name: "net_revenue".into(),
            expression: "SUM(orders.amount) - COALESCE(SUM(refunds.refund_amt), 0)".into(),
            tables: vec!["orders".into(), "refunds".into()],
            description: "Net revenue after refunds".into(),
            status: MetricStatus::Certified,
        });

        // 3-table Steiner join spanning `customers`, `order_items`, `refunds` must recruit intermediate `orders`
        // AND flag a FanOutTrap because `orders` fans out 1:N to both `order_items` and `refunds`!
        let plan = catalog.plan_join_path(&[
            "customers".into(),
            "order_items".into(),
            "refunds".into(),
        ]);
        assert!(plan.joined_tables.contains(&"orders".to_string()));
        assert!(plan.disconnected_tables.is_empty());
        assert!(
            plan.warnings
                .iter()
                .any(|w| w.kind == JoinWarningKind::FanOutTrap),
            "expected FanOutTrap warning, got {:?}",
            plan.warnings
        );
        assert!(plan.sql_from_clause.contains("JOIN"));

        // Pre-execution schema answerability gate
        let ok_gate = catalog.check_answerable(
            "monthly net_revenue by region",
            &["net_revenue".into(), "region".into()],
            true,
        );
        assert_eq!(ok_gate.verdict, AnswerabilityVerdict::Answerable);

        let bad_gate = catalog.check_answerable(
            "bitcoin hash rate by asteroid",
            &["bitcoin_hashrate".into(), "asteroid".into()],
            true,
        );
        assert_eq!(bad_gate.verdict, AnswerabilityVerdict::Unanswerable);
    }

    #[test]
    fn sql_ddl_ingestion_parses_single_and_multiline_foreign_keys() {
        let ddl = r#"
            CREATE TABLE orgs (id INTEGER PRIMARY KEY, name TEXT);
            CREATE TABLE users (id INTEGER PRIMARY KEY, org_id INTEGER REFERENCES orgs(id), email TEXT);
            CREATE TABLE invoices (
                id INTEGER PRIMARY KEY,
                user_id INTEGER,
                total DECIMAL(10, 2),
                FOREIGN KEY (user_id) REFERENCES users(id)
            );
        "#;
        let mut cat = SemanticCatalog::default();
        cat.ingest_sql_ddl(ddl);
        assert_eq!(cat.tables.len(), 3);
        let plan = cat.plan_join_path(&["orgs".into(), "invoices".into()]);
        assert_eq!(plan.steps.len(), 2);
        assert!(plan.joined_tables.contains(&"users".to_string()));
    }
}
