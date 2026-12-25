//! Centralized constants, safety bounds, and declarative tables for Zenko ZData
//! (zero scattered magic strings/numbers).

/// Hard memory & runtime safety bounds for low-RAM execution.
pub const MAX_DATA_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_DATA_ROWS: usize = 250_000;
pub const MAX_DATA_COLS: usize = 512;
pub const MAX_SQL_RESULT_ROWS: usize = 50_000;
pub const MAX_SQL_STEPS: i32 = 5_000_000;
pub const DEFAULT_PREVIEW_ROWS: usize = 20;
pub const MAX_PREVIEW_ROWS: usize = 100;
pub const MAX_JSON_FLATTEN_DEPTH: usize = 4;
pub const DEFAULT_TOP_K_VALUES: usize = 8;
pub const DEFAULT_HISTOGRAM_BINS: usize = 10;
pub const SQLITE_TEMP_CACHE_KIB: i64 = -16_384; // 16 MiB bounded SQLite page cache

/// Statistical modeling & ML safety bounds (Wave 2).
pub const DEFAULT_ANOMALY_THRESHOLD: f64 = 3.5;
pub const DEFAULT_IQR_MULTIPLIER: f64 = 1.5;
pub const DEFAULT_ROLLING_WINDOW: usize = 7;
pub const MAX_ANOMALY_REPORT_ROWS: usize = 100;
pub const MAX_REGRESSION_FEATURES: usize = 32;
pub const MAX_CORRELATION_COLS: usize = 48;
pub const MAX_FORECAST_HORIZON: usize = 365;
pub const DEFAULT_FORECAST_HORIZON: usize = 12;
pub const MAX_CLUSTER_K: usize = 16;
pub const DEFAULT_CLUSTER_MAX_ITERS: usize = 100;
pub const MAX_SILHOUETTE_SAMPLE: usize = 1_500;
pub const DEFAULT_SIGNIFICANCE_ALPHA: f64 = 0.05;
pub const MAX_COHORT_PERIODS: usize = 36;
/// Minimum uniqueness ratio required to treat an ID column as unique/PK during FK inference.
pub const FK_UNIQUE_RATIO_THRESHOLD: f64 = 0.90;

/// Supported tabular file formats for ZData import/export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataFormat {
    Csv,
    Tsv,
    Json,
    Jsonl,
    Xlsx,
    Markdown,
    Sqlite,
}

impl DataFormat {
    pub fn from_str_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "tsv" | "tab" => Some(Self::Tsv),
            "json" => Some(Self::Json),
            "jsonl" | "ndjson" => Some(Self::Jsonl),
            "xlsx" | "xlsm" => Some(Self::Xlsx),
            "md" | "markdown" => Some(Self::Markdown),
            "sqlite" | "sqlite3" | "db" => Some(Self::Sqlite),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Xlsx => "xlsx",
            Self::Markdown => "md",
            Self::Sqlite => "sqlite",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv",
            Self::Tsv => "text/tab-separated-values",
            Self::Json => "application/json",
            Self::Jsonl => "application/x-ndjson",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Markdown => "text/markdown",
            Self::Sqlite => "application/vnd.sqlite3",
        }
    }
}

pub const SUPPORTED_DATA_FORMATS: &[&str] = &[
    "csv", "tsv", "json", "jsonl", "xlsx", "md", "sqlite",
];

/// Recognized null sentinel tokens during CSV/TSV/Markdown type inference.
pub const NULL_SENTINELS: &[&str] = &["", "null", "nil", "none", "na", "n/a", "nan", "-"];

/// Common wrapper keys containing row arrays in API/export JSON payloads.
pub const JSON_ROW_ARRAY_KEYS: &[&str] = &[
    "data", "rows", "items", "records", "results", "entries", "values",
];

/// Forbidden mutating SQL leading keywords for strict read-only query mode.
pub const SQL_FORBIDDEN_KEYWORDS: &[&str] = &[
    "ATTACH",
    "DETACH",
    "DROP",
    "ALTER",
    "DELETE",
    "UPDATE",
    "INSERT",
    "REPLACE",
    "CREATE",
    "VACUUM",
    "REINDEX",
    "PRAGMA",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
];

/// Recognized high-confidence secret/API key prefixes for zero-regex PII scanning.
pub const SECRET_TOKEN_PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "pk_live_", "ghp_", "gho_", "ghu_", "ghs_", "github_pat_",
    "AKIA", "ASIA", "xoxb-", "xoxp-", "xoxa-", "AIza", "ya29.",
];
