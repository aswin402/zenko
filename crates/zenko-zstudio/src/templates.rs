//! Declarative 60/30/10 ZStudio template catalog & compiler (`og_card`, `code_showcase`,
//! `terminal_card`, `kpi_dashboard`, `architecture_poster`, `quote_card`, `comparison_card`,
//! `changelog_card`). Zero hardcoded colors: every template strictly inherits the active theme.

use crate::constants::{STUDIO_TEMPLATES, StudioTemplateDescriptor, resolve_canvas_preset};
use crate::diagram::{DiagramSpec, compile_diagram_to_scene};
use crate::error::{ZStudioError, ZStudioResult};
use crate::scene::{
    BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, PaintSpec, SceneNode, StudioCanvasSpec,
    TerminalEntry, TextAlign,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use zenko_zcraft::charts::ChartSpec;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioTemplateInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub default_preset: String,
    pub description: String,
    pub tags: Vec<String>,
    pub sample_fields: Vec<String>,
}

pub fn list_studio_templates(query: Option<&str>) -> Vec<StudioTemplateInfo> {
    let q = query.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    STUDIO_TEMPLATES
        .iter()
        .filter(|t| {
            q.is_empty()
                || t.id.contains(&q)
                || t.name.to_ascii_lowercase().contains(&q)
                || t.category.contains(&q)
                || t.tags.iter().any(|tag| tag.contains(&q))
        })
        .map(to_info)
        .collect()
}

pub fn find_studio_template(id: &str) -> Option<&'static StudioTemplateDescriptor> {
    let low = id.trim().to_ascii_lowercase();
    STUDIO_TEMPLATES.iter().find(|t| t.id == low)
}

fn to_info(d: &StudioTemplateDescriptor) -> StudioTemplateInfo {
    StudioTemplateInfo {
        id: d.id.to_string(),
        name: d.name.to_string(),
        category: d.category.to_string(),
        default_preset: d.default_preset.to_string(),
        description: d.description.to_string(),
        tags: d.tags.iter().map(|s| (*s).to_string()).collect(),
        sample_fields: d.sample_fields.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn str_field(data: Option<&Value>, key: &str, fallback: &str) -> String {
    data.and_then(|v| v.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| fallback.to_string())
}

fn str_list_field(data: Option<&Value>, key: &str) -> Vec<String> {
    data.and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Compiles a named ZStudio template + structured JSON `data` into a `StudioCanvasSpec`.
pub fn compile_studio_template(
    template_id: &str,
    data: Option<&Value>,
    theme: Option<String>,
    preset_override: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let Some(desc) = find_studio_template(template_id) else {
        return Err(ZStudioError::TemplateNotFound {
            id: template_id.to_string(),
        });
    };
    if desc.id == "architecture_poster" {
        return compile_architecture_poster(data, theme, preset_override);
    }
    let preset = preset_override.or_else(|| Some(desc.default_preset.to_string()));

    match desc.id {
        "og_card" => compile_og_card(data, theme, preset),
        "code_showcase" => compile_code_showcase(data, theme, preset),
        "terminal_card" => compile_terminal_card(data, theme, preset),
        "kpi_dashboard" => compile_kpi_dashboard(data, theme, preset),
        "quote_card" => compile_quote_card(data, theme, preset),
        "comparison_card" => compile_comparison_card(data, theme, preset),
        "changelog_card" => compile_changelog_card(data, theme, preset),
        _ => Err(ZStudioError::TemplateNotFound {
            id: template_id.to_string(),
        }),
    }
}

fn compile_og_card(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let eyebrow = str_field(data, "eyebrow", "ANNOUNCEMENT");
    let title = str_field(data, "title", "Autonomous Engineering in Pure Rust");
    let subtitle = str_field(
        data,
        "subtitle",
        "Zero external runtimes, deterministic layout, and sub-second rendering across SVG, PNG, and WebP.",
    );
    let author = str_field(data, "author", "Zenko Studio");
    let url = str_field(data, "url", "github.com/aswin402/zenko");
    let badges = {
        let b = str_list_field(data, "badges");
        if b.is_empty() {
            vec!["Pure Rust".into(), "Zero Browser".into(), "60/30/10".into()]
        } else {
            b
        }
    };

    let badge_nodes: Vec<SceneNode> = badges
        .into_iter()
        .enumerate()
        .map(|(i, b)| SceneNode::Badge {
            text: b,
            accent: i == 0,
            size: Some(13.0),
            style: BoxStyle::default(),
        })
        .collect();

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(title.clone()),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.25,
        }),
        padding: Some(56.0),
        root: Some(SceneNode::Card {
            eyebrow: None,
            title: None,
            subtitle: None,
            accent_bar: true,
            gap: Some(24.0),
            style: BoxStyle {
                padding: Some(44.0),
                radius: Some(20.0),
                ..Default::default()
            },
            children: vec![
                SceneNode::Badge {
                    text: eyebrow,
                    accent: true,
                    size: Some(12.5),
                    style: BoxStyle::default(),
                },
                SceneNode::Text {
                    text: title,
                    size: Some(50.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.14),
                    max_lines: Some(3),
                    letter_spacing: Some(-1.0),
                    style: BoxStyle::default(),
                },
                SceneNode::Text {
                    text: subtitle,
                    size: Some(21.0),
                    bold: false,
                    italic: false,
                    mono: false,
                    color: Some("muted".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.45),
                    max_lines: Some(3),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
                SceneNode::Spacer {
                    width: None,
                    height: None,
                    flex: Some(1.0),
                },
                SceneNode::Row {
                    gap: Some(12.0),
                    align: FlexAlign::Center,
                    justify: FlexJustify::Between,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::Row {
                            gap: Some(10.0),
                            align: FlexAlign::Center,
                            justify: FlexJustify::Start,
                            style: BoxStyle::default(),
                            children: badge_nodes,
                        },
                        SceneNode::Text {
                            text: format!("{author}  ·  {url}"),
                            size: Some(14.5),
                            bold: false,
                            italic: false,
                            mono: true,
                            color: Some("muted".into()),
                            align: TextAlign::Right,
                            line_height: Some(1.2),
                            max_lines: Some(1),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                    ],
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_code_showcase(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let title = str_field(data, "title", "Deterministic Scene Compilation");
    let subtitle = str_field(
        data,
        "subtitle",
        "Pure-Rust SIMD rendering with zero headless browser overhead.",
    );
    let filename = str_field(data, "filename", "src/studio.rs");
    let language = str_field(data, "language", "rust");
    let code = str_field(
        data,
        "code",
        "pub fn render_frame(scene: &StudioCanvasSpec) -> ZStudioResult<Vec<u8>> {\n    let resolved = resolve_scene(scene)?;\n    render_to_png(&resolved)\n}",
    );
    let highlight_lines: Vec<usize> = data
        .and_then(|v| v.get("highlight_lines"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect()
        })
        .unwrap_or_else(|| vec![2]);

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(title.clone()),
        background: Some(BackgroundSpec::LineGrid {
            color: "bg".into(),
            line_color: "border".into(),
            spacing: 40.0,
        }),
        padding: Some(52.0),
        root: Some(SceneNode::Column {
            gap: Some(20.0),
            align: FlexAlign::Stretch,
            justify: FlexJustify::Start,
            style: BoxStyle::default(),
            children: vec![
                SceneNode::Text {
                    text: title,
                    size: Some(34.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.2),
                    max_lines: Some(2),
                    letter_spacing: Some(-0.6),
                    style: BoxStyle::default(),
                },
                SceneNode::Text {
                    text: subtitle,
                    size: Some(17.0),
                    bold: false,
                    italic: false,
                    mono: false,
                    color: Some("muted".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.4),
                    max_lines: Some(2),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
                SceneNode::CodeBlock {
                    code,
                    language: Some(language),
                    filename: Some(filename),
                    line_numbers: true,
                    highlight_lines,
                    font_size: Some(16.0),
                    style: BoxStyle {
                        flex: Some(1.0),
                        ..Default::default()
                    },
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_terminal_card(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let title = str_field(data, "title", "Single-Binary Workflow");
    let shell_title = str_field(data, "shell_title", "zenko — zsh");
    let footer = str_field(data, "footer", "Built with Zenko ZStudio");
    let entries: Vec<TerminalEntry> = data
        .and_then(|v| v.get("commands"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    if let Some(cmd) = item.as_str() {
                        Some(TerminalEntry {
                            command: cmd.to_string(),
                            output: None,
                            accent_output: false,
                        })
                    } else {
                        serde_json::from_value::<TerminalEntry>(item.clone()).ok()
                    }
                })
                .collect()
        })
        .filter(|v: &Vec<TerminalEntry>| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                TerminalEntry {
                    command: "just verify".into(),
                    output: Some("✓ WebUI built cleanly\n✓ 44/44 pure-Rust tests passed".into()),
                    accent_output: true,
                },
                TerminalEntry {
                    command: "zenko status".into(),
                    output: Some("RSS: 42 MB  ·  Zero Node.js  ·  Ready".into()),
                    accent_output: false,
                },
            ]
        });

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(title.clone()),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.2,
        }),
        padding: Some(52.0),
        root: Some(SceneNode::Column {
            gap: Some(20.0),
            align: FlexAlign::Stretch,
            justify: FlexJustify::Start,
            style: BoxStyle::default(),
            children: vec![
                SceneNode::Text {
                    text: title,
                    size: Some(34.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.2),
                    max_lines: Some(2),
                    letter_spacing: Some(-0.5),
                    style: BoxStyle::default(),
                },
                SceneNode::Terminal {
                    title: Some(shell_title),
                    prompt: Some("$".into()),
                    entries,
                    font_size: Some(15.5),
                    style: BoxStyle {
                        flex: Some(1.0),
                        ..Default::default()
                    },
                },
                SceneNode::Text {
                    text: footer,
                    size: Some(13.5),
                    bold: false,
                    italic: false,
                    mono: true,
                    color: Some("muted".into()),
                    align: TextAlign::Right,
                    line_height: Some(1.2),
                    max_lines: Some(1),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_kpi_dashboard(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let title = str_field(data, "title", "Performance Benchmark Snapshot");
    let subtitle = str_field(data, "subtitle", "Pure-Rust latency, throughput, and memory profile");
    let footnote = str_field(data, "footnote", "Measured on local CPU · Zero external services");

    let metrics: Vec<SceneNode> = data
        .and_then(|v| v.get("metrics"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .enumerate()
                .filter_map(|(i, item)| {
                    let label = item.get("label")?.as_str()?.to_string();
                    let value = item.get("value")?.as_str()?.to_string();
                    let delta = item.get("delta").and_then(Value::as_str).map(ToOwned::to_owned);
                    let accent = item.get("accent").and_then(Value::as_bool).unwrap_or(i == 0);
                    let sparkline = item
                        .get("sparkline")
                        .and_then(Value::as_array)
                        .map(|s| s.iter().filter_map(Value::as_f64).collect())
                        .unwrap_or_default();
                    Some(SceneNode::StatTile {
                        label,
                        value,
                        delta,
                        accent,
                        sparkline,
                        style: BoxStyle::default(),
                    })
                })
                .collect()
        })
        .filter(|v: &Vec<SceneNode>| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                SceneNode::StatTile {
                    label: "Frame Latency".into(),
                    value: "14 ms".into(),
                    delta: Some("-92% vs Chrome".into()),
                    accent: true,
                    sparkline: vec![120.0, 84.0, 52.0, 29.0, 14.0],
                    style: BoxStyle::default(),
                },
                SceneNode::StatTile {
                    label: "Peak RSS".into(),
                    value: "54 MB".into(),
                    delta: Some("-89% RAM".into()),
                    accent: false,
                    sparkline: vec![512.0, 280.0, 140.0, 72.0, 54.0],
                    style: BoxStyle::default(),
                },
                SceneNode::StatTile {
                    label: "Determinism".into(),
                    value: "100%".into(),
                    delta: Some("Bit-exact".into()),
                    accent: false,
                    sparkline: vec![90.0, 95.0, 98.0, 100.0, 100.0],
                    style: BoxStyle::default(),
                },
            ]
        });

    let chart: ChartSpec = data
        .and_then(|v| v.get("chart"))
        .and_then(|c| serde_json::from_value(c.clone()).ok())
        .unwrap_or_else(|| ChartSpec {
            kind: zenko_zcraft::charts::ChartKind::Column,
            title: Some("Render Throughput (frames/sec)".into()),
            categories: vec!["720p".into(), "1080p".into(), "OG Card".into(), "Diagram".into()],
            series: vec![zenko_zcraft::charts::ChartSeries {
                name: "ZStudio Rust".into(),
                values: vec![92.0, 58.0, 118.0, 140.0],
            }],
            ..Default::default()
        });

    let cols = metrics.len().clamp(1, 4);

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(title.clone()),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 32.0,
            dot_radius: 1.15,
        }),
        padding: Some(52.0),
        root: Some(SceneNode::Column {
            gap: Some(24.0),
            align: FlexAlign::Stretch,
            justify: FlexJustify::Start,
            style: BoxStyle::default(),
            children: vec![
                SceneNode::Column {
                    gap: Some(6.0),
                    align: FlexAlign::Stretch,
                    justify: FlexJustify::Start,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::Text {
                            text: title,
                            size: Some(38.0),
                            bold: true,
                            italic: false,
                            mono: false,
                            color: Some("fg".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.15),
                            max_lines: Some(2),
                            letter_spacing: Some(-0.6),
                            style: BoxStyle::default(),
                        },
                        SceneNode::Text {
                            text: subtitle,
                            size: Some(18.0),
                            bold: false,
                            italic: false,
                            mono: false,
                            color: Some("muted".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.35),
                            max_lines: Some(2),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                    ],
                },
                SceneNode::Grid {
                    columns: cols,
                    gap: Some(20.0),
                    style: BoxStyle::default(),
                    children: metrics,
                },
                SceneNode::Chart {
                    chart,
                    style: BoxStyle {
                        flex: Some(1.0),
                        ..Default::default()
                    },
                },
                SceneNode::Text {
                    text: footnote,
                    size: Some(13.0),
                    bold: false,
                    italic: false,
                    mono: true,
                    color: Some("muted".into()),
                    align: TextAlign::Right,
                    line_height: Some(1.2),
                    max_lines: Some(1),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_architecture_poster(
    data: Option<&Value>,
    theme: Option<String>,
    preset_override: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let mut diag: DiagramSpec = data
        .and_then(|v| v.get("diagram"))
        .and_then(|d| serde_json::from_value(d.clone()).ok())
        .unwrap_or_else(|| DiagramSpec {
            kind: crate::constants::DiagramKind::Architecture,
            title: Some(str_field(data, "title", "System Architecture")),
            subtitle: Some(str_field(
                data,
                "subtitle",
                "Deterministic pure-Rust request and rendering pipeline",
            )),
            theme: theme.clone(),
            direction: crate::constants::RankDirection::LeftRight,
            nodes: vec![
                crate::diagram::DiagramNodeSpec {
                    id: "client".into(),
                    label: "Agent / Prompt".into(),
                    subtitle: Some("JSON IR".into()),
                    accent: true,
                    ..Default::default()
                },
                crate::diagram::DiagramNodeSpec {
                    id: "layout".into(),
                    label: "Layout Solver".into(),
                    subtitle: Some("Flexbox + Sugiyama".into()),
                    ..Default::default()
                },
                crate::diagram::DiagramNodeSpec {
                    id: "raster".into(),
                    label: "Vello CPU SIMD".into(),
                    subtitle: Some("PNG / WebP / SVG".into()),
                    ..Default::default()
                },
            ],
            edges: vec![
                crate::diagram::DiagramEdgeSpec {
                    from: "client".into(),
                    to: "layout".into(),
                    label: Some("validate".into()),
                    accent: true,
                    ..Default::default()
                },
                crate::diagram::DiagramEdgeSpec {
                    from: "layout".into(),
                    to: "raster".into(),
                    label: Some("draw cmds".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    if diag.theme.is_none() {
        diag.theme = theme;
    }
    if diag.title.is_none() {
        diag.title = Some(str_field(data, "title", "System Architecture"));
    }
    if let Some(p_id) = preset_override.as_deref()
        && let Some(preset) = resolve_canvas_preset(p_id)
    {
        diag.width = Some(preset.width);
        diag.height = Some(preset.height);
    }
    compile_diagram_to_scene(&diag)
}

fn compile_quote_card(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let eyebrow = str_field(data, "eyebrow", "ENGINEERING PRINCIPLE");
    let quote = str_field(
        data,
        "quote",
        "Make invalid states unrepresentable, keep dependencies minimal, and prove every invariant with deterministic tests.",
    );
    let author = str_field(data, "author", "Zenko");
    let role = str_field(data, "role", "Pure-Rust Agent Runtime");

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(eyebrow.clone()),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 32.0,
            dot_radius: 1.25,
        }),
        padding: Some(80.0),
        root: Some(SceneNode::Card {
            eyebrow: Some(eyebrow),
            title: None,
            subtitle: None,
            accent_bar: true,
            gap: Some(32.0),
            style: BoxStyle {
                padding: Some(60.0),
                radius: Some(24.0),
                ..Default::default()
            },
            children: vec![
                SceneNode::Spacer {
                    width: None,
                    height: None,
                    flex: Some(1.0),
                },
                SceneNode::Text {
                    text: format!("“{quote}”"),
                    size: Some(42.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.3),
                    max_lines: Some(6),
                    letter_spacing: Some(-0.6),
                    style: BoxStyle::default(),
                },
                SceneNode::Spacer {
                    width: None,
                    height: None,
                    flex: Some(1.0),
                },
                SceneNode::Column {
                    gap: Some(6.0),
                    align: FlexAlign::Stretch,
                    justify: FlexJustify::Start,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::Text {
                            text: author,
                            size: Some(22.0),
                            bold: true,
                            italic: false,
                            mono: false,
                            color: Some("accent".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.2),
                            max_lines: Some(1),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                        SceneNode::Text {
                            text: role,
                            size: Some(16.0),
                            bold: false,
                            italic: false,
                            mono: true,
                            color: Some("muted".into()),
                            align: TextAlign::Left,
                            line_height: Some(1.2),
                            max_lines: Some(1),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                    ],
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_comparison_card(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let title = str_field(data, "title", "Architecture Comparison");
    let subtitle = str_field(data, "subtitle", "Browser-bound vs native pure-Rust media rendering");
    let left_title = str_field(data, "left_title", "Headless Browser Stack");
    let right_title = str_field(data, "right_title", "Zenko ZStudio (Pure Rust)");
    let left_items = {
        let v = str_list_field(data, "left_items");
        if v.is_empty() {
            vec![
                "500–900 MB Chromium + Node RSS".into(),
                "Slow IPC frame screenshot loop".into(),
                "External FFmpeg & font race conditions".into(),
            ]
        } else {
            v
        }
    };
    let right_items = {
        let v = str_list_field(data, "right_items");
        if v.is_empty() {
            vec![
                "< 60 MB single-binary footprint".into(),
                "Direct Vello CPU SIMD rasterization".into(),
                "Deterministic layout + built-in QA gate".into(),
            ]
        } else {
            v
        }
    };

    let make_bullets = |items: Vec<String>, accent: bool| -> Vec<SceneNode> {
        items
            .into_iter()
            .map(|item| SceneNode::Text {
                text: format!("•  {item}"),
                size: Some(17.0),
                bold: false,
                italic: false,
                mono: false,
                color: Some(if accent { "fg".into() } else { "muted".into() }),
                align: TextAlign::Left,
                line_height: Some(1.45),
                max_lines: Some(3),
                letter_spacing: None,
                style: BoxStyle::default(),
            })
            .collect()
    };

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(title.clone()),
        background: Some(BackgroundSpec::LineGrid {
            color: "bg".into(),
            line_color: "border".into(),
            spacing: 40.0,
        }),
        padding: Some(52.0),
        root: Some(SceneNode::Column {
            gap: Some(24.0),
            align: FlexAlign::Stretch,
            justify: FlexJustify::Start,
            style: BoxStyle::default(),
            children: vec![
                SceneNode::Text {
                    text: title,
                    size: Some(36.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.2),
                    max_lines: Some(2),
                    letter_spacing: Some(-0.6),
                    style: BoxStyle::default(),
                },
                SceneNode::Text {
                    text: subtitle,
                    size: Some(17.0),
                    bold: false,
                    italic: false,
                    mono: false,
                    color: Some("muted".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.35),
                    max_lines: Some(2),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
                SceneNode::Grid {
                    columns: 2,
                    gap: Some(24.0),
                    style: BoxStyle {
                        flex: Some(1.0),
                        ..Default::default()
                    },
                    children: vec![
                        SceneNode::Card {
                            eyebrow: Some("BEFORE".into()),
                            title: Some(left_title),
                            subtitle: None,
                            accent_bar: false,
                            gap: Some(14.0),
                            style: BoxStyle {
                                padding: Some(28.0),
                                ..Default::default()
                            },
                            children: make_bullets(left_items, false),
                        },
                        SceneNode::Card {
                            eyebrow: Some("RECOMMENDED".into()),
                            title: Some(right_title),
                            subtitle: None,
                            accent_bar: true,
                            gap: Some(14.0),
                            style: BoxStyle {
                                padding: Some(28.0),
                                stroke: Some("accent".into()),
                                stroke_width: Some(1.6),
                                ..Default::default()
                            },
                            children: make_bullets(right_items, true),
                        },
                    ],
                },
            ],
        }),
        ..Default::default()
    })
}

fn compile_changelog_card(
    data: Option<&Value>,
    theme: Option<String>,
    preset: Option<String>,
) -> ZStudioResult<StudioCanvasSpec> {
    let version = str_field(data, "version", "v0.1.273");
    let date = str_field(data, "date", "2026-12-23");
    let title = str_field(data, "title", "Introducing Zenko ZStudio");
    let footer = str_field(data, "footer", "100% Pure Rust · Zero External Runtimes");
    let highlights = {
        let h = str_list_field(data, "highlights");
        if h.is_empty() {
            vec![
                "SIMD Vello CPU vector & OpenType text rasterization".into(),
                "Sugiyama deterministic Architecture, Sequence, State, ER & Mindmap diagrams".into(),
                "8 built-in 60/30/10 visual card & code showcase templates".into(),
            ]
        } else {
            h
        }
    };

    let rows: Vec<SceneNode> = highlights
        .into_iter()
        .map(|item| SceneNode::Text {
            text: format!("▸  {item}"),
            size: Some(18.5),
            bold: false,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Left,
            line_height: Some(1.45),
            max_lines: Some(2),
            letter_spacing: None,
            style: BoxStyle::default(),
        })
        .collect();

    Ok(StudioCanvasSpec {
        preset,
        theme,
        title: Some(format!("{version} — {title}")),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.2,
        }),
        padding: Some(52.0),
        root: Some(SceneNode::Card {
            eyebrow: None,
            title: None,
            subtitle: None,
            accent_bar: true,
            gap: Some(18.0),
            style: BoxStyle {
                padding: Some(40.0),
                fill: Some(PaintSpec::Color("surface".into())),
                ..Default::default()
            },
            children: vec![
                SceneNode::Row {
                    gap: Some(14.0),
                    align: FlexAlign::Center,
                    justify: FlexJustify::Between,
                    style: BoxStyle::default(),
                    children: vec![
                        SceneNode::Badge {
                            text: version,
                            accent: true,
                            size: Some(14.0),
                            style: BoxStyle::default(),
                        },
                        SceneNode::Text {
                            text: date,
                            size: Some(14.0),
                            bold: false,
                            italic: false,
                            mono: true,
                            color: Some("muted".into()),
                            align: TextAlign::Right,
                            line_height: Some(1.2),
                            max_lines: Some(1),
                            letter_spacing: None,
                            style: BoxStyle::default(),
                        },
                    ],
                },
                SceneNode::Text {
                    text: title,
                    size: Some(40.0),
                    bold: true,
                    italic: false,
                    mono: false,
                    color: Some("fg".into()),
                    align: TextAlign::Left,
                    line_height: Some(1.18),
                    max_lines: Some(2),
                    letter_spacing: Some(-0.8),
                    style: BoxStyle::default(),
                },
                SceneNode::Column {
                    gap: Some(12.0),
                    align: FlexAlign::Stretch,
                    justify: FlexJustify::Start,
                    style: BoxStyle {
                        flex: Some(1.0),
                        ..Default::default()
                    },
                    children: rows,
                },
                SceneNode::Text {
                    text: footer,
                    size: Some(13.5),
                    bold: false,
                    italic: false,
                    mono: true,
                    color: Some("muted".into()),
                    align: TextAlign::Right,
                    line_height: Some(1.2),
                    max_lines: Some(1),
                    letter_spacing: None,
                    style: BoxStyle::default(),
                },
            ],
        }),
        ..Default::default()
    })
}
