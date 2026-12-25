//! Zenko ZData — 100% Pure-Rust Local Data Science, Multi-File SQL Analytics,
//! Statistical Profiling, Deterministic PII Redaction & Declarative ETL Engine.
//!
//! Zero external Python/Node runtimes, zero regex, zero production `.unwrap()`/`.expect()`/`panic!`.

pub mod bi_bridge;
pub mod constants;
pub mod error;
pub mod frame;
pub mod pii;
pub mod profile;
pub mod semantic_layer;
pub mod sql;
pub mod stats;
pub mod transform;

pub use bi_bridge::{
    BiReportFormat, BiReportReceipt, BiReportSpec, VisualizeChartType, VisualizeOutputFormat,
    VisualizeReceipt, VisualizeSpec, build_bi_report, visualize_dataframe,
};

pub use constants::{
    DEFAULT_ANOMALY_THRESHOLD, DEFAULT_CLUSTER_MAX_ITERS, DEFAULT_FORECAST_HORIZON,
    DEFAULT_HISTOGRAM_BINS, DEFAULT_IQR_MULTIPLIER, DEFAULT_PREVIEW_ROWS, DEFAULT_ROLLING_WINDOW,
    DEFAULT_SIGNIFICANCE_ALPHA, DEFAULT_TOP_K_VALUES, DataFormat, MAX_ANOMALY_REPORT_ROWS,
    MAX_CLUSTER_K, MAX_COHORT_PERIODS, MAX_CORRELATION_COLS, MAX_DATA_COLS, MAX_DATA_FILE_BYTES,
    MAX_DATA_ROWS, MAX_FORECAST_HORIZON, MAX_PREVIEW_ROWS, MAX_REGRESSION_FEATURES,
    MAX_SQL_RESULT_ROWS, MAX_SQL_STEPS, SUPPORTED_DATA_FORMATS,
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
pub use semantic_layer::{
    AnswerabilityReport, AnswerabilityVerdict, BusinessTerm, CertifiedMetric, ForeignKeyEdge,
    JoinCardinality, JoinPlanReport, JoinWarning, JoinWarningKind, MetricStatus, PlannedJoinStep,
    SemanticCatalog, TableSchemaRecord,
};
pub use sql::{execute_sql_on_tables, load_dataframe_into_sqlite, validate_readonly_sql};
pub use stats::{
    AbTestMethod, AbTestReport, AnomalyEntry, AnomalyMethod, AnomalyReport, ClusterProfile,
    ClusterReport, CohortFunnelReport, CohortRetentionRow, CorrelationMethod, CorrelationPair,
    CorrelationReport, FeatureCoefficient, ForecastModelKind, ForecastPoint, ForecastReport,
    FunnelStepResult, GroupSummary, RegressionPrediction, RegressionReport, ab_test_dataframe,
    ab_test_proportions, analyze_cohort_retention, analyze_funnel, compute_correlation_matrix,
    detect_anomalies, f_upper_tail_p, forecast_series, kmeans_cluster, normal_cdf, normal_inv_cdf,
    normal_two_tailed_p, ols_regress, student_t_critical, student_t_two_tailed_p,
};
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

        // Single-table ergonomic `FROM data` real table (supports native `rowid`!) AND filename stem view
        let (single_res, _) = execute_sql_on_tables(
            &[("orders".into(), orders.clone())],
            "SELECT COUNT(*) AS cnt, SUM(amount) AS total, MAX(rowid) AS max_rid FROM data",
            Some(10),
        )
        .unwrap();
        assert_eq!(single_res.column("cnt").unwrap().values[0].as_i64(), Some(3));
        assert_eq!(single_res.column("total").unwrap().values[0].as_f64(), Some(500.0));
        assert_eq!(single_res.column("max_rid").unwrap().values[0].as_i64(), Some(3));

        let (stem_res, _) = execute_sql_on_tables(
            &[("orders".into(), orders)],
            "SELECT COUNT(*) AS cnt FROM orders",
            Some(10),
        )
        .unwrap();
        assert_eq!(stem_res.column("cnt").unwrap().values[0].as_i64(), Some(3));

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

    #[test]
    fn stats_correlation_anomalies_and_ols_regression() {
        // Perfect linear relationship y = 5 + 2*x1 - 3*x2 + tiny deterministic jitter
        let mut csv = String::from("id,x1,x2,y\n");
        let jitter = [0.1, -0.1, 0.05, -0.05, 0.08, -0.08, 0.02, -0.02, 0.04, -0.04, 0.06, -0.06];
        for i in 0..12 {
            let x1 = (i + 1) as f64;
            let x2 = ((i % 4) + 1) as f64;
            let y = 5.0 + 2.0 * x1 - 3.0 * x2 + jitter[i];
            csv.push_str(&format!("{i},{x1},{x2},{y:.4}\n"));
        }
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "reg", None, true).unwrap();

        // Pearson & Spearman correlation (y = 5 + 2*x1 - 3*x2 -> true marginal r(x1,y) ~ 0.88)
        let corr = compute_correlation_matrix(&df, Some(&["x1".into(), "y".into()]), CorrelationMethod::Pearson, 5).unwrap();
        assert!(corr.top_pairs[0].r > 0.80);
        assert!(corr.top_pairs[0].p_value < 0.01);
        let spearman = compute_correlation_matrix(&df, Some(&["x1".into(), "y".into()]), CorrelationMethod::Spearman, 5).unwrap();
        assert!(spearman.top_pairs[0].r > 0.75);

        // OLS Multiple Linear Regression via Householder QR + prediction interval
        let reg = ols_regress(
            &df,
            "y",
            &["x1".into(), "x2".into()],
            Some(&[json!({"x1": 10.0, "x2": 2.0})]),
        )
        .unwrap();
        assert!(reg.r_squared > 0.999);
        assert!((reg.coefficients[0].coefficient - 5.0).abs() < 0.1);
        assert!((reg.coefficients[1].coefficient - 2.0).abs() < 0.05);
        assert!((reg.coefficients[2].coefficient + 3.0).abs() < 0.05);
        assert!(reg.coefficients[1].significant_05);
        assert_eq!(reg.predictions.len(), 1);
        // Expected 5 + 20 - 6 = 19.0
        assert!((reg.predictions[0].predicted - 19.0).abs() < 0.2);
        assert!(reg.predictions[0].lower_95 < reg.predictions[0].predicted);
        assert!(reg.predictions[0].upper_95 > reg.predictions[0].predicted);

        // Anomaly detection (MAD, IQR, RollingZscore)
        let anom_csv = "day,latency_ms\n\
                        d1,100\nd2,102\nd3,98\nd4,101\nd5,99\nd6,103\nd7,97\nd8,100\nd9,450\nd10,101\n";
        let anom_df = DataFrame::from_csv_bytes(anom_csv.as_bytes(), "lat", None, true).unwrap();
        let mad = detect_anomalies(&anom_df, "latency_ms", AnomalyMethod::Mad, None, None, Some("day"), 10).unwrap();
        assert_eq!(mad.anomaly_count, 1);
        assert_eq!(mad.anomalies[0].label.as_deref(), Some("d9"));
        let iqr = detect_anomalies(&anom_df, "latency_ms", AnomalyMethod::Iqr, None, None, Some("day"), 10).unwrap();
        assert_eq!(iqr.anomaly_count, 1);
        let roll = detect_anomalies(&anom_df, "latency_ms", AnomalyMethod::RollingZscore, Some(3.0), Some(6), Some("day"), 10).unwrap();
        assert_eq!(roll.anomaly_count, 1);
        assert_eq!(roll.anomalies[0].label.as_deref(), Some("d9"));
    }

    #[test]
    fn stats_ab_testing_forecasting_clustering_and_cohort_funnel() {
        // 1. Two-proportion Z-test (clear significant winner: 10% vs 15% on n=1000)
        let prop = ab_test_proportions("control", 100, 1000, "variant", 150, 1000, None).unwrap();
        assert!(prop.significant);
        assert_eq!(prop.verdict, "statistically_significant_increase");
        assert!(prop.p_value < 0.001);
        assert!((prop.relative_lift_pct.unwrap() - 50.0).abs() < 0.1);

        // 2. Welch t-test & Mann-Whitney U on continuous DataFrame
        let ab_csv = "group,rev\n\
                      A,10\nA,11\nA,9\nA,10\nA,12\nA,10\nA,9\nA,11\n\
                      B,18\nB,20\nB,19\nB,21\nB,17\nB,22\nB,19\nB,20\n";
        let ab_df = DataFrame::from_csv_bytes(ab_csv.as_bytes(), "exp", None, true).unwrap();
        let welch = ab_test_dataframe(&ab_df, "group", "rev", Some("A"), Some("B"), AbTestMethod::WelchT, None).unwrap();
        assert!(welch.significant);
        assert!(welch.p_value < 0.001);
        let mwu = ab_test_dataframe(&ab_df, "group", "rev", Some("A"), Some("B"), AbTestMethod::MannWhitneyU, None).unwrap();
        assert!(mwu.significant);

        // 3. Holt-Winters seasonal forecasting with monthly ISO date extrapolation
        let mut ts_csv = String::from("date,sales\n");
        let seasonal = [10.0, 20.0, 35.0, 15.0];
        for i in 0..16 {
            let year = 2024 + (i / 12);
            let month = (i % 12) + 1;
            let val = 100.0 + (i as f64) * 5.0 + seasonal[i % 4];
            ts_csv.push_str(&format!("{year:04}-{month:02}-01,{val:.2}\n"));
        }
        let ts_df = DataFrame::from_csv_bytes(ts_csv.as_bytes(), "ts", None, true).unwrap();
        let fc = forecast_series(&ts_df, "sales", Some("date"), Some(4), ForecastModelKind::Auto, Some(4)).unwrap();
        assert_eq!(fc.forecast.len(), 4);
        assert_eq!(fc.trend_direction, "upward");
        assert_eq!(fc.forecast[0].date.as_deref(), Some("2025-05-01"));
        assert!(fc.forecast[0].lower_95 < fc.forecast[0].point);
        assert!(fc.forecast[0].upper_95 > fc.forecast[0].point);

        // 4. Deterministic K-Means++ clustering with auto-K selection
        let cl_csv = "x,y\n\
                      0,0\n0.2,0.1\n-0.1,0.2\n0.1,-0.1\n\
                      10,10\n10.2,9.9\n9.8,10.1\n10.1,10.2\n\
                      0,10\n0.1,9.8\n-0.2,10.1\n0.2,10.2\n";
        let cl_df = DataFrame::from_csv_bytes(cl_csv.as_bytes(), "pts", None, true).unwrap();
        let (cl_rep, labeled) = kmeans_cluster(&cl_df, None, None, 42, None).unwrap();
        assert_eq!(cl_rep.k, 3);
        assert!(cl_rep.auto_k_selected);
        assert!(cl_rep.silhouette_score > 0.85);
        assert!(labeled.column("cluster_id").is_ok());

        // 5. Funnel & Cohort Retention
        let fun_csv = "user,event,date\n\
                       u1,visit,2026-01-05\nu1,signup,2026-01-06\nu1,paid,2026-02-10\n\
                       u2,visit,2026-01-08\nu2,signup,2026-01-09\n\
                       u3,visit,2026-02-02\nu3,signup,2026-02-03\nu3,paid,2026-03-04\n";
        let fun_df = DataFrame::from_csv_bytes(fun_csv.as_bytes(), "events", None, true).unwrap();
        let funnel = analyze_funnel(
            &fun_df,
            "event",
            &["visit".into(), "signup".into(), "paid".into()],
            Some("user"),
        )
        .unwrap();
        if let CohortFunnelReport::Funnel { steps, .. } = funnel {
            assert_eq!(steps[0].users, 3);
            assert_eq!(steps[1].users, 3);
            assert_eq!(steps[2].users, 2);
        } else {
            panic!("expected funnel report");
        }

        let cohort = analyze_cohort_retention(&fun_df, "user", "date", Some("month")).unwrap();
        if let CohortFunnelReport::Cohort { cohorts, .. } = cohort {
            assert_eq!(cohorts.len(), 2);
            assert_eq!(cohorts[0].cohort, "2026-01");
            assert_eq!(cohorts[0].cohort_size, 2);
            assert_eq!(cohorts[0].retained_counts[1], 1); // u1 active in 2026-02 (50%)
        } else {
            panic!("expected cohort report");
        }
    }

    #[test]
    fn bi_bridge_visualize_studio_and_zcraft_executive_reports() {
        let csv = "month,region,revenue,profit\n\
                   2026-01-01,US,12000,4100\n\
                   2026-02-01,US,13500,4600\n\
                   2026-03-01,US,15200,5400\n\
                   2026-04-01,EU,16800,6100\n\
                   2026-05-01,EU,18400,6800\n\
                   2026-06-01,APAC,21000,7900\n";
        let df = DataFrame::from_csv_bytes(csv.as_bytes(), "q1_sales", None, true).unwrap();

        // 1. ZData -> ZStudio PNG & SVG & Forecast Chart
        let (png_bytes, png_rec) = visualize_dataframe(
            &df,
            &VisualizeSpec {
                chart_type: VisualizeChartType::KpiDashboard,
                format: VisualizeOutputFormat::Png,
                x_column: Some("region".into()),
                y_columns: vec!["revenue".into(), "profit".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG"));
        assert_eq!(png_rec.categories_plotted, 3);

        let (svg_bytes, _) = visualize_dataframe(
            &df,
            &VisualizeSpec {
                chart_type: VisualizeChartType::ForecastChart,
                format: VisualizeOutputFormat::Svg,
                x_column: Some("month".into()),
                y_columns: vec!["revenue".into()],
                horizon: Some(3),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&svg_bytes).contains("<svg"));

        // 2. ZData -> ZCraft Executive Reports (PDF, PPTX, DOCX, XLSX, MD)
        let (pdf_bytes, pdf_rec) = build_bi_report(
            &df,
            &BiReportSpec {
                format: BiReportFormat::Pdf,
                include_forecast: Some(true),
                forecast_column: Some("revenue".into()),
                forecast_horizon: Some(3),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        assert!(pdf_rec.pages.unwrap_or(0) >= 1);
        assert_eq!(pdf_rec.forecast_steps, 3);

        let (pptx_bytes, pptx_rec) = build_bi_report(
            &df,
            &BiReportSpec {
                format: BiReportFormat::Pptx,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(pptx_bytes.starts_with(b"PK"));
        assert!(pptx_rec.slide_count.unwrap_or(0) >= 4);

        let (docx_bytes, _) = build_bi_report(
            &df,
            &BiReportSpec {
                format: BiReportFormat::Docx,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(docx_bytes.starts_with(b"PK"));

        let (xlsx_bytes, xlsx_rec) = build_bi_report(
            &df,
            &BiReportSpec {
                format: BiReportFormat::Xlsx,
                include_forecast: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(xlsx_bytes.starts_with(b"PK"));
        assert!(xlsx_rec.sheet_count.unwrap_or(0) >= 3);

        let (md_bytes, _) = build_bi_report(
            &df,
            &BiReportSpec {
                format: BiReportFormat::Markdown,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&md_bytes).contains("## Statistical Profile"));

        // 3. ZData -> ZStudio Animated MP4 with built-in pure-Rust `warm_ambient` soundtrack
        let (mp4_bytes, mp4_rec) = visualize_dataframe(
            &df,
            &VisualizeSpec {
                chart_type: VisualizeChartType::Column,
                format: VisualizeOutputFormat::Mp4,
                x_column: Some("region".into()),
                y_columns: vec!["revenue".into()],
                width: Some(480),
                height: Some(320),
                fps: Some(8),
                soundtrack: Some("warm_ambient".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(mp4_bytes.len() > 2_000);
        assert!(mp4_rec.duration_sec.unwrap_or(0.0) > 4.0);
        if zenko_zstudio::ffmpeg_is_available() {
            assert!(mp4_rec.has_audio, "MP4 with warm_ambient soundtrack must mux audio");
        }
    }
}
