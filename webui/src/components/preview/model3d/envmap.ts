/**
 * Procedural PMREM Cubemap IBL Baker (zero network / zero HDR download).
 * Evaluates 6 rich procedural studio/sky environments on a 6-face cubemap with 5 GGX-convolved
 * roughness mip levels (32 -> 16 -> 8 -> 4 -> 2) encoded in RGBM (max HDR intensity = 8.0) so
 * standard WebGL2 RGBA8 cubemaps enjoy universal hardware `LINEAR_MIPMAP_LINEAR` filtering.
 */

import type { Vec3, ViewerEnvPreset } from './types'

export const PMREM_BASE_SIZE = 32
export const PMREM_MIP_LEVELS = 5
export const PMREM_RGBM_RANGE = 8.0

interface AreaPanel {
  dir: Vec3
  color: Vec3
  sharpness: number // cosine exponent controlling softbox angular width
}

interface EnvRecipe {
  zenith: Vec3
  horizon: Vec3
  ground: Vec3
  panels: readonly AreaPanel[]
}

const ENV_RECIPES: Readonly<Record<ViewerEnvPreset, EnvRecipe>> = {
  studio: {
    zenith: [0.34, 0.36, 0.42],
    horizon: [0.24, 0.25, 0.28],
    ground: [0.09, 0.09, 0.1],
    panels: [
      { dir: [0.5, 0.78, 0.37], color: [5.4, 5.1, 4.7], sharpness: 14 },
      { dir: [-0.76, 0.32, 0.56], color: [2.6, 2.9, 3.5], sharpness: 9 },
      { dir: [-0.22, 0.54, -0.81], color: [3.8, 3.1, 2.6], sharpness: 16 },
      { dir: [0.0, 0.99, 0.08], color: [3.2, 3.25, 3.4], sharpness: 6 },
    ],
  },
  daylight: {
    zenith: [0.32, 0.56, 1.05],
    horizon: [0.85, 0.92, 1.02],
    ground: [0.24, 0.22, 0.19],
    panels: [
      { dir: [0.52, 0.79, 0.32], color: [7.6, 7.1, 6.2], sharpness: 48 },
      { dir: [-0.55, 0.58, 0.6], color: [1.5, 1.85, 2.35], sharpness: 4 },
    ],
  },
  sunset: {
    zenith: [0.14, 0.17, 0.38],
    horizon: [1.35, 0.55, 0.32],
    ground: [0.16, 0.1, 0.09],
    panels: [
      { dir: [0.78, 0.34, 0.52], color: [7.5, 4.2, 2.1], sharpness: 34 },
      { dir: [-0.65, 0.45, -0.61], color: [2.2, 1.2, 1.8], sharpness: 8 },
    ],
  },
  night_neon: {
    zenith: [0.06, 0.07, 0.11],
    horizon: [0.1, 0.11, 0.15],
    ground: [0.03, 0.03, 0.04],
    panels: [
      { dir: [0.68, 0.52, 0.51], color: [6.4, 2.9, 1.6], sharpness: 24 },
      { dir: [-0.78, 0.34, 0.52], color: [1.7, 3.8, 5.4], sharpness: 20 },
      { dir: [0.05, 0.78, -0.62], color: [4.8, 4.6, 4.5], sharpness: 28 },
    ],
  },
  clean_white: {
    zenith: [1.05, 1.08, 1.12],
    horizon: [0.92, 0.94, 0.96],
    ground: [0.58, 0.58, 0.6],
    panels: [
      { dir: [0.45, 0.82, 0.35], color: [4.2, 4.2, 4.2], sharpness: 10 },
      { dir: [-0.65, 0.48, 0.59], color: [2.8, 2.85, 2.95], sharpness: 7 },
    ],
  },
  void: {
    zenith: [0.07, 0.075, 0.085],
    horizon: [0.05, 0.052, 0.06],
    ground: [0.025, 0.025, 0.03],
    panels: [
      { dir: [0.62, 0.68, 0.39], color: [6.2, 5.9, 5.5], sharpness: 22 },
      { dir: [-0.32, 0.55, -0.77], color: [4.4, 4.1, 3.9], sharpness: 20 },
    ],
  },
}

/** Deterministic cubemap texel `(face, u, v)` in `[-1, 1]` to unit direction vector. */
function cubemapFaceDir(face: number, u: number, v: number): Vec3 {
  let x = 0, y = 0, z = 0
  switch (face) {
    case 0: x = 1; y = -v; z = -u; break // +X
    case 1: x = -1; y = -v; z = u; break // -X
    case 2: x = u; y = 1; z = v; break // +Y
    case 3: x = u; y = -1; z = -v; break // -Y
    case 4: x = u; y = -v; z = 1; break // +Z
    default: x = -u; y = -v; z = -1; break // -Z
  }
  const len = Math.hypot(x, y, z) || 1
  return [x / len, y / len, z / len]
}

function evalEnvRadiance(recipe: EnvRecipe, dir: Vec3): Vec3 {
  const y = dir[1]
  let r: number, g: number, b: number
  if (y >= 0) {
    const t = Math.pow(y, 0.55)
    r = recipe.horizon[0] + (recipe.zenith[0] - recipe.horizon[0]) * t
    g = recipe.horizon[1] + (recipe.zenith[1] - recipe.horizon[1]) * t
    b = recipe.horizon[2] + (recipe.zenith[2] - recipe.horizon[2]) * t
  } else {
    const t = Math.pow(-y, 0.45)
    r = recipe.horizon[0] + (recipe.ground[0] - recipe.horizon[0]) * t
    g = recipe.horizon[1] + (recipe.ground[1] - recipe.horizon[1]) * t
    b = recipe.horizon[2] + (recipe.ground[2] - recipe.horizon[2]) * t
  }

  for (const panel of recipe.panels) {
    const pLen = Math.hypot(panel.dir[0], panel.dir[1], panel.dir[2]) || 1
    const dot = Math.max(
      0,
      (dir[0] * panel.dir[0] + dir[1] * panel.dir[1] + dir[2] * panel.dir[2]) / pLen,
    )
    if (dot > 0) {
      const lobe = Math.pow(dot, panel.sharpness)
      r += panel.color[0] * lobe
      g += panel.color[1] * lobe
      b += panel.color[2] * lobe
    }
  }
  return [r, g, b]
}

function encodeRgbm(r: number, g: number, b: number, dst: Uint8Array, offset: number): void {
  const nr = Math.max(0, r) / PMREM_RGBM_RANGE
  const ng = Math.max(0, g) / PMREM_RGBM_RANGE
  const nb = Math.max(0, b) / PMREM_RGBM_RANGE
  let m = Math.max(nr, ng, nb, 1e-6)
  m = Math.min(1, Math.ceil(m * 255) / 255)
  dst[offset] = Math.min(255, Math.round((nr / m) * 255))
  dst[offset + 1] = Math.min(255, Math.round((ng / m) * 255))
  dst[offset + 2] = Math.min(255, Math.round((nb / m) * 255))
  dst[offset + 3] = Math.min(255, Math.round(m * 255))
}

const GOLDEN_ANGLE = Math.PI * (3 - Math.sqrt(5))
const MAX_HDR_PIXELS = 8_388_608 // ~4K×2K bounded RAM safety limit

/**
 * Convolves an arbitrary spherical radiance evaluator over a deterministic GGX-like cone
 * centered on `normal` for roughness `r ∈ [0, 1]`. At `r = 0` it evaluates sharp reflection directly.
 */
function convolveRadiance(
  evalDir: (dir: Vec3) => Vec3,
  normal: Vec3,
  roughness: number,
): Vec3 {
  if (roughness <= 0.02) {
    return evalDir(normal)
  }
  const sampleCount = roughness > 0.7 ? 28 : 20
  const alpha = roughness * roughness
  const up: Vec3 = Math.abs(normal[1]) < 0.99 ? [0, 1, 0] : [1, 0, 0]
  // Tangent frame around normal
  let tx = up[1] * normal[2] - up[2] * normal[1]
  let ty = up[2] * normal[0] - up[0] * normal[2]
  let tz = up[0] * normal[1] - up[1] * normal[0]
  const tl = Math.hypot(tx, ty, tz) || 1
  tx /= tl; ty /= tl; tz /= tl
  const bx = normal[1] * tz - normal[2] * ty
  const by = normal[2] * tx - normal[0] * tz
  const bz = normal[0] * ty - normal[1] * tx

  let sumR = 0, sumG = 0, sumB = 0, sumW = 0
  for (let i = 0; i < sampleCount; i++) {
    const xi = (i + 0.5) / sampleCount
    const phi = i * GOLDEN_ANGLE
    const cosTheta = Math.sqrt(Math.max(0, (1 - xi) / (1 + (alpha * alpha - 1) * xi)))
    const sinTheta = Math.sqrt(Math.max(0, 1 - cosTheta * cosTheta))
    const lx = Math.cos(phi) * sinTheta
    const ly = Math.sin(phi) * sinTheta
    const lz = cosTheta

    const dx = tx * lx + bx * ly + normal[0] * lz
    const dy = ty * lx + by * ly + normal[1] * lz
    const dz = tz * lx + bz * ly + normal[2] * lz
    const rad = evalDir([dx, dy, dz])
    const w = Math.max(0.05, cosTheta)
    sumR += rad[0] * w
    sumG += rad[1] * w
    sumB += rad[2] * w
    sumW += w
  }
  const inv = 1 / Math.max(sumW, 1e-6)
  return [sumR * inv, sumG * inv, sumB * inv]
}

export interface BakedPmremCubemap {
  mips: Uint8Array[][] // [mipLevel][face 0..5]
}

export interface DecodedEquirectHdr {
  width: number
  height: number
  rgb: Float32Array
  keyDir: Vec3
  keyColor: Vec3
}

function bakeCubemapFromEvaluator(evalDir: (dir: Vec3) => Vec3): BakedPmremCubemap {
  const mips: Uint8Array[][] = []
  for (let mip = 0; mip < PMREM_MIP_LEVELS; mip++) {
    const size = PMREM_BASE_SIZE >> mip
    const roughness = mip / (PMREM_MIP_LEVELS - 1)
    const faces: Uint8Array[] = []
    for (let face = 0; face < 6; face++) {
      const pixels = new Uint8Array(size * size * 4)
      for (let py = 0; py < size; py++) {
        const v = ((py + 0.5) / size) * 2 - 1
        for (let px = 0; px < size; px++) {
          const u = ((px + 0.5) / size) * 2 - 1
          const dir = cubemapFaceDir(face, u, v)
          const rad = convolveRadiance(evalDir, dir, roughness)
          encodeRgbm(rad[0], rad[1], rad[2], pixels, (py * size + px) * 4)
        }
      }
      faces.push(pixels)
    }
    mips.push(faces)
  }
  return { mips }
}

function readAsciiLine(bytes: Uint8Array, pos: number): { line: string; nextPos: number } | null {
  if (pos >= bytes.length) return null
  let end = pos
  while (end < bytes.length && bytes[end] !== 10) end++
  let trimEnd = end
  if (trimEnd > pos && bytes[trimEnd - 1] === 13) trimEnd--
  let out = ''
  for (let i = pos; i < trimEnd; i++) out += String.fromCharCode(bytes[i])
  return { line: out, nextPos: end < bytes.length ? end + 1 : end }
}

function splitWsTokens(s: string): string[] {
  const out: string[] = []
  let tok = ''
  for (let i = 0; i <= s.length; i++) {
    const ch = i < s.length ? s.charCodeAt(i) : 32
    if (ch === 32 || ch === 9) {
      if (tok.length > 0) {
        out.push(tok)
        tok = ''
      }
    } else {
      tok += s[i]
    }
  }
  return out
}

/**
 * Pure-TS zero-regex Radiance `.hdr` (RGBE + Adaptive RLE) equirectangular decoder.
 * Decodes linear HDR float RGB and extracts the dominant directional key light automatically.
 */
export function parseRadianceHdrRgbe(buffer: ArrayBuffer): DecodedEquirectHdr | null {
  const bytes = new Uint8Array(buffer)
  if (bytes.length < 24) return null

  const first = readAsciiLine(bytes, 0)
  if (!first || (!first.line.startsWith('#?RADIANCE') && !first.line.startsWith('#?RGBE'))) {
    return null
  }

  let pos = first.nextPos
  let exposure = 1.0
  let headerLines = 0
  while (pos < bytes.length && headerLines < 128) {
    const next = readAsciiLine(bytes, pos)
    if (!next) return null
    pos = next.nextPos
    headerLines++
    const trimmed = next.line.trim()
    if (trimmed.length === 0) break
    if (trimmed.startsWith('EXPOSURE=')) {
      const val = Number.parseFloat(trimmed.slice(9))
      if (Number.isFinite(val) && val > 0) exposure *= val
    }
  }

  const resLine = readAsciiLine(bytes, pos)
  if (!resLine) return null
  pos = resLine.nextPos
  const tokens = splitWsTokens(resLine.line)
  if (tokens.length < 4) return null

  const height = Number.parseInt(tokens[1], 10)
  const width = Number.parseInt(tokens[3], 10)
  if (!Number.isFinite(width) || !Number.isFinite(height) || width < 4 || height < 2) return null
  if (width * height > MAX_HDR_PIXELS) return null

  const flipY = tokens[0] === '+Y'
  const flipX = tokens[2] === '-X'
  const invExp = 1 / Math.max(exposure, 1e-4)
  const rgb = new Float32Array(width * height * 3)
  const scanline = new Uint8Array(width * 4)

  for (let y = 0; y < height; y++) {
    if (pos + 4 > bytes.length) return null
    const useRle =
      width >= 8 &&
      width <= 0x7fff &&
      bytes[pos] === 2 &&
      bytes[pos + 1] === 2 &&
      ((bytes[pos + 2] << 8) | bytes[pos + 3]) === width

    if (useRle) {
      pos += 4
      for (let ch = 0; ch < 4; ch++) {
        let x = 0
        while (x < width) {
          if (pos >= bytes.length) return null
          const code = bytes[pos++]
          if (code > 128) {
            const count = code - 128
            if (pos >= bytes.length || x + count > width) return null
            const val = bytes[pos++]
            for (let k = 0; k < count; k++) {
              scanline[(x + k) * 4 + ch] = val
            }
            x += count
          } else {
            const count = code
            if (count === 0 || pos + count > bytes.length || x + count > width) return null
            for (let k = 0; k < count; k++) {
              scanline[(x + k) * 4 + ch] = bytes[pos++]
            }
            x += count
          }
        }
      }
    } else {
      const need = width * 4
      if (pos + need > bytes.length) return null
      scanline.set(bytes.subarray(pos, pos + need))
      pos += need
    }

    const dstY = flipY ? height - 1 - y : y
    for (let x = 0; x < width; x++) {
      const dstX = flipX ? width - 1 - x : x
      const so = x * 4
      const e = scanline[so + 3]
      const dstO = (dstY * width + dstX) * 3
      if (e > 0) {
        const scale = Math.pow(2, e - 136) * invExp
        rgb[dstO] = Math.min(32, scanline[so] * scale)
        rgb[dstO + 1] = Math.min(32, scanline[so + 1] * scale)
        rgb[dstO + 2] = Math.min(32, scanline[so + 2] * scale)
      }
    }
  }

  // Locate dominant light direction in upper hemisphere for complementary direct specular highlight
  let peakLum = 0
  let peakDir: Vec3 = [0.58, 0.72, 0.38]
  let peakCol: Vec3 = [2.2, 2.1, 2.0]
  const stepY = Math.max(1, Math.floor(height / 32))
  const stepX = Math.max(1, Math.floor(width / 64))
  for (let y = 0; y < height; y += stepY) {
    const theta = ((y + 0.5) / height) * Math.PI
    const sinT = Math.sin(theta)
    const cosT = Math.cos(theta)
    for (let x = 0; x < width; x += stepX) {
      const o = (y * width + x) * 3
      const r = rgb[o]
      const g = rgb[o + 1]
      const b = rgb[o + 2]
      const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) * sinT
      if (lum > peakLum) {
        peakLum = lum
        const phi = ((x + 0.5) / width - 0.5) * Math.PI * 2
        peakDir = [Math.cos(phi) * sinT, cosT, Math.sin(phi) * sinT]
        const clampGain = Math.min(3.0, Math.max(0.45, Math.sqrt(Math.max(lum, 0.1)))) / Math.max(lum, 1e-4)
        peakCol = [
          Math.min(3.5, r * clampGain * sinT),
          Math.min(3.5, g * clampGain * sinT),
          Math.min(3.5, b * clampGain * sinT),
        ]
      }
    }
  }

  return { width, height, rgb, keyDir: peakDir, keyColor: peakCol }
}

function sampleEquirectHdr(hdr: DecodedEquirectHdr, dir: Vec3): Vec3 {
  const len = Math.hypot(dir[0], dir[1], dir[2]) || 1
  const dx = dir[0] / len
  const dy = Math.max(-1, Math.min(1, dir[1] / len))
  const dz = dir[2] / len
  const u = Math.atan2(dz, dx) / (Math.PI * 2) + 0.5
  const v = Math.acos(dy) / Math.PI
  const fx = ((u % 1) + 1) % 1 * hdr.width - 0.5
  const fy = Math.max(0, Math.min(1, v)) * hdr.height - 0.5
  const x0 = ((Math.floor(fx) % hdr.width) + hdr.width) % hdr.width
  const x1 = (x0 + 1) % hdr.width
  const y0 = Math.max(0, Math.min(hdr.height - 1, Math.floor(fy)))
  const y1 = Math.max(0, Math.min(hdr.height - 1, y0 + 1))
  const tx = fx - Math.floor(fx)
  const ty = fy - Math.floor(fy)

  const o00 = (y0 * hdr.width + x0) * 3
  const o10 = (y0 * hdr.width + x1) * 3
  const o01 = (y1 * hdr.width + x0) * 3
  const o11 = (y1 * hdr.width + x1) * 3
  const out: Vec3 = [0, 0, 0]
  for (let c = 0; c < 3; c++) {
    const top = hdr.rgb[o00 + c] + (hdr.rgb[o10 + c] - hdr.rgb[o00 + c]) * tx
    const bot = hdr.rgb[o01 + c] + (hdr.rgb[o11 + c] - hdr.rgb[o01 + c]) * tx
    out[c] = top + (bot - top) * ty
  }
  return out
}

export function bakePmremFromEquirectHdr(hdr: DecodedEquirectHdr): BakedPmremCubemap {
  return bakeCubemapFromEvaluator((dir) => sampleEquirectHdr(hdr, dir))
}

const pmremCache = new Map<ViewerEnvPreset, BakedPmremCubemap>()

export function getOrBakePmremCubemap(preset: ViewerEnvPreset): BakedPmremCubemap {
  const cached = pmremCache.get(preset)
  if (cached) return cached

  const recipe = ENV_RECIPES[preset]
  const baked = bakeCubemapFromEvaluator((dir) => evalEnvRadiance(recipe, dir))
  pmremCache.set(preset, baked)
  return baked
}

export function uploadBakedPmremToWebGL(
  gl: WebGL2RenderingContext,
  baked: BakedPmremCubemap,
): WebGLTexture | null {
  const tex = gl.createTexture()
  if (!tex) return null

  gl.bindTexture(gl.TEXTURE_CUBE_MAP, tex)
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, 0)
  for (let mip = 0; mip < PMREM_MIP_LEVELS; mip++) {
    const size = PMREM_BASE_SIZE >> mip
    for (let face = 0; face < 6; face++) {
      gl.texImage2D(
        gl.TEXTURE_CUBE_MAP_POSITIVE_X + face,
        mip,
        gl.RGBA8,
        size,
        size,
        0,
        gl.RGBA,
        gl.UNSIGNED_BYTE,
        baked.mips[mip][face],
      )
    }
  }
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_WRAP_R, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_BASE_LEVEL, 0)
  gl.texParameteri(gl.TEXTURE_CUBE_MAP, gl.TEXTURE_MAX_LEVEL, PMREM_MIP_LEVELS - 1)
  return tex
}

export function uploadPmremToWebGL(
  gl: WebGL2RenderingContext,
  preset: ViewerEnvPreset,
): WebGLTexture | null {
  return uploadBakedPmremToWebGL(gl, getOrBakePmremCubemap(preset))
}
