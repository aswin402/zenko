/**
 * Declarative descriptors and constants for Zenko's Zero-Dep Image & SVG Studio Inspector.
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens (zero scattered magic strings).
 */

export type BackdropMode = 'theme' | 'checker' | 'dark' | 'light'
export type ScopeMode = 'histogram' | 'parade' | 'vectorscope'
export type ChannelFilter = 'rgb' | 'r' | 'g' | 'b' | 'luma'
export type SvgViewMode = 'rendered' | 'wireframe' | 'bounds' | 'source'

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
  { id: 'parade', label: 'RGB Parade', shortLabel: 'Parade' },
  { id: 'vectorscope', label: 'CbCr Vectorscope', shortLabel: 'Vector' },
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
