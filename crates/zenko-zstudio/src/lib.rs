//! Zenko ZStudio — 100% pure-Rust browserless visual media, SVG, diagram, and motion
//! graphics engine (zero Chromium, zero Node.js, zero Python, zero external runtimes).
//!
//! Phase 1 capabilities:
//! - Unified declarative Scene Graph IR (`scene`) sharing Zenko's 60/30/10 themes & `FontBundle`
//! - Deterministic Flexbox / Grid / Stack layout solver + visual contrast/overflow QA audit (`layout`)
//! - Direct SIMD `vello_cpu` rasterization to PNG & WebP with OpenType `rustybuzz` shaping (`render_raster`)
//! - Crisp standalone SVG 1.1/2.0 serializer (`render_svg`)
//! - Pure-Rust Sugiyama layered graph & multi-diagram engine (`diagram`: Flowchart, Architecture, Sequence, State, ERD, Mindmap)
//! - Zero-regex SVG path parser with elliptical arcs & parametric Bezier trim (`svg_path`)
//! - 8 declarative 60/30/10 studio templates (`templates`)

pub mod constants;
pub mod diagram;
pub mod error;
pub mod layout;
pub mod render_raster;
pub mod render_svg;
pub mod scene;
pub mod svg_path;
pub mod templates;
pub mod text_shape;

pub use constants::{
    CANVAS_PRESETS, CanvasPreset, DIAGRAM_KIND_NAMES, DiagramKind, RankDirection, Rgba8,
    STUDIO_IMAGE_FORMATS, STUDIO_TEMPLATES, StudioImageFormat, StudioTemplateDescriptor,
    resolve_canvas_preset,
};
pub use diagram::{
    DiagramEdgeSpec, DiagramGroupSpec, DiagramNodeSpec, DiagramSpec, SequenceMessageSpec,
    compile_diagram_to_scene,
};
pub use error::{ZStudioError, ZStudioResult};
pub use layout::{DrawCmd, ResolvedScene, resolve_scene};
pub use render_raster::{
    StudioRasterSession, render_scene_to_pixmap, render_scene_to_png, render_scene_to_webp,
};
pub use render_svg::render_scene_to_svg;
pub use scene::{
    BackgroundSpec, BoxStyle, FlexAlign, FlexJustify, GradientPaintSpec, GradientStopSpec,
    ImageFit, LayoutAudit, PaintSpec, ResolvedPaint, SceneNode, ShadowSpec, StudioCanvasSpec,
    StudioRenderReceipt, TerminalEntry, TextAlign,
};
pub use svg_path::{bez_path_to_svg_d, parse_svg_path_d, trim_bez_path};
pub use templates::{
    StudioTemplateInfo, compile_studio_template, find_studio_template, list_studio_templates,
};

use serde_json::Value;

/// Renders a `StudioCanvasSpec` to the requested output format (`svg`, `png`, or `webp`)
/// along with a structured `StudioRenderReceipt` containing layout/contrast QA metrics.
pub fn render_studio_scene(
    spec: &StudioCanvasSpec,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let resolved = resolve_scene(spec)?;
    let bytes = match format {
        StudioImageFormat::Svg => render_scene_to_svg(&resolved).into_bytes(),
        StudioImageFormat::Png => render_scene_to_png(&resolved)?,
        StudioImageFormat::Webp => render_scene_to_webp(&resolved)?,
    };
    let receipt = StudioRenderReceipt {
        format: format.extension().to_string(),
        width: resolved.width,
        height: resolved.height,
        bytes: bytes.len(),
        theme: resolved.theme_id.to_string(),
        audit: resolved.audit,
    };
    Ok((bytes, receipt))
}

/// Compiles and renders a `DiagramSpec` directly to SVG, PNG, or WebP.
pub fn render_studio_diagram(
    spec: &DiagramSpec,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let scene = compile_diagram_to_scene(spec)?;
    render_studio_scene(&scene, format)
}

/// Compiles and renders a named ZStudio template directly to SVG, PNG, or WebP.
pub fn render_studio_template(
    template_id: &str,
    data: Option<&Value>,
    theme: Option<String>,
    preset_override: Option<String>,
    format: StudioImageFormat,
) -> ZStudioResult<(Vec<u8>, StudioRenderReceipt)> {
    let scene = compile_studio_template(template_id, data, theme, preset_override)?;
    render_studio_scene(&scene, format)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn phase1_all_8_templates_render_svg_png_and_webp_cleanly() {
        assert_eq!(list_studio_templates(None).len(), 8);
        for desc in STUDIO_TEMPLATES {
            let (svg_bytes, svg_rcpt) =
                render_studio_template(desc.id, None, None, None, StudioImageFormat::Svg)
                    .unwrap_or_else(|e| panic!("svg failed for {}: {e}", desc.id));
            let svg = String::from_utf8(svg_bytes).expect("valid utf8 svg");
            assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
            assert!(svg_rcpt.audit.draw_command_count >= 4);

            let (png_bytes, png_rcpt) = render_studio_template(
                desc.id,
                None,
                None,
                Some("avatar".into()),
                StudioImageFormat::Png,
            )
            .unwrap_or_else(|e| panic!("png failed for {}: {e}", desc.id));
            assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert_eq!(png_rcpt.width, 512);
            assert_eq!(png_rcpt.height, 512);
        }

        // Verify WebP encoding on OG card
        let (webp_bytes, webp_rcpt) = render_studio_template(
            "og_card",
            Some(&json!({
                "eyebrow": "ZENKO ZSTUDIO",
                "title": "Pure-Rust Visual Media Engine",
                "badges": ["Vello CPU", "Sugiyama", "Zero Browser"]
            })),
            None,
            None,
            StudioImageFormat::Webp,
        )
        .expect("render og_card webp");
        assert!(webp_bytes.len() > 256);
        assert_eq!(&webp_bytes[0..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");
        assert_eq!(webp_rcpt.width, 1200);
        assert_eq!(webp_rcpt.height, 630);
    }

    #[test]
    fn phase1_all_six_diagram_kinds_compile_and_render_with_cycles_and_clusters() {
        // 1. Architecture with cycle + cluster groups
        let arch = DiagramSpec {
            kind: DiagramKind::Architecture,
            title: Some("Zenko Runtime Pipeline".into()),
            direction: RankDirection::LeftRight,
            nodes: vec![
                DiagramNodeSpec {
                    id: "in".into(),
                    label: "Prompt".into(),
                    accent: true,
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "orch".into(),
                    label: "Orchestrator".into(),
                    subtitle: Some("Rust Tokio".into()),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "tools".into(),
                    label: "Tool Registry".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "out".into(),
                    label: "Artifact".into(),
                    shape: Some("pill".into()),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "in".into(),
                    to: "orch".into(),
                    label: Some("parse".into()),
                    accent: true,
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "orch".into(),
                    to: "tools".into(),
                    label: Some("dispatch".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "tools".into(),
                    to: "orch".into(),
                    label: Some("feedback".into()),
                    dashed: true,
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "orch".into(),
                    to: "out".into(),
                    label: Some("emit".into()),
                    ..Default::default()
                },
            ],
            groups: vec![DiagramGroupSpec {
                id: "core".into(),
                label: "Core Engine".into(),
                nodes: vec!["orch".into(), "tools".into()],
            }],
            ..Default::default()
        };
        let (arch_png, rcpt) =
            render_studio_diagram(&arch, StudioImageFormat::Png).expect("arch png");
        assert!(arch_png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(rcpt.audit.draw_command_count >= 12);

        // 2. Sequence diagram
        let seq = DiagramSpec {
            kind: DiagramKind::Sequence,
            title: Some("Render Handshake".into()),
            actors: vec!["User".into(), "Agent".into(), "ZStudio".into()],
            messages: vec![
                SequenceMessageSpec {
                    from: "User".into(),
                    to: "Agent".into(),
                    label: "Create diagram".into(),
                    accent: true,
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "Agent".into(),
                    to: "ZStudio".into(),
                    label: "compile_diagram".into(),
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "ZStudio".into(),
                    to: "ZStudio".into(),
                    label: "Sugiyama layout".into(),
                    ..Default::default()
                },
                SequenceMessageSpec {
                    from: "ZStudio".into(),
                    to: "User".into(),
                    label: "SVG + PNG".into(),
                    dashed: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (seq_svg, _) = render_studio_diagram(&seq, StudioImageFormat::Svg).expect("seq svg");
        let seq_str = String::from_utf8(seq_svg).unwrap();
        assert!(seq_str.contains("Sugiyama layout"));

        // 3. State machine (double_circle + self-loop)
        let fsm = DiagramSpec {
            kind: DiagramKind::State,
            nodes: vec![
                DiagramNodeSpec {
                    id: "idle".into(),
                    label: "Idle".into(),
                    shape: Some("circle".into()),
                    accent: true,
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "run".into(),
                    label: "Running".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "done".into(),
                    label: "Done".into(),
                    shape: Some("double_circle".into()),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "idle".into(),
                    to: "run".into(),
                    label: Some("start".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "run".into(),
                    to: "run".into(),
                    label: Some("tick".into()),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "run".into(),
                    to: "done".into(),
                    label: Some("finish".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(render_studio_diagram(&fsm, StudioImageFormat::Svg).is_ok());

        // 4. ERD with entity fields
        let erd = DiagramSpec {
            kind: DiagramKind::Erd,
            nodes: vec![
                DiagramNodeSpec {
                    id: "users".into(),
                    label: "users".into(),
                    accent: true,
                    fields: vec!["PK id: ulid".into(), "email: text".into()],
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "projects".into(),
                    label: "projects".into(),
                    fields: vec!["PK id: ulid".into(), "FK owner_id: ulid".into()],
                    ..Default::default()
                },
            ],
            edges: vec![DiagramEdgeSpec {
                from: "users".into(),
                to: "projects".into(),
                label: Some("1 : N".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(render_studio_diagram(&erd, StudioImageFormat::Png).is_ok());

        // 5. Mindmap radial layout
        let mm = DiagramSpec {
            kind: DiagramKind::Mindmap,
            title: Some("ZStudio Map".into()),
            nodes: vec![
                DiagramNodeSpec {
                    id: "root".into(),
                    label: "ZStudio".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "img".into(),
                    label: "Images".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "diag".into(),
                    label: "Diagrams".into(),
                    ..Default::default()
                },
                DiagramNodeSpec {
                    id: "vid".into(),
                    label: "Video".into(),
                    ..Default::default()
                },
            ],
            edges: vec![
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "img".into(),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "diag".into(),
                    ..Default::default()
                },
                DiagramEdgeSpec {
                    from: "root".into(),
                    to: "vid".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(render_studio_diagram(&mm, StudioImageFormat::Svg).is_ok());
    }

    #[test]
    fn phase1_svg_path_parser_arcs_trim_and_safety_bounds() {
        let p = parse_svg_path_d("M 10 10 L 110 10 A 40 40 0 0 1 150 50 C 150 90 90 120 10 100 Z");
        assert!(p.elements().len() >= 5);
        let half = trim_bez_path(&p, 0.0, 0.5);
        assert!(!half.elements().is_empty());
        assert!(!bez_path_to_svg_d(&half).is_empty());

        // Dimension bounds fail cleanly without panic
        let huge = StudioCanvasSpec {
            width: Some(10000),
            height: Some(10000),
            ..Default::default()
        };
        assert!(render_studio_scene(&huge, StudioImageFormat::Png).is_err());

        // Non-ASCII invalid hex never panics
        let theme = zenko_zcraft::constants::resolve_theme(None);
        assert_eq!(Rgba8::resolve("日本", theme), None);
        assert_eq!(Rgba8::resolve("#ea5829", theme), Some(Rgba8::new(234, 88, 41, 255)));
    }
}
