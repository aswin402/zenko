//! Deferred `zdata` Tool — 100% Pure-Rust Local Data Science, Multi-File SQL Analytics,
//! Statistical Profiling, Deterministic PII Redaction & Declarative ETL Engine.
//!
//! Zero Python, zero Node.js, zero pandas, zero regex, zero production `.unwrap()`/`.expect()`.

use crate::jail::{
    format_display_rel_path, resolve_readable_path_for_session, resolve_workspace_or_hub_path,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    HUB_SUBDIR_ZDATA, Result, RiskLevel, TOOL_ZDATA, Tool, ToolConcurrency, ToolContext,
    ToolExposure, ToolOutput, ToolSet, ToolSpec, ZCRAFT_VISION_MAX_IMAGE_BYTES, ZDATA_ACTIONS,
    ZDATA_SEMANTIC_CATALOG_FILE, ZDataAction, ZenkoError, is_zdata_args_mutating,
};
use zenko_zcraft::constants::DOCUMENT_THEMES;
use zenko_zdata::{
    AbTestMethod, AnomalyMethod, BiReportFormat, BiReportSpec, BusinessTerm, CertifiedMetric,
    Column, CorrelationMethod, DEFAULT_PREVIEW_ROWS, DataFormat, DataFrame, DataType,
    ForecastModelKind, MAX_PREVIEW_ROWS, MAX_SQL_RESULT_ROWS, MetricStatus, PiiKind, PivotAggOp,
    RedactMode, Scalar, SemanticCatalog, TransformOp, VisualizeChartType, VisualizeOutputFormat,
    VisualizeSpec, ZDataError, ab_test_dataframe, ab_test_proportions, analyze_cohort_retention,
    analyze_funnel, apply_transforms, build_bi_report, compute_correlation_matrix,
    detect_anomalies, diff_datasets, execute_sql_on_tables, forecast_series, kmeans_cluster,
    ols_regress, profile_dataframe, redact_dataframe_pii, sanitize_table_ident, scan_dataframe_pii,
    visualize_dataframe,
};

pub struct ZDataTool;

impl ZDataTool {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ZDataTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for ZDataTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_zdata_args_mutating(args) {
            true => ToolConcurrency::Global,
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        let themes: Vec<&str> = DOCUMENT_THEMES.iter().map(|t| t.id).collect();
        let props: serde_json::Map<String, Value> = [
            ("action", json!({
                "type": "string",
                "enum": ZDATA_ACTIONS,
                "description": "Data action: `profile`, `preview`, `query_sql`, `transform`, `scan_pii`, `redact_pii`, `diff_datasets`, `convert`, `list_tables`, `correlate`, `detect_anomalies`, `regress`, `ab_test`, `forecast`, `cluster`, `cohort_funnel`, `visualize`, `build_report`, `plan_joins` (Steiner SQL join-path planner + Fan-Out trap detector), `check_answerable` (pre-execution schema answerability gate), or `certify_metric` (register certified KPI metric / business term / DDL)."
            })),
            ("path", json!({
                "type": "string",
                "description": "Input dataset file path (`.csv`, `.tsv`, `.json`, `.jsonl`/`.ndjson`, `.xlsx`, `.md`, `.sqlite`/`.db`; supports workspace paths, `hub:`, and `artifact:`)."
            })),
            ("sheet", json!({
                "type": "string",
                "description": "Optional worksheet name (for `.xlsx`) or table/view name (for `.sqlite`/`.db`)."
            })),
            ("table", json!({
                "type": "string",
                "description": "Alias for `sheet`: optional SQLite table name or XLSX worksheet name."
            })),
            ("csv", json!({
                "type": "string",
                "description": "Optional inline CSV/TSV text when `path` is omitted."
            })),
            ("json_data", json!({
                "description": "Optional inline JSON array/object payload when `path` is omitted."
            })),
            ("markdown", json!({
                "type": "string",
                "description": "Optional inline Markdown pipe-table text when `path` is omitted."
            })),
            ("tables", json!({
                "description": "For `query_sql` multi-file joins: object map `{ table_alias: \"path/to/file.csv\" }` (or `{ alias: { path, sheet|table } }`) OR array `[{ alias, path, sheet|table }]`. Supports heterogeneous joins across CSV, JSON, XLSX, Markdown, and SQLite."
            })),
            ("sql", json!({
                "type": "string",
                "description": "Read-only ANSI SQLite 3 query (`SELECT`, `WITH ... SELECT`, Window Functions, `JOIN`, `GROUP BY`, `HAVING`) for `query_sql`. Single-file `path` is accessible under both its filename stem and `data`."
            })),
            ("ops", json!({
                "type": "array",
                "items": { "type": "object" },
                "description": "Ordered declarative ETL operations for `transform`: `select`, `drop`, `rename`, `cast`, `fill_null` (`value|mean|median|mode|ffill|bfill`), `drop_nulls`, `dedup`, `filter` (`eq|ne|gt|gte|lt|lte|contains|starts_with|ends_with|is_null|not_null|in`), `sort`, `limit`, `sample`, `derive` (`add|sub|mul|div|pct_change|log|abs|round|zscore|minmax|lower|upper|trim|year|month`), `pivot` (`sum|mean|count|min|max`), or `redact_pii`."
            })),
            ("mode", json!({
                "type": "string",
                "enum": ["mask", "hash", "redact", "drop_column", "funnel", "cohort"],
                "description": "Strategy for `redact_pii` (`mask|hash|redact|drop_column`, default `mask`) OR analysis mode for `cohort_funnel` (`funnel|cohort`)."
            })),
            ("columns", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Optional column filter for `redact_pii`."
            })),
            ("kinds", json!({
                "type": "array",
                "items": { "type": "string", "enum": ["email", "credit_card", "ssn", "phone", "ipv4", "api_key"] },
                "description": "Optional PII kind filter for `redact_pii`."
            })),
            ("path_a", json!({
                "type": "string",
                "description": "Baseline (`before`) dataset path for `diff_datasets`."
            })),
            ("path_b", json!({
                "type": "string",
                "description": "Updated (`after`) dataset path for `diff_datasets`."
            })),
            ("key_column", json!({
                "type": "string",
                "description": "Optional primary key column for `diff_datasets` row matching (falls back to row-index diff when omitted)."
            })),
            ("output", json!({
                "type": "string",
                "description": "Optional output file path (defaults to `hub:zdata/<slug>_<timestamp>.<ext>` when saving). Extension infers target format."
            })),
            ("format", json!({
                "type": "string",
                "enum": ["csv", "tsv", "json", "jsonl", "xlsx", "md", "sqlite", "pdf", "pptx", "docx", "png", "webp", "svg", "gif", "mp4", "webm"],
                "description": "Explicit output format (`csv|tsv|json|jsonl|xlsx|md|sqlite` for data exports; `png|webp|svg|pdf|gif|mp4|webm` for `visualize`; `pdf|pptx|docx|xlsx|md` for `build_report`)."
            })),
            ("theme", json!({
                "type": "string",
                "enum": themes,
                "description": "Optional Zenko 60/30/10 theme ID applied when exporting `.xlsx` workbooks."
            })),
            ("limit", json!({
                "type": "integer",
                "description": "Maximum preview/result sample rows returned inline (1..=100 for preview, default 20; up to 50000 for SQL exports)."
            })),
            ("as_markdown", json!({
                "type": "boolean",
                "description": "Include a formatted GitHub-Flavored Markdown table preview in the response (default false)."
            })),
            ("save", json!({
                "type": "boolean",
                "description": "For `transform`: save transformed dataset to `hub:zdata/` even when `output` is omitted (default false unless `output` is provided)."
            })),
            ("dry_run", json!({
                "type": "boolean",
                "description": "When true, compute result/preview without writing any file to disk."
            })),
            ("save_to_vault", json!({
                "type": "boolean",
                "description": "Mirror saved output files to `hub:zdata/` (default true)."
            })),
            ("method", json!({
                "type": "string",
                "description": "Statistical method: `pearson|spearman` (`correlate`), `mad|iqr|rolling_zscore` (`detect_anomalies`), or `auto|welch_t|two_proportion_z|mann_whitney_u` (`ab_test`)."
            })),
            ("column", json!({
                "type": "string",
                "description": "Target numeric column for `detect_anomalies` or `forecast`."
            })),
            ("label_column", json!({
                "type": "string",
                "description": "Optional identifier/date column attached to each hit in `detect_anomalies`."
            })),
            ("threshold", json!({
                "type": "number",
                "description": "Anomaly sensitivity threshold (default 3.5 for MAD, 1.5 for IQR, 3.0 for Rolling Z-score)."
            })),
            ("window", json!({
                "type": "integer",
                "description": "Trailing rolling window size for `detect_anomalies` (`rolling_zscore`, default 7)."
            })),
            ("target", json!({
                "type": "string",
                "description": "Dependent numeric target column for `regress`."
            })),
            ("features", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Independent numeric feature columns for `regress` or `cluster`."
            })),
            ("predict_rows", json!({
                "type": "array",
                "items": { "type": "object" },
                "description": "Optional feature maps (`[{x1: 10, x2: 2}]`) for out-of-sample OLS predictions + 95% intervals in `regress`."
            })),
            ("group_column", json!({
                "type": "string",
                "description": "Variant/arm column (e.g. `control`/`treatment`) for `ab_test`."
            })),
            ("metric_column", json!({
                "type": "string",
                "description": "Numeric or binary (0/1) outcome column for `ab_test`."
            })),
            ("control_label", json!({
                "type": "string",
                "description": "Baseline variant label for `ab_test`."
            })),
            ("treatment_label", json!({
                "type": "string",
                "description": "Challenger variant label for `ab_test`."
            })),
            ("control_conversions", json!({
                "type": "integer",
                "description": "Direct control conversion count for fileless `ab_test` calculator mode."
            })),
            ("control_total", json!({
                "type": "integer",
                "description": "Direct control sample size for fileless `ab_test` calculator mode."
            })),
            ("treatment_conversions", json!({
                "type": "integer",
                "description": "Direct treatment conversion count for fileless `ab_test` calculator mode."
            })),
            ("treatment_total", json!({
                "type": "integer",
                "description": "Direct treatment sample size for fileless `ab_test` calculator mode."
            })),
            ("alpha", json!({
                "type": "number",
                "description": "Significance level for `ab_test` (default 0.05)."
            })),
            ("date_column", json!({
                "type": "string",
                "description": "ISO date/timestamp column for `forecast` date extrapolation or `cohort_funnel` cohort retention."
            })),
            ("horizon", json!({
                "type": "integer",
                "description": "Number of future steps to forecast (1..=365, default 12)."
            })),
            ("model", json!({
                "type": "string",
                "enum": ["auto", "simple", "holt_damped", "holt_winters_additive", "holt_winters_multiplicative"],
                "description": "Exponential smoothing model family for `forecast` (default `auto`)."
            })),
            ("season_length", json!({
                "type": "integer",
                "description": "Optional seasonal period (e.g. 7 for daily-weekly, 12 for monthly-annual) for `forecast`."
            })),
            ("k", json!({
                "type": "integer",
                "description": "Cluster count for `cluster` (2..=16; omit for Silhouette auto-K selection)."
            })),
            ("seed", json!({
                "type": "integer",
                "description": "Deterministic PRNG seed for `cluster` (default 42)."
            })),
            ("step_column", json!({
                "type": "string",
                "description": "Event/stage column for `cohort_funnel` (`mode: funnel`)."
            })),
            ("event_column", json!({
                "type": "string",
                "description": "Alias for `step_column` in `cohort_funnel`."
            })),
            ("steps", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Ordered funnel stages (e.g. `[\"visit\", \"signup\", \"paid\"]`) for `cohort_funnel`."
            })),
            ("user_column", json!({
                "type": "string",
                "description": "User ID column for `cohort_funnel` deduplicated funnels and cohort retention."
            })),
            ("granularity", json!({
                "type": "string",
                "enum": ["day", "week", "month"],
                "description": "Cohort period bucket size for `cohort_funnel` (`mode: cohort`, default `month`)."
            })),
            ("chart_type", json!({
                "type": "string",
                "enum": ["auto", "column", "bar", "line", "area", "pie", "kpi_dashboard", "forecast_chart"],
                "description": "Chart / visual layout for `visualize` (default `auto`)."
            })),
            ("x_column", json!({
                "type": "string",
                "description": "Category or date axis column for `visualize` or `build_report`."
            })),
            ("y_columns", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "One or more numeric metric columns to plot in `visualize` or `build_report`."
            })),
            ("y_column", json!({
                "type": "string",
                "description": "Single numeric metric column alias for `y_columns` in `visualize` or `build_report`."
            })),
            ("agg", json!({
                "type": "string",
                "enum": ["sum", "mean", "count", "min", "max"],
                "description": "Aggregation when grouping repeated `x_column` values in `visualize` or `build_report` (default `sum`)."
            })),
            ("title", json!({
                "type": "string",
                "description": "Custom chart or executive BI report title for `visualize` / `build_report`."
            })),
            ("subtitle", json!({
                "type": "string",
                "description": "Optional subtitle for `visualize` / `build_report`."
            })),
            ("soundtrack", json!({
                "type": "string",
                "enum": ["warm_ambient", "lofi_pad", "purr_lullaby", "pulse_synth", "cinematic_swell", "soft_rain"],
                "description": "Optional built-in pure-Rust soundtrack bed when `visualize` outputs `mp4` or `webm`."
            })),
            ("include_forecast", json!({
                "type": "boolean",
                "description": "Include an automated Holt-Winters forecast section in `build_report` (default false unless `forecast_column` is set)."
            })),
            ("forecast_column", json!({
                "type": "string",
                "description": "Numeric column to forecast inside `build_report`."
            })),
            ("executive_notes", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Optional executive bullet highlights included at the top of `build_report`."
            })),
            ("attach_preview", json!({
                "type": "boolean",
                "description": "Attach PNG/WebP chart output from `visualize` for multimodal visual verification (default true when <= 3 MiB)."
            })),
            ("ddl", json!({
                "type": "string",
                "description": "Optional SQL `CREATE TABLE ... REFERENCES ...` DDL ingested by `plan_joins`, `check_answerable`, or `certify_metric`."
            })),
            ("requested_tables", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Target table names for `plan_joins` Steiner join-path planning (defaults to all loaded/registered tables)."
            })),
            ("question", json!({
                "type": "string",
                "description": "Natural-language analytical question evaluated by `check_answerable` before SQL generation."
            })),
            ("concepts", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Explicit business concepts/metrics/columns to verify in `check_answerable`."
            })),
            ("require_certified", json!({
                "type": "boolean",
                "description": "When true in `check_answerable`, reject Draft metrics and require Certified status (default false)."
            })),
            ("metric_name", json!({
                "type": "string",
                "description": "KPI metric identifier to register in `certify_metric` (e.g. `net_revenue`)."
            })),
            ("metric_expression", json!({
                "type": "string",
                "description": "Canonical SQL expression for `certify_metric` (e.g. `SUM(orders.amount) - SUM(refunds.amount)`)."
            })),
            ("metric_status", json!({
                "type": "string",
                "enum": ["draft", "certified", "deprecated"],
                "description": "Governance lifecycle status for `certify_metric` (default `certified`)."
            })),
            ("metric_tables", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Backing table names required by `metric_expression` in `certify_metric`."
            })),
            ("description", json!({
                "type": "string",
                "description": "Human-readable definition for `certify_metric`."
            })),
            ("business_term", json!({
                "type": "string",
                "description": "Optional business glossary term to map in `certify_metric` (e.g. `arr`)."
            })),
            ("mapped_table", json!({
                "type": "string",
                "description": "Backing table name for `business_term` in `certify_metric`."
            })),
            ("mapped_column", json!({
                "type": "string",
                "description": "Optional backing column name for `business_term` in `certify_metric`."
            })),
            ("synonyms", json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "Optional synonyms for `business_term` in `certify_metric`."
            })),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

        ToolSpec {
            name: TOOL_ZDATA.into(),
            description: "Pure-Rust local data science, SQL analytics, statistical modeling, and BI engine (ZData): profile, query multi-file ANSI SQL, clean/pivot ETL, scan/redact PII, run correlations, anomalies, OLS regression, A/B tests, Holt-Winters forecasts, K-Means++ clustering, cohort/funnels, render charts/dashboards/videos (`visualize` with built-in synthesized `soundtrack`), and build PDF/PPTX/DOCX/XLSX/MD BI reports (`build_report`).".into(),
            parameters: json!({
                "type": "object",
                "properties": props,
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args.get("action").and_then(Value::as_str).unwrap_or("");
        let Some(action) = ZDataAction::parse(raw_action) else {
            return Ok(error_output(&ZDataError::invalid_arg(
                format!("unknown zdata action `{raw_action}`"),
                format!("Valid actions: {}", ZDATA_ACTIONS.join(", ")),
            )));
        };

        let res = match action {
            ZDataAction::Profile => handle_profile(ctx, &args).await,
            ZDataAction::Preview => handle_preview(ctx, &args).await,
            ZDataAction::QuerySql => handle_query_sql(ctx, &args).await,
            ZDataAction::Transform => handle_transform(ctx, &args).await,
            ZDataAction::ScanPii => handle_scan_pii(ctx, &args).await,
            ZDataAction::RedactPii => handle_redact_pii(ctx, &args).await,
            ZDataAction::DiffDatasets => handle_diff_datasets(ctx, &args).await,
            ZDataAction::Convert => handle_convert(ctx, raw_action, &args).await,
            ZDataAction::ListTables => handle_list_tables(ctx, &args).await,
            ZDataAction::Correlate => handle_correlate(ctx, &args).await,
            ZDataAction::DetectAnomalies => handle_detect_anomalies(ctx, raw_action, &args).await,
            ZDataAction::Regress => handle_regress(ctx, &args).await,
            ZDataAction::AbTest => handle_ab_test(ctx, raw_action, &args).await,
            ZDataAction::Forecast => handle_forecast(ctx, &args).await,
            ZDataAction::Cluster => handle_cluster(ctx, &args).await,
            ZDataAction::CohortFunnel => handle_cohort_funnel(ctx, raw_action, &args).await,
            ZDataAction::Visualize => handle_visualize(ctx, raw_action, &args).await,
            ZDataAction::BuildReport => handle_build_report(ctx, &args).await,
            ZDataAction::PlanJoins => handle_plan_joins(ctx, &args).await,
            ZDataAction::CheckAnswerable => handle_check_answerable(ctx, &args).await,
            ZDataAction::CertifyMetric => handle_certify_metric(ctx, &args).await,
        };

        match res {
            Ok(out) => Ok(out),
            Err(err) => Ok(error_output(&err)),
        }
    }
}

fn error_output(err: &ZDataError) -> ToolOutput {
    ToolOutput::err(
        json!({
            "success": false,
            "error": err.to_string(),
        })
        .to_string(),
    )
}

async fn handle_profile(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let profile = tokio::task::spawn_blocking(move || profile_dataframe(&df))
        .await
        .map_err(|e| ZDataError::format(format!("zdata profile worker failed: {e}")))?;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "profile",
            "source": source_display,
            "profile": profile,
        })
        .to_string(),
    ))
}

async fn handle_preview(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_PREVIEW_ROWS))
        .unwrap_or(DEFAULT_PREVIEW_ROWS);
    let as_markdown = args
        .get("as_markdown")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (preview, md_table) = tokio::task::spawn_blocking(move || {
        let p = df.preview_payload(limit);
        let md = as_markdown.then(|| df.to_markdown_table(limit));
        (p, md)
    })
    .await
    .map_err(|e| ZDataError::format(format!("zdata preview worker failed: {e}")))?;

    let mut payload = json!({
        "success": true,
        "action": "preview",
        "source": source_display,
        "preview": preview,
    });
    if let (Some(md), Some(obj)) = (md_table, payload.as_object_mut()) {
        obj.insert("markdown_table".into(), Value::String(md));
    }
    Ok(ToolOutput::ok(payload.to_string()))
}

async fn handle_query_sql(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let sql = args
        .get("sql")
        .or_else(|| args.get("query"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required parameter `sql`",
                "Pass a read-only ANSI SQL `SELECT` or `WITH ... SELECT` query.",
            )
        })?
        .to_string();

    let mut mounted_inputs: Vec<(String, DataFrame)> = Vec::new();
    let mut primary_stem = "query_result".to_string();

    if let Some(tables_val) = args.get("tables") {
        let mut entries: Vec<(String, String, Option<String>)> = Vec::new();
        match tables_val {
            Value::Object(table_map) => {
                for (alias, spec_val) in table_map {
                    match spec_val {
                        Value::String(s) => entries.push((alias.clone(), s.clone(), None)),
                        Value::Object(o) => {
                            let p = o
                                .get("path")
                                .and_then(Value::as_str)
                                .ok_or_else(|| {
                                    ZDataError::invalid_arg(
                                        format!("table `{alias}` object missing `path`"),
                                        "Use `{ alias: \"file.csv\" }` or `{ alias: { path: \"file.xlsx\", sheet: \"Sheet1\" } }`.",
                                    )
                                })?;
                            let sh = o
                                .get("sheet")
                                .or_else(|| o.get("table"))
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned);
                            entries.push((alias.clone(), p.to_string(), sh));
                        }
                        _ => {
                            return Err(ZDataError::invalid_arg(
                                format!("invalid table entry for `{alias}`"),
                                "Table entries must be file path strings or `{ path, sheet }` objects.",
                            ));
                        }
                    }
                }
            }
            Value::Array(arr) => {
                for (i, item) in arr.iter().enumerate() {
                    let Some(o) = item.as_object() else {
                        return Err(ZDataError::invalid_arg(
                            format!("`tables[{i}]` must be an object with `alias`/`name` and `path`"),
                            "Prefer `{ alias: \"file.csv\" }` or `[{ alias: \"orders\", path: \"orders.csv\" }]`.",
                        ));
                    };
                    let p = o.get("path").and_then(Value::as_str).ok_or_else(|| {
                        ZDataError::invalid_arg(
                            format!("`tables[{i}]` missing `path`"),
                            "Pass `{ alias: \"orders\", path: \"orders.csv\" }`.",
                        )
                    })?;
                    let alias = o
                        .get("alias")
                        .or_else(|| o.get("name"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| {
                            Path::new(p)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("t")
                                .to_string()
                        });
                    let sh = o
                        .get("sheet")
                        .or_else(|| o.get("table"))
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    entries.push((alias, p.to_string(), sh));
                }
            }
            _ => {
                return Err(ZDataError::invalid_arg(
                    "`tables` must be an object map `{ alias: \"path.csv\" }` or array of `{ alias, path }`",
                    "Pass `tables: { orders: \"orders.csv\", users: \"users.json\" }`.",
                ));
            }
        }
        if entries.is_empty() {
            return Err(ZDataError::invalid_arg(
                "`tables` is empty",
                "Provide `{ alias: \"path.csv\", ... }` or single-file `path`.",
            ));
        }
        for (alias, raw_path, sh_owned) in entries {
            let resolved = resolve_input_path(ctx, &raw_path)?;
            let df = tokio::task::spawn_blocking(move || {
                DataFrame::from_file(&resolved, sh_owned.as_deref())
            })
            .await
            .map_err(|e| ZDataError::format(format!("table load failed: {e}")))??;
            mounted_inputs.push((alias, df));
        }
    } else {
        let (df, _) = load_primary_dataset(ctx, args).await?;
        let alias = args
            .get("alias")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| sanitize_table_ident(&df.name));
        primary_stem = format!("{}_query", sanitize_table_ident(&df.name));
        mounted_inputs.push((alias, df));
    }

    let max_sql_rows = args
        .get("max_rows")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_SQL_RESULT_ROWS));
    let preview_limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_PREVIEW_ROWS))
        .unwrap_or(DEFAULT_PREVIEW_ROWS);
    let as_markdown = args
        .get("as_markdown")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (result_df, mounted_names) = tokio::task::spawn_blocking(move || {
        execute_sql_on_tables(&mounted_inputs, &sql, max_sql_rows)
    })
    .await
    .map_err(|e| ZDataError::sql(format!("SQL worker join failed: {e}")))??;

    let preview = result_df.preview_payload(preview_limit);
    let md_table = as_markdown.then(|| result_df.to_markdown_table(preview_limit));

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    let has_output = args
        .get("output")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    let mut payload = json!({
        "success": true,
        "action": "query_sql",
        "mounted_tables": mounted_names,
        "rows": result_df.nrows,
        "cols": result_df.ncols(),
        "preview": preview,
    });
    if let (Some(md), Some(obj)) = (md_table, payload.as_object_mut()) {
        obj.insert("markdown_table".into(), Value::String(md));
    }

    if has_output && !dry_run {
        let fmt = resolve_target_format(args, DataFormat::Csv);
        let (display_out, vault_ref, out_path, byte_len) =
            export_dataframe_to_disk(ctx, args, &result_df, &primary_stem, fmt).await?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("output".into(), Value::String(display_out));
            obj.insert("vault_path".into(), json!(vault_ref));
            obj.insert("format".into(), Value::String(fmt.extension().into()));
            obj.insert("bytes".into(), json!(byte_len));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": byte_len,
        }));
        return Ok(out);
    }

    Ok(ToolOutput::ok(payload.to_string()))
}

async fn handle_transform(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let raw_ops = args
        .get("ops")
        .and_then(Value::as_array)
        .filter(|arr| !arr.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing non-empty `ops` array for `transform`",
                "Pass ordered ETL ops such as `[{op: \"dedup\"}, {op: \"fill_null\", column: \"x\", strategy: \"median\"}, {op: \"sort\", by: [\"x\"], descending: true}]`.",
            )
        })?;

    let mut ops = Vec::with_capacity(raw_ops.len());
    for (i, item) in raw_ops.iter().enumerate() {
        let normalized = normalize_transform_op(item);
        let parsed: TransformOp = serde_json::from_value(normalized).map_err(|e| {
            ZDataError::invalid_arg(
                format!("invalid transform op[{i}]: {e}"),
                "Supported ops: select, drop, rename, cast, fill_null, drop_nulls, dedup, filter, sort, limit, sample, derive, pivot, redact_pii.",
            )
        })?;
        ops.push(parsed);
    }

    let stem = format!("{}_transformed", sanitize_table_ident(&df.name));
    let preview_limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_PREVIEW_ROWS))
        .unwrap_or(DEFAULT_PREVIEW_ROWS);
    let as_markdown = args
        .get("as_markdown")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (transformed, receipt) =
        tokio::task::spawn_blocking(move || apply_transforms(&df, &ops))
            .await
            .map_err(|e| ZDataError::format(format!("transform worker failed: {e}")))??;

    let preview = transformed.preview_payload(preview_limit);
    let md_table = as_markdown.then(|| transformed.to_markdown_table(preview_limit));

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    let wants_save = args
        .get("output")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
        || args.get("save").and_then(Value::as_bool) == Some(true);

    let mut payload = json!({
        "success": true,
        "action": "transform",
        "source": source_display,
        "receipt": receipt,
        "preview": preview,
    });
    if let (Some(md), Some(obj)) = (md_table, payload.as_object_mut()) {
        obj.insert("markdown_table".into(), Value::String(md));
    }

    if wants_save && !dry_run {
        let default_fmt = infer_source_format(args).unwrap_or(DataFormat::Csv);
        let fmt = resolve_target_format(args, default_fmt);
        let (display_out, vault_ref, out_path, byte_len) =
            export_dataframe_to_disk(ctx, args, &transformed, &stem, fmt).await?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("output".into(), Value::String(display_out));
            obj.insert("vault_path".into(), json!(vault_ref));
            obj.insert("format".into(), Value::String(fmt.extension().into()));
            obj.insert("bytes".into(), json!(byte_len));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": byte_len,
        }));
        return Ok(out);
    }

    Ok(ToolOutput::ok(payload.to_string()))
}

async fn handle_scan_pii(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let report = tokio::task::spawn_blocking(move || scan_dataframe_pii(&df))
        .await
        .map_err(|e| ZDataError::format(format!("PII scan worker failed: {e}")))?;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "scan_pii",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_redact_pii(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (mut df, source_display) = load_primary_dataset(ctx, args).await?;
    let mode: RedactMode = match args.get("mode") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| {
            ZDataError::invalid_arg(
                format!("invalid redact `mode`: {e}"),
                "Supported modes: `mask`, `hash`, `redact`, `drop_column`.",
            )
        })?,
        None => RedactMode::Mask,
    };
    let columns: Option<Vec<String>> = args
        .get("columns")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
    let kinds: Option<Vec<PiiKind>> = match args.get("kinds") {
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| {
            ZDataError::invalid_arg(
                format!("invalid PII `kinds`: {e}"),
                "Supported kinds: `email`, `credit_card`, `ssn`, `phone`, `ipv4`, `api_key`.",
            )
        })?),
        None => None,
    };

    let stem = format!("{}_redacted", sanitize_table_ident(&df.name));
    let preview_limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, MAX_PREVIEW_ROWS))
        .unwrap_or(DEFAULT_PREVIEW_ROWS);

    let (redacted_df, receipt) = tokio::task::spawn_blocking(move || {
        let rec = redact_dataframe_pii(&mut df, mode, columns.as_deref(), kinds.as_deref());
        (df, rec)
    })
    .await
    .map_err(|e| ZDataError::format(format!("PII redact worker failed: {e}")))?;

    let preview = redacted_df.preview_payload(preview_limit);
    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);

    let mut payload = json!({
        "success": true,
        "action": "redact_pii",
        "source": source_display,
        "receipt": receipt,
        "preview": preview,
    });

    if !dry_run {
        let default_fmt = infer_source_format(args).unwrap_or(DataFormat::Csv);
        let fmt = resolve_target_format(args, default_fmt);
        let (display_out, vault_ref, out_path, byte_len) =
            export_dataframe_to_disk(ctx, args, &redacted_df, &stem, fmt).await?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("output".into(), Value::String(display_out));
            obj.insert("vault_path".into(), json!(vault_ref));
            obj.insert("format".into(), Value::String(fmt.extension().into()));
            obj.insert("bytes".into(), json!(byte_len));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": byte_len,
        }));
        return Ok(out);
    }

    Ok(ToolOutput::ok(payload.to_string()))
}

async fn handle_diff_datasets(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let raw_a = args
        .get("path_a")
        .or_else(|| args.get("before"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `path_a` (baseline dataset)",
                "Pass `path_a` and `path_b` to compare two datasets.",
            )
        })?;
    let raw_b = args
        .get("path_b")
        .or_else(|| args.get("after"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `path_b` (updated dataset)",
                "Pass `path_a` and `path_b` to compare two datasets.",
            )
        })?;

    let path_a = resolve_input_path(ctx, raw_a)?;
    let path_b = resolve_input_path(ctx, raw_b)?;
    let sheet_a = args
        .get("sheet_a")
        .or_else(|| args.get("sheet"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let sheet_b = args
        .get("sheet_b")
        .or_else(|| args.get("sheet"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let key_col = args
        .get("key_column")
        .or_else(|| args.get("key"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let max_changes = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, 100))
        .unwrap_or(25);

    let report = tokio::task::spawn_blocking(move || -> std::result::Result<_, ZDataError> {
        let df_a = DataFrame::from_file(&path_a, sheet_a.as_deref())?;
        let df_b = DataFrame::from_file(&path_b, sheet_b.as_deref())?;
        diff_datasets(&df_a, &df_b, key_col.as_deref(), max_changes)
    })
    .await
    .map_err(|e| ZDataError::format(format!("diff worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "diff_datasets",
            "path_a": raw_a,
            "path_b": raw_b,
            "diff": report,
        })
        .to_string(),
    ))
}

async fn handle_convert(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let action_hint_fmt = match raw_action.trim().to_ascii_lowercase().as_str() {
        "to_xlsx" => Some(DataFormat::Xlsx),
        "to_csv" => Some(DataFormat::Csv),
        "to_json" => Some(DataFormat::Json),
        "to_sqlite" => Some(DataFormat::Sqlite),
        "to_markdown" => Some(DataFormat::Markdown),
        _ => None,
    };
    let default_fmt = action_hint_fmt.unwrap_or(DataFormat::Csv);
    let fmt = resolve_target_format(args, default_fmt);
    let stem = sanitize_table_ident(&df.name);
    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);

    if dry_run {
        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "convert",
                "dry_run": true,
                "source": source_display,
                "target_format": fmt.extension(),
                "rows": df.nrows,
                "cols": df.ncols(),
            })
            .to_string(),
        ));
    }

    let (display_out, vault_ref, out_path, byte_len) =
        export_dataframe_to_disk(ctx, args, &df, &stem, fmt).await?;

    let payload = json!({
        "success": true,
        "action": "convert",
        "source": source_display,
        "output": display_out,
        "vault_path": vault_ref,
        "format": fmt.extension(),
        "mime_type": fmt.mime_type(),
        "rows": df.nrows,
        "cols": df.ncols(),
        "bytes": byte_len,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": byte_len,
    }));
    Ok(out)
}

async fn handle_list_tables(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let raw_path = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required parameter `path`",
                "Pass a `.sqlite`/`.db` database or `.xlsx` workbook path to list tables/sheets.",
            )
        })?;
    let resolved = resolve_input_path(ctx, raw_path)?;
    let ext = resolved
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);

    let (kind, items) = tokio::task::spawn_blocking(move || -> std::result::Result<_, ZDataError> {
        match DataFormat::from_str_or_ext(&ext) {
            Some(DataFormat::Sqlite) => Ok(("sqlite_tables", DataFrame::list_sqlite_tables(&resolved)?)),
            Some(DataFormat::Xlsx) => Ok(("xlsx_sheets", DataFrame::list_xlsx_sheets(&resolved)?)),
            _ => Err(ZDataError::invalid_arg(
                format!("`list_tables` only applies to `.sqlite`/`.db` or `.xlsx` files (got `.{ext}`)"),
                "Use `preview` or `profile` for single-table formats like CSV, TSV, JSON, or Markdown.",
            )),
        }
    })
    .await
    .map_err(|e| ZDataError::format(format!("list_tables worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "list_tables",
            "source": display,
            "kind": kind,
            "count": items.len(),
            "tables": items,
        })
        .to_string(),
    ))
}

// ── Wave 2: Statistical Modeling, Anomaly, Regression, A/B, Forecast, Cluster & Cohort ──

async fn handle_correlate(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let columns: Option<Vec<String>> = args
        .get("columns")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
    let method = match args
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("pearson")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "spearman" | "rank" => CorrelationMethod::Spearman,
        _ => CorrelationMethod::Pearson,
    };
    let top_k = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(15);

    let report = tokio::task::spawn_blocking(move || {
        compute_correlation_matrix(&df, columns.as_deref(), method, top_k)
    })
    .await
    .map_err(|e| ZDataError::format(format!("correlate worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "correlate",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_detect_anomalies(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let column = args
        .get("column")
        .or_else(|| args.get("metric_column"))
        .or_else(|| args.get("target"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `column` for `detect_anomalies`",
                "Pass `column: \"revenue\"` (any numeric column).",
            )
        })?
        .to_string();
    let method_str = args
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_else(|| match raw_action.trim().to_ascii_lowercase().as_str() {
            "iqr" => "iqr",
            _ => "mad",
        });
    let method = match method_str.trim().to_ascii_lowercase().as_str() {
        "iqr" | "tukey" => AnomalyMethod::Iqr,
        "rolling_zscore" | "rolling" | "zscore" | "rolling_z" => AnomalyMethod::RollingZscore,
        _ => AnomalyMethod::Mad,
    };
    let threshold = args.get("threshold").and_then(Value::as_f64);
    let window = args
        .get("window")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let label_col = args
        .get("label_column")
        .or_else(|| args.get("date_column"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let max_anomalies = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(25);

    let report = tokio::task::spawn_blocking(move || {
        detect_anomalies(
            &df,
            &column,
            method,
            threshold,
            window,
            label_col.as_deref(),
            max_anomalies,
        )
    })
    .await
    .map_err(|e| ZDataError::format(format!("anomaly worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "detect_anomalies",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_regress(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let target = args
        .get("target")
        .or_else(|| args.get("y"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `target` numeric column for `regress`",
                "Pass `target: \"price\"` and `features: [\"sqft\", \"bedrooms\"]`.",
            )
        })?
        .to_string();
    let features: Vec<String> = args
        .get("features")
        .or_else(|| args.get("columns"))
        .or_else(|| args.get("x"))
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing non-empty `features` list for `regress`",
                "Pass `features: [\"col_a\", \"col_b\"]`.",
            )
        })?;
    let predict_rows: Option<Vec<Value>> = args
        .get("predict_rows")
        .or_else(|| args.get("predict"))
        .and_then(Value::as_array)
        .cloned();

    let report = tokio::task::spawn_blocking(move || {
        ols_regress(&df, &target, &features, predict_rows.as_deref())
    })
    .await
    .map_err(|e| ZDataError::format(format!("regression worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "regress",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_ab_test(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let alpha = args.get("alpha").and_then(Value::as_f64);

    // Direct zero-file two-proportion A/B calculator mode when summary counts are supplied
    if let (Some(c_conv), Some(c_tot), Some(t_conv), Some(t_tot)) = (
        args.get("control_conversions").and_then(Value::as_u64),
        args.get("control_total").and_then(Value::as_u64),
        args.get("treatment_conversions").and_then(Value::as_u64),
        args.get("treatment_total").and_then(Value::as_u64),
    ) {
        let ctrl_label = args
            .get("control_label")
            .and_then(Value::as_str)
            .unwrap_or("control");
        let treat_label = args
            .get("treatment_label")
            .and_then(Value::as_str)
            .unwrap_or("treatment");
        let report = ab_test_proportions(
            ctrl_label,
            c_conv as usize,
            c_tot as usize,
            treat_label,
            t_conv as usize,
            t_tot as usize,
            alpha,
        )?;
        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "ab_test",
                "source": "<summary_counts>",
                "report": report,
            })
            .to_string(),
        ));
    }

    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let group_col = args
        .get("group_column")
        .or_else(|| args.get("variant_column"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing `group_column` (or summary counts `control_conversions`/`control_total`/`treatment_conversions`/`treatment_total`)",
                "Pass `group_column` + `metric_column` on a dataset, or pass direct conversion counts.",
            )
        })?
        .to_string();
    let metric_col = args
        .get("metric_column")
        .or_else(|| args.get("column"))
        .or_else(|| args.get("target"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `metric_column` for `ab_test`",
                "Pass `metric_column` (numeric or 0/1 conversion column).",
            )
        })?
        .to_string();
    let ctrl_label = args
        .get("control_label")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let treat_label = args
        .get("treatment_label")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let method_str = args
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_else(|| match raw_action.trim().to_ascii_lowercase().as_str() {
            "ttest" | "t_test" => "welch_t",
            "z_test" => "two_proportion_z",
            "mann_whitney" => "mann_whitney_u",
            _ => "auto",
        });
    let method = match method_str.trim().to_ascii_lowercase().as_str() {
        "welch_t" | "ttest" | "t_test" => AbTestMethod::WelchT,
        "two_proportion_z" | "proportion" | "z_test" => AbTestMethod::TwoProportionZ,
        "mann_whitney_u" | "mann_whitney" | "mwu" | "rank" => AbTestMethod::MannWhitneyU,
        _ => AbTestMethod::Auto,
    };

    let report = tokio::task::spawn_blocking(move || {
        ab_test_dataframe(
            &df,
            &group_col,
            &metric_col,
            ctrl_label.as_deref(),
            treat_label.as_deref(),
            method,
            alpha,
        )
    })
    .await
    .map_err(|e| ZDataError::format(format!("ab_test worker failed: {e}")))??;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "ab_test",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_forecast(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let val_col = args
        .get("column")
        .or_else(|| args.get("value_column"))
        .or_else(|| args.get("target"))
        .or_else(|| args.get("metric_column"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZDataError::invalid_arg(
                "missing required `column` (numeric series column) for `forecast`",
                "Pass `column: \"revenue\"` and optional `date_column`, `horizon`, `season_length`.",
            )
        })?
        .to_string();
    let date_col = args
        .get("date_column")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let horizon = args
        .get("horizon")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let season_len = args
        .get("season_length")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let model = match args
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("auto")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "simple" | "ses" => ForecastModelKind::Simple,
        "holt_damped" | "holt" | "linear" => ForecastModelKind::HoltDamped,
        "holt_winters_additive" | "additive" => ForecastModelKind::HoltWintersAdditive,
        "holt_winters_multiplicative" | "multiplicative" => {
            ForecastModelKind::HoltWintersMultiplicative
        }
        _ => ForecastModelKind::Auto,
    };
    let stem = format!("{}_forecast", sanitize_table_ident(&df.name));

    let report = tokio::task::spawn_blocking(move || {
        forecast_series(&df, &val_col, date_col.as_deref(), horizon, model, season_len)
    })
    .await
    .map_err(|e| ZDataError::format(format!("forecast worker failed: {e}")))??;

    let mut payload = json!({
        "success": true,
        "action": "forecast",
        "source": source_display,
        "report": report,
    });

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    let has_output = args
        .get("output")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    if has_output && !dry_run {
        let fc_df = forecast_points_to_dataframe(&stem, &report.forecast)?;
        let fmt = resolve_target_format(args, DataFormat::Csv);
        let (display_out, vault_ref, out_path, byte_len) =
            export_dataframe_to_disk(ctx, args, &fc_df, &stem, fmt).await?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("output".into(), Value::String(display_out));
            obj.insert("vault_path".into(), json!(vault_ref));
            obj.insert("format".into(), Value::String(fmt.extension().into()));
            obj.insert("bytes".into(), json!(byte_len));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": byte_len,
        }));
        return Ok(out);
    }

    Ok(ToolOutput::ok(payload.to_string()))
}

fn forecast_points_to_dataframe(
    name: &str,
    points: &[zenko_zdata::ForecastPoint],
) -> std::result::Result<DataFrame, ZDataError> {
    let has_dates = points.iter().any(|p| p.date.is_some());
    let mut cols = vec![Column {
        name: "step".into(),
        dtype: DataType::Int,
        values: points.iter().map(|p| Scalar::Int(p.step as i64)).collect(),
    }];
    if has_dates {
        cols.push(Column {
            name: "date".into(),
            dtype: DataType::Date,
            values: points
                .iter()
                .map(|p| p.date.clone().map_or(Scalar::Null, Scalar::Text))
                .collect(),
        });
    }
    cols.push(Column {
        name: "point".into(),
        dtype: DataType::Float,
        values: points.iter().map(|p| Scalar::Float(p.point)).collect(),
    });
    cols.push(Column {
        name: "lower_80".into(),
        dtype: DataType::Float,
        values: points.iter().map(|p| Scalar::Float(p.lower_80)).collect(),
    });
    cols.push(Column {
        name: "upper_80".into(),
        dtype: DataType::Float,
        values: points.iter().map(|p| Scalar::Float(p.upper_80)).collect(),
    });
    cols.push(Column {
        name: "lower_95".into(),
        dtype: DataType::Float,
        values: points.iter().map(|p| Scalar::Float(p.lower_95)).collect(),
    });
    cols.push(Column {
        name: "upper_95".into(),
        dtype: DataType::Float,
        values: points.iter().map(|p| Scalar::Float(p.upper_95)).collect(),
    });
    DataFrame::new(name, cols)
}

async fn handle_cluster(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let features: Option<Vec<String>> = args
        .get("features")
        .or_else(|| args.get("columns"))
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok());
    let k = args.get("k").and_then(Value::as_u64).map(|n| n as usize);
    let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(42);
    let max_iters = args
        .get("max_iters")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    let stem = format!("{}_clustered", sanitize_table_ident(&df.name));

    let (report, labeled_df) = tokio::task::spawn_blocking(move || {
        kmeans_cluster(&df, features.as_deref(), k, seed, max_iters)
    })
    .await
    .map_err(|e| ZDataError::format(format!("cluster worker failed: {e}")))??;

    let mut payload = json!({
        "success": true,
        "action": "cluster",
        "source": source_display,
        "report": report,
    });

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    let wants_save = args
        .get("output")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
        || args.get("save").and_then(Value::as_bool) == Some(true);

    if wants_save && !dry_run {
        let default_fmt = infer_source_format(args).unwrap_or(DataFormat::Csv);
        let fmt = resolve_target_format(args, default_fmt);
        let (display_out, vault_ref, out_path, byte_len) =
            export_dataframe_to_disk(ctx, args, &labeled_df, &stem, fmt).await?;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("output".into(), Value::String(display_out));
            obj.insert("vault_path".into(), json!(vault_ref));
            obj.insert("format".into(), Value::String(fmt.extension().into()));
            obj.insert("bytes".into(), json!(byte_len));
        }
        let mut out = ToolOutput::ok(payload.to_string());
        out.metadata = Some(json!({
            "path": out_path.display().to_string(),
            "hub_path": vault_ref,
            "bytes": byte_len,
        }));
        return Ok(out);
    }

    Ok(ToolOutput::ok(payload.to_string()))
}

async fn handle_cohort_funnel(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let inferred_mode = match args.get("mode").and_then(Value::as_str) {
        Some(m) => m.trim().to_ascii_lowercase(),
        None => match raw_action.trim().to_ascii_lowercase().as_str() {
            "funnel" | "conversion_funnel" => "funnel".to_string(),
            "cohort" | "retention" => "cohort".to_string(),
            _ if args.get("steps").is_some() || args.get("step_column").is_some() => {
                "funnel".to_string()
            }
            _ => "cohort".to_string(),
        },
    };

    let report = match inferred_mode.as_str() {
        "funnel" | "conversion_funnel" => {
            let step_col = args
                .get("step_column")
                .or_else(|| args.get("event_column"))
                .or_else(|| args.get("column"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ZDataError::invalid_arg(
                        "missing required `step_column` for funnel analysis",
                        "Pass `step_column: \"event\"`, `steps: [\"visit\", \"signup\", \"paid\"]`, and optional `user_column`.",
                    )
                })?
                .to_string();
            let steps: Vec<String> = args
                .get("steps")
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                .filter(|s| s.len() >= 2)
                .ok_or_else(|| {
                    ZDataError::invalid_arg(
                        "missing `steps` array (>= 2 stages) for funnel analysis",
                        "Pass `steps: [\"visit\", \"signup\", \"paid\"]`.",
                    )
                })?;
            let user_col = args
                .get("user_column")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            tokio::task::spawn_blocking(move || {
                analyze_funnel(&df, &step_col, &steps, user_col.as_deref())
            })
            .await
            .map_err(|e| ZDataError::format(format!("funnel worker failed: {e}")))??
        }
        _ => {
            let user_col = args
                .get("user_column")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ZDataError::invalid_arg(
                        "missing required `user_column` for cohort retention analysis",
                        "Pass `user_column: \"user_id\"` and `date_column: \"event_date\"`.",
                    )
                })?
                .to_string();
            let date_col = args
                .get("date_column")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    ZDataError::invalid_arg(
                        "missing required `date_column` for cohort retention analysis",
                        "Pass `date_column: \"event_date\"` (ISO `YYYY-MM-DD` or `YYYY-MM`).",
                    )
                })?
                .to_string();
            let gran = args
                .get("granularity")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            tokio::task::spawn_blocking(move || {
                analyze_cohort_retention(&df, &user_col, &date_col, gran.as_deref())
            })
            .await
            .map_err(|e| ZDataError::format(format!("cohort worker failed: {e}")))??
        }
    };

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "cohort_funnel",
            "source": source_display,
            "report": report,
        })
        .to_string(),
    ))
}

// ── Wave 3: 1-Click Trifecta BI Bridge (`visualize` -> ZStudio, `build_report` -> ZCraft) ──

async fn handle_visualize(
    ctx: &ToolContext,
    raw_action: &str,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let chart_hint = args
        .get("chart_type")
        .or_else(|| args.get("kind"))
        .and_then(Value::as_str)
        .or_else(|| match raw_action.trim().to_ascii_lowercase().as_str() {
            "dashboard" | "kpi_dashboard" => Some("kpi_dashboard"),
            _ => None,
        });
    let chart_type = VisualizeChartType::parse(chart_hint);

    let fmt = args
        .get("format")
        .and_then(Value::as_str)
        .and_then(VisualizeOutputFormat::from_str_or_ext)
        .or_else(|| {
            args.get("output")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
                .and_then(VisualizeOutputFormat::from_str_or_ext)
        })
        .unwrap_or(VisualizeOutputFormat::Png);

    let y_columns: Vec<String> = args
        .get("y_columns")
        .or_else(|| args.get("columns"))
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .or_else(|| {
            args.get("y_column")
                .or_else(|| args.get("column"))
                .and_then(Value::as_str)
                .map(|s| vec![s.to_string()])
        })
        .unwrap_or_default();

    let agg = args
        .get("agg")
        .and_then(|v| serde_json::from_value::<PivotAggOp>(v.clone()).ok())
        .unwrap_or(PivotAggOp::Sum);

    let spec = VisualizeSpec {
        chart_type,
        format: fmt,
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        x_column: args
            .get("x_column")
            .or_else(|| args.get("date_column"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        y_columns,
        agg,
        max_categories: args
            .get("max_categories")
            .or_else(|| args.get("limit"))
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        horizon: args
            .get("horizon")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        season_length: args
            .get("season_length")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        preset: args.get("preset").and_then(Value::as_str).map(ToOwned::to_owned),
        width: args.get("width").and_then(Value::as_u64).map(|n| n as u32),
        height: args.get("height").and_then(Value::as_u64).map(|n| n as u32),
        fps: args.get("fps").and_then(Value::as_u64).map(|n| n as u16),
        soundtrack: args
            .get("soundtrack")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
    };

    let stem = format!("{}_chart", sanitize_table_ident(&df.name));
    let (bytes, receipt) = tokio::task::spawn_blocking(move || visualize_dataframe(&df, &spec))
        .await
        .map_err(|e| ZDataError::format(format!("visualize worker failed: {e}")))??;

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    if dry_run {
        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "visualize",
                "dry_run": true,
                "source": source_display,
                "receipt": receipt,
            })
            .to_string(),
        ));
    }

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let payload = json!({
        "success": true,
        "action": "visualize",
        "source": source_display,
        "output": display_out,
        "vault_path": vault_ref,
        "format": receipt.format,
        "mime_type": receipt.mime_type,
        "width": receipt.width,
        "height": receipt.height,
        "fps": receipt.fps,
        "duration_sec": receipt.duration_sec,
        "has_audio": receipt.has_audio,
        "bytes": receipt.bytes,
        "receipt": receipt,
    })
    .to_string();

    let attach_preview = args
        .get("attach_preview")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vision_attached = attach_preview
        && matches!(fmt, VisualizeOutputFormat::Png | VisualizeOutputFormat::Webp)
        && !bytes.is_empty()
        && bytes.len() <= ZCRAFT_VISION_MAX_IMAGE_BYTES;

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
        "vision_attached": vision_attached,
    }));
    Ok(out)
}

async fn handle_build_report(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (df, source_display) = load_primary_dataset(ctx, args).await?;
    let fmt = args
        .get("format")
        .and_then(Value::as_str)
        .and_then(BiReportFormat::from_str_or_ext)
        .or_else(|| {
            args.get("output")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
                .and_then(BiReportFormat::from_str_or_ext)
        })
        .unwrap_or(BiReportFormat::Pdf);

    let y_columns: Vec<String> = args
        .get("y_columns")
        .or_else(|| args.get("columns"))
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .or_else(|| {
            args.get("y_column")
                .or_else(|| args.get("column"))
                .and_then(Value::as_str)
                .map(|s| vec![s.to_string()])
        })
        .unwrap_or_default();
    let chart_type = args
        .get("chart_type")
        .and_then(Value::as_str)
        .map(|s| VisualizeChartType::parse(Some(s)));
    let agg = args
        .get("agg")
        .and_then(|v| serde_json::from_value::<PivotAggOp>(v.clone()).ok())
        .unwrap_or(PivotAggOp::Sum);
    let executive_notes: Vec<String> = args
        .get("executive_notes")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .unwrap_or_default();

    let spec = BiReportSpec {
        format: fmt,
        title: args.get("title").and_then(Value::as_str).map(ToOwned::to_owned),
        subtitle: args.get("subtitle").and_then(Value::as_str).map(ToOwned::to_owned),
        author: args.get("author").and_then(Value::as_str).map(ToOwned::to_owned),
        theme: args.get("theme").and_then(Value::as_str).map(ToOwned::to_owned),
        x_column: args.get("x_column").and_then(Value::as_str).map(ToOwned::to_owned),
        y_columns,
        chart_type,
        agg,
        include_correlations: args.get("include_correlations").and_then(Value::as_bool),
        include_anomalies: args.get("include_anomalies").and_then(Value::as_bool),
        include_forecast: args.get("include_forecast").and_then(Value::as_bool),
        forecast_column: args
            .get("forecast_column")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        date_column: args
            .get("date_column")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        forecast_horizon: args
            .get("forecast_horizon")
            .or_else(|| args.get("horizon"))
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        season_length: args
            .get("season_length")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
        executive_notes,
    };

    let stem = format!("{}_bi_report", sanitize_table_ident(&df.name));
    let (bytes, receipt) = tokio::task::spawn_blocking(move || build_bi_report(&df, &spec))
        .await
        .map_err(|e| ZDataError::format(format!("build_report worker failed: {e}")))??;

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    if dry_run {
        return Ok(ToolOutput::ok(
            json!({
                "success": true,
                "action": "build_report",
                "dry_run": true,
                "source": source_display,
                "receipt": receipt,
            })
            .to_string(),
        ));
    }

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(&stem, fmt.extension()));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);

    let payload = json!({
        "success": true,
        "action": "build_report",
        "source": source_display,
        "output": display_out,
        "vault_path": vault_ref,
        "format": receipt.format,
        "mime_type": receipt.mime_type,
        "bytes": receipt.bytes,
        "receipt": receipt,
    })
    .to_string();

    let mut out = ToolOutput::ok(payload);
    out.metadata = Some(json!({
        "path": out_path.display().to_string(),
        "hub_path": vault_ref,
        "bytes": bytes.len(),
    }));
    Ok(out)
}

// ── Wave 5 Semantic SQL Layer (`plan_joins`, `check_answerable`, `certify_metric`) ──

fn semantic_catalog_path(ctx: &ToolContext) -> PathBuf {
    ctx.hub_dir
        .join(HUB_SUBDIR_ZDATA)
        .join(ZDATA_SEMANTIC_CATALOG_FILE)
}

async fn load_semantic_tables(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<Vec<(String, DataFrame)>, ZDataError> {
    let mut frames = Vec::new();
    if let Some(tables_val) = args.get("tables") {
        let mut entries: Vec<(String, String, Option<String>)> = Vec::new();
        match tables_val {
            Value::Object(map) => {
                for (alias, spec_val) in map {
                    match spec_val {
                        Value::String(s) => entries.push((alias.clone(), s.clone(), None)),
                        Value::Object(o) => {
                            let p = o.get("path").and_then(Value::as_str).ok_or_else(|| {
                                ZDataError::invalid_arg(
                                    format!("table `{alias}` object missing `path`"),
                                    "Use `{ alias: \"file.csv\" }` or `{ alias: { path, sheet } }`.",
                                )
                            })?;
                            let sh = o
                                .get("sheet")
                                .or_else(|| o.get("table"))
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned);
                            entries.push((alias.clone(), p.to_string(), sh));
                        }
                        _ => {}
                    }
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    if let Some(o) = item.as_object()
                        && let Some(p) = o.get("path").and_then(Value::as_str)
                    {
                        let alias = o
                            .get("alias")
                            .or_else(|| o.get("name"))
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| {
                                Path::new(p)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("t")
                                    .to_string()
                            });
                        let sh = o
                            .get("sheet")
                            .or_else(|| o.get("table"))
                            .and_then(Value::as_str)
                            .map(ToOwned::to_owned);
                        entries.push((alias, p.to_string(), sh));
                    }
                }
            }
            _ => {}
        }
        for (alias, raw_path, sh) in entries {
            let resolved = resolve_input_path(ctx, &raw_path)?;
            let df = tokio::task::spawn_blocking(move || DataFrame::from_file(&resolved, sh.as_deref()))
                .await
                .map_err(|e| ZDataError::format(format!("semantic table load failed: {e}")))??;
            frames.push((alias, df));
        }
    } else if args
        .get("path")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
        || args.get("csv").is_some()
        || args.get("json_data").is_some()
        || args.get("markdown").is_some()
    {
        let (df, _) = load_primary_dataset(ctx, args).await?;
        let alias = sanitize_table_ident(&df.name);
        frames.push((alias, df));
    }
    Ok(frames)
}

async fn build_active_semantic_catalog(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<(SemanticCatalog, Vec<String>), ZDataError> {
    let cat_path = semantic_catalog_path(ctx);
    let mut catalog = tokio::task::spawn_blocking(move || SemanticCatalog::load_or_default(&cat_path))
        .await
        .map_err(|e| ZDataError::format(format!("load semantic catalog failed: {e}")))?;

    if let Some(ddl) = args.get("ddl").and_then(Value::as_str)
        && !ddl.trim().is_empty()
    {
        catalog.ingest_sql_ddl(ddl);
    }

    let frames = load_semantic_tables(ctx, args).await?;
    let loaded_aliases: Vec<String> = frames.iter().map(|(a, _)| a.clone()).collect();
    if !frames.is_empty() {
        catalog = tokio::task::spawn_blocking(move || {
            catalog.infer_foreign_keys_from_frames(&frames);
            catalog
        })
        .await
        .map_err(|e| ZDataError::format(format!("FK inference worker failed: {e}")))?;
    }
    Ok((catalog, loaded_aliases))
}

async fn handle_plan_joins(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (catalog, loaded_aliases) = build_active_semantic_catalog(ctx, args).await?;
    let mut requested: Vec<String> = args
        .get("requested_tables")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .unwrap_or_default();
    if requested.is_empty() {
        requested = loaded_aliases;
    }
    let table_count = catalog.tables.len();
    let fk_count = catalog.foreign_keys.len();
    let plan = tokio::task::spawn_blocking(move || catalog.plan_join_path(&requested))
        .await
        .map_err(|e| ZDataError::format(format!("join planner worker failed: {e}")))?;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "plan_joins",
            "tables_known": table_count,
            "foreign_keys_known": fk_count,
            "plan": plan,
        })
        .to_string(),
    ))
}

async fn handle_check_answerable(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (catalog, _) = build_active_semantic_catalog(ctx, args).await?;
    let question = args
        .get("question")
        .or_else(|| args.get("sql"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let concepts: Vec<String> = args
        .get("concepts")
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .unwrap_or_default();
    if question.trim().is_empty() && concepts.is_empty() {
        return Err(ZDataError::invalid_arg(
            "`check_answerable` requires `question` or non-empty `concepts`",
            "Pass `question: \"total revenue by region\"` and/or `concepts: [\"revenue\", \"region\"]`.",
        ));
    }
    let require_certified = args
        .get("require_certified")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let report = tokio::task::spawn_blocking(move || {
        catalog.check_answerable(&question, &concepts, require_certified)
    })
    .await
    .map_err(|e| ZDataError::format(format!("answerability worker failed: {e}")))?;

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "check_answerable",
            "report": report,
        })
        .to_string(),
    ))
}

async fn handle_certify_metric(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<ToolOutput, ZDataError> {
    let (mut catalog, _) = build_active_semantic_catalog(ctx, args).await?;
    let mut updated_metric: Option<CertifiedMetric> = None;
    let mut updated_term: Option<BusinessTerm> = None;
    let has_ddl = args
        .get("ddl")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());

    if let Some(name) = args
        .get("metric_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let expr = args
            .get("metric_expression")
            .or_else(|| args.get("sql"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZDataError::invalid_arg(
                    "`certify_metric` with `metric_name` requires `metric_expression`",
                    "Pass `metric_expression: \"SUM(orders.amount)\"`.",
                )
            })?;
        let status = args
            .get("metric_status")
            .and_then(Value::as_str)
            .map(MetricStatus::parse)
            .unwrap_or(MetricStatus::Certified);
        let tables: Vec<String> = args
            .get("metric_tables")
            .or_else(|| args.get("requested_tables"))
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default();
        let description = args
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let metric = CertifiedMetric {
            name: name.to_string(),
            expression: expr.to_string(),
            tables,
            description,
            status,
        };
        catalog.upsert_metric(metric.clone());
        updated_metric = Some(metric);
    }

    if let Some(term) = args
        .get("business_term")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mapped_table = args
            .get("mapped_table")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                ZDataError::invalid_arg(
                    "`business_term` requires `mapped_table`",
                    "Pass `mapped_table: \"orders\"` (and optional `mapped_column`).",
                )
            })?;
        let bt = BusinessTerm {
            term: term.to_string(),
            mapped_table: mapped_table.to_string(),
            mapped_column: args
                .get("mapped_column")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            synonyms: args
                .get("synonyms")
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
                .unwrap_or_default(),
        };
        catalog.upsert_business_term(bt.clone());
        updated_term = Some(bt);
    }

    if updated_metric.is_none() && updated_term.is_none() && !has_ddl && catalog.tables.is_empty() {
        return Err(ZDataError::invalid_arg(
            "`certify_metric` requires `metric_name`+`metric_expression`, `business_term`+`mapped_table`, `ddl`, or `tables`",
            "Register a certified metric, business term, or DDL schema in the persistent semantic catalog.",
        ));
    }

    let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
    let cat_path = semantic_catalog_path(ctx);
    let summary = json!({
        "tables": catalog.tables.len(),
        "foreign_keys": catalog.foreign_keys.len(),
        "metrics": catalog.metrics.len(),
        "business_terms": catalog.business_terms.len(),
    });
    if !dry_run {
        let save_path = cat_path.clone();
        tokio::task::spawn_blocking(move || catalog.save_atomic(&save_path))
            .await
            .map_err(|e| ZDataError::format(format!("save semantic catalog worker failed: {e}")))??;
    }

    Ok(ToolOutput::ok(
        json!({
            "success": true,
            "action": "certify_metric",
            "dry_run": dry_run,
            "catalog_path": format!("hub:{HUB_SUBDIR_ZDATA}/{ZDATA_SEMANTIC_CATALOG_FILE}"),
            "metric": updated_metric,
            "business_term": updated_term,
            "catalog_counts": summary,
        })
        .to_string(),
    ))
}

// ── Shared Loading, Normalization & Vault Export Helpers ─────────────────────

async fn load_primary_dataset(
    ctx: &ToolContext,
    args: &Value,
) -> std::result::Result<(DataFrame, String), ZDataError> {
    if let Some(raw_path) = args
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let resolved = resolve_input_path(ctx, raw_path)?;
        let display = format_display_rel_path(&resolved, &ctx.workspace_dir, &ctx.hub_dir, raw_path);
        let sheet = args
            .get("sheet")
            .or_else(|| args.get("table"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let df = tokio::task::spawn_blocking(move || {
            DataFrame::from_file(&resolved, sheet.as_deref())
        })
        .await
        .map_err(|e| ZDataError::format(format!("dataset load worker failed: {e}")))??;
        return Ok((df, display));
    }

    if let Some(csv) = args.get("csv").and_then(Value::as_str) {
        let bytes = csv.as_bytes().to_vec();
        let df = tokio::task::spawn_blocking(move || {
            DataFrame::from_csv_bytes(&bytes, "inline_csv", None, true)
        })
        .await
        .map_err(|e| ZDataError::format(format!("inline CSV parse failed: {e}")))??;
        return Ok((df, "<inline:csv>".to_string()));
    }

    if let Some(json_val) = args.get("json_data") {
        let serialized = match json_val {
            Value::String(s) => s.clone(),
            other => serde_json::to_string(other)
                .map_err(|e| ZDataError::format(format!("invalid inline json_data: {e}")))?,
        };
        let bytes = serialized.into_bytes();
        let df = tokio::task::spawn_blocking(move || {
            DataFrame::from_json_bytes(&bytes, "inline_json")
        })
        .await
        .map_err(|e| ZDataError::format(format!("inline JSON parse failed: {e}")))??;
        return Ok((df, "<inline:json>".to_string()));
    }

    if let Some(md) = args.get("markdown").and_then(Value::as_str) {
        let bytes = md.as_bytes().to_vec();
        let df = tokio::task::spawn_blocking(move || {
            DataFrame::from_markdown_bytes(&bytes, "inline_md")
        })
        .await
        .map_err(|e| ZDataError::format(format!("inline Markdown parse failed: {e}")))??;
        return Ok((df, "<inline:markdown>".to_string()));
    }

    Err(ZDataError::invalid_arg(
        "missing input dataset (`path`, `csv`, `json_data`, or `markdown`)",
        "Pass `path: \"data.csv\"` (or `.tsv`, `.json`, `.jsonl`, `.xlsx`, `.md`, `.sqlite`) or inline `csv` / `json_data`.",
    ))
}

fn resolve_input_path(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZDataError> {
    resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        raw,
        true,
    )
    .map_err(|e: ZenkoError| {
        ZDataError::invalid_arg(
            format!("input path `{raw}` rejected: {e}"),
            "Use a relative workspace path, `hub:<path>`, or `artifact:<path>`.",
        )
    })
}

fn resolve_output_path(ctx: &ToolContext, raw: &str) -> std::result::Result<PathBuf, ZDataError> {
    resolve_workspace_or_hub_path(&ctx.workspace_dir, &ctx.hub_dir, raw, false).map_err(
        |e: ZenkoError| {
            ZDataError::invalid_arg(
                format!("output path `{raw}` rejected: {e}"),
                "Use a relative workspace path or `hub:zdata/<filename>`.",
            )
        },
    )
}

fn infer_source_format(args: &Value) -> Option<DataFormat> {
    let path = args.get("path").and_then(Value::as_str)?;
    let ext = Path::new(path).extension().and_then(|e| e.to_str())?;
    DataFormat::from_str_or_ext(ext)
}

fn resolve_target_format(args: &Value, default_fmt: DataFormat) -> DataFormat {
    if let Some(raw) = args.get("format").and_then(Value::as_str)
        && let Some(f) = DataFormat::from_str_or_ext(raw)
    {
        return f;
    }
    if let Some(out) = args.get("output").and_then(Value::as_str)
        && let Some(ext) = Path::new(out).extension().and_then(|e| e.to_str())
        && let Some(f) = DataFormat::from_str_or_ext(ext)
    {
        return f;
    }
    default_fmt
}

fn default_vault_output(stem: &str, ext: &str) -> String {
    let ts = Utc::now().format("%Y%m%d_%H%M%S");
    let clean = sanitize_table_ident(stem);
    format!("hub:{HUB_SUBDIR_ZDATA}/{clean}_{ts}.{ext}")
}

async fn export_dataframe_to_disk(
    ctx: &ToolContext,
    args: &Value,
    df: &DataFrame,
    stem: &str,
    fmt: DataFormat,
) -> std::result::Result<(String, Option<String>, PathBuf, usize), ZDataError> {
    let theme = args
        .get("theme")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let df_clone = df.clone();
    let bytes = tokio::task::spawn_blocking(move || df_clone.export_bytes(fmt, theme.as_deref()))
        .await
        .map_err(|e| ZDataError::format(format!("export worker failed: {e}")))??;

    let raw_out = args
        .get("output")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_vault_output(stem, fmt.extension()));
    let out_path = resolve_output_path(ctx, &raw_out)?;
    let vault_ref = write_output_with_vault(ctx, args, &out_path, &bytes).await?;
    let display_out = format_display_rel_path(&out_path, &ctx.workspace_dir, &ctx.hub_dir, &raw_out);
    Ok((display_out, vault_ref, out_path, bytes.len()))
}

async fn write_output_with_vault(
    ctx: &ToolContext,
    args: &Value,
    out_path: &Path,
    bytes: &[u8],
) -> std::result::Result<Option<String>, ZDataError> {
    if let Some(parent) = out_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let is_symlink = tokio::fs::symlink_metadata(out_path)
        .await
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_symlink {
        return Err(ZDataError::invalid_arg(
            "refusing to overwrite symlink output path",
            "Write to a regular file path inside workspace or hub:zdata/.",
        ));
    }
    tokio::fs::write(out_path, bytes).await?;

    let save_to_vault = args
        .get("save_to_vault")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let vault_dir = ctx.hub_dir.join(HUB_SUBDIR_ZDATA);
    let file_name = out_path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("dataset.csv");

    if out_path.starts_with(&vault_dir) {
        let rel = out_path
            .strip_prefix(&vault_dir)
            .unwrap_or_else(|_| Path::new(file_name));
        return Ok(Some(format!("hub:{HUB_SUBDIR_ZDATA}/{}", rel.display())));
    }
    if !save_to_vault {
        return Ok(None);
    }

    let safe_name: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe_name.is_empty() || safe_name == "." || safe_name == ".." {
        return Ok(None);
    }
    if tokio::fs::create_dir_all(&vault_dir).await.is_ok()
        && let Ok(hub_canon) = std::fs::canonicalize(&ctx.hub_dir)
        && let Ok(vault_canon) = std::fs::canonicalize(&vault_dir)
        && vault_canon.starts_with(&hub_canon)
    {
        let vault_target = vault_canon.join(&safe_name);
        let target_is_symlink = tokio::fs::symlink_metadata(&vault_target)
            .await
            .is_ok_and(|m| m.file_type().is_symlink());
        if !target_is_symlink && tokio::fs::write(&vault_target, bytes).await.is_ok() {
            return Ok(Some(format!("hub:{HUB_SUBDIR_ZDATA}/{safe_name}")));
        }
    }
    Ok(None)
}

const TRANSFORM_OP_NAMES: &[&str] = &[
    "select",
    "drop",
    "rename",
    "cast",
    "fill_null",
    "drop_nulls",
    "dedup",
    "filter",
    "sort",
    "limit",
    "sample",
    "derive",
    "pivot",
    "redact_pii",
];

/// Normalizes ergonomic LLM/SLM aliases (`type`/`action` -> `op`, and `kind` -> `op` when it names
/// a `TransformOp` rather than `Derive`'s inner `kind: DeriveOp`).
fn normalize_transform_op(raw: &Value) -> Value {
    let mut cloned = raw.clone();
    if let Some(obj) = cloned.as_object_mut()
        && !obj.contains_key("op")
    {
        for alias in ["type", "action"] {
            if let Some(v) = obj.remove(alias) {
                obj.insert("op".into(), v);
                break;
            }
        }
        if !obj.contains_key("op")
            && let Some(kind_str) = obj.get("kind").and_then(Value::as_str)
            && TRANSFORM_OP_NAMES
                .iter()
                .any(|&n| n.eq_ignore_ascii_case(kind_str))
            && let Some(v) = obj.remove("kind")
        {
            obj.insert("op".into(), v);
        }
    }
    cloned
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio::sync::Notify;

    fn test_ctx(tmp: &Path) -> ToolContext {
        let ws = tmp.join("ws");
        let hub = tmp.join("hub");
        let data = tmp.join("data");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        ToolContext {
            workspace_dir: ws,
            hub_dir: hub,
            data_dir: data,
            session_id: "test_sess".into(),
            shell_timeout_secs: 30,
            auto_background_after_secs: 15,
            max_output_bytes: 65_536,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        }
    }

    #[tokio::test]
    async fn zdata_tool_end_to_end_pipeline_and_vault_mirroring() {
        let tmp = std::env::temp_dir().join(format!("zenko_zdata_tool_e2e_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let ctx = test_ctx(&tmp);
        let tool = ZDataTool::new();
        let cancel = CancellationToken::new();

        std::fs::write(
            ctx.workspace_dir.join("sales.csv"),
            "id,region,revenue,email\n1,US,100,alice@example.com\n2,EU,250,bob@example.org\n3,US,150,carol@example.net\n",
        )
        .unwrap();
        std::fs::write(
            ctx.workspace_dir.join("targets.json"),
            r#"[{"region":"US","target":200},{"region":"EU","target":300}]"#,
        )
        .unwrap();

        // 1. Profile
        let prof_out = tool
            .execute(&ctx, json!({"action": "profile", "path": "sales.csv"}), cancel.clone())
            .await
            .unwrap();
        assert!(!prof_out.is_error, "{}", prof_out.content);
        assert!(prof_out.content.contains("email"));

        // 2. Multi-table SQL join + export to XLSX with vault mirror
        let sql_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "query_sql",
                    "tables": {"sales": "sales.csv", "targets": "targets.json"},
                    "sql": "SELECT s.region, SUM(s.revenue) AS actual, t.target FROM sales s JOIN targets t ON s.region = t.region GROUP BY s.region ORDER BY actual DESC",
                    "output": "summary.xlsx"
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!sql_out.is_error, "{}", sql_out.content);
        assert!(ctx.workspace_dir.join("summary.xlsx").exists());
        assert!(ctx.hub_dir.join(HUB_SUBDIR_ZDATA).join("summary.xlsx").exists());

        // 3. list_tables on generated XLSX
        let sheets_out = tool
            .execute(&ctx, json!({"action": "list_tables", "path": "summary.xlsx"}), cancel.clone())
            .await
            .unwrap();
        assert!(!sheets_out.is_error, "{}", sheets_out.content);
        assert!(sheets_out.content.contains("xlsx_sheets"));

        // 4. Redact PII into default vault
        let pii_out = tool
            .execute(&ctx, json!({"action": "redact_pii", "path": "sales.csv", "mode": "mask"}), cancel.clone())
            .await
            .unwrap();
        assert!(!pii_out.is_error, "{}", pii_out.content);
        assert!(pii_out.content.contains("***@example.com"));

        // 5. Transform with `kind` alias normalized to `op`
        let etl_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "transform",
                    "path": "sales.csv",
                    "ops": [
                        {"kind": "filter", "column": "region", "operator": "eq", "value": "US"},
                        {"op": "derive", "name": "net", "kind": "mul", "column": "revenue", "constant": 0.8}
                    ]
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!etl_out.is_error, "{}", etl_out.content);
        assert!(etl_out.content.contains("\"rows_after\":2"));

        // 6. Wave 2 fileless A/B calculator + OLS regression + K-Means export
        let ab_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "ab_test",
                    "control_conversions": 120,
                    "control_total": 1000,
                    "treatment_conversions": 175,
                    "treatment_total": 1000
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!ab_out.is_error, "{}", ab_out.content);
        assert!(ab_out.content.contains("statistically_significant_increase"));

        let cl_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "cluster",
                    "csv": "x,y\n0,0\n0.1,0.1\n0.2,0\n10,10\n10.1,9.9\n9.9,10.1\n",
                    "output": "clustered.csv"
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!cl_out.is_error, "{}", cl_out.content);
        assert!(ctx.workspace_dir.join("clustered.csv").exists());
        assert!(ctx.hub_dir.join(HUB_SUBDIR_ZDATA).join("clustered.csv").exists());

        // 7. Wave 3 1-click Trifecta BI Bridge (`visualize` PNG + `build_report` PDF & PPTX)
        let vis_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "visualize",
                    "path": "sales.csv",
                    "chart_type": "kpi_dashboard",
                    "x_column": "region",
                    "y_columns": ["revenue"],
                    "output": "sales_dash.png"
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!vis_out.is_error, "{}", vis_out.content);
        assert!(ctx.workspace_dir.join("sales_dash.png").exists());
        assert!(ctx.hub_dir.join(HUB_SUBDIR_ZDATA).join("sales_dash.png").exists());

        let rep_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "build_report",
                    "path": "sales.csv",
                    "format": "pdf",
                    "output": "sales_brief.pdf"
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!rep_out.is_error, "{}", rep_out.content);
        assert!(ctx.workspace_dir.join("sales_brief.pdf").exists());
        assert!(ctx.hub_dir.join(HUB_SUBDIR_ZDATA).join("sales_brief.pdf").exists());

        // 8. Wave 5 Semantic SQL Layer (`certify_metric`, `plan_joins`, `check_answerable`)
        let ddl = "CREATE TABLE customers (id INT PRIMARY KEY, name TEXT);
                   CREATE TABLE orders (id INT PRIMARY KEY, customer_id INT REFERENCES customers(id), total REAL);
                   CREATE TABLE refunds (id INT PRIMARY KEY, customer_id INT REFERENCES customers(id), amount REAL);";
        let cert_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "certify_metric",
                    "ddl": ddl,
                    "metric_name": "net_revenue",
                    "metric_expression": "SUM(orders.total) - SUM(refunds.amount)",
                    "metric_status": "certified",
                    "metric_tables": ["orders", "refunds"]
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!cert_out.is_error, "{}", cert_out.content);
        assert!(ctx.hub_dir.join(HUB_SUBDIR_ZDATA).join(ZDATA_SEMANTIC_CATALOG_FILE).exists());

        let plan_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "plan_joins",
                    "requested_tables": ["customers", "orders", "refunds"]
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!plan_out.is_error, "{}", plan_out.content);
        assert!(plan_out.content.contains("fan_out_trap"));

        let gate_out = tool
            .execute(
                &ctx,
                json!({
                    "action": "check_answerable",
                    "question": "Compare net_revenue across customers",
                    "require_certified": true
                }),
                cancel.clone(),
            )
            .await
            .unwrap();
        assert!(!gate_out.is_error, "{}", gate_out.content);
        assert!(gate_out.content.contains("\"verdict\":\"answerable\""));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
