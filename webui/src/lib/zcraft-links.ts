/**
 * Centralized declarative ZCraft local/vault file-link classifier, URL builder, and
 * loopback-safe desktop opener helpers shared across Markdown links and Chat output cards.
 */

export const ZCRAFT_API = {
  file: '/api/zcraft/file',
  inspect: '/api/zcraft/inspect',
  preview: '/api/zcraft/preview',
  qa: '/api/zcraft/qa',
  meta: '/api/zcraft/meta',
  open: '/api/zcraft/open',
  destinations: '/api/zcraft/destinations',
  copy: '/api/zcraft/copy',
  quickOp: '/api/zcraft/quick-op',
  templates: '/api/zcraft/templates',
  fromTemplate: '/api/zcraft/from-template',
} as const

export const ZSTUDIO_API = {
  presets: '/api/zstudio/presets',
  photoGrade: '/api/zstudio/photo-grade',
  videoCuts: '/api/zstudio/video-cuts',
  videoTrim: '/api/zstudio/video-trim',
  materialPresets: '/api/zstudio/material/presets',
  materialPreviewGlb: '/api/zstudio/material/preview-glb',
  projectGet: '/api/zstudio/project',
  projectSave: '/api/zstudio/project/save',
  projectHistory: '/api/zstudio/project/history',
  projectPreview: '/api/zstudio/project/preview',
  projectRender: '/api/zstudio/project/render',
} as const

export const ZENKO_BROWSER_API = {
  open: '/api/browser/open',
} as const

export const PREVIEW_MAX_PAGE = 50
export const MAX_RAW_PREVIEW_BYTES = 1024 * 1024

export const ZCRAFT_PREVIEWABLE_EXTS: ReadonlySet<string> = new Set([
  'pdf',
  'docx',
  'xlsx',
  'pptx',
])

/**
 * Adaptive preview DPI tuned per document format:
 * - Widescreen slides (`13.33"x7.5"` = `960x540 pt`): `100 DPI` renders `1333x750` (2x Retina-sharp
 *   inside the split preview pane while cutting CPU raster pixels by >2x vs `144 DPI`).
 * - Portrait print docs (`8.5"x11"`): `112 DPI` renders crisp `952x1232` pages.
 */
const PREVIEW_DPI_BY_EXT: Readonly<Record<string, number>> = {
  pptx: 100,
  ppt: 100,
  odp: 100,
  pdf: 112,
  docx: 112,
  xlsx: 112,
}

const DEFAULT_PREVIEW_DPI = 108

export function getPreviewDpiForExt(ext: string): number {
  return PREVIEW_DPI_BY_EXT[ext.trim().toLowerCase()] ?? DEFAULT_PREVIEW_DPI
}

export const LOCAL_DOWNLOADABLE_FILE_EXTS: ReadonlySet<string> = new Set([
  'pdf',
  'docx',
  'doc',
  'odt',
  'rtf',
  'xlsx',
  'xls',
  'ods',
  'csv',
  'pptx',
  'ppt',
  'odp',
  'zip',
  'epub',
  'ipynb',
  'md',
  'markdown',
  'txt',
  'json',
  'yaml',
  'yml',
  'toml',
  'xml',
  'html',
  'svg',
  'png',
  'jpg',
  'jpeg',
  'webp',
  'gif',
  'apng',
  'tif',
  'tiff',
  'dng',
  'hdr',
  'cube',
  'mp3',
  'wav',
  'ogg',
  'opus',
  'flac',
  'm4a',
  'aac',
  'mp4',
  'm4v',
  'webm',
  'mov',
  'mkv',
  'otio',
  'edl',
  'fcpxml',
  'srt',
  'vtt',
  'glb',
  'gltf',
  'obj',
  'mtl',
  'mtlx',
  'stl',
  '3mf',
  'blend',
  'blend1',
  'blend2',
])

/** File extensions recognized by the `+` quick-open bar so root filenames like `report.pdf` or `main.rs` open as files instead of `https://...`. */
export const KNOWN_QUICK_OPEN_FILE_EXTS: ReadonlySet<string> = new Set([
  ...LOCAL_DOWNLOADABLE_FILE_EXTS,
  'rs',
  'ts',
  'tsx',
  'js',
  'jsx',
  'mjs',
  'cjs',
  'py',
  'go',
  'java',
  'kt',
  'c',
  'cpp',
  'h',
  'hpp',
  'cs',
  'rb',
  'php',
  'sh',
  'bash',
  'zsh',
  'sql',
  'css',
  'scss',
  'tex',
  'eml',
  'rss',
  'atom',
  'log',
  'env',
  'lock',
])

const ZCRAFT_ACTION_ALIASES: Readonly<Record<string, string>> = {
  pdf: 'create_pdf',
  make_pdf: 'create_pdf',
  generate_pdf: 'create_pdf',
  docx: 'create_docx',
  word: 'create_docx',
  create_word: 'create_docx',
  xlsx: 'create_xlsx',
  excel: 'create_xlsx',
  sheet: 'create_xlsx',
  spreadsheet: 'create_xlsx',
  pptx: 'create_pptx',
  ppt: 'create_pptx',
  deck: 'create_pptx',
  slides: 'create_pptx',
  presentation: 'create_pptx',
  redline: 'redline_docx',
  review: 'review_docx',
  merge: 'merge_pdf',
  split: 'split_pdf',
  compress: 'compress_pdf',
  watermark: 'watermark_pdf',
  redact: 'redact_pdf',
  stamp: 'stamp_pdf',
  sanitize: 'sanitize_pdf',
  protect: 'protect_pdf',
  unlock: 'unlock_pdf',
  annotate: 'annotate_pdf',
  export: 'convert',
  pivot: 'pivot_xlsx',
  transform: 'transform_xlsx',
  image: 'create_image',
  png: 'create_image',
  webp: 'create_image',
  photo_edit: 'edit_image',
  filter_image: 'edit_image',
  grade_image: 'edit_image',
  retouch: 'edit_image',
  project: 'patch_project',
  studio_project: 'patch_project',
  edit_project: 'patch_project',
  undo_project: 'patch_project',
  redo_project: 'patch_project',
  svg: 'create_svg',
  diagram: 'create_diagram',
  flowchart: 'create_diagram',
  architecture: 'create_diagram',
  sequence: 'create_diagram',
  erd: 'create_diagram',
  mindmap: 'create_diagram',
  template: 'render_template',
  card: 'render_template',
  animate: 'create_animation',
  animation: 'create_animation',
  gif: 'create_animation',
  apng: 'create_animation',
  motion: 'create_animation',
  storyboard: 'render_storyboard',
  contact_sheet: 'render_storyboard',
  video: 'create_video',
  mp4: 'create_video',
  webm: 'create_video',
  video_edit: 'edit_video',
  nle: 'edit_video',
  trim_video: 'edit_video',
  stitch_video: 'edit_video',
  grade_video: 'edit_video',
  export_otio: 'edit_video',
  pptx_to_video: 'deck_to_video',
  slides_to_video: 'deck_to_video',
  pdf_to_video: 'deck_to_video',
  md_to_video: 'deck_to_video',
  recipe: 'render_recipe',
  html: 'render_html',
  html_to_image: 'render_html',
  html_to_video: 'render_html',
  html_to_svg: 'render_html',
  snapshot: 'snapshot_frames',
  snapshots: 'snapshot_frames',
  compare: 'compare_renders',
  url_to_video: 'website_to_video',
  capture_to_video: 'website_to_video',
  plot: 'visualize',
  chart: 'visualize',
  dashboard: 'visualize',
  kpi_dashboard: 'visualize',
  report: 'build_report',
  bi_report: 'build_report',
  executive_report: 'build_report',
}

export function normalizeZCraftAction(raw: string): string {
  const low = raw.trim().toLowerCase()
  return ZCRAFT_ACTION_ALIASES[low] ?? low
}

/** ZCraft tool actions that create or update a downloadable/viewable output document. */
export const ZCRAFT_OUTPUT_ACTIONS: ReadonlySet<string> = new Set([
  'create_pdf',
  'create_docx',
  'create_xlsx',
  'create_pptx',
  'edit_docx',
  'redline_docx',
  'review_docx',
  'mail_merge',
  'fill_template',
  'edit_xlsx',
  'transform_xlsx',
  'pivot_xlsx',
  'edit_pptx',
  'organize_pptx',
  'convert',
  'merge_pdf',
  'split_pdf',
  'organize_pdf',
  'compress_pdf',
  'redact_pdf',
  'images_to_pdf',
  'stamp_pdf',
  'sanitize_pdf',
  'watermark_pdf',
  'annotate_pdf',
  'protect_pdf',
  'unlock_pdf',
  'add_form_fields',
  'set_bookmarks',
  'set_page_labels',
  'fill_form',
  'batch',
  'visual_diff',
  'create_image',
  'create_3d',
  'edit_image',
  'patch_project',
  'create_svg',
  'create_diagram',
  'render_template',
  'create_animation',
  'render_storyboard',
  'create_video',
  'edit_video',
  'deck_to_video',
  'render_recipe',
  'render_html',
  'snapshot_frames',
  'compare_renders',
  'website_to_video',
  'visualize',
  'build_report',
  'redact_pii',
  'query_sql',
  'transform',
  'forecast',
  'cluster',
])

const ALLOWED_MARKDOWN_SCHEMES: ReadonlySet<string> = new Set([
  'http',
  'https',
  'mailto',
  'tel',
  'file',
  'hub',
  'sandbox',
  'computer',
])

const LOCAL_URI_PREFIXES: readonly { prefix: string; keepPrefix: boolean }[] = [
  { prefix: 'file://localhost', keepPrefix: false },
  { prefix: 'file://', keepPrefix: false },
  { prefix: 'sandbox:', keepPrefix: false },
  { prefix: 'computer://', keepPrefix: false },
  { prefix: 'hub:', keepPrefix: true },
]

const NON_FILE_APP_PREFIXES: readonly string[] = [
  '//',
  '/api/',
  '/assets/',
  '/#',
  '/?',
]

export interface ResolvedLocalFileLink {
  path: string
  downloadUrl: string
  filename: string
  ext: string
  previewable: boolean
}

export interface ZCraftFileMeta {
  ok: boolean
  filename: string
  ext: string
  bytes: number
  local_path: string
  local_dir: string
  display_path: string
  display_dir: string
  hub_path?: string | null
  previewable: boolean
  can_open_local: boolean
}

export interface ZCraftOpenResponse {
  ok?: boolean
  mode?: 'file' | 'folder'
  filename?: string
  local_path?: string
  local_dir?: string
  display_path?: string
  display_dir?: string
  error?: string
}

function stripQueryAndHash(raw: string): string {
  let end = raw.length
  const qIdx = raw.indexOf('?')
  if (qIdx >= 0 && qIdx < end) end = qIdx
  const hIdx = raw.indexOf('#')
  if (hIdx >= 0 && hIdx < end) end = hIdx
  return raw.slice(0, end)
}

function safeDecodeUri(raw: string): string {
  try {
    return decodeURIComponent(raw)
  } catch {
    return raw
  }
}

function extractUrlScheme(trimmed: string): string | null {
  // Ignore Windows drive letters like `C:\docs\report.pdf` or `D:/report.pdf`.
  if (
    trimmed.length >= 3 &&
    ((trimmed[0] >= 'a' && trimmed[0] <= 'z') || (trimmed[0] >= 'A' && trimmed[0] <= 'Z')) &&
    trimmed[1] === ':' &&
    (trimmed[2] === '\\' || trimmed[2] === '/')
  ) {
    return null
  }
  const colonIdx = trimmed.indexOf(':')
  if (colonIdx <= 0) return null
  const slashIdx = trimmed.indexOf('/')
  const backslashIdx = trimmed.indexOf('\\')
  const queryIdx = trimmed.indexOf('?')
  const hashIdx = trimmed.indexOf('#')
  const firstDelimiter = Math.min(
    slashIdx === -1 ? trimmed.length : slashIdx,
    backslashIdx === -1 ? trimmed.length : backslashIdx,
    queryIdx === -1 ? trimmed.length : queryIdx,
    hashIdx === -1 ? trimmed.length : hashIdx,
  )
  if (colonIdx > firstDelimiter) return null
  return trimmed.slice(0, colonIdx).toLowerCase()
}

export function extFromPath(path: string): string {
  const clean = stripQueryAndHash(path)
  const slash = Math.max(clean.lastIndexOf('/'), clean.lastIndexOf('\\'))
  const dot = clean.lastIndexOf('.')
  return dot > slash && dot >= 0 ? clean.slice(dot + 1).toLowerCase() : ''
}

/** Deterministic zero-regex ASCII filename slug sanitizer for `.zstudio.json` project saves. */
export function sanitizeProjectSlug(raw: string, fallback = 'studio_project'): string {
  const lower = raw.trim().toLowerCase()
  let out = ''
  let prevUnderscore = false
  for (let i = 0; i < lower.length; i++) {
    const code = lower.charCodeAt(i)
    const isAlphaNum =
      (code >= 97 && code <= 122) || (code >= 48 && code <= 57) || code === 45 || code === 95
    if (isAlphaNum) {
      out += lower[i]
      prevUnderscore = false
    } else if (!prevUnderscore && out.length > 0) {
      out += '_'
      prevUnderscore = true
    }
  }
  while (out.endsWith('_') || out.endsWith('-')) out = out.slice(0, -1)
  return out || fallback
}

export function baseNameFromPath(path: string): string {
  const stripped = stripQueryAndHash(path)
  const clean = stripped.toLowerCase().startsWith('hub:') ? stripped.slice(4) : stripped
  const slash = Math.max(clean.lastIndexOf('/'), clean.lastIndexOf('\\'))
  return slash >= 0 ? clean.slice(slash + 1) : clean
}

export function dirNameFromPath(path: string): string {
  const clean = stripQueryAndHash(path)
  const slash = Math.max(clean.lastIndexOf('/'), clean.lastIndexOf('\\'))
  if (slash < 0) return ''
  return clean.slice(0, slash)
}

export function buildZCraftDownloadUrl(path: string): string {
  return `${ZCRAFT_API.file}?path=${encodeURIComponent(path)}`
}

export function buildZCraftInlineMediaUrl(path: string): string {
  return `${ZCRAFT_API.file}?path=${encodeURIComponent(path)}&inline=true`
}

export function buildZCraftPreviewUrl(
  path: string,
  page: number,
  dpi = DEFAULT_PREVIEW_DPI,
): string {
  return `${ZCRAFT_API.preview}?path=${encodeURIComponent(path)}&page=${page}&dpi=${dpi}`
}

export function buildZCraftInspectUrl(
  path: string,
  opts?: { sheet?: string; rangeOnly?: boolean },
): string {
  let url = `${ZCRAFT_API.inspect}?path=${encodeURIComponent(path)}`
  if (opts?.sheet) url += `&sheet=${encodeURIComponent(opts.sheet)}`
  if (opts?.rangeOnly) url += '&range_only=true'
  return url
}

export function buildZCraftMetaUrl(path: string): string {
  return `${ZCRAFT_API.meta}?path=${encodeURIComponent(path)}`
}

const SAFE_RASTER_DATA_IMAGE_PREFIXES: readonly string[] = [
  'data:image/png;base64,',
  'data:image/jpeg;base64,',
  'data:image/jpg;base64,',
  'data:image/webp;base64,',
  'data:image/gif;base64,',
]

/**
 * Custom `urlTransform` for `<ReactMarkdown>` that preserves safe web protocols plus
 * local/vault file schemes (`file:`, `hub:`, `sandbox:`, `computer:`) so `MarkdownLink`
 * can safely rewrite them to jailed `/api/zcraft/file?path=...` links, and permits inert
 * base64 raster `data:image/*` exclusively on image `src` attributes while strictly
 * blocking `javascript:`, `vbscript:`, `data:image/svg+xml`, and control characters.
 */
export function zenkoMarkdownUrlTransform(url: string, key?: string): string {
  const trimmed = url.trim()
  if (!trimmed) return ''
  for (let i = 0; i < trimmed.length; i++) {
    const code = trimmed.charCodeAt(i)
    if (code <= 0x1f || code === 0x7f) return ''
  }
  if (key === 'src') {
    const low = trimmed.toLowerCase()
    if (SAFE_RASTER_DATA_IMAGE_PREFIXES.some((prefix) => low.startsWith(prefix))) {
      return trimmed
    }
  }
  const scheme = extractUrlScheme(trimmed)
  if (!scheme) return trimmed
  return ALLOWED_MARKDOWN_SCHEMES.has(scheme) ? trimmed : ''
}

/**
 * Classifies a Markdown link href as a jailed local/vault file download link when it targets
 * `/api/zcraft/file`, a `file://` / `hub:` / `sandbox:` / `computer://` URI, or a local file
 * path with a recognized document/artifact extension.
 */
export function resolveLocalFileLink(rawHref: string | undefined): ResolvedLocalFileLink | null {
  if (typeof rawHref !== 'string') return null
  const trimmed = rawHref.trim()
  if (!trimmed) return null

  if (trimmed.startsWith(`${ZCRAFT_API.file}?`)) {
    const query = trimmed.slice(ZCRAFT_API.file.length + 1)
    const params = new URLSearchParams(query)
    const targetPath = params.get('path')?.trim() ?? ''
    if (!targetPath) return null
    const ext = extFromPath(targetPath)
    return {
      path: targetPath,
      downloadUrl: buildZCraftDownloadUrl(targetPath),
      filename: baseNameFromPath(targetPath) || 'document',
      ext,
      previewable: ZCRAFT_PREVIEWABLE_EXTS.has(ext),
    }
  }

  const lower = trimmed.toLowerCase()
  for (const entry of LOCAL_URI_PREFIXES) {
    if (lower.startsWith(entry.prefix)) {
      const stripped = entry.keepPrefix
        ? `hub:${trimmed.slice(entry.prefix.length)}`
        : trimmed.slice(entry.prefix.length)
      const cleaned = safeDecodeUri(stripQueryAndHash(stripped)).trim()
      if (!cleaned) return null
      const normalized = cleaned.startsWith('/hub:') ? cleaned.slice(1) : cleaned
      const ext = extFromPath(normalized)
      return {
        path: normalized,
        downloadUrl: buildZCraftDownloadUrl(normalized),
        filename: baseNameFromPath(normalized) || 'document',
        ext,
        previewable: ZCRAFT_PREVIEWABLE_EXTS.has(ext),
      }
    }
  }

  const scheme = extractUrlScheme(trimmed)
  if (scheme) return null
  if (trimmed.startsWith('#') || trimmed.startsWith('?')) return null
  if (NON_FILE_APP_PREFIXES.some((prefix) => trimmed.startsWith(prefix))) return null

  const cleaned = safeDecodeUri(stripQueryAndHash(trimmed)).trim()
  const ext = extFromPath(cleaned)
  if (!ext || !LOCAL_DOWNLOADABLE_FILE_EXTS.has(ext)) return null

  return {
    path: cleaned,
    downloadUrl: buildZCraftDownloadUrl(cleaned),
    filename: baseNameFromPath(cleaned) || 'document',
    ext,
    previewable: ZCRAFT_PREVIEWABLE_EXTS.has(ext),
  }
}

export async function fetchZCraftFileMeta(
  path: string,
  signal?: AbortSignal,
): Promise<ZCraftFileMeta | null> {
  if (!path) return null
  try {
    const resp = await fetch(buildZCraftMetaUrl(path), { signal })
    if (!resp.ok) return null
    const data = (await resp.json()) as ZCraftFileMeta
    return data && data.ok ? data : null
  } catch {
    return null
  }
}

export async function openLocalZCraftPath(
  path: string,
  mode: 'file' | 'folder',
): Promise<ZCraftOpenResponse> {
  try {
    const resp = await fetch(ZCRAFT_API.open, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path, mode }),
    })
    const ct = resp.headers.get('content-type') || ''
    if (ct.includes('application/json')) {
      return (await resp.json()) as ZCraftOpenResponse
    }
    return {
      ok: resp.ok,
      error: resp.ok ? undefined : `Local opener returned HTTP ${resp.status}`,
    }
  } catch {
    return { ok: false, error: 'Failed to reach local opener' }
  }
}

export interface ZenkoBrowserOpenResponse {
  ok: boolean
  launched_with?: string
  binary?: string
  pid?: number
  url?: string
  error?: string
}

/**
 * Builds the URL that **ZBrowser** should open for a full-screen preview tab:
 * - Websites open directly at their validated `http(s)://` URL inside ZBrowser.
 * - Local/Hub 3D models, videos, images, PDFs, decks, sheets, Markdown, and code open in
 *   Zenko's dedicated zero-chrome `?zenko_preview=fullscreen` stage on the loopback origin.
 */
export function buildFullscreenPreviewUrl(params: {
  kind: string
  path?: string
  url?: string
  title?: string
  ext?: string
  demo?: string
}): string | null {
  if (params.kind === 'website' && params.url) {
    return params.url
  }
  if (typeof window === 'undefined') return null
  const qp = new URLSearchParams()
  qp.set('zenko_preview', 'fullscreen')
  qp.set('kind', params.kind)
  if (params.path) qp.set('path', params.path)
  if (params.title) qp.set('title', params.title)
  if (params.ext) qp.set('ext', params.ext)
  if (params.demo) qp.set('demo', params.demo)
  return `${window.location.origin}/?${qp.toString()}`
}

/**
 * Opens a URL directly inside standalone **ZBrowser** via `POST /api/browser/open`
 * (single-instance IPC forwarding when already open, or launches a themed standalone window),
 * falling back cleanly to `window.open` only when ZBrowser is unavailable.
 */
export async function openUrlInZenkoBrowser(
  url: string,
  opts?: { newWindow?: boolean; fullscreen?: boolean; fallbackToWindowOpen?: boolean },
): Promise<ZenkoBrowserOpenResponse> {
  const trimmed = url.trim()
  if (!trimmed) return { ok: false, error: 'Empty URL' }
  try {
    const resp = await fetch(ZENKO_BROWSER_API.open, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        url: trimmed,
        new_window: Boolean(opts?.newWindow),
        fullscreen: opts?.fullscreen !== false,
      }),
    })
    const ct = resp.headers.get('content-type') || ''
    const payload = ct.includes('application/json')
      ? ((await resp.json()) as ZenkoBrowserOpenResponse)
      : { ok: resp.ok, error: resp.ok ? undefined : `HTTP ${resp.status}` }
    if (resp.ok && payload.ok) return payload
    if (opts?.fallbackToWindowOpen !== false && typeof window !== 'undefined') {
      window.open(trimmed, '_blank', 'noopener,noreferrer')
    }
    return payload
  } catch {
    if (opts?.fallbackToWindowOpen !== false && typeof window !== 'undefined') {
      window.open(trimmed, '_blank', 'noopener,noreferrer')
    }
    return { ok: false, error: 'Failed to reach ZBrowser launcher' }
  }
}
