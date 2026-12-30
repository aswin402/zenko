//! Pure-Rust LSCM (Least Squares Conformal Maps) UV Unwrapping, MaxRects BSSF Atlas Packing,
//! and MikkTSpace-Style Orthonormal Tangent Basis Computation (zero external crates).
//!
//! Pipeline (Sculta `uv.rs` inspired):
//! 1. **Dihedral Chart Segmentation:** partitions triangles across sharp creases (`> 45 deg`),
//!    splitting closed topological spheres into open disks automatically.
//! 2. **LSCM Conformal Solver:** pins the two farthest chart boundary vertices and minimizes
//!    discrete Cauchy-Riemann conformal energy via Jacobi-preconditioned Conjugate Gradient.
//! 3. **MaxRects Best-Short-Side-Fit Packing:** packs area-normalized charts with gutter padding
//!    tightly into `[0, 1]^2` with zero UV overlap.
//! 4. **Per-Vertex Tangents:** computes `[tx, ty, tz, handedness]` orthogonal to vertex normals.

use super::cad_ops::{DVec3, PolyMesh};
use super::geometry::{RawMesh, Vertex3D};
use super::math::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

// ============================================================================
// Step 1: Dihedral Chart Segmentation (Guarantees Open Disks)
// ============================================================================

fn segment_charts(poly: &PolyMesh, crease_deg: f64) -> Vec<Vec<usize>> {
    let nf = poly.faces.len();
    if nf == 0 {
        return Vec::new();
    }
    let cos_thresh = crease_deg.clamp(10.0, 170.0).to_radians().cos();
    let normals: Vec<DVec3> = (0..nf).map(|i| poly.face_normal(i)).collect();

    let mut edge_faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (fi, f) in poly.faces.iter().enumerate() {
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(fi);
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nf];
    for faces in edge_faces.values() {
        if faces.len() == 2 {
            let (f0, f1) = (faces[0], faces[1]);
            if normals[f0].dot(normals[f1]) >= cos_thresh {
                adj[f0].push(f1);
                adj[f1].push(f0);
            }
        }
    }

    let mut visited = vec![false; nf];
    let mut charts = Vec::new();
    let mut q = VecDeque::new();

    for start in 0..nf {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        q.push_back(start);
        let mut chart = Vec::new();
        while let Some(fi) = q.pop_front() {
            chart.push(fi);
            for &nb in &adj[fi] {
                if !visited[nb] {
                    visited[nb] = true;
                    q.push_back(nb);
                }
            }
        }
        // If a smooth chart forms a closed manifold shell (0 boundary edges), bisect it cleanly
        // into two open hemispheres along its centroid X plane so LSCM has an open boundary!
        if chart_boundary_vertices(poly, &chart).len() < 2 && chart.len() >= 4 {
            let mut cx = 0.0_f64;
            for &fi in &chart {
                let f = &poly.faces[fi];
                cx += (poly.positions[f.verts[0] as usize].x
                    + poly.positions[f.verts[1] as usize].x
                    + poly.positions[f.verts[2] as usize].x)
                    / 3.0;
            }
            cx /= chart.len() as f64;
            let mut left = Vec::new();
            let mut right = Vec::new();
            for fi in chart {
                let f = &poly.faces[fi];
                let fx = (poly.positions[f.verts[0] as usize].x
                    + poly.positions[f.verts[1] as usize].x
                    + poly.positions[f.verts[2] as usize].x)
                    / 3.0;
                if fx <= cx {
                    left.push(fi);
                } else {
                    right.push(fi);
                }
            }
            if !left.is_empty() {
                charts.push(left);
            }
            if !right.is_empty() {
                charts.push(right);
            }
        } else {
            charts.push(chart);
        }
    }
    charts
}

fn chart_boundary_vertices(poly: &PolyMesh, chart: &[usize]) -> Vec<u32> {
    let mut counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for &fi in chart {
        let f = &poly.faces[fi];
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut bverts = BTreeSet::new();
    for (&(u, v), &cnt) in &counts {
        if cnt == 1 {
            bverts.insert(u);
            bverts.insert(v);
        }
    }
    bverts.into_iter().collect()
}

// ============================================================================
// Step 2: Sparse LSCM Conformal Parameterization via Preconditioned CG
// ============================================================================

struct UnwrappedChart {
    faces: Vec<usize>,
    /// Local vertex index for each `(face_pos_in_chart, corner_0_1_2)`.
    local_uvs: Vec<[f64; 2]>,
    local_indices: Vec<[usize; 3]>,
    uv_min: [f64; 2],
    uv_size: [f64; 2],
}

fn solve_chart_lscm(poly: &PolyMesh, chart: &[usize]) -> UnwrappedChart {
    // Gather unique chart vertices
    let mut global_to_local: BTreeMap<u32, usize> = BTreeMap::new();
    let mut local_to_global: Vec<u32> = Vec::new();
    let mut local_indices = Vec::with_capacity(chart.len());
    let mut area_3d = 0.0_f64;

    for &fi in chart {
        area_3d += poly.face_area(fi);
        let f = &poly.faces[fi];
        let mut tri_l = [0usize; 3];
        for k in 0..3 {
            let gv = f.verts[k];
            let lv = *global_to_local.entry(gv).or_insert_with(|| {
                let id = local_to_global.len();
                local_to_global.push(gv);
                id
            });
            tri_l[k] = lv;
        }
        local_indices.push(tri_l);
    }

    let nv = local_to_global.len();
    if nv < 3 {
        return UnwrappedChart {
            faces: chart.to_vec(),
            local_uvs: vec![[0.0, 0.0]; nv],
            local_indices,
            uv_min: [0.0, 0.0],
            uv_size: [1e-3, 1e-3],
        };
    }

    // Choose 2 farthest boundary vertices (or farthest overall vertices) to pin at (0,0) and (1,0)
    let bverts = chart_boundary_vertices(poly, chart);
    let candidates: Vec<usize> = if bverts.len() >= 2 {
        bverts
            .iter()
            .filter_map(|gv| global_to_local.get(gv).copied())
            .collect()
    } else {
        (0..nv).collect()
    };
    let mut pin0 = candidates[0];
    let mut pin1 = candidates[candidates.len().saturating_sub(1)];
    let mut best_d2 = -1.0_f64;
    let stride = (candidates.len() / 64).max(1);
    for &a in candidates.iter().step_by(stride) {
        let pa = poly.positions[local_to_global[a] as usize];
        for &b in candidates.iter().step_by(stride) {
            if a == b {
                continue;
            }
            let d2 = pa.sub(poly.positions[local_to_global[b] as usize]).len_sq();
            if d2 > best_d2 {
                best_d2 = d2;
                pin0 = a;
                pin1 = b;
            }
        }
    }

    // Build sparse normal equations `(A^T A) x = A^T b` over free variables `[u_0..u_f, v_0..v_f]`
    let mut free_idx = vec![usize::MAX; nv];
    let mut n_free = 0usize;
    for v in 0..nv {
        if v != pin0 && v != pin1 {
            free_idx[v] = n_free;
            n_free += 1;
        }
    }

    let mut uvs = vec![[0.0_f64; 2]; nv];
    uvs[pin0] = [0.0, 0.0];
    uvs[pin1] = [1.0, 0.0];

    if n_free > 0 {
        let dim = n_free * 2;
        let mut ata_rows: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); dim];
        let mut rhs = vec![0.0_f64; dim];

        // Accumulate 2 conformal residual rows per triangle:
        //   r1 = sum_k (dx_k * u_k - dy_k * v_k) = 0
        //   r2 = sum_k (dy_k * u_k + dx_k * v_k) = 0
        for tri in &local_indices {
            let p0 = poly.positions[local_to_global[tri[0]] as usize];
            let p1 = poly.positions[local_to_global[tri[1]] as usize];
            let p2 = poly.positions[local_to_global[tri[2]] as usize];

            let e1 = p1.sub(p0);
            let e2 = p2.sub(p0);
            let e1_len = e1.length();
            if e1_len < 1e-10 {
                continue;
            }
            let x_axis = e1.scale(1.0 / e1_len);
            let n = e1.cross(e2);
            let area2 = n.length();
            if area2 < 1e-12 {
                continue;
            }
            let y_axis = n.scale(1.0 / area2).cross(x_axis);

            let lx = [0.0, e1_len, e2.dot(x_axis)];
            let ly = [0.0, 0.0, e2.dot(y_axis)];
            let inv_sqrt_a = 1.0 / (area2 * 0.5).sqrt().max(1e-8);
            // Gradient coefficients in local 2D frame
            let wx = [
                (lx[2] - lx[1]) * inv_sqrt_a,
                (lx[0] - lx[2]) * inv_sqrt_a,
                (lx[1] - lx[0]) * inv_sqrt_a,
            ];
            let wy = [
                (ly[1] - ly[2]) * inv_sqrt_a,
                (ly[2] - ly[0]) * inv_sqrt_a,
                (ly[0] - ly[1]) * inv_sqrt_a,
            ];

            // Build the 2 linear rows (row_a: real part, row_b: imag part)
            for mode in 0..2 {
                let mut row_entries: Vec<(usize, f64)> = Vec::with_capacity(6);
                let mut fixed_sum = 0.0_f64;
                for k in 0..3 {
                    let lv = tri[k];
                    let (cu, cv) = if mode == 0 {
                        (wy[k], -wx[k])
                    } else {
                        (wx[k], wy[k])
                    };
                    if lv == pin0 || lv == pin1 {
                        fixed_sum += cu * uvs[lv][0] + cv * uvs[lv][1];
                    } else {
                        let fi = free_idx[lv];
                        if cu.abs() > 1e-14 {
                            row_entries.push((fi, cu));
                        }
                        if cv.abs() > 1e-14 {
                            row_entries.push((n_free + fi, cv));
                        }
                    }
                }
                let b_val = -fixed_sum;
                for &(ci, vi) in &row_entries {
                    rhs[ci] += vi * b_val;
                    for &(cj, vj) in &row_entries {
                        *ata_rows[ci].entry(cj).or_insert(0.0) += vi * vj;
                    }
                }
            }
        }

        // Tiny Tikhonov diagonal regularization for guaranteed SPD convergence
        for i in 0..dim {
            *ata_rows[i].entry(i).or_insert(0.0) += 1e-9;
        }
        let sol = solve_sparse_pcg(&ata_rows, &rhs, 96, 1e-6);
        for v in 0..nv {
            let fi = free_idx[v];
            if fi != usize::MAX {
                uvs[v] = [sol[fi], sol[n_free + fi]];
            }
        }
    }

    // Normalize chart scale proportionally to sqrt(3D area) so texel density is uniform
    let mut area_2d = 0.0_f64;
    for &[a, b, c] in &local_indices {
        let u0 = uvs[a];
        let u1 = uvs[b];
        let u2 = uvs[c];
        area_2d += ((u1[0] - u0[0]) * (u2[1] - u0[1]) - (u2[0] - u0[0]) * (u1[1] - u0[1])).abs() * 0.5;
    }
    let scale = if area_2d > 1e-10 {
        (area_3d.max(1e-8) / area_2d).sqrt()
    } else {
        1.0
    };
    for uv in &mut uvs {
        uv[0] *= scale;
        uv[1] *= scale;
    }

    // Orient chart to its minimum-area axis-aligned bounding box (16 angles in [0, pi/2),
    // snapping 45°-diagonal LSCM pins upright so MaxRects packing achieves >60% UV utilization!)
    let mut best_angle = 0.0_f64;
    let mut best_bbox_area = f64::INFINITY;
    for step in 0..16 {
        let ang = (step as f64 / 16.0) * std::f64::consts::FRAC_PI_2;
        let (s, c) = ang.sin_cos();
        let (mut lo_u, mut hi_u) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut lo_v, mut hi_v) = (f64::INFINITY, f64::NEG_INFINITY);
        for uv in &uvs {
            let ru = uv[0] * c - uv[1] * s;
            let rv = uv[0] * s + uv[1] * c;
            lo_u = lo_u.min(ru);
            hi_u = hi_u.max(ru);
            lo_v = lo_v.min(rv);
            hi_v = hi_v.max(rv);
        }
        let area = (hi_u - lo_u).max(1e-6) * (hi_v - lo_v).max(1e-6);
        if area < best_bbox_area {
            best_bbox_area = area;
            best_angle = ang;
        }
    }
    let (bs, bc) = best_angle.sin_cos();
    let mut min_u = f64::INFINITY;
    let mut min_v = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for uv in &mut uvs {
        let ru = uv[0] * bc - uv[1] * bs;
        let rv = uv[0] * bs + uv[1] * bc;
        uv[0] = ru;
        uv[1] = rv;
        min_u = min_u.min(ru);
        min_v = min_v.min(rv);
        max_u = max_u.max(ru);
        max_v = max_v.max(rv);
    }
    if !min_u.is_finite() {
        min_u = 0.0;
        min_v = 0.0;
        max_u = 1e-3;
        max_v = 1e-3;
    }

    UnwrappedChart {
        faces: chart.to_vec(),
        local_uvs: uvs,
        local_indices,
        uv_min: [min_u, min_v],
        uv_size: [(max_u - min_u).max(1e-5), (max_v - min_v).max(1e-5)],
    }
}

/// Jacobi-preconditioned Conjugate Gradient solver for symmetric positive-definite sparse systems.
fn solve_sparse_pcg(rows: &[BTreeMap<usize, f64>], b: &[f64], max_iters: usize, tol: f64) -> Vec<f64> {
    let n = b.len();
    let mut x = vec![0.0_f64; n];
    let mut inv_diag = vec![1.0_f64; n];
    for i in 0..n {
        let d = rows[i].get(&i).copied().unwrap_or(1.0);
        inv_diag[i] = if d.abs() > 1e-12 { 1.0 / d } else { 1.0 };
    }

    let mut r = b.to_vec();
    let mut z: Vec<f64> = (0..n).map(|i| r[i] * inv_diag[i]).collect();
    let mut p = z.clone();
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let b_norm = b.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    let mut ap = vec![0.0_f64; n];

    for _ in 0..max_iters {
        if r.iter().map(|v| v * v).sum::<f64>().sqrt() <= tol * b_norm {
            break;
        }
        for i in 0..n {
            let mut s = 0.0_f64;
            for (&j, &val) in &rows[i] {
                s += val * p[j];
            }
            ap[i] = s;
        }
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.abs() < 1e-18 {
            break;
        }
        let alpha = rz / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
            z[i] = r[i] * inv_diag[i];
        }
        let rz_new: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        if rz.abs() < 1e-18 {
            break;
        }
        let beta = rz_new / rz;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz = rz_new;
    }
    x
}

// ============================================================================
// Step 3: MaxRects Best-Short-Side-Fit (BSSF) UV Atlas Packing into `[0, 1]^2`
// ============================================================================

#[derive(Clone, Copy)]
struct Rect2D {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn pack_charts_maxrects(charts: &[UnwrappedChart]) -> (Vec<[f64; 2]>, f64) {
    if charts.is_empty() {
        return (Vec::new(), 1.0);
    }
    let total_area: f64 = charts.iter().map(|c| c.uv_size[0] * c.uv_size[1]).sum();
    let max_dim = charts
        .iter()
        .map(|c| c.uv_size[0].max(c.uv_size[1]))
        .fold(1e-3_f64, f64::max);
    let pad = (total_area.sqrt() * 0.015).max(max_dim * 0.012);

    let mut order: Vec<usize> = (0..charts.len()).collect();
    order.sort_by(|&a, &b| {
        (charts[b].uv_size[0] * charts[b].uv_size[1])
            .total_cmp(&(charts[a].uv_size[0] * charts[a].uv_size[1]))
    });

    // Grow square bin cleanly if tight initial guess overflows
    let mut bin_size = (total_area.sqrt() * 1.25).max(max_dim + pad * 2.0);
    for _attempt in 0..6 {
        let mut free_rects = vec![Rect2D {
            x: 0.0,
            y: 0.0,
            w: bin_size,
            h: bin_size,
        }];
        let mut placements = vec![[0.0_f64; 2]; charts.len()];
        let mut all_fit = true;

        for &ci in &order {
            let rw = charts[ci].uv_size[0] + pad;
            let rh = charts[ci].uv_size[1] + pad;
            let mut best_rect: Option<Rect2D> = None;
            let mut best_short = f64::INFINITY;
            let mut best_long = f64::INFINITY;

            for fr in &free_rects {
                if fr.w + 1e-9 >= rw && fr.h + 1e-9 >= rh {
                    let rem_w = (fr.w - rw).abs();
                    let rem_h = (fr.h - rh).abs();
                    let short_side = rem_w.min(rem_h);
                    let long_side = rem_w.max(rem_h);
                    if short_side < best_short
                        || ((short_side - best_short).abs() < 1e-9 && long_side < best_long)
                    {
                        best_short = short_side;
                        best_long = long_side;
                        best_rect = Some(Rect2D {
                            x: fr.x,
                            y: fr.y,
                            w: rw,
                            h: rh,
                        });
                    }
                }
            }

            let Some(placed) = best_rect else {
                all_fit = false;
                break;
            };
            placements[ci] = [placed.x + pad * 0.5, placed.y + pad * 0.5];

            // Split overlapping free rects cleanly (MaxRects invariant)
            let mut next_free = Vec::with_capacity(free_rects.len() + 4);
            for fr in &free_rects {
                if placed.x >= fr.x + fr.w
                    || placed.x + placed.w <= fr.x
                    || placed.y >= fr.y + fr.h
                    || placed.y + placed.h <= fr.y
                {
                    next_free.push(*fr);
                    continue;
                }
                if placed.x > fr.x {
                    next_free.push(Rect2D {
                        x: fr.x,
                        y: fr.y,
                        w: placed.x - fr.x,
                        h: fr.h,
                    });
                }
                if placed.x + placed.w < fr.x + fr.w {
                    next_free.push(Rect2D {
                        x: placed.x + placed.w,
                        y: fr.y,
                        w: (fr.x + fr.w) - (placed.x + placed.w),
                        h: fr.h,
                    });
                }
                if placed.y > fr.y {
                    next_free.push(Rect2D {
                        x: fr.x,
                        y: fr.y,
                        w: fr.w,
                        h: placed.y - fr.y,
                    });
                }
                if placed.y + placed.h < fr.y + fr.h {
                    next_free.push(Rect2D {
                        x: fr.x,
                        y: placed.y + placed.h,
                        w: fr.w,
                        h: (fr.y + fr.h) - (placed.y + placed.h),
                    });
                }
            }
            // Prune contained free rects to keep free list compact
            let mut pruned = Vec::with_capacity(next_free.len());
            for (i, a) in next_free.iter().enumerate() {
                if a.w < 1e-6 || a.h < 1e-6 {
                    continue;
                }
                let contained = next_free.iter().enumerate().any(|(j, b)| {
                    i != j
                        && a.x >= b.x - 1e-9
                        && a.y >= b.y - 1e-9
                        && a.x + a.w <= b.x + b.w + 1e-9
                        && a.y + a.h <= b.y + b.h + 1e-9
                });
                if !contained {
                    pruned.push(*a);
                }
            }
            free_rects = pruned;
        }

        if all_fit {
            return (placements, bin_size);
        }
        bin_size *= 1.35;
    }

    // Guaranteed grid fallback
    let cols = (charts.len() as f64).sqrt().ceil().max(1.0);
    let cell = max_dim + pad;
    let placements = (0..charts.len())
        .map(|i| {
            let c = (i as f64) % cols;
            let r = ((i as f64) / cols).floor();
            [c * cell + pad * 0.5, r * cell + pad * 0.5]
        })
        .collect();
    (placements, cols * cell)
}

/// Unwraps any `RawMesh` into non-overlapping `[0, 1]^2` conformal LSCM UVs (splitting vertices
/// cleanly along chart seams while preserving smooth interpolated vertex normals!).
pub fn unwrap_lscm_in_place(mesh: &mut RawMesh) {
    unwrap_lscm_with_angle(mesh, 45.0);
}

/// Unwraps any `RawMesh` into non-overlapping `[0, 1]^2` conformal LSCM UVs with configurable
/// chart crease angle threshold (degrees), preserving original smooth per-corner vertex normals.
pub fn unwrap_lscm_with_angle(mesh: &mut RawMesh, crease_angle_deg: f64) {
    if mesh.indices.is_empty() {
        return;
    }
    let poly = PolyMesh::from_raw_mesh(mesh);
    let chart_lists = segment_charts(&poly, crease_angle_deg.clamp(5.0, 179.0));
    if chart_lists.is_empty() {
        return;
    }
    let unwrapped: Vec<UnwrappedChart> = chart_lists
        .iter()
        .map(|c| solve_chart_lscm(&poly, c))
        .collect();
    let (placements, bin_size) = pack_charts_maxrects(&unwrapped);
    let inv_bin = 1.0 / bin_size.max(1e-6);

    // Match each `poly.faces[fi]` monotonically back to original `mesh.indices` so smooth vertex
    // normals are preserved verbatim (falling back to face normal only if degenerate/missing).
    let mut orig_face_normals: Vec<[Vec3; 3]> = Vec::with_capacity(poly.faces.len());
    let mut orig_cursor = 0usize;
    let eps_sq = 1e-4_f32;
    for (fi, f) in poly.faces.iter().enumerate() {
        let fn_f = poly.face_normal(fi).to_f32();
        let target = [
            poly.positions[f.verts[0] as usize].to_f32(),
            poly.positions[f.verts[1] as usize].to_f32(),
            poly.positions[f.verts[2] as usize].to_f32(),
        ];
        let mut matched = None;
        let scan_start = orig_cursor;
        while orig_cursor < mesh.indices.len() {
            let [ia, ib, ic] = mesh.indices[orig_cursor];
            orig_cursor += 1;
            let (Some(va), Some(vb), Some(vc)) = (
                mesh.vertices.get(ia as usize),
                mesh.vertices.get(ib as usize),
                mesh.vertices.get(ic as usize),
            ) else {
                continue;
            };
            if va.pos.sub(target[0]).len_sq() <= eps_sq
                && vb.pos.sub(target[1]).len_sq() <= eps_sq
                && vc.pos.sub(target[2]).len_sq() <= eps_sq
            {
                let na = if va.normal.len_sq() > 1e-6 { va.normal.normalize() } else { fn_f };
                let nb = if vb.normal.len_sq() > 1e-6 { vb.normal.normalize() } else { fn_f };
                let nc = if vc.normal.len_sq() > 1e-6 { vc.normal.normalize() } else { fn_f };
                matched = Some([na, nb, nc]);
                break;
            }
        }
        if let Some(norms) = matched {
            orig_face_normals.push(norms);
        } else {
            orig_cursor = scan_start;
            orig_face_normals.push([fn_f, fn_f, fn_f]);
        }
    }

    // Rebuild render vertices with crisp chart-seam UV splits + preserved smooth vertex normals
    let mut out = RawMesh::default();
    for (ci, chart) in unwrapped.iter().enumerate() {
        let origin = placements[ci];
        for (ti, &fi) in chart.faces.iter().enumerate() {
            let f = &poly.faces[fi];
            let corner_normals = orig_face_normals[fi];
            let base = out.vertices.len() as u32;
            for k in 0..3 {
                let gv = f.verts[k] as usize;
                let lv = chart.local_indices[ti][k];
                let raw_uv = chart.local_uvs[lv];
                let u = ((raw_uv[0] - chart.uv_min[0]) + origin[0]) * inv_bin;
                let v = ((raw_uv[1] - chart.uv_min[1]) + origin[1]) * inv_bin;
                out.vertices.push(Vertex3D {
                    pos: poly.positions[gv].to_f32(),
                    normal: corner_normals[k],
                    uv: Vec2::new(u.clamp(0.0, 1.0) as f32, v.clamp(0.0, 1.0) as f32),
                });
            }
            out.indices.push([base, base + 1, base + 2]);
        }
    }
    *mesh = out;
}

// ============================================================================
// Step 4: MikkTSpace-Style Orthonormal Per-Vertex Tangents (`[tx, ty, tz, w]`)
// ============================================================================

/// Computes per-vertex `[tx, ty, tz, handedness]` tangents orthogonalized against vertex normals
/// (ready for glTF 2.0 `TANGENT` attributes and normal-mapped PBR shaders).
pub fn compute_mikktspace_tangents(vertices: &[Vertex3D], indices: &[[u32; 3]]) -> Vec<[f32; 4]> {
    let n = vertices.len();
    let mut tan1 = vec![Vec3::ZERO; n];
    let mut tan2 = vec![Vec3::ZERO; n];

    for &[i0, i1, i2] in indices {
        let (Some(v0), Some(v1), Some(v2)) = (
            vertices.get(i0 as usize),
            vertices.get(i1 as usize),
            vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let e1 = v1.pos.sub(v0.pos);
        let e2 = v2.pos.sub(v0.pos);
        let du1 = v1.uv.x - v0.uv.x;
        let dv1 = v1.uv.y - v0.uv.y;
        let du2 = v2.uv.x - v0.uv.x;
        let dv2 = v2.uv.y - v0.uv.y;
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-8 {
            continue;
        }
        let inv_det = 1.0 / det;
        let sdir = e1.scale(dv2 * inv_det).sub(e2.scale(dv1 * inv_det));
        let tdir = e2.scale(du1 * inv_det).sub(e1.scale(du2 * inv_det));
        for idx in [i0 as usize, i1 as usize, i2 as usize] {
            tan1[idx] = tan1[idx].add(sdir);
            tan2[idx] = tan2[idx].add(tdir);
        }
    }

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let nrm = vertices[i].normal.normalize();
        let t = tan1[i];
        let ortho = t.sub(nrm.scale(nrm.dot(t)));
        let (tx, handed) = if ortho.len_sq() > 1e-8 {
            let tn = ortho.normalize();
            let w = if nrm.cross(tn).dot(tan2[i]) < 0.0 {
                -1.0_f32
            } else {
                1.0_f32
            };
            (tn, w)
        } else {
            let (fallback_t, _) = super::math::build_onb(nrm);
            (fallback_t, 1.0_f32)
        };
        out.push([tx.x, tx.y, tx.z, handed]);
    }
    out
}
