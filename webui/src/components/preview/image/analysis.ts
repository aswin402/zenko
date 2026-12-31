/**
 * Pure-TypeScript Perceptual Color Math (sRGB -> Linear -> Oklab -> OkLCh), Live Canvas2D Scopes
 * (RGB Histogram, RGB Parade, Rec.709 CbCr Vectorscope), Channel Isolation, and DOM-based SVG
 * Wireframe / Bounds / Layer Tree analysis (zero external packages, zero regex).
 */

import {
  INSPECTOR_MAX_ANALYSIS_DIM,
  type ChannelFilter,
  type ImageAnalysisSummary,
  type MonitorOverlayMode,
  type NormalPreviewSource,
  type ParsedSvgInspection,
  type SampledPixelColor,
  type ScopeMode,
  type SvgLayerNode,
} from './types'

// ── Exact IEC sRGB -> Linear -> Oklab -> OkLCh Conversion ────────────────────

function srgbToLinear(u8: number): number {
  const c = Math.max(0, Math.min(1, u8 / 255))
  return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
}

export function rgbToOklch(r: number, g: number, b: number): [number, number, number] {
  const lr = srgbToLinear(r)
  const lg = srgbToLinear(g)
  const lb = srgbToLinear(b)

  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb)
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb)
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb)

  const okL = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s
  const okA = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const okB = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s

  const okC = Math.hypot(okA, okB)
  let okH = (Math.atan2(okB, okA) * 180) / Math.PI
  if (okH < 0) okH += 360
  return [okL, okC, okC < 1e-4 ? 0 : okH]
}

function toHex2(v: number): string {
  return Math.max(0, Math.min(255, Math.round(v)))
    .toString(16)
    .padStart(2, '0')
}

export function rgbaToSampledPixel(
  x: number,
  y: number,
  r: number,
  g: number,
  b: number,
  a: number,
): SampledPixelColor {
  const hex = a < 255 ? `#${toHex2(r)}${toHex2(g)}${toHex2(b)}${toHex2(a)}` : `#${toHex2(r)}${toHex2(g)}${toHex2(b)}`
  const rgbStr =
    a < 255 ? `rgba(${r}, ${g}, ${b}, ${(a / 255).toFixed(2)})` : `rgb(${r}, ${g}, ${b})`
  const [L, C, H] = rgbToOklch(r, g, b)
  const oklchStr = `oklch(${(L * 100).toFixed(1)}% ${C.toFixed(3)} ${Math.round(H)}°)`
  const luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  return { x, y, r, g, b, a, hex, rgbStr, oklchStr, luma }
}

// ── Offscreen Pixel Analysis & Live Scopes ───────────────────────────────────

export function analyzeImageElement(img: HTMLImageElement): ImageAnalysisSummary | null {
  const natW = img.naturalWidth
  const natH = img.naturalHeight
  if (!natW || !natH) return null

  const scale = Math.min(1, INSPECTOR_MAX_ANALYSIS_DIM / Math.max(natW, natH))
  const sw = Math.max(1, Math.round(natW * scale))
  const sh = Math.max(1, Math.round(natH * scale))

  const canvas = document.createElement('canvas')
  canvas.width = sw
  canvas.height = sh
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) return null

  try {
    ctx.drawImage(img, 0, 0, sw, sh)
    const data = ctx.getImageData(0, 0, sw, sh).data
    return analyzeRgbaBuffer(natW, natH, sw, sh, data)
  } catch {
    return null
  }
}

export function analyzeRgbaBuffer(
  naturalWidth: number,
  naturalHeight: number,
  sampleWidth: number,
  sampleHeight: number,
  pixels: Uint8ClampedArray,
): ImageAnalysisSummary {
  const histR = new Uint32Array(256)
  const histG = new Uint32Array(256)
  const histB = new Uint32Array(256)
  const histLuma = new Uint32Array(256)

  const total = Math.max(1, sampleWidth * sampleHeight)
  let blackClip = 0
  let whiteClip = 0
  let chromaSum = 0
  let opaqueCount = 0

  for (let i = 0; i < pixels.length; i += 4) {
    const r = pixels[i]
    const g = pixels[i + 1]
    const b = pixels[i + 2]
    const a = pixels[i + 3]
    if (a < 8) continue
    opaqueCount += 1

    histR[r] += 1
    histG[g] += 1
    histB[b] += 1
    const y = Math.min(255, Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b))
    histLuma[y] += 1

    if (r <= 2 && g <= 2 && b <= 2) blackClip += 1
    if (r >= 253 || g >= 253 || b >= 253) whiteClip += 1

    const maxC = Math.max(r, g, b)
    const minC = Math.min(r, g, b)
    chromaSum += (maxC - minC) / 255
  }

  const denom = Math.max(1, opaqueCount || total)
  const percentileLuma = (frac: number): number => {
    const target = Math.ceil(denom * frac)
    let acc = 0
    for (let b = 0; b < 256; b += 1) {
      acc += histLuma[b]
      if (acc >= target) return b
    }
    return 255
  }

  const p02 = Math.max(1e-4, srgbToLinear(percentileLuma(0.02)))
  const p98 = Math.max(p02, srgbToLinear(percentileLuma(0.98)))
  const dynamicRangeStops = Math.min(16, Math.max(0, Math.log2(p98 / p02)))

  return {
    naturalWidth,
    naturalHeight,
    sampleWidth,
    sampleHeight,
    histR,
    histG,
    histB,
    histLuma,
    clippedBlacksPct: Math.round((blackClip / denom) * 1000) / 10,
    clippedWhitesPct: Math.round((whiteClip / denom) * 1000) / 10,
    dynamicRangeStops: Math.round(dynamicRangeStops * 10) / 10,
    meanChroma: Math.round((chromaSum / denom) * 1000) / 1000,
    pixels,
  }
}

export function drawScopeCanvas(
  canvas: HTMLCanvasElement,
  analysis: ImageAnalysisSummary,
  mode: ScopeMode,
  accentHex: string,
  fgHex: string,
  borderHex: string,
): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const cssW = canvas.clientWidth || 260
  const cssH = canvas.clientHeight || 112
  const w = Math.max(120, Math.round(cssW * dpr))
  const h = Math.max(64, Math.round(cssH * dpr))
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w
    canvas.height = h
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return

  ctx.clearRect(0, 0, w, h)

  // Subtle graticule lines matching theme border
  ctx.strokeStyle = borderHex
  ctx.globalAlpha = 0.4
  ctx.lineWidth = Math.max(1, dpr * 0.75)
  for (let i = 1; i <= 3; i += 1) {
    const gy = Math.round((h * i) / 4) + 0.5
    ctx.beginPath()
    ctx.moveTo(0, gy)
    ctx.lineTo(w, gy)
    ctx.stroke()
  }
  ctx.globalAlpha = 1

  const scopeRenderers: Readonly<Record<ScopeMode, () => void>> = {
    histogram: () => drawHistogramScope(ctx, w, h, analysis, fgHex),
    waveform: () => drawLumaWaveformScope(ctx, w, h, analysis, accentHex, fgHex),
    parade: () => drawParadeScope(ctx, w, h, analysis, borderHex),
    vectorscope: () => drawVectorscope(ctx, w, h, analysis, accentHex, borderHex),
  }
  scopeRenderers[mode]()
}

function drawLumaWaveformScope(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  analysis: ImageAnalysisSummary,
  accentHex: string,
  fgHex: string,
): void {
  const sw = analysis.sampleWidth
  const sh = analysis.sampleHeight
  const px = analysis.pixels
  const total = sw * sh
  const step = Math.max(1, Math.floor(total / 14000))

  // IRE labels (100 / 75 / 50 / 25 / 0)
  ctx.fillStyle = fgHex
  ctx.globalAlpha = 0.45
  ctx.font = `${Math.max(8, Math.round(h * 0.085))}px ui-monospace, SFMono-Regular, Menlo, monospace`
  ctx.fillText('100', 3, 10)
  ctx.fillText('50', 3, h * 0.5 + 3)
  ctx.fillText('0', 3, h - 3)

  for (let idx = 0; idx < total; idx += step) {
    const o = idx * 4
    if (px[o + 3] < 16) continue
    const sx = idx % sw
    const luma = (0.2126 * px[o] + 0.7152 * px[o + 1] + 0.0722 * px[o + 2]) / 255
    const dx = (sx / Math.max(1, sw - 1)) * (w - 4) + 2
    const dy = h - 3 - luma * (h - 6)
    ctx.fillStyle = luma >= 0.94 || luma <= 0.03 ? accentHex : fgHex
    ctx.globalAlpha = luma >= 0.94 ? 0.55 : 0.24
    ctx.fillRect(dx, dy, 1.5, 1.5)
  }
  ctx.globalAlpha = 1
}

function drawHistogramScope(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  analysis: ImageAnalysisSummary,
  fgHex: string,
): void {
  // Use 98th percentile peak so extreme black/white borders don't crush midtone bars
  let peak = 1
  for (let i = 4; i < 252; i += 1) {
    const m = Math.max(analysis.histR[i], analysis.histG[i], analysis.histB[i], analysis.histLuma[i])
    if (m > peak) peak = m
  }
  if (peak <= 1) {
    for (let i = 0; i < 256; i += 1) {
      const m = Math.max(analysis.histR[i], analysis.histG[i], analysis.histB[i])
      if (m > peak) peak = m
    }
  }

  const drawCurve = (bins: Uint32Array, fillStyle: string, strokeStyle: string) => {
    ctx.beginPath()
    ctx.moveTo(0, h)
    for (let i = 0; i < 256; i += 1) {
      const x = (i / 255) * w
      const norm = Math.min(1, bins[i] / peak)
      const y = h - norm * (h - 6)
      ctx.lineTo(x, y)
    }
    ctx.lineTo(w, h)
    ctx.closePath()
    ctx.fillStyle = fillStyle
    ctx.fill()
    ctx.strokeStyle = strokeStyle
    ctx.lineWidth = 1.15
    ctx.stroke()
  }

  ctx.save()
  ctx.globalCompositeOperation = 'lighter'
  drawCurve(analysis.histR, 'rgba(235, 85, 70, 0.24)', 'rgba(235, 85, 70, 0.78)')
  drawCurve(analysis.histG, 'rgba(90, 215, 120, 0.22)', 'rgba(90, 215, 120, 0.75)')
  drawCurve(analysis.histB, 'rgba(95, 165, 245, 0.24)', 'rgba(95, 165, 245, 0.78)')
  ctx.restore()

  // Crisp luminance silhouette outline on top
  ctx.beginPath()
  for (let i = 0; i < 256; i += 1) {
    const x = (i / 255) * w
    const y = h - Math.min(1, analysis.histLuma[i] / peak) * (h - 6)
    if (i === 0) ctx.moveTo(x, y)
    else ctx.lineTo(x, y)
  }
  ctx.strokeStyle = fgHex
  ctx.globalAlpha = 0.72
  ctx.lineWidth = 1.25
  ctx.stroke()
  ctx.globalAlpha = 1
}

function drawParadeScope(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  analysis: ImageAnalysisSummary,
  borderHex: string,
): void {
  const sw = analysis.sampleWidth
  const sh = analysis.sampleHeight
  const px = analysis.pixels
  const third = w / 3

  // Divider lines between R | G | B panels
  ctx.strokeStyle = borderHex
  ctx.globalAlpha = 0.5
  ctx.beginPath()
  ctx.moveTo(third, 0)
  ctx.lineTo(third, h)
  ctx.moveTo(third * 2, 0)
  ctx.lineTo(third * 2, h)
  ctx.stroke()
  ctx.globalAlpha = 1

  const step = Math.max(1, Math.floor((sw * sh) / 9000))
  const channels: ReadonlyArray<{ offset: number; xBase: number; color: string }> = [
    { offset: 0, xBase: 0, color: 'rgba(235, 85, 70, 0.26)' },
    { offset: 1, xBase: third, color: 'rgba(90, 215, 120, 0.26)' },
    { offset: 2, xBase: third * 2, color: 'rgba(95, 165, 245, 0.28)' },
  ]

  for (const ch of channels) {
    ctx.fillStyle = ch.color
    for (let idx = 0; idx < sw * sh; idx += step) {
      const o = idx * 4
      if (px[o + 3] < 16) continue
      const sx = idx % sw
      const val = px[o + ch.offset] / 255
      const dx = ch.xBase + (sx / Math.max(1, sw - 1)) * (third - 2) + 1
      const dy = h - 2 - val * (h - 4)
      ctx.fillRect(dx, dy, 1.4, 1.4)
    }
  }
}

function drawVectorscope(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  analysis: ImageAnalysisSummary,
  accentHex: string,
  borderHex: string,
): void {
  const cx = w * 0.5
  const cy = h * 0.5
  const rad = Math.min(w, h) * 0.44

  // Circular graticule + center crosshair
  ctx.strokeStyle = borderHex
  ctx.globalAlpha = 0.65
  ctx.lineWidth = 1
  ctx.beginPath()
  ctx.arc(cx, cy, rad, 0, Math.PI * 2)
  ctx.stroke()
  ctx.beginPath()
  ctx.arc(cx, cy, rad * 0.5, 0, Math.PI * 2)
  ctx.stroke()
  ctx.beginPath()
  ctx.moveTo(cx - rad, cy)
  ctx.lineTo(cx + rad, cy)
  ctx.moveTo(cx, cy - rad)
  ctx.lineTo(cx, cy + rad)
  ctx.stroke()

  // Rec.709 Skin-Tone I-Line (123 deg in CbCr)
  ctx.strokeStyle = accentHex
  ctx.globalAlpha = 0.85
  ctx.beginPath()
  ctx.moveTo(cx, cy)
  ctx.lineTo(cx - 0.54 * rad, cy - 0.84 * rad)
  ctx.stroke()
  ctx.globalAlpha = 1

  const px = analysis.pixels
  const total = analysis.sampleWidth * analysis.sampleHeight
  const step = Math.max(1, Math.floor(total / 8000))

  for (let idx = 0; idx < total; idx += step) {
    const o = idx * 4
    if (px[o + 3] < 16) continue
    const r = px[o] / 255
    const g = px[o + 1] / 255
    const b = px[o + 2] / 255
    const cb = -0.1146 * r - 0.3854 * g + 0.5 * b
    const cr = 0.5 * r - 0.4542 * g - 0.0458 * b
    const dx = cx + cb * 2.0 * rad
    const dy = cy - cr * 2.0 * rad
    ctx.fillStyle = `rgba(${px[o]}, ${px[o + 1]}, ${px[o + 2]}, 0.38)`
    ctx.fillRect(dx, dy, 1.6, 1.6)
  }
}

/**
 * Parses a `#rrggbb` or `#rgb` CSS hex token into an `[r, g, b]` tuple for pixel-level overlays.
 */
function parseHexRgbTuple(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '')
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16)
    const g = parseInt(clean[1] + clean[1], 16)
    const b = parseInt(clean[2] + clean[2], 16)
    return Number.isFinite(r + g + b) ? [r, g, b] : [234, 88, 41]
  }
  if (clean.length >= 6) {
    const r = parseInt(clean.slice(0, 2), 16)
    const g = parseInt(clean.slice(2, 4), 16)
    const b = parseInt(clean.slice(4, 6), 16)
    return Number.isFinite(r + g + b) ? [r, g, b] : [234, 88, 41]
  }
  return [234, 88, 41]
}

/** Broadcast False-Color IRE exposure palette table (7 standard cinema IRE zones). */
const FALSE_COLOR_IRE_ZONES: ReadonlyArray<{ maxIre: number; rgb: readonly [number, number, number] }> = [
  { maxIre: 8, rgb: [92, 46, 178] },     // 0-3 IRE crushed shadow purple
  { maxIre: 38, rgb: [38, 102, 224] },   // 3-15 IRE deep shadow blue
  { maxIre: 108, rgb: [34, 178, 170] },  // 15-42 IRE low midtone cyan/teal
  { maxIre: 142, rgb: [72, 188, 86] },   // 42-56 IRE 18% middle gray green
  { maxIre: 184, rgb: [224, 146, 172] }, // 56-72 IRE skin-tone pink
  { maxIre: 235, rgb: [242, 196, 52] },  // 72-92 IRE high key amber
  { maxIre: 256, rgb: [236, 54, 48] },   // 92-100 IRE clipped highlight red
]

function lookupFalseColorIre(lumaByte: number): readonly [number, number, number] {
  for (const zone of FALSE_COLOR_IRE_ZONES) {
    if (lumaByte < zone.maxIre) return zone.rgb
  }
  return FALSE_COLOR_IRE_ZONES[FALSE_COLOR_IRE_ZONES.length - 1].rgb
}

/**
 * Shared Pro Studio Monitor Overlay renderer (`false_color` IRE exposure map, `zebra` 95% clip
 * hatch, and `focus_peaking` 3x3 Sobel edge highlight in the active theme's accent color).
 * Works cleanly on both `HTMLImageElement` and live `HTMLVideoElement` sources.
 */
export function renderMonitorOverlayCanvas(
  source: HTMLImageElement | HTMLVideoElement,
  canvas: HTMLCanvasElement,
  mode: MonitorOverlayMode,
  accentHex: string,
  maxDim: number = 960,
): boolean {
  if (mode === 'off') return false
  const srcW = source instanceof HTMLVideoElement ? source.videoWidth : source.naturalWidth
  const srcH = source instanceof HTMLVideoElement ? source.videoHeight : source.naturalHeight
  if (!srcW || !srcH) return false

  const scale = Math.min(1, maxDim / Math.max(srcW, srcH))
  const cw = Math.max(16, Math.round(srcW * scale))
  const ch = Math.max(16, Math.round(srcH * scale))
  if (canvas.width !== cw || canvas.height !== ch) {
    canvas.width = cw
    canvas.height = ch
  }
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) return false

  try {
    ctx.drawImage(source, 0, 0, cw, ch)
    const imgData = ctx.getImageData(0, 0, cw, ch)
    const d = imgData.data
    const [ar, ag, ab] = parseHexRgbTuple(accentHex)

    if (mode === 'false_color') {
      for (let i = 0; i < d.length; i += 4) {
        if (d[i + 3] < 8) continue
        const y = Math.round(0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2])
        const [fr, fg, fb] = lookupFalseColorIre(y)
        d[i] = fr
        d[i + 1] = fg
        d[i + 2] = fb
      }
      ctx.putImageData(imgData, 0, 0)
      return true
    }

    if (mode === 'zebra') {
      const thresh = 242 // ~95 IRE highlight clip warning
      for (let y = 0; y < ch; y += 1) {
        for (let x = 0; x < cw; x += 1) {
          const i = (y * cw + x) * 4
          if (d[i + 3] < 8) continue
          const lum = 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]
          if (lum >= thresh) {
            const stripe = ((x + y) >> 2) & 1
            if (stripe === 0) {
              d[i] = ar
              d[i + 1] = ag
              d[i + 2] = ab
            } else {
              d[i] = 18
              d[i + 1] = 18
              d[i + 2] = 22
            }
          }
        }
      }
      ctx.putImageData(imgData, 0, 0)
      return true
    }

    // `focus_peaking`: fast 3x3 Sobel gradient magnitude highlighting razor-sharp edges in accent color
    const luma = new Uint8Array(cw * ch)
    for (let idx = 0; idx < cw * ch; idx += 1) {
      const o = idx * 4
      luma[idx] = Math.round(0.2126 * d[o] + 0.7152 * d[o + 1] + 0.0722 * d[o + 2])
    }
    const edgeThreshold = 135
    for (let y = 1; y < ch - 1; y += 1) {
      const row = y * cw
      for (let x = 1; x < cw - 1; x += 1) {
        const idx = row + x
        const o = idx * 4
        if (d[o + 3] < 16) continue
        const tl = luma[idx - cw - 1]
        const tc = luma[idx - cw]
        const tr = luma[idx - cw + 1]
        const ml = luma[idx - 1]
        const mr = luma[idx + 1]
        const bl = luma[idx + cw - 1]
        const bc = luma[idx + cw]
        const br = luma[idx + cw + 1]
        const gx = -tl + tr - 2 * ml + 2 * mr - bl + br
        const gy = -tl - 2 * tc - tr + bl + 2 * bc + br
        const mag = Math.abs(gx) + Math.abs(gy)
        if (mag >= edgeThreshold) {
          const blend = Math.min(1, (mag - edgeThreshold) / 140)
          d[o] = Math.round(d[o] * (1 - blend) + ar * blend)
          d[o + 1] = Math.round(d[o + 1] * (1 - blend) + ag * blend)
          d[o + 2] = Math.round(d[o + 2] * (1 - blend) + ab * blend)
        } else {
          // Slightly dim background chroma so focus peaks pop crisply
          const yv = luma[idx]
          d[o] = Math.round(d[o] * 0.45 + yv * 0.35)
          d[o + 1] = Math.round(d[o + 1] * 0.45 + yv * 0.35)
          d[o + 2] = Math.round(d[o + 2] * 0.45 + yv * 0.35)
        }
      }
    }
    ctx.putImageData(imgData, 0, 0)
    return true
  } catch {
    return false
  }
}

/**
 * Renders a channel-isolated preview (`r`, `g`, `b`, or `luma`) onto a target canvas.
 */
export function renderChannelCanvas(
  img: HTMLImageElement,
  canvas: HTMLCanvasElement,
  channel: ChannelFilter,
): void {
  const w = img.naturalWidth
  const h = img.naturalHeight
  if (!w || !h) return
  const scale = Math.min(1, 1600 / Math.max(w, h))
  const cw = Math.max(1, Math.round(w * scale))
  const ch = Math.max(1, Math.round(h * scale))
  canvas.width = cw
  canvas.height = ch
  const ctx = canvas.getContext('2d', { willReadFrequently: true })
  if (!ctx) return
  try {
    ctx.drawImage(img, 0, 0, cw, ch)
    if (channel === 'rgb') return
    const imgData = ctx.getImageData(0, 0, cw, ch)
    const d = imgData.data
    for (let i = 0; i < d.length; i += 4) {
      const r = d[i]
      const g = d[i + 1]
      const b = d[i + 2]
      const v =
        channel === 'r'
          ? r
          : channel === 'g'
            ? g
            : channel === 'b'
              ? b
              : Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b)
      d[i] = v
      d[i + 1] = v
      d[i + 2] = v
    }
    ctx.putImageData(imgData, 0, 0)
  } catch {
    // Ignore tainted canvas cleanly
  }
}

// ── Interactive Tangent-Space Normal-Map & Height-to-Normal 60fps Lit Preview ─

export interface NormalFieldCache {
  width: number
  height: number
  /** Interleaved unit tangent-space normals `[nx, ny, nz]` per pixel (OpenGL Y+ basis). */
  normals: Float32Array
  key: string
}

/**
 * Extracts a bounded unit tangent-space normal field from an image once so interactive
 * pointer-drag relighting runs at 60fps with zero repeated `drawImage` / `getImageData` copies.
 * - `normal_map`: decodes RGB directly as `[0..255] -> [-1..1]` tangent normals.
 * - `height_map`: runs a periodic 3×3 Scharr derivative over luminance to preview height/albedo relief.
 */
export function extractNormalFieldFromImage(
  img: HTMLImageElement,
  source: NormalPreviewSource,
  strength: number,
  key: string,
  maxDim = 768,
): NormalFieldCache | null {
  const natW = img.naturalWidth
  const natH = img.naturalHeight
  if (!natW || !natH) return null

  const scale = Math.min(1, maxDim / Math.max(natW, natH))
  const w = Math.max(8, Math.round(natW * scale))
  const h = Math.max(8, Math.round(natH * scale))

  const offscreen = document.createElement('canvas')
  offscreen.width = w
  offscreen.height = h
  const ctx = offscreen.getContext('2d', { willReadFrequently: true })
  if (!ctx) return null

  let data: Uint8ClampedArray
  try {
    ctx.drawImage(img, 0, 0, w, h)
    data = ctx.getImageData(0, 0, w, h).data
  } catch {
    return null
  }

  const normals = new Float32Array(w * h * 3)

  if (source === 'normal_map') {
    for (let i = 0, n = w * h; i < n; i += 1) {
      const o = i * 4
      const nx = (data[o] / 255) * 2 - 1
      const ny = (data[o + 1] / 255) * 2 - 1
      const nz = Math.max(0.05, (data[o + 2] / 255) * 2 - 1)
      const invLen = 1 / Math.hypot(nx, ny, nz)
      const no = i * 3
      normals[no] = nx * invLen
      normals[no + 1] = ny * invLen
      normals[no + 2] = nz * invLen
    }
    return { width: w, height: h, normals, key }
  }

  // Height -> Normal via periodic 3x3 Scharr kernel
  const lum = new Float32Array(w * h)
  for (let i = 0, n = w * h; i < n; i += 1) {
    const o = i * 4
    lum[i] = (0.2126 * data[o] + 0.7152 * data[o + 1] + 0.0722 * data[o + 2]) / 255
  }
  const s = Math.max(0.25, Math.min(12, strength)) / 16
  for (let y = 0; y < h; y += 1) {
    const ym = (y + h - 1) % h
    const yp = (y + 1) % h
    const r0 = ym * w
    const r1 = y * w
    const r2 = yp * w
    for (let x = 0; x < w; x += 1) {
      const xm = (x + w - 1) % w
      const xp = (x + 1) % w
      const tl = lum[r0 + xm]
      const tc = lum[r0 + x]
      const tr = lum[r0 + xp]
      const ml = lum[r1 + xm]
      const mr = lum[r1 + xp]
      const bl = lum[r2 + xm]
      const bc = lum[r2 + x]
      const br = lum[r2 + xp]
      const dx = (-3 * tl + 3 * tr - 10 * ml + 10 * mr - 3 * bl + 3 * br) * s
      const dy = (-3 * tl - 10 * tc - 3 * tr + 3 * bl + 10 * bc + 3 * br) * s
      const nx = -dx
      const ny = dy
      const nz = 1.0
      const invLen = 1 / Math.hypot(nx, ny, nz)
      const no = (r1 + x) * 3
      normals[no] = nx * invLen
      normals[no + 1] = ny * invLen
      normals[no + 2] = nz * invLen
    }
  }
  return { width: w, height: h, normals, key }
}

/**
 * Renders live GGX/Blinn-Phong relighted shading from a cached normal field onto a target 2D canvas.
 */
export function renderNormalLitFromField(
  field: NormalFieldCache,
  canvas: HTMLCanvasElement,
  lightX: number,
  lightY: number,
  roughness: number,
  directxY: boolean,
): void {
  const { width, height, normals } = field
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width
    canvas.height = height
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return

  const imgData = ctx.createImageData(width, height)
  const out = imgData.data

  // Directional light L & half-vector H for viewer V = (0, 0, 1)
  const lz = 0.72
  const lInv = 1 / Math.hypot(lightX, lightY, lz)
  const lx = lightX * lInv
  const ly = -lightY * lInv // Canvas screen-down Y -> OpenGL Y-up
  const lzn = lz * lInv

  const hx0 = lx
  const hy0 = ly
  const hz0 = lzn + 1.0
  const hInv = 1 / Math.hypot(hx0, hy0, hz0)
  const hx = hx0 * hInv
  const hy = hy0 * hInv
  const hz = hz0 * hInv

  const rClamped = Math.max(0.08, Math.min(0.95, roughness))
  const specExp = Math.max(4, Math.pow(2, (1 - rClamped) * 7.5 + 1.5))
  const specGain = (1.15 - rClamped * 0.85) * 0.85
  const ySign = directxY ? -1 : 1
  const invGamma = 1 / 2.2

  for (let i = 0, n = width * height; i < n; i += 1) {
    const no = i * 3
    const nx = normals[no]
    const ny = normals[no + 1] * ySign
    const nz = normals[no + 2]

    const ndl = Math.max(0, nx * lx + ny * ly + nz * lzn)
    const ndh = Math.max(0, nx * hx + ny * hy + nz * hz)
    const spec = Math.pow(ndh, specExp) * specGain * (ndl > 0 ? 1 : 0)

    // Neutral studio clay base (0.38 linear) + subtle cool sky/ground hemisphere ambient
    const hemi = 0.5 + 0.5 * ny
    const ambR = 0.055 + 0.045 * hemi
    const ambG = 0.058 + 0.05 * hemi
    const ambB = 0.068 + 0.062 * hemi

    const linR = Math.min(1, ambR + 0.52 * ndl + spec)
    const linG = Math.min(1, ambG + 0.5 * ndl + spec * 0.96)
    const linB = Math.min(1, ambB + 0.48 * ndl + spec * 0.92)

    const o = i * 4
    out[o] = Math.round(Math.pow(linR, invGamma) * 255)
    out[o + 1] = Math.round(Math.pow(linG, invGamma) * 255)
    out[o + 2] = Math.round(Math.pow(linB, invGamma) * 255)
    out[o + 3] = 255
  }

  ctx.putImageData(imgData, 0, 0)
}

// ── Zero-Regex Pure-DOM SVG Analyzer & Wireframe / Layer Visibility Compiler ─

const DRAWABLE_SVG_TAGS: ReadonlySet<string> = new Set([
  'g',
  'path',
  'rect',
  'circle',
  'ellipse',
  'line',
  'polyline',
  'polygon',
  'text',
  'image',
  'use',
])

const SKIP_SVG_TAGS: ReadonlySet<string> = new Set([
  'defs',
  'style',
  'title',
  'desc',
  'metadata',
  'lineargradient',
  'radialgradient',
  'clippath',
  'mask',
  'filter',
  'pattern',
  'symbol',
  'script',
])

function normalizeSwatchColor(raw: string | null): string | null {
  if (!raw) return null
  const trimmed = raw.trim()
  if (
    !trimmed ||
    trimmed === 'none' ||
    trimmed === 'transparent' ||
    trimmed === 'currentColor' ||
    trimmed.startsWith('url(')
  ) {
    return null
  }
  return trimmed
}

const BLOCKED_SVG_ELEMENTS = new Set([
  'script',
  'foreignobject',
  'iframe',
  'object',
  'embed',
  'applet',
  'meta',
  'link',
  'base',
])

const URL_BEARING_SVG_ATTRS = new Set([
  'href',
  'xlink:href',
  'src',
  'action',
  'formaction',
])

const BLOCKED_URI_SCHEMES = ['javascript:', 'vbscript:', 'data:text/html', 'data:application/']

function isUnsafeSvgUri(raw: string): boolean {
  // Strip ASCII control characters and whitespace before checking scheme prefix.
  let normalized = ''
  for (let i = 0; i < raw.length; i++) {
    const code = raw.charCodeAt(i)
    if (code > 32 && code !== 127) {
      normalized += raw[i].toLowerCase()
    }
  }
  return BLOCKED_URI_SCHEMES.some((scheme) => normalized.startsWith(scheme))
}

function sanitizeSvgTree(root: Element): void {
  const stack: Element[] = [root]
  while (stack.length > 0) {
    const el = stack.pop()
    if (!el) continue
    const tag = (el.tagName.toLowerCase().split(':').pop() || el.tagName.toLowerCase()).trim()
    if (el !== root && BLOCKED_SVG_ELEMENTS.has(tag)) {
      el.remove()
      continue
    }
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name.toLowerCase().trim()
      if (name.startsWith('on')) {
        el.removeAttribute(attr.name)
        continue
      }
      if (URL_BEARING_SVG_ATTRS.has(name) && isUnsafeSvgUri(attr.value)) {
        el.removeAttribute(attr.name)
        continue
      }
      if (name === 'style') {
        const lower = attr.value.toLowerCase()
        if (lower.includes('javascript:') || lower.includes('expression(')) {
          el.removeAttribute(attr.name)
        }
      }
    }
    for (const child of Array.from(el.children)) {
      stack.push(child)
    }
  }
}

export function parseSvgForInspection(svgText: string): ParsedSvgInspection | null {
  if (typeof DOMParser === 'undefined' || !svgText.trim()) return null
  try {
    const parser = new DOMParser()
    const doc = parser.parseFromString(svgText, 'image/svg+xml')
    const svgEl = doc.querySelector('svg')
    if (!svgEl) return null

    // Strip active elements (<script>, <foreignObject>, etc.), all inline `on*` handlers,
    // and javascript:/vbscript:/data:text/html URIs defensively before inline DOM inspection.
    sanitizeSvgTree(svgEl)

    let totalElements = 0
    let pathCount = 0
    let gradientCount = 0
    let filterCount = 0
    let clipOrMaskCount = 0
    const paletteSet = new Set<string>()
    const layers: SvgLayerNode[] = []

    const walk = (el: Element, depth: number) => {
      const tag = el.tagName.toLowerCase().split(':').pop() || el.tagName.toLowerCase()
      totalElements += 1

      if (tag === 'path') pathCount += 1
      else if (tag === 'lineargradient' || tag === 'radialgradient') gradientCount += 1
      else if (tag === 'filter') filterCount += 1
      else if (tag === 'clippath' || tag === 'mask') clipOrMaskCount += 1

      const fill = normalizeSwatchColor(el.getAttribute('fill'))
      const stroke = normalizeSwatchColor(el.getAttribute('stroke'))
      const stopColor = normalizeSwatchColor(el.getAttribute('stop-color'))
      if (fill && paletteSet.size < 16) paletteSet.add(fill)
      if (stroke && paletteSet.size < 16) paletteSet.add(stroke)
      if (stopColor && paletteSet.size < 16) paletteSet.add(stopColor)

      if (depth > 0 && !SKIP_SVG_TAGS.has(tag) && DRAWABLE_SVG_TAGS.has(tag) && layers.length < 180) {
        const idx = layers.length
        el.setAttribute('data-z-layer', String(idx))
        const id = el.getAttribute('id')
        const textHint = tag === 'text' ? (el.textContent || '').trim().slice(0, 22) : ''
        const label = id
          ? `#${id}`
          : textHint
            ? `${tag} "${textHint}"`
            : `${tag} #${idx + 1}`
        layers.push({
          index: idx,
          id,
          tag,
          label,
          depth: Math.min(depth - 1, 5),
          fill,
          stroke,
        })
      }

      if (SKIP_SVG_TAGS.has(tag)) {
        // Still scan children of <defs> for gradient/filter counts and stop colors
        for (const ch of Array.from(el.children)) {
          walk(ch, depth + 1)
        }
        return
      }
      for (const ch of Array.from(el.children)) {
        walk(ch, depth + 1)
      }
    }

    walk(svgEl, 0)

    // Ensure scalable width/height inside inspector container
    if (!svgEl.getAttribute('viewBox')) {
      const w = parseFloat(svgEl.getAttribute('width') || '') || 512
      const h = parseFloat(svgEl.getAttribute('height') || '') || 512
      svgEl.setAttribute('viewBox', `0 0 ${w} ${h}`)
    }
    svgEl.setAttribute('width', '100%')
    svgEl.setAttribute('height', '100%')

    const serializer = new XMLSerializer()
    const annotatedSvg = serializer.serializeToString(svgEl)

    return {
      viewBox: svgEl.getAttribute('viewBox'),
      widthAttr: svgEl.getAttribute('width'),
      heightAttr: svgEl.getAttribute('height'),
      totalElements,
      pathCount,
      gradientCount,
      filterCount,
      clipOrMaskCount,
      palette: Array.from(paletteSet),
      layers,
      annotatedSvg,
    }
  } catch {
    return null
  }
}
