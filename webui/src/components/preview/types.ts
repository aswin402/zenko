/**
 * Unified declarative types, format classifiers, and Appearance Studio style tables
 * for Zenko's Global Right Preview Sidebar (Documents, Sheets, Markdown, Code, Images & Websites).
 */
import type { ComponentSlots } from '@/lib/types'
import { baseNameFromPath, extFromPath } from '@/lib/zcraft-links'

export type GlobalPreviewKind =
  | 'document'
  | 'sheet'
  | 'markdown'
  | 'code'
  | 'image'
  | 'video'
  | 'audio'
  | 'model3d'
  | 'zstudio_project'
  | 'website'
  | 'launcher'

export type PreviewLauncherCategory =
  | 'all'
  | 'model3d'
  | 'website'
  | 'document'
  | 'media'
  | 'sheet'
  | 'code'

export interface PreviewCategoryDescriptor {
  id: PreviewLauncherCategory
  label: string
  shortLabel: string
  description: string
  placeholder: string
  iconKey: 'layers' | 'box' | 'globe' | 'fileText' | 'image' | 'table' | 'code'
  exts: ReadonlySet<string> | null
}

export interface GlobalPreviewQaPayload {
  format: string
  passed: boolean
  score_0_100: number
  unit_count: number
  unit_label: string
  errors?: string[]
  warnings?: string[]
  next_actions?: string[]
}

export interface GlobalPreviewItem {
  /** Stable unique tab identifier (normalized file path, website URL, or inline id). */
  id: string
  kind: GlobalPreviewKind
  title: string
  /** Local workspace/hub file path for file-backed items. */
  path?: string
  /** Validated `http:` / `https:` URL for website items. */
  url?: string
  /** File extension (lowercase, without leading dot) or `'web'` / `'launcher'`. */
  ext: string
  /** Optional inline markdown/code content for non-file-backed items or Studio demos. */
  inlineContent?: string
  /** Optional built-in procedural 3D showcase mesh preset for zero-network WebGL2 demos. */
  demoPreset?: 'torus_knot'
  /** Active category filter when `kind === 'launcher'`. */
  launcherCategory?: PreviewLauncherCategory
  action?: string
  bytes?: number
  pageCount?: number
  unitLabel?: string
  vaultPath?: string
  telemetryPills?: string[]
  embeddedQa?: GlobalPreviewQaPayload | null
}

export type PreviewShellStyle = NonNullable<
  NonNullable<ComponentSlots['preview_sidebar']>['shell_style']
>
export type PreviewTabStyle = NonNullable<
  NonNullable<ComponentSlots['preview_sidebar']>['tab_style']
>
export type PreviewWidthPreset = NonNullable<
  NonNullable<ComponentSlots['preview_sidebar']>['width_preset']
>
export type PreviewAnimationStyle = NonNullable<
  NonNullable<ComponentSlots['preview_sidebar']>['animation_style']
>
export type PreviewPageBadgeStyle = NonNullable<
  NonNullable<ComponentSlots['preview_sidebar']>['page_badge_style']
>

export interface ResolvedPreviewSidebarConfig {
  shellStyle: PreviewShellStyle
  tabStyle: PreviewTabStyle
  widthPreset: PreviewWidthPreset
  animationStyle: PreviewAnimationStyle
  pageBadgeStyle: PreviewPageBadgeStyle
  autoHideDock: boolean
  showOpenNewTabButton: boolean
  showWebsitePreviewTrigger: boolean
  openLocalLinksInSidebar: boolean
}

export const DEFAULT_PREVIEW_SIDEBAR_CONFIG: ResolvedPreviewSidebarConfig = {
  shellStyle: 'attached_split',
  tabStyle: 'pill_tabs',
  widthPreset: 'balanced',
  animationStyle: 'smooth_glide',
  pageBadgeStyle: 'floating_pill',
  autoHideDock: true,
  showOpenNewTabButton: true,
  showWebsitePreviewTrigger: true,
  openLocalLinksInSidebar: true,
}

export function resolvePreviewSidebarConfig(
  slot?: ComponentSlots['preview_sidebar'],
): ResolvedPreviewSidebarConfig {
  return {
    shellStyle: slot?.shell_style || DEFAULT_PREVIEW_SIDEBAR_CONFIG.shellStyle,
    tabStyle: slot?.tab_style || DEFAULT_PREVIEW_SIDEBAR_CONFIG.tabStyle,
    widthPreset: slot?.width_preset || DEFAULT_PREVIEW_SIDEBAR_CONFIG.widthPreset,
    animationStyle: slot?.animation_style || DEFAULT_PREVIEW_SIDEBAR_CONFIG.animationStyle,
    pageBadgeStyle: slot?.page_badge_style || DEFAULT_PREVIEW_SIDEBAR_CONFIG.pageBadgeStyle,
    autoHideDock: slot?.auto_hide_dock !== false,
    showOpenNewTabButton: slot?.show_open_new_tab_button !== false,
    showWebsitePreviewTrigger: slot?.show_website_preview_trigger !== false,
    openLocalLinksInSidebar: slot?.open_local_links_in_sidebar !== false,
  }
}

export const PREVIEW_SHELL_CLASSES: Readonly<Record<PreviewShellStyle, string>> = {
  attached_split: 'border-l border-[var(--border)] bg-[var(--bg)]',
  floating_sheet:
    'lg:my-2.5 lg:mr-2.5 lg:h-[calc(100%-1.25rem)] lg:rounded-2xl border border-[var(--border)] bg-[var(--surface)]/95 shadow-[0_18px_48px_rgba(0,0,0,0.42)]',
  frosted_glass:
    'border-l border-[var(--border)]/80 bg-[var(--surface)]/78 backdrop-blur-xl',
  minimal_canvas: 'border-l border-[var(--border)]/45 bg-[var(--bg)]',
}

export const PREVIEW_TAB_ACTIVE_CLASSES: Readonly<Record<PreviewTabStyle, string>> = {
  pill_tabs: 'rounded-lg border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]',
  underline_tabs:
    'rounded-none border-b-2 border-b-[var(--accent)] bg-transparent text-[var(--fg)]',
  minimal_text: 'rounded-md border border-transparent bg-[var(--surface)]/55 text-[var(--fg)]',
  compact_chips:
    'rounded-md border border-[var(--border)] bg-[var(--surface)] font-mono text-[11.5px] text-[var(--fg)]',
}

export const PREVIEW_TAB_IDLE_CLASSES: Readonly<Record<PreviewTabStyle, string>> = {
  pill_tabs:
    'rounded-lg border border-transparent text-[var(--muted)] hover:bg-[var(--surface)]/55 hover:text-[var(--fg)]',
  underline_tabs:
    'rounded-none border-b-2 border-b-transparent text-[var(--muted)] hover:text-[var(--fg)]',
  minimal_text:
    'rounded-md border border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
  compact_chips:
    'rounded-md border border-transparent font-mono text-[11.5px] text-[var(--muted)] hover:bg-[var(--surface)]/50 hover:text-[var(--fg)]',
}

export const PREVIEW_WIDTH_DESKTOP: Readonly<Record<PreviewWidthPreset, string>> = {
  compact: '38%',
  balanced: '46%',
  wide: '56%',
}

const SHEET_EXTS: ReadonlySet<string> = new Set(['xlsx', 'xls', 'ods', 'csv'])
const MARKDOWN_EXTS: ReadonlySet<string> = new Set(['md', 'markdown'])
const DOCUMENT_EXTS: ReadonlySet<string> = new Set([
  'pdf',
  'pptx',
  'ppt',
  'odp',
  'docx',
  'doc',
  'odt',
  'rtf',
  'epub',
  'zip',
  'blend',
  'blend1',
  'blend2',
  'wasm',
  'bin',
  'tar',
  'gz',
  'zst',
  'db',
  'sqlite',
  'sqlite3',
])
const IMAGE_EXTS: ReadonlySet<string> = new Set(['png', 'jpg', 'jpeg', 'webp', 'svg', 'gif', 'apng'])
const VIDEO_EXTS: ReadonlySet<string> = new Set(['mp4', 'm4v', 'webm', 'mov', 'mkv'])
const AUDIO_EXTS: ReadonlySet<string> = new Set(['wav', 'mp3', 'ogg', 'opus', 'flac', 'm4a', 'aac'])
const MODEL3D_EXTS: ReadonlySet<string> = new Set(['glb', 'gltf', 'obj', 'stl', '3mf'])
const MODEL3D_LAUNCHER_EXTS: ReadonlySet<string> = new Set([
  ...MODEL3D_EXTS,
  'blend',
])
const MEDIA_EXTS: ReadonlySet<string> = new Set([...IMAGE_EXTS, ...VIDEO_EXTS, ...AUDIO_EXTS])
const CODE_AND_MD_EXTS: ReadonlySet<string> = new Set([
  'md',
  'markdown',
  'html',
  'htm',
  'json',
  'yaml',
  'yml',
  'toml',
  'xml',
  'txt',
  'rs',
  'ts',
  'tsx',
  'js',
  'jsx',
  'py',
  'go',
  'css',
  'scss',
  'sql',
  'sh',
])

/**
 * Single declarative descriptor table driving the Preview Side Menu Bar, `+` Quick-Open category
 * pills, and the Preview Hub Launcher (zero scattered labels or `if/else` ladders).
 */
export const PREVIEW_CATEGORY_REGISTRY: readonly PreviewCategoryDescriptor[] = [
  {
    id: 'model3d',
    label: '3D Preview',
    shortLabel: '3D',
    description: 'Inspect interactive .glb, .gltf, .obj, .stl, .3mf meshes & Blender .blend scenes with WebGL2 GGX PBR.',
    placeholder: 'Filter 3D meshes or enter path (hub:zstudio/model.glb)…',
    iconKey: 'box',
    exts: MODEL3D_LAUNCHER_EXTS,
  },
  {
    id: 'website',
    label: 'Web Preview',
    shortLabel: 'Web',
    description: 'Preview live https:// sites side-by-side or launch full screen in ZBrowser.',
    placeholder: 'https://… (Enter to preview or open in ZBrowser)',
    iconKey: 'globe',
    exts: null,
  },
  {
    id: 'document',
    label: 'Docs & Slides',
    shortLabel: 'Docs',
    description: 'Continuous pure-Rust reader for PDF, PowerPoint decks, Word docs & eBooks.',
    placeholder: 'Filter .pdf, .pptx, .docx or enter file path…',
    iconKey: 'fileText',
    exts: DOCUMENT_EXTS,
  },
  {
    id: 'media',
    label: 'Images, Video & Audio',
    shortLabel: 'Media',
    description: 'Inspect PNG/SVG/WebP visuals, SMPTE/Scopes MP4/WebM videos, and LUFS/Waveform audio masters.',
    placeholder: 'Filter images, videos & audio or enter path…',
    iconKey: 'image',
    exts: MEDIA_EXTS,
  },
  {
    id: 'sheet',
    label: 'Sheets & Data',
    shortLabel: 'Sheets',
    description: 'Interactive multi-tab spreadsheet grid and print-ready workbook viewer.',
    placeholder: 'Filter .xlsx, .csv, .ods or enter path…',
    iconKey: 'table',
    exts: SHEET_EXTS,
  },
  {
    id: 'code',
    label: 'Code & Markdown',
    shortLabel: 'Code',
    description: 'Live Zenko Markdown reader, sandboxed HTML preview, and source code viewer.',
    placeholder: 'Filter .md, .html, source files or enter path…',
    iconKey: 'code',
    exts: CODE_AND_MD_EXTS,
  },
]

const PREVIEW_CATEGORY_MAP: Readonly<Record<PreviewLauncherCategory, PreviewCategoryDescriptor>> =
  PREVIEW_CATEGORY_REGISTRY.reduce(
    (acc, item) => {
      acc[item.id] = item
      return acc
    },
    {
      all: {
        id: 'all',
        label: 'All Previews',
        shortLabel: 'All',
        description: 'Open any 3D model, website URL, document, media asset, sheet, or code file.',
        placeholder: 'https://… or workspace / hub path',
        iconKey: 'layers',
        exts: null,
      },
    } as Record<PreviewLauncherCategory, PreviewCategoryDescriptor>,
  )

export function getPreviewCategoryDescriptor(
  category: PreviewLauncherCategory,
): PreviewCategoryDescriptor {
  return PREVIEW_CATEGORY_MAP[category] ?? PREVIEW_CATEGORY_MAP.all
}

export function matchesPreviewCategory(
  ext: string,
  category: PreviewLauncherCategory,
): boolean {
  if (category === 'all') return true
  const desc = PREVIEW_CATEGORY_MAP[category]
  if (!desc || !desc.exts) return false
  return desc.exts.has(ext.trim().toLowerCase())
}

export function previewKindToCategory(kind: GlobalPreviewKind): PreviewLauncherCategory {
  const MAP: Readonly<Record<GlobalPreviewKind, PreviewLauncherCategory>> = {
    model3d: 'model3d',
    website: 'website',
    document: 'document',
    image: 'media',
    video: 'media',
    audio: 'media',
    zstudio_project: 'media',
    sheet: 'sheet',
    markdown: 'code',
    code: 'code',
    launcher: 'all',
  }
  return MAP[kind] ?? 'all'
}

export function createLauncherPreviewItem(
  category: PreviewLauncherCategory = 'model3d',
): GlobalPreviewItem {
  const desc = getPreviewCategoryDescriptor(category)
  return {
    id: 'preview:launcher',
    kind: 'launcher',
    title: desc.label,
    ext: 'launcher',
    launcherCategory: category,
  }
}

export function createDemo3DPreviewItem(): GlobalPreviewItem {
  return {
    id: 'demo:3d-showcase',
    kind: 'model3d',
    title: 'Studio-Sculpt.glb',
    ext: 'glb',
    demoPreset: 'torus_knot',
  }
}

export function isZStudioProjectPath(path: string): boolean {
  const clean = path.trim().split('?')[0].split('#')[0].toLowerCase()
  return clean.endsWith('.zstudio.json')
}

export function classifyFilePreviewKind(ext: string, path?: string): GlobalPreviewKind {
  if (path && isZStudioProjectPath(path)) return 'zstudio_project'
  const lower = ext.trim().toLowerCase()
  if (SHEET_EXTS.has(lower)) return 'sheet'
  if (MARKDOWN_EXTS.has(lower)) return 'markdown'
  if (MODEL3D_EXTS.has(lower)) return 'model3d'
  if (VIDEO_EXTS.has(lower)) return 'video'
  if (AUDIO_EXTS.has(lower)) return 'audio'
  if (IMAGE_EXTS.has(lower)) return 'image'
  if (DOCUMENT_EXTS.has(lower)) return 'document'
  return 'code'
}

const LOOPBACK_HOSTNAMES = new Set(['localhost', '127.0.0.1', '::1', '[::1]', '0.0.0.0'])

export function isLoopbackWebsiteUrl(url: string): boolean {
  try {
    const parsed = new URL(url)
    return LOOPBACK_HOSTNAMES.has(parsed.hostname.toLowerCase())
  } catch {
    return false
  }
}

export function normalizeSafeWebsiteUrl(raw: string): string | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  const candidate =
    trimmed.startsWith('http://') || trimmed.startsWith('https://')
      ? trimmed
      : trimmed.includes('://')
        ? trimmed
        : `https://${trimmed}`
  try {
    const parsed = new URL(candidate)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null
    if (!parsed.hostname) return null
    // Block self-embedding Zenko's own WebUI origin to prevent same-origin sandbox escape.
    if (typeof window !== 'undefined' && parsed.origin === window.location.origin) {
      return null
    }
    return parsed.toString()
  } catch {
    return null
  }
}

export function websiteHostLabel(url: string): string {
  try {
    const host = new URL(url).hostname
    return host.startsWith('www.') ? host.slice(4) : host
  } catch {
    return url
  }
}

export function createFilePreviewItem(
  path: string,
  extra?: Partial<Omit<GlobalPreviewItem, 'id' | 'path'>>,
): GlobalPreviewItem {
  const cleanPath = path.trim()
  const ext = (extra?.ext ?? extFromPath(cleanPath)).toLowerCase()
  const filename = extra?.title ?? (baseNameFromPath(cleanPath) || 'Document')
  return {
    id: `file:${cleanPath}`,
    kind: extra?.kind ?? classifyFilePreviewKind(ext, cleanPath),
    title: filename,
    path: cleanPath,
    ext,
    action: extra?.action,
    bytes: extra?.bytes,
    pageCount: extra?.pageCount,
    unitLabel: extra?.unitLabel,
    vaultPath: extra?.vaultPath,
    telemetryPills: extra?.telemetryPills,
    embeddedQa: extra?.embeddedQa ?? null,
    inlineContent: extra?.inlineContent,
  }
}

export function createWebsitePreviewItem(
  rawUrl: string,
  title?: string,
): GlobalPreviewItem | null {
  const safeUrl = normalizeSafeWebsiteUrl(rawUrl)
  if (!safeUrl) return null
  return {
    id: `web:${safeUrl}`,
    kind: 'website',
    title: title?.trim() || websiteHostLabel(safeUrl),
    url: safeUrl,
    ext: 'web',
  }
}

export function createInlineMarkdownPreviewItem(
  id: string,
  title: string,
  content: string,
): GlobalPreviewItem {
  return {
    id: `md:${id}`,
    kind: 'markdown',
    title,
    ext: 'md',
    inlineContent: content,
  }
}
