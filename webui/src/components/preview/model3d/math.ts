/**
 * Pure column-major 3D linear algebra, smooth normal + MikkTSpace-style tangent generation,
 * exact glTF 2.0 animation evaluation (LINEAR, STEP, Hermite CUBICSPLINE, quaternion SLERP),
 * and world-space raycast picking (ray-AABB + Möller–Trumbore ray-triangle).
 */

import {
  SKIN_PALETTE_TEXELS_PER_JOINT,
  type ParsedGlbAnimation,
  type ParsedGlbNode,
  type ParsedGlbSkin,
  type ParsedSubMesh,
  type Quat,
  type Vec3,
} from './types'

export function mat4Identity(): Float32Array {
  return new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])
}

export function mat4FromTrs(t: Vec3, q: Quat, s: Vec3): Float32Array {
  const [qx, qy, qz, qw] = q
  const [sx, sy, sz] = s
  const x2 = qx + qx
  const y2 = qy + qy
  const z2 = qz + qz
  const xx = qx * x2
  const xy = qx * y2
  const xz = qx * z2
  const yy = qy * y2
  const yz = qy * z2
  const zz = qz * z2
  const wx = qw * x2
  const wy = qw * y2
  const wz = qw * z2
  return new Float32Array([
    (1 - (yy + zz)) * sx,
    (xy + wz) * sx,
    (xz - wy) * sx,
    0,
    (xy - wz) * sy,
    (1 - (xx + zz)) * sy,
    (yz + wx) * sy,
    0,
    (xz + wy) * sz,
    (yz - wx) * sz,
    (1 - (xx + yy)) * sz,
    0,
    t[0],
    t[1],
    t[2],
    1,
  ])
}

export function mat4Mul(a: Float32Array, b: Float32Array): Float32Array {
  const out = new Float32Array(16)
  for (let col = 0; col < 4; col++) {
    const c4 = col * 4
    const b0 = b[c4]
    const b1 = b[c4 + 1]
    const b2 = b[c4 + 2]
    const b3 = b[c4 + 3]
    out[c4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3
    out[c4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3
    out[c4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3
    out[c4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3
  }
  return out
}

export function mat4Invert(m: Float32Array): Float32Array | null {
  const a00 = m[0], a01 = m[1], a02 = m[2], a03 = m[3]
  const a10 = m[4], a11 = m[5], a12 = m[6], a13 = m[7]
  const a20 = m[8], a21 = m[9], a22 = m[10], a23 = m[11]
  const a30 = m[12], a31 = m[13], a32 = m[14], a33 = m[15]

  const b00 = a00 * a11 - a01 * a10
  const b01 = a00 * a12 - a02 * a10
  const b02 = a00 * a13 - a03 * a10
  const b03 = a01 * a12 - a02 * a11
  const b04 = a01 * a13 - a03 * a11
  const b05 = a02 * a13 - a03 * a12
  const b06 = a20 * a31 - a21 * a30
  const b07 = a20 * a32 - a22 * a30
  const b08 = a20 * a33 - a23 * a30
  const b09 = a21 * a32 - a22 * a31
  const b10 = a21 * a33 - a23 * a31
  const b11 = a22 * a33 - a23 * a32

  const det = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06
  if (Math.abs(det) < 1e-12) return null
  const inv = 1 / det

  return new Float32Array([
    (a11 * b11 - a12 * b10 + a13 * b09) * inv,
    (a02 * b10 - a01 * b11 - a03 * b09) * inv,
    (a31 * b05 - a32 * b04 + a33 * b03) * inv,
    (a22 * b04 - a21 * b05 - a23 * b03) * inv,
    (a12 * b08 - a10 * b11 - a13 * b07) * inv,
    (a00 * b11 - a02 * b08 + a03 * b07) * inv,
    (a32 * b02 - a30 * b05 - a33 * b01) * inv,
    (a20 * b05 - a22 * b02 + a23 * b01) * inv,
    (a10 * b10 - a11 * b08 + a13 * b06) * inv,
    (a01 * b08 - a00 * b10 - a03 * b06) * inv,
    (a30 * b04 - a31 * b02 + a33 * b00) * inv,
    (a21 * b02 - a20 * b04 - a23 * b00) * inv,
    (a11 * b07 - a10 * b09 - a12 * b06) * inv,
    (a00 * b09 - a01 * b07 + a02 * b06) * inv,
    (a31 * b01 - a30 * b03 - a32 * b00) * inv,
    (a20 * b03 - a21 * b01 + a22 * b00) * inv,
  ])
}

export function mat4Perspective(fovRad: number, aspect: number, near: number, far: number): Float32Array {
  const f = 1 / Math.tan(fovRad * 0.5)
  const nf = 1 / (near - far)
  return new Float32Array([
    f / Math.max(aspect, 0.05), 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ])
}

export function mat4Orthographic(
  halfHeight: number,
  aspect: number,
  near: number,
  far: number,
): Float32Array {
  const top = Math.max(halfHeight, 0.05)
  const right = top * Math.max(aspect, 0.05)
  const rl = 1 / (2 * right)
  const tb = 1 / (2 * top)
  const fn = 1 / (far - near)
  return new Float32Array([
    2 * rl, 0, 0, 0,
    0, 2 * tb, 0, 0,
    0, 0, -2 * fn, 0,
    0, 0, -(far + near) * fn, 1,
  ])
}

export function mat4LookAt(eye: Vec3, target: Vec3, up: Vec3): Float32Array {
  let zx = eye[0] - target[0]
  let zy = eye[1] - target[1]
  let zz = eye[2] - target[2]
  const zl = Math.hypot(zx, zy, zz) || 1
  zx /= zl; zy /= zl; zz /= zl

  let xx = up[1] * zz - up[2] * zy
  let xy = up[2] * zx - up[0] * zz
  let xz = up[0] * zy - up[1] * zx
  const xl = Math.hypot(xx, xy, xz) || 1
  xx /= xl; xy /= xl; xz /= xl

  const yx = zy * xz - zz * xy
  const yy = zz * xx - zx * xz
  const yz = zx * xy - zy * xx

  return new Float32Array([
    xx, yx, zx, 0,
    xy, yy, zy, 0,
    xz, yz, zz, 0,
    -(xx * eye[0] + xy * eye[1] + xz * eye[2]),
    -(yx * eye[0] + yy * eye[1] + yz * eye[2]),
    -(zx * eye[0] + zy * eye[1] + zz * eye[2]),
    1,
  ])
}

/** Inverse-transpose upper 3×3 matrix for correct world-space normal transforms under non-uniform scale. */
export function mat3NormalFromMat4(m: Float32Array): Float32Array {
  const a00 = m[0], a01 = m[1], a02 = m[2]
  const a10 = m[4], a11 = m[5], a12 = m[6]
  const a20 = m[8], a21 = m[9], a22 = m[10]

  const c00 = a11 * a22 - a12 * a21
  const c01 = a12 * a20 - a10 * a22
  const c02 = a10 * a21 - a11 * a20
  const det = a00 * c00 + a01 * c01 + a02 * c02
  if (Math.abs(det) < 1e-10) {
    return new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1])
  }
  const inv = 1 / det
  return new Float32Array([
    c00 * inv,
    c01 * inv,
    c02 * inv,
    (a02 * a21 - a01 * a22) * inv,
    (a00 * a22 - a02 * a20) * inv,
    (a01 * a20 - a00 * a21) * inv,
    (a01 * a12 - a02 * a11) * inv,
    (a02 * a10 - a00 * a12) * inv,
    (a00 * a11 - a01 * a10) * inv,
  ])
}

export function transformPointMat4(m: Float32Array, p: Vec3): Vec3 {
  return [
    m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
    m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
    m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
  ]
}

export function transformDirMat4(m: Float32Array, d: Vec3): Vec3 {
  return [
    m[0] * d[0] + m[4] * d[1] + m[8] * d[2],
    m[1] * d[0] + m[5] * d[1] + m[9] * d[2],
    m[2] * d[0] + m[6] * d[1] + m[10] * d[2],
  ]
}

export function computeBounds(positions: Float32Array): { min: Vec3; max: Vec3 } {
  const min: Vec3 = [Infinity, Infinity, Infinity]
  const max: Vec3 = [-Infinity, -Infinity, -Infinity]
  for (let i = 0; i < positions.length; i += 3) {
    const x = positions[i]
    const y = positions[i + 1]
    const z = positions[i + 2]
    if (x < min[0]) min[0] = x
    if (y < min[1]) min[1] = y
    if (z < min[2]) min[2] = z
    if (x > max[0]) max[0] = x
    if (y > max[1]) max[1] = y
    if (z > max[2]) max[2] = z
  }
  if (!Number.isFinite(min[0])) {
    return { min: [-0.5, -0.5, -0.5], max: [0.5, 0.5, 0.5] }
  }
  return { min, max }
}

export function computeSmoothNormals(positions: Float32Array, indices: Uint32Array): Float32Array {
  const normals = new Float32Array(positions.length)
  for (let i = 0; i + 2 < indices.length; i += 3) {
    const a = indices[i] * 3
    const b = indices[i + 1] * 3
    const c = indices[i + 2] * 3
    const abx = positions[b] - positions[a]
    const aby = positions[b + 1] - positions[a + 1]
    const abz = positions[b + 2] - positions[a + 2]
    const acx = positions[c] - positions[a]
    const acy = positions[c + 1] - positions[a + 1]
    const acz = positions[c + 2] - positions[a + 2]
    const nx = aby * acz - abz * acy
    const ny = abz * acx - abx * acz
    const nz = abx * acy - aby * acx
    normals[a] += nx; normals[a + 1] += ny; normals[a + 2] += nz
    normals[b] += nx; normals[b + 1] += ny; normals[b + 2] += nz
    normals[c] += nx; normals[c + 1] += ny; normals[c + 2] += nz
  }
  for (let i = 0; i < normals.length; i += 3) {
    const len = Math.hypot(normals[i], normals[i + 1], normals[i + 2])
    if (len > 1e-6) {
      normals[i] /= len; normals[i + 1] /= len; normals[i + 2] /= len
    } else {
      normals[i] = 0; normals[i + 1] = 1; normals[i + 2] = 0
    }
  }
  return normals
}

/**
 * Computes Lengyel / MikkTSpace-compatible orthogonalized per-vertex tangents `(tx, ty, tz, w)`
 * with handedness `w ∈ {-1, +1}` for tangent-space normal mapping and anisotropic GGX.
 */
export function computeVertexTangents(
  positions: Float32Array,
  normals: Float32Array,
  uvs: Float32Array,
  indices: Uint32Array,
): Float32Array {
  const vCount = Math.floor(positions.length / 3)
  const tan1 = new Float32Array(vCount * 3)
  const tan2 = new Float32Array(vCount * 3)

  for (let i = 0; i + 2 < indices.length; i += 3) {
    const i0 = indices[i]
    const i1 = indices[i + 1]
    const i2 = indices[i + 2]
    const p0 = i0 * 3, p1 = i1 * 3, p2 = i2 * 3
    const u0 = i0 * 2, u1 = i1 * 2, u2 = i2 * 2

    const x1 = positions[p1] - positions[p0]
    const y1 = positions[p1 + 1] - positions[p0 + 1]
    const z1 = positions[p1 + 2] - positions[p0 + 2]
    const x2 = positions[p2] - positions[p0]
    const y2 = positions[p2 + 1] - positions[p0 + 1]
    const z2 = positions[p2 + 2] - positions[p0 + 2]

    const s1 = uvs[u1] - uvs[u0]
    const t1 = uvs[u1 + 1] - uvs[u0 + 1]
    const s2 = uvs[u2] - uvs[u0]
    const t2 = uvs[u2 + 1] - uvs[u0 + 1]

    const det = s1 * t2 - s2 * t1
    if (Math.abs(det) < 1e-8) continue
    const r = 1 / det

    const sx = (t2 * x1 - t1 * x2) * r
    const sy = (t2 * y1 - t1 * y2) * r
    const sz = (t2 * z1 - t1 * z2) * r
    const tx = (s1 * x2 - s2 * x1) * r
    const ty = (s1 * y2 - s2 * y1) * r
    const tz = (s1 * z2 - s2 * z1) * r

    tan1[p0] += sx; tan1[p0 + 1] += sy; tan1[p0 + 2] += sz
    tan1[p1] += sx; tan1[p1 + 1] += sy; tan1[p1 + 2] += sz
    tan1[p2] += sx; tan1[p2 + 1] += sy; tan1[p2 + 2] += sz

    tan2[p0] += tx; tan2[p0 + 1] += ty; tan2[p0 + 2] += tz
    tan2[p1] += tx; tan2[p1 + 1] += ty; tan2[p1 + 2] += tz
    tan2[p2] += tx; tan2[p2 + 1] += ty; tan2[p2 + 2] += tz
  }

  const out = new Float32Array(vCount * 4)
  for (let v = 0; v < vCount; v++) {
    const p = v * 3
    const o = v * 4
    const nx = normals[p], ny = normals[p + 1], nz = normals[p + 2]
    let tx = tan1[p], ty = tan1[p + 1], tz = tan1[p + 2]

    // Gram-Schmidt orthogonalize T against N
    const ndt = nx * tx + ny * ty + nz * tz
    tx -= nx * ndt
    ty -= ny * ndt
    tz -= nz * ndt
    const tLen = Math.hypot(tx, ty, tz)

    if (tLen > 1e-6) {
      tx /= tLen; ty /= tLen; tz /= tLen
      // Cross(N, T) · tan2 determines handedness
      const cx = ny * tz - nz * ty
      const cy = nz * tx - nx * tz
      const cz = nx * ty - ny * tx
      const w = cx * tan2[p] + cy * tan2[p + 1] + cz * tan2[p + 2] < 0 ? -1 : 1
      out[o] = tx; out[o + 1] = ty; out[o + 2] = tz; out[o + 3] = w
    } else {
      // Deterministic orthonormal tangent fallback for meshes without UVs
      const ax = Math.abs(ny) < 0.99 ? 0 : 1
      const ay = Math.abs(ny) < 0.99 ? 1 : 0
      const az = 0
      let fx = ay * nz - az * ny
      let fy = az * nx - ax * nz
      let fz = ax * ny - ay * nx
      const fl = Math.hypot(fx, fy, fz) || 1
      fx /= fl; fy /= fl; fz /= fl
      out[o] = fx; out[o + 1] = fy; out[o + 2] = fz; out[o + 3] = 1
    }
  }
  return out
}

function quatNormalize(x: number, y: number, z: number, w: number): Quat {
  const len = Math.hypot(x, y, z, w)
  return len > 1e-6 ? [x / len, y / len, z / len, w / len] : [0, 0, 0, 1]
}

export function quatSlerp(a: Quat, b: Quat, t: number): Quat {
  let bx = b[0], by = b[1], bz = b[2], bw = b[3]
  let dot = a[0] * bx + a[1] * by + a[2] * bz + a[3] * bw
  if (dot < 0) {
    dot = -dot
    bx = -bx; by = -by; bz = -bz; bw = -bw
  }
  if (dot > 0.9995) {
    return quatNormalize(
      a[0] + (bx - a[0]) * t,
      a[1] + (by - a[1]) * t,
      a[2] + (bz - a[2]) * t,
      a[3] + (bw - a[3]) * t,
    )
  }
  const theta = Math.acos(Math.min(1, Math.max(-1, dot)))
  const sinTheta = Math.sin(theta)
  const w0 = Math.sin((1 - t) * theta) / sinTheta
  const w1 = Math.sin(t * theta) / sinTheta
  return quatNormalize(
    a[0] * w0 + bx * w1,
    a[1] * w0 + by * w1,
    a[2] * w0 + bz * w1,
    a[3] * w0 + bw * w1,
  )
}

function findKeyframeSpan(times: Float32Array, t: number): { i0: number; i1: number; alpha: number; dt: number } {
  const n = times.length
  if (n <= 1 || t <= times[0]) return { i0: 0, i1: 0, alpha: 0, dt: 0 }
  if (t >= times[n - 1]) return { i0: n - 1, i1: n - 1, alpha: 0, dt: 0 }
  let lo = 0
  let hi = n - 1
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1
    if (times[mid] <= t) lo = mid
    else hi = mid
  }
  const dt = times[hi] - times[lo]
  const alpha = dt > 1e-6 ? Math.max(0, Math.min(1, (t - times[lo]) / dt)) : 0
  return { i0: lo, i1: hi, alpha, dt }
}

/**
 * Exact glTF 2.0 cubic Hermite spline evaluation:
 * `p(s) = (2s³ - 3s² + 1) v0 + (s³ - 2s² + s) dt·b0 + (-2s³ + 3s²) v1 + (s³ - s²) dt·a1`
 */
function sampleChannelComponents(
  values: Float32Array,
  interpolation: 'LINEAR' | 'STEP' | 'CUBICSPLINE',
  stride: number,
  i0: number,
  i1: number,
  s: number,
  dt: number,
  isQuat: boolean,
): number[] {
  const out = new Array<number>(stride)
  if (interpolation === 'CUBICSPLINE') {
    const block = stride * 3
    const b0Base = i0 * block
    const b1Base = i1 * block
    const s2 = s * s
    const s3 = s2 * s
    const h00 = 2 * s3 - 3 * s2 + 1
    const h10 = s3 - 2 * s2 + s
    const h01 = -2 * s3 + 3 * s2
    const h11 = s3 - s2
    for (let k = 0; k < stride; k++) {
      const v0 = values[b0Base + stride + k] ?? 0
      const outTan0 = values[b0Base + 2 * stride + k] ?? 0
      const inTan1 = values[b1Base + k] ?? 0
      const v1 = values[b1Base + stride + k] ?? 0
      out[k] = h00 * v0 + h10 * dt * outTan0 + h01 * v1 + h11 * dt * inTan1
    }
    return out
  }

  const o0 = i0 * stride
  if (interpolation === 'STEP' || i0 === i1) {
    for (let k = 0; k < stride; k++) out[k] = values[o0 + k] ?? 0
    return out
  }

  const o1 = i1 * stride
  if (isQuat && stride === 4) {
    return quatSlerp(
      [values[o0] ?? 0, values[o0 + 1] ?? 0, values[o0 + 2] ?? 0, values[o0 + 3] ?? 1],
      [values[o1] ?? 0, values[o1 + 1] ?? 0, values[o1 + 2] ?? 0, values[o1 + 3] ?? 1],
      s,
    )
  }

  for (let k = 0; k < stride; k++) {
    const a = values[o0 + k] ?? 0
    const b = values[o1 + k] ?? a
    out[k] = a + (b - a) * s
  }
  return out
}

export function computeWorldMatrices(
  nodes: ParsedGlbNode[],
  rootNodes: number[],
  anim: ParsedGlbAnimation | null,
  timeSec: number,
): Float32Array[] {
  const nCount = nodes.length
  if (nCount === 0) return []

  const curT: Vec3[] = nodes.map((n) => [n.baseT[0], n.baseT[1], n.baseT[2]])
  const curR: Quat[] = nodes.map((n) => [n.baseR[0], n.baseR[1], n.baseR[2], n.baseR[3]])
  const curS: Vec3[] = nodes.map((n) => [n.baseS[0], n.baseS[1], n.baseS[2]])
  const animatedNode = new Uint8Array(nCount)

  if (anim && anim.duration > 0) {
    const t = ((timeSec % anim.duration) + anim.duration) % anim.duration
    for (const ch of anim.channels) {
      if (ch.nodeIndex < 0 || ch.nodeIndex >= nCount || ch.times.length === 0) continue
      if (ch.path === 'weights') continue
      const { i0, i1, alpha, dt } = findKeyframeSpan(ch.times, t)
      animatedNode[ch.nodeIndex] = 1
      if (ch.path === 'rotation') {
        const sampled = sampleChannelComponents(ch.values, ch.interpolation, 4, i0, i1, alpha, dt, true)
        curR[ch.nodeIndex] = quatNormalize(sampled[0], sampled[1], sampled[2], sampled[3])
      } else if (ch.path === 'translation') {
        const sampled = sampleChannelComponents(ch.values, ch.interpolation, 3, i0, i1, alpha, dt, false)
        curT[ch.nodeIndex] = [sampled[0], sampled[1], sampled[2]]
      } else {
        const sampled = sampleChannelComponents(ch.values, ch.interpolation, 3, i0, i1, alpha, dt, false)
        curS[ch.nodeIndex] = [sampled[0], sampled[1], sampled[2]]
      }
    }
  }

  const world: Float32Array[] = Array.from({ length: nCount }, () => mat4Identity())
  const visited = new Uint8Array(nCount)
  const visit = (idx: number, parentMat: Float32Array) => {
    if (idx < 0 || idx >= nCount || visited[idx]) return
    visited[idx] = 1
    const node = nodes[idx]
    const local =
      node.baseMatrix && !animatedNode[idx]
        ? node.baseMatrix
        : mat4FromTrs(curT[idx], curR[idx], curS[idx])
    const w = mat4Mul(parentMat, local)
    world[idx] = w
    for (const child of node.children) visit(child, w)
  }

  const hasParent = new Uint8Array(nCount)
  for (let i = 0; i < nCount; i++) {
    for (const child of nodes[i].children) {
      if (child >= 0 && child < nCount) hasParent[child] = 1
    }
  }

  const identity = mat4Identity()
  const roots = rootNodes.length > 0 ? rootNodes : nodes.map((_, i) => i)
  for (const r of roots) visit(r, identity)
  // Traverse out-of-scene top-level skeleton/joint roots before their children
  for (let i = 0; i < nCount; i++) {
    if (!visited[i] && !hasParent[i]) visit(i, identity)
  }
  for (let i = 0; i < nCount; i++) {
    if (!visited[i]) visit(i, identity)
  }
  return world
}

/** Evaluates glTF 2.0 `weights` animation channels into per-node morph weight vectors. */
export function evaluateNodeMorphWeights(
  nodes: readonly ParsedGlbNode[],
  anim: ParsedGlbAnimation | null,
  timeSec: number,
): Map<number, Float32Array> {
  const out = new Map<number, Float32Array>()
  if (!anim || anim.duration <= 0) return out
  const t = ((timeSec % anim.duration) + anim.duration) % anim.duration
  for (const ch of anim.channels) {
    if (ch.path !== 'weights' || ch.nodeIndex < 0 || ch.nodeIndex >= nodes.length || ch.times.length === 0) {
      continue
    }
    const keyCount = ch.times.length
    const divisor = ch.interpolation === 'CUBICSPLINE' ? keyCount * 3 : keyCount
    const stride = Math.max(1, Math.floor(ch.values.length / Math.max(1, divisor)))
    const { i0, i1, alpha, dt } = findKeyframeSpan(ch.times, t)
    const sampled = sampleChannelComponents(ch.values, ch.interpolation, stride, i0, i1, alpha, dt, false)
    out.set(ch.nodeIndex, new Float32Array(sampled))
  }
  return out
}

/** Extracts an orthonormal rotation quaternion `[x, y, z, w]` from the upper 3×3 of a column-major mat4. */
function mat4Upper3ToQuat(m: Float32Array): Quat {
  // Normalize column basis vectors to strip uniform/non-uniform scale
  const c0l = Math.hypot(m[0], m[1], m[2]) || 1
  const c1l = Math.hypot(m[4], m[5], m[6]) || 1
  const c2l = Math.hypot(m[8], m[9], m[10]) || 1
  const m00 = m[0] / c0l, m10 = m[1] / c0l, m20 = m[2] / c0l
  const m01 = m[4] / c1l, m11 = m[5] / c1l, m21 = m[6] / c1l
  const m02 = m[8] / c2l, m12 = m[9] / c2l, m22 = m[10] / c2l

  const trace = m00 + m11 + m22
  let x = 0, y = 0, z = 0, w = 1
  if (trace > 0) {
    const s = Math.sqrt(trace + 1.0) * 2
    w = 0.25 * s
    x = (m21 - m12) / s
    y = (m02 - m20) / s
    z = (m10 - m01) / s
  } else if (m00 > m11 && m00 > m22) {
    const s = Math.sqrt(Math.max(1e-8, 1.0 + m00 - m11 - m22)) * 2
    w = (m21 - m12) / s
    x = 0.25 * s
    y = (m01 + m10) / s
    z = (m02 + m20) / s
  } else if (m11 > m22) {
    const s = Math.sqrt(Math.max(1e-8, 1.0 + m11 - m00 - m22)) * 2
    w = (m02 - m20) / s
    x = (m01 + m10) / s
    y = 0.25 * s
    z = (m12 + m21) / s
  } else {
    const s = Math.sqrt(Math.max(1e-8, 1.0 + m22 - m00 - m11)) * 2
    w = (m10 - m01) / s
    x = (m02 + m20) / s
    y = (m12 + m21) / s
    z = 0.25 * s
  }
  return quatNormalize(x, y, z, w)
}

/**
 * Packs per-joint LBS mat4 (texels 0..3) AND unit Dual-Quaternion (texels 4..5) into a flat
 * `RGBA32F` texture buffer (`width = 6, height = skin.joints.length`) for zero-uniform-limit GPU skinning.
 */
export function computeSkinPaletteData(
  skin: ParsedGlbSkin,
  worldMats: readonly Float32Array[],
  outBuf?: Float32Array,
): Float32Array {
  const jCount = Math.max(1, skin.joints.length)
  const strideFloats = SKIN_PALETTE_TEXELS_PER_JOINT * 4
  const data = outBuf && outBuf.length === jCount * strideFloats
    ? outBuf
    : new Float32Array(jCount * strideFloats)

  for (let j = 0; j < skin.joints.length; j++) {
    const nodeIdx = skin.joints[j]
    const jointWorld = nodeIdx >= 0 && nodeIdx < worldMats.length ? worldMats[nodeIdx] : mat4Identity()
    const ibm = skin.inverseBindMatrices[j] ?? mat4Identity()
    const skinMat = mat4Mul(jointWorld, ibm)
    const off = j * strideFloats

    // Texels 0..3: column-major LBS mat4
    for (let k = 0; k < 16; k++) data[off + k] = skinMat[k]

    // Texel 4: qReal = (x, y, z, w); Texel 5: qDual = 0.5 * (t * qReal)
    const qr = mat4Upper3ToQuat(skinMat)
    const tx = skinMat[12]
    const ty = skinMat[13]
    const tz = skinMat[14]
    const qdx = 0.5 * (tx * qr[3] + ty * qr[2] - tz * qr[1])
    const qdy = 0.5 * (-tx * qr[2] + ty * qr[3] + tz * qr[0])
    const qdz = 0.5 * (tx * qr[1] - ty * qr[0] + tz * qr[3])
    const qdw = -0.5 * (tx * qr[0] + ty * qr[1] + tz * qr[2])

    data[off + 16] = qr[0]
    data[off + 17] = qr[1]
    data[off + 18] = qr[2]
    data[off + 19] = qr[3]
    data[off + 20] = qdx
    data[off + 21] = qdy
    data[off + 22] = qdz
    data[off + 23] = qdw
  }
  return data
}

function rayIntersectsAabb(
  orig: Vec3,
  dir: Vec3,
  min: Vec3,
  max: Vec3,
  bestT: number,
): boolean {
  let tMin = 0
  let tMax = bestT
  for (let axis = 0; axis < 3; axis++) {
    const d = dir[axis]
    if (Math.abs(d) < 1e-8) {
      if (orig[axis] < min[axis] || orig[axis] > max[axis]) return false
    } else {
      const invD = 1 / d
      let t0 = (min[axis] - orig[axis]) * invD
      let t1 = (max[axis] - orig[axis]) * invD
      if (t0 > t1) {
        const tmp = t0
        t0 = t1
        t1 = tmp
      }
      if (t0 > tMin) tMin = t0
      if (t1 < tMax) tMax = t1
      if (tMax < tMin) return false
    }
  }
  return true
}

/**
 * Exact Möller–Trumbore raycast across all visible submeshes (respecting animated world matrices).
 * Returns the nearest hit submesh index or `null`.
 */
export function pickSubMeshByRay(
  subMeshes: readonly ParsedSubMesh[],
  worldMats: readonly Float32Array[],
  modelBaseMat: Float32Array,
  invViewProj: Float32Array,
  ndcX: number,
  ndcY: number,
  hiddenMeshes: ReadonlySet<number>,
): number | null {
  const unproject = (x: number, y: number, z: number): Vec3 => {
    const w = invViewProj[3] * x + invViewProj[7] * y + invViewProj[11] * z + invViewProj[15]
    const invW = Math.abs(w) > 1e-9 ? 1 / w : 1
    return [
      (invViewProj[0] * x + invViewProj[4] * y + invViewProj[8] * z + invViewProj[12]) * invW,
      (invViewProj[1] * x + invViewProj[5] * y + invViewProj[9] * z + invViewProj[13]) * invW,
      (invViewProj[2] * x + invViewProj[6] * y + invViewProj[10] * z + invViewProj[14]) * invW,
    ]
  }

  const pNear = unproject(ndcX, ndcY, -1)
  const pFar = unproject(ndcX, ndcY, 1)
  let rdx = pFar[0] - pNear[0]
  let rdy = pFar[1] - pNear[1]
  let rdz = pFar[2] - pNear[2]
  const rLen = Math.hypot(rdx, rdy, rdz) || 1
  rdx /= rLen; rdy /= rLen; rdz /= rLen
  const worldRayDir: Vec3 = [rdx, rdy, rdz]

  let bestWorldDist = Infinity
  let bestIdx: number | null = null

  for (let mIdx = 0; mIdx < subMeshes.length; mIdx++) {
    if (hiddenMeshes.has(mIdx)) continue
    const sm = subMeshes[mIdx]
    const nodeMat =
      sm.skinIndex < 0 && sm.nodeIndex >= 0 && sm.nodeIndex < worldMats.length
        ? worldMats[sm.nodeIndex]
        : null
    const meshWorld = nodeMat ? mat4Mul(modelBaseMat, nodeMat) : modelBaseMat
    const invMeshWorld = mat4Invert(meshWorld)
    if (!invMeshWorld) continue

    const localOrig = transformPointMat4(invMeshWorld, pNear)
    const localDirRaw = transformDirMat4(invMeshWorld, worldRayDir)
    const lLen = Math.hypot(localDirRaw[0], localDirRaw[1], localDirRaw[2])
    if (lLen < 1e-8) continue
    const localDir: Vec3 = [localDirRaw[0] / lLen, localDirRaw[1] / lLen, localDirRaw[2] / lLen]

    if (!rayIntersectsAabb(localOrig, localDir, sm.boundsMin, sm.boundsMax, Infinity)) continue

    const pos = sm.positions
    const idx = sm.indices
    for (let i = 0; i + 2 < idx.length; i += 3) {
      const a = idx[i] * 3
      const b = idx[i + 1] * 3
      const c = idx[i + 2] * 3

      const e1x = pos[b] - pos[a], e1y = pos[b + 1] - pos[a + 1], e1z = pos[b + 2] - pos[a + 2]
      const e2x = pos[c] - pos[a], e2y = pos[c + 1] - pos[a + 1], e2z = pos[c + 2] - pos[a + 2]

      const hx = localDir[1] * e2z - localDir[2] * e2y
      const hy = localDir[2] * e2x - localDir[0] * e2z
      const hz = localDir[0] * e2y - localDir[1] * e2x

      const det = e1x * hx + e1y * hy + e1z * hz
      if (Math.abs(det) < 1e-8) continue
      const invDet = 1 / det

      const sx = localOrig[0] - pos[a]
      const sy = localOrig[1] - pos[a + 1]
      const sz = localOrig[2] - pos[a + 2]
      const u = invDet * (sx * hx + sy * hy + sz * hz)
      if (u < 0 || u > 1) continue

      const qx = sy * e1z - sz * e1y
      const qy = sz * e1x - sx * e1z
      const qz = sx * e1y - sy * e1x
      const v = invDet * (localDir[0] * qx + localDir[1] * qy + localDir[2] * qz)
      if (v < 0 || u + v > 1) continue

      const tLocal = invDet * (e2x * qx + e2y * qy + e2z * qz)
      if (tLocal <= 1e-5) continue

      const hitLocal: Vec3 = [
        localOrig[0] + localDir[0] * tLocal,
        localOrig[1] + localDir[1] * tLocal,
        localOrig[2] + localDir[2] * tLocal,
      ]
      const hitWorld = transformPointMat4(meshWorld, hitLocal)
      const worldDist = Math.hypot(
        hitWorld[0] - pNear[0],
        hitWorld[1] - pNear[1],
        hitWorld[2] - pNear[2],
      )
      if (worldDist < bestWorldDist) {
        bestWorldDist = worldDist
        bestIdx = mIdx
      }
    }
  }

  return bestIdx
}
