//! PhotoCraft-inspired Zero-ML Smart Segmentation, Alpha Matting & Color-to-Alpha (100% pure Rust):
//! - Hybrid Max-Flow / Min-Cut (`MaxFlowGraph`): Boykov–Kolmogorov dual search trees + FIFO
//!   Push-Relabel with global relabeling
//! - 5-component RGB Gaussian Mixture Model (`ColorGmm`) + Oklab SLIC superpixels
//! - GrabCut iterative graph-cut segmentation
//! - Classical Select Subject (Zhu CVPR 2014 geodesic boundary connectivity + Achanta CVPR 2009
//!   frequency-tuned saliency + dual-pass backdrop-aware GrabCut)
//! - Classical Select Sky (colour prior × smoothness + region growing + GMM gap recovery)
//! - Classical Focus Area (Nayar–Nakagawa Sum-of-Modified-Laplacian sharpness + Color Guided Filter)
//! - He et al. Color Guided Filter + Levin Color-Line Alpha Matting + Voronoi Color Decontamination
//! - Exact GIMP/PhotoCraft Color-to-Alpha unmixing (`P = a*Q + (1-a)*C`)

use crate::constants::Rgba8;
use crate::darkroom::{
    LinearImageF32, linear_rgb_to_oklab, linear_to_srgb, srgb_to_linear, srgb_u8_to_linear,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_algo::{
    SEGMENT_FOCUS_WORK_PX, SEGMENT_SKY_WORK_PX, SEGMENT_SUBJECT_WORK_PX, box_mean_f32,
    connected_components_8, edt_2d, edt_2d_with_voronoi, gaussian_blur_plane_f32, morph_mask,
    otsu_threshold, smoothstep,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// 1. Hybrid Boykov–Kolmogorov / FIFO Push-Relabel Max-Flow Solver
// ============================================================================

const MF_NONE: u32 = u32::MAX;
const MF_TERMINAL: u32 = u32::MAX - 1;
const MF_ORPHAN: u32 = u32::MAX - 2;
const MF_EPS: f32 = 1e-5;

/// Directed s-t flow network supporting both Boykov–Kolmogorov (optimal for 8-connected GrabCut)
/// and FIFO Push-Relabel (optimal for large multi-terminal grids).
#[derive(Debug, Clone, Default)]
pub struct MaxFlowGraph {
    first: Vec<u32>,
    tr_cap: Vec<f32>,
    parent: Vec<u32>,
    is_sink: Vec<bool>,
    ts: Vec<u32>,
    dist: Vec<u32>,
    active: Vec<bool>,
    head: Vec<u32>,
    next: Vec<u32>,
    r_cap: Vec<f32>,
    flow: f64,
}

impl MaxFlowGraph {
    pub fn with_capacity(nodes: usize, undirected_edges: usize) -> Self {
        Self {
            first: vec![MF_NONE; nodes],
            tr_cap: vec![0.0; nodes],
            parent: vec![MF_NONE; nodes],
            is_sink: vec![false; nodes],
            ts: vec![0; nodes],
            dist: vec![0; nodes],
            active: vec![false; nodes],
            head: Vec::with_capacity(undirected_edges.saturating_mul(2)),
            next: Vec::with_capacity(undirected_edges.saturating_mul(2)),
            r_cap: Vec::with_capacity(undirected_edges.saturating_mul(2)),
            flow: 0.0,
        }
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.first.len()
    }

    /// Accumulates source and sink terminal weights on node `i`.
    #[inline]
    pub fn add_tweights(&mut self, i: usize, cap_source: f32, cap_sink: f32) {
        let delta = self.tr_cap[i];
        let (mut s, mut t) = (cap_source.max(0.0), cap_sink.max(0.0));
        if delta > 0.0 {
            s += delta;
        } else {
            t -= delta;
        }
        self.flow += f64::from(s.min(t));
        self.tr_cap[i] = s - t;
    }

    /// Adds paired directed arcs `i -> j` (`cap`) and `j -> i` (`rev_cap`).
    #[inline]
    pub fn add_edge(&mut self, i: usize, j: usize, cap: f32, rev_cap: f32) {
        if i == j {
            return;
        }
        let a = self.head.len() as u32;
        self.head.push(j as u32);
        self.next.push(self.first[i]);
        self.r_cap.push(cap.max(0.0));
        self.first[i] = a;

        self.head.push(i as u32);
        self.next.push(self.first[j]);
        self.r_cap.push(rev_cap.max(0.0));
        self.first[j] = a + 1;
    }

    /// Returns true if node `i` belongs to the source (foreground) side of the minimum cut.
    #[inline]
    pub fn in_source(&self, i: usize) -> bool {
        self.parent[i] != MF_NONE && !self.is_sink[i]
    }

    /// Hybrid solver: dispatches large finite two-terminal grids to FIFO Push-Relabel and
    /// small/GrabCut grids to Boykov–Kolmogorov.
    pub fn maxflow(&mut self) -> f64 {
        if self.node_count() >= 4096 {
            let mut has_s = false;
            let mut has_t = false;
            let mut all_finite = true;
            for &cap in &self.tr_cap {
                if !cap.is_finite() {
                    all_finite = false;
                    break;
                }
                has_s |= cap > MF_EPS;
                has_t |= cap < -MF_EPS;
            }
            if all_finite && has_s && has_t && self.r_cap.iter().all(|v| v.is_finite()) {
                return self.maxflow_push_relabel();
            }
        }
        self.maxflow_bk()
    }

    /// Boykov–Kolmogorov dual search-tree min-cut/max-flow (optimal for 8-connected GrabCut).
    pub fn maxflow_bk(&mut self) -> f64 {
        let n = self.node_count();
        let mut active_q: VecDeque<u32> = VecDeque::new();
        let mut orphans: VecDeque<u32> = VecDeque::new();
        let mut time: u32 = 1;

        for i in 0..n {
            self.ts[i] = 0;
            self.active[i] = false;
            if self.tr_cap[i] > MF_EPS {
                self.is_sink[i] = false;
                self.parent[i] = MF_TERMINAL;
                self.dist[i] = 1;
                self.active[i] = true;
                active_q.push_back(i as u32);
            } else if self.tr_cap[i] < -MF_EPS {
                self.is_sink[i] = true;
                self.parent[i] = MF_TERMINAL;
                self.dist[i] = 1;
                self.active[i] = true;
                active_q.push_back(i as u32);
            } else {
                self.parent[i] = MF_NONE;
            }
        }

        let max_augments = (n.max(64)) * 32;
        for _ in 0..max_augments {
            // 1. Growth stage: find an S-T bridge arc `mid_arc` (directed S -> T).
            let mut mid_arc: Option<u32> = None;
            while let Some(u_u32) = active_q.front().copied() {
                let u = u_u32 as usize;
                if self.parent[u] == MF_NONE {
                    active_q.pop_front();
                    self.active[u] = false;
                    continue;
                }
                let u_sink = self.is_sink[u];
                let mut a = self.first[u];
                while a != MF_NONE {
                    let cap = if u_sink {
                        self.r_cap[(a ^ 1) as usize]
                    } else {
                        self.r_cap[a as usize]
                    };
                    if cap > MF_EPS {
                        let v = self.head[a as usize] as usize;
                        if self.parent[v] == MF_NONE {
                            self.is_sink[v] = u_sink;
                            self.parent[v] = a ^ 1;
                            self.ts[v] = self.ts[u];
                            self.dist[v] = self.dist[u] + 1;
                            if !self.active[v] {
                                self.active[v] = true;
                                active_q.push_back(v as u32);
                            }
                        } else if self.is_sink[v] != u_sink {
                            mid_arc = Some(if u_sink { a ^ 1 } else { a });
                            break;
                        } else if self.ts[v] <= self.ts[u] && self.dist[v] > self.dist[u] + 1 {
                            self.parent[v] = a ^ 1;
                            self.ts[v] = self.ts[u];
                            self.dist[v] = self.dist[u] + 1;
                        }
                    }
                    a = self.next[a as usize];
                }
                if mid_arc.is_some() {
                    break;
                }
                active_q.pop_front();
                self.active[u] = false;
            }

            let Some(bridge) = mid_arc else {
                break;
            };

            // 2. Augmentation stage: compute bottleneck capacity on S -> u_s --bridge--> v_t -> T.
            let mut bottleneck = self.r_cap[bridge as usize];
            let u_s = self.head[(bridge ^ 1) as usize] as usize;
            let v_t = self.head[bridge as usize] as usize;

            let mut cur = u_s;
            loop {
                let p = self.parent[cur];
                if p == MF_TERMINAL || p == MF_NONE || p == MF_ORPHAN {
                    bottleneck = bottleneck.min(self.tr_cap[cur]);
                    break;
                }
                bottleneck = bottleneck.min(self.r_cap[(p ^ 1) as usize]);
                cur = self.head[p as usize] as usize;
            }
            let mut cur = v_t;
            loop {
                let p = self.parent[cur];
                if p == MF_TERMINAL || p == MF_NONE || p == MF_ORPHAN {
                    bottleneck = bottleneck.min(-self.tr_cap[cur]);
                    break;
                }
                bottleneck = bottleneck.min(self.r_cap[p as usize]);
                cur = self.head[p as usize] as usize;
            }

            if bottleneck <= MF_EPS {
                self.r_cap[bridge as usize] = 0.0;
                continue;
            }

            self.flow += f64::from(bottleneck);
            self.r_cap[bridge as usize] -= bottleneck;
            self.r_cap[(bridge ^ 1) as usize] += bottleneck;

            let mut cur = u_s;
            loop {
                let p = self.parent[cur];
                if p == MF_TERMINAL || p == MF_NONE || p == MF_ORPHAN {
                    self.tr_cap[cur] -= bottleneck;
                    if self.tr_cap[cur] <= MF_EPS {
                        self.tr_cap[cur] = 0.0;
                        self.parent[cur] = MF_ORPHAN;
                        orphans.push_back(cur as u32);
                    }
                    break;
                }
                self.r_cap[(p ^ 1) as usize] -= bottleneck;
                self.r_cap[p as usize] += bottleneck;
                if self.r_cap[(p ^ 1) as usize] <= MF_EPS {
                    self.r_cap[(p ^ 1) as usize] = 0.0;
                    self.parent[cur] = MF_ORPHAN;
                    orphans.push_back(cur as u32);
                }
                cur = self.head[p as usize] as usize;
            }

            let mut cur = v_t;
            loop {
                let p = self.parent[cur];
                if p == MF_TERMINAL || p == MF_NONE || p == MF_ORPHAN {
                    self.tr_cap[cur] += bottleneck;
                    if self.tr_cap[cur] >= -MF_EPS {
                        self.tr_cap[cur] = 0.0;
                        self.parent[cur] = MF_ORPHAN;
                        orphans.push_back(cur as u32);
                    }
                    break;
                }
                self.r_cap[p as usize] -= bottleneck;
                self.r_cap[(p ^ 1) as usize] += bottleneck;
                if self.r_cap[p as usize] <= MF_EPS {
                    self.r_cap[p as usize] = 0.0;
                    self.parent[cur] = MF_ORPHAN;
                    orphans.push_back(cur as u32);
                }
                cur = self.head[p as usize] as usize;
            }

            // 3. Adoption stage: reconnect orphans to valid tree roots or free them.
            time = time.wrapping_add(1);
            while let Some(o_u32) = orphans.pop_front() {
                let o = o_u32 as usize;
                let o_sink = self.is_sink[o];
                let mut best_parent = MF_NONE;
                let mut best_dist = u32::MAX;

                let mut a = self.first[o];
                while a != MF_NONE {
                    let cap = if o_sink {
                        self.r_cap[a as usize]
                    } else {
                        self.r_cap[(a ^ 1) as usize]
                    };
                    if cap > MF_EPS {
                        let v = self.head[a as usize] as usize;
                        if self.parent[v] != MF_NONE && self.is_sink[v] == o_sink {
                            // Trace `v` to terminal root
                            let mut d = 0u32;
                            let mut walk = v;
                            let valid = loop {
                                if self.ts[walk] == time {
                                    d += self.dist[walk];
                                    break true;
                                }
                                let wp = self.parent[walk];
                                d += 1;
                                if wp == MF_TERMINAL {
                                    self.ts[walk] = time;
                                    self.dist[walk] = 1;
                                    break true;
                                }
                                if wp == MF_NONE || wp == MF_ORPHAN {
                                    break false;
                                }
                                walk = self.head[wp as usize] as usize;
                            };
                            if valid {
                                if d < best_dist {
                                    best_parent = a;
                                    best_dist = d;
                                }
                                let mut walk = v;
                                let mut cur_d = d;
                                while self.ts[walk] != time {
                                    self.ts[walk] = time;
                                    self.dist[walk] = cur_d;
                                    cur_d = cur_d.saturating_sub(1);
                                    let wp = self.parent[walk];
                                    if wp == MF_TERMINAL || wp == MF_NONE || wp == MF_ORPHAN {
                                        break;
                                    }
                                    walk = self.head[wp as usize] as usize;
                                }
                            }
                        }
                    }
                    a = self.next[a as usize];
                }

                if best_parent != MF_NONE {
                    self.parent[o] = best_parent;
                    self.ts[o] = time;
                    self.dist[o] = best_dist + 1;
                } else {
                    let mut a = self.first[o];
                    while a != MF_NONE {
                        let v = self.head[a as usize] as usize;
                        if self.parent[v] != MF_NONE && self.is_sink[v] == o_sink {
                            let cap = if o_sink {
                                self.r_cap[a as usize]
                            } else {
                                self.r_cap[(a ^ 1) as usize]
                            };
                            if cap > MF_EPS && !self.active[v] {
                                self.active[v] = true;
                                active_q.push_back(v as u32);
                            }
                            let vp = self.parent[v];
                            if vp != MF_TERMINAL
                                && vp != MF_NONE
                                && vp != MF_ORPHAN
                                && self.head[vp as usize] == o_u32
                            {
                                self.parent[v] = MF_ORPHAN;
                                orphans.push_back(v as u32);
                            }
                        }
                        a = self.next[a as usize];
                    }
                    self.parent[o] = MF_NONE;
                }
            }
        }
        self.flow
    }

    /// FIFO Push-Relabel max-flow with periodic exact backward BFS global relabeling.
    fn maxflow_push_relabel(&mut self) -> f64 {
        let n = self.node_count();
        let inf_h = (n as u32).saturating_add(1);
        let mut excess = vec![0.0_f32; n];
        let mut height = vec![inf_h; n];
        let mut cur_arc = self.first.clone();
        let mut in_q = vec![false; n];
        let mut q: VecDeque<usize> = VecDeque::new();

        for i in 0..n {
            if self.tr_cap[i] > MF_EPS {
                excess[i] = self.tr_cap[i];
                self.tr_cap[i] = 0.0;
                in_q[i] = true;
                q.push_back(i);
            }
        }

        let global_relabel = |height: &mut [u32],
                              cur_arc: &mut [u32],
                              first: &[u32],
                              head: &[u32],
                              next: &[u32],
                              r_cap: &[f32],
                              tr_cap: &[f32]| {
            height.fill(inf_h);
            let mut bfs = VecDeque::new();
            for i in 0..n {
                if tr_cap[i] < -MF_EPS {
                    height[i] = 1;
                    bfs.push_back(i);
                }
            }
            while let Some(v) = bfs.pop_front() {
                let nh = height[v] + 1;
                let mut a = first[v];
                while a != MF_NONE {
                    if r_cap[(a ^ 1) as usize] > MF_EPS {
                        let u = head[a as usize] as usize;
                        if height[u] == inf_h {
                            height[u] = nh;
                            bfs.push_back(u);
                        }
                    }
                    a = next[a as usize];
                }
            }
            cur_arc.copy_from_slice(first);
        };

        global_relabel(
            &mut height,
            &mut cur_arc,
            &self.first,
            &self.head,
            &self.next,
            &self.r_cap,
            &self.tr_cap,
        );

        let mut relabels = 0usize;
        let relabel_interval = (n / 2).max(256);
        let max_steps = n.saturating_mul(64).max(10_000);
        let mut steps = 0usize;

        while let Some(u) = q.pop_front() {
            in_q[u] = false;
            if excess[u] <= MF_EPS || height[u] >= inf_h {
                continue;
            }
            steps += 1;
            if steps > max_steps {
                break;
            }

            // Push directly to sink if sink capacity exists
            if self.tr_cap[u] < -MF_EPS && height[u] == 1 {
                let push = excess[u].min(-self.tr_cap[u]);
                excess[u] -= push;
                self.tr_cap[u] += push;
                self.flow += f64::from(push);
                if excess[u] <= MF_EPS {
                    continue;
                }
            }

            let mut a = cur_arc[u];
            while excess[u] > MF_EPS {
                if a == MF_NONE {
                    // Relabel `u`
                    let mut min_h = inf_h;
                    if self.tr_cap[u] < -MF_EPS {
                        min_h = 0;
                    }
                    let mut scan = self.first[u];
                    while scan != MF_NONE {
                        if self.r_cap[scan as usize] > MF_EPS {
                            let v = self.head[scan as usize] as usize;
                            min_h = min_h.min(height[v]);
                        }
                        scan = self.next[scan as usize];
                    }
                    height[u] = min_h.saturating_add(1).min(inf_h);
                    cur_arc[u] = self.first[u];
                    relabels += 1;
                    if relabels >= relabel_interval {
                        relabels = 0;
                        global_relabel(
                            &mut height,
                            &mut cur_arc,
                            &self.first,
                            &self.head,
                            &self.next,
                            &self.r_cap,
                            &self.tr_cap,
                        );
                    }
                    if height[u] >= inf_h {
                        break;
                    }
                    a = cur_arc[u];
                    if self.tr_cap[u] < -MF_EPS && height[u] == 1 {
                        let push = excess[u].min(-self.tr_cap[u]);
                        excess[u] -= push;
                        self.tr_cap[u] += push;
                        self.flow += f64::from(push);
                    }
                } else {
                    let cap = self.r_cap[a as usize];
                    let v = self.head[a as usize] as usize;
                    if cap > MF_EPS && height[u] == height[v].saturating_add(1) {
                        let push = excess[u].min(cap);
                        self.r_cap[a as usize] -= push;
                        self.r_cap[(a ^ 1) as usize] += push;
                        excess[u] -= push;
                        excess[v] += push;
                        if !in_q[v] && height[v] < inf_h {
                            in_q[v] = true;
                            q.push_back(v);
                        }
                    } else {
                        a = self.next[a as usize];
                        cur_arc[u] = a;
                    }
                }
            }
        }

        // Derive canonical minimum cut via backward reachability from sink (sink side = T, rest = S).
        self.parent.fill(MF_TERMINAL);
        self.is_sink.fill(false);
        let mut bfs = VecDeque::new();
        for i in 0..n {
            if self.tr_cap[i] < -MF_EPS {
                self.is_sink[i] = true;
                bfs.push_back(i);
            }
        }
        while let Some(v) = bfs.pop_front() {
            let mut a = self.first[v];
            while a != MF_NONE {
                if self.r_cap[(a ^ 1) as usize] > MF_EPS {
                    let u = self.head[a as usize] as usize;
                    if !self.is_sink[u] {
                        self.is_sink[u] = true;
                        bfs.push_back(u);
                    }
                }
                a = self.next[a as usize];
            }
        }
        self.flow
    }
}

// ============================================================================
// 2. 5-Component RGB Gaussian Mixture Model (Full 3×3 Covariance)
// ============================================================================

const GMM_K: usize = 5;

#[derive(Debug, Clone)]
struct GmmComponent {
    weight: f32,
    mean: [f32; 3],
    inv_cov: [[f32; 3]; 3],
    log_norm: f32,
}

#[derive(Debug, Clone)]
struct ColorGmm {
    comps: Vec<GmmComponent>,
}

impl ColorGmm {
    fn fit(samples: &[[f32; 3]]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        // Orchard–Bouman deterministic binary variance splitting up to GMM_K clusters.
        let mut clusters: Vec<Vec<[f32; 3]>> = vec![samples.to_vec()];
        while clusters.len() < GMM_K {
            let mut split_idx = None;
            let mut best_var = 1e-5_f32;
            let mut best_axis = 0usize;
            let mut best_mean = 0.0_f32;
            for (ci, cl) in clusters.iter().enumerate() {
                if cl.len() < 4 {
                    continue;
                }
                let n = cl.len() as f32;
                let mut m = [0.0_f32; 3];
                for p in cl {
                    m[0] += p[0];
                    m[1] += p[1];
                    m[2] += p[2];
                }
                m[0] /= n;
                m[1] /= n;
                m[2] /= n;
                let mut var = [0.0_f32; 3];
                for p in cl {
                    var[0] += (p[0] - m[0]).powi(2);
                    var[1] += (p[1] - m[1]).powi(2);
                    var[2] += (p[2] - m[2]).powi(2);
                }
                for ax in 0..3 {
                    let v = var[ax] / n;
                    if v > best_var {
                        best_var = v;
                        split_idx = Some(ci);
                        best_axis = ax;
                        best_mean = m[ax];
                    }
                }
            }
            let Some(ci) = split_idx else {
                break;
            };
            let old = clusters.swap_remove(ci);
            let mut left = Vec::with_capacity(old.len() / 2);
            let mut right = Vec::with_capacity(old.len() / 2);
            for p in old {
                if p[best_axis] <= best_mean {
                    left.push(p);
                } else {
                    right.push(p);
                }
            }
            if left.is_empty() || right.is_empty() {
                let merged = if left.is_empty() { right } else { left };
                clusters.push(merged);
                break;
            }
            clusters.push(left);
            clusters.push(right);
        }

        let total = samples.len() as f32;
        let mut comps = Vec::with_capacity(clusters.len());
        for cl in &clusters {
            if let Some(c) = build_gmm_comp(cl, cl.len() as f32 / total) {
                comps.push(c);
            }
        }
        if comps.is_empty() {
            return None;
        }
        Some(Self { comps })
    }

    /// Negative log-likelihood `-ln P(rgb)` under the mixture.
    #[inline]
    fn nll(&self, p: [f32; 3]) -> f32 {
        let mut prob = 0.0_f32;
        for c in &self.comps {
            let d = [p[0] - c.mean[0], p[1] - c.mean[1], p[2] - c.mean[2]];
            let maha = d[0] * (c.inv_cov[0][0] * d[0] + c.inv_cov[0][1] * d[1] + c.inv_cov[0][2] * d[2])
                + d[1] * (c.inv_cov[1][0] * d[0] + c.inv_cov[1][1] * d[1] + c.inv_cov[1][2] * d[2])
                + d[2] * (c.inv_cov[2][0] * d[0] + c.inv_cov[2][1] * d[1] + c.inv_cov[2][2] * d[2]);
            prob += c.weight * (-0.5 * maha.max(0.0) - c.log_norm).exp();
        }
        -prob.max(1e-18).ln()
    }
}

fn build_gmm_comp(pts: &[[f32; 3]], weight: f32) -> Option<GmmComponent> {
    if pts.is_empty() || weight <= 0.0 {
        return None;
    }
    let n = pts.len() as f32;
    let mut mean = [0.0_f32; 3];
    for p in pts {
        mean[0] += p[0];
        mean[1] += p[1];
        mean[2] += p[2];
    }
    mean[0] /= n;
    mean[1] /= n;
    mean[2] /= n;

    let mut cov = [[0.0_f32; 3]; 3];
    for p in pts {
        let d = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]];
        for r in 0..3 {
            for c in 0..3 {
                cov[r][c] += d[r] * d[c];
            }
        }
    }
    for r in 0..3 {
        for c in 0..3 {
            cov[r][c] /= n;
        }
        // Regularize diagonal so flat color regions remain invertible
        cov[r][r] += 1.5e-3;
    }
    let (inv_cov, det) = invert_sym_3x3(cov)?;
    let log_norm = 0.5 * det.max(1e-12).ln();
    Some(GmmComponent {
        weight,
        mean,
        inv_cov,
        log_norm,
    })
}

fn invert_sym_3x3(m: [[f32; 3]; 3]) -> Option<([[f32; 3]; 3], f32)> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    Some((
        [
            [c00 * inv, c01 * inv, c02 * inv],
            [c01 * inv, c11 * inv, c12 * inv],
            [c02 * inv, c12 * inv, c22 * inv],
        ],
        det,
    ))
}

// ============================================================================
// 3. Working-Resolution sRGB Buffer + SLIC Superpixels + Saliency + GrabCut
// ============================================================================

struct WorkRgb {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

impl WorkRgb {
    fn from_linear_scaled(img: &LinearImageF32, max_pixels: usize) -> (Self, usize) {
        let fw = img.width as usize;
        let fh = img.height as usize;
        let total = fw * fh;
        let step = if total <= max_pixels {
            1usize
        } else {
            ((total as f32 / max_pixels as f32).sqrt().ceil() as usize).max(1)
        };
        let w = fw.div_ceil(step).max(1);
        let h = fh.div_ceil(step).max(1);
        let mut px = Vec::with_capacity(w * h);
        for sy in 0..h {
            let y0 = sy * step;
            let y1 = (y0 + step).min(fh);
            for sx in 0..w {
                let x0 = sx * step;
                let x1 = (x0 + step).min(fw);
                let mut acc = [0.0_f32; 3];
                let mut cnt = 0.0_f32;
                for y in y0..y1 {
                    let row = y * fw;
                    for x in x0..x1 {
                        let p = img.pixels[row + x];
                        acc[0] += linear_to_srgb(p[0]);
                        acc[1] += linear_to_srgb(p[1]);
                        acc[2] += linear_to_srgb(p[2]);
                        cnt += 1.0;
                    }
                }
                let inv = 1.0 / cnt.max(1.0);
                px.push([acc[0] * inv, acc[1] * inv, acc[2] * inv]);
            }
        }
        (Self { w, h, px }, step)
    }
}

const TRIMAP_BG: u8 = 0;
const TRIMAP_PR_BG: u8 = 1;
const TRIMAP_PR_FG: u8 = 2;
const TRIMAP_FG: u8 = 3;

fn grabcut_run(img: &WorkRgb, trimap: &mut [u8], iterations: usize) -> Option<(ColorGmm, ColorGmm)> {
    let (w, h) = (img.w, img.h);
    let n = w * h;
    if n < 4 || trimap.len() != n {
        return None;
    }

    // Compute contrast-sensitive smoothness scale `beta = 1 / (2 * mean(||I_p - I_q||^2))`.
    let mut sum_sq = 0.0_f64;
    let mut edge_cnt = 0usize;
    let offsets: [(isize, isize, f32); 4] = [
        (1, 0, 1.0),
        (0, 1, 1.0),
        (1, 1, std::f32::consts::FRAC_1_SQRT_2),
        (-1, 1, std::f32::consts::FRAC_1_SQRT_2),
    ];
    for y in 0..h {
        for x in 0..w {
            let p = img.px[y * w + x];
            for &(dx, dy, _) in &offsets {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                    let q = img.px[ny as usize * w + nx as usize];
                    let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                    sum_sq += f64::from(d2);
                    edge_cnt += 1;
                }
            }
        }
    }
    let mean_sq = (sum_sq / edge_cnt.max(1) as f64).max(1e-5) as f32;
    let beta = 1.0 / (2.0 * mean_sq);
    let gamma = 50.0_f32;
    let hard_cap = 9.0 * gamma;

    // Precompute pairwise 8-neighbor capacities once (reused across EM iterations).
    let mut edges: Vec<(usize, usize, f32)> = Vec::with_capacity(edge_cnt);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = img.px[i];
            for &(dx, dy, inv_dist) in &offsets {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx >= 0 && nx < w as isize && ny >= 0 && ny < h as isize {
                    let j = ny as usize * w + nx as usize;
                    let q = img.px[j];
                    let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                    let wt = gamma * inv_dist * (-beta * d2).exp();
                    edges.push((i, j, wt));
                }
            }
        }
    }

    let mut last_models: Option<(ColorGmm, ColorGmm)> = None;
    let iters = iterations.clamp(1, 8);
    for _ in 0..iters {
        let mut fg_samples = Vec::new();
        let mut bg_samples = Vec::new();
        for (i, &t) in trimap.iter().enumerate() {
            match t {
                TRIMAP_FG | TRIMAP_PR_FG => fg_samples.push(img.px[i]),
                _ => bg_samples.push(img.px[i]),
            }
        }
        let (Some(fg_gmm), Some(bg_gmm)) = (ColorGmm::fit(&fg_samples), ColorGmm::fit(&bg_samples))
        else {
            return last_models;
        };

        let mut g = MaxFlowGraph::with_capacity(n, edges.len());
        for (i, &t) in trimap.iter().enumerate() {
            match t {
                TRIMAP_BG => g.add_tweights(i, 0.0, hard_cap),
                TRIMAP_FG => g.add_tweights(i, hard_cap, 0.0),
                _ => {
                    let p = img.px[i];
                    let cap_s = bg_gmm.nll(p).clamp(0.0, hard_cap);
                    let cap_t = fg_gmm.nll(p).clamp(0.0, hard_cap);
                    g.add_tweights(i, cap_s, cap_t);
                }
            }
        }
        for &(u, v, wt) in &edges {
            g.add_edge(u, v, wt, wt);
        }
        g.maxflow_bk();

        let mut changed = 0usize;
        for (i, t) in trimap.iter_mut().enumerate() {
            if *t == TRIMAP_PR_BG || *t == TRIMAP_PR_FG {
                let next = if g.in_source(i) {
                    TRIMAP_PR_FG
                } else {
                    TRIMAP_PR_BG
                };
                if next != *t {
                    *t = next;
                    changed += 1;
                }
            }
        }
        last_models = Some((fg_gmm, bg_gmm));
        if changed * 500 < n {
            break;
        }
    }
    last_models
}

/// Oklab SLIC superpixels + Zhu et al. (CVPR 2014) geodesic boundary connectivity + Achanta
/// (CVPR 2009) frequency-tuned saliency for zero-ML Subject Detection.
fn compute_subject_saliency(img: &WorkRgb) -> Vec<f32> {
    let (w, h) = (img.w, img.h);
    let n = w * h;
    let lab: Vec<[f32; 3]> = img
        .px
        .iter()
        .map(|p| linear_rgb_to_oklab([srgb_to_linear(p[0]), srgb_to_linear(p[1]), srgb_to_linear(p[2])]))
        .collect();

    // 1. Achanta frequency-tuned saliency: lightly blurred Oklab distance from image mean.
    let mut l_ch = Vec::with_capacity(n);
    let mut a_ch = Vec::with_capacity(n);
    let mut b_ch = Vec::with_capacity(n);
    let mut mean = [0.0_f32; 3];
    for p in &lab {
        l_ch.push(p[0]);
        a_ch.push(p[1]);
        b_ch.push(p[2]);
        mean[0] += p[0];
        mean[1] += p[1];
        mean[2] += p[2];
    }
    let inv_n = 1.0 / n.max(1) as f32;
    mean[0] *= inv_n;
    mean[1] *= inv_n;
    mean[2] *= inv_n;
    let bl = box_mean_f32(&l_ch, w, h, 2);
    let ba = box_mean_f32(&a_ch, w, h, 2);
    let bb = box_mean_f32(&b_ch, w, h, 2);
    let mut ft_sal = vec![0.0_f32; n];
    let mut ft_max = 1e-6_f32;
    for i in 0..n {
        let dl = bl[i] - mean[0];
        let da = ba[i] - mean[1];
        let db = bb[i] - mean[2];
        let d = (dl * dl + 2.2 * (da * da + db * db)).sqrt();
        ft_sal[i] = d;
        ft_max = ft_max.max(d);
    }
    for v in &mut ft_sal {
        *v /= ft_max;
    }

    // 2. SLIC superpixels (~140..220 regions) + Zhu geodesic boundary connectivity.
    let target_k = (n / 180).clamp(32, 220);
    let step = ((n as f32 / target_k as f32).sqrt().round() as usize).max(4);
    let mut centers: Vec<[f32; 5]> = Vec::new();
    let mut y = (step / 2).min(h.saturating_sub(1));
    while y < h {
        let mut x = (step / 2).min(w.saturating_sub(1));
        while x < w {
            let p = lab[y * w + x];
            centers.push([p[0], p[1], p[2], x as f32, y as f32]);
            x += step;
        }
        y += step;
    }
    if centers.is_empty() && !lab.is_empty() {
        let p = lab[0];
        centers.push([p[0], p[1], p[2], 0.0, 0.0]);
    }
    let k = centers.len();
    let mut labels = vec![0usize; n];
    let mut best_d = vec![f32::INFINITY; n];
    let inv_s2 = 0.08 / ((step * step) as f32);

    for _ in 0..4 {
        best_d.fill(f32::INFINITY);
        for (ci, c) in centers.iter().enumerate() {
            let x0 = (c[3] as isize - step as isize).max(0) as usize;
            let x1 = (c[3] as usize + step + 1).min(w);
            let y0 = (c[4] as isize - step as isize).max(0) as usize;
            let y1 = (c[4] as usize + step + 1).min(h);
            for py in y0..y1 {
                let row = py * w;
                let dy = py as f32 - c[4];
                for px in x0..x1 {
                    let i = row + px;
                    let p = lab[i];
                    let dc = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2);
                    let dx = px as f32 - c[3];
                    let d = dc + (dx * dx + dy * dy) * inv_s2;
                    if d < best_d[i] {
                        best_d[i] = d;
                        labels[i] = ci;
                    }
                }
            }
        }
        let mut acc = vec![[0.0_f64; 5]; k];
        let mut cnt = vec![0usize; k];
        for py in 0..h {
            for px in 0..w {
                let i = py * w + px;
                let ci = labels[i];
                let p = lab[i];
                acc[ci][0] += f64::from(p[0]);
                acc[ci][1] += f64::from(p[1]);
                acc[ci][2] += f64::from(p[2]);
                acc[ci][3] += px as f64;
                acc[ci][4] += py as f64;
                cnt[ci] += 1;
            }
        }
        for ci in 0..k {
            if cnt[ci] > 0 {
                let inv = 1.0 / cnt[ci] as f64;
                for m in 0..5 {
                    centers[ci][m] = (acc[ci][m] * inv) as f32;
                }
            }
        }
    }

    // Build superpixel adjacency list & border counts
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); k];
    let mut border_cnt = vec![0u32; k];
    let mut area_cnt = vec![0u32; k];
    for py in 0..h {
        for px in 0..w {
            let i = py * w + px;
            let c0 = labels[i];
            area_cnt[c0] += 1;
            if px == 0 || py == 0 || px + 1 == w || py + 1 == h {
                border_cnt[c0] += 1;
            }
            if px + 1 < w {
                let c1 = labels[i + 1];
                if c1 != c0 && !adj[c0].contains(&c1) {
                    adj[c0].push(c1);
                    adj[c1].push(c0);
                }
            }
            if py + 1 < h {
                let c1 = labels[i + w];
                if c1 != c0 && !adj[c0].contains(&c1) {
                    adj[c0].push(c1);
                    adj[c1].push(c0);
                }
            }
        }
    }

    // Pairwise geodesic color distances between superpixels via multi-source Dijkstra from each node.
    let mut bg_prob = vec![0.0_f32; k];
    let mut geo_dist = vec![vec![0.0_f32; k]; k];
    #[derive(Copy, Clone)]
    struct State {
        cost: f32,
        node: usize,
    }
    impl PartialEq for State {
        fn eq(&self, other: &Self) -> bool {
            self.cost == other.cost && self.node == other.node
        }
    }
    impl Eq for State {}
    impl PartialOrd for State {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for State {
        fn cmp(&self, other: &Self) -> Ordering {
            other.cost.total_cmp(&self.cost).then_with(|| self.node.cmp(&other.node))
        }
    }

    for src in 0..k {
        let mut d = vec![f32::INFINITY; k];
        let mut heap = BinaryHeap::new();
        d[src] = 0.0;
        heap.push(State { cost: 0.0, node: src });
        while let Some(State { cost, node }) = heap.pop() {
            if cost > d[node] {
                continue;
            }
            let c0 = centers[node];
            for &nbr in &adj[node] {
                let c1 = centers[nbr];
                let edge_w = ((c0[0] - c1[0]).powi(2)
                    + (c0[1] - c1[1]).powi(2)
                    + (c0[2] - c1[2]).powi(2))
                .sqrt();
                let nc = cost + edge_w;
                if nc < d[nbr] {
                    d[nbr] = nc;
                    heap.push(State { cost: nc, node: nbr });
                }
            }
        }
        geo_dist[src] = d;
        // Boundary connectivity `BndCon(src) = Len_bnd / sqrt(Area)`
        let mut len_bnd = 0.0_f32;
        let mut area_w = 0.0_f32;
        for j in 0..k {
            let s = (-geo_dist[src][j].powi(2) / (2.0 * 0.12 * 0.12)).exp();
            area_w += s;
            if border_cnt[j] > 0 {
                len_bnd += s;
            }
        }
        let bnd_con = len_bnd / area_w.sqrt().max(1e-4);
        bg_prob[src] = 1.0 - (-bnd_con * bnd_con / (2.0 * 1.2 * 1.2)).exp();
    }

    // Background-weighted contrast foreground cue per superpixel
    let mut sp_sal = vec![0.0_f32; k];
    let mut max_sp = 1e-6_f32;
    let diag = (w as f32).hypot(h as f32).max(1.0);
    for i in 0..k {
        let mut contrast = 0.0_f32;
        for j in 0..k {
            let dc = ((centers[i][0] - centers[j][0]).powi(2)
                + (centers[i][1] - centers[j][1]).powi(2)
                + (centers[i][2] - centers[j][2]).powi(2))
            .sqrt();
            let ds = (centers[i][3] - centers[j][3]).hypot(centers[i][4] - centers[j][4]) / diag;
            let spa = (-ds * ds / (2.0 * 0.35 * 0.35)).exp();
            contrast += dc * spa * bg_prob[j];
        }
        // Favor high background contrast and low boundary connectivity
        let val = contrast * (1.0 - 0.65 * bg_prob[i]);
        sp_sal[i] = val;
        max_sp = max_sp.max(val);
    }
    for v in &mut sp_sal {
        *v /= max_sp;
    }

    // Combine geodesic superpixel saliency + frequency-tuned saliency + mild center prior.
    let mut out = vec![0.0_f32; n];
    for py in 0..h {
        let ny = (py as f32 + 0.5) / h as f32 - 0.5;
        for px in 0..w {
            let nx = (px as f32 + 0.5) / w as f32 - 0.5;
            let center_w = 0.85 + 0.15 * (-(nx * nx + ny * ny) * 3.0).exp();
            let i = py * w + px;
            out[i] = ((0.65 * sp_sal[labels[i]] + 0.35 * ft_sal[i]) * center_w).clamp(0.0, 1.0);
        }
    }
    out
}

fn keep_main_subject_components(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let (labels, sizes) = connected_components_8(mask, w, h);
    if sizes.is_empty() {
        return mask.to_vec();
    }
    let mut best_ci = 0usize;
    let mut best_sz = 0usize;
    for (ci, &sz) in sizes.iter().enumerate() {
        if sz > best_sz {
            best_sz = sz;
            best_ci = ci;
        }
    }
    let main_id = (best_ci + 1) as u32;
    let min_keep = (best_sz / 10).max(8);
    labels
        .into_iter()
        .map(|l| l != 0 && (l == main_id || sizes[(l - 1) as usize] >= min_keep))
        .collect()
}

fn upsample_and_guide_mask(
    full_img: &LinearImageF32,
    low_mask: &[f32],
    lw: usize,
    lh: usize,
    guide_radius: usize,
) -> Vec<f32> {
    let fw = full_img.width as usize;
    let fh = full_img.height as usize;
    let mut up = vec![0.0_f32; fw * fh];
    if lw == fw && lh == fh {
        up.copy_from_slice(&low_mask[..fw * fh]);
    } else {
        let sx = lw as f32 / fw.max(1) as f32;
        let sy = lh as f32 / fh.max(1) as f32;
        for y in 0..fh {
            let fy = ((y as f32 + 0.5) * sy - 0.5).clamp(0.0, (lh - 1) as f32);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(lh - 1);
            let ty = fy - y0 as f32;
            for x in 0..fw {
                let fx = ((x as f32 + 0.5) * sx - 0.5).clamp(0.0, (lw - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(lw - 1);
                let tx = fx - x0 as f32;
                let top = low_mask[y0 * lw + x0] * (1.0 - tx) + low_mask[y0 * lw + x1] * tx;
                let bot = low_mask[y1 * lw + x0] * (1.0 - tx) + low_mask[y1 * lw + x1] * tx;
                up[y * fw + x] = top * (1.0 - ty) + bot * ty;
            }
        }
    }
    if guide_radius == 0 {
        return up;
    }
    let guided = guided_filter_color_f32(full_img, &up, guide_radius, 1e-3);
    // Keep sure interior/exterior crisp and apply guided edge alignment in transition band.
    let bin: Vec<bool> = up.iter().map(|&v| v >= 0.5).collect();
    let inv_bin: Vec<bool> = bin.iter().map(|&v| !v).collect();
    let d_in = edt_2d(&inv_bin, fw, fh);
    let d_out = edt_2d(&bin, fw, fh);
    let band = (guide_radius as f32).max(2.0) * 1.5;
    let mut out = vec![0.0_f32; fw * fh];
    for i in 0..fw * fh {
        let edge_dist = d_in[i].min(d_out[i]);
        if edge_dist <= band {
            out[i] = guided[i].clamp(0.0, 1.0);
        } else {
            out[i] = if bin[i] { 1.0 } else { 0.0 };
        }
    }
    out
}

// ============================================================================
// 4. Smart Selection Public APIs: Subject, Sky, Focus Area, GrabCut Rect
// ============================================================================

/// Zero-ML Select Subject returning a soft `[0.0, 1.0]` full-resolution alpha mask.
pub fn select_subject_mask(img: &LinearImageF32) -> Vec<f32> {
    let fw = img.width as usize;
    let fh = img.height as usize;
    if fw < 4 || fh < 4 {
        return vec![1.0; fw * fh];
    }
    let (work, _) = WorkRgb::from_linear_scaled(img, SEGMENT_SUBJECT_WORK_PX);
    let (w, h) = (work.w, work.h);
    let sal = compute_subject_saliency(&work);
    let thr = otsu_threshold(&sal).clamp(0.18, 0.82);

    let mut trimap = vec![TRIMAP_PR_BG; w * h];
    let mut any_fg = false;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            trimap[i] = if sal[i] >= thr && !border {
                any_fg = true;
                TRIMAP_PR_FG
            } else if border || sal[i] < 0.35 * thr {
                TRIMAP_BG
            } else {
                TRIMAP_PR_BG
            };
        }
    }
    if !any_fg {
        return vec![0.0; fw * fh];
    }

    let Some((fg1, bg1)) = grabcut_run(&work, &mut trimap, 5) else {
        return vec![0.0; fw * fh];
    };
    let pass1: Vec<bool> = trimap
        .iter()
        .map(|&t| t == TRIMAP_FG || t == TRIMAP_PR_FG)
        .collect();
    let pass1 = keep_main_subject_components(&pass1, w, h);
    if !pass1.iter().any(|&v| v) {
        return vec![0.0; fw * fh];
    }

    // Pass 2 (backdrop-only model pass): protects light subject parts whose color was near the backdrop!
    let mut border_samples = Vec::with_capacity(2 * (w + h));
    for x in 0..w {
        if !pass1[x] {
            border_samples.push(work.px[x]);
        }
        if !pass1[(h - 1) * w + x] {
            border_samples.push(work.px[(h - 1) * w + x]);
        }
    }
    for y in 1..h - 1 {
        if !pass1[y * w] {
            border_samples.push(work.px[y * w]);
        }
        if !pass1[y * w + w - 1] {
            border_samples.push(work.px[y * w + w - 1]);
        }
    }
    let final_bin = if let Some(backdrop_gmm) = ColorGmm::fit(&border_samples) {
        let mut trimap2 = vec![TRIMAP_PR_BG; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let border = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
                if border && !pass1[i] {
                    trimap2[i] = TRIMAP_BG;
                } else if pass1[i] {
                    trimap2[i] = TRIMAP_PR_FG;
                } else if backdrop_gmm.nll(work.px[i]) > bg1.nll(work.px[i]) + 2.5
                    && fg1.nll(work.px[i]) < backdrop_gmm.nll(work.px[i])
                {
                    trimap2[i] = TRIMAP_PR_FG;
                } else {
                    trimap2[i] = TRIMAP_PR_BG;
                }
            }
        }
        if grabcut_run(&work, &mut trimap2, 3).is_some() {
            let p2: Vec<bool> = trimap2
                .iter()
                .map(|&t| t == TRIMAP_FG || t == TRIMAP_PR_FG)
                .collect();
            let kept = keep_main_subject_components(&p2, w, h);
            if kept.iter().any(|&v| v) { kept } else { pass1 }
        } else {
            pass1
        }
    } else {
        pass1
    };

    let low_f32: Vec<f32> = final_bin.iter().map(|&b| if b { 1.0 } else { 0.0 }).collect();
    let guide_r = (fw.min(fh) / 80).clamp(2, 12);
    upsample_and_guide_mask(img, &low_f32, w, h, guide_r)
}

/// Zero-ML Select Sky (`threshold: 0..100`, `softness: 0..100`).
pub fn select_sky_mask(img: &LinearImageF32, threshold: f32, softness: f32) -> Vec<f32> {
    let fw = img.width as usize;
    let fh = img.height as usize;
    if fw < 4 || fh < 4 {
        return vec![0.0; fw * fh];
    }
    let (work, _) = WorkRgb::from_linear_scaled(img, SEGMENT_SKY_WORK_PX);
    let (w, h) = (work.w, work.h);
    let n = w * h;

    // 1. Sky color prior × smoothness penalty
    let y_luma: Vec<f32> = work
        .px
        .iter()
        .map(|p| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2])
        .collect();
    let mut grad = vec![0.0_f32; n];
    for y in 0..h {
        let yu = y.saturating_sub(1) * w;
        let yd = (y + 1).min(h - 1) * w;
        let row = y * w;
        for x in 0..w {
            let xl = x.saturating_sub(1);
            let xr = (x + 1).min(w - 1);
            let gx = y_luma[row + xr] - y_luma[row + xl];
            let gy = y_luma[yd + x] - y_luma[yu + x];
            grad[row + x] = gx.hypot(gy) * 0.5;
        }
    }
    let tex = box_mean_f32(&grad, w, h, 2);
    let mut like = vec![0.0_f32; n];
    for i in 0..n {
        let [r, g, b] = work.px[i];
        let yv = y_luma[i];
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let sat = if mx > 1e-4 { (mx - mn) / mx } else { 0.0 };
        let blue = smoothstep(0.02, 0.12, b - r)
            * smoothstep(-0.12, 0.0, b - g)
            * smoothstep(0.18, 0.4, yv);
        let overcast = smoothstep(0.5, 0.75, yv) * (1.0 - smoothstep(0.12, 0.3, sat));
        let warm = 0.6
            * smoothstep(0.55, 0.8, yv)
            * smoothstep(0.0, 0.1, r - b)
            * (1.0 - smoothstep(0.05, 0.25, g - b - 0.2));
        let prior = blue.max(overcast).max(warm);
        like[i] = prior * (1.0 - smoothstep(0.02, 0.09, tex[i]));
    }

    let thr = 0.12 + 0.6 * (threshold.clamp(0.0, 100.0) / 100.0);
    let top_rows = (h / 20).max(2);
    let mut mask = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..(top_rows * w).min(n) {
        if like[i] > thr {
            mask[i] = true;
            stack.push(i);
        }
    }
    // Overhang fallback: check upper half if top rows were obstructed.
    if stack.len() * 20 < top_rows * w {
        for i in 0..((h / 2) * w).min(n) {
            if like[i] > thr + 0.12 {
                mask[i] = true;
                stack.push(i);
            }
        }
    }
    if stack.is_empty() {
        return vec![0.0; fw * fh];
    }

    // 2. Gradual-change 4-connected region growing
    while let Some(i) = stack.pop() {
        let x = i % w;
        let y = i / w;
        let p = work.px[i];
        let nbrs = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        for j in nbrs.into_iter().flatten() {
            if mask[j] || like[j] <= thr {
                continue;
            }
            let q = work.px[j];
            let d = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt();
            if d <= 0.14 {
                mask[j] = true;
                stack.push(j);
            }
        }
    }

    // 3. Disconnected sky-through-branches recovery using a sky GMM
    let sky_samples: Vec<[f32; 3]> = work
        .px
        .iter()
        .zip(&mask)
        .filter_map(|(&p, &m)| m.then_some(p))
        .collect();
    if let Some(sky_gmm) = ColorGmm::fit(&sky_samples) {
        let mut nlls: Vec<f32> = sky_samples.iter().map(|&p| sky_gmm.nll(p)).collect();
        nlls.sort_by(f32::total_cmp);
        let p85 = nlls[(nlls.len() * 85 / 100).min(nlls.len() - 1)];
        let upper_limit = ((h * 3) / 4).min(h);
        for y in 0..upper_limit {
            for x in 0..w {
                let i = y * w + x;
                if !mask[i] && like[i] > thr + 0.08 && sky_gmm.nll(work.px[i]) <= p85 {
                    mask[i] = true;
                }
            }
        }
    }

    let cleaned = morph_mask(&morph_mask(&mask, w, h, 1, true, false), w, h, 1, false, false);
    let low_f32: Vec<f32> = cleaned.iter().map(|&b| if b { 1.0 } else { 0.0 }).collect();
    let guide_r = ((softness.clamp(0.0, 100.0) / 100.0) * 14.0).round() as usize;
    upsample_and_guide_mask(img, &low_f32, w, h, guide_r.max(2))
}

/// Zero-ML Select Focus Area using Nayar–Nakagawa Sum-of-Modified-Laplacian sharpness + Color Guided Filter.
pub fn select_focus_mask(img: &LinearImageF32, range: f32, noise: f32) -> Vec<f32> {
    let fw = img.width as usize;
    let fh = img.height as usize;
    if fw < 4 || fh < 4 {
        return vec![1.0; fw * fh];
    }
    let (work, _) = WorkRgb::from_linear_scaled(img, SEGMENT_FOCUS_WORK_PX);
    let (w, h) = (work.w, work.h);
    let n = w * h;

    let y_luma: Vec<f32> = work
        .px
        .iter()
        .map(|p| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2])
        .collect();
    let mut sml = vec![0.0_f32; n];
    for y in 0..h {
        let row = y * w;
        let yu = y.saturating_sub(1) * w;
        let yd = (y + 1).min(h - 1) * w;
        for x in 0..w {
            let c = y_luma[row + x];
            let xl = x.saturating_sub(1);
            let xr = (x + 1).min(w - 1);
            sml[row + x] = (2.0 * c - y_luma[row + xl] - y_luma[row + xr]).abs()
                + (2.0 * c - y_luma[yu + x] - y_luma[yd + x]).abs();
        }
    }
    let r = (w.min(h) / 50).max(3);
    let energy = box_mean_f32(&sml, w, h, r);
    let mut sorted = energy.clone();
    let k99 = ((sorted.len() as f32 * 0.99) as usize).min(sorted.len().saturating_sub(1));
    sorted.select_nth_unstable_by(k99, f32::total_cmp);
    let p99 = sorted[k99].max(1e-6);
    let floor = noise.clamp(0.0, 1.0) * 0.5;
    let sharp: Vec<f32> = energy
        .iter()
        .map(|&v| ((v / p99).min(1.0) - floor).max(0.0) / (1.0 - floor).max(1e-3))
        .collect();

    let t = 0.05 + 0.9 * (1.0 - range.clamp(0.0, 1.0)).powi(2);
    let bin: Vec<f32> = sharp.iter().map(|&v| if v >= t { 1.0 } else { 0.0 }).collect();
    let guide_r = (fw.min(fh) / 60).clamp(2, 16);
    upsample_and_guide_mask(img, &bin, w, h, guide_r)
}

/// Interactive GrabCut foreground mask initialized from a normalized `[0..1]` rectangle `(x, y, w, h)`.
pub fn grabcut_rect_mask(
    img: &LinearImageF32,
    rect_norm: [f32; 4],
    iterations: u32,
) -> Vec<f32> {
    let fw = img.width as usize;
    let fh = img.height as usize;
    if fw < 4 || fh < 4 {
        return vec![1.0; fw * fh];
    }
    let (work, _) = WorkRgb::from_linear_scaled(img, SEGMENT_SUBJECT_WORK_PX);
    let (w, h) = (work.w, work.h);

    let rx0 = (rect_norm[0].clamp(0.0, 1.0) * w as f32).floor() as usize;
    let ry0 = (rect_norm[1].clamp(0.0, 1.0) * h as f32).floor() as usize;
    let rx1 = ((rect_norm[0] + rect_norm[2]).clamp(0.0, 1.0) * w as f32).ceil() as usize;
    let ry1 = ((rect_norm[1] + rect_norm[3]).clamp(0.0, 1.0) * h as f32).ceil() as usize;

    let mut trimap = vec![TRIMAP_BG; w * h];
    for y in ry0.min(h)..ry1.min(h) {
        for x in rx0.min(w)..rx1.min(w) {
            trimap[y * w + x] = TRIMAP_PR_FG;
        }
    }
    if grabcut_run(&work, &mut trimap, iterations.clamp(1, 8) as usize).is_none() {
        return vec![0.0; fw * fh];
    }
    let low_f32: Vec<f32> = trimap
        .iter()
        .map(|&t| if t == TRIMAP_FG || t == TRIMAP_PR_FG { 1.0 } else { 0.0 })
        .collect();
    let guide_r = (fw.min(fh) / 80).clamp(2, 10);
    upsample_and_guide_mask(img, &low_f32, w, h, guide_r)
}

// ============================================================================
// 5. He et al. Color Guided Filter + Levin Color-Line Matting + Voronoi Decontam
// ============================================================================

/// Grayscale Guided Filter (He et al. ECCV 2010): `q = mean(a) * I + mean(b)`.
pub fn guided_filter_gray_f32(
    guide: &[f32],
    p: &[f32],
    w: usize,
    h: usize,
    radius: usize,
    eps: f32,
) -> Vec<f32> {
    let n = w * h;
    if n == 0 || guide.len() < n || p.len() < n {
        return Vec::new();
    }
    let mi = box_mean_f32(guide, w, h, radius);
    let mp = box_mean_f32(p, w, h, radius);
    let ip: Vec<f32> = guide[..n].iter().zip(&p[..n]).map(|(&a, &b)| a * b).collect();
    let ii: Vec<f32> = guide[..n].iter().map(|&a| a * a).collect();
    let mip = box_mean_f32(&ip, w, h, radius);
    let mii = box_mean_f32(&ii, w, h, radius);
    let mut a = vec![0.0_f32; n];
    let mut b = vec![0.0_f32; n];
    for i in 0..n {
        let var = (mii[i] - mi[i] * mi[i]).max(0.0);
        let cov = mip[i] - mi[i] * mp[i];
        a[i] = cov / (var + eps);
        b[i] = mp[i] - a[i] * mi[i];
    }
    let ma = box_mean_f32(&a, w, h, radius);
    let mb = box_mean_f32(&b, w, h, radius);
    (0..n).map(|i| ma[i] * guide[i] + mb[i]).collect()
}

/// Full 3-channel Color Guided Filter (He et al. PAMI 2013 Eq. 19–21: `a_k = (Σ_k + εU)⁻¹ cov(I, p)`).
pub fn guided_filter_color_f32(
    guide: &LinearImageF32,
    p: &[f32],
    radius: usize,
    eps: f32,
) -> Vec<f32> {
    let w = guide.width as usize;
    let h = guide.height as usize;
    let n = w * h;
    if n == 0 || p.len() < n {
        return Vec::new();
    }
    let r = radius.clamp(1, 64);

    let mut ir = Vec::with_capacity(n);
    let mut ig = Vec::with_capacity(n);
    let mut ib = Vec::with_capacity(n);
    for px in &guide.pixels {
        ir.push(linear_to_srgb(px[0]));
        ig.push(linear_to_srgb(px[1]));
        ib.push(linear_to_srgb(px[2]));
    }
    let mr = box_mean_f32(&ir, w, h, r);
    let mg = box_mean_f32(&ig, w, h, r);
    let mb = box_mean_f32(&ib, w, h, r);
    let mp = box_mean_f32(p, w, h, r);

    let mul = |a: &[f32], b: &[f32]| -> Vec<f32> {
        a.iter().zip(b).map(|(&x, &y)| x * y).collect()
    };
    let crr = box_mean_f32(&mul(&ir, &ir), w, h, r);
    let crg = box_mean_f32(&mul(&ir, &ig), w, h, r);
    let crb = box_mean_f32(&mul(&ir, &ib), w, h, r);
    let cgg = box_mean_f32(&mul(&ig, &ig), w, h, r);
    let cgb = box_mean_f32(&mul(&ig, &ib), w, h, r);
    let cbb = box_mean_f32(&mul(&ib, &ib), w, h, r);

    let crp = box_mean_f32(&mul(&ir, p), w, h, r);
    let cgp = box_mean_f32(&mul(&ig, p), w, h, r);
    let cbp = box_mean_f32(&mul(&ib, p), w, h, r);

    let mut ar = vec![0.0_f32; n];
    let mut ag = vec![0.0_f32; n];
    let mut ab = vec![0.0_f32; n];
    let mut bk = vec![0.0_f32; n];

    for i in 0..n {
        let srr = crr[i] - mr[i] * mr[i] + eps;
        let srg = crg[i] - mr[i] * mg[i];
        let srb = crb[i] - mr[i] * mb[i];
        let sgg = cgg[i] - mg[i] * mg[i] + eps;
        let sgb = cgb[i] - mg[i] * mb[i];
        let sbb = cbb[i] - mb[i] * mb[i] + eps;

        let vr = crp[i] - mr[i] * mp[i];
        let vg = cgp[i] - mg[i] * mp[i];
        let vb = cbp[i] - mb[i] * mp[i];

        if let Some((inv, _)) = invert_sym_3x3([[srr, srg, srb], [srg, sgg, sgb], [srb, sgb, sbb]]) {
            ar[i] = inv[0][0] * vr + inv[0][1] * vg + inv[0][2] * vb;
            ag[i] = inv[1][0] * vr + inv[1][1] * vg + inv[1][2] * vb;
            ab[i] = inv[2][0] * vr + inv[2][1] * vg + inv[2][2] * vb;
            bk[i] = mp[i] - ar[i] * mr[i] - ag[i] * mg[i] - ab[i] * mb[i];
        } else {
            bk[i] = mp[i];
        }
    }

    let mar = box_mean_f32(&ar, w, h, r);
    let mag = box_mean_f32(&ag, w, h, r);
    let mab = box_mean_f32(&ab, w, h, r);
    let mbk = box_mean_f32(&bk, w, h, r);

    (0..n)
        .map(|i| mar[i] * ir[i] + mag[i] * ig[i] + mab[i] * ib[i] + mbk[i])
        .collect()
}

/// Calibrated Feather-px -> Gaussian sigma LUT (PhotoCraft / Select-and-Mask curve).
const FEATHER_SIGMA_LUT: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.5, 0.70),
    (1.0, 1.07),
    (2.0, 1.79),
    (4.0, 4.07),
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RefineEdgeParams {
    /// Guided-filter edge-detection band radius in pixels (`0..=64`).
    pub radius: f32,
    /// Smooth contour rounding (`0..=100`).
    pub smooth: f32,
    /// Gaussian feather radius in pixels (`0..=64`).
    pub feather: f32,
    /// Edge crispness contrast (`0..=100`).
    pub contrast: f32,
    /// Log-odds edge shift (`-100..=100`): multiplies odds `a / (1-a)` by `49^(shift/100)`.
    pub shift_edge: f32,
    /// Levin color-line alpha matting blend inside semi-transparent fringe (`0..=1`).
    pub color_line_matting: f32,
    /// Voronoi foreground color decontamination amount (`0..=1`).
    pub decontaminate: f32,
}

impl Default for RefineEdgeParams {
    fn default() -> Self {
        Self {
            radius: 3.0,
            smooth: 0.0,
            feather: 0.5,
            contrast: 0.0,
            shift_edge: 0.0,
            color_line_matting: 0.35,
            decontaminate: 0.65,
        }
    }
}

fn feather_to_sigma(feather: f32) -> f32 {
    if !feather.is_finite() || feather <= 0.0 {
        return 0.0;
    }
    let f = feather.clamp(0.0, 64.0);
    let last = FEATHER_SIGMA_LUT[FEATHER_SIGMA_LUT.len() - 1];
    if f >= last.0 {
        return last.1 + 0.5 * (f - last.0);
    }
    let idx = FEATHER_SIGMA_LUT.partition_point(|&(x, _)| x <= f).max(1);
    let (f0, s0) = FEATHER_SIGMA_LUT[idx - 1];
    let (f1, s1) = FEATHER_SIGMA_LUT[idx];
    s0 + (s1 - s0) * (f - f0) / (f1 - f0).max(1e-6)
}

/// Select-and-Mask alpha matte refinement:
/// 1. He et al. Color Guided Filter in the edge detection band (`radius`)
/// 2. Levin Color-Line local `(F, B)` alpha projection inside the unknown fringe band
/// 3. Smooth -> Feather -> Contrast -> Log-Odds Shift Edge (`49^(shift/100)`)
pub fn refine_alpha_matte(
    img: &LinearImageF32,
    raw_mask: &[f32],
    params: RefineEdgeParams,
) -> Vec<f32> {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 || raw_mask.len() != n {
        return Vec::new();
    }

    let mut alpha: Vec<f32> = raw_mask.iter().map(|&v| v.clamp(0.0, 1.0)).collect();

    // 1. Edge-band Color Guided Filter
    if params.radius > 0.25 {
        let gf_r = params.radius.ceil().clamp(1.0, 48.0) as usize;
        let guided = guided_filter_color_f32(img, &alpha, gf_r, 1e-4);
        let bin: Vec<bool> = alpha.iter().map(|&v| v >= 0.5).collect();
        let inv: Vec<bool> = bin.iter().map(|&v| !v).collect();
        let d_in = edt_2d(&inv, w, h);
        let d_out = edt_2d(&bin, w, h);
        let band = params.radius.clamp(1.0, 48.0);
        for i in 0..n {
            let d = d_in[i].min(d_out[i]);
            if d <= band {
                let mix = 1.0 - smoothstep(band * 0.5, band, d);
                alpha[i] = (alpha[i] * (1.0 - mix) + guided[i].clamp(0.0, 1.0) * mix).clamp(0.0, 1.0);
            }
        }
    }

    // 2. Levin Color-Line alpha matting inside the semi-transparent unknown fringe (`0.02..0.98`)
    let cl_amt = params.color_line_matting.clamp(0.0, 1.0);
    if cl_amt > 1e-3 {
        let sure_fg: Vec<bool> = alpha.iter().map(|&a| a >= 0.94).collect();
        let sure_bg: Vec<bool> = alpha.iter().map(|&a| a <= 0.06).collect();
        if sure_fg.iter().any(|&v| v) && sure_bg.iter().any(|&v| v) {
            let (_, fg_vor) = edt_2d_with_voronoi(&sure_fg, w, h);
            let (_, bg_vor) = edt_2d_with_voronoi(&sure_bg, w, h);
            for i in 0..n {
                let a = alpha[i];
                if a > 0.02 && a < 0.98 {
                    let fi = fg_vor[i] as usize;
                    let bi = bg_vor[i] as usize;
                    if fi < n && bi < n {
                        let p = img.pixels[i];
                        let f = img.pixels[fi];
                        let b = img.pixels[bi];
                        let df = [f[0] - b[0], f[1] - b[1], f[2] - b[2]];
                        let denom = df[0] * df[0] + df[1] * df[1] + df[2] * df[2];
                        if denom > 2e-4 {
                            let proj = ((p[0] - b[0]) * df[0]
                                + (p[1] - b[1]) * df[1]
                                + (p[2] - b[2]) * df[2])
                                / denom;
                            let est = proj.clamp(0.0, 1.0);
                            alpha[i] = (a * (1.0 - cl_amt) + est * cl_amt).clamp(0.0, 1.0);
                        }
                    }
                }
            }
        }
    }

    // 3. Smooth -> Feather -> Contrast -> Log-Odds Shift Edge
    let smooth_sigma = (params.smooth.clamp(0.0, 100.0) / 100.0) * 4.0;
    if smooth_sigma > 0.15 {
        alpha = gaussian_blur_plane_f32(&alpha, w, h, smooth_sigma);
    }
    let feather_sigma = feather_to_sigma(params.feather);
    if feather_sigma > 0.15 {
        alpha = gaussian_blur_plane_f32(&alpha, w, h, feather_sigma);
    }

    let contrast = params.contrast.clamp(0.0, 100.0) / 100.0;
    if contrast > 1e-4 {
        let gain = 1.0 + contrast * 9.0;
        for a in &mut alpha {
            *a = ((*a - 0.5) * gain + 0.5).clamp(0.0, 1.0);
        }
    }

    let shift = params.shift_edge.clamp(-100.0, 100.0) / 100.0;
    if shift.abs() > 1e-4 {
        let odds_mul = 49.0_f32.powf(shift);
        for a in &mut alpha {
            if *a > 1e-4 && *a < 1.0 - 1e-4 {
                let odds = (*a / (1.0 - *a)) * odds_mul;
                *a = (odds / (1.0 + odds)).clamp(0.0, 1.0);
            }
        }
    }

    alpha
}

/// Voronoi Foreground Color Decontamination: replaces background-contaminated fringe RGB in
/// semi-transparent hair/fur/soft edges with the nearest sure-foreground RGB found via exact
/// `f64` Felzenszwalb–Huttenlocher 2D EDT.
pub fn decontaminate_colors_voronoi(img: &mut LinearImageF32, alpha: &[f32], amount: f32) {
    let amt = amount.clamp(0.0, 1.0);
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if amt <= 1e-4 || n == 0 || alpha.len() != n {
        return;
    }
    let sure_fg: Vec<bool> = alpha.iter().map(|&a| a >= 0.95).collect();
    if !sure_fg.iter().any(|&v| v) {
        return;
    }
    let (dist, voronoi) = edt_2d_with_voronoi(&sure_fg, w, h);
    let src_copy = img.pixels.clone();
    for i in 0..n {
        let a = alpha[i];
        if a > 0.005 && a < 0.95 && dist[i] <= 32.0 {
            let fi = voronoi[i] as usize;
            if fi < n {
                let fg = src_copy[fi];
                let p = img.pixels[i];
                let t = ((1.0 - a) * amt).clamp(0.0, 1.0);
                img.pixels[i] = [
                    p[0] * (1.0 - t) + fg[0] * t,
                    p[1] * (1.0 - t) + fg[1] * t,
                    p[2] * (1.0 - t) + fg[2] * t,
                    p[3],
                ];
            }
        }
    }
}

// ============================================================================
// 6. Exact Color-to-Alpha Unmixing (`P = a*Q + (1-a)*C`)
// ============================================================================

/// Removes a known background key color `C` into alpha while unmixing semi-transparent foreground
/// colors so compositing over `C` again reproduces the original image identically.
pub fn apply_color_to_alpha_f32(
    img: &mut LinearImageF32,
    key: Rgba8,
    transparency_threshold: f32,
    opacity_threshold: f32,
) {
    let key_srgb = [
        f32::from(key.r) / 255.0,
        f32::from(key.g) / 255.0,
        f32::from(key.b) / 255.0,
    ];
    let t_thr = transparency_threshold.clamp(0.0, 0.99);
    let o_thr = opacity_threshold.clamp(t_thr + 1e-4, 1.0);

    for px in &mut img.pixels {
        let mut p = [
            linear_to_srgb(px[0]),
            linear_to_srgb(px[1]),
            linear_to_srgb(px[2]),
        ];
        let mut a = 0.0_f32;
        for c in 0..3 {
            let d = (p[c] - key_srgb[c]).abs();
            let room = if p[c] > key_srgb[c] {
                1.0 - key_srgb[c]
            } else {
                key_srgb[c]
            };
            let hi = o_thr.min(room);
            let ch_a = if d <= t_thr {
                0.0
            } else if d >= hi {
                1.0
            } else {
                ((d - t_thr) / (hi - t_thr).max(1e-6)).clamp(0.0, 1.0)
            };
            a = a.max(ch_a);
        }
        a = a.clamp(0.0, 1.0);
        if a < 1.0 {
            for c in 0..3 {
                p[c] = if a <= 1e-6 {
                    key_srgb[c]
                } else {
                    (key_srgb[c] + (p[c] - key_srgb[c]) / a).clamp(0.0, 1.0)
                };
            }
            px[0] = srgb_to_linear(p[0]);
            px[1] = srgb_to_linear(p[1]);
            px[2] = srgb_to_linear(p[2]);
            px[3] = (px[3] * a).clamp(0.0, 1.0);
        }
    }
}

// ============================================================================
// 7. High-Level Smart Cutout Dispatcher (Zero-Hardcode Enum Dispatch)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartSelectMode {
    #[default]
    Subject,
    Sky,
    FocusArea,
    GrabCut,
}

/// Executes 1-shot zero-ML segmentation + Color Guided Filter / Levin Color-Line matting +
/// Voronoi decontamination + optional background replacement (or transparent PNG cutout).
#[allow(clippy::too_many_arguments)]
pub fn apply_smart_cutout_linear(
    mut img: LinearImageF32,
    mode: SmartSelectMode,
    rect_norm: Option<[f32; 4]>,
    threshold: f32,
    softness: f32,
    range: f32,
    noise: f32,
    iterations: u32,
    invert: bool,
    refine: RefineEdgeParams,
    replace_background: Option<&str>,
    theme: &DocumentTheme,
) -> ZStudioResult<LinearImageF32> {
    let raw_mask = match mode {
        SmartSelectMode::Subject => select_subject_mask(&img),
        SmartSelectMode::Sky => select_sky_mask(&img, threshold, softness),
        SmartSelectMode::FocusArea => select_focus_mask(&img, range, noise),
        SmartSelectMode::GrabCut => {
            let r = rect_norm.unwrap_or([0.1, 0.1, 0.8, 0.8]);
            grabcut_rect_mask(&img, r, iterations)
        }
    };
    if raw_mask.len() != img.pixels.len() {
        return Err(ZStudioError::render("smart cutout mask length mismatch"));
    }

    let mut alpha = refine_alpha_matte(&img, &raw_mask, refine);
    if invert {
        for a in &mut alpha {
            *a = 1.0 - *a;
        }
    }
    decontaminate_colors_voronoi(&mut img, &alpha, refine.decontaminate);

    if let Some(bg_tok) = replace_background {
        let bg_u8 = Rgba8::resolve(bg_tok, theme).unwrap_or(Rgba8::new(10, 10, 11, 255));
        let bg_lin = [
            srgb_u8_to_linear(bg_u8.r),
            srgb_u8_to_linear(bg_u8.g),
            srgb_u8_to_linear(bg_u8.b),
        ];
        let bg_a = f32::from(bg_u8.a) / 255.0;
        for (px, &a) in img.pixels.iter_mut().zip(&alpha) {
            let fa = (px[3] * a).clamp(0.0, 1.0);
            let out_a = (fa + bg_a * (1.0 - fa)).clamp(0.0, 1.0);
            if out_a > 1e-6 {
                let inv = 1.0 / out_a;
                px[0] = (px[0] * fa + bg_lin[0] * bg_a * (1.0 - fa)) * inv;
                px[1] = (px[1] * fa + bg_lin[1] * bg_a * (1.0 - fa)) * inv;
                px[2] = (px[2] * fa + bg_lin[2] * bg_a * (1.0 - fa)) * inv;
            }
            px[3] = out_a;
        }
    } else {
        for (px, &a) in img.pixels.iter_mut().zip(&alpha) {
            px[3] = (px[3] * a).clamp(0.0, 1.0);
        }
    }

    Ok(img)
}
