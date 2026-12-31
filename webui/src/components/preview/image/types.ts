/**
 * Declarative descriptors and constants for Zenko's Zero-Dep Image & SVG Studio Inspector.
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens (zero scattered magic strings).
 */

export type BackdropMode = 'theme' | 'checker' | 'dark' | 'light'
export type ScopeMode = 'histogram' | 'waveform' | 'parade' | 'vectorscope'
export type MonitorOverlayMode = 'off' | 'false_color' | 'zebra' | 'focus_peaking'
export type ChannelFilter = 'rgb' | 'r' | 'g' | 'b' | 'luma'
export type SvgViewMode = 'rendered' | 'wireframe' | 'bounds' | 'source'
export type NormalPreviewSource = 'normal_map' | 'height_map'

export interface NormalLitSettings {
  source: NormalPreviewSource
  directxY: boolean
  roughness: number
  strength: number
  lightX: number
  lightY: number
}

export const DEFAULT_NORMAL_LIT_SETTINGS: Readonly<NormalLitSettings> = {
  source: 'normal_map',
  directxY: false,
  roughness: 0.28,
  strength: 3.2,
  lightX: 0.45,
  lightY: -0.45,
}

export interface MonitorOverlayDescriptor {
  id: MonitorOverlayMode
  label: string
  shortLabel: string
}

export interface ZStudioPresetDescriptor {
  id: string
  label: string
}

export interface LiveDarkroomParams {
  exposure: number
  contrast: number
  highlights: number
  shadows: number
  whites: number
  blacks: number
  temperature: number
  tint: number
  vibrance: number
  saturation: number
  clarity: number
  dehaze: number
  preset: string
  lut_strength: number
  auto_levels: boolean
  remove_bg: boolean
  bit_depth: 8 | 16
}

export type NumericDarkroomKey =
  | 'exposure'
  | 'contrast'
  | 'highlights'
  | 'shadows'
  | 'whites'
  | 'blacks'
  | 'temperature'
  | 'tint'
  | 'vibrance'
  | 'saturation'
  | 'clarity'
  | 'dehaze'

export interface DarkroomSliderDescriptor {
  key: NumericDarkroomKey
  label: string
  min: number
  max: number
  step: number
  format: (v: number) => string
}

export const DEFAULT_LIVE_DARKROOM_PARAMS: LiveDarkroomParams = {
  exposure: 0,
  contrast: 0,
  highlights: 0,
  shadows: 0,
  whites: 0,
  blacks: 0,
  temperature: 0,
  tint: 0,
  vibrance: 0,
  saturation: 0,
  clarity: 0,
  dehaze: 0,
  preset: '',
  lut_strength: 1,
  auto_levels: false,
  remove_bg: false,
  bit_depth: 8,
}

export const LIVE_DARKROOM_SLIDERS: readonly DarkroomSliderDescriptor[] = [
  { key: 'exposure', label: 'Exposure', min: -2.0, max: 2.0, step: 0.05, format: (v) => `${v >= 0 ? '+' : ''}${v.toFixed(2)} EV` },
  { key: 'contrast', label: 'Contrast', min: -0.8, max: 0.8, step: 0.02, format: (v) => `${Math.round(v * 100)}` },
  { key: 'highlights', label: 'Highlights', min: -1.0, max: 1.0, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
  { key: 'shadows', label: 'Shadows', min: -1.0, max: 1.0, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
  { key: 'whites', label: 'Whites', min: -1.0, max: 1.0, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
  { key: 'blacks', label: 'Blacks', min: -1.0, max: 1.0, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
  { key: 'temperature', label: 'Temp', min: -0.8, max: 0.8, step: 0.02, format: (v) => `${Math.round(v * 100)}` },
  { key: 'tint', label: 'Tint', min: -0.8, max: 0.8, step: 0.02, format: (v) => `${Math.round(v * 100)}` },
  { key: 'vibrance', label: 'Vibrance', min: -1.0, max: 1.2, step: 0.02, format: (v) => `${Math.round(v * 100)}` },
  { key: 'saturation', label: 'Saturation', min: -1.0, max: 1.0, step: 0.02, format: (v) => `${Math.round(v * 100)}` },
  { key: 'clarity', label: 'Clarity', min: -0.8, max: 0.8, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
  { key: 'dehaze', label: 'Dehaze', min: -0.8, max: 0.8, step: 0.05, format: (v) => `${Math.round(v * 100)}` },
]

export function isDarkroomModified(p: LiveDarkroomParams): boolean {
  return (
    Math.abs(p.exposure) > 1e-3 ||
    Math.abs(p.contrast) > 1e-3 ||
    Math.abs(p.highlights) > 1e-3 ||
    Math.abs(p.shadows) > 1e-3 ||
    Math.abs(p.whites) > 1e-3 ||
    Math.abs(p.blacks) > 1e-3 ||
    Math.abs(p.temperature) > 1e-3 ||
    Math.abs(p.tint) > 1e-3 ||
    Math.abs(p.vibrance) > 1e-3 ||
    Math.abs(p.saturation) > 1e-3 ||
    Math.abs(p.clarity) > 1e-3 ||
    Math.abs(p.dehaze) > 1e-3 ||
    p.preset.trim().length > 0 ||
    p.auto_levels ||
    p.remove_bg
  )
}

/** Converts live darkroom sliders into canonical ZStudio `PhotoOp[]` JSON for `.zstudio.json` persistence. */
export function buildPhotoOpsFromDarkroom(p: LiveDarkroomParams): Record<string, unknown>[] {
  const ops: Record<string, unknown>[] = []
  if (p.auto_levels) {
    ops.push({ op: 'auto_levels', clip_percent: 0.01 })
  }
  if (
    Math.abs(p.exposure) > 1e-3 ||
    Math.abs(p.contrast) > 1e-3 ||
    Math.abs(p.saturation) > 1e-3 ||
    Math.abs(p.vibrance) > 1e-3 ||
    Math.abs(p.temperature) > 1e-3 ||
    Math.abs(p.tint) > 1e-3
  ) {
    ops.push({
      op: 'adjust',
      exposure: p.exposure,
      brightness: 0,
      contrast: p.contrast,
      saturation: p.saturation,
      vibrance: p.vibrance,
      temperature: p.temperature,
      tint: p.tint,
      gamma: 1,
      hue_deg: 0,
    })
  }
  if (
    Math.abs(p.highlights) > 1e-3 ||
    Math.abs(p.shadows) > 1e-3 ||
    Math.abs(p.whites) > 1e-3 ||
    Math.abs(p.blacks) > 1e-3
  ) {
    ops.push({
      op: 'tone_recovery',
      highlights: p.highlights,
      shadows: p.shadows,
      whites: p.whites,
      blacks: p.blacks,
    })
  }
  if (Math.abs(p.clarity) > 1e-3 || Math.abs(p.dehaze) > 1e-3) {
    ops.push({
      op: 'clarity_dehaze',
      clarity: p.clarity,
      texture: 0,
      dehaze: p.dehaze,
      radius: 10,
    })
  }
  if (p.preset.trim().length > 0) {
    ops.push({
      op: 'color_grade',
      lift: [0, 0, 0],
      gamma: [0, 0, 0],
      gain: [0, 0, 0],
      preset: p.preset.trim(),
      strength: p.lut_strength,
    })
  }
  if (p.remove_bg) {
    ops.push({ op: 'smart_cutout', mode: 'subject' })
  }
  return ops
}

/** Hydrates darkroom sliders deterministically from persisted `PhotoOp[]` JSON inside `.zstudio.json`. */
export function parseDarkroomFromPhotoOps(
  ops: readonly Record<string, unknown>[],
  bitDepth16 = false,
): LiveDarkroomParams {
  const out: LiveDarkroomParams = {
    ...DEFAULT_LIVE_DARKROOM_PARAMS,
    bit_depth: bitDepth16 ? 16 : 8,
  }
  for (const item of ops) {
    const kind = typeof item.op === 'string' ? item.op : ''
    if (kind === 'auto_levels') out.auto_levels = true
    else if (kind === 'smart_cutout') out.remove_bg = true
    else if (kind === 'adjust') {
      if (typeof item.exposure === 'number') out.exposure = item.exposure
      if (typeof item.contrast === 'number') out.contrast = item.contrast
      if (typeof item.saturation === 'number') out.saturation = item.saturation
      if (typeof item.vibrance === 'number') out.vibrance = item.vibrance
      if (typeof item.temperature === 'number') out.temperature = item.temperature
      if (typeof item.tint === 'number') out.tint = item.tint
    } else if (kind === 'tone_recovery') {
      const spec = (item.spec && typeof item.spec === 'object' ? item.spec : item) as Record<string, unknown>
      if (typeof spec.highlights === 'number') out.highlights = spec.highlights
      if (typeof spec.shadows === 'number') out.shadows = spec.shadows
      if (typeof spec.whites === 'number') out.whites = spec.whites
      if (typeof spec.blacks === 'number') out.blacks = spec.blacks
    } else if (kind === 'clarity_dehaze') {
      if (typeof item.clarity === 'number') out.clarity = item.clarity
      if (typeof item.dehaze === 'number') out.dehaze = item.dehaze
    } else if (kind === 'color_grade') {
      if (typeof item.preset === 'string') out.preset = item.preset
      if (typeof item.strength === 'number') out.lut_strength = item.strength
    }
  }
  return out
}

export interface BackdropDescriptor {
  id: BackdropMode
  label: string
  shortLabel: string
}

export interface ScopeModeDescriptor {
  id: ScopeMode
  label: string
  shortLabel: string
}

export interface ChannelDescriptor {
  id: ChannelFilter
  label: string
}

export interface SvgViewDescriptor {
  id: SvgViewMode
  label: string
}

export const BACKDROP_DESCRIPTORS: readonly BackdropDescriptor[] = [
  { id: 'theme', label: 'Theme Surface', shortLabel: 'Theme' },
  { id: 'checker', label: 'Transparency Grid', shortLabel: 'Grid' },
  { id: 'dark', label: 'Matte Black', shortLabel: 'Dark' },
  { id: 'light', label: 'Paper Light', shortLabel: 'Light' },
]

export const SCOPE_MODE_DESCRIPTORS: readonly ScopeModeDescriptor[] = [
  { id: 'histogram', label: 'RGB Histogram', shortLabel: 'Hist' },
  { id: 'waveform', label: 'Luma Waveform (IRE)', shortLabel: 'Wave' },
  { id: 'parade', label: 'RGB Parade', shortLabel: 'Parade' },
  { id: 'vectorscope', label: 'CbCr Vectorscope', shortLabel: 'Vector' },
]

export const MONITOR_OVERLAY_DESCRIPTORS: readonly MonitorOverlayDescriptor[] = [
  { id: 'off', label: 'Clean Monitor', shortLabel: 'Off' },
  { id: 'false_color', label: 'False Color (IRE Exposure)', shortLabel: 'IRE' },
  { id: 'zebra', label: 'Zebra 95% (Clip Warning)', shortLabel: 'Zebra' },
  { id: 'focus_peaking', label: 'Focus Peaking (Sobel)', shortLabel: 'Peak' },
]

export const CHANNEL_DESCRIPTORS: readonly ChannelDescriptor[] = [
  { id: 'rgb', label: 'RGB' },
  { id: 'r', label: 'R' },
  { id: 'g', label: 'G' },
  { id: 'b', label: 'B' },
  { id: 'luma', label: 'Y' },
]

export const SVG_VIEW_DESCRIPTORS: readonly SvgViewDescriptor[] = [
  { id: 'rendered', label: 'Render' },
  { id: 'wireframe', label: 'Wire' },
  { id: 'bounds', label: 'Bounds' },
  { id: 'source', label: 'Source' },
]

export interface SampledPixelColor {
  x: number
  y: number
  r: number
  g: number
  b: number
  a: number
  hex: string
  rgbStr: string
  oklchStr: string
  luma: number
}

export interface ImageAnalysisSummary {
  naturalWidth: number
  naturalHeight: number
  sampleWidth: number
  sampleHeight: number
  histR: Uint32Array
  histG: Uint32Array
  histB: Uint32Array
  histLuma: Uint32Array
  clippedBlacksPct: number
  clippedWhitesPct: number
  dynamicRangeStops: number
  meanChroma: number
  pixels: Uint8ClampedArray
}

export interface SvgLayerNode {
  index: number
  id: string | null
  tag: string
  label: string
  depth: number
  fill: string | null
  stroke: string | null
}

export interface ParsedSvgInspection {
  viewBox: string | null
  widthAttr: string | null
  heightAttr: string | null
  totalElements: number
  pathCount: number
  gradientCount: number
  filterCount: number
  clipOrMaskCount: number
  palette: string[]
  layers: SvgLayerNode[]
  annotatedSvg: string
}

export interface ImageCompareCandidate {
  id: string
  title: string
  src: string
  ext: string
}

export const INSPECTOR_MIN_ZOOM = 0.1
export const INSPECTOR_MAX_ZOOM = 16
export const INSPECTOR_ZOOM_STEP = 1.25
export const INSPECTOR_PIXELATED_THRESHOLD = 3.0
export const INSPECTOR_LOUPE_CELLS = 9
export const INSPECTOR_MAX_ANALYSIS_DIM = 320
export const INSPECTOR_MAX_SWATCHES = 8
