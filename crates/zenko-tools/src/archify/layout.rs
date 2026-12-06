//! Deterministic Pure-Rust Diagram Layout Compiler for all 10 Archify Diagram Families:
//! - Sugiyama layered DAG layout (DFS cycle breaking + longest-path rank + 2-pass barycenter
//!   crossing reduction + non-piercing outer-lane routing for multi-rank & cycle edges)
//! - Sequence lifeline layout (actors across top, chronological message rows)
//! - Timeline milestone track layout (alternating upper/lower detail cards on a central spine)
//! - Waterfall span layout (cascading execution bars with step offsets & connectors)

use std::collections::{BTreeMap, BTreeSet};
use zenko_core::{
    DIAGRAM_CANVAS_MARGIN, DIAGRAM_DEFAULT_NODE_HEIGHT, DIAGRAM_DEFAULT_NODE_WIDTH,
    DIAGRAM_GROUP_HEADER_HEIGHT, DIAGRAM_GROUP_PADDING, DIAGRAM_MIN_NODE_GAP, DIAGRAM_RANK_GAP,
    DiagramIr, DiagramLayoutDirection, DiagramLayoutFamily, find_diagram_kind_descriptor,
};

#[derive(Debug, Clone, Copy)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct PositionedNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rank: usize,
    pub order: usize,
}

impl PositionedNode {
    pub fn cx(&self) -> f64 {
        self.x + self.width * 0.5
    }

    pub fn cy(&self) -> f64 {
        self.y + self.height * 0.5
    }
}

#[derive(Debug, Clone)]
pub struct PositionedGroup {
    pub id: String,
    pub label: String,
    pub subtitle: Option<String>,
    pub accent: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct RoutedEdge {
    pub index: usize,
    pub from: String,
    pub to: String,
    pub points: Vec<Point2D>,
    pub label_pos: Point2D,
    pub is_back_edge: bool,
}

#[derive(Debug, Clone)]
pub struct SequenceLifeline {
    pub node_id: String,
    pub x: f64,
    pub y_start: f64,
    pub y_end: f64,
}

#[derive(Debug, Clone)]
pub struct ComputedLayout {
    pub width: f64,
    pub height: f64,
    pub nodes: BTreeMap<String, PositionedNode>,
    pub groups: Vec<PositionedGroup>,
    pub edges: Vec<RoutedEdge>,
    pub lifelines: Vec<SequenceLifeline>,
    pub timeline_spine_y: Option<f64>,
}

/// Computes deterministic coordinates for any `DiagramIr` across all 10 diagram families.
pub fn compute_layout(ir: &DiagramIr) -> ComputedLayout {
    let desc = find_diagram_kind_descriptor(ir.kind);
    match desc.layout_family {
        DiagramLayoutFamily::Sugiyama => compute_sugiyama_layout(ir),
        DiagramLayoutFamily::Sequence => compute_sequence_layout(ir),
        DiagramLayoutFamily::Timeline => compute_timeline_layout(ir),
        DiagramLayoutFamily::Waterfall => compute_waterfall_layout(ir),
    }
}

fn measure_node_box(label: &str, subtitle: Option<&str>, badge: Option<&str>) -> (f64, f64) {
    let longest_chars = label
        .chars()
        .count()
        .max(subtitle.map(|s| s.chars().count()).unwrap_or(0))
        .max(badge.map(|b| b.chars().count()).unwrap_or(0));
    let w = ((longest_chars as f64) * 7.6 + 44.0).clamp(DIAGRAM_DEFAULT_NODE_WIDTH, 280.0);
    let h = match (subtitle.is_some(), badge.is_some()) {
        (true, true) => DIAGRAM_DEFAULT_NODE_HEIGHT + 16.0,
        _ => DIAGRAM_DEFAULT_NODE_HEIGHT,
    };
    (w, h)
}

// ─── 1. Sugiyama Layered DAG Layout ──────────────────────────────────────────

fn compute_sugiyama_layout(ir: &DiagramIr) -> ComputedLayout {
    if ir.nodes.is_empty() {
        return ComputedLayout {
            width: DIAGRAM_CANVAS_MARGIN * 2.0 + 320.0,
            height: DIAGRAM_CANVAS_MARGIN * 2.0 + 180.0,
            nodes: BTreeMap::new(),
            groups: Vec::new(),
            edges: Vec::new(),
            lifelines: Vec::new(),
            timeline_spine_y: None,
        };
    }

    let node_index: BTreeMap<&str, usize> = ir
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let n_count = ir.nodes.len();

    // 1. Cycle breaking via deterministic DFS coloring -> identifies back-edges cleanly.
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_count];
    for (ei, e) in ir.edges.iter().enumerate() {
        if let (Some(&u), Some(&v)) = (
            node_index.get(e.from.as_str()),
            node_index.get(e.to.as_str()),
        ) {
            adj[u].push((v, ei));
        }
    }

    let mut color = vec![0u8; n_count]; // 0 = white, 1 = gray, 2 = black
    let mut back_edges: BTreeSet<usize> = BTreeSet::new();
    for start in 0..n_count {
        if color[start] == 0 {
            dfs_mark_back_edges(start, &adj, &mut color, &mut back_edges);
        }
    }

    // 2. Longest-path topological rank assignment on DAG edges.
    let mut in_deg = vec![0usize; n_count];
    let mut dag_adj: Vec<Vec<usize>> = vec![Vec::new(); n_count];
    let mut dag_rev: Vec<Vec<usize>> = vec![Vec::new(); n_count];
    for (ei, e) in ir.edges.iter().enumerate() {
        if back_edges.contains(&ei) {
            continue;
        }
        if let (Some(&u), Some(&v)) = (
            node_index.get(e.from.as_str()),
            node_index.get(e.to.as_str()),
        ) && u != v
        {
            dag_adj[u].push(v);
            dag_rev[v].push(u);
            in_deg[v] += 1;
        }
    }

    let mut queue: std::collections::VecDeque<usize> = (0..n_count)
        .filter(|&i| in_deg[i] == 0)
        .collect();
    let mut rank = vec![0usize; n_count];
    while let Some(u) = queue.pop_front() {
        for &v in &dag_adj[u] {
            rank[v] = rank[v].max(rank[u] + 1);
            in_deg[v] = in_deg[v].saturating_sub(1);
            if in_deg[v] == 0 {
                queue.push_back(v);
            }
        }
    }

    let max_rank = rank.iter().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); max_rank + 1];
    for (idx, &r) in rank.iter().enumerate() {
        layers[r].push(idx);
    }

    // Keep nodes in the same group adjacent before crossing reduction.
    for layer in &mut layers {
        layer.sort_by(|&a, &b| {
            let ga = ir.nodes[a].group_id.as_deref().unwrap_or("~");
            let gb = ir.nodes[b].group_id.as_deref().unwrap_or("~");
            ga.cmp(gb).then_with(|| a.cmp(&b))
        });
    }

    // 3. Two-pass Barycenter crossing reduction (top-down + bottom-up).
    let mut order_in_layer = vec![0usize; n_count];
    refresh_layer_orders(&layers, &mut order_in_layer);
    for _pass in 0..2 {
        for r in 1..layers.len() {
            layers[r].sort_by(|&a, &b| {
                let ba = barycenter(&dag_rev[a], &order_in_layer, order_in_layer[a] as f64);
                let bb = barycenter(&dag_rev[b], &order_in_layer, order_in_layer[b] as f64);
                let ga = ir.nodes[a].group_id.as_deref().unwrap_or("~");
                let gb = ir.nodes[b].group_id.as_deref().unwrap_or("~");
                ga.cmp(gb)
                    .then_with(|| ba.total_cmp(&bb))
                    .then_with(|| a.cmp(&b))
            });
            refresh_layer_orders(&layers, &mut order_in_layer);
        }
        for r in (0..layers.len().saturating_sub(1)).rev() {
            layers[r].sort_by(|&a, &b| {
                let ba = barycenter(&dag_adj[a], &order_in_layer, order_in_layer[a] as f64);
                let bb = barycenter(&dag_adj[b], &order_in_layer, order_in_layer[b] as f64);
                let ga = ir.nodes[a].group_id.as_deref().unwrap_or("~");
                let gb = ir.nodes[b].group_id.as_deref().unwrap_or("~");
                ga.cmp(gb)
                    .then_with(|| ba.total_cmp(&bb))
                    .then_with(|| a.cmp(&b))
            });
            refresh_layer_orders(&layers, &mut order_in_layer);
        }
    }

    // 4. Coordinate placement honoring TopDown or LeftRight direction + group clearance.
    let sizes: Vec<(f64, f64)> = ir
        .nodes
        .iter()
        .map(|n| measure_node_box(&n.label, n.subtitle.as_deref(), n.metrics_badge.as_deref()))
        .collect();
    let has_groups = !ir.groups.is_empty();
    let top_offset = DIAGRAM_CANVAS_MARGIN
        + if has_groups {
            DIAGRAM_GROUP_PADDING + DIAGRAM_GROUP_HEADER_HEIGHT
        } else {
            0.0
        };
    let left_offset = DIAGRAM_CANVAS_MARGIN
        + if has_groups {
            DIAGRAM_GROUP_PADDING
        } else {
            0.0
        };

    let mut positioned: BTreeMap<String, PositionedNode> = BTreeMap::new();
    match ir.direction {
        DiagramLayoutDirection::TopDown => {
            // Compute per-layer total width so layers center nicely around the widest layer.
            let layer_widths: Vec<f64> = layers
                .iter()
                .map(|layer| {
                    let sum_w: f64 = layer.iter().map(|&i| sizes[i].0).sum();
                    let gaps = layer.len().saturating_sub(1) as f64 * (DIAGRAM_MIN_NODE_GAP + 14.0);
                    sum_w + gaps
                })
                .collect();
            let max_layer_w = layer_widths.iter().copied().fold(0.0f64, f64::max);

            let mut cur_y = top_offset;
            for (r, layer) in layers.iter().enumerate() {
                let row_h = layer
                    .iter()
                    .map(|&i| sizes[i].1)
                    .fold(DIAGRAM_DEFAULT_NODE_HEIGHT, f64::max);
                let start_x = left_offset + (max_layer_w - layer_widths[r]) * 0.5;
                let mut cur_x = start_x;
                for (ord, &idx) in layer.iter().enumerate() {
                    let (w, h) = sizes[idx];
                    positioned.insert(
                        ir.nodes[idx].id.clone(),
                        PositionedNode {
                            id: ir.nodes[idx].id.clone(),
                            x: cur_x,
                            y: cur_y + (row_h - h) * 0.5,
                            width: w,
                            height: h,
                            rank: r,
                            order: ord,
                        },
                    );
                    cur_x += w + DIAGRAM_MIN_NODE_GAP + 14.0;
                }
                cur_y += row_h + DIAGRAM_RANK_GAP;
            }
        }
        DiagramLayoutDirection::LeftRight => {
            let layer_heights: Vec<f64> = layers
                .iter()
                .map(|layer| {
                    let sum_h: f64 = layer.iter().map(|&i| sizes[i].1).sum();
                    let gaps = layer.len().saturating_sub(1) as f64 * (DIAGRAM_MIN_NODE_GAP + 8.0);
                    sum_h + gaps
                })
                .collect();
            let max_layer_h = layer_heights.iter().copied().fold(0.0f64, f64::max);

            let mut cur_x = left_offset;
            for (r, layer) in layers.iter().enumerate() {
                let col_w = layer
                    .iter()
                    .map(|&i| sizes[i].0)
                    .fold(DIAGRAM_DEFAULT_NODE_WIDTH, f64::max);
                let start_y = top_offset + (max_layer_h - layer_heights[r]) * 0.5;
                let mut cur_y = start_y;
                for (ord, &idx) in layer.iter().enumerate() {
                    let (w, h) = sizes[idx];
                    positioned.insert(
                        ir.nodes[idx].id.clone(),
                        PositionedNode {
                            id: ir.nodes[idx].id.clone(),
                            x: cur_x + (col_w - w) * 0.5,
                            y: cur_y,
                            width: w,
                            height: h,
                            rank: r,
                            order: ord,
                        },
                    );
                    cur_y += h + DIAGRAM_MIN_NODE_GAP + 8.0;
                }
                cur_x += col_w + DIAGRAM_RANK_GAP;
            }
        }
    }

    // 5. Compute group bounding boxes enclosing member nodes.
    let mut groups: Vec<PositionedGroup> = Vec::new();
    for g in &ir.groups {
        let members: Vec<&PositionedNode> = ir
            .nodes
            .iter()
            .filter(|n| n.group_id.as_deref() == Some(g.id.as_str()))
            .filter_map(|n| positioned.get(&n.id))
            .collect();
        if members.is_empty() {
            continue;
        }
        let min_x = members.iter().map(|n| n.x).fold(f64::INFINITY, f64::min);
        let min_y = members.iter().map(|n| n.y).fold(f64::INFINITY, f64::min);
        let max_x = members
            .iter()
            .map(|n| n.x + n.width)
            .fold(0.0f64, f64::max);
        let max_y = members
            .iter()
            .map(|n| n.y + n.height)
            .fold(0.0f64, f64::max);
        let gx = (min_x - DIAGRAM_GROUP_PADDING).max(12.0);
        let gy = (min_y - DIAGRAM_GROUP_PADDING - DIAGRAM_GROUP_HEADER_HEIGHT).max(12.0);
        groups.push(PositionedGroup {
            id: g.id.clone(),
            label: g.label.clone(),
            subtitle: g.subtitle.clone(),
            accent: g.accent,
            x: gx,
            y: gy,
            width: (max_x + DIAGRAM_GROUP_PADDING) - gx,
            height: (max_y + DIAGRAM_GROUP_PADDING) - gy,
        });
    }

    // 6. Compute right/bottom outer lane bounds for non-piercing skip & back edges.
    let max_node_right = positioned
        .values()
        .map(|n| n.x + n.width)
        .fold(0.0f64, f64::max);
    let max_node_bottom = positioned
        .values()
        .map(|n| n.y + n.height)
        .fold(0.0f64, f64::max);
    let max_group_right = groups
        .iter()
        .map(|g| g.x + g.width)
        .fold(max_node_right, f64::max);
    let max_group_bottom = groups
        .iter()
        .map(|g| g.y + g.height)
        .fold(max_node_bottom, f64::max);

    let mut edges: Vec<RoutedEdge> = Vec::with_capacity(ir.edges.len());
    let mut outer_lane_idx = 0usize;
    let mut max_edge_x = max_group_right;
    let mut max_edge_y = max_group_bottom;

    for (ei, e) in ir.edges.iter().enumerate() {
        let (Some(src), Some(dst)) = (positioned.get(&e.from), positioned.get(&e.to)) else {
            continue;
        };
        let is_back = back_edges.contains(&ei) || e.is_cycle || dst.rank < src.rank;
        let same_rank = src.rank == dst.rank;
        let skip_ranks = dst.rank > src.rank + 1;

        let points = match (ir.direction, is_back || skip_ranks || same_rank) {
            (DiagramLayoutDirection::TopDown, false) => {
                let p0 = Point2D {
                    x: src.cx(),
                    y: src.y + src.height,
                };
                let p3 = Point2D {
                    x: dst.cx(),
                    y: dst.y,
                };
                let mid_y = (p0.y + p3.y) * 0.5;
                vec![
                    p0,
                    Point2D { x: p0.x, y: mid_y },
                    Point2D { x: p3.x, y: mid_y },
                    p3,
                ]
            }
            (DiagramLayoutDirection::LeftRight, false) => {
                let p0 = Point2D {
                    x: src.x + src.width,
                    y: src.cy(),
                };
                let p3 = Point2D {
                    x: dst.x,
                    y: dst.cy(),
                };
                let mid_x = (p0.x + p3.x) * 0.5;
                vec![
                    p0,
                    Point2D { x: mid_x, y: p0.y },
                    Point2D { x: mid_x, y: p3.y },
                    p3,
                ]
            }
            (DiagramLayoutDirection::TopDown, true) => {
                // Route cleanly through a dedicated right-hand outer lane so intermediate nodes are never pierced!
                outer_lane_idx += 1;
                let lane_x = max_group_right + 36.0 + (outer_lane_idx as f64) * 20.0;
                max_edge_x = max_edge_x.max(lane_x + 24.0);
                let p0 = Point2D {
                    x: src.x + src.width,
                    y: src.cy(),
                };
                let p3 = Point2D {
                    x: dst.x + dst.width,
                    y: dst.cy(),
                };
                vec![
                    p0,
                    Point2D { x: lane_x, y: p0.y },
                    Point2D { x: lane_x, y: p3.y },
                    p3,
                ]
            }
            (DiagramLayoutDirection::LeftRight, true) => {
                // Route cleanly through a dedicated bottom outer lane so intermediate nodes are never pierced!
                outer_lane_idx += 1;
                let lane_y = max_group_bottom + 34.0 + (outer_lane_idx as f64) * 20.0;
                max_edge_y = max_edge_y.max(lane_y + 24.0);
                let p0 = Point2D {
                    x: src.cx(),
                    y: src.y + src.height,
                };
                let p3 = Point2D {
                    x: dst.cx(),
                    y: dst.y + dst.height,
                };
                vec![
                    p0,
                    Point2D { x: p0.x, y: lane_y },
                    Point2D { x: p3.x, y: lane_y },
                    p3,
                ]
            }
        };

        let label_pos = midpoint_of_polyline(&points);
        edges.push(RoutedEdge {
            index: ei,
            from: e.from.clone(),
            to: e.to.clone(),
            points,
            label_pos,
            is_back_edge: is_back,
        });
    }

    ComputedLayout {
        width: (max_edge_x + DIAGRAM_CANVAS_MARGIN).max(520.0),
        height: (max_edge_y + DIAGRAM_CANVAS_MARGIN).max(320.0),
        nodes: positioned,
        groups,
        edges,
        lifelines: Vec::new(),
        timeline_spine_y: None,
    }
}

fn dfs_mark_back_edges(
    u: usize,
    adj: &[Vec<(usize, usize)>],
    color: &mut [u8],
    back_edges: &mut BTreeSet<usize>,
) {
    color[u] = 1;
    for &(v, ei) in &adj[u] {
        match color[v] {
            0 => dfs_mark_back_edges(v, adj, color, back_edges),
            1 => {
                back_edges.insert(ei);
            }
            _ => {}
        }
    }
    color[u] = 2;
}

fn refresh_layer_orders(layers: &[Vec<usize>], order_in_layer: &mut [usize]) {
    for layer in layers {
        for (ord, &idx) in layer.iter().enumerate() {
            order_in_layer[idx] = ord;
        }
    }
}

fn barycenter(neighbors: &[usize], order_in_layer: &[usize], fallback: f64) -> f64 {
    if neighbors.is_empty() {
        return fallback;
    }
    let sum: f64 = neighbors.iter().map(|&n| order_in_layer[n] as f64).sum();
    sum / (neighbors.len() as f64)
}

// ─── 2. Sequence Diagram Lifeline Layout ─────────────────────────────────────

fn compute_sequence_layout(ir: &DiagramIr) -> ComputedLayout {
    let mut positioned = BTreeMap::new();
    let mut lifelines = Vec::with_capacity(ir.nodes.len());
    let mut cur_x = DIAGRAM_CANVAS_MARGIN;
    let header_y = DIAGRAM_CANVAS_MARGIN;
    let row_gap = 64.0;
    let lifeline_end =
        header_y + DIAGRAM_DEFAULT_NODE_HEIGHT + (ir.edges.len().max(1) as f64) * row_gap + 52.0;

    for (idx, n) in ir.nodes.iter().enumerate() {
        let (w, h) = measure_node_box(&n.label, n.subtitle.as_deref(), n.metrics_badge.as_deref());
        let node = PositionedNode {
            id: n.id.clone(),
            x: cur_x,
            y: header_y,
            width: w,
            height: h,
            rank: 0,
            order: idx,
        };
        lifelines.push(SequenceLifeline {
            node_id: n.id.clone(),
            x: node.cx(),
            y_start: header_y + h,
            y_end: lifeline_end,
        });
        cur_x += w + 64.0;
        positioned.insert(n.id.clone(), node);
    }

    let mut edges = Vec::with_capacity(ir.edges.len());
    for (ei, e) in ir.edges.iter().enumerate() {
        let (Some(src), Some(dst)) = (positioned.get(&e.from), positioned.get(&e.to)) else {
            continue;
        };
        let row_y = header_y + DIAGRAM_DEFAULT_NODE_HEIGHT + 44.0 + (ei as f64) * row_gap;
        let points = match src.id == dst.id {
            true => vec![
                Point2D { x: src.cx(), y: row_y - 10.0 },
                Point2D { x: src.cx() + 48.0, y: row_y - 10.0 },
                Point2D { x: src.cx() + 48.0, y: row_y + 18.0 },
                Point2D { x: src.cx(), y: row_y + 18.0 },
            ],
            false => vec![
                Point2D { x: src.cx(), y: row_y },
                Point2D { x: dst.cx(), y: row_y },
            ],
        };
        let label_pos = Point2D {
            x: (src.cx() + dst.cx()) * 0.5,
            y: row_y - 10.0,
        };
        edges.push(RoutedEdge {
            index: ei,
            from: e.from.clone(),
            to: e.to.clone(),
            points,
            label_pos,
            is_back_edge: dst.order < src.order,
        });
    }

    ComputedLayout {
        width: (cur_x + DIAGRAM_CANVAS_MARGIN).max(520.0),
        height: (lifeline_end + DIAGRAM_CANVAS_MARGIN).max(340.0),
        nodes: positioned,
        groups: Vec::new(),
        edges,
        lifelines,
        timeline_spine_y: None,
    }
}

// ─── 3. Timeline Alternating Track Layout ────────────────────────────────────

fn compute_timeline_layout(ir: &DiagramIr) -> ComputedLayout {
    let mut positioned = BTreeMap::new();
    let spine_y = DIAGRAM_CANVAS_MARGIN + DIAGRAM_DEFAULT_NODE_HEIGHT + 68.0;
    let mut cur_x = DIAGRAM_CANVAS_MARGIN;

    for (idx, n) in ir.nodes.iter().enumerate() {
        let (w, h) = measure_node_box(&n.label, n.subtitle.as_deref(), n.metrics_badge.as_deref());
        let y = match idx % 2 == 0 {
            true => DIAGRAM_CANVAS_MARGIN,
            false => spine_y + 44.0,
        };
        positioned.insert(
            n.id.clone(),
            PositionedNode {
                id: n.id.clone(),
                x: cur_x,
                y,
                width: w,
                height: h,
                rank: idx,
                order: idx % 2,
            },
        );
        cur_x += w * 0.65 + DIAGRAM_MIN_NODE_GAP + 28.0;
    }

    let mut edges = Vec::with_capacity(ir.edges.len());
    for (ei, e) in ir.edges.iter().enumerate() {
        let (Some(src), Some(dst)) = (positioned.get(&e.from), positioned.get(&e.to)) else {
            continue;
        };
        let p0 = Point2D { x: src.cx(), y: spine_y };
        let p1 = Point2D { x: dst.cx(), y: spine_y };
        edges.push(RoutedEdge {
            index: ei,
            from: e.from.clone(),
            to: e.to.clone(),
            points: vec![p0, p1],
            label_pos: Point2D {
                x: (p0.x + p1.x) * 0.5,
                y: spine_y - 12.0,
            },
            is_back_edge: false,
        });
    }

    let max_x = positioned
        .values()
        .map(|n| n.x + n.width)
        .fold(480.0f64, f64::max);
    let max_y = positioned
        .values()
        .map(|n| n.y + n.height)
        .fold(spine_y + 60.0, f64::max);

    ComputedLayout {
        width: max_x + DIAGRAM_CANVAS_MARGIN,
        height: max_y + DIAGRAM_CANVAS_MARGIN,
        nodes: positioned,
        groups: Vec::new(),
        edges,
        lifelines: Vec::new(),
        timeline_spine_y: Some(spine_y),
    }
}

// ─── 4. Execution Waterfall Layout ───────────────────────────────────────────

fn compute_waterfall_layout(ir: &DiagramIr) -> ComputedLayout {
    let mut positioned = BTreeMap::new();
    let mut cur_y = DIAGRAM_CANVAS_MARGIN;
    let step_indent = 58.0;

    for (idx, n) in ir.nodes.iter().enumerate() {
        let (w, h) = measure_node_box(&n.label, n.subtitle.as_deref(), n.metrics_badge.as_deref());
        let x = DIAGRAM_CANVAS_MARGIN + (idx as f64) * step_indent;
        positioned.insert(
            n.id.clone(),
            PositionedNode {
                id: n.id.clone(),
                x,
                y: cur_y,
                width: w,
                height: h,
                rank: idx,
                order: 0,
            },
        );
        cur_y += h + DIAGRAM_MIN_NODE_GAP;
    }

    let mut edges = Vec::with_capacity(ir.edges.len());
    for (ei, e) in ir.edges.iter().enumerate() {
        let (Some(src), Some(dst)) = (positioned.get(&e.from), positioned.get(&e.to)) else {
            continue;
        };
        let p0 = Point2D {
            x: src.x + src.width * 0.25,
            y: src.y + src.height,
        };
        let p2 = Point2D {
            x: dst.x,
            y: dst.cy(),
        };
        let points = vec![p0, Point2D { x: p0.x, y: p2.y }, p2];
        let label_pos = midpoint_of_polyline(&points);
        edges.push(RoutedEdge {
            index: ei,
            from: e.from.clone(),
            to: e.to.clone(),
            points,
            label_pos,
            is_back_edge: false,
        });
    }

    let max_x = positioned
        .values()
        .map(|n| n.x + n.width)
        .fold(520.0f64, f64::max);
    let max_y = positioned
        .values()
        .map(|n| n.y + n.height)
        .fold(300.0f64, f64::max);

    ComputedLayout {
        width: max_x + DIAGRAM_CANVAS_MARGIN,
        height: max_y + DIAGRAM_CANVAS_MARGIN,
        nodes: positioned,
        groups: Vec::new(),
        edges,
        lifelines: Vec::new(),
        timeline_spine_y: None,
    }
}

fn midpoint_of_polyline(points: &[Point2D]) -> Point2D {
    match points.len() {
        0 => Point2D { x: 0.0, y: 0.0 },
        1 => points[0],
        n => {
            let mid_seg = (n - 1) / 2;
            let a = points[mid_seg];
            let b = points[mid_seg + 1];
            Point2D {
                x: (a.x + b.x) * 0.5,
                y: (a.y + b.y) * 0.5 - 8.0,
            }
        }
    }
}
