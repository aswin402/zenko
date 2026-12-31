/**
 * Zero-dependency 3D asset parsers for `.glb`, `.gltf` (JSON), `.obj`, `.stl` (binary & ASCII),
 * and `.3mf` (OPC ZIP via native `DecompressionStream('deflate-raw')` + `DOMParser`).
 * Uses deterministic byte & ASCII token scanning with zero regex and full glTF 2.0 `KHR_materials_*` support.
 */

import {
  computeBounds,
  computeSmoothNormals,
  computeVertexTangents,
  computeWorldMatrices,
  transformPointMat4,
} from './math'
import {
  createDefaultSubMeshMaterial,
  MAX_MORPH_TARGETS,
  type AlphaModeInt,
  type ParsedGlbAnimChannel,
  type ParsedGlbAnimation,
  type ParsedGlbNode,
  type ParsedGlbSkin,
  type ParsedGlbTexture,
  type ParsedModel3D,
  type ParsedMorphTarget,
  type ParsedSubMesh,
  type Quat,
  type Vec3,
} from './types'

const GLB_MAGIC = 0x46546c67 // 'glTF'
const GLB_CHUNK_JSON = 0x4e4f534a // 'JSON'
const GLB_CHUNK_BIN = 0x004e4942 // 'BIN\0'

const COMPONENT_BYTE_SIZES: Readonly<Record<number, number>> = {
  5120: 1, // BYTE
  5121: 1, // UNSIGNED_BYTE
  5122: 2, // SHORT
  5123: 2, // UNSIGNED_SHORT
  5125: 4, // UNSIGNED_INT
  5126: 4, // FLOAT
}

const ACCESSOR_TYPE_COUNTS: Readonly<Record<string, number>> = {
  SCALAR: 1,
  VEC2: 2,
  VEC3: 3,
  VEC4: 4,
  MAT2: 4,
  MAT3: 9,
  MAT4: 16,
}

const ALPHA_MODE_MAP: Readonly<Record<string, AlphaModeInt>> = {
  OPAQUE: 0,
  MASK: 1,
  BLEND: 2,
}

function isAsciiWs(code: number): boolean {
  return code === 32 || code === 9 || code === 13 || code === 10
}

/** Deterministic zero-regex ASCII whitespace tokenizer. */
function splitAsciiTokens(line: string): string[] {
  const tokens: string[] = []
  const n = line.length
  let i = 0
  while (i < n) {
    while (i < n && isAsciiWs(line.charCodeAt(i))) i++
    if (i >= n) break
    const start = i
    while (i < n && !isAsciiWs(line.charCodeAt(i))) i++
    tokens.push(line.slice(start, i))
  }
  return tokens
}

function srgbToLinearScalar(c: number): number {
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
}

function parseHexColorLinear(hex: string): Vec3 {
  let clean = hex.trim()
  if (clean.startsWith('#')) clean = clean.slice(1)
  if (clean.length < 6) return [0.84, 0.84, 0.86]
  const r = Number.parseInt(clean.slice(0, 2), 16)
  const g = Number.parseInt(clean.slice(2, 4), 16)
  const b = Number.parseInt(clean.slice(4, 6), 16)
  if (!Number.isFinite(r) || !Number.isFinite(g) || !Number.isFinite(b)) {
    return [0.84, 0.84, 0.86]
  }
  return [srgbToLinearScalar(r / 255), srgbToLinearScalar(g / 255), srgbToLinearScalar(b / 255)]
}

function finalizeModelStats(
  subMeshes: ParsedSubMesh[],
  textures: ParsedGlbTexture[],
  nodes: ParsedGlbNode[],
  rootNodes: number[],
  animations: ParsedGlbAnimation[],
  formatLabel: string,
  skins: ParsedGlbSkin[] = [],
): ParsedModel3D {
  const worldMats = computeWorldMatrices(nodes, rootNodes, null, 0)
  const min: Vec3 = [Infinity, Infinity, Infinity]
  const max: Vec3 = [-Infinity, -Infinity, -Infinity]
  let triCount = 0
  let vertCount = 0
  const morphNameSet = new Set<string>()
  const morphTargetNames: string[] = []

  for (const sm of subMeshes) {
    triCount += Math.floor(sm.indices.length / 3)
    vertCount += Math.floor(sm.positions.length / 3)
    for (const mt of sm.morphTargets) {
      if (!morphNameSet.has(mt.name)) {
        morphNameSet.add(mt.name)
        morphTargetNames.push(mt.name)
      }
    }
    const wm =
      sm.skinIndex < 0 && sm.nodeIndex >= 0 && sm.nodeIndex < worldMats.length
        ? worldMats[sm.nodeIndex]
        : null
    // Transform all 8 corners of the local AABB to compute accurate world bounds quickly
    const xs = [sm.boundsMin[0], sm.boundsMax[0]]
    const ys = [sm.boundsMin[1], sm.boundsMax[1]]
    const zs = [sm.boundsMin[2], sm.boundsMax[2]]
    for (const x of xs) {
      for (const y of ys) {
        for (const z of zs) {
          const p: Vec3 = wm ? transformPointMat4(wm, [x, y, z]) : [x, y, z]
          if (p[0] < min[0]) min[0] = p[0]
          if (p[1] < min[1]) min[1] = p[1]
          if (p[2] < min[2]) min[2] = p[2]
          if (p[0] > max[0]) max[0] = p[0]
          if (p[1] > max[1]) max[1] = p[1]
          if (p[2] > max[2]) max[2] = p[2]
        }
      }
    }
  }

  if (!Number.isFinite(min[0])) {
    min[0] = -0.5; min[1] = -0.5; min[2] = -0.5
    max[0] = 0.5; max[1] = 0.5; max[2] = 0.5
  }

  const uniqueJoints = new Set<number>()
  for (const skin of skins) {
    for (const j of skin.joints) uniqueJoints.add(j)
  }

  return {
    subMeshes,
    textures,
    nodes,
    rootNodes,
    skins,
    animations,
    triCount,
    vertCount,
    totalBoneCount: uniqueJoints.size,
    morphTargetNames,
    boundsMin: min,
    boundsMax: max,
    dimensions: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
    formatLabel,
  }
}

function decodeBase64Uri(uri: string): Uint8Array | null {
  const comma = uri.indexOf(',')
  if (comma < 0) return null
  const header = uri.slice(0, comma)
  const payload = uri.slice(comma + 1)
  if (!header.includes(';base64')) {
    return new TextEncoder().encode(decodeURIComponent(payload))
  }
  const binary = atob(payload)
  const out = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i)
  return out
}

function resolveRelativeUrl(uri: string, baseUrl?: string): string | null {
  if (!baseUrl) return null
  try {
    // Support both regular URLs and `/api/zcraft/file?path=...` query-encoded paths
    const parsedBase = new URL(baseUrl, window.location.origin)
    const pathParam = parsedBase.searchParams.get('path')
    if (pathParam && !uri.startsWith('http://') && !uri.startsWith('https://')) {
      const slash = pathParam.lastIndexOf('/')
      const dir = slash >= 0 ? pathParam.slice(0, slash + 1) : ''
      const nextUrl = new URL(parsedBase.toString())
      nextUrl.searchParams.set('path', `${dir}${uri}`)
      return nextUrl.toString()
    }
    return new URL(uri, parsedBase).toString()
  } catch {
    return null
  }
}

async function resolveGltfResourceBytes(uri: string, baseUrl?: string): Promise<Uint8Array | null> {
  if (uri.startsWith('data:')) return decodeBase64Uri(uri)
  const url = resolveRelativeUrl(uri, baseUrl)
  if (!url) return null
  try {
    const res = await fetch(url)
    if (!res.ok) return null
    return new Uint8Array(await res.arrayBuffer())
  } catch {
    return null
  }
}

function readComponentScalar(dv: DataView, off: number, compType: number, normalized: boolean): number {
  switch (compType) {
    case 5126: return dv.getFloat32(off, true)
    case 5121: return normalized ? dv.getUint8(off) / 255 : dv.getUint8(off)
    case 5123: return normalized ? dv.getUint16(off, true) / 65535 : dv.getUint16(off, true)
    case 5120: return normalized ? Math.max(-1, dv.getInt8(off) / 127) : dv.getInt8(off)
    case 5122: return normalized ? Math.max(-1, dv.getInt16(off, true) / 32767) : dv.getInt16(off, true)
    case 5125: return dv.getUint32(off, true)
    default: return 0
  }
}

function readGltfAccessorFloat(
  accessors: Record<string, unknown>[],
  bufferViews: Record<string, number>[],
  buffers: Uint8Array[],
  idx: number,
): Float32Array | null {
  const acc = accessors[idx]
  if (!acc) return null

  const compType = Number(acc.componentType ?? 5126)
  const compSize = COMPONENT_BYTE_SIZES[compType] ?? 4
  const count = Number(acc.count ?? 0)
  const numComps = ACCESSOR_TYPE_COUNTS[String(acc.type ?? 'SCALAR')] ?? 1
  const normalized = Boolean(acc.normalized)
  if (count <= 0) return null

  const out = new Float32Array(count * numComps)
  const hasBaseView = typeof acc.bufferView === 'number'
  if (hasBaseView) {
    const bv = bufferViews[acc.bufferView as number]
    const binChunk = bv ? buffers[typeof bv.buffer === 'number' ? bv.buffer : 0] : null
    if (!bv || !binChunk) return null
    const baseOffset = (bv.byteOffset ?? 0) + Number(acc.byteOffset ?? 0)
    const stride = bv.byteStride && bv.byteStride > 0 ? bv.byteStride : compSize * numComps
    const dv = new DataView(binChunk.buffer, binChunk.byteOffset, binChunk.byteLength)
    for (let i = 0; i < count; i++) {
      const elemStart = baseOffset + i * stride
      for (let c = 0; c < numComps; c++) {
        const off = elemStart + c * compSize
        if (off + compSize > dv.byteLength) break
        out[i * numComps + c] = readComponentScalar(dv, off, compType, normalized)
      }
    }
  }

  // glTF 2.0 sparse accessor support (common for morph target deltas)
  const sparse = acc.sparse as
    | {
        count?: number
        indices?: { bufferView?: number; byteOffset?: number; componentType?: number }
        values?: { bufferView?: number; byteOffset?: number }
      }
    | undefined
  if (sparse && typeof sparse.count === 'number' && sparse.count > 0 && sparse.indices && sparse.values) {
    const idxBv =
      typeof sparse.indices.bufferView === 'number' ? bufferViews[sparse.indices.bufferView] : undefined
    const valBv =
      typeof sparse.values.bufferView === 'number' ? bufferViews[sparse.values.bufferView] : undefined
    const idxBuf = idxBv ? buffers[typeof idxBv.buffer === 'number' ? idxBv.buffer : 0] : undefined
    const valBuf = valBv ? buffers[typeof valBv.buffer === 'number' ? valBv.buffer : 0] : undefined
    if (idxBv && valBv && idxBuf && valBuf) {
      const idxCompType = Number(sparse.indices.componentType ?? 5123)
      const idxCompSize = COMPONENT_BYTE_SIZES[idxCompType] ?? 2
      const idxOffBase = (idxBv.byteOffset ?? 0) + Number(sparse.indices.byteOffset ?? 0)
      const valOffBase = (valBv.byteOffset ?? 0) + Number(sparse.values.byteOffset ?? 0)
      const idxDv = new DataView(idxBuf.buffer, idxBuf.byteOffset, idxBuf.byteLength)
      const valDv = new DataView(valBuf.buffer, valBuf.byteOffset, valBuf.byteLength)
      for (let s = 0; s < sparse.count; s++) {
        const io = idxOffBase + s * idxCompSize
        if (io + idxCompSize > idxDv.byteLength) break
        const targetIndex =
          idxCompType === 5125
            ? idxDv.getUint32(io, true)
            : idxCompType === 5123
              ? idxDv.getUint16(io, true)
              : idxDv.getUint8(io)
        if (targetIndex >= count) continue
        const vo = valOffBase + s * compSize * numComps
        for (let c = 0; c < numComps; c++) {
          const co = vo + c * compSize
          if (co + compSize > valDv.byteLength) break
          out[targetIndex * numComps + c] = readComponentScalar(valDv, co, compType, normalized)
        }
      }
    }
  } else if (!hasBaseView) {
    return null
  }
  return out
}

function readGltfAccessorJoints(
  accessors: Record<string, unknown>[],
  bufferViews: Record<string, number>[],
  buffers: Uint8Array[],
  idx: number,
): Uint16Array | null {
  const acc = accessors[idx]
  if (!acc || typeof acc.bufferView !== 'number') return null
  const bv = bufferViews[acc.bufferView]
  if (!bv) return null
  const binChunk = buffers[typeof bv.buffer === 'number' ? bv.buffer : 0]
  if (!binChunk) return null

  const compType = Number(acc.componentType ?? 5121)
  const compSize = COMPONENT_BYTE_SIZES[compType] ?? 1
  const count = Number(acc.count ?? 0)
  const numComps = ACCESSOR_TYPE_COUNTS[String(acc.type ?? 'VEC4')] ?? 4
  const baseOffset = (bv.byteOffset ?? 0) + Number(acc.byteOffset ?? 0)
  const stride = bv.byteStride && bv.byteStride > 0 ? bv.byteStride : compSize * numComps
  const dv = new DataView(binChunk.buffer, binChunk.byteOffset, binChunk.byteLength)
  const out = new Uint16Array(count * 4)
  for (let i = 0; i < count; i++) {
    const elemStart = baseOffset + i * stride
    for (let c = 0; c < Math.min(4, numComps); c++) {
      const off = elemStart + c * compSize
      if (off + compSize > dv.byteLength) break
      out[i * 4 + c] =
        compType === 5123
          ? dv.getUint16(off, true)
          : compType === 5125
            ? dv.getUint32(off, true) & 0xffff
            : dv.getUint8(off)
    }
  }
  return out
}

function readGltfAccessorIndices(
  accessors: Record<string, unknown>[],
  bufferViews: Record<string, number>[],
  buffers: Uint8Array[],
  idx: number,
): Uint32Array | null {
  const acc = accessors[idx]
  if (!acc || typeof acc.bufferView !== 'number') return null
  const bv = bufferViews[acc.bufferView]
  if (!bv) return null
  const bufIdx = typeof bv.buffer === 'number' ? bv.buffer : 0
  const binChunk = buffers[bufIdx]
  if (!binChunk) return null

  const compType = Number(acc.componentType ?? 5123)
  const compSize = COMPONENT_BYTE_SIZES[compType] ?? 2
  const count = Number(acc.count ?? 0)
  const baseOffset = (bv.byteOffset ?? 0) + Number(acc.byteOffset ?? 0)
  const stride = bv.byteStride && bv.byteStride > 0 ? bv.byteStride : compSize

  const dv = new DataView(binChunk.buffer, binChunk.byteOffset, binChunk.byteLength)
  const out = new Uint32Array(count)
  for (let i = 0; i < count; i++) {
    const off = baseOffset + i * stride
    if (off + compSize > dv.byteLength) break
    out[i] =
      compType === 5125
        ? dv.getUint32(off, true)
        : compType === 5123
          ? dv.getUint16(off, true)
          : dv.getUint8(off)
  }
  return out
}

function readVec3Prop(obj: Record<string, unknown> | undefined, key: string, fallback: Vec3): Vec3 {
  const raw = obj?.[key]
  if (!Array.isArray(raw) || raw.length < 3) return fallback
  return [Number(raw[0] ?? fallback[0]), Number(raw[1] ?? fallback[1]), Number(raw[2] ?? fallback[2])]
}

function readNumProp(obj: Record<string, unknown> | undefined, key: string, fallback: number): number {
  const raw = obj?.[key]
  return typeof raw === 'number' && Number.isFinite(raw) ? raw : fallback
}

function readTexIdx(obj: Record<string, unknown> | undefined, key: string): number {
  const info = obj?.[key] as { index?: number } | undefined
  return typeof info?.index === 'number' ? info.index : -1
}

async function parseGltfDocument(
  gltf: Record<string, unknown>,
  embeddedBin: Uint8Array | null,
  baseUrl?: string,
  formatLabel = 'glTF 2.0',
): Promise<ParsedModel3D> {
  const buffersJson = (gltf.buffers as { uri?: string; byteLength?: number }[] | undefined) ?? []
  const buffers: Uint8Array[] = []
  for (let i = 0; i < buffersJson.length; i++) {
    const bDef = buffersJson[i]
    if (bDef?.uri) {
      const resolved = await resolveGltfResourceBytes(bDef.uri, baseUrl)
      buffers.push(resolved ?? new Uint8Array(0))
    } else if (i === 0 && embeddedBin) {
      buffers.push(embeddedBin)
    } else {
      buffers.push(new Uint8Array(0))
    }
  }
  if (buffers.length === 0 && embeddedBin) buffers.push(embeddedBin)

  const accessors = (gltf.accessors as Record<string, unknown>[] | undefined) ?? []
  const bufferViews = (gltf.bufferViews as Record<string, number>[] | undefined) ?? []
  const materials = (gltf.materials as Record<string, unknown>[] | undefined) ?? []
  const meshesJson =
    (gltf.meshes as
      | {
          name?: string
          weights?: number[]
          extras?: { targetNames?: string[] }
          primitives?: Record<string, unknown>[]
        }[]
      | undefined) ?? []
  const nodesJson = (gltf.nodes as Record<string, unknown>[] | undefined) ?? []
  const scenesJson = (gltf.scenes as { nodes?: number[] }[] | undefined) ?? []
  const skinsJson = (gltf.skins as Record<string, unknown>[] | undefined) ?? []
  const texturesJson = (gltf.textures as { source?: number; sampler?: number }[] | undefined) ?? []
  const imagesJson = (gltf.images as { bufferView?: number; mimeType?: string; uri?: string }[] | undefined) ?? []
  const samplersJson = (gltf.samplers as Record<string, number>[] | undefined) ?? []
  const animationsJson = (gltf.animations as Record<string, unknown>[] | undefined) ?? []

  // Identify which textures are color (sRGB) vs linear data (normal/MR/AO)
  const srgbTexSet = new Set<number>()
  for (const mat of materials) {
    const pbr = mat.pbrMetallicRoughness as Record<string, unknown> | undefined
    const bIdx = readTexIdx(pbr, 'baseColorTexture')
    if (bIdx >= 0) srgbTexSet.add(bIdx)
    const eIdx = readTexIdx(mat, 'emissiveTexture')
    if (eIdx >= 0) srgbTexSet.add(eIdx)
  }

  // Decode embedded & external images into ImageBitmaps
  const decodedBitmaps: (ImageBitmap | null)[] = new Array(imagesJson.length).fill(null)
  await Promise.all(
    imagesJson.map(async (img, idx) => {
      try {
        let rawBytes: Uint8Array | null = null
        if (typeof img.bufferView === 'number') {
          const bv = bufferViews[img.bufferView]
          const buf = buffers[typeof bv?.buffer === 'number' ? bv.buffer : 0]
          if (bv && buf) {
            const off = bv.byteOffset ?? 0
            const len = bv.byteLength ?? 0
            rawBytes = buf.slice(off, off + len)
          }
        } else if (typeof img.uri === 'string') {
          rawBytes = await resolveGltfResourceBytes(img.uri, baseUrl)
        }
        if (!rawBytes || rawBytes.byteLength === 0) return
        const copy = new Uint8Array(rawBytes.byteLength)
        copy.set(rawBytes)
        const blob = new Blob([copy], { type: img.mimeType || 'image/png' })
        decodedBitmaps[idx] = await createImageBitmap(blob, { imageOrientation: 'none' })
      } catch {
        // Gracefully skip corrupt/unsupported texture images
      }
    }),
  )

  const textures: ParsedGlbTexture[] = []
  const gltfTexToIdx = new Map<number, number>()
  for (let tIdx = 0; tIdx < texturesJson.length; tIdx++) {
    const tDef = texturesJson[tIdx]
    const bmp = typeof tDef.source === 'number' ? decodedBitmaps[tDef.source] : null
    if (!bmp) continue
    const sampler = typeof tDef.sampler === 'number' ? samplersJson[tDef.sampler] : undefined
    gltfTexToIdx.set(tIdx, textures.length)
    textures.push({
      bitmap: bmp,
      wrapS: typeof sampler?.wrapS === 'number' ? sampler.wrapS : 10497,
      wrapT: typeof sampler?.wrapT === 'number' ? sampler.wrapT : 10497,
      srgb: srgbTexSet.has(tIdx),
    })
  }

  const mapTex = (rawIdx: number): number => (rawIdx >= 0 ? (gltfTexToIdx.get(rawIdx) ?? -1) : -1)

  const nodes: ParsedGlbNode[] = nodesJson.map((n, idx) => {
    const rawMat = Array.isArray(n.matrix) && n.matrix.length === 16 ? (n.matrix as number[]) : null
    const rawT = Array.isArray(n.translation) && n.translation.length === 3 ? (n.translation as number[]) : [0, 0, 0]
    const rawR = Array.isArray(n.rotation) && n.rotation.length === 4 ? (n.rotation as number[]) : [0, 0, 0, 1]
    const rawS = Array.isArray(n.scale) && n.scale.length === 3 ? (n.scale as number[]) : [1, 1, 1]
    return {
      name: typeof n.name === 'string' && n.name.trim() ? n.name.trim() : `Node ${idx + 1}`,
      baseMatrix: rawMat ? new Float32Array(rawMat) : null,
      baseT: [rawT[0], rawT[1], rawT[2]],
      baseR: [rawR[0], rawR[1], rawR[2], rawR[3]],
      baseS: [rawS[0], rawS[1], rawS[2]],
      children: Array.isArray(n.children) ? (n.children as number[]) : [],
      skin: typeof n.skin === 'number' ? n.skin : -1,
      weights: Array.isArray(n.weights) ? (n.weights as number[]).map((w) => Number(w) || 0) : null,
    }
  })

  const skins: ParsedGlbSkin[] = skinsJson.map((s, sIdx) => {
    const joints = Array.isArray(s.joints) ? (s.joints as number[]) : []
    const ibms: Float32Array[] = []
    const rawIbms =
      typeof s.inverseBindMatrices === 'number'
        ? readGltfAccessorFloat(accessors, bufferViews, buffers, s.inverseBindMatrices)
        : null
    for (let j = 0; j < joints.length; j++) {
      if (rawIbms && (j + 1) * 16 <= rawIbms.length) {
        ibms.push(rawIbms.slice(j * 16, (j + 1) * 16))
      } else {
        ibms.push(new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]))
      }
    }
    return {
      name: typeof s.name === 'string' && s.name.trim() ? s.name.trim() : `Skin ${sIdx + 1}`,
      joints,
      inverseBindMatrices: ibms,
      skeletonNode: typeof s.skeleton === 'number' ? s.skeleton : -1,
    }
  })

  const defaultSceneIdx = typeof gltf.scene === 'number' ? gltf.scene : 0
  const rootNodes: number[] =
    scenesJson[defaultSceneIdx]?.nodes && Array.isArray(scenesJson[defaultSceneIdx].nodes)
      ? scenesJson[defaultSceneIdx].nodes!
      : nodes.map((_, i) => i)

  const subMeshes: ParsedSubMesh[] = []

  const appendMeshForNode = (meshIdx: number, nodeIndex: number, fallbackLabel: string) => {
    const mesh = meshesJson[meshIdx]
    if (!mesh) return
    const meshName = (typeof mesh.name === 'string' && mesh.name.trim()) || fallbackLabel
    const primitives = mesh.primitives ?? []
    for (let pIdx = 0; pIdx < primitives.length; pIdx++) {
      const prim = primitives[pIdx]
      const attrs = (prim.attributes as Record<string, number> | undefined) ?? {}
      if (typeof attrs.POSITION !== 'number') continue
      const positions = readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.POSITION)
      if (!positions || positions.length < 9) continue
      const vCount = Math.floor(positions.length / 3)

      let indices: Uint32Array
      if (typeof prim.indices === 'number') {
        indices = readGltfAccessorIndices(accessors, bufferViews, buffers, prim.indices) ?? new Uint32Array(0)
      } else {
        indices = new Uint32Array(vCount)
        for (let i = 0; i < vCount; i++) indices[i] = i
      }
      if (indices.length < 3) continue

      let normals =
        typeof attrs.NORMAL === 'number'
          ? readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.NORMAL)
          : null
      if (!normals || normals.length !== positions.length) {
        normals = computeSmoothNormals(positions, indices)
      }

      let uvs =
        typeof attrs.TEXCOORD_0 === 'number'
          ? readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.TEXCOORD_0)
          : null
      if (!uvs || uvs.length !== vCount * 2) {
        uvs = new Float32Array(vCount * 2)
      }

      let tangents =
        typeof attrs.TANGENT === 'number'
          ? readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.TANGENT)
          : null
      if (!tangents || tangents.length !== vCount * 4) {
        tangents = computeVertexTangents(positions, normals, uvs, indices)
      }

      // Optional vertex colors (COLOR_0: VEC3 or VEC4 normalized linear)
      let colors: Float32Array | null = null
      if (typeof attrs.COLOR_0 === 'number') {
        const rawCol = readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.COLOR_0)
        if (rawCol) {
          if (rawCol.length === vCount * 3) {
            colors = rawCol
          } else if (rawCol.length === vCount * 4) {
            colors = new Float32Array(vCount * 3)
            for (let v = 0; v < vCount; v++) {
              colors[v * 3] = rawCol[v * 4]
              colors[v * 3 + 1] = rawCol[v * 4 + 1]
              colors[v * 3 + 2] = rawCol[v * 4 + 2]
            }
          }
        }
      }

      // Parse full glTF 2.0 + KHR_materials_* PBR descriptor
      const matDef = createDefaultSubMeshMaterial()
      const mat = typeof prim.material === 'number' ? materials[prim.material] : undefined
      if (mat) {
        const pbr = mat.pbrMetallicRoughness as Record<string, unknown> | undefined
        const exts = (mat.extensions as Record<string, Record<string, unknown>> | undefined) ?? {}
        if (Array.isArray(pbr?.baseColorFactor)) {
          const cf = pbr.baseColorFactor as number[]
          matDef.color = [cf[0] ?? 1, cf[1] ?? 1, cf[2] ?? 1]
          matDef.alpha = cf[3] ?? 1
        }
        matDef.roughness = readNumProp(pbr, 'roughnessFactor', 0.45)
        matDef.metallic = readNumProp(pbr, 'metallicFactor', 0.08)

        const emissiveStrength = readNumProp(exts.KHR_materials_emissive_strength, 'emissiveStrength', 1)
        const baseEm = readVec3Prop(mat, 'emissiveFactor', [0, 0, 0])
        matDef.emissive = [
          baseEm[0] * emissiveStrength,
          baseEm[1] * emissiveStrength,
          baseEm[2] * emissiveStrength,
        ]

        const normInfo = mat.normalTexture as { index?: number; scale?: number } | undefined
        matDef.normalTexIdx = mapTex(typeof normInfo?.index === 'number' ? normInfo.index : -1)
        matDef.normalScale = typeof normInfo?.scale === 'number' ? normInfo.scale : 1

        const occInfo = mat.occlusionTexture as { index?: number; strength?: number } | undefined
        matDef.aoTexIdx = mapTex(typeof occInfo?.index === 'number' ? occInfo.index : -1)
        matDef.occlusionStrength = typeof occInfo?.strength === 'number' ? occInfo.strength : 1

        matDef.baseTexIdx = mapTex(readTexIdx(pbr, 'baseColorTexture'))
        matDef.mrTexIdx = mapTex(readTexIdx(pbr, 'metallicRoughnessTexture'))
        matDef.emissiveTexIdx = mapTex(readTexIdx(mat, 'emissiveTexture'))

        // Apply KHR_texture_transform (Scale -> Rotate -> Offset) cleanly to UVs when declared
        const texInfos = [
          pbr?.baseColorTexture,
          mat.normalTexture,
          pbr?.metallicRoughnessTexture,
        ] as Array<{ extensions?: { KHR_texture_transform?: Record<string, unknown> } } | undefined>
        const khrXf = texInfos
          .map((ti) => ti?.extensions?.KHR_texture_transform)
          .find((xf) => xf && typeof xf === 'object')
        if (khrXf) {
          const off = Array.isArray(khrXf.offset) ? (khrXf.offset as number[]) : [0, 0]
          const scl = Array.isArray(khrXf.scale) ? (khrXf.scale as number[]) : [1, 1]
          const rot = typeof khrXf.rotation === 'number' && Number.isFinite(khrXf.rotation) ? khrXf.rotation : 0
          const ox = Number.isFinite(off[0]) ? off[0] : 0
          const oy = Number.isFinite(off[1]) ? off[1] : 0
          const sx = Number.isFinite(scl[0]) ? scl[0] : 1
          const sy = Number.isFinite(scl[1]) ? scl[1] : 1
          if (Math.abs(ox) > 1e-5 || Math.abs(oy) > 1e-5 || Math.abs(sx - 1) > 1e-5 || Math.abs(sy - 1) > 1e-5 || Math.abs(rot) > 1e-5) {
            const cosR = Math.cos(rot)
            const sinR = Math.sin(rot)
            const xformed = new Float32Array(uvs.length)
            for (let i = 0; i < uvs.length; i += 2) {
              const u = uvs[i] * sx
              const v = uvs[i + 1] * sy
              xformed[i] = u * cosR + v * sinR + ox
              xformed[i + 1] = -u * sinR + v * cosR + oy
            }
            uvs = xformed
          }
        }

        matDef.doubleSided = Boolean(mat.doubleSided)
        matDef.alphaMode = ALPHA_MODE_MAP[String(mat.alphaMode ?? 'OPAQUE')] ?? 0
        matDef.alphaCutoff = readNumProp(mat, 'alphaCutoff', 0.5)
        matDef.unlit = Boolean(exts.KHR_materials_unlit)

        if (exts.KHR_materials_ior) {
          matDef.ior = readNumProp(exts.KHR_materials_ior, 'ior', 1.5)
        }
        if (exts.KHR_materials_specular) {
          matDef.specularIntensity = readNumProp(exts.KHR_materials_specular, 'specularFactor', 1)
          matDef.specularColor = readVec3Prop(exts.KHR_materials_specular, 'specularColorFactor', [1, 1, 1])
        }
        if (exts.KHR_materials_clearcoat) {
          matDef.clearcoat = readNumProp(exts.KHR_materials_clearcoat, 'clearcoatFactor', 0)
          matDef.clearcoatRoughness = readNumProp(exts.KHR_materials_clearcoat, 'clearcoatRoughnessFactor', 0.08)
        }
        if (exts.KHR_materials_transmission) {
          matDef.transmission = readNumProp(exts.KHR_materials_transmission, 'transmissionFactor', 0)
        }
        if (exts.KHR_materials_volume) {
          matDef.thickness = readNumProp(exts.KHR_materials_volume, 'thicknessFactor', 0)
          matDef.attenuationColor = readVec3Prop(exts.KHR_materials_volume, 'attenuationColor', [1, 1, 1])
          matDef.attenuationDistance = readNumProp(exts.KHR_materials_volume, 'attenuationDistance', 1e6)
        }
        if (exts.KHR_materials_dispersion) {
          matDef.dispersion = readNumProp(exts.KHR_materials_dispersion, 'dispersion', 0)
        }
        if (exts.KHR_materials_sheen) {
          matDef.sheenColor = readVec3Prop(exts.KHR_materials_sheen, 'sheenColorFactor', [0, 0, 0])
          matDef.sheenRoughness = readNumProp(exts.KHR_materials_sheen, 'sheenRoughnessFactor', 0.5)
          matDef.sheen = Math.max(matDef.sheenColor[0], matDef.sheenColor[1], matDef.sheenColor[2]) > 0.001 ? 1 : 0
        }
        if (exts.KHR_materials_iridescence) {
          matDef.iridescence = readNumProp(exts.KHR_materials_iridescence, 'iridescenceFactor', 0)
          matDef.iridescenceIor = readNumProp(exts.KHR_materials_iridescence, 'iridescenceIor', 1.3)
          matDef.iridescenceThickness = readNumProp(exts.KHR_materials_iridescence, 'iridescenceThicknessMaximum', 400)
        }
        if (exts.KHR_materials_anisotropy) {
          matDef.anisotropy = readNumProp(exts.KHR_materials_anisotropy, 'anisotropyStrength', 0)
          matDef.anisotropyRotation = readNumProp(exts.KHR_materials_anisotropy, 'anisotropyRotation', 0)
        }
      }

      const bounds = computeBounds(positions)
      const partName = primitives.length > 1 ? `${meshName} #${pIdx + 1}` : meshName

      // Parse glTF 2.0 skinning attributes (`JOINTS_0`, `WEIGHTS_0`)
      const skinIndex = nodeIndex >= 0 && nodeIndex < nodes.length ? nodes[nodeIndex].skin : -1
      let joints: Uint16Array | null = null
      let weights: Float32Array | null = null
      if (skinIndex >= 0 && typeof attrs.JOINTS_0 === 'number' && typeof attrs.WEIGHTS_0 === 'number') {
        const rawJ = readGltfAccessorJoints(accessors, bufferViews, buffers, attrs.JOINTS_0)
        const rawW = readGltfAccessorFloat(accessors, bufferViews, buffers, attrs.WEIGHTS_0)
        if (rawJ && rawW && rawJ.length === vCount * 4 && rawW.length === vCount * 4) {
          for (let v = 0; v < vCount; v++) {
            const o = v * 4
            const sum = rawW[o] + rawW[o + 1] + rawW[o + 2] + rawW[o + 3]
            if (sum > 1e-6) {
              rawW[o] /= sum
              rawW[o + 1] /= sum
              rawW[o + 2] /= sum
              rawW[o + 3] /= sum
            } else {
              rawW[o] = 1
              rawW[o + 1] = 0
              rawW[o + 2] = 0
              rawW[o + 3] = 0
            }
          }
          joints = rawJ
          weights = rawW
        }
      }

      // Parse glTF 2.0 morph targets (`prim.targets[]`, `mesh.weights`, `extras.targetNames`)
      const morphTargets: ParsedMorphTarget[] = []
      const rawTargets = Array.isArray(prim.targets) ? (prim.targets as Record<string, number>[]) : []
      const primExtras = prim.extras as { targetNames?: string[] } | undefined
      const targetNames = Array.isArray(mesh.extras?.targetNames)
        ? mesh.extras!.targetNames!
        : Array.isArray(primExtras?.targetNames)
          ? primExtras!.targetNames!
          : []
      for (let tIdx = 0; tIdx < Math.min(rawTargets.length, MAX_MORPH_TARGETS); tIdx++) {
        const tgt = rawTargets[tIdx]
        if (typeof tgt?.POSITION !== 'number') continue
        const posDelta = readGltfAccessorFloat(accessors, bufferViews, buffers, tgt.POSITION)
        if (!posDelta || posDelta.length !== positions.length) continue
        const normDelta =
          typeof tgt.NORMAL === 'number'
            ? readGltfAccessorFloat(accessors, bufferViews, buffers, tgt.NORMAL)
            : null
        const rawName = targetNames[tIdx]
        morphTargets.push({
          name: typeof rawName === 'string' && rawName.trim() ? rawName.trim() : `Morph ${tIdx + 1}`,
          positionDeltas: posDelta,
          normalDeltas: normDelta && normDelta.length === positions.length ? normDelta : null,
        })
      }
      const nodeWeights = nodeIndex >= 0 && nodeIndex < nodes.length ? nodes[nodeIndex].weights : null
      const meshWeights = Array.isArray(mesh.weights) ? mesh.weights : null
      const defaultMorphWeights = morphTargets.map((_, tIdx) => {
        const w = nodeWeights?.[tIdx] ?? meshWeights?.[tIdx] ?? 0
        return Number.isFinite(w) ? w : 0
      })

      subMeshes.push({
        name: partName,
        positions,
        normals,
        tangents,
        uvs,
        colors,
        indices,
        ...matDef,
        boundsMin: bounds.min,
        boundsMax: bounds.max,
        nodeIndex,
        joints,
        weights,
        skinIndex: joints && weights ? skinIndex : -1,
        morphTargets,
        defaultMorphWeights,
      })
    }
  }

  let hasNodeMesh = false
  for (let nIdx = 0; nIdx < nodesJson.length; nIdx++) {
    const meshIdx = nodesJson[nIdx]?.mesh
    if (typeof meshIdx === 'number') {
      hasNodeMesh = true
      appendMeshForNode(meshIdx, nIdx, nodes[nIdx]?.name || `Part ${nIdx + 1}`)
    }
  }
  if (!hasNodeMesh) {
    for (let mIdx = 0; mIdx < meshesJson.length; mIdx++) {
      appendMeshForNode(mIdx, -1, `Part ${mIdx + 1}`)
    }
  }

  // Parse all glTF animation clips
  const animations: ParsedGlbAnimation[] = []
  for (let aIdx = 0; aIdx < animationsJson.length; aIdx++) {
    const anim = animationsJson[aIdx]
    const samplers = (anim.samplers as Record<string, unknown>[] | undefined) ?? []
    const chList = (anim.channels as Record<string, unknown>[] | undefined) ?? []
    const parsedChannels: ParsedGlbAnimChannel[] = []
    let maxDur = 0
    for (const ch of chList) {
      const target = ch.target as { node?: number; path?: string } | undefined
      const samplerIdx = typeof ch.sampler === 'number' ? ch.sampler : -1
      const sampler = samplers[samplerIdx]
      if (
        !target ||
        typeof target.node !== 'number' ||
        !sampler ||
        (target.path !== 'translation' &&
          target.path !== 'rotation' &&
          target.path !== 'scale' &&
          target.path !== 'weights')
      ) {
        continue
      }
      const times =
        typeof sampler.input === 'number'
          ? readGltfAccessorFloat(accessors, bufferViews, buffers, sampler.input)
          : null
      const values =
        typeof sampler.output === 'number'
          ? readGltfAccessorFloat(accessors, bufferViews, buffers, sampler.output)
          : null
      if (!times || !values || times.length === 0) continue
      const lastTime = times[times.length - 1]
      if (lastTime > maxDur) maxDur = lastTime
      const interpRaw = String(sampler.interpolation ?? 'LINEAR')
      const interpolation: 'LINEAR' | 'STEP' | 'CUBICSPLINE' =
        interpRaw === 'STEP' || interpRaw === 'CUBICSPLINE' ? interpRaw : 'LINEAR'
      parsedChannels.push({
        nodeIndex: target.node,
        path: target.path,
        interpolation,
        times,
        values,
      })
    }
    if (parsedChannels.length > 0 && maxDur > 0) {
      animations.push({
        name: typeof anim.name === 'string' && anim.name.trim() ? anim.name.trim() : `Clip ${aIdx + 1}`,
        duration: maxDur,
        channels: parsedChannels,
      })
    }
  }

  return finalizeModelStats(subMeshes, textures, nodes, rootNodes, animations, formatLabel, skins)
}

export async function parseGlbBuffer(buf: ArrayBuffer, baseUrl?: string): Promise<ParsedModel3D> {
  const dv = new DataView(buf)
  if (buf.byteLength < 20 || dv.getUint32(0, true) !== GLB_MAGIC) {
    // Graceful fallback: if file actually contains UTF-8 glTF JSON, parse as .gltf directly
    const firstByte = buf.byteLength > 0 ? new Uint8Array(buf, 0, 1)[0] : 0
    if (firstByte === 0x7b || firstByte === 0x20 || firstByte === 0x0a || firstByte === 0x0d || firstByte === 0xef) {
      return parseGltfJsonBuffer(buf, baseUrl)
    }
    throw new Error('Invalid GLB header (missing glTF binary magic)')
  }
  let offset = 12
  let jsonBytes: Uint8Array | null = null
  let binBytes: Uint8Array | null = null
  while (offset + 8 <= buf.byteLength) {
    const chunkLen = dv.getUint32(offset, true)
    const chunkType = dv.getUint32(offset + 4, true)
    const dataStart = offset + 8
    const dataEnd = Math.min(buf.byteLength, dataStart + chunkLen)
    if (chunkType === GLB_CHUNK_JSON) jsonBytes = new Uint8Array(buf, dataStart, dataEnd - dataStart)
    else if (chunkType === GLB_CHUNK_BIN) binBytes = new Uint8Array(buf, dataStart, dataEnd - dataStart)
    offset = dataStart + chunkLen
  }
  if (!jsonBytes) throw new Error('GLB missing JSON chunk')
  const gltf = JSON.parse(new TextDecoder().decode(jsonBytes)) as Record<string, unknown>
  return parseGltfDocument(gltf, binBytes, baseUrl, 'GLB 2.0')
}

export async function parseGltfJsonBuffer(buf: ArrayBuffer, baseUrl?: string): Promise<ParsedModel3D> {
  const text = new TextDecoder().decode(buf)
  const gltf = JSON.parse(text) as Record<string, unknown>
  return parseGltfDocument(gltf, null, baseUrl, 'glTF 2.0')
}

export function parseObjBuffer(buf: ArrayBuffer): ParsedModel3D {
  const text = new TextDecoder().decode(buf)
  const rawPos: number[] = []
  const rawUv: number[] = []
  const rawNorm: number[] = []

  interface ObjGroupAcc {
    name: string
    positions: number[]
    normals: number[]
    uvs: number[]
    indices: number[]
    hasExplicitNormals: boolean
    vertMap: Map<string, number>
  }

  const createGroup = (name: string): ObjGroupAcc => ({
    name,
    positions: [],
    normals: [],
    uvs: [],
    indices: [],
    hasExplicitNormals: false,
    vertMap: new Map(),
  })

  const groups: ObjGroupAcc[] = []
  let active = createGroup('Mesh 1')
  const commitActiveIfPopulated = () => {
    if (active.indices.length >= 3) groups.push(active)
  }

  const lines = text.split('\n')
  for (const rawLine of lines) {
    const hashIdx = rawLine.indexOf('#')
    const line = (hashIdx >= 0 ? rawLine.slice(0, hashIdx) : rawLine).trim()
    if (!line) continue
    const parts = splitAsciiTokens(line)
    if (parts.length < 2) continue
    const tag = parts[0]

    if (tag === 'o' || tag === 'g') {
      commitActiveIfPopulated()
      const name = parts.slice(1).join(' ').trim() || `Part ${groups.length + 1}`
      active = createGroup(name)
    } else if (tag === 'v' && parts.length >= 4) {
      rawPos.push(Number(parts[1]) || 0, Number(parts[2]) || 0, Number(parts[3]) || 0)
    } else if (tag === 'vt' && parts.length >= 3) {
      rawUv.push(Number(parts[1]) || 0, 1 - (Number(parts[2]) || 0))
    } else if (tag === 'vn' && parts.length >= 4) {
      rawNorm.push(Number(parts[1]) || 0, Number(parts[2]) || 0, Number(parts[3]) || 0)
    } else if (tag === 'f' && parts.length >= 4) {
      const resolveVert = (spec: string): number => {
        const cached = active.vertMap.get(spec)
        if (cached !== undefined) return cached
        const segs = spec.split('/')
        const pCount = Math.floor(rawPos.length / 3)
        const tCount = Math.floor(rawUv.length / 2)
        const nCount = Math.floor(rawNorm.length / 3)

        const rawVi = Number.parseInt(segs[0] || '0', 10)
        const vi = rawVi < 0 ? pCount + rawVi : rawVi - 1
        const px = vi >= 0 && vi < pCount ? rawPos[vi * 3] : 0
        const py = vi >= 0 && vi < pCount ? rawPos[vi * 3 + 1] : 0
        const pz = vi >= 0 && vi < pCount ? rawPos[vi * 3 + 2] : 0

        let u = 0, v = 0
        if (segs.length >= 2 && segs[1]) {
          const rawTi = Number.parseInt(segs[1], 10)
          const ti = rawTi < 0 ? tCount + rawTi : rawTi - 1
          if (ti >= 0 && ti < tCount) {
            u = rawUv[ti * 2]
            v = rawUv[ti * 2 + 1]
          }
        }

        let nx = 0, ny = 0, nz = 0
        if (segs.length >= 3 && segs[2]) {
          const rawNi = Number.parseInt(segs[2], 10)
          const ni = rawNi < 0 ? nCount + rawNi : rawNi - 1
          if (ni >= 0 && ni < nCount) {
            nx = rawNorm[ni * 3]
            ny = rawNorm[ni * 3 + 1]
            nz = rawNorm[ni * 3 + 2]
            active.hasExplicitNormals = true
          }
        }

        const newIdx = Math.floor(active.positions.length / 3)
        active.positions.push(px, py, pz)
        active.normals.push(nx, ny, nz)
        active.uvs.push(u, v)
        active.vertMap.set(spec, newIdx)
        return newIdx
      }

      const faceVerts: number[] = []
      for (let k = 1; k < parts.length; k++) faceVerts.push(resolveVert(parts[k]))
      for (let k = 1; k + 1 < faceVerts.length; k++) {
        active.indices.push(faceVerts[0], faceVerts[k], faceVerts[k + 1])
      }
    }
  }
  commitActiveIfPopulated()

  const subMeshes: ParsedSubMesh[] = groups.map((g) => {
    const positions = new Float32Array(g.positions)
    const indices = new Uint32Array(g.indices)
    const uvs = new Float32Array(g.uvs)
    const normals = g.hasExplicitNormals
      ? new Float32Array(g.normals)
      : computeSmoothNormals(positions, indices)
    const tangents = computeVertexTangents(positions, normals, uvs, indices)
    const bounds = computeBounds(positions)
    return {
      name: g.name,
      positions,
      normals,
      tangents,
      uvs,
      colors: null,
      indices,
      ...createDefaultSubMeshMaterial(),
      boundsMin: bounds.min,
      boundsMax: bounds.max,
      nodeIndex: -1,
    }
  })

  return finalizeModelStats(subMeshes, [], [], [], [], 'Wavefront OBJ')
}

function isBinaryStl(buf: ArrayBuffer): boolean {
  if (buf.byteLength < 84) return false
  const dv = new DataView(buf)
  const triCount = dv.getUint32(80, true)
  const expectedSize = 84 + triCount * 50
  if (expectedSize === buf.byteLength) return true
  // Check for ASCII 'facet normal' signature in first 512 bytes
  const head = new TextDecoder().decode(new Uint8Array(buf, 0, Math.min(buf.byteLength, 512)))
  return !(head.trimStart().startsWith('solid') && head.includes('facet'))
}

function parseAsciiStl(buf: ArrayBuffer): ParsedModel3D {
  const text = new TextDecoder().decode(buf)
  const positions: number[] = []
  const normals: number[] = []
  let curNorm: Vec3 = [0, 1, 0]
  let solidName = 'STL Mesh'

  const lines = text.split('\n')
  for (const raw of lines) {
    const toks = splitAsciiTokens(raw)
    if (toks.length === 0) continue
    const head = toks[0].toLowerCase()
    if (head === 'solid' && toks.length >= 2) {
      solidName = toks.slice(1).join(' ')
    } else if (head === 'facet' && toks.length >= 5 && toks[1].toLowerCase() === 'normal') {
      curNorm = [Number(toks[2]) || 0, Number(toks[3]) || 0, Number(toks[4]) || 0]
    } else if (head === 'vertex' && toks.length >= 4) {
      positions.push(Number(toks[1]) || 0, Number(toks[2]) || 0, Number(toks[3]) || 0)
      normals.push(curNorm[0], curNorm[1], curNorm[2])
    }
  }

  const posArr = new Float32Array(positions)
  const vCount = Math.floor(posArr.length / 3)
  const indices = new Uint32Array(vCount)
  for (let i = 0; i < vCount; i++) indices[i] = i
  const uvs = new Float32Array(vCount * 2)
  const normArr = computeSmoothNormals(posArr, indices)
  const tangents = computeVertexTangents(posArr, normArr, uvs, indices)
  const bounds = computeBounds(posArr)

  return finalizeModelStats(
    [
      {
        name: solidName,
        positions: posArr,
        normals: normArr,
        tangents,
        uvs,
        colors: null,
        indices,
        ...createDefaultSubMeshMaterial(),
        color: [0.85, 0.85, 0.88],
        roughness: 0.34,
        metallic: 0.16,
        boundsMin: bounds.min,
        boundsMax: bounds.max,
        nodeIndex: -1,
      },
    ],
    [],
    [],
    [],
    [],
    'ASCII STL',
  )
}

export function parseStlBuffer(buf: ArrayBuffer): ParsedModel3D {
  if (!isBinaryStl(buf)) return parseAsciiStl(buf)
  const dv = new DataView(buf)
  const triCount = Math.min(dv.getUint32(80, true), Math.floor((buf.byteLength - 84) / 50))
  const positions = new Float32Array(triCount * 9)
  const normals = new Float32Array(triCount * 9)
  const indices = new Uint32Array(triCount * 3)
  let off = 84
  for (let t = 0; t < triCount; t++) {
    const nx = dv.getFloat32(off, true)
    const ny = dv.getFloat32(off + 4, true)
    const nz = dv.getFloat32(off + 8, true)
    off += 12
    const nLen = Math.hypot(nx, ny, nz)
    for (let v = 0; v < 3; v++) {
      const idx = t * 3 + v
      positions[idx * 3] = dv.getFloat32(off, true)
      positions[idx * 3 + 1] = dv.getFloat32(off + 4, true)
      positions[idx * 3 + 2] = dv.getFloat32(off + 8, true)
      if (nLen > 1e-6) {
        normals[idx * 3] = nx / nLen
        normals[idx * 3 + 1] = ny / nLen
        normals[idx * 3 + 2] = nz / nLen
      }
      indices[idx] = idx
      off += 12
    }
    off += 2
  }
  const uvs = new Float32Array(triCount * 6)
  const smoothNorm = computeSmoothNormals(positions, indices)
  const tangents = computeVertexTangents(positions, smoothNorm, uvs, indices)
  const bounds = computeBounds(positions)

  return finalizeModelStats(
    [
      {
        name: 'STL Solid',
        positions,
        normals: smoothNorm,
        tangents,
        uvs,
        colors: null,
        indices,
        ...createDefaultSubMeshMaterial(),
        color: [0.85, 0.85, 0.88],
        roughness: 0.34,
        metallic: 0.16,
        boundsMin: bounds.min,
        boundsMax: bounds.max,
        nodeIndex: -1,
      },
    ],
    [],
    [],
    [],
    [],
    'Binary STL',
  )
}

/** Pure-TS zero-dependency ZIP central-directory extractor for `.3mf` OPC packages. */
async function extractZipEntryUtf8(buf: ArrayBuffer, suffixMatch: string): Promise<string | null> {
  const bytes = new Uint8Array(buf)
  const dv = new DataView(buf)
  // Locate End of Central Directory signature 0x06054b50 from tail
  let eocd = -1
  const minPos = Math.max(0, bytes.length - 65558)
  for (let i = bytes.length - 22; i >= minPos; i--) {
    if (dv.getUint32(i, true) === 0x06054b50) {
      eocd = i
      break
    }
  }
  if (eocd < 0) return null

  const entryCount = dv.getUint16(eocd + 10, true)
  const cdOffset = dv.getUint32(eocd + 16, true)
  const decoder = new TextDecoder()
  let pos = cdOffset
  const targetLower = suffixMatch.toLowerCase()

  for (let e = 0; e < entryCount && pos + 46 <= bytes.length; e++) {
    if (dv.getUint32(pos, true) !== 0x02014b50) break
    const method = dv.getUint16(pos + 10, true)
    const compSize = dv.getUint32(pos + 20, true)
    const nameLen = dv.getUint16(pos + 28, true)
    const extraLen = dv.getUint16(pos + 30, true)
    const commentLen = dv.getUint16(pos + 32, true)
    const localHeaderOffset = dv.getUint32(pos + 42, true)
    const name = decoder.decode(bytes.subarray(pos + 46, pos + 46 + nameLen))
    pos += 46 + nameLen + extraLen + commentLen

    if (!name.toLowerCase().endsWith(targetLower)) continue
    if (localHeaderOffset + 30 > bytes.length || dv.getUint32(localHeaderOffset, true) !== 0x04034b50) {
      continue
    }
    const localNameLen = dv.getUint16(localHeaderOffset + 26, true)
    const localExtraLen = dv.getUint16(localHeaderOffset + 28, true)
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen
    const compSlice = bytes.subarray(dataStart, Math.min(bytes.length, dataStart + compSize))

    if (method === 0) {
      return decoder.decode(compSlice)
    }
    if (method === 8 && typeof DecompressionStream !== 'undefined') {
      const ds = new DecompressionStream('deflate-raw')
      const writer = ds.writable.getWriter()
      const copy = new Uint8Array(compSlice.byteLength)
      copy.set(compSlice)
      void writer.write(copy).then(() => writer.close())
      const decompressed = await new Response(ds.readable).arrayBuffer()
      return decoder.decode(decompressed)
    }
  }
  return null
}

export async function parse3mfBuffer(buf: ArrayBuffer): Promise<ParsedModel3D> {
  const xmlText = await extractZipEntryUtf8(buf, '.model')
  if (!xmlText) throw new Error('3MF archive missing 3D/*.model XML payload')
  const doc = new DOMParser().parseFromString(xmlText, 'application/xml')

  // Map `<basematerials id="...">` color palettes
  const materialColors = new Map<string, Vec3[]>()
  const baseMats = doc.getElementsByTagName('basematerials')
  for (let i = 0; i < baseMats.length; i++) {
    const bm = baseMats[i]
    const id = bm.getAttribute('id') || String(i)
    const bases = bm.getElementsByTagName('base')
    const cols: Vec3[] = []
    for (let j = 0; j < bases.length; j++) {
      cols.push(parseHexColorLinear(bases[j].getAttribute('displaycolor') || '#d6d6da'))
    }
    materialColors.set(id, cols)
  }

  const subMeshes: ParsedSubMesh[] = []
  const objects = doc.getElementsByTagName('object')
  for (let i = 0; i < objects.length; i++) {
    const obj = objects[i]
    const meshEl = obj.getElementsByTagName('mesh')[0]
    if (!meshEl) continue
    const verts = meshEl.getElementsByTagName('vertex')
    const tris = meshEl.getElementsByTagName('triangle')
    if (verts.length < 3 || tris.length === 0) continue

    // 3MF is Z-up (CAD convention); convert cleanly to glTF Y-up: (x, z, -y)
    const positions = new Float32Array(verts.length * 3)
    for (let v = 0; v < verts.length; v++) {
      const vx = Number(verts[v].getAttribute('x')) || 0
      const vy = Number(verts[v].getAttribute('y')) || 0
      const vz = Number(verts[v].getAttribute('z')) || 0
      positions[v * 3] = vx
      positions[v * 3 + 1] = vz
      positions[v * 3 + 2] = -vy
    }

    const indices = new Uint32Array(tris.length * 3)
    for (let t = 0; t < tris.length; t++) {
      indices[t * 3] = Number(tris[t].getAttribute('v1')) || 0
      indices[t * 3 + 1] = Number(tris[t].getAttribute('v2')) || 0
      indices[t * 3 + 2] = Number(tris[t].getAttribute('v3')) || 0
    }

    const uvs = new Float32Array(verts.length * 2)
    const normals = computeSmoothNormals(positions, indices)
    const tangents = computeVertexTangents(positions, normals, uvs, indices)
    const bounds = computeBounds(positions)

    const pid = obj.getAttribute('pid') || ''
    const pindex = Number(obj.getAttribute('pindex') ?? 0)
    const color = materialColors.get(pid)?.[pindex] ?? [0.85, 0.85, 0.88]

    subMeshes.push({
      name: obj.getAttribute('name') || `3MF Part ${i + 1}`,
      positions,
      normals,
      tangents,
      uvs,
      colors: null,
      indices,
      ...createDefaultSubMeshMaterial(),
      color,
      roughness: 0.32,
      metallic: 0.14,
      boundsMin: bounds.min,
      boundsMax: bounds.max,
      nodeIndex: -1,
    })
  }

  if (subMeshes.length === 0) throw new Error('3MF model contains zero mesh triangles')
  return finalizeModelStats(subMeshes, [], [], [], [], '3MF CAD')
}

export function buildProceduralTorusKnotModel(): ParsedModel3D {
  const segU = 128
  const segV = 36
  const p = 2
  const q = 3
  const tubeR = 0.24
  const positions = new Float32Array((segU + 1) * (segV + 1) * 3)
  const uvs = new Float32Array((segU + 1) * (segV + 1) * 2)
  const indices: number[] = []

  const evalCurve = (u: number): Vec3 => {
    const cu = Math.cos(u)
    const su = Math.sin(u)
    const quOverP = (q / p) * u
    const cs = Math.cos(quOverP)
    const r = 0.72 * (2 + cs) * 0.42
    return [r * cu, 0.72 * Math.sin(quOverP) * 0.42, r * su]
  }

  let ptr = 0
  let uvPtr = 0
  for (let i = 0; i <= segU; i++) {
    const uFrac = i / segU
    const u = uFrac * Math.PI * 2 * p
    const p0 = evalCurve(u)
    const p1 = evalCurve(u + 0.01)
    let tx = p1[0] - p0[0], ty = p1[1] - p0[1], tz = p1[2] - p0[2]
    const tl = Math.hypot(tx, ty, tz) || 1
    tx /= tl; ty /= tl; tz /= tl
    let nx = p0[0], ny = p0[1], nz = p0[2]
    const nl = Math.hypot(nx, ny, nz) || 1
    nx /= nl; ny /= nl; nz /= nl
    let bx = ty * nz - tz * ny, by = tz * nx - tx * nz, bz = tx * ny - ty * nx
    const bl = Math.hypot(bx, by, bz) || 1
    bx /= bl; by /= bl; bz /= bl
    nx = by * tz - bz * ty
    ny = bz * tx - bx * tz
    nz = bx * ty - by * tx
    for (let j = 0; j <= segV; j++) {
      const vFrac = j / segV
      const v = vFrac * Math.PI * 2
      const cv = Math.cos(v) * tubeR
      const sv = Math.sin(v) * tubeR
      positions[ptr++] = p0[0] + nx * cv + bx * sv
      positions[ptr++] = p0[1] + ny * cv + by * sv
      positions[ptr++] = p0[2] + nz * cv + bz * sv
      uvs[uvPtr++] = uFrac * 8
      uvs[uvPtr++] = vFrac * 2
    }
  }
  const stride = segV + 1
  for (let i = 0; i < segU; i++) {
    for (let j = 0; j < segV; j++) {
      const a = i * stride + j
      const b = (i + 1) * stride + j
      const c = (i + 1) * stride + j + 1
      const d = i * stride + j + 1
      indices.push(a, b, d, b, c, d)
    }
  }
  const idxArr = new Uint32Array(indices)
  const normals = computeSmoothNormals(positions, idxArr)
  const tangents = computeVertexTangents(positions, normals, uvs, idxArr)
  const bounds = computeBounds(positions)

  return finalizeModelStats(
    [
      {
        name: 'Torus Knot Sculpture',
        positions,
        normals,
        tangents,
        uvs,
        colors: null,
        indices: idxArr,
        ...createDefaultSubMeshMaterial(),
        color: [0.88, 0.38, 0.22],
        roughness: 0.24,
        metallic: 0.35,
        clearcoat: 0.55,
        clearcoatRoughness: 0.08,
        boundsMin: bounds.min,
        boundsMax: bounds.max,
        nodeIndex: -1,
      },
    ],
    [],
    [],
    [],
    [],
    'Studio Demo',
  )
}

type FormatParser = (buf: ArrayBuffer, baseUrl?: string) => Promise<ParsedModel3D> | ParsedModel3D

const FORMAT_PARSER_TABLE: Readonly<Record<string, FormatParser>> = {
  glb: parseGlbBuffer,
  gltf: parseGltfJsonBuffer,
  obj: (buf) => parseObjBuffer(buf),
  stl: (buf) => parseStlBuffer(buf),
  '3mf': parse3mfBuffer,
}

export async function parseModel3DBuffer(
  buf: ArrayBuffer,
  ext: string,
  baseUrl?: string,
): Promise<ParsedModel3D> {
  const trimmed = ext.trim().toLowerCase()
  const key = trimmed.startsWith('.') ? trimmed.slice(1) : trimmed
  const parser = FORMAT_PARSER_TABLE[key] ?? parseGlbBuffer
  return parser(buf, baseUrl)
}
