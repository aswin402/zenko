//! Pure-Rust ECMA-376 Native Editable DrawingML Chart Compiler, Parser & `krilla` Vector Renderer.
//!
//! Generates standards-compliant `<c:chartSpace>` XML parts usable inside both `.xlsx`
//! (`xl/charts/chartN.xml`) and `.pptx` (`ppt/charts/chartN.xml`), parses them back via our
//! zero-regex XML FSM (`scan_xml_events`), and renders matching crisp vector charts directly onto
//! `krilla` PDF surfaces for zero-LibreOffice PDF/PNG previews.
//!
//! Strictly follows the active 60/30/10 `DocumentTheme` palette with zero competing rainbow colors.

use crate::constants::{CHART_SI_SUFFIXES, DocumentTheme, Rgb8, ooxml_ns};
use crate::fonts::{FontBundle, FontRole};
use crate::ooxml::{XmlEvent, decode_xml_entities, escape_xml, scan_xml_events};
use crate::word::inspect::{extract_xml_attr, local_name};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    #[default]
    Column,
    Bar,
    Line,
    Pie,
    Area,
}

impl ChartKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Column => "column",
            Self::Bar => "bar",
            Self::Line => "line",
            Self::Pie => "pie",
            Self::Area => "area",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChartSpec {
    #[serde(default)]
    pub kind: ChartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    #[serde(default = "default_true")]
    pub show_legend: bool,
    #[serde(default)]
    pub show_values: bool,
    /// Optional 0-based anchor column when embedded inside an Excel sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_col: Option<u16>,
    /// Optional 0-based anchor row when embedded inside an Excel sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_row: Option<u32>,
}

fn default_true() -> bool {
    true
}

fn hex_rgb(c: Rgb8) -> String {
    c.to_hex()
}

fn blend_rgb(a: Rgb8, b: Rgb8, t: f32) -> Rgb8 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { ((f32::from(x) * (1.0 - t)) + (f32::from(y) * t)).round() as u8 };
    Rgb8::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

/// Harmonious 60/30/10 tonal chart series palette derived strictly from the active `DocumentTheme`.
pub fn chart_series_color(theme: &DocumentTheme, idx: usize) -> Rgb8 {
    match idx % 6 {
        0 => theme.accent,
        1 => theme.ink_primary,
        2 => theme.ink_muted,
        3 => blend_rgb(theme.accent, theme.ink_primary, 0.42),
        4 => blend_rgb(theme.accent, theme.surface_alt, 0.45),
        _ => blend_rgb(theme.ink_muted, theme.border, 0.35),
    }
}

/// Compiles a `ChartSpec` into standards-compliant ECMA-376 DrawingML `<c:chartSpace>` XML
/// with embedded `<c:strCache>` and `<c:numCache>` values so Excel, PowerPoint, and LibreOffice
/// display and edit the chart natively.
pub fn render_chart_space_xml(spec: &ChartSpec, theme: &DocumentTheme) -> String {
    let title_xml = match spec.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => format!(
            concat!(
                r#"<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p>"#,
                r#"<a:pPr><a:defRPr sz="1400" b="1"><a:solidFill><a:srgbClr val="{ink}"/></a:solidFill></a:defRPr></a:pPr>"#,
                r#"<a:r><a:rPr lang="en-US" sz="1400" b="1"><a:solidFill><a:srgbClr val="{ink}"/></a:solidFill></a:rPr>"#,
                r#"<a:t>{title}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>"#
            ),
            ink = hex_rgb(theme.ink_primary),
            title = escape_xml(t),
        ),
        // `<c:autoTitleDeleted val="{auto_del}"/>` is already emitted once in `<c:chart>` below.
        None => String::new(),
    };

    let cat_count = spec.categories.len();
    let mut cat_pts = String::new();
    for (i, cat) in spec.categories.iter().enumerate() {
        cat_pts.push_str(&format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, escape_xml(cat)));
    }
    let cat_block = format!(
        r#"<c:cat><c:strLit><c:ptCount val="{cat_count}"/>{cat_pts}</c:strLit></c:cat>"#
    );

    let mut ser_xml = String::new();
    for (s_idx, ser) in spec.series.iter().enumerate() {
        let color_hex = hex_rgb(chart_series_color(theme, s_idx));
        let mut val_pts = String::new();
        for (v_idx, &v) in ser.values.iter().enumerate() {
            let safe_v = if v.is_finite() { v } else { 0.0 };
            val_pts.push_str(&format!(r#"<c:pt idx="{v_idx}"><c:v>{safe_v}</c:v></c:pt>"#));
        }

        // For Pie charts, assign distinct tonal `<c:dPt>` fills to each slice!
        let mut dpt_xml = String::new();
        if spec.kind == ChartKind::Pie {
            for i in 0..ser.values.len() {
                let slice_hex = hex_rgb(chart_series_color(theme, i));
                dpt_xml.push_str(&format!(
                    r#"<c:dPt><c:idx val="{i}"/><c:spPr><a:solidFill><a:srgbClr val="{slice_hex}"/></a:solidFill></c:spPr></c:dPt>"#
                ));
            }
        }

        let sp_pr = match spec.kind {
            ChartKind::Line => format!(
                r#"<c:spPr><a:ln w="28575"><a:solidFill><a:srgbClr val="{color_hex}"/></a:solidFill></a:ln></c:spPr>"#
            ),
            ChartKind::Pie => String::new(),
            ChartKind::Column | ChartKind::Bar | ChartKind::Area => format!(
                r#"<c:spPr><a:solidFill><a:srgbClr val="{color_hex}"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>"#
            ),
        };

        let val_lbl = if spec.show_values {
            r#"<c:dLbls><c:showVal val="1"/></c:dLbls>"#
        } else {
            ""
        };

        ser_xml.push_str(&format!(
            concat!(
                r#"<c:ser><c:idx val="{s_idx}"/><c:order val="{s_idx}"/>"#,
                r#"<c:tx><c:v>{name}</c:v></c:tx>{sp_pr}{dpt_xml}{val_lbl}{cat_block}"#,
                r#"<c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="{vc}"/>{val_pts}</c:numLit></c:val></c:ser>"#
            ),
            s_idx = s_idx,
            name = escape_xml(&ser.name),
            sp_pr = sp_pr,
            dpt_xml = dpt_xml,
            val_lbl = val_lbl,
            cat_block = cat_block,
            vc = ser.values.len(),
            val_pts = val_pts,
        ));
    }

    let plot_body = match spec.kind {
        ChartKind::Column => format!(
            concat!(
                r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>"#,
                r#"{ser_xml}<c:axId val="1001"/><c:axId val="1002"/></c:barChart>{axes}"#
            ),
            ser_xml = ser_xml,
            axes = cartesian_axes_xml(theme, "b", "l"),
        ),
        ChartKind::Bar => format!(
            concat!(
                r#"<c:barChart><c:barDir val="bar"/><c:grouping val="clustered"/><c:varyColors val="0"/>"#,
                r#"{ser_xml}<c:axId val="1001"/><c:axId val="1002"/></c:barChart>{axes}"#
            ),
            ser_xml = ser_xml,
            axes = cartesian_axes_xml(theme, "l", "b"),
        ),
        ChartKind::Line => format!(
            concat!(
                r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>"#,
                r#"{ser_xml}<c:marker val="1"/><c:axId val="1001"/><c:axId val="1002"/></c:lineChart>{axes}"#
            ),
            ser_xml = ser_xml,
            axes = cartesian_axes_xml(theme, "b", "l"),
        ),
        ChartKind::Area => format!(
            concat!(
                r#"<c:areaChart><c:grouping val="standard"/><c:varyColors val="0"/>"#,
                r#"{ser_xml}<c:axId val="1001"/><c:axId val="1002"/></c:areaChart>{axes}"#
            ),
            ser_xml = ser_xml,
            axes = cartesian_axes_xml(theme, "b", "l"),
        ),
        ChartKind::Pie => format!(
            r#"<c:pieChart><c:varyColors val="1"/>{ser_xml}</c:pieChart>"#,
            ser_xml = ser_xml,
        ),
    };

    let legend_xml = if spec.show_legend {
        format!(
            r#"<c:legend><c:legendPos val="b"/><c:overlay val="0"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="950"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:defRPr></a:pPr></a:p></c:txPr></c:legend>"#,
            hex_rgb(theme.ink_muted)
        )
    } else {
        String::new()
    };

    let bg_hex = hex_rgb(theme.surface);
    let border_hex = hex_rgb(theme.border);

    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<c:chartSpace xmlns:c="{ns_chart}" xmlns:a="{ns_a}" xmlns:r="{ns_r}">"#,
            r#"<c:roundedCorners val="0"/>"#,
            r#"<c:chart>{title_xml}<c:autoTitleDeleted val="{auto_del}"/>"#,
            r#"<c:plotArea><c:layout/>{plot_body}</c:plotArea>"#,
            r#"{legend_xml}<c:plotVisOnly val="1"/></c:chart>"#,
            r#"<c:spPr><a:solidFill><a:srgbClr val="{bg_hex}"/></a:solidFill>"#,
            r#"<a:ln w="9525"><a:solidFill><a:srgbClr val="{border_hex}"/></a:solidFill></a:ln></c:spPr>"#,
            r#"</c:chartSpace>"#
        ),
        ns_chart = ooxml_ns::NS_DRAWINGML_CHART,
        ns_a = ooxml_ns::NS_DRAWINGML_MAIN,
        ns_r = ooxml_ns::NS_DOC_RELS,
        title_xml = title_xml,
        auto_del = u8::from(spec.title.as_deref().map(str::trim).unwrap_or("").is_empty()),
        plot_body = plot_body,
        legend_xml = legend_xml,
        bg_hex = bg_hex,
        border_hex = border_hex,
    )
}

fn cartesian_axes_xml(theme: &DocumentTheme, cat_pos: &str, val_pos: &str) -> String {
    let muted = hex_rgb(theme.ink_muted);
    let border = hex_rgb(theme.border);
    format!(
        concat!(
            r#"<c:catAx><c:axId val="1001"/><c:scaling><c:orientation val="minMax"/></c:scaling>"#,
            r#"<c:delete val="0"/><c:axPos val="{cat_pos}"/>"#,
            r#"<c:tickLblPos val="nextTo"/>"#,
            r#"<c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="{border}"/></a:solidFill></a:ln></c:spPr>"#,
            r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"><a:solidFill><a:srgbClr val="{muted}"/></a:solidFill></a:defRPr></a:pPr></a:p></c:txPr>"#,
            r#"<c:crossAx val="1002"/><c:crosses val="autoZero"/></c:catAx>"#,
            r#"<c:valAx><c:axId val="1002"/><c:scaling><c:orientation val="minMax"/></c:scaling>"#,
            r#"<c:delete val="0"/><c:axPos val="{val_pos}"/>"#,
            r#"<c:majorGridlines><c:spPr><a:ln w="6350"><a:solidFill><a:srgbClr val="{border}"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>"#,
            r#"<c:tickLblPos val="nextTo"/>"#,
            r#"<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>"#,
            r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="900"><a:solidFill><a:srgbClr val="{muted}"/></a:solidFill></a:defRPr></a:pPr></a:p></c:txPr>"#,
            r#"<c:crossAx val="1001"/><c:crosses val="autoZero"/></c:valAx>"#
        ),
        cat_pos = cat_pos,
        val_pos = val_pos,
        border = border,
        muted = muted,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartSeriesSlot {
    None,
    Title,
    Categories,
    Values,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartTextTarget {
    None,
    ChartTitle,
    SeriesValue,
}

/// Zero-regex typed FSM parser converting any OOXML `<c:chartSpace>` XML (`xl/charts/chart*.xml`
/// or `ppt/charts/chart*.xml`) back into a `ChartSpec` for inspection and pure-Rust PDF/PNG previews.
pub fn parse_chart_space_xml(xml: &str) -> Option<ChartSpec> {
    let mut spec = ChartSpec {
        show_legend: false,
        ..Default::default()
    };
    let mut detected_chart = false;
    let mut in_title = false;
    let mut in_ser = false;
    let mut ser_slot = ChartSeriesSlot::None;
    let mut text_target = ChartTextTarget::None;
    let mut title_buf = String::new();
    let mut cur_ser = ChartSeries::default();
    let mut text_buf = String::new();

    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                "barChart" => {
                    detected_chart = true;
                    spec.kind = ChartKind::Column;
                }
                "lineChart" => {
                    detected_chart = true;
                    spec.kind = ChartKind::Line;
                }
                "pieChart" | "doughnutChart" => {
                    detected_chart = true;
                    spec.kind = ChartKind::Pie;
                }
                "areaChart" => {
                    detected_chart = true;
                    spec.kind = ChartKind::Area;
                }
                "title" if !in_ser => {
                    in_title = true;
                    title_buf.clear();
                }
                "legend" => spec.show_legend = true,
                "ser" => {
                    in_ser = true;
                    ser_slot = ChartSeriesSlot::None;
                    cur_ser = ChartSeries::default();
                }
                "tx" if in_ser => ser_slot = ChartSeriesSlot::Title,
                "cat" if in_ser => ser_slot = ChartSeriesSlot::Categories,
                "val" if in_ser => ser_slot = ChartSeriesSlot::Values,
                "t" if in_title => text_target = ChartTextTarget::ChartTitle,
                "v" if in_ser => {
                    text_target = ChartTextTarget::SeriesValue;
                    text_buf.clear();
                }
                "barDir" if extract_xml_attr(attrs_raw, "val").as_deref() == Some("bar") => {
                    spec.kind = ChartKind::Bar;
                }
                _ => {}
            },
            XmlEvent::EmptyTag { name, attrs_raw } => match local_name(name) {
                "barDir" if extract_xml_attr(attrs_raw, "val").as_deref() == Some("bar") => {
                    spec.kind = ChartKind::Bar;
                }
                "showVal" if extract_xml_attr(attrs_raw, "val").as_deref() == Some("1") => {
                    spec.show_values = true;
                }
                _ => {}
            },
            XmlEvent::Text(raw) => match text_target {
                ChartTextTarget::ChartTitle => title_buf.push_str(&decode_xml_entities(raw)),
                ChartTextTarget::SeriesValue => text_buf.push_str(&decode_xml_entities(raw)),
                ChartTextTarget::None => {}
            },
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" if text_target == ChartTextTarget::ChartTitle => {
                    text_target = ChartTextTarget::None;
                }
                "title" if in_title => {
                    in_title = false;
                    let trimmed = title_buf.trim().to_string();
                    if !trimmed.is_empty() {
                        spec.title = Some(trimmed);
                    }
                }
                "v" if text_target == ChartTextTarget::SeriesValue => {
                    text_target = ChartTextTarget::None;
                    let val = text_buf.trim().to_string();
                    match ser_slot {
                        ChartSeriesSlot::Title if !val.is_empty() => cur_ser.name = val,
                        ChartSeriesSlot::Categories if spec.series.is_empty() => {
                            spec.categories.push(val);
                        }
                        ChartSeriesSlot::Values => {
                            cur_ser.values.push(val.parse::<f64>().unwrap_or(0.0));
                        }
                        _ => {}
                    }
                }
                "tx" | "cat" | "val" => ser_slot = ChartSeriesSlot::None,
                "ser" if in_ser => {
                    in_ser = false;
                    ser_slot = ChartSeriesSlot::None;
                    if cur_ser.name.is_empty() {
                        cur_ser.name = format!("Series {}", spec.series.len() + 1);
                    }
                    spec.series.push(std::mem::take(&mut cur_ser));
                }
                _ => {}
            },
        }
    }

    (detected_chart && !spec.series.is_empty()).then_some(spec)
}

/// Renders a crisp pure-Rust `krilla` vector chart directly onto `surface` within `(x, y, w, h)`
/// points, strictly inheriting `DocumentTheme`'s 60/30/10 palette.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart_on_surface(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    if w < 40.0 || h < 40.0 || spec.series.is_empty() {
        return;
    }

    // Card frame (30% secondary surface + hairline border)
    draw_filled_rect(surface, x, y, w, h, theme.surface, 1.0);
    draw_stroked_rect(surface, x, y, w, h, 0.8, theme.border);

    let mut top_pad = 14.0_f32;
    if let Some(title) = spec.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        draw_text_simple(
            surface,
            fonts,
            FontRole::Bold,
            12.5,
            x + 14.0,
            y + 22.0,
            title,
            theme.ink_primary,
        );
        top_pad = 36.0;
    }

    let legend_h = if spec.show_legend { 24.0 } else { 8.0 };
    let px = x + 48.0;
    let py = y + top_pad;
    let pw = (w - 64.0).max(20.0);
    let ph = (h - top_pad - legend_h - 26.0).max(20.0);

    match spec.kind {
        ChartKind::Pie => {
            draw_pie_chart(surface, fonts, theme, spec, x + 16.0, py, w - 32.0, h - top_pad - 16.0);
            return;
        }
        ChartKind::Bar => {
            draw_horizontal_bar_chart(surface, fonts, theme, spec, px + 26.0, py, (pw - 26.0).max(20.0), ph);
        }
        ChartKind::Column => {
            draw_column_chart(surface, fonts, theme, spec, px, py, pw, ph);
        }
        ChartKind::Line => {
            draw_line_or_area_chart(surface, fonts, theme, spec, px, py, pw, ph, false);
        }
        ChartKind::Area => {
            draw_line_or_area_chart(surface, fonts, theme, spec, px, py, pw, ph, true);
        }
    }

    if spec.show_legend {
        draw_legend(surface, fonts, theme, spec, x + 16.0, y + h - 14.0, w - 32.0);
    }
}

/// Heckbert (Graphics Gems) 1-2-5 Nice-Number Axis Ceiling Algorithm:
/// computes a clean round upper bound divisible cleanly across `tick_count` gridlines
/// (`{1, 2, 5, 10} * 10^k`), eliminating awkward fractional ticks like `79.8, 159.5, 239.3`.
pub fn nice_axis_ceil(raw_max: f64, tick_count: usize) -> f64 {
    if !raw_max.is_finite() || raw_max <= 0.0 {
        return 10.0;
    }
    let ticks = tick_count.max(2) as f64;
    let rough_step = raw_max / ticks;
    let mag = 10_f64.powf(rough_step.log10().floor());
    let norm = rough_step / mag;
    let nice_mult = match norm {
        n if n <= 1.0 => 1.0,
        n if n <= 2.0 => 2.0,
        n if n <= 5.0 => 5.0,
        _ => 10.0,
    };
    let nice_step = nice_mult * mag;
    ((raw_max / nice_step).ceil().max(ticks)) * nice_step
}

fn max_value_clean(spec: &ChartSpec) -> f64 {
    let raw = spec
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .filter(|v| v.is_finite())
        .fold(0.0_f64, f64::max);
    nice_axis_ceil(raw, 4)
}

fn format_tick(v: f64) -> String {
    let abs_v = v.abs();
    if let Some(&(scale, suffix)) = CHART_SI_SUFFIXES.iter().find(|&&(s, _)| abs_v >= s) {
        let scaled = v / scale;
        return match (scaled - scaled.round()).abs() < 1e-6 {
            true => format!("{}{suffix}", scaled.round() as i64),
            false => format!("{scaled:.1}{suffix}"),
        };
    }
    match (v - v.round()).abs() < 1e-6 {
        true => format!("{}", v.round() as i64),
        false => format!("{v:.1}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_grid_and_y_axis(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
    max_val: f64,
) {
    let ticks = 4usize;
    for t in 0..=ticks {
        let frac = t as f32 / ticks as f32;
        let gy = py + ph - frac * ph;
        draw_line(surface, px, gy, px + pw, gy, 0.5, theme.border);
        let label = format_tick(max_val * f64::from(frac));
        let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &label);
        draw_text_simple(
            surface,
            fonts,
            FontRole::Regular,
            8.0,
            (px - 6.0 - tw).max(px - 44.0),
            gy + 2.5,
            &label,
            theme.ink_muted,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_column_chart(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
) {
    let max_val = max_value_clean(spec);
    draw_grid_and_y_axis(surface, fonts, theme, px, py, pw, ph, max_val);

    let n_cats = spec
        .categories
        .len()
        .max(spec.series.iter().map(|s| s.values.len()).max().unwrap_or(1))
        .max(1);
    let n_ser = spec.series.len().max(1);
    let group_w = pw / n_cats as f32;
    let inner_w = group_w * 0.72;
    let bar_w = (inner_w / n_ser as f32).clamp(3.0, 42.0);
    let total_bars_w = bar_w * n_ser as f32;

    // Precompute final label left edge so interior labels never collide with the right-clamped end tick.
    let last_cat_left = spec.categories.get(n_cats.saturating_sub(1)).map_or(px + pw, |cat| {
        let clipped = clip_label(cat, 12);
        let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &clipped);
        let max_lx = (px + pw - tw).max(px);
        (px + ((n_cats.saturating_sub(1)) as f32 + 0.5) * group_w - tw * 0.5).clamp(px, max_lx)
    });
    let mut last_right_x = f32::NEG_INFINITY;

    for c in 0..n_cats {
        let gx = px + (c as f32) * group_w + (group_w - total_bars_w) * 0.5;
        for (s_idx, ser) in spec.series.iter().enumerate() {
            let v = ser.values.get(c).copied().unwrap_or(0.0).max(0.0);
            let bh = ((v / max_val) as f32).clamp(0.0, 1.0) * ph;
            let bx = gx + (s_idx as f32) * bar_w;
            let by = py + ph - bh;
            draw_filled_rect(
                surface,
                bx + 0.6,
                by,
                (bar_w - 1.2).max(1.5),
                bh,
                chart_series_color(theme, s_idx),
                1.0,
            );
            if spec.show_values && bh > 2.0 {
                let lbl = format_tick(v);
                draw_text_simple(
                    surface,
                    fonts,
                    FontRole::Regular,
                    7.5,
                    bx,
                    (by - 3.0).max(py + 8.0),
                    &lbl,
                    theme.ink_muted,
                );
            }
        }
        if let Some(cat) = spec.categories.get(c) {
            let clipped = clip_label(cat, 12);
            let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &clipped);
            let max_lx = (px + pw - tw).max(px);
            let cx = (px + (c as f32 + 0.5) * group_w - tw * 0.5).clamp(px, max_lx);
            let is_last = c + 1 == n_cats;
            let fits_prev = cx >= last_right_x + 8.0;
            let fits_end = is_last || (cx + tw + 8.0 <= last_cat_left);
            if fits_prev && fits_end {
                draw_text_simple(
                    surface,
                    fonts,
                    FontRole::Regular,
                    8.0,
                    cx,
                    py + ph + 13.0,
                    &clipped,
                    theme.ink_muted,
                );
                last_right_x = cx + tw;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_horizontal_bar_chart(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
) {
    let max_val = max_value_clean(spec);
    let n_cats = spec
        .categories
        .len()
        .max(spec.series.iter().map(|s| s.values.len()).max().unwrap_or(1))
        .max(1);
    let n_ser = spec.series.len().max(1);
    let row_h = ph / n_cats as f32;
    let bar_h = ((row_h * 0.72) / n_ser as f32).clamp(3.0, 26.0);

    // Vertical gridlines
    for t in 0..=4 {
        let frac = t as f32 / 4.0;
        let gx = px + frac * pw;
        draw_line(surface, gx, py, gx, py + ph, 0.5, theme.border);
        let lbl = format_tick(max_val * f64::from(frac));
        draw_text_simple(
            surface,
            fonts,
            FontRole::Regular,
            7.5,
            gx - 6.0,
            py + ph + 12.0,
            &lbl,
            theme.ink_muted,
        );
    }

    for c in 0..n_cats {
        let ry = py + (c as f32) * row_h + (row_h - bar_h * n_ser as f32) * 0.5;
        if let Some(cat) = spec.categories.get(c) {
            let clipped = clip_label(cat, 10);
            let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &clipped);
            draw_text_simple(
                surface,
                fonts,
                FontRole::Regular,
                8.0,
                (px - 6.0 - tw).max(px - 68.0),
                ry + bar_h * 0.75,
                &clipped,
                theme.ink_muted,
            );
        }
        for (s_idx, ser) in spec.series.iter().enumerate() {
            let v = ser.values.get(c).copied().unwrap_or(0.0).max(0.0);
            let bw = ((v / max_val) as f32).clamp(0.0, 1.0) * pw;
            draw_filled_rect(
                surface,
                px,
                ry + (s_idx as f32) * bar_h + 0.5,
                bw,
                (bar_h - 1.0).max(1.5),
                chart_series_color(theme, s_idx),
                1.0,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line_or_area_chart(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
    filled_area: bool,
) {
    let max_val = max_value_clean(spec);
    draw_grid_and_y_axis(surface, fonts, theme, px, py, pw, ph, max_val);

    let n_pts = spec
        .categories
        .len()
        .max(spec.series.iter().map(|s| s.values.len()).max().unwrap_or(2))
        .max(2);
    let step_x = pw / (n_pts - 1).max(1) as f32;

    for (s_idx, ser) in spec.series.iter().enumerate() {
        let color = chart_series_color(theme, s_idx);
        let pts: Vec<(f32, f32)> = ser
            .values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let vx = px + (i as f32) * step_x;
                let vy = py + ph - ((v.max(0.0) / max_val) as f32).clamp(0.0, 1.0) * ph;
                (vx, vy)
            })
            .collect();
        if pts.is_empty() {
            continue;
        }

        if filled_area && pts.len() >= 2 {
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0, py + ph);
            for &(vx, vy) in &pts {
                pb.line_to(vx, vy);
            }
            if let Some(&(last_x, _)) = pts.last() {
                pb.line_to(last_x, py + ph);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                surface.set_stroke(None);
                surface.set_fill(Some(make_fill(color, 0.22)));
                surface.draw_path(&path);
            }
        }

        if pts.len() >= 2 {
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0, pts[0].1);
            for &(vx, vy) in &pts[1..] {
                pb.line_to(vx, vy);
            }
            if let Some(path) = pb.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(make_stroke(color, 2.0)));
                surface.draw_path(&path);
            }
        }

        for &(vx, vy) in &pts {
            draw_filled_rect(surface, vx - 2.2, vy - 2.2, 4.4, 4.4, color, 1.0);
        }
    }

    let n_lbls = spec.categories.len();
    let last_lbl_left = spec.categories.last().map_or(px + pw, |cat| {
        let clipped = clip_label(cat, 10);
        let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &clipped);
        let max_lx = (px + pw - tw).max(px);
        (px + ((n_lbls.saturating_sub(1)) as f32) * step_x - tw * 0.5).clamp(px, max_lx)
    });
    let mut last_right_x = f32::NEG_INFINITY;

    for (i, cat) in spec.categories.iter().enumerate() {
        let clipped = clip_label(cat, 10);
        let tw = fonts.face(FontRole::Regular).measure_width_pt(8.0, &clipped);
        let max_lx = (px + pw - tw).max(px);
        let lx = (px + (i as f32) * step_x - tw * 0.5).clamp(px, max_lx);
        let is_last = i + 1 == n_lbls;
        let fits_prev = lx >= last_right_x + 10.0;
        let fits_end = is_last || (lx + tw + 10.0 <= last_lbl_left);
        if !fits_prev || !fits_end {
            continue;
        }
        draw_text_simple(
            surface,
            fonts,
            FontRole::Regular,
            8.0,
            lx,
            py + ph + 13.0,
            &clipped,
            theme.ink_muted,
        );
        last_right_x = lx + tw;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_pie_chart(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let Some(ser) = spec.series.first() else {
        return;
    };
    let total: f64 = ser.values.iter().copied().filter(|v| v.is_finite() && *v > 0.0).sum();
    if total <= 0.0 {
        return;
    }

    let radius = (w * 0.30).min(h * 0.44).max(18.0);
    let cx = x + radius + 18.0;
    let cy = y + h * 0.5;
    let mut start_angle = -std::f32::consts::FRAC_PI_2;

    for (i, &val) in ser.values.iter().enumerate() {
        if !val.is_finite() || val <= 0.0 {
            continue;
        }
        let sweep = ((val / total) as f32) * std::f32::consts::TAU;
        let steps = ((sweep * 20.0).ceil() as usize).clamp(4, 48);
        let mut pb = PathBuilder::new();
        pb.move_to(cx, cy);
        for s in 0..=steps {
            let ang = start_angle + sweep * (s as f32 / steps as f32);
            pb.line_to(cx + radius * ang.cos(), cy + radius * ang.sin());
        }
        pb.close();
        if let Some(path) = pb.finish() {
            surface.set_stroke(Some(make_stroke(theme.surface, 1.0)));
            surface.set_fill(Some(make_fill(chart_series_color(theme, i), 1.0)));
            surface.draw_path(&path);
        }
        start_angle += sweep;
    }

    // Side legend with percentages
    let lx = cx + radius + 24.0;
    let mut ly = y + 18.0;
    for (i, &val) in ser.values.iter().enumerate() {
        if ly > y + h - 8.0 {
            break;
        }
        let pct = (val.max(0.0) / total) * 100.0;
        let cat = spec
            .categories
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("Slice {}", i + 1));
        let lbl = format!("{} ({pct:.1}%)", clip_label(&cat, 18));
        draw_filled_rect(surface, lx, ly - 7.0, 8.0, 8.0, chart_series_color(theme, i), 1.0);
        draw_text_simple(
            surface,
            fonts,
            FontRole::Regular,
            9.0,
            lx + 13.0,
            ly,
            &lbl,
            theme.ink_primary,
        );
        ly += 17.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_legend(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    theme: &DocumentTheme,
    spec: &ChartSpec,
    x: f32,
    baseline_y: f32,
    max_w: f32,
) {
    let mut cx = x;
    for (i, ser) in spec.series.iter().enumerate() {
        let lbl = clip_label(&ser.name, 16);
        let tw = fonts.face(FontRole::Regular).measure_width_pt(8.5, &lbl);
        if cx + 14.0 + tw > x + max_w {
            break;
        }
        draw_filled_rect(surface, cx, baseline_y - 7.0, 8.0, 8.0, chart_series_color(theme, i), 1.0);
        draw_text_simple(
            surface,
            fonts,
            FontRole::Regular,
            8.5,
            cx + 11.0,
            baseline_y,
            &lbl,
            theme.ink_muted,
        );
        cx += 22.0 + tw;
    }
}

fn clip_label(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    pb.finish()
}

fn make_fill(c: Rgb8, opacity: f32) -> Fill {
    Fill {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn make_stroke(c: Rgb8, width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        width,
        miter_limit: 4.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        opacity: NormalizedF32::ONE,
        dash: None,
    }
}

fn draw_filled_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Rgb8,
    opacity: f32,
) {
    if let Some(path) = rect_path(x, y, w, h) {
        surface.set_stroke(None);
        surface.set_fill(Some(make_fill(color, opacity)));
        surface.draw_path(&path);
    }
}

fn draw_stroked_rect(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    width: f32,
    color: Rgb8,
) {
    if let Some(path) = rect_path(x, y, w, h) {
        surface.set_fill(None);
        surface.set_stroke(Some(make_stroke(color, width)));
        surface.draw_path(&path);
    }
}

fn draw_line(
    surface: &mut krilla::surface::Surface<'_>,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: f32,
    color: Rgb8,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(make_stroke(color, width)));
        surface.draw_path(&path);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_simple(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    role: FontRole,
    size_pt: f32,
    x: f32,
    y: f32,
    text: &str,
    color: Rgb8,
) {
    if text.is_empty() {
        return;
    }
    surface.set_stroke(None);
    surface.set_fill(Some(make_fill(color, 1.0)));
    surface.draw_text(
        Point::from_xy(x, y),
        fonts.face(role).krilla.clone(),
        size_pt,
        text,
        false,
        TextDirection::Auto,
    );
}
