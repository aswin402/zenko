//! Zenko ZData Wave 3 — 1-Click Pure-Rust Productivity Trifecta BI Bridge
//! (`ZData -> ZStudio` Charts/KPI Dashboards/Animated Videos & `ZData -> ZCraft` Executive PDF/PPTX/DOCX/XLSX/MD Reports).
//!
//! Zero external crates beyond workspace `zenko-zcraft` & `zenko-zstudio`, zero Python, zero regex,
//! zero production `.unwrap()`/`.expect()`/`panic!`.

use crate::error::{ZDataError, ZDataResult};
use crate::frame::{DataFrame, DataType, format_clean_f64};
use crate::profile::{DatasetProfile, profile_dataframe};
use crate::stats::{
    AnomalyMethod, AnomalyReport, CorrelationMethod, CorrelationReport, ForecastModelKind,
    ForecastReport, compute_correlation_matrix, detect_anomalies, forecast_series,
};
use crate::transform::PivotAggOp;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use zenko_zcraft::charts::{ChartKind, ChartSeries, ChartSpec};
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, DEFAULT_PRINT_THEME_ID};
use zenko_zcraft::ir::{CellAlign, ZCraftBlock};
use zenko_zcraft::pdf::{PdfCreateSpec, build_pdf_bytes};
use zenko_zcraft::sheets::{SheetSpec, XlsxCreateSpec, build_xlsx_bytes};
use zenko_zcraft::slides::{
    PptxCreateSpec, SlideLayoutKind, SlideMetric, SlideSpec, SlideTableSpec, SlideTransitionKind,
    build_pptx_bytes,
};
use zenko_zcraft::word::{DocxCreateSpec, build_docx_bytes};
use zenko_zstudio::audio_dsp::{
    DEFAULT_STUDIO_AUDIO_RATE, SoundtrackKind, synthesize_soundtrack_wav,
};
use zenko_zstudio::constants::{
    StudioAnimFormat, StudioImageFormat, StudioVideoFormat, VideoEncoderMode,
};
use zenko_zstudio::encode_anim::render_studio_animation;
use zenko_zstudio::encode_video::render_studio_video;
use zenko_zstudio::scene::{
    BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, PaintSpec, SceneNode, StudioCanvasSpec,
    TextAlign,
};
use zenko_zstudio::timeline::{
    EntrancePreset, MotionSceneSpec, SceneTransitionKind, StudioMotionSpec,
};
use zenko_zstudio::render_studio_scene;

// ── Visualize (`ZData -> ZStudio`) ───────────────────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualizeChartType {
    #[default]
    Auto,
    Column,
    Bar,
    Line,
    Area,
    Pie,
    KpiDashboard,
    ForecastChart,
}

impl VisualizeChartType {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or("auto").trim().to_ascii_lowercase().as_str() {
            "column" | "col" | "vertical_bar" => Self::Column,
            "bar" | "horizontal_bar" => Self::Bar,
            "line" | "trend" => Self::Line,
            "area" => Self::Area,
            "pie" | "donut" => Self::Pie,
            "kpi" | "kpi_dashboard" | "dashboard" => Self::KpiDashboard,
            "forecast" | "forecast_chart" => Self::ForecastChart,
            _ => Self::Auto,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Column => "column",
            Self::Bar => "bar",
            Self::Line => "line",
            Self::Area => "area",
            Self::Pie => "pie",
            Self::KpiDashboard => "kpi_dashboard",
            Self::ForecastChart => "forecast_chart",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualizeOutputFormat {
    #[default]
    Png,
    Webp,
    Svg,
    Pdf,
    Gif,
    Mp4,
    Webm,
}

impl VisualizeOutputFormat {
    pub fn from_str_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            "svg" => Some(Self::Svg),
            "pdf" => Some(Self::Pdf),
            "gif" => Some(Self::Gif),
            "mp4" => Some(Self::Mp4),
            "webm" => Some(Self::Webm),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Svg => "image/svg+xml",
            Self::Pdf => "application/pdf",
            Self::Gif => "image/gif",
            Self::Mp4 => "video/mp4",
            Self::Webm => "video/webm",
        }
    }

    pub const fn is_motion(self) -> bool {
        matches!(self, Self::Gif | Self::Mp4 | Self::Webm)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VisualizeSpec {
    #[serde(default)]
    pub chart_type: VisualizeChartType,
    #[serde(default)]
    pub format: VisualizeOutputFormat,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub x_column: Option<String>,
    #[serde(default)]
    pub y_columns: Vec<String>,
    #[serde(default)]
    pub agg: PivotAggOp,
    #[serde(default)]
    pub max_categories: Option<usize>,
    #[serde(default)]
    pub horizon: Option<usize>,
    #[serde(default)]
    pub season_length: Option<usize>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u16>,
    #[serde(default)]
    pub soundtrack: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualizeReceipt {
    pub chart_type: String,
    pub format: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub x_column: String,
    pub y_columns: Vec<String>,
    pub categories_plotted: usize,
    pub bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u16>,
    #[serde(default)]
    pub has_audio: bool,
}

/// Compiles `df` directly into a publication-grade 60/30/10 ZStudio visual (`PNG`, `WebP`, `SVG`,
/// Vector `PDF`) or animated data story (`GIF`, `MP4`, `WebM`) in one pure-Rust pass.
pub fn visualize_dataframe(
    df: &DataFrame,
    spec: &VisualizeSpec,
) -> ZDataResult<(Vec<u8>, VisualizeReceipt)> {
    if df.nrows == 0 || df.ncols() == 0 {
        return Err(ZDataError::format("cannot visualize an empty dataset"));
    }

    let profile = profile_dataframe(df);
    let theme_id = spec
        .theme
        .clone()
        .unwrap_or_else(|| DEFAULT_DECK_THEME_ID.to_string());
    let title = spec
        .title
        .clone()
        .unwrap_or_else(|| format!("{} — Data Insights", humanize_ident(&df.name)));

    let (chart_spec, x_label, y_labels, effective_kind, extra_subtitle) =
        build_chart_from_dataframe(df, spec)?;

    let subtitle = spec.subtitle.clone().unwrap_or_else(|| {
        extra_subtitle.unwrap_or_else(|| {
            format!(
                "{} rows · {} columns · {} plotted",
                df.nrows,
                df.ncols(),
                chart_spec.categories.len()
            )
        })
    });

    let kpi_tiles = build_kpi_tiles(df, &profile, &y_labels);
    let root_node = build_studio_visual_tree(
        &title,
        &subtitle,
        effective_kind,
        kpi_tiles.clone(),
        chart_spec.clone(),
    );

    let (w, h) = resolve_visual_dims(spec);
    if spec.format.is_motion() {
        let fps = spec.fps.unwrap_or(20).clamp(6, 30);
        // Scene 1: Executive KPI Headline card; Scene 2: Full Data Chart Reveal
        let scene1_root = build_motion_kpi_intro_tree(&title, &subtitle, kpi_tiles);
        let motion_spec = StudioMotionSpec {
            width: Some(w),
            height: Some(h),
            fps: Some(fps),
            theme: Some(theme_id),
            title: Some(title),
            background: Some(BackgroundSpec::Solid {
                color: "bg".into(),
            }),
            padding: Some(40.0),
            auto_sfx: false,
            scenes: vec![
                MotionSceneSpec {
                    id: Some("kpi_intro".into()),
                    duration_sec: Some(2.2),
                    root: Some(scene1_root),
                    entrance: EntrancePreset::StaggerChildren,
                    transition_in: SceneTransitionKind::Cut,
                    ..Default::default()
                },
                MotionSceneSpec {
                    id: Some("chart_reveal".into()),
                    duration_sec: Some(3.2),
                    root: Some(root_node),
                    entrance: EntrancePreset::FadeUp,
                    transition_in: SceneTransitionKind::Crossfade,
                    transition_sec: Some(0.5),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let (bytes, dur_sec, has_audio) = match spec.format {
            VisualizeOutputFormat::Gif => {
                let (b, rec) = render_studio_animation(&motion_spec, StudioAnimFormat::Gif)
                    .map_err(|e| ZDataError::format(format!("ZStudio GIF render failed: {e}")))?;
                (b, rec.duration_sec, false)
            }
            VisualizeOutputFormat::Mp4 | VisualizeOutputFormat::Webm => {
                let vfmt = if spec.format == VisualizeOutputFormat::Webm {
                    StudioVideoFormat::Webm
                } else {
                    StudioVideoFormat::Mp4
                };
                let audio_wav = spec
                    .soundtrack
                    .as_deref()
                    .and_then(SoundtrackKind::parse)
                    .map(|kind| {
                        synthesize_soundtrack_wav(kind, 6.0, DEFAULT_STUDIO_AUDIO_RATE, 42)
                    });
                let (b, rec) = render_studio_video(
                    &motion_spec,
                    vfmt,
                    VideoEncoderMode::Auto,
                    audio_wav.as_deref(),
                )
                .map_err(|e| ZDataError::format(format!("ZStudio video render failed: {e}")))?;
                (b, rec.duration_sec, rec.has_audio)
            }
            _ => unreachable!(),
        };

        let receipt = VisualizeReceipt {
            chart_type: effective_kind.as_str().to_string(),
            format: spec.format.extension().to_string(),
            mime_type: spec.format.mime_type().to_string(),
            width: w,
            height: h,
            x_column: x_label,
            y_columns: y_labels,
            categories_plotted: chart_spec.categories.len(),
            bytes: bytes.len(),
            duration_sec: Some(dur_sec as f32),
            fps: Some(fps),
            has_audio,
        };
        return Ok((bytes, receipt));
    }

    let canvas = StudioCanvasSpec {
        preset: spec.preset.clone(),
        width: Some(w),
        height: Some(h),
        theme: Some(theme_id),
        title: Some(title),
        background: Some(BackgroundSpec::Solid {
            color: "bg".into(),
        }),
        padding: Some(40.0),
        root: Some(root_node),
        layers: Vec::new(),
        ..Default::default()
    };

    let img_fmt = match spec.format {
        VisualizeOutputFormat::Png => StudioImageFormat::Png,
        VisualizeOutputFormat::Webp => StudioImageFormat::Webp,
        VisualizeOutputFormat::Svg => StudioImageFormat::Svg,
        VisualizeOutputFormat::Pdf => StudioImageFormat::Pdf,
        _ => StudioImageFormat::Png,
    };
    let (bytes, render_rec) = render_studio_scene(&canvas, img_fmt)
        .map_err(|e| ZDataError::format(format!("ZStudio render failed: {e}")))?;

    let receipt = VisualizeReceipt {
        chart_type: effective_kind.as_str().to_string(),
        format: spec.format.extension().to_string(),
        mime_type: spec.format.mime_type().to_string(),
        width: render_rec.width,
        height: render_rec.height,
        x_column: x_label,
        y_columns: y_labels,
        categories_plotted: chart_spec.categories.len(),
        bytes: bytes.len(),
        duration_sec: None,
        fps: None,
        has_audio: false,
    };
    Ok((bytes, receipt))
}

// ── Build Executive BI Report (`ZData -> ZCraft`) ────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiReportFormat {
    #[default]
    Pdf,
    Pptx,
    Docx,
    Xlsx,
    Markdown,
}

impl BiReportFormat {
    pub fn from_str_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "pptx" | "ppt" => Some(Self::Pptx),
            "docx" | "doc" => Some(Self::Docx),
            "xlsx" | "xls" => Some(Self::Xlsx),
            "md" | "markdown" => Some(Self::Markdown),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Pptx => "pptx",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Markdown => "md",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Markdown => "text/markdown",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BiReportSpec {
    #[serde(default)]
    pub format: BiReportFormat,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub x_column: Option<String>,
    #[serde(default)]
    pub y_columns: Vec<String>,
    #[serde(default)]
    pub chart_type: Option<VisualizeChartType>,
    #[serde(default)]
    pub agg: PivotAggOp,
    #[serde(default)]
    pub include_correlations: Option<bool>,
    #[serde(default)]
    pub include_anomalies: Option<bool>,
    #[serde(default)]
    pub include_forecast: Option<bool>,
    #[serde(default)]
    pub forecast_column: Option<String>,
    #[serde(default)]
    pub date_column: Option<String>,
    #[serde(default)]
    pub forecast_horizon: Option<usize>,
    #[serde(default)]
    pub season_length: Option<usize>,
    #[serde(default)]
    pub executive_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiReportReceipt {
    pub format: String,
    pub mime_type: String,
    pub title: String,
    pub rows_analyzed: usize,
    pub cols_analyzed: usize,
    pub sections_included: Vec<String>,
    pub warnings_count: usize,
    pub anomalies_found: usize,
    pub correlations_found: usize,
    pub forecast_steps: usize,
    pub bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_count: Option<usize>,
}

struct AnalyzedBiBundle {
    title: String,
    subtitle: String,
    profile: DatasetProfile,
    chart: Option<ChartSpec>,
    correlations: Option<CorrelationReport>,
    anomalies: Option<AnomalyReport>,
    forecast: Option<ForecastReport>,
    sections: Vec<String>,
}

/// Runs automated profiling, correlation, anomaly detection, optional forecasting, and chart
/// compilation on `df`, then emits an executive BI report in `PDF`, `PPTX`, `DOCX`, `XLSX`, or `MD`.
pub fn build_bi_report(
    df: &DataFrame,
    spec: &BiReportSpec,
) -> ZDataResult<(Vec<u8>, BiReportReceipt)> {
    if df.nrows == 0 || df.ncols() == 0 {
        return Err(ZDataError::format("cannot build a BI report from an empty dataset"));
    }

    let bundle = analyze_for_bi_report(df, spec);
    let default_theme = match spec.format {
        BiReportFormat::Pptx => DEFAULT_DECK_THEME_ID,
        _ => DEFAULT_PRINT_THEME_ID,
    };
    let theme = spec
        .theme
        .clone()
        .unwrap_or_else(|| default_theme.to_string());

    let (bytes, pages, slide_count, sheet_count) = match spec.format {
        BiReportFormat::Pdf => {
            let pdf_spec = PdfCreateSpec {
                title: Some(bundle.title.clone()),
                subtitle: Some(bundle.subtitle.clone()),
                author: spec.author.clone().or_else(|| Some("Zenko ZData BI".into())),
                theme: Some(theme),
                toc: true,
                blocks: build_zcraft_report_blocks(df, spec, &bundle),
                ..Default::default()
            };
            let (b, rec) = build_pdf_bytes(&pdf_spec)
                .map_err(|e| ZDataError::format(format!("ZCraft PDF report failed: {e}")))?;
            (b, Some(rec.pages as usize), None, None)
        }
        BiReportFormat::Docx => {
            let docx_spec = DocxCreateSpec {
                title: Some(bundle.title.clone()),
                subtitle: Some(bundle.subtitle.clone()),
                author: spec.author.clone().or_else(|| Some("Zenko ZData BI".into())),
                theme: Some(theme),
                toc: true,
                blocks: build_zcraft_report_blocks(df, spec, &bundle),
                ..Default::default()
            };
            let (b, _rec) = build_docx_bytes(&docx_spec)
                .map_err(|e| ZDataError::format(format!("ZCraft DOCX report failed: {e}")))?;
            (b, None, None, None)
        }
        BiReportFormat::Pptx => {
            let slides = build_pptx_report_slides(df, spec, &bundle);
            let pptx_spec = PptxCreateSpec {
                title: Some(bundle.title.clone()),
                subtitle: Some(bundle.subtitle.clone()),
                author: spec.author.clone().or_else(|| Some("Zenko ZData BI".into())),
                theme: Some(theme),
                default_transition: Some(SlideTransitionKind::Fade),
                slides,
                ..Default::default()
            };
            let (b, rec) = build_pptx_bytes(&pptx_spec)
                .map_err(|e| ZDataError::format(format!("ZCraft PPTX report failed: {e}")))?;
            (b, None, Some(rec.slide_count), None)
        }
        BiReportFormat::Xlsx => {
            let xlsx_spec = build_xlsx_report_spec(df, &bundle, &theme);
            let (b, rec) = build_xlsx_bytes(&xlsx_spec)
                .map_err(|e| ZDataError::format(format!("ZCraft XLSX report failed: {e}")))?;
            (b, None, None, Some(rec.sheet_count))
        }
        BiReportFormat::Markdown => {
            let md = build_markdown_report(df, spec, &bundle);
            (md.into_bytes(), None, None, None)
        }
    };

    let receipt = BiReportReceipt {
        format: spec.format.extension().to_string(),
        mime_type: spec.format.mime_type().to_string(),
        title: bundle.title,
        rows_analyzed: df.nrows,
        cols_analyzed: df.ncols(),
        sections_included: bundle.sections,
        warnings_count: bundle.profile.warnings.len(),
        anomalies_found: bundle.anomalies.as_ref().map_or(0, |a| a.anomaly_count),
        correlations_found: bundle
            .correlations
            .as_ref()
            .map_or(0, |c| c.top_pairs.len()),
        forecast_steps: bundle.forecast.as_ref().map_or(0, |f| f.forecast.len()),
        bytes: bytes.len(),
        pages,
        slide_count,
        sheet_count,
    };
    Ok((bytes, receipt))
}

// ── Internal Data Aggregation & Builder Helpers ──────────────────────────────

fn resolve_visual_dims(spec: &VisualizeSpec) -> (u32, u32) {
    let default_w = if spec.format.is_motion() { 1280 } else { 1200 };
    let default_h = if spec.format.is_motion() { 720 } else { 750 };
    let w = spec.width.unwrap_or(default_w).clamp(320, 2560);
    let h = spec.height.unwrap_or(default_h).clamp(240, 2560);
    (w, h)
}

fn build_chart_from_dataframe(
    df: &DataFrame,
    spec: &VisualizeSpec,
) -> ZDataResult<(ChartSpec, String, Vec<String>, VisualizeChartType, Option<String>)> {
    let numeric_cols: Vec<String> = df
        .columns
        .iter()
        .filter(|c| c.dtype.is_numeric())
        .map(|c| c.name.clone())
        .collect();
    if numeric_cols.is_empty() {
        return Err(ZDataError::invalid_arg(
            "dataset has 0 numeric columns to chart",
            "Provide a dataset with at least 1 numeric column or aggregate counts with `query_sql` first.",
        ));
    }

    let y_cols: Vec<String> = if spec.y_columns.is_empty() {
        let non_id: Vec<String> = numeric_cols
            .iter()
            .filter(|n| !is_likely_identifier_column(n, &[]))
            .cloned()
            .collect();
        let pool = if non_id.is_empty() {
            &numeric_cols
        } else {
            &non_id
        };
        pool.iter().take(2).cloned().collect()
    } else {
        for yc in &spec.y_columns {
            let _ = df.column(yc)?;
        }
        spec.y_columns.iter().take(4).cloned().collect()
    };

    // Forecast chart mode: runs Holt-Winters and plots Actual + Forecast lines
    if spec.chart_type == VisualizeChartType::ForecastChart {
        let primary_y = &y_cols[0];
        let date_col = spec.x_column.as_deref().or_else(|| {
            df.columns
                .iter()
                .find(|c| matches!(c.dtype, DataType::Date | DataType::Timestamp))
                .map(|c| c.name.as_str())
        });
        let fc = forecast_series(
            df,
            primary_y,
            date_col,
            spec.horizon,
            ForecastModelKind::Auto,
            spec.season_length,
        )?;
        let raw_col = df.column(primary_y)?;
        let hist_vals: Vec<f64> = raw_col.values.iter().filter_map(|v| v.as_f64()).collect();
        let take_hist = hist_vals.len().min(20);
        let start_idx = hist_vals.len().saturating_sub(take_hist);

        let mut categories = Vec::with_capacity(take_hist + fc.forecast.len());
        let mut actual_series = Vec::with_capacity(take_hist + fc.forecast.len());
        let mut forecast_series_vals = Vec::with_capacity(take_hist + fc.forecast.len());

        let x_name = date_col.unwrap_or("step").to_string();
        let date_vals = date_col.and_then(|name| df.column(name).ok());

        for i in start_idx..hist_vals.len() {
            let lbl = date_vals
                .and_then(|dc| dc.values.get(i))
                .map(|v| v.to_display_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("T{}", i + 1));
            categories.push(shorten_label(&lbl, 12));
            actual_series.push(hist_vals[i]);
            forecast_series_vals.push(hist_vals[i]);
        }
        let last_actual = *hist_vals.last().unwrap_or(&0.0);
        for pt in &fc.forecast {
            let lbl = pt
                .date
                .clone()
                .unwrap_or_else(|| format!("F+{}", pt.step));
            categories.push(shorten_label(&lbl, 12));
            actual_series.push(last_actual);
            forecast_series_vals.push(pt.point);
        }

        let chart = ChartSpec {
            kind: ChartKind::Line,
            title: Some(format!("{} — Actual & Forecast", humanize_ident(primary_y))),
            categories,
            series: vec![
                ChartSeries {
                    name: format!("{primary_y} (Forecast)"),
                    values: forecast_series_vals,
                },
                ChartSeries {
                    name: format!("{primary_y} (Baseline)"),
                    values: actual_series,
                },
            ],
            show_legend: true,
            show_values: false,
            anchor_col: None,
            anchor_row: None,
        };
        let extra = Some(format!(
            "Trend: {} · Horizon: +{} · In-sample RMSE: {}",
            fc.trend_direction,
            fc.horizon,
            format_report_num(fc.in_sample_rmse)
        ));
        return Ok((
            chart,
            x_name,
            vec![primary_y.clone()],
            VisualizeChartType::ForecastChart,
            extra,
        ));
    }

    // Choose X column (explicit, or first Date/Text column, or row index)
    let x_col_opt = match spec.x_column.as_deref() {
        Some(name) if !name.trim().is_empty() => Some(df.column(name)?),
        _ => df
            .columns
            .iter()
            .find(|c| matches!(c.dtype, DataType::Date | DataType::Timestamp))
            .or_else(|| {
                df.columns
                    .iter()
                    .find(|c| c.dtype == DataType::Text && !y_cols.iter().any(|y| y == &c.name))
            }),
    };

    let is_temporal = x_col_opt.is_some_and(|c| matches!(c.dtype, DataType::Date | DataType::Timestamp));
    let max_cats = spec.max_categories.unwrap_or(if is_temporal { 24 } else { 12 }).clamp(2, 48);

    // Aggregate by X category (preserving temporal order for dates, descending value order for categoricals)
    let (x_name, categories, series) = match x_col_opt {
        Some(xc) => {
            let mut order: Vec<String> = Vec::new();
            let mut buckets: BTreeMap<String, Vec<Vec<f64>>> = BTreeMap::new();
            let y_col_refs: Vec<&crate::frame::Column> = y_cols
                .iter()
                .filter_map(|n| df.column(n).ok())
                .collect();

            for r in 0..df.nrows {
                let raw_x = xc.values[r].to_display_string();
                let key = if raw_x.is_empty() {
                    "(null)".to_string()
                } else {
                    raw_x
                };
                if !buckets.contains_key(&key) {
                    order.push(key.clone());
                    buckets.insert(key.clone(), vec![Vec::new(); y_col_refs.len()]);
                }
                if let Some(entry) = buckets.get_mut(&key) {
                    for (yi, yc) in y_col_refs.iter().enumerate() {
                        if let Some(v) = yc.values[r].as_f64() {
                            entry[yi].push(v);
                        }
                    }
                }
            }

            let mut rows_agg: Vec<(String, Vec<f64>)> = order
                .into_iter()
                .filter_map(|k| {
                    let vals = buckets.remove(&k)?;
                    let aggs: Vec<f64> = vals
                        .iter()
                        .map(|nums| aggregate_slice(nums, spec.agg))
                        .collect();
                    Some((k, aggs))
                })
                .collect();

            if !is_temporal && rows_agg.len() > max_cats {
                rows_agg.sort_by(|a, b| {
                    b.1.first()
                        .copied()
                        .unwrap_or(0.0)
                        .partial_cmp(&a.1.first().copied().unwrap_or(0.0))
                        .unwrap_or(Ordering::Equal)
                });
                rows_agg.truncate(max_cats);
            } else if is_temporal && rows_agg.len() > max_cats {
                let drop_n = rows_agg.len() - max_cats;
                rows_agg.drain(0..drop_n);
            }

            let cats: Vec<String> = rows_agg
                .iter()
                .map(|(k, _)| shorten_label(k, 14))
                .collect();
            let mut ser = Vec::with_capacity(y_col_refs.len());
            for (yi, yc) in y_col_refs.iter().enumerate() {
                ser.push(ChartSeries {
                    name: yc.name.clone(),
                    values: rows_agg.iter().map(|(_, v)| v[yi]).collect(),
                });
            }
            (xc.name.clone(), cats, ser)
        }
        None => {
            let take = df.nrows.min(max_cats);
            let cats: Vec<String> = (1..=take).map(|i| format!("#{i}")).collect();
            let mut ser = Vec::with_capacity(y_cols.len());
            for yn in &y_cols {
                if let Ok(yc) = df.column(yn) {
                    let vals: Vec<f64> = (0..take)
                        .map(|r| yc.values[r].as_f64().unwrap_or(0.0))
                        .collect();
                    ser.push(ChartSeries {
                        name: yc.name.clone(),
                        values: vals,
                    });
                }
            }
            ("row_index".to_string(), cats, ser)
        }
    };

    let (chart_kind, effective_type) = match spec.chart_type {
        VisualizeChartType::Auto => {
            if is_temporal {
                (ChartKind::Line, VisualizeChartType::Line)
            } else if categories.len() <= 5 && y_cols.len() == 1 {
                (ChartKind::Column, VisualizeChartType::Column)
            } else if categories.len() > 8 {
                (ChartKind::Bar, VisualizeChartType::Bar)
            } else {
                (ChartKind::Column, VisualizeChartType::Column)
            }
        }
        VisualizeChartType::Column => (ChartKind::Column, VisualizeChartType::Column),
        VisualizeChartType::Bar => (ChartKind::Bar, VisualizeChartType::Bar),
        VisualizeChartType::Line => (ChartKind::Line, VisualizeChartType::Line),
        VisualizeChartType::Area => (ChartKind::Area, VisualizeChartType::Area),
        VisualizeChartType::Pie => (ChartKind::Pie, VisualizeChartType::Pie),
        VisualizeChartType::KpiDashboard => (
            if is_temporal { ChartKind::Area } else { ChartKind::Column },
            VisualizeChartType::KpiDashboard,
        ),
        VisualizeChartType::ForecastChart => (ChartKind::Line, VisualizeChartType::ForecastChart),
    };

    let chart = ChartSpec {
        kind: chart_kind,
        title: Some(format!("{} by {}", y_cols.join(" & "), humanize_ident(&x_name))),
        categories,
        series,
        show_legend: y_cols.len() > 1 || chart_kind == ChartKind::Pie,
        show_values: y_cols.len() == 1 && chart_kind != ChartKind::Line,
        anchor_col: None,
        anchor_row: None,
    };
    Ok((chart, x_name, y_cols, effective_type, None))
}

fn build_kpi_tiles(
    df: &DataFrame,
    profile: &DatasetProfile,
    y_cols: &[String],
) -> Vec<SceneNode> {
    let mut tiles = Vec::new();
    let total_cells = (df.nrows * df.ncols()).max(1) as f64;
    let total_nulls: usize = profile.columns.iter().map(|c| c.null_count).sum();
    let completeness = ((total_cells - total_nulls as f64) / total_cells * 100.0).clamp(0.0, 100.0);

    if let Some(primary) = y_cols.first()
        && let Some(cp) = profile.columns.iter().find(|c| c.name.eq_ignore_ascii_case(primary))
        && let Some(num) = &cp.numeric
    {
        let spark: Vec<f64> = df
            .column(primary)
            .map(|c| {
                c.values
                    .iter()
                    .filter_map(|v| v.as_f64())
                    .take(24)
                    .collect()
            })
            .unwrap_or_default();
        tiles.push(SceneNode::StatTile {
            label: format!("TOTAL {}", cp.name.to_uppercase()),
            value: format_compact_num(num.sum),
            delta: Some(format!("mean {}", format_compact_num(num.mean))),
            accent: true,
            sparkline: spark,
            style: BoxStyle {
                flex: Some(1.0),
                ..Default::default()
            },
        });
        tiles.push(SceneNode::StatTile {
            label: format!("MEDIAN {}", cp.name.to_uppercase()),
            value: format_compact_num(num.median),
            delta: Some(format!(
                "range {}..{}",
                format_compact_num(num.min),
                format_compact_num(num.max)
            )),
            accent: false,
            sparkline: Vec::new(),
            style: BoxStyle {
                flex: Some(1.0),
                ..Default::default()
            },
        });
    }

    tiles.push(SceneNode::StatTile {
        label: "OBSERVATIONS".into(),
        value: format!("{}", df.nrows),
        delta: Some(format!("{} columns", df.ncols())),
        accent: tiles.is_empty(),
        sparkline: Vec::new(),
        style: BoxStyle {
            flex: Some(1.0),
            ..Default::default()
        },
    });
    tiles.push(SceneNode::StatTile {
        label: "COMPLETENESS".into(),
        value: format!("{completeness:.1}%"),
        delta: Some(if profile.warnings.is_empty() {
            "0 warnings".into()
        } else {
            format!("{} warning(s)", profile.warnings.len())
        }),
        accent: false,
        sparkline: Vec::new(),
        style: BoxStyle {
            flex: Some(1.0),
            ..Default::default()
        },
    });
    tiles.truncate(4);
    tiles
}

fn build_studio_visual_tree(
    title: &str,
    subtitle: &str,
    chart_type: VisualizeChartType,
    kpi_tiles: Vec<SceneNode>,
    chart: ChartSpec,
) -> SceneNode {
    let header = SceneNode::Row {
        gap: Some(16.0),
        align: FlexAlign::Center,
        justify: FlexJustify::Between,
        style: BoxStyle::default(),
        children: vec![
            SceneNode::Column {
                gap: Some(6.0),
                align: FlexAlign::Start,
                justify: FlexJustify::Start,
                style: BoxStyle {
                    flex: Some(1.0),
                    ..Default::default()
                },
                children: vec![
                    SceneNode::Text {
                        text: title.to_string(),
                        size: Some(30.0),
                        bold: true,
                        italic: false,
                        mono: false,
                        color: Some("fg".into()),
                        align: TextAlign::Left,
                        line_height: None,
                        max_lines: Some(2),
                        letter_spacing: None,
                        style: BoxStyle::default(),
                    },
                    SceneNode::Text {
                        text: subtitle.to_string(),
                        size: Some(15.0),
                        bold: false,
                        italic: false,
                        mono: false,
                        color: Some("muted".into()),
                        align: TextAlign::Left,
                        line_height: None,
                        max_lines: Some(2),
                        letter_spacing: None,
                        style: BoxStyle::default(),
                    },
                ],
            },
            SceneNode::Badge {
                text: "ZENKO ZDATA".into(),
                accent: true,
                size: Some(12.0),
                style: BoxStyle::default(),
            },
        ],
    };

    let mut children = vec![header];
    if !kpi_tiles.is_empty() {
        children.push(SceneNode::Row {
            gap: Some(16.0),
            align: FlexAlign::Stretch,
            justify: FlexJustify::Start,
            style: BoxStyle::default(),
            children: kpi_tiles,
        });
    }

    let chart_flex = if chart_type == VisualizeChartType::KpiDashboard {
        1.2
    } else {
        1.8
    };
    children.push(SceneNode::Card {
        eyebrow: None,
        title: None,
        subtitle: None,
        accent_bar: true,
        gap: Some(8.0),
        style: BoxStyle {
            flex: Some(chart_flex),
            padding: Some(20.0),
            radius: Some(14.0),
            fill: Some(PaintSpec::Color("surface".into())),
            stroke: Some("border".into()),
            stroke_width: Some(1.0),
            ..Default::default()
        },
        children: vec![SceneNode::Chart {
            chart,
            style: BoxStyle {
                flex: Some(1.0),
                ..Default::default()
            },
        }],
    });

    SceneNode::Column {
        gap: Some(20.0),
        align: FlexAlign::Stretch,
        justify: FlexJustify::Start,
        style: BoxStyle {
            flex: Some(1.0),
            ..Default::default()
        },
        children,
    }
}

fn build_motion_kpi_intro_tree(
    title: &str,
    subtitle: &str,
    kpi_tiles: Vec<SceneNode>,
) -> SceneNode {
    SceneNode::Column {
        gap: Some(24.0),
        align: FlexAlign::Stretch,
        justify: FlexJustify::Center,
        style: BoxStyle {
            flex: Some(1.0),
            ..Default::default()
        },
        children: vec![
            SceneNode::Badge {
                text: "EXECUTIVE DATA BRIEF".into(),
                accent: true,
                size: Some(13.0),
                style: BoxStyle::default(),
            },
            SceneNode::Text {
                text: title.to_string(),
                size: Some(42.0),
                bold: true,
                italic: false,
                mono: false,
                color: Some("fg".into()),
                align: TextAlign::Left,
                line_height: None,
                max_lines: Some(2),
                letter_spacing: None,
                style: BoxStyle::default(),
            },
            SceneNode::Text {
                text: subtitle.to_string(),
                size: Some(18.0),
                bold: false,
                italic: false,
                mono: false,
                color: Some("muted".into()),
                align: TextAlign::Left,
                line_height: None,
                max_lines: Some(2),
                letter_spacing: None,
                style: BoxStyle::default(),
            },
            SceneNode::Grid {
                columns: 2,
                gap: Some(18.0),
                style: BoxStyle::default(),
                children: kpi_tiles,
            },
        ],
    }
}

fn analyze_for_bi_report(df: &DataFrame, spec: &BiReportSpec) -> AnalyzedBiBundle {
    let profile = profile_dataframe(df);
    let title = spec
        .title
        .clone()
        .unwrap_or_else(|| format!("{} — Executive BI Report", humanize_ident(&df.name)));
    let subtitle = spec.subtitle.clone().unwrap_or_else(|| {
        format!(
            "Automated Pure-Rust Analytics · {} rows × {} columns",
            df.nrows,
            df.ncols()
        )
    });

    let mut sections = vec!["executive_summary".to_string(), "statistical_profile".to_string()];

    let vis_spec = VisualizeSpec {
        chart_type: spec.chart_type.unwrap_or(VisualizeChartType::Auto),
        x_column: spec.x_column.clone(),
        y_columns: spec.y_columns.clone(),
        agg: spec.agg,
        horizon: spec.forecast_horizon,
        season_length: spec.season_length,
        ..Default::default()
    };
    let chart = build_chart_from_dataframe(df, &vis_spec).ok().map(|(c, _, _, _, _)| {
        sections.push("primary_chart".to_string());
        c
    });

    let correlations = if spec.include_correlations.unwrap_or(true) {
        compute_correlation_matrix(df, None, CorrelationMethod::Pearson, 10)
            .ok()
            .filter(|c| !c.top_pairs.is_empty())
            .inspect(|_| sections.push("correlations".to_string()))
    } else {
        None
    };

    let primary_numeric = spec
        .forecast_column
        .clone()
        .or_else(|| spec.y_columns.first().cloned())
        .or_else(|| {
            df.columns
                .iter()
                .find(|c| c.dtype.is_numeric())
                .map(|c| c.name.clone())
        });

    let anomalies = if spec.include_anomalies.unwrap_or(true) {
        primary_numeric.as_deref().and_then(|col| {
            let label = spec.date_column.as_deref().or(spec.x_column.as_deref());
            detect_anomalies(df, col, AnomalyMethod::Mad, None, None, label, 15)
                .ok()
                .filter(|a| a.anomaly_count > 0)
                .inspect(|_| sections.push("anomalies".to_string()))
        })
    } else {
        None
    };

    let wants_forecast = spec.include_forecast.unwrap_or(false) || spec.forecast_column.is_some();
    let forecast = if wants_forecast {
        primary_numeric.as_deref().and_then(|col| {
            let dcol = spec.date_column.as_deref().or_else(|| {
                df.columns
                    .iter()
                    .find(|c| matches!(c.dtype, DataType::Date | DataType::Timestamp))
                    .map(|c| c.name.as_str())
            });
            forecast_series(
                df,
                col,
                dcol,
                spec.forecast_horizon,
                ForecastModelKind::Auto,
                spec.season_length,
            )
            .ok()
            .inspect(|_| sections.push("forecast".to_string()))
        })
    } else {
        None
    };

    AnalyzedBiBundle {
        title,
        subtitle,
        profile,
        chart,
        correlations,
        anomalies,
        forecast,
        sections,
    }
}

fn build_zcraft_report_blocks(
    df: &DataFrame,
    spec: &BiReportSpec,
    b: &AnalyzedBiBundle,
) -> Vec<ZCraftBlock> {
    let mut blocks = Vec::new();
    let total_cells = (df.nrows * df.ncols()).max(1) as f64;
    let total_nulls: usize = b.profile.columns.iter().map(|c| c.null_count).sum();
    let completeness = ((total_cells - total_nulls as f64) / total_cells * 100.0).clamp(0.0, 100.0);

    blocks.push(ZCraftBlock::Heading {
        level: 1,
        text: "Executive Overview".into(),
    });
    blocks.push(ZCraftBlock::KeyValue {
        pairs: vec![
            ("Dataset".into(), df.name.clone()),
            ("Dimensions".into(), format!("{} rows × {} columns", df.nrows, df.ncols())),
            ("Completeness".into(), format!("{completeness:.2}% ({total_nulls} nulls)")),
            ("Duplicate Rows".into(), format!("{}", b.profile.duplicate_rows)),
            (
                "Primary Key Candidates".into(),
                if b.profile.primary_key_candidates.is_empty() {
                    "None detected".into()
                } else {
                    b.profile.primary_key_candidates.join(", ")
                },
            ),
        ],
    });

    if !spec.executive_notes.is_empty() {
        blocks.push(ZCraftBlock::BulletList {
            items: spec.executive_notes.clone(),
        });
    }

    if !b.profile.warnings.is_empty() {
        blocks.push(ZCraftBlock::Callout {
            title: Some(format!(
                "Data Quality & Privacy Audit ({} Alert{})",
                b.profile.warnings.len(),
                if b.profile.warnings.len() == 1 { "" } else { "s" }
            )),
            text: b.profile.warnings.join("\n• "),
        });
    }

    if let Some(chart) = &b.chart {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: "Primary Metric Visualization".into(),
        });
        blocks.push(ZCraftBlock::Chart {
            chart: chart.clone(),
        });
    }

    // Statistical Profile Table
    blocks.push(ZCraftBlock::Heading {
        level: 1,
        text: "Statistical Column Profile".into(),
    });
    let mut prof_rows = Vec::new();
    for c in &b.profile.columns {
        let (mean_s, med_s, sd_s, range_s) = match &c.numeric {
            Some(n) => (
                format_compact_num(n.mean),
                format_compact_num(n.median),
                format_compact_num(n.stddev),
                format!("{} .. {}", format_compact_num(n.min), format_compact_num(n.max)),
            ),
            None => {
                let top = c
                    .top_values
                    .first()
                    .map(|tv| format!("top: {} ({:.0}%)", shorten_label(&tv.value, 16), tv.pct))
                    .unwrap_or_else(|| "-".into());
                ("-".into(), "-".into(), "-".into(), top)
            }
        };
        prof_rows.push(vec![
            c.name.clone(),
            c.dtype.as_str().to_string(),
            format!("{:.1}%", c.null_pct),
            format!("{}", c.distinct_count),
            mean_s,
            med_s,
            sd_s,
            range_s,
        ]);
    }
    blocks.push(ZCraftBlock::Table {
        caption: Some("Column-Level Statistical Summary".into()),
        headers: vec![
            "Column".into(),
            "Type".into(),
            "Null %".into(),
            "Distinct".into(),
            "Mean".into(),
            "Median".into(),
            "StdDev".into(),
            "Range / Top Value".into(),
        ],
        rows: prof_rows,
        alignments: vec![
            CellAlign::Left,
            CellAlign::Left,
            CellAlign::Right,
            CellAlign::Right,
            CellAlign::Right,
            CellAlign::Right,
            CellAlign::Right,
            CellAlign::Left,
        ],
    });

    if let Some(corr) = &b.correlations {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: "Top Feature Correlations".into(),
        });
        let rows: Vec<Vec<String>> = corr
            .top_pairs
            .iter()
            .take(10)
            .map(|p| {
                vec![
                    p.col_a.clone(),
                    p.col_b.clone(),
                    format!("{:.3}", p.r),
                    format!("{:.4}", p.p_value),
                    p.strength.clone(),
                ]
            })
            .collect();
        blocks.push(ZCraftBlock::Table {
            caption: Some("Ranked Pearson Correlations".into()),
            headers: vec![
                "Column A".into(),
                "Column B".into(),
                "Pearson r".into(),
                "p-value".into(),
                "Strength".into(),
            ],
            rows,
            alignments: vec![
                CellAlign::Left,
                CellAlign::Left,
                CellAlign::Right,
                CellAlign::Right,
                CellAlign::Left,
            ],
        });
    }

    if let Some(anom) = &b.anomalies {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: format!("Anomaly Alerts — {}", humanize_ident(&anom.column)),
        });
        let rows: Vec<Vec<String>> = anom
            .anomalies
            .iter()
            .take(12)
            .map(|a| {
                vec![
                    a.label
                        .clone()
                        .unwrap_or_else(|| format!("row {}", a.row_index)),
                    format_clean_f64(a.value),
                    format_clean_f64(a.expected),
                    format!("{:.2}", a.score),
                    a.direction.clone(),
                ]
            })
            .collect();
        blocks.push(ZCraftBlock::Table {
            caption: Some(format!(
                "{} anomaly(ies) detected ({:.2}% of {} rows)",
                anom.anomaly_count, anom.anomaly_rate_pct, anom.evaluated_rows
            )),
            headers: vec![
                "Row / Label".into(),
                "Observed".into(),
                "Expected".into(),
                "Score".into(),
                "Direction".into(),
            ],
            rows,
            alignments: vec![
                CellAlign::Left,
                CellAlign::Right,
                CellAlign::Right,
                CellAlign::Right,
                CellAlign::Left,
            ],
        });
    }

    if let Some(fc) = &b.forecast {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: format!("Time-Series Forecast — {}", humanize_ident(&fc.value_column)),
        });
        let rows: Vec<Vec<String>> = fc
            .forecast
            .iter()
            .take(24)
            .map(|pt| {
                vec![
                    pt.date
                        .clone()
                        .unwrap_or_else(|| format!("Step +{}", pt.step)),
                    format_report_num(pt.point),
                    format!(
                        "{} .. {}",
                        format_report_num(pt.lower_80),
                        format_report_num(pt.upper_80)
                    ),
                    format!(
                        "{} .. {}",
                        format_report_num(pt.lower_95),
                        format_report_num(pt.upper_95)
                    ),
                ]
            })
            .collect();
        blocks.push(ZCraftBlock::Table {
            caption: Some(format!(
                "Trend: {} · In-sample RMSE: {} · MAE: {}",
                fc.trend_direction,
                format_report_num(fc.in_sample_rmse),
                format_report_num(fc.in_sample_mae)
            )),
            headers: vec![
                "Period".into(),
                "Forecast".into(),
                "80% Interval".into(),
                "95% Interval".into(),
            ],
            rows,
            alignments: vec![
                CellAlign::Left,
                CellAlign::Right,
                CellAlign::Right,
                CellAlign::Right,
            ],
        });
    }

    // Sample Data Preview Table (capped cleanly at 8 cols x 10 rows)
    let preview_cols = df.ncols().min(8);
    let preview_rows_n = df.nrows.min(10);
    blocks.push(ZCraftBlock::Heading {
        level: 1,
        text: "Sample Data Preview".into(),
    });
    let headers: Vec<String> = df.columns[..preview_cols]
        .iter()
        .map(|c| c.name.clone())
        .collect();
    let mut sample_rows = Vec::with_capacity(preview_rows_n);
    for r in 0..preview_rows_n {
        let mut row = Vec::with_capacity(preview_cols);
        for c in &df.columns[..preview_cols] {
            row.push(shorten_label(&c.values[r].to_display_string(), 28));
        }
        sample_rows.push(row);
    }
    blocks.push(ZCraftBlock::Table {
        caption: Some(format!(
            "First {preview_rows_n} of {} rows ({preview_cols} of {} columns)",
            df.nrows,
            df.ncols()
        )),
        headers,
        rows: sample_rows,
        alignments: Vec::new(),
    });

    blocks
}

fn build_pptx_report_slides(
    df: &DataFrame,
    spec: &BiReportSpec,
    b: &AnalyzedBiBundle,
) -> Vec<SlideSpec> {
    let mut slides = Vec::new();

    // Slide 1: Title
    slides.push(SlideSpec {
        layout: Some(SlideLayoutKind::Title),
        kicker: Some("ZENKO ZDATA · EXECUTIVE BI BRIEF".into()),
        title: b.title.clone(),
        subtitle: Some(b.subtitle.clone()),
        notes: Some(format!(
            "Automated BI briefing generated natively in Rust from dataset {} ({} rows, {} columns).",
            df.name,
            df.nrows,
            df.ncols()
        )),
        ..Default::default()
    });

    // Slide 2: Executive KPI Metrics
    let total_cells = (df.nrows * df.ncols()).max(1) as f64;
    let total_nulls: usize = b.profile.columns.iter().map(|c| c.null_count).sum();
    let completeness = ((total_cells - total_nulls as f64) / total_cells * 100.0).clamp(0.0, 100.0);

    let mut metrics = vec![
        SlideMetric {
            label: "Total Rows".into(),
            value: format!("{}", df.nrows),
            delta: Some(format!("{} columns", df.ncols())),
        },
        SlideMetric {
            label: "Completeness".into(),
            value: format!("{completeness:.1}%"),
            delta: Some(format!("{} duplicates", b.profile.duplicate_rows)),
        },
    ];
    let non_id_numeric: Vec<_> = b
        .profile
        .columns
        .iter()
        .filter(|c| {
            c.numeric.is_some()
                && !is_likely_identifier_column(&c.name, &b.profile.primary_key_candidates)
        })
        .collect();
    let kpi_source: Vec<_> = if non_id_numeric.is_empty() {
        b.profile
            .columns
            .iter()
            .filter(|c| c.numeric.is_some())
            .collect()
    } else {
        non_id_numeric
    };
    for c in kpi_source.into_iter().take(2) {
        if let Some(num) = &c.numeric {
            metrics.push(SlideMetric {
                label: humanize_ident(&c.name),
                value: format_compact_num(num.sum),
                delta: Some(format!("mean {}", format_compact_num(num.mean))),
            });
        }
    }
    slides.push(SlideSpec {
        layout: Some(SlideLayoutKind::Metrics),
        kicker: Some("01 / KEY METRICS".into()),
        title: "Dataset Health & Core KPIs".into(),
        metrics,
        notes: Some("Summary of dataset scale, data quality completeness, and top numeric totals.".into()),
        ..Default::default()
    });

    // Slide 3: Primary Native Editable Chart
    if let Some(chart) = &b.chart {
        slides.push(SlideSpec {
            layout: Some(SlideLayoutKind::Chart),
            kicker: Some("02 / VISUAL ANALYSIS".into()),
            title: chart
                .title
                .clone()
                .unwrap_or_else(|| "Primary Metric Breakdown".into()),
            chart: Some(chart.clone()),
            notes: Some("Native editable DrawingML chart compiled directly from dataset aggregations.".into()),
            ..Default::default()
        });
    }

    // Slide 4: Insights & Quality Audit
    let mut bullets = spec.executive_notes.clone();
    if let Some(corr) = &b.correlations
        && let Some(top) = corr.top_pairs.first()
    {
        bullets.push(format!(
            "Strongest correlation: {} vs {} (r = {:.3}, p = {:.4}, {})",
            top.col_a, top.col_b, top.r, top.p_value, top.strength
        ));
    }
    if let Some(anom) = &b.anomalies {
        bullets.push(format!(
            "Detected {} statistical anomaly(ies) in `{}` ({:.2}% rate via MAD).",
            anom.anomaly_count, anom.column, anom.anomaly_rate_pct
        ));
    }
    if let Some(fc) = &b.forecast {
        bullets.push(format!(
            "Forecast for `{}` shows a {} trajectory over +{} periods (in-sample RMSE: {}).",
            fc.value_column,
            fc.trend_direction,
            fc.horizon,
            format_clean_f64(fc.in_sample_rmse)
        ));
    }
    for w in b.profile.warnings.iter().take(3) {
        bullets.push(format!("Quality check: {w}"));
    }
    if bullets.is_empty() {
        bullets.push(format!(
            "Dataset passed automated quality & PII checks with 0 alerts across {} rows.",
            df.nrows
        ));
    }
    slides.push(SlideSpec {
        layout: Some(SlideLayoutKind::Bullets),
        kicker: Some("03 / FINDINGS & QUALITY".into()),
        title: "Key Analytical Findings".into(),
        bullets,
        notes: Some("Automated synthesis of correlations, anomalies, forecasting trends, and data quality checks.".into()),
        ..Default::default()
    });

    // Slide 5: Numeric Column Summary Table
    let table_rows: Vec<Vec<String>> = b
        .profile
        .columns
        .iter()
        .take(8)
        .map(|c| {
            let (m, med, sd) = match &c.numeric {
                Some(n) => (
                    format_compact_num(n.mean),
                    format_compact_num(n.median),
                    format_compact_num(n.stddev),
                ),
                None => ("-".into(), "-".into(), "-".into()),
            };
            vec![
                shorten_label(&c.name, 20),
                c.dtype.as_str().to_string(),
                format!("{:.1}%", c.null_pct),
                format!("{}", c.distinct_count),
                m,
                med,
                sd,
            ]
        })
        .collect();
    slides.push(SlideSpec {
        layout: Some(SlideLayoutKind::Table),
        kicker: Some("04 / DISTRIBUTIONS".into()),
        title: "Statistical Column Summary".into(),
        table: Some(SlideTableSpec {
            headers: vec![
                "Column".into(),
                "Type".into(),
                "Null%".into(),
                "Distinct".into(),
                "Mean".into(),
                "Median".into(),
                "StdDev".into(),
            ],
            rows: table_rows,
        }),
        notes: Some("Column types, null density, cardinality, and numeric central tendency.".into()),
        ..Default::default()
    });

    slides
}

fn build_xlsx_report_spec(df: &DataFrame, b: &AnalyzedBiBundle, theme: &str) -> XlsxCreateSpec {
    let mut sheets = Vec::new();

    // Sheet 1: Column Profile + Embedded Chart
    let prof_rows: Vec<Vec<serde_json::Value>> = b
        .profile
        .columns
        .iter()
        .map(|c| {
            let (min_v, mean_v, med_v, max_v, sd_v) = match &c.numeric {
                Some(n) => (
                    json!(n.min),
                    json!(n.mean),
                    json!(n.median),
                    json!(n.max),
                    json!(n.stddev),
                ),
                None => (
                    serde_json::Value::Null,
                    serde_json::Value::Null,
                    serde_json::Value::Null,
                    serde_json::Value::Null,
                    serde_json::Value::Null,
                ),
            };
            vec![
                json!(c.name),
                json!(c.dtype.as_str()),
                json!(c.non_null),
                json!(c.null_count),
                json!(c.distinct_count),
                min_v,
                mean_v,
                med_v,
                max_v,
                sd_v,
            ]
        })
        .collect();

    let mut summary_charts = Vec::new();
    if let Some(mut c) = b.chart.clone() {
        c.anchor_col = Some(11);
        c.anchor_row = Some(1);
        summary_charts.push(c);
    }
    sheets.push(SheetSpec {
        name: "Executive Profile".into(),
        headers: vec![
            "Column".into(),
            "Type".into(),
            "Non-Null".into(),
            "Nulls".into(),
            "Distinct".into(),
            "Min".into(),
            "Mean".into(),
            "Median".into(),
            "Max".into(),
            "StdDev".into(),
        ],
        rows: prof_rows,
        freeze_header: true,
        auto_filter: true,
        charts: summary_charts,
        ..Default::default()
    });

    if let Some(corr) = &b.correlations {
        let rows: Vec<Vec<serde_json::Value>> = corr
            .top_pairs
            .iter()
            .map(|p| {
                vec![
                    json!(p.col_a),
                    json!(p.col_b),
                    json!(p.r),
                    json!(p.p_value),
                    json!(p.n_pairs),
                    json!(p.strength),
                ]
            })
            .collect();
        sheets.push(SheetSpec {
            name: "Correlations".into(),
            headers: vec![
                "Column A".into(),
                "Column B".into(),
                "Pearson r".into(),
                "p-value".into(),
                "N Pairs".into(),
                "Strength".into(),
            ],
            rows,
            freeze_header: true,
            auto_filter: true,
            ..Default::default()
        });
    }

    if let Some(fc) = &b.forecast {
        let rows: Vec<Vec<serde_json::Value>> = fc
            .forecast
            .iter()
            .map(|pt| {
                vec![
                    json!(pt.step),
                    json!(pt.date),
                    json!(pt.point),
                    json!(pt.lower_80),
                    json!(pt.upper_80),
                    json!(pt.lower_95),
                    json!(pt.upper_95),
                ]
            })
            .collect();
        sheets.push(SheetSpec {
            name: "Forecast".into(),
            headers: vec![
                "Step".into(),
                "Date".into(),
                "Forecast".into(),
                "Lower 80%".into(),
                "Upper 80%".into(),
                "Lower 95%".into(),
                "Upper 95%".into(),
            ],
            rows,
            freeze_header: true,
            auto_filter: true,
            ..Default::default()
        });
    }

    // Raw Data sheet (capped at 10,000 rows for snappy BI workbook sizes)
    let raw_cap = df.nrows.min(10_000);
    let mut raw_rows = Vec::with_capacity(raw_cap);
    for r in 0..raw_cap {
        let mut row = Vec::with_capacity(df.ncols());
        for c in &df.columns {
            row.push(c.values[r].to_json_value());
        }
        raw_rows.push(row);
    }
    sheets.push(SheetSpec {
        name: "Raw Data".into(),
        headers: df.column_names(),
        rows: raw_rows,
        freeze_header: true,
        auto_filter: true,
        ..Default::default()
    });

    XlsxCreateSpec {
        title: Some(b.title.clone()),
        theme: Some(theme.to_string()),
        sheets,
        ..Default::default()
    }
}

fn build_markdown_report(
    df: &DataFrame,
    spec: &BiReportSpec,
    b: &AnalyzedBiBundle,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n_{}_\n\n", b.title, b.subtitle));

    if !spec.executive_notes.is_empty() {
        out.push_str("## Executive Highlights\n\n");
        for note in &spec.executive_notes {
            out.push_str(&format!("- {note}\n"));
        }
        out.push('\n');
    }

    if !b.profile.warnings.is_empty() {
        out.push_str("## Data Quality & Privacy Alerts\n\n");
        for w in &b.profile.warnings {
            out.push_str(&format!("- {w}\n"));
        }
        out.push('\n');
    }

    out.push_str("## Statistical Profile\n\n");
    out.push_str("| Column | Type | Null % | Distinct | Mean | Median | StdDev |\n");
    out.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: |\n");
    for c in &b.profile.columns {
        let (m, med, sd) = match &c.numeric {
            Some(n) => (
                format_compact_num(n.mean),
                format_compact_num(n.median),
                format_compact_num(n.stddev),
            ),
            None => ("-".into(), "-".into(), "-".into()),
        };
        out.push_str(&format!(
            "| {} | {} | {:.1}% | {} | {} | {} | {} |\n",
            c.name,
            c.dtype.as_str(),
            c.null_pct,
            c.distinct_count,
            m,
            med,
            sd
        ));
    }
    out.push('\n');

    if let Some(corr) = &b.correlations {
        out.push_str("## Top Correlations\n\n");
        out.push_str("| Column A | Column B | Pearson r | p-value | Strength |\n");
        out.push_str("| --- | --- | ---: | ---: | --- |\n");
        for p in corr.top_pairs.iter().take(10) {
            out.push_str(&format!(
                "| {} | {} | {:.3} | {:.4} | {} |\n",
                p.col_a, p.col_b, p.r, p.p_value, p.strength
            ));
        }
        out.push('\n');
    }

    if let Some(anom) = &b.anomalies {
        out.push_str(&format!(
            "## Anomaly Alerts (`{}` — {} found)\n\n",
            anom.column, anom.anomaly_count
        ));
        out.push_str("| Label | Observed | Expected | Score | Direction |\n");
        out.push_str("| --- | ---: | ---: | ---: | --- |\n");
        for a in anom.anomalies.iter().take(12) {
            out.push_str(&format!(
                "| {} | {} | {} | {:.2} | {} |\n",
                a.label
                    .clone()
                    .unwrap_or_else(|| format!("row {}", a.row_index)),
                format_clean_f64(a.value),
                format_clean_f64(a.expected),
                a.score,
                a.direction
            ));
        }
        out.push('\n');
    }

    if let Some(fc) = &b.forecast {
        out.push_str(&format!(
            "## Forecast (`{}` — {} trend, +{} steps)\n\n",
            fc.value_column, fc.trend_direction, fc.horizon
        ));
        out.push_str("| Period | Forecast | 80% CI | 95% CI |\n");
        out.push_str("| --- | ---: | ---: | ---: |\n");
        for pt in &fc.forecast {
            out.push_str(&format!(
                "| {} | {} | {}..{} | {}..{} |\n",
                pt.date
                    .clone()
                    .unwrap_or_else(|| format!("+{}", pt.step)),
                format_clean_f64(pt.point),
                format_clean_f64(pt.lower_80),
                format_clean_f64(pt.upper_80),
                format_clean_f64(pt.lower_95),
                format_clean_f64(pt.upper_95)
            ));
        }
        out.push('\n');
    }

    out.push_str("## Sample Preview\n\n");
    out.push_str(&df.to_markdown_table(10));
    out
}

fn is_likely_identifier_column(name: &str, pk_candidates: &[String]) -> bool {
    let low = name.trim().to_ascii_lowercase();
    if matches!(low.as_str(), "id" | "rowid" | "row_id" | "index" | "idx" | "pk" | "key") {
        return true;
    }
    if low.ends_with("_id") || low.starts_with("id_") {
        return true;
    }
    low.ends_with("id") && pk_candidates.iter().any(|pk| pk.eq_ignore_ascii_case(name))
}

fn aggregate_slice(nums: &[f64], agg: PivotAggOp) -> f64 {
    if nums.is_empty() {
        return 0.0;
    }
    match agg {
        PivotAggOp::Sum => nums.iter().sum(),
        PivotAggOp::Mean => nums.iter().sum::<f64>() / (nums.len() as f64),
        PivotAggOp::Count => nums.len() as f64,
        PivotAggOp::Min => nums.iter().copied().fold(f64::INFINITY, f64::min),
        PivotAggOp::Max => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    }
}

fn humanize_ident(raw: &str) -> String {
    raw.split(['_', '-'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn shorten_label(raw: &str, max_chars: usize) -> String {
    let t = raw.trim();
    if t.chars().count() <= max_chars {
        return t.to_string();
    }
    let head: String = t.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{head}…")
}

fn format_report_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    format_clean_f64((v * 100.0).round() / 100.0)
}

fn format_compact_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let a = v.abs();
    if a >= 1_000_000_000.0 {
        format!("{:.2}B", v / 1_000_000_000.0)
    } else if a >= 1_000_000.0 {
        format!("{:.2}M", v / 1_000_000.0)
    } else if a >= 10_000.0 {
        format!("{:.1}K", v / 1_000.0)
    } else {
        format_clean_f64((v * 100.0).round() / 100.0)
    }
}
