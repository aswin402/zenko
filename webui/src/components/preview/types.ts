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
  | 'model3d'
  | 'website'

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
  /** File extension (lowercase, without leading dot) or `'web'` for websites. */
  ext: string
  /** Optional inline markdown/code content for non-file-backed items or Studio demos. */
  inlineContent?: string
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
])
const IMAGE_EXTS: ReadonlySet<string> = new Set(['png', 'jpg', 'jpeg', 'webp', 'svg', 'gif', 'apng'])
const VIDEO_EXTS: ReadonlySet<string> = new Set(['mp4', 'm4v', 'webm', 'mov'])
const MODEL3D_EXTS: ReadonlySet<string> = new Set(['glb', 'gltf', 'obj', 'stl'])

export function classifyFilePreviewKind(ext: string): GlobalPreviewKind {
  const lower = ext.trim().toLowerCase()
  if (SHEET_EXTS.has(lower)) return 'sheet'
  if (MARKDOWN_EXTS.has(lower)) return 'markdown'
  if (MODEL3D_EXTS.has(lower)) return 'model3d'
  if (VIDEO_EXTS.has(lower)) return 'video'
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
    kind: extra?.kind ?? classifyFilePreviewKind(ext),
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
