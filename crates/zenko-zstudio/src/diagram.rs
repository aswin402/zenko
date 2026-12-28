//! Pure-Rust Deterministic Multi-Diagram Engine (Sugiyama Layered Graph, Architecture
//! Clusters, Sequence Diagrams, State Machines, ER Diagrams, and Radial Mindmaps).
//!
//! Compiles directly into a `StudioCanvasSpec` so every diagram renders identically to crisp
//! SVG, PNG, or WebP and can be animated step-by-step in Phase 2/3.

use crate::constants::{
    DiagramKind, MAX_DIAGRAM_EDGES, MAX_DIAGRAM_NODES, RankDirection,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::scene::{
    BackgroundSpec, BoxStyle, PaintSpec, SceneNode, ShadowSpec, StudioCanvasSpec, TextAlign,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagramSpec {
    #[serde(default)]
    pub kind: DiagramKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub direction: RankDirection,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Nodes for `flowchart`, `architecture`, `state`, `erd`, `mindmap`.
    #[serde(default)]
    pub nodes: Vec<DiagramNodeSpec>,
    /// Edges for `flowchart`, `architecture`, `state`, `erd`, `mindmap`.
    #[serde(default)]
    pub edges: Vec<DiagramEdgeSpec>,
    /// Optional visual clusters/subgraphs (`architecture` / `flowchart`).
    #[serde(default)]
    pub groups: Vec<DiagramGroupSpec>,
    /// Actors for `sequence` diagrams.
    #[serde(default)]
    pub actors: Vec<String>,
    /// Messages for `sequence` diagrams.
    #[serde(default)]
    pub messages: Vec<SequenceMessageSpec>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagramNodeSpec {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Shape hint: `rect`, `rounded`, `pill`, `diamond`, `database`, `circle`, `double_circle`.
    #[serde(default)]
    pub shape: Option<String>,
    /// Highlight this node with the 10% theme accent.
    #[serde(default)]
    pub accent: bool,
    /// Optional fields/attributes (used by `erd` entities).
    #[serde(default)]
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagramEdgeSpec {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub accent: bool,
    #[serde(default)]
    pub bidirectional: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiagramGroupSpec {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SequenceMessageSpec {
    pub from: String,
    pub to: String,
    pub label: String,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub accent: bool,
}

/// Compiles a `DiagramSpec` into a deterministic `StudioCanvasSpec`.
pub fn compile_diagram_to_scene(spec: &DiagramSpec) -> ZStudioResult<StudioCanvasSpec> {
    if spec.nodes.len() > MAX_DIAGRAM_NODES {
        return Err(ZStudioError::diagram(format!(
            "diagram exceeds max {MAX_DIAGRAM_NODES} nodes"
        )));
    }
    if spec.edges.len() > MAX_DIAGRAM_EDGES {
        return Err(ZStudioError::diagram(format!(
            "diagram exceeds max {MAX_DIAGRAM_EDGES} edges"
        )));
    }

    match spec.kind {
        DiagramKind::Sequence => compile_sequence_diagram(spec),
        DiagramKind::Mindmap => compile_mindmap_diagram(spec),
        DiagramKind::Flowchart
        | DiagramKind::Architecture
        | DiagramKind::State
        | DiagramKind::Erd => compile_sugiyama_diagram(spec),
    }
}

fn build_header_layers(
    title: Option<&str>,
    subtitle: Option<&str>,
    width: f32,
) -> (Vec<SceneNode>, f32) {
    let mut layers = Vec::new();
    let mut top = 36.0;
    if let Some(t) = title {
        layers.push(SceneNode::Text {
            text: t.to_string(),
            size: Some(26.0),
            bold: true,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(2),
            letter_spacing: Some(-0.4),
            style: BoxStyle {
                x: Some(44.0),
                y: Some(top),
                width: Some(width - 88.0),
                height: Some(36.0),
                ..Default::default()
            },
        });
        top += 36.0;
    }
    if let Some(sub) = subtitle {
        layers.push(SceneNode::Text {
            text: sub.to_string(),
            size: Some(14.5),
            bold: false,
            italic: false,
            mono: false,
            color: Some("muted".into()),
            align: TextAlign::Left,
            line_height: Some(1.35),
            max_lines: Some(2),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(44.0),
                y: Some(top),
                width: Some(width - 88.0),
                height: Some(26.0),
                ..Default::default()
            },
        });
        top += 28.0;
    }
    (layers, top + 16.0)
}

/// Deterministic Sugiyama layered graph solver:
/// 1. Cycle breaking (DFS back-edge detection)
/// 2. Longest-path topological rank assignment
/// 3. 4-pass weighted barycenter crossing minimization
/// 4. Balanced coordinate placement + cluster boxes + cubic Bezier edge routing
fn compile_sugiyama_diagram(spec: &DiagramSpec) -> ZStudioResult<StudioCanvasSpec> {
    if spec.nodes.is_empty() {
        return Err(ZStudioError::diagram("diagram requires at least one node"));
    }

    let n = spec.nodes.len();
    let id_to_idx: HashMap<&str, usize> = spec
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();

    // 1. Build adjacency & detect back-edges via deterministic DFS for cycle removal.
    let mut raw_edges: Vec<(usize, usize, usize)> = Vec::with_capacity(spec.edges.len());
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (e_idx, edge) in spec.edges.iter().enumerate() {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) {
            raw_edges.push((u, v, e_idx));
            if u != v {
                adj[u].push(v);
            }
        }
    }

    let mut state = vec![0u8; n]; // 0 = unvisited, 1 = on stack, 2 = done
    let mut reversed_edges: HashSet<(usize, usize)> = HashSet::new();
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        // Iterative DFS (zero stack overflow risk)
        let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
        state[start] = 1;
        while let Some((u, next_i)) = stack.pop() {
            if next_i < adj[u].len() {
                stack.push((u, next_i + 1));
                let v = adj[u][next_i];
                if state[v] == 1 {
                    reversed_edges.insert((u, v));
                } else if state[v] == 0 {
                    state[v] = 1;
                    stack.push((v, 0));
                }
            } else {
                state[u] = 2;
            }
        }
    }

    // Build acyclic DAG adjacency for ranking
    let mut dag_out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut dag_in: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut in_deg = vec![0usize; n];
    for &(u, v, _) in &raw_edges {
        if u == v {
            continue;
        }
        let (a, b) = if reversed_edges.contains(&(u, v)) {
            (v, u)
        } else {
            (u, v)
        };
        if !dag_out[a].contains(&b) {
            dag_out[a].push(b);
            dag_in[b].push(a);
            in_deg[b] += 1;
        }
    }

    // 2. Longest-path topological rank assignment (Kahn's algorithm)
    let mut rank = vec![0usize; n];
    let mut queue: VecDeque<usize> = (0..n).filter(|&i| in_deg[i] == 0).collect();
    let mut processed = 0usize;
    while let Some(u) = queue.pop_front() {
        processed += 1;
        for &v in &dag_out[u] {
            if rank[v] < rank[u] + 1 {
                rank[v] = rank[u] + 1;
            }
            in_deg[v] = in_deg[v].saturating_sub(1);
            if in_deg[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    // Fallback for any disconnected cycle node
    if processed < n {
        for (i, r) in rank.iter_mut().enumerate() {
            if in_deg[i] > 0 {
                *r = i % 4;
            }
        }
    }

    let max_rank = rank.iter().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_rank + 1];
    for (idx, &r) in rank.iter().enumerate() {
        layers[r].push(idx);
    }

    // 3. 4-pass weighted barycenter crossing minimization (down-sweep & up-sweep)
    for _pass in 0..4 {
        // Down-sweep
        for r in 1..layers.len() {
            let prev_pos: HashMap<usize, usize> = layers[r - 1]
                .iter()
                .enumerate()
                .map(|(p, &node)| (node, p))
                .collect();
            layers[r].sort_by(|&a, &b| {
                let ba = barycenter(&dag_in[a], &prev_pos);
                let bb = barycenter(&dag_in[b], &prev_pos);
                ba.total_cmp(&bb).then_with(|| a.cmp(&b))
            });
        }
        // Up-sweep
        for r in (0..layers.len().saturating_sub(1)).rev() {
            let next_pos: HashMap<usize, usize> = layers[r + 1]
                .iter()
                .enumerate()
                .map(|(p, &node)| (node, p))
                .collect();
            layers[r].sort_by(|&a, &b| {
                let ba = barycenter(&dag_out[a], &next_pos);
                let bb = barycenter(&dag_out[b], &next_pos);
                ba.total_cmp(&bb).then_with(|| a.cmp(&b))
            });
        }
    }

    // Reverse layers for BottomUp / RightLeft directions
    if matches!(spec.direction, RankDirection::BottomUp | RankDirection::RightLeft) {
        layers.reverse();
    }

    let horizontal = matches!(
        spec.direction,
        RankDirection::LeftRight | RankDirection::RightLeft
    );

    // 4. Compute deterministic node sizes & canvas geometry
    let is_erd = matches!(spec.kind, DiagramKind::Erd);
    let node_sizes: Vec<(f32, f32)> = spec
        .nodes
        .iter()
        .map(|node| {
            let shape = node.shape.as_deref().unwrap_or("rounded");
            if shape == "circle" || shape == "double_circle" {
                let d = (node.label.len() as f32 * 8.5 + 36.0).clamp(64.0, 124.0);
                return (d, d);
            }
            let max_text_chars = node
                .fields
                .iter()
                .map(|f| f.len())
                .chain(node.subtitle.as_ref().map(|s| s.len()))
                .chain(std::iter::once(node.label.len()))
                .max()
                .unwrap_or(8);
            let w = ((max_text_chars as f32) * 8.6 + 44.0).clamp(150.0, 290.0);
            let h = if is_erd && !node.fields.is_empty() {
                44.0 + (node.fields.len() as f32) * 24.0 + 12.0
            } else if node.subtitle.is_some() {
                74.0
            } else {
                56.0
            };
            (w, h)
        })
        .collect();

    let layer_gap = if horizontal { 110.0 } else { 88.0 };
    let sibling_gap = if horizontal { 42.0 } else { 52.0 };
    let margin_x = 64.0;
    let header_dummy_w = spec.width.unwrap_or(1400) as f32;
    let (mut scene_layers, start_y) =
        build_header_layers(spec.title.as_deref(), spec.subtitle.as_deref(), header_dummy_w);

    // Compute per-layer extents
    let layer_primary: Vec<f32> = layers
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|&idx| if horizontal { node_sizes[idx].0 } else { node_sizes[idx].1 })
                .fold(0.0_f32, f32::max)
        })
        .collect();
    let layer_cross: Vec<f32> = layers
        .iter()
        .map(|layer| {
            let sum: f32 = layer
                .iter()
                .map(|&idx| if horizontal { node_sizes[idx].1 } else { node_sizes[idx].0 })
                .sum();
            sum + sibling_gap * (layer.len().saturating_sub(1) as f32)
        })
        .collect();

    let total_primary: f32 = layer_primary.iter().sum::<f32>()
        + layer_gap * (layers.len().saturating_sub(1) as f32);
    let max_cross: f32 = layer_cross.iter().copied().fold(320.0_f32, f32::max);

    let auto_w = if horizontal {
        (total_primary + margin_x * 2.0).clamp(960.0, 2400.0)
    } else {
        (max_cross + margin_x * 2.0).clamp(960.0, 2400.0)
    };
    let auto_h = if horizontal {
        (start_y + max_cross + 72.0).clamp(620.0, 2000.0)
    } else {
        (start_y + total_primary + 72.0).clamp(620.0, 2000.0)
    };
    let canvas_w = spec.width.map_or(auto_w, |v| v as f32);
    let canvas_h = spec.height.map_or(auto_h, |v| v as f32);

    // Center diagram cleanly inside canvas
    let mut rects: Vec<(f32, f32, f32, f32)> = vec![(0.0, 0.0, 0.0, 0.0); n];
    let primary_offset = if horizontal {
        ((canvas_w - total_primary) * 0.5).max(margin_x)
    } else {
        start_y + ((canvas_h - start_y - 56.0 - total_primary) * 0.5).max(12.0)
    };

    let mut cur_primary = primary_offset;
    for (r_idx, layer) in layers.iter().enumerate() {
        let l_prim = layer_primary[r_idx];
        let l_cross = layer_cross[r_idx];
        let mut cur_cross = if horizontal {
            start_y + ((canvas_h - start_y - 48.0 - l_cross) * 0.5).max(16.0)
        } else {
            ((canvas_w - l_cross) * 0.5).max(margin_x)
        };
        for &idx in layer {
            let (nw, nh) = node_sizes[idx];
            if horizontal {
                let x = cur_primary + (l_prim - nw) * 0.5;
                let y = cur_cross;
                rects[idx] = (x, y, nw, nh);
                cur_cross += nh + sibling_gap;
            } else {
                let x = cur_cross;
                let y = cur_primary + (l_prim - nh) * 0.5;
                rects[idx] = (x, y, nw, nh);
                cur_cross += nw + sibling_gap;
            }
        }
        cur_primary += l_prim + layer_gap;
    }

    // 5. Emit optional architecture cluster bounding boxes behind edges/nodes
    for group in &spec.groups {
        let member_rects: Vec<(f32, f32, f32, f32)> = group
            .nodes
            .iter()
            .filter_map(|id| id_to_idx.get(id.as_str()).map(|&i| rects[i]))
            .collect();
        if member_rects.is_empty() {
            continue;
        }
        let min_x = member_rects.iter().map(|r| r.0).fold(f32::INFINITY, f32::min) - 24.0;
        let min_y = member_rects.iter().map(|r| r.1).fold(f32::INFINITY, f32::min) - 42.0;
        let max_x = member_rects
            .iter()
            .map(|r| r.0 + r.2)
            .fold(f32::NEG_INFINITY, f32::max)
            + 24.0;
        let max_y = member_rects
            .iter()
            .map(|r| r.1 + r.3)
            .fold(f32::NEG_INFINITY, f32::max)
            + 22.0;
        scene_layers.push(SceneNode::Rect {
            dash: vec![6.0, 5.0],
            style: BoxStyle {
                x: Some(min_x),
                y: Some(min_y),
                width: Some(max_x - min_x),
                height: Some(max_y - min_y),
                radius: Some(16.0),
                fill: Some(PaintSpec::Color("surface_soft".into())),
                stroke: Some("border".into()),
                stroke_width: Some(1.2),
                opacity: Some(0.55),
                ..Default::default()
            },
        });
        scene_layers.push(SceneNode::Text {
            text: group.label.to_uppercase(),
            size: Some(11.0),
            bold: true,
            italic: false,
            mono: true,
            color: Some("muted".into()),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: Some(0.9),
            style: BoxStyle {
                x: Some(min_x + 14.0),
                y: Some(min_y + 10.0),
                width: Some((max_x - min_x - 28.0).max(40.0)),
                height: Some(18.0),
                ..Default::default()
            },
        });
    }

    // 6. Emit smooth cubic Bezier edges with crisp arrowheads and centered label pills
    for &(u, v, e_idx) in &raw_edges {
        let edge = &spec.edges[e_idx];
        let (ux, uy, uw, uh) = rects[u];
        let (vx, vy, vw, vh) = rects[v];
        let stroke_tok = if edge.accent { "accent" } else { "muted" };

        if u == v {
            // Self-loop curve on right side
            let sx = ux + uw;
            let sy = uy + uh * 0.3;
            let ex = ux + uw;
            let ey = uy + uh * 0.72;
            let d = format!(
                "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                sx,
                sy,
                sx + 56.0,
                sy - 28.0,
                ex + 56.0,
                ey + 28.0,
                ex,
                ey
            );
            scene_layers.push(SceneNode::Path {
                d,
                morph_to: None,
                morph_progress: None,
                trim_start: None,
                trim_end: None,
                operators: Vec::new(),
                time_sec: None,
                expand_stroke_px: None,
                dashed: edge.dashed,
                style: BoxStyle {
                    stroke: Some(stroke_tok.into()),
                    stroke_width: Some(2.0),
                    ..Default::default()
                },
            });
            scene_layers.push(SceneNode::Line {
                x1: ex + 10.0,
                y1: ey,
                x2: ex,
                y2: ey,
                arrow_end: true,
                arrow_start: false,
                dashed: false,
                style: BoxStyle {
                    stroke: Some(stroke_tok.into()),
                    stroke_width: Some(2.0),
                    ..Default::default()
                },
            });
            if let Some(lbl) = &edge.label {
                emit_edge_label_pill(&mut scene_layers, sx + 56.0, uy + uh * 0.5, lbl, edge.accent);
            }
            continue;
        }

        let (x1, y1, x2, y2, c1x, c1y, c2x, c2y, mid_x, mid_y) = if horizontal {
            let forward = vx >= ux;
            let (sx, ex) = if forward {
                (ux + uw, vx)
            } else {
                (ux, vx + vw)
            };
            let sy = uy + uh * 0.5;
            let ey = vy + vh * 0.5;
            let dx = ((ex - sx).abs() * 0.45).max(34.0);
            let dir = if forward { 1.0 } else { -1.0 };
            let (c1x, c1y, c2x, c2y) = if forward {
                (sx + dx * dir, sy, ex - dx * dir, ey)
            } else {
                // Arc back-edge cleanly below
                let bow = (uh.max(vh) * 0.95).max(58.0);
                (sx, sy + bow, ex, ey + bow)
            };
            let mx = 0.125 * sx + 0.375 * c1x + 0.375 * c2x + 0.125 * ex;
            let my = 0.125 * sy + 0.375 * c1y + 0.375 * c2y + 0.125 * ey;
            (sx, sy, ex, ey, c1x, c1y, c2x, c2y, mx, my)
        } else {
            let forward = vy >= uy;
            let sx = ux + uw * 0.5;
            let ex = vx + vw * 0.5;
            let (sy, ey) = if forward {
                (uy + uh, vy)
            } else {
                (uy, vy + vh)
            };
            let dy = ((ey - sy).abs() * 0.45).max(32.0);
            let (c1x, c1y, c2x, c2y) = if forward {
                (sx, sy + dy, ex, ey - dy)
            } else {
                let bow = (uw.max(vw) * 0.72).max(80.0);
                (sx + bow, sy, ex + bow, ey)
            };
            let mx = 0.125 * sx + 0.375 * c1x + 0.375 * c2x + 0.125 * ex;
            let my = 0.125 * sy + 0.375 * c1y + 0.375 * c2y + 0.125 * ey;
            (sx, sy, ex, ey, c1x, c1y, c2x, c2y, mx, my)
        };

        let d = format!(
            "M {x1:.1} {y1:.1} C {c1x:.1} {c1y:.1} {c2x:.1} {c2y:.1} {x2:.1} {y2:.1}"
        );
        scene_layers.push(SceneNode::Path {
            d,
            morph_to: None,
            morph_progress: None,
            trim_start: None,
            trim_end: None,
            operators: Vec::new(),
            time_sec: None,
            expand_stroke_px: None,
            dashed: edge.dashed,
            style: BoxStyle {
                stroke: Some(stroke_tok.into()),
                stroke_width: Some(if edge.accent { 2.4 } else { 1.8 }),
                ..Default::default()
            },
        });
        // Tangent-aligned arrowhead at target endpoint
        scene_layers.push(SceneNode::Line {
            x1: c2x + (x2 - c2x) * 0.88,
            y1: c2y + (y2 - c2y) * 0.88,
            x2,
            y2,
            arrow_end: true,
            arrow_start: false,
            dashed: false,
            style: BoxStyle {
                stroke: Some(stroke_tok.into()),
                stroke_width: Some(if edge.accent { 2.4 } else { 1.8 }),
                ..Default::default()
            },
        });
        if edge.bidirectional {
            scene_layers.push(SceneNode::Line {
                x1: c1x + (x1 - c1x) * 0.88,
                y1: c1y + (y1 - c1y) * 0.88,
                x2: x1,
                y2: y1,
                arrow_end: true,
                arrow_start: false,
                dashed: false,
                style: BoxStyle {
                    stroke: Some(stroke_tok.into()),
                    stroke_width: Some(if edge.accent { 2.4 } else { 1.8 }),
                    ..Default::default()
                },
            });
        }
        if let Some(lbl) = &edge.label {
            emit_edge_label_pill(&mut scene_layers, mid_x, mid_y, lbl, edge.accent);
        }
    }

    // 7. Emit diagram nodes cleanly on top of edges
    for (idx, node) in spec.nodes.iter().enumerate() {
        let (nx, ny, nw, nh) = rects[idx];
        emit_diagram_node(&mut scene_layers, node, nx, ny, nw, nh, is_erd);
    }

    Ok(StudioCanvasSpec {
        preset: None,
        width: Some(canvas_w.round() as u32),
        height: Some(canvas_h.round() as u32),
        theme: spec.theme.clone(),
        title: spec.title.clone(),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.15,
        }),
        padding: Some(0.0),
        root: None,
        layers: scene_layers,
        ..Default::default()
    })
}

fn emit_diagram_node(
    layers: &mut Vec<SceneNode>,
    node: &DiagramNodeSpec,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    is_erd: bool,
) {
    let shape = node.shape.as_deref().unwrap_or("rounded");
    let stroke_tok = if node.accent { "accent" } else { "border" };
    let fill_tok = if node.accent { "accent_soft" } else { "surface" };

    if shape == "circle" || shape == "double_circle" {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let r = w.min(h) * 0.5;
        layers.push(SceneNode::Circle {
            cx,
            cy,
            r,
            style: BoxStyle {
                fill: Some(PaintSpec::Color(fill_tok.into())),
                stroke: Some(stroke_tok.into()),
                stroke_width: Some(if node.accent { 2.2 } else { 1.5 }),
                ..Default::default()
            },
        });
        if shape == "double_circle" {
            layers.push(SceneNode::Circle {
                cx,
                cy,
                r: (r - 6.0).max(4.0),
                style: BoxStyle {
                    fill: None,
                    stroke: Some(stroke_tok.into()),
                    stroke_width: Some(1.4),
                    ..Default::default()
                },
            });
        }
        layers.push(SceneNode::Text {
            text: node.label.clone(),
            size: Some(13.5),
            bold: true,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Center,
            line_height: Some(1.2),
            max_lines: Some(2),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(x + 8.0),
                y: Some(cy - 10.0),
                width: Some(w - 16.0),
                height: Some(24.0),
                ..Default::default()
            },
        });
        return;
    }

    if shape == "diamond" {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let d = format!(
            "M {cx:.1} {y:.1} L {:.1} {cy:.1} L {cx:.1} {:.1} L {x:.1} {cy:.1} Z",
            x + w,
            y + h
        );
        layers.push(SceneNode::Path {
            d,
            morph_to: None,
            morph_progress: None,
            trim_start: None,
            trim_end: None,
            operators: Vec::new(),
            time_sec: None,
            expand_stroke_px: None,
            dashed: false,
            style: BoxStyle {
                fill: Some(PaintSpec::Color(fill_tok.into())),
                stroke: Some(stroke_tok.into()),
                stroke_width: Some(if node.accent { 2.2 } else { 1.5 }),
                ..Default::default()
            },
        });
        layers.push(SceneNode::Text {
            text: node.label.clone(),
            size: Some(13.5),
            bold: true,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Center,
            line_height: Some(1.2),
            max_lines: Some(2),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(x + 18.0),
                y: Some(cy - 10.0),
                width: Some((w - 36.0).max(24.0)),
                height: Some(24.0),
                ..Default::default()
            },
        });
        return;
    }

    let radius = match shape {
        "pill" => h * 0.5,
        "rect" => 4.0,
        _ => 12.0,
    };

    layers.push(SceneNode::Rect {
        dash: Vec::new(),
        style: BoxStyle {
            x: Some(x),
            y: Some(y),
            width: Some(w),
            height: Some(h),
            radius: Some(radius),
            fill: Some(PaintSpec::Color(fill_tok.into())),
            stroke: Some(stroke_tok.into()),
            stroke_width: Some(if node.accent { 2.0 } else { 1.4 }),
            shadow: Some(ShadowSpec {
                dx: 0.0,
                dy: 6.0,
                blur: 14.0,
                alpha: 0.24,
            }),
            ..Default::default()
        },
    });

    if is_erd && !node.fields.is_empty() {
        layers.push(SceneNode::Text {
            text: node.label.clone(),
            size: Some(14.5),
            bold: true,
            italic: false,
            mono: false,
            color: Some(if node.accent { "accent".into() } else { "fg".into() }),
            align: TextAlign::Left,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(x + 14.0),
                y: Some(y + 11.0),
                width: Some(w - 28.0),
                height: Some(22.0),
                ..Default::default()
            },
        });
        layers.push(SceneNode::Line {
            x1: x,
            y1: y + 38.0,
            x2: x + w,
            y2: y + 38.0,
            arrow_end: false,
            arrow_start: false,
            dashed: false,
            style: BoxStyle {
                stroke: Some("border".into()),
                stroke_width: Some(1.0),
                ..Default::default()
            },
        });
        for (f_idx, field) in node.fields.iter().enumerate() {
            layers.push(SceneNode::Text {
                text: field.clone(),
                size: Some(12.5),
                bold: false,
                italic: false,
                mono: true,
                color: Some("muted".into()),
                align: TextAlign::Left,
                line_height: Some(1.2),
                max_lines: Some(1),
                letter_spacing: None,
                style: BoxStyle {
                    x: Some(x + 14.0),
                    y: Some(y + 46.0 + (f_idx as f32) * 24.0),
                    width: Some(w - 28.0),
                    height: Some(20.0),
                    ..Default::default()
                },
            });
        }
        return;
    }

    let label_y = if node.subtitle.is_some() {
        y + 14.0
    } else {
        y + (h - 20.0) * 0.5
    };
    layers.push(SceneNode::Text {
        text: node.label.clone(),
        size: Some(14.5),
        bold: true,
        italic: false,
        mono: false,
        color: Some("fg".into()),
        align: TextAlign::Center,
        line_height: Some(1.25),
        max_lines: Some(2),
        letter_spacing: None,
        style: BoxStyle {
            x: Some(x + 12.0),
            y: Some(label_y),
            width: Some((w - 24.0).max(20.0)),
            height: Some(22.0),
            ..Default::default()
        },
    });
    if let Some(sub) = &node.subtitle {
        layers.push(SceneNode::Text {
            text: sub.clone(),
            size: Some(12.0),
            bold: false,
            italic: false,
            mono: true,
            color: Some("muted".into()),
            align: TextAlign::Center,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(x + 12.0),
                y: Some(y + 40.0),
                width: Some((w - 24.0).max(20.0)),
                height: Some(18.0),
                ..Default::default()
            },
        });
    }
}

fn emit_edge_label_pill(
    layers: &mut Vec<SceneNode>,
    cx: f32,
    cy: f32,
    label: &str,
    accent: bool,
) {
    let pw = ((label.len() as f32) * 7.2 + 20.0).clamp(48.0, 220.0);
    let ph = 22.0;
    layers.push(SceneNode::Rect {
        dash: Vec::new(),
        style: BoxStyle {
            x: Some(cx - pw * 0.5),
            y: Some(cy - ph * 0.5),
            width: Some(pw),
            height: Some(ph),
            radius: Some(ph * 0.5),
            fill: Some(PaintSpec::Color("bg".into())),
            stroke: Some(if accent { "accent".into() } else { "border".into() }),
            stroke_width: Some(1.0),
            ..Default::default()
        },
    });
    layers.push(SceneNode::Text {
        text: label.to_string(),
        size: Some(11.0),
        bold: accent,
        italic: false,
        mono: true,
        color: Some(if accent { "accent".into() } else { "muted".into() }),
        align: TextAlign::Center,
        line_height: Some(1.1),
        max_lines: Some(1),
        letter_spacing: None,
        style: BoxStyle {
            x: Some(cx - pw * 0.5 + 4.0),
            y: Some(cy - 7.5),
            width: Some(pw - 8.0),
            height: Some(16.0),
            ..Default::default()
        },
    });
}

fn compile_sequence_diagram(spec: &DiagramSpec) -> ZStudioResult<StudioCanvasSpec> {
    let mut actors: Vec<String> = spec.actors.clone();
    if actors.is_empty() {
        for n in &spec.nodes {
            actors.push(n.label.clone());
        }
    }
    if actors.is_empty() {
        for m in &spec.messages {
            if !actors.contains(&m.from) {
                actors.push(m.from.clone());
            }
            if !actors.contains(&m.to) {
                actors.push(m.to.clone());
            }
        }
    }
    if actors.is_empty() {
        return Err(ZStudioError::diagram(
            "sequence diagram requires at least one actor or message",
        ));
    }

    let actor_count = actors.len();
    let col_step = 240.0_f32;
    let margin_x = 80.0_f32;
    let canvas_w = spec
        .width
        .map_or((margin_x * 2.0 + (actor_count as f32) * col_step).clamp(900.0, 2400.0), |v| {
            v as f32
        });
    let (mut layers, start_y) =
        build_header_layers(spec.title.as_deref(), spec.subtitle.as_deref(), canvas_w);

    let msg_step = 62.0_f32;
    let actor_box_h = 46.0_f32;
    let actor_box_w = 160.0_f32;
    let messages_h = (spec.messages.len().max(1) as f32) * msg_step + 48.0;
    let canvas_h = spec
        .height
        .map_or((start_y + actor_box_h + messages_h + 72.0).clamp(540.0, 2200.0), |v| {
            v as f32
        });

    let span_w = (canvas_w - margin_x * 2.0 - actor_box_w).max(1.0);
    let actor_x: Vec<f32> = (0..actor_count)
        .map(|i| {
            if actor_count == 1 {
                canvas_w * 0.5
            } else {
                margin_x + actor_box_w * 0.5 + span_w * (i as f32 / (actor_count - 1) as f32)
            }
        })
        .collect();
    let actor_idx: HashMap<&str, usize> = actors
        .iter()
        .enumerate()
        .map(|(i, a)| (a.as_str(), i))
        .collect();
    let lifeline_top = start_y + actor_box_h;
    let lifeline_bot = canvas_h - 48.0;

    // Lifelines + actor header pills
    for (i, actor) in actors.iter().enumerate() {
        let cx = actor_x[i];
        layers.push(SceneNode::Line {
            x1: cx,
            y1: lifeline_top,
            x2: cx,
            y2: lifeline_bot,
            arrow_end: false,
            arrow_start: false,
            dashed: true,
            style: BoxStyle {
                stroke: Some("border".into()),
                stroke_width: Some(1.5),
                ..Default::default()
            },
        });
        layers.push(SceneNode::Rect {
            dash: Vec::new(),
            style: BoxStyle {
                x: Some(cx - actor_box_w * 0.5),
                y: Some(start_y),
                width: Some(actor_box_w),
                height: Some(actor_box_h),
                radius: Some(10.0),
                fill: Some(PaintSpec::Color("surface".into())),
                stroke: Some(if i == 0 { "accent".into() } else { "border".into() }),
                stroke_width: Some(1.5),
                shadow: Some(ShadowSpec {
                    dx: 0.0,
                    dy: 4.0,
                    blur: 10.0,
                    alpha: 0.22,
                }),
                ..Default::default()
            },
        });
        layers.push(SceneNode::Text {
            text: actor.clone(),
            size: Some(14.0),
            bold: true,
            italic: false,
            mono: false,
            color: Some("fg".into()),
            align: TextAlign::Center,
            line_height: Some(1.2),
            max_lines: Some(1),
            letter_spacing: None,
            style: BoxStyle {
                x: Some(cx - actor_box_w * 0.5 + 10.0),
                y: Some(start_y + 13.0),
                width: Some(actor_box_w - 20.0),
                height: Some(20.0),
                ..Default::default()
            },
        });
    }

    // Message arrows
    for (m_idx, msg) in spec.messages.iter().enumerate() {
        let (Some(&fi), Some(&ti)) = (
            actor_idx.get(msg.from.as_str()),
            actor_idx.get(msg.to.as_str()),
        ) else {
            continue;
        };
        let my = lifeline_top + 42.0 + (m_idx as f32) * msg_step;
        let x1 = actor_x[fi];
        let x2 = actor_x[ti];
        let color_tok = if msg.accent { "accent" } else { "fg" };
        if fi == ti {
            let d = format!(
                "M {x1:.1} {my:.1} L {:.1} {my:.1} L {:.1} {:.1} L {x1:.1} {:.1}",
                x1 + 60.0,
                x1 + 60.0,
                my + 26.0,
                my + 26.0
            );
            layers.push(SceneNode::Path {
                d,
                morph_to: None,
                morph_progress: None,
                trim_start: None,
                trim_end: None,
                operators: Vec::new(),
                time_sec: None,
                expand_stroke_px: None,
                dashed: msg.dashed,
                style: BoxStyle {
                    stroke: Some(color_tok.into()),
                    stroke_width: Some(1.8),
                    ..Default::default()
                },
            });
            layers.push(SceneNode::Line {
                x1: x1 + 12.0,
                y1: my + 26.0,
                x2: x1,
                y2: my + 26.0,
                arrow_end: true,
                arrow_start: false,
                dashed: false,
                style: BoxStyle {
                    stroke: Some(color_tok.into()),
                    stroke_width: Some(1.8),
                    ..Default::default()
                },
            });
            emit_edge_label_pill(
                &mut layers,
                x1 + 68.0,
                my + 12.0,
                &format!("{}. {}", m_idx + 1, msg.label),
                msg.accent,
            );
        } else {
            layers.push(SceneNode::Line {
                x1,
                y1: my,
                x2,
                y2: my,
                arrow_end: true,
                arrow_start: false,
                dashed: msg.dashed,
                style: BoxStyle {
                    stroke: Some(color_tok.into()),
                    stroke_width: Some(if msg.accent { 2.2 } else { 1.7 }),
                    ..Default::default()
                },
            });
            emit_edge_label_pill(
                &mut layers,
                (x1 + x2) * 0.5,
                my - 14.0,
                &format!("{}. {}", m_idx + 1, msg.label),
                msg.accent,
            );
        }
    }

    Ok(StudioCanvasSpec {
        preset: None,
        width: Some(canvas_w.round() as u32),
        height: Some(canvas_h.round() as u32),
        theme: spec.theme.clone(),
        title: spec.title.clone(),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.15,
        }),
        padding: Some(0.0),
        root: None,
        layers,
        ..Default::default()
    })
}

fn compile_mindmap_diagram(spec: &DiagramSpec) -> ZStudioResult<StudioCanvasSpec> {
    if spec.nodes.is_empty() {
        return Err(ZStudioError::diagram("mindmap requires at least one node"));
    }
    let canvas_w = spec.width.unwrap_or(1400) as f32;
    let canvas_h = spec.height.unwrap_or(900) as f32;
    let (mut layers, start_y) =
        build_header_layers(spec.title.as_deref(), spec.subtitle.as_deref(), canvas_w);

    let cx = canvas_w * 0.5;
    let cy = start_y + (canvas_h - start_y) * 0.5;
    let root_w = 210.0;
    let root_h = 62.0;

    let id_to_idx: HashMap<&str, usize> = spec
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let mut children_map: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut has_parent = HashSet::new();
    for e in &spec.edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(e.from.as_str()),
            id_to_idx.get(e.to.as_str()),
        ) && u != v
        {
            children_map.entry(u).or_default().push(v);
            has_parent.insert(v);
        }
    }
    let root_idx = (0..spec.nodes.len())
        .find(|i| !has_parent.contains(i))
        .unwrap_or(0);
    let direct_children: Vec<usize> = children_map
        .get(&root_idx)
        .cloned()
        .unwrap_or_else(|| (0..spec.nodes.len()).filter(|&i| i != root_idx).collect());

    let mut positions: HashMap<usize, (f32, f32, f32, f32)> = HashMap::new();
    positions.insert(root_idx, (cx - root_w * 0.5, cy - root_h * 0.5, root_w, root_h));

    let half = direct_children.len().div_ceil(2);
    let left_group = &direct_children[..half.min(direct_children.len())];
    let right_group = &direct_children[half.min(direct_children.len())..];

    for (side_dir, group) in [(-1.0_f32, left_group), (1.0_f32, right_group)] {
        let count = group.len().max(1);
        let span = (canvas_h - start_y - 120.0).max(160.0);
        for (i, &c_idx) in group.iter().enumerate() {
            let frac = if count == 1 {
                0.5
            } else {
                i as f32 / (count - 1) as f32
            };
            let ny = start_y + 44.0 + span * frac;
            let nw = 180.0;
            let nh = 46.0;
            let nx = cx + side_dir * 300.0 - nw * 0.5;
            positions.insert(c_idx, (nx, ny - nh * 0.5, nw, nh));

            // Smooth organic branch from root to level-1 branch
            let sx = cx + side_dir * (root_w * 0.5);
            let ex = nx + if side_dir > 0.0 { 0.0 } else { nw };
            let mid_x = (sx + ex) * 0.5;
            let d = format!("M {sx:.1} {cy:.1} C {mid_x:.1} {cy:.1} {mid_x:.1} {ny:.1} {ex:.1} {ny:.1}");
            layers.push(SceneNode::Path {
                d,
                morph_to: None,
                morph_progress: None,
                trim_start: None,
                trim_end: None,
                operators: Vec::new(),
                time_sec: None,
                expand_stroke_px: None,
                dashed: false,
                style: BoxStyle {
                    stroke: Some("accent".into()),
                    stroke_width: Some(2.2),
                    ..Default::default()
                },
            });

            // Level-2 leaves
            if let Some(leaves) = children_map.get(&c_idx) {
                let l_count = leaves.len();
                let l_span = ((l_count.saturating_sub(1) as f32) * 44.0).min(160.0);
                for (li, &leaf_idx) in leaves.iter().enumerate() {
                    let ly = if l_count <= 1 {
                        ny
                    } else {
                        ny - l_span * 0.5 + l_span * (li as f32 / (l_count - 1) as f32)
                    };
                    let lw = 152.0;
                    let lh = 36.0;
                    let lx = nx + side_dir * 220.0 + if side_dir > 0.0 { 0.0 } else { nw - lw };
                    positions.insert(leaf_idx, (lx, ly - lh * 0.5, lw, lh));
                    let lsx = nx + if side_dir > 0.0 { nw } else { 0.0 };
                    let lex = lx + if side_dir > 0.0 { 0.0 } else { lw };
                    let lmx = (lsx + lex) * 0.5;
                    let ld = format!(
                        "M {lsx:.1} {ny:.1} C {lmx:.1} {ny:.1} {lmx:.1} {ly:.1} {lex:.1} {ly:.1}"
                    );
                    layers.push(SceneNode::Path {
                        d: ld,
                        morph_to: None,
                        morph_progress: None,
                        trim_start: None,
                        trim_end: None,
                        operators: Vec::new(),
                        time_sec: None,
                        expand_stroke_px: None,
                        dashed: false,
                        style: BoxStyle {
                            stroke: Some("border".into()),
                            stroke_width: Some(1.5),
                            ..Default::default()
                        },
                    });
                }
            }
        }
    }

    for (&idx, &(nx, ny, nw, nh)) in &positions {
        let mut node = spec.nodes[idx].clone();
        if idx == root_idx {
            node.accent = true;
            node.shape = Some("pill".into());
        }
        emit_diagram_node(&mut layers, &node, nx, ny, nw, nh, false);
    }

    Ok(StudioCanvasSpec {
        preset: None,
        width: Some(canvas_w.round() as u32),
        height: Some(canvas_h.round() as u32),
        theme: spec.theme.clone(),
        title: spec.title.clone(),
        background: Some(BackgroundSpec::DotGrid {
            color: "bg".into(),
            dot_color: "border".into(),
            spacing: 28.0,
            dot_radius: 1.15,
        }),
        padding: Some(0.0),
        root: None,
        layers,
        ..Default::default()
    })
}

fn barycenter(neighbors: &[usize], pos_map: &HashMap<usize, usize>) -> f32 {
    if neighbors.is_empty() {
        return f32::MAX;
    }
    let mut sum = 0.0_f32;
    let mut count = 0usize;
    for n in neighbors {
        if let Some(&p) = pos_map.get(n) {
            sum += p as f32;
            count += 1;
        }
    }
    if count == 0 {
        f32::MAX
    } else {
        sum / count as f32
    }
}
