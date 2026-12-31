/**
 * Global Multi-Format Right Preview Sidebar for Zenko.
 * Supports `.pdf`, `.pptx`, `.docx`, `.xlsx`/`.csv` (native sheet grid + print preview),
 * `.md` (live Zenko Markdown + raw source), source code / `.html`, images, and live `https://`
 * websites — all inside one customizable multi-tab right sidebar with `+` quick-open,
 * themed `<ZenkoTooltip>` hints, and Appearance Studio live-preview support.
 */
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type MouseEvent,
  type WheelEvent,
} from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  AlertTriangle,
  Box,
  Check,
  CheckCircle2,
  ChevronDown,
  Code,
  Columns2,
  Copy,
  Download,
  ExternalLink,
  Eye,
  FileText,
  FolderOpen,
  FolderPlus,
  Globe,
  Image as ImageIcon,
  Layers,
  Loader2,
  Maximize2,
  MessageSquareText,
  PanelRightClose,
  Plus,
  RefreshCw,
  ShieldCheck,
  Shrink,
  Sparkles,
  Table2,
  X,
} from 'lucide-react'
import type { UiCustomization } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoModel3DViewer } from '@/components/preview/ZenkoModel3DViewer'
import { ZenkoImageSvgInspector } from '@/components/preview/ZenkoImageSvgInspector'
import { ZenkoProjectStudioInspector } from '@/components/preview/ZenkoProjectStudioInspector'
import { ZenkoVideoStudioInspector } from '@/components/preview/ZenkoVideoStudioInspector'
import { ZenkoAudioStudioInspector } from '@/components/preview/ZenkoAudioStudioInspector'
import { Markdown } from '@/components/ui/chatcn/markdown'
import {
  ZCraftFileIcon,
  getZCraftFormatDescriptor,
  type ZCraftIconStyle,
} from '@/components/chat/ZCraftFileIcon'
import { useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import {
  PREVIEW_SHELL_CLASSES,
  PREVIEW_TAB_ACTIVE_CLASSES,
  PREVIEW_TAB_IDLE_CLASSES,
  PREVIEW_WIDTH_DESKTOP,
  createDemo3DPreviewItem,
  createFilePreviewItem,
  createWebsitePreviewItem,
  getPreviewCategoryDescriptor,
  isLoopbackWebsiteUrl,
  matchesPreviewCategory,
  normalizeSafeWebsiteUrl,
  resolvePreviewSidebarConfig,
  type GlobalPreviewItem,
  type GlobalPreviewQaPayload,
  type PreviewAnimationStyle,
  type PreviewCategoryDescriptor,
  type PreviewLauncherCategory,
  type PreviewPageBadgeStyle,
  type ResolvedPreviewSidebarConfig,
} from '@/components/preview/types'
import {
  KNOWN_QUICK_OPEN_FILE_EXTS,
  MAX_RAW_PREVIEW_BYTES,
  PREVIEW_MAX_PAGE,
  ZCRAFT_API,
  ZCRAFT_PREVIEWABLE_EXTS,
  buildFullscreenPreviewUrl,
  buildZCraftDownloadUrl,
  buildZCraftInlineMediaUrl,
  buildZCraftInspectUrl,
  buildZCraftPreviewUrl,
  dirNameFromPath,
  extFromPath,
  fetchZCraftFileMeta,
  getPreviewDpiForExt,
  openLocalZCraftPath,
  openUrlInZenkoBrowser,
  type ZCraftFileMeta,
} from '@/lib/zcraft-links'
import { cn } from '@/lib/utils'

interface ZCraftCopyDestination {
  id: string
  label: string
  kind: string
  path: string
}

interface InspectSheetSummary {
  name: string
  row_count?: number
  col_count?: number
}

interface InspectRangeSlice {
  headers?: string[]
  rows?: string[][]
  sheet?: string
  range?: string
}

interface InspectSlideSummary {
  index: number
  title?: string | null
  has_notes?: boolean
  notes?: string | null
}

interface BlendInspectCounts {
  scenes?: number
  objects?: number
  meshes?: number
  materials?: number
  images?: number
  actions?: number
  cameras?: number
  lights?: number
  collections?: number
}

interface BlendInspectInfo {
  version?: string | null
  pointer_bits?: number | null
  endian?: string | null
  compressed?: string | null
  total_blocks?: number
  counts?: BlendInspectCounts
  scenes?: string[]
  objects?: string[]
  meshes?: string[]
  materials?: string[]
  images?: string[]
  actions?: string[]
  companion_3d_path?: string | null
}

interface InspectSnapshot {
  format?: string
  file_name?: string
  bytes?: number
  page_count?: number
  markdown?: string
  markdown_truncated?: boolean
  can_preview?: boolean
  is_binary?: boolean
  binary_label?: string
  blend_info?: BlendInspectInfo | null
  sheets?: InspectSheetSummary[]
  active_sheet?: string | null
  range_slice?: InspectRangeSlice | null
  slides?: InspectSlideSummary[]
}

/** Deterministic zero-regex check detecting leaked binary control bytes or replacement characters. */
function looksLikeBinaryText(raw: string): boolean {
  if (!raw) return false
  const sampleLen = Math.min(raw.length, 4096)
  let bad = 0
  for (let i = 0; i < sampleLen; i++) {
    const code = raw.charCodeAt(i)
    if (code === 0) return true
    if (code === 0xfffd || (code < 0x20 && code !== 9 && code !== 10 && code !== 13 && code !== 12)) {
      bad++
    }
  }
  return bad * 100 > sampleLen * 8
}

function formatHumanBytes(bytes?: number | null): string {
  if (!bytes || !Number.isFinite(bytes) || bytes <= 0) return '—'
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${bytes} B`
}

interface QuickOpenFileEntry {
  path: string
  name: string
  source: 'hub' | 'workspace'
}

const PANEL_EASE: [number, number, number, number] = [0.22, 1, 0.36, 1]

const PANEL_DURATION_MS: Readonly<Record<PreviewAnimationStyle, number>> = {
  smooth_glide: 240,
  spring_snap: 270,
  crisp_fade: 160,
  instant: 0,
}

const GPU_PANEL_TRANSITION_CLASS: Readonly<Record<PreviewAnimationStyle, string>> = {
  smooth_glide:
    'transition-[transform,opacity] duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)] will-change-[transform,opacity]',
  spring_snap:
    'transition-[transform,opacity] duration-[270ms] ease-[cubic-bezier(0.34,1.2,0.64,1)] will-change-[transform,opacity]',
  crisp_fade: 'transition-opacity duration-[160ms] ease-out will-change-[opacity]',
  instant: 'transition-none',
}

function handleHorizontalWheel(e: WheelEvent<HTMLDivElement>) {
  if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && e.currentTarget.scrollWidth > e.currentTarget.clientWidth) {
    e.currentTarget.scrollLeft += e.deltaY
  }
}

const STUDIO_DEMO_TABS: readonly GlobalPreviewItem[] = [
  createDemo3DPreviewItem(),
  {
    id: 'demo:web',
    kind: 'website',
    title: 'rust-lang.org',
    url: 'https://www.rust-lang.org/',
    ext: 'web',
  },
  {
    id: 'demo:prd',
    kind: 'markdown',
    title: 'PRD.md',
    ext: 'md',
    inlineContent: [
      '## PRD — `zenko-preview`',
      '',
      'A unified multi-tab preview sidebar for 3D models, live websites, documents, spreadsheets, Markdown, code, and media.',
      '',
      '- Live **WebGL2 3D Preview** (`.glb`, `.gltf`, `.obj`, `.stl`, `.3mf`) with GGX PBR, PMREM IBL & Wireframe',
      '- Instant pure-Rust **PDF, PPTX & DOCX** continuous scroll',
      '- Full-screen expansion powered directly by **ZBrowser**',
    ].join('\n'),
  },
  {
    id: 'demo:deck',
    kind: 'document',
    title: 'Team-Briefing.pptx',
    ext: 'pptx',
    pageCount: 5,
    inlineContent: '## Slide 1 — AGI & RSI Briefing\n\n- Executive framing\n- Architecture diagram\n- Evaluation checklist',
  },
  {
    id: 'demo:sheet',
    kind: 'sheet',
    title: 'Q4-Model.xlsx',
    ext: 'xlsx',
    inlineContent: '| Metric | Q3 | Q4 | Delta |\n| --- | --- | --- | --- |\n| Latency (p95) | 420 ms | 38 ms | -91% |\n| Peak RAM | 112 MB | 60 MB | -46% |',
  },
]

const CATEGORY_ICON_COMPONENTS: Readonly<
  Record<PreviewCategoryDescriptor['iconKey'], typeof Box>
> = {
  layers: Layers,
  box: Box,
  globe: Globe,
  fileText: FileText,
  image: ImageIcon,
  table: Table2,
  code: Code,
}

const QUICK_FILTER_CATEGORIES: readonly PreviewLauncherCategory[] = [
  'all',
  'model3d',
  'website',
  'document',
  'media',
  'sheet',
  'code',
]

const WIDE_ASPECT_EXTS: ReadonlySet<string> = new Set(['pptx', 'ppt', 'odp'])
const PREVIEW_EAGER_PAGES = 4
const PREVIEW_PRELOAD_ROOT_MARGIN = '1000px 0px'

async function readResponseTextCapped(
  resp: Response,
  maxBytes: number,
): Promise<{ text: string; truncated: boolean }> {
  const reader = resp.body?.getReader()
  if (!reader) {
    const full = await resp.text()
    if (full.length <= maxBytes) return { text: full, truncated: false }
    return { text: full.slice(0, maxBytes), truncated: true }
  }
  const decoder = new TextDecoder('utf-8', { fatal: false })
  let text = ''
  let received = 0
  let truncated = false
  try {
    for (;;) {
      const { value, done } = await reader.read()
      if (done) break
      if (!value) continue
      const remaining = maxBytes - received
      if (value.byteLength > remaining) {
        if (remaining > 0) {
          text += decoder.decode(value.subarray(0, remaining), { stream: false })
        }
        truncated = true
        void reader.cancel().catch(() => {})
        break
      }
      received += value.byteLength
      text += decoder.decode(value, { stream: true })
    }
    if (!truncated) {
      text += decoder.decode()
    }
  } finally {
    reader.releaseLock()
  }
  return { text, truncated }
}

const PreviewPageFrame = memo(function PreviewPageFrame({
  path,
  ext,
  filename,
  page,
  totalPages,
  unitPrefix,
  badgeStyle,
  speakerNotes,
  showSpeakerNotes = false,
  scrollRoot,
  onSwitchToSource,
}: {
  path: string
  ext: string
  filename: string
  page: number
  totalPages: number
  unitPrefix: string
  badgeStyle: PreviewPageBadgeStyle
  speakerNotes?: string
  showSpeakerNotes?: boolean
  scrollRoot?: HTMLDivElement | null
  onSwitchToSource?: () => void
}) {
  const [loaded, setLoaded] = useState(false)
  const [failed, setFailed] = useState(false)
  const [retryKey, setRetryKey] = useState(0)
  const [shouldFetch, setShouldFetch] = useState(() => page <= PREVIEW_EAGER_PAGES)
  const frameRef = useRef<HTMLDivElement>(null)
  const imgRef = useRef<HTMLImageElement>(null)
  const dpi = getPreviewDpiForExt(ext)
  const baseSrc = buildZCraftPreviewUrl(path, page, dpi)
  const src = retryKey > 0 ? `${baseSrc}&_r=${retryKey}` : baseSrc
  const placeholderAspect = WIDE_ASPECT_EXTS.has(ext) ? 'aspect-[16/9]' : 'aspect-[8.5/11]'

  useEffect(() => {
    setLoaded(false)
    setFailed(false)
    setRetryKey(0)
    setShouldFetch(page <= PREVIEW_EAGER_PAGES)
  }, [path, page, dpi])

  // Deterministically preload upcoming pages 1-2 screens ahead inside the sidebar scroll pane
  // (avoids the HTML spec deadlock where `<img loading="lazy" class="hidden">` never triggers).
  useEffect(() => {
    if (shouldFetch) return
    const node = frameRef.current
    if (!node || typeof IntersectionObserver === 'undefined') {
      setShouldFetch(true)
      return
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setShouldFetch(true)
          observer.disconnect()
        }
      },
      { root: scrollRoot ?? null, rootMargin: PREVIEW_PRELOAD_ROOT_MARGIN, threshold: 0.01 },
    )
    observer.observe(node)
    return () => observer.disconnect()
  }, [shouldFetch, scrollRoot])

  // Recover instantaneously if the browser already served this image synchronously from memory cache.
  useEffect(() => {
    if (!shouldFetch || loaded || failed) return
    const img = imgRef.current
    if (img && img.complete && img.naturalWidth > 0) {
      setLoaded(true)
    }
  }, [shouldFetch, src, loaded, failed])

  const handleRetry = () => {
    setFailed(false)
    setLoaded(false)
    setShouldFetch(true)
    setRetryKey((k) => k + 1)
  }

  if (failed) {
    if (page === 1) {
      return (
        <div
          ref={frameRef}
          className="flex flex-col items-center justify-center gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 px-5 py-8 text-center"
        >
          <AlertTriangle className="size-5 text-[var(--accent)]" />
          <div className="space-y-1">
            <div className="text-xs font-medium text-[var(--fg)]">
              Preview unavailable for {filename}
            </div>
            <div className="text-[11px] text-[var(--muted)]">
              The pure-Rust renderer could not rasterize {unitPrefix.toLowerCase()} 1.
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleRetry}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
            >
              <RefreshCw className="size-3" />
              <span>Retry</span>
            </button>
            {onSwitchToSource ? (
              <button
                type="button"
                onClick={onSwitchToSource}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
              >
                <Code className="size-3" />
                <span>View Source</span>
              </button>
            ) : null}
          </div>
        </div>
      )
    }

    return (
      <div
        ref={frameRef}
        className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)]/40 px-3.5 py-2.5 text-[11.5px] text-[var(--muted)]"
      >
        <span className="inline-flex items-center gap-1.5">
          <AlertTriangle className="size-3.5 text-[var(--accent)]" />
          <span>
            {unitPrefix} {page} failed to render
          </span>
        </span>
        <button
          type="button"
          onClick={handleRetry}
          className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
        >
          <RefreshCw className="size-3" />
          <span>Retry</span>
        </button>
      </div>
    )
  }

  return (
    <div
      ref={frameRef}
      className="w-full overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/35 shadow-[0_6px_24px_rgba(0,0,0,0.18)]"
    >
      <div className={cn('relative w-full', !loaded && placeholderAspect)}>
        {!loaded ? (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-[var(--surface)]/55">
            <Loader2 className="size-4 animate-spin text-[var(--muted)]" />
          </div>
        ) : null}
        {shouldFetch ? (
          <img
            ref={imgRef}
            src={src}
            alt={`${filename} ${unitPrefix} ${page}`}
            decoding="async"
            onLoad={() => setLoaded(true)}
            onError={() => setFailed(true)}
            className={cn(
              'block w-full object-contain transition-opacity duration-200',
              loaded ? 'h-auto opacity-100' : 'absolute inset-0 h-full opacity-0',
            )}
          />
        ) : null}
        {loaded && totalPages > 0 && badgeStyle !== 'hidden' ? (
          <span
            className={cn(
              'pointer-events-none absolute right-2.5 bottom-2.5 font-mono text-[10.5px] font-medium tabular-nums',
              badgeStyle === 'floating_pill'
                ? 'rounded-md border border-[var(--border)]/80 bg-[var(--bg)]/85 px-2 py-0.5 text-[var(--fg)] backdrop-blur-md'
                : 'px-1.5 py-0.5 text-[var(--muted)]',
            )}
          >
            {unitPrefix} {page} / {totalPages}
          </span>
        ) : null}
      </div>

      <AnimatePresence initial={false}>
        {loaded && showSpeakerNotes && speakerNotes ? (
          <motion.div
            key={`slide-notes-${page}`}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.18, ease: PANEL_EASE }}
            className="overflow-hidden border-t border-[var(--border)] bg-[var(--surface)]/75"
          >
            <div className="px-3.5 py-2.5">
              <div className="border-l-2 border-[var(--accent)] pl-2.5">
                <div className="font-mono text-[10px] tracking-wide text-[var(--muted)] uppercase">
                  Speaker Notes · {unitPrefix} {page}
                </div>
                <p className="mt-1 text-[12px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]/90">
                  {speakerNotes}
                </p>
              </div>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
})

function SheetGridViewer({
  inspectData,
  activeSheet,
  onSelectSheet,
  loading,
}: {
  inspectData: InspectSnapshot | null
  activeSheet: string | null
  onSelectSheet: (sheet: string) => void
  loading: boolean
}) {
  const sheets = inspectData?.sheets ?? []
  const slice = inspectData?.range_slice
  const headers = slice?.headers ?? []
  const rows = slice?.rows ?? []

  if (loading && rows.length === 0 && !inspectData?.markdown) {
    return (
      <div className="flex items-center gap-2 px-5 py-8 text-xs text-[var(--muted)]">
        <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
        <span>Loading spreadsheet…</span>
      </div>
    )
  }

  if (headers.length === 0 && rows.length === 0) {
    return inspectData?.markdown ? (
      <div className="mx-auto w-full max-w-3xl px-5 py-5">
        <Markdown>{inspectData.markdown}</Markdown>
      </div>
    ) : (
      <div className="px-5 py-8 text-xs text-[var(--muted)]">Spreadsheet has no visible cells.</div>
    )
  }

  return (
    <div className="flex h-full flex-col">
      {sheets.length > 1 ? (
        <div
          onWheel={handleHorizontalWheel}
          className="zenko-micro-scroll-x flex shrink-0 items-center gap-1 overflow-x-auto border-b border-[var(--border)] bg-[var(--surface)]/45 px-3 pt-1.5 pb-2"
        >
          {sheets.map((sh) => {
            const selected = (activeSheet || inspectData?.active_sheet) === sh.name
            return (
              <button
                key={sh.name}
                type="button"
                onClick={() => onSelectSheet(sh.name)}
                className={cn(
                  'inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                  selected
                    ? 'border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:bg-[var(--bg)]/55 hover:text-[var(--fg)]',
                )}
              >
                <Table2 className="size-3 text-[var(--accent)]" />
                <span>{sh.name}</span>
              </button>
            )
          })}
        </div>
      ) : null}

      <div className="min-h-0 flex-1 overflow-auto p-3">
        <div className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/30">
          <table className="w-full border-collapse text-left font-mono text-[11.5px]">
            {headers.length > 0 ? (
              <thead>
                <tr className="border-b border-[var(--border)] bg-[var(--surface)]">
                  <th className="w-9 border-r border-[var(--border)] px-2 py-1.5 text-center text-[10px] text-[var(--muted)]">
                    #
                  </th>
                  {headers.map((col, idx) => (
                    <th
                      key={`${col}-${idx}`}
                      className="border-r border-[var(--border)]/70 px-2.5 py-1.5 font-semibold text-[var(--fg)] last:border-r-0"
                    >
                      {col}
                    </th>
                  ))}
                </tr>
              </thead>
            ) : null}
            <tbody>
              {rows.map((row, rIdx) => (
                <tr
                  key={rIdx}
                  className="border-b border-[var(--border)]/50 transition-colors last:border-b-0 hover:bg-[var(--surface)]/55"
                >
                  <td className="border-r border-[var(--border)] bg-[var(--surface)]/40 px-2 py-1 text-center text-[10px] text-[var(--muted)] tabular-nums">
                    {rIdx + 1}
                  </td>
                  {row.map((cell, cIdx) => (
                    <td
                      key={cIdx}
                      className="max-w-[220px] truncate border-r border-[var(--border)]/40 px-2.5 py-1 text-[var(--fg)] last:border-r-0"
                    >
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>

      {rows.length >= 40 || inspectData?.markdown_truncated ? (
        <div className="shrink-0 border-t border-[var(--border)] bg-[var(--surface)]/45 px-3 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
          Showing top {rows.length} rows — use Download for the complete workbook.
        </div>
      ) : null}
    </div>
  )
}

export function GlobalPreviewSidebar({
  inlinePreview = false,
  uiOverride,
  hidden = false,
  openPhase = true,
  exiting = false,
}: {
  inlinePreview?: boolean
  uiOverride?: UiCustomization
  hidden?: boolean
  openPhase?: boolean
  exiting?: boolean
}) {
  const ctx = useGlobalPreview()
  const reducedMotion = useReducedMotion()

  // Demo state for live interactive Appearance Studio preview mode
  const [demoTabs, setDemoTabs] = useState<GlobalPreviewItem[]>([...STUDIO_DEMO_TABS])
  const [demoActiveId, setDemoActiveId] = useState<string>(STUDIO_DEMO_TABS[0].id)

  const previewConfig: ResolvedPreviewSidebarConfig = inlinePreview
    ? resolvePreviewSidebarConfig(uiOverride?.components.preview_sidebar)
    : ctx.previewConfig
  const iconStyle: ZCraftIconStyle = inlinePreview
    ? ((uiOverride?.components.chat_page.chatcn_zcraft_icon_style as ZCraftIconStyle) || 'colored')
    : ctx.iconStyle
  const sidebarChrome = inlinePreview
    ? (uiOverride ? resolveComponentChrome(uiOverride.components.chat_page, 'preview_sidebar') : '')
    : ctx.sidebarChrome
  const sidebarTabsChrome = inlinePreview
    ? (uiOverride
        ? resolveComponentChrome(uiOverride.components.chat_page, 'preview_sidebar_tabs')
        : '')
    : ctx.sidebarTabsChrome
  const sidebarToolbarChrome = inlinePreview
    ? (uiOverride
        ? resolveComponentChrome(uiOverride.components.chat_page, 'preview_sidebar_toolbar')
        : '')
    : ctx.sidebarToolbarChrome

  const lastTabsRef = useRef<readonly GlobalPreviewItem[]>([])
  const lastTargetRef = useRef<GlobalPreviewItem | null>(null)
  const liveTabs = inlinePreview ? demoTabs : ctx.openTabs
  const liveTarget = inlinePreview
    ? (demoTabs.find((t) => t.id === demoActiveId) ?? demoTabs[0] ?? null)
    : ctx.activeItem
  if (liveTabs.length > 0) lastTabsRef.current = liveTabs
  if (liveTarget) lastTargetRef.current = liveTarget
  const tabs = liveTabs.length > 0 ? liveTabs : !openPhase ? lastTabsRef.current : []
  const target = liveTarget ?? (!openPhase ? lastTargetRef.current : null)

  const [isDesktop, setIsDesktop] = useState(() =>
    typeof window !== 'undefined'
      ? window.matchMedia('(min-width: 1024px)').matches
      : true,
  )
  const [expanded, setExpanded] = useState(false)
  const [viewMode, setViewMode] = useState<'preview' | 'source'>('preview')
  const [sheetPrintMode, setSheetPrintMode] = useState(false)
  const [showSlideNotes, setShowSlideNotes] = useState(false)
  const [activeSheet, setActiveSheet] = useState<string | null>(null)
  const [fileMeta, setFileMeta] = useState<ZCraftFileMeta | null>(null)
  const [inspectData, setInspectData] = useState<InspectSnapshot | null>(null)
  const [rawTextContent, setRawTextContent] = useState<string>('')
  const [contentLoading, setContentLoading] = useState(false)
  const [liveQa, setLiveQa] = useState<GlobalPreviewQaPayload | null>(null)
  const [qaLoading, setQaLoading] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const [newTabOpen, setNewTabOpen] = useState(false)
  const [newTabInput, setNewTabInput] = useState('')
  const [quickCategory, setQuickCategory] = useState<PreviewLauncherCategory>('all')
  const [launcherQuery, setLauncherQuery] = useState('')
  const [quickFiles, setQuickFiles] = useState<QuickOpenFileEntry[]>([])
  const [quickFilesLoading, setQuickFilesLoading] = useState(false)
  const [browserLaunchBusy, setBrowserLaunchBusy] = useState(false)
  const [destinations, setDestinations] = useState<ZCraftCopyDestination[]>([])
  const [copyBusy, setCopyBusy] = useState(false)
  const [openBusy, setOpenBusy] = useState<'file' | 'folder' | null>(null)
  const [copiedFlash, setCopiedFlash] = useState(false)
  const [actionStatus, setActionStatus] = useState<string | null>(null)
  const [websiteDraftUrl, setWebsiteDraftUrl] = useState('')
  const [iframeReloadKey, setIframeReloadKey] = useState(0)
  const [scrollEl, setScrollEl] = useState<HTMLDivElement | null>(null)
  const [blendViewMode, setBlendViewMode] = useState<'3d' | 'scene'>('3d')

  const menuRef = useRef<HTMLDivElement>(null)
  const newTabRef = useRef<HTMLDivElement>(null)
  const statusTimerRef = useRef<number | null>(null)
  const copiedTimerRef = useRef<number | null>(null)
  const activeTabIdRef = useRef<string | null>(target?.id ?? null)
  const sheetReqSeqRef = useRef(0)
  activeTabIdRef.current = target?.id ?? null

  const flashStatus = useCallback((msg: string) => {
    setActionStatus(msg)
    if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current)
    statusTimerRef.current = window.setTimeout(() => setActionStatus(null), 2400)
  }, [])

  useEffect(() => {
    return () => {
      if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current)
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
    }
  }, [])

  useEffect(() => {
    if (inlinePreview) return
    const mq = window.matchMedia('(min-width: 1024px)')
    const sync = () => setIsDesktop(mq.matches)
    sync()
    mq.addEventListener('change', sync)
    window.addEventListener('resize', sync)
    return () => {
      mq.removeEventListener('change', sync)
      window.removeEventListener('resize', sync)
    }
  }, [inlinePreview])

  // Close popovers on outside click
  useEffect(() => {
    if (!menuOpen && !newTabOpen) return
    const onPointerDown = (e: PointerEvent) => {
      const node = e.target as Node
      if (menuOpen && menuRef.current && !menuRef.current.contains(node)) setMenuOpen(false)
      if (newTabOpen && newTabRef.current && !newTabRef.current.contains(node)) setNewTabOpen(false)
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [menuOpen, newTabOpen])

  // Escape closes popovers or the global preview sidebar
  useEffect(() => {
    if (inlinePreview || !target || hidden) return
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
      if (e.key === 'Escape') {
        e.preventDefault()
        if (newTabOpen) setNewTabOpen(false)
        else if (menuOpen) setMenuOpen(false)
        else ctx.closeAll()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [ctx, hidden, inlinePreview, menuOpen, newTabOpen, target])

  // Load metadata & content whenever the active tab changes
  useEffect(() => {
    if (!target) return
    setViewMode('preview')
    setBlendViewMode('3d')
    setSheetPrintMode(false)
    setShowSlideNotes(false)
    setActiveSheet(null)
    setLiveQa(target.embeddedQa ?? null)
    setMenuOpen(false)
    setActionStatus(null)
    setFileMeta(null)
    setInspectData(null)
    setRawTextContent(target.inlineContent ?? '')
    setWebsiteDraftUrl(target.url ?? '')
    setIframeReloadKey(0)

    if (inlinePreview || target.kind === 'website' || !target.path) {
      setContentLoading(false)
      return
    }

    setContentLoading(true)
    const controller = new AbortController()
    let active = true

    void fetchZCraftFileMeta(target.path, controller.signal).then((meta) => {
      if (active && meta) setFileMeta(meta)
    })

    if (target.kind === 'document' || target.kind === 'sheet') {
      void fetch(buildZCraftInspectUrl(target.path), { signal: controller.signal })
        .then((resp) => (resp.ok ? resp.json() : null))
        .then((data: InspectSnapshot | null) => {
          if (active && data) {
            setInspectData(data)
            if (data.active_sheet) setActiveSheet(data.active_sheet)
            if (data.markdown) setRawTextContent(data.markdown)
          }
        })
        .catch(() => {})
        .finally(() => {
          if (active) setContentLoading(false)
        })
    } else if (target.kind === 'markdown' || target.kind === 'code') {
      void fetch(buildZCraftDownloadUrl(target.path), { signal: controller.signal })
        .then(async (resp) => {
          if (!resp.ok) return ''
          const { text, truncated } = await readResponseTextCapped(resp, MAX_RAW_PREVIEW_BYTES)
          return truncated
            ? `${text}\n\n… (truncated at 1 MiB — use Download for full file)`
            : text
        })
        .then((text) => {
          if (active) setRawTextContent(text)
        })
        .catch(() => {})
        .finally(() => {
          if (active) setContentLoading(false)
        })
    } else {
      setContentLoading(false)
    }

    return () => {
      active = false
      controller.abort()
    }
  }, [inlinePreview, target?.id, target?.path, target?.url, target?.kind, target?.inlineContent])

  // Reload only the targeted spreadsheet range slice when switching sheets (merges into existing sheet list)
  const handleSelectSheet = useCallback(
    async (sheetName: string) => {
      setActiveSheet(sheetName)
      if (inlinePreview || !target?.path) return
      const reqTabId = target.id
      const seq = ++sheetReqSeqRef.current
      setContentLoading(true)
      try {
        const resp = await fetch(
          buildZCraftInspectUrl(target.path, { sheet: sheetName, rangeOnly: true }),
        )
        if (!resp.ok) return
        const data = (await resp.json()) as InspectSnapshot
        if (activeTabIdRef.current !== reqTabId || sheetReqSeqRef.current !== seq) return
        setInspectData((prev) => ({
          ...(prev ?? {}),
          active_sheet: data.active_sheet ?? sheetName,
          range_slice: data.range_slice ?? prev?.range_slice,
        }))
      } catch {
        // Ignore transient network errors cleanly
      } finally {
        if (activeTabIdRef.current === reqTabId && sheetReqSeqRef.current === seq) {
          setContentLoading(false)
        }
      }
    },
    [inlinePreview, target?.id, target?.path],
  )

  const handleSwitchToSource = useCallback(() => {
    setViewMode('source')
  }, [])

  const slideNotesByPage = useMemo(() => {
    const map = new Map<number, string>()
    if (target?.ext === 'pptx' && Array.isArray(inspectData?.slides)) {
      for (const slide of inspectData.slides) {
        const text = slide.notes?.trim()
        if (text) map.set(slide.index + 1, text)
      }
    }
    return map
  }, [target?.ext, inspectData?.slides])

  const loadQuickFiles = useCallback(async () => {
    if (inlinePreview) return
    setQuickFilesLoading(true)
    try {
      const [hubResp, wsResp] = await Promise.all([
        fetch('/api/hub').catch(() => null),
        fetch('/api/workspace/files?q=&limit=80').catch(() => null),
      ])
      const entries: QuickOpenFileEntry[] = []
      const seen = new Set<string>()
      const pushUnique = (entry: QuickOpenFileEntry) => {
        if (seen.has(entry.path)) return
        seen.add(entry.path)
        entries.push(entry)
      }
      if (hubResp && hubResp.ok) {
        const hubData = (await hubResp.json()) as {
          categories?: Array<{ files?: Array<{ rel_path?: string; name?: string }> }>
        }
        for (const cat of hubData.categories ?? []) {
          for (const f of cat.files ?? []) {
            if (f.rel_path) {
              pushUnique({
                path: f.rel_path.startsWith('hub:') ? f.rel_path : `hub:${f.rel_path}`,
                name: f.name || f.rel_path,
                source: 'hub',
              })
            }
          }
        }
      }
      if (wsResp && wsResp.ok) {
        const wsData = (await wsResp.json()) as { files?: Array<{ path?: string; name?: string }> }
        for (const f of wsData.files ?? []) {
          if (f.path) {
            pushUnique({ path: f.path, name: f.name || f.path, source: 'workspace' })
          }
        }
      }
      setQuickFiles(entries.slice(0, 120))
    } finally {
      setQuickFilesLoading(false)
    }
  }, [inlinePreview])

  useEffect(() => {
    if (inlinePreview || target?.kind !== 'launcher') return
    setLauncherQuery('')
    void loadQuickFiles()
  }, [inlinePreview, loadQuickFiles, target?.kind, target?.launcherCategory])

  const filteredQuickFiles = useMemo(() => {
    const q = newTabInput.trim().toLowerCase()
    return quickFiles.filter((f) => {
      if (quickCategory !== 'all' && !matchesPreviewCategory(extFromPath(f.path), quickCategory)) {
        return false
      }
      if (!q) return true
      return f.name.toLowerCase().includes(q) || f.path.toLowerCase().includes(q)
    })
  }, [quickFiles, newTabInput, quickCategory])

  // Populate quick-open file suggestions when clicking `+`
  const openQuickNewTabPopover = async () => {
    const next = !newTabOpen
    setNewTabOpen(next)
    setNewTabInput('')
    setQuickCategory('all')
    if (!next || inlinePreview) return
    await loadQuickFiles()
  }

  const handleQuickOpenSubmit = (e: FormEvent) => {
    e.preventDefault()
    const raw = newTabInput.trim()
    if (!raw) return
    const ext = extFromPath(raw)
    const looksLikeUrl =
      raw.startsWith('http://') ||
      raw.startsWith('https://') ||
      (raw.includes('.') &&
        !raw.includes('/') &&
        !raw.includes('\\') &&
        !raw.startsWith('hub:') &&
        !KNOWN_QUICK_OPEN_FILE_EXTS.has(ext))
    if (looksLikeUrl) {
      const webItem = createWebsitePreviewItem(raw)
      if (webItem) {
        if (inlinePreview) {
          setDemoTabs((prev) => (prev.some((t) => t.id === webItem.id) ? prev : [...prev, webItem]))
          setDemoActiveId(webItem.id)
        } else {
          ctx.openItem(webItem)
        }
        setNewTabOpen(false)
        setNewTabInput('')
        return
      }
    }
    const fileItem = createFilePreviewItem(raw)
    if (inlinePreview) {
      setDemoTabs((prev) => (prev.some((t) => t.id === fileItem.id) ? prev : [...prev, fileItem]))
      setDemoActiveId(fileItem.id)
    } else {
      ctx.openItem(fileItem)
    }
    setNewTabOpen(false)
    setNewTabInput('')
  }

  if (!target || (hidden && !inlinePreview)) return null

  const filePath = target.path ?? ''
  const canRasterPreview = Boolean(filePath && ZCRAFT_PREVIEWABLE_EXTS.has(target.ext))
  const desc = getZCraftFormatDescriptor(target.ext)
  const downloadUrl = filePath ? buildZCraftDownloadUrl(filePath) : ''
  const canOpenLocal = Boolean(fileMeta?.can_open_local && filePath)
  const displayDir = fileMeta?.display_dir || (filePath ? dirNameFromPath(filePath) : '')
  const fullLocalPath = fileMeta?.local_path || filePath
  const textPayload = rawTextContent.trim() || inspectData?.markdown?.trim() || ''

  const fullPageCount = Math.max(
    1,
    inspectData?.page_count ?? target.pageCount ?? liveQa?.unit_count ?? 1,
  )
  const totalPages = Math.min(PREVIEW_MAX_PAGE, fullPageCount)
  const unitPrefix = target.ext === 'pptx' ? 'Slide' : 'Page'
  const hasAnySlideNotes = target.ext === 'pptx' && slideNotesByPage.size > 0

  const handleCopyText = async (text: string, label: string) => {
    if (!text) return
    try {
      await navigator.clipboard.writeText(text)
      setCopiedFlash(true)
      flashStatus(label)
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
      copiedTimerRef.current = window.setTimeout(() => setCopiedFlash(false), 1600)
    } catch {
      flashStatus('Clipboard copy failed')
    }
  }

  const handlePrimaryCopy = async () => {
    if (target.kind === 'website' && target.url) {
      await handleCopyText(target.url, 'Copied URL')
      return
    }
    if ((viewMode === 'source' || target.kind === 'markdown' || target.kind === 'code') && textPayload) {
      await handleCopyText(textPayload, 'Copied content')
      return
    }
    await handleCopyText(fullLocalPath || target.title, 'Copied local path')
  }

  const handleLocalOpen = async (mode: 'file' | 'folder', e?: MouseEvent) => {
    e?.stopPropagation()
    if (!filePath || openBusy || inlinePreview) return
    if (!canOpenLocal) {
      if (mode === 'folder') await handleCopyText(fullLocalPath, 'Copied local path')
      return
    }
    const reqTabId = target.id
    setOpenBusy(mode)
    try {
      const res = await openLocalZCraftPath(filePath, mode)
      if (activeTabIdRef.current !== reqTabId) return
      if (res.ok) {
        flashStatus(
          mode === 'folder'
            ? `Opened ${res.display_dir ?? displayDir}`
            : `Opened ${res.filename ?? target.title}`,
        )
      } else {
        flashStatus(res.error ?? `Could not open ${mode}`)
      }
    } finally {
      setOpenBusy(null)
    }
  }

  const toggleMenu = async () => {
    const next = !menuOpen
    setMenuOpen(next)
    if (next && !inlinePreview && destinations.length === 0) {
      try {
        const resp = await fetch(ZCRAFT_API.destinations)
        if (resp.ok) {
          const data = (await resp.json()) as { destinations?: ZCraftCopyDestination[] }
          if (Array.isArray(data.destinations)) setDestinations(data.destinations)
        }
      } catch {
        // Ignore offline errors cleanly
      }
    }
  }

  const handleSaveCopy = async (targetId: string) => {
    if (!filePath || copyBusy || inlinePreview) return
    const reqTabId = target.id
    setCopyBusy(true)
    try {
      const resp = await fetch(ZCRAFT_API.copy, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source: filePath, target_id: targetId }),
      })
      const data = (await resp.json()) as { ok?: boolean; display_path?: string; error?: string }
      if (activeTabIdRef.current !== reqTabId) return
      if (resp.ok && data.ok) {
        flashStatus(`Saved to ${data.display_path ?? targetId}`)
        setMenuOpen(false)
      } else {
        flashStatus(data.error ?? 'Failed to save copy')
      }
    } catch {
      if (activeTabIdRef.current === reqTabId) flashStatus('Failed to save copy')
    } finally {
      setCopyBusy(false)
    }
  }

  const runLiveQa = async () => {
    if (!filePath || qaLoading || inlinePreview) return
    const reqTabId = target.id
    setQaLoading(true)
    try {
      const resp = await fetch(`${ZCRAFT_API.qa}?path=${encodeURIComponent(filePath)}`)
      if (resp.ok) {
        const data = (await resp.json()) as { qa?: GlobalPreviewQaPayload }
        if (activeTabIdRef.current === reqTabId && data.qa) {
          setLiveQa(data.qa)
          flashStatus(`QA ${data.qa.score_0_100}/100`)
        }
      }
    } finally {
      setQaLoading(false)
    }
  }

  const handleSelectTab = (id: string) => {
    if (inlinePreview) setDemoActiveId(id)
    else ctx.selectTab(id)
  }

  const handleCloseTab = (id: string) => {
    if (inlinePreview) {
      if (demoTabs.length <= 1) return
      const next = demoTabs.filter((t) => t.id !== id)
      setDemoTabs(next)
      if (demoActiveId === id) setDemoActiveId(next[0].id)
      return
    }
    ctx.closeTab(id)
  }

  const handleWebsiteNavigate = (e: FormEvent) => {
    e.preventDefault()
    const normalized = normalizeSafeWebsiteUrl(websiteDraftUrl)
    if (!normalized) {
      flashStatus('Enter a valid http(s) URL')
      return
    }
    if (inlinePreview) {
      setDemoTabs((prev) =>
        prev.map((t) => (t.id === target.id ? { ...t, url: normalized } : t)),
      )
    } else {
      ctx.navigateWebsiteTab(target.id, normalized)
    }
    setWebsiteDraftUrl(normalized)
    setIframeReloadKey((k) => k + 1)
  }

  const handleOpenFullscreenInZenkoBrowser = async (explicitUrl?: string) => {
    if (inlinePreview || browserLaunchBusy) return
    const launchUrl =
      explicitUrl ||
      (target.kind === 'launcher'
        ? null
        : buildFullscreenPreviewUrl({
            kind: target.kind,
            path: target.path,
            url: target.url,
            title: target.title,
            ext: target.ext,
            demo: target.demoPreset,
          }))
    if (!launchUrl) {
      flashStatus('Select a preview item first')
      return
    }
    setBrowserLaunchBusy(true)
    try {
      const res = await openUrlInZenkoBrowser(launchUrl, { fullscreen: true })
      flashStatus(res.ok ? 'Opened in ZBrowser' : res.error || 'Opened in browser')
    } finally {
      setBrowserLaunchBusy(false)
    }
  }

  const showSourceToggle =
    target.kind !== 'website' &&
    target.kind !== 'image' &&
    target.kind !== 'video' &&
    target.kind !== 'audio' &&
    target.kind !== 'model3d' &&
    target.kind !== 'launcher' &&
    !inspectData?.is_binary &&
    !target.ext.startsWith('blend')
  const desktopWidth = expanded ? '100%' : PREVIEW_WIDTH_DESKTOP[previewConfig.widthPreset]
  const effectiveAnimStyle: PreviewAnimationStyle = reducedMotion
    ? 'instant'
    : previewConfig.animationStyle

  const renderActiveContent = () => {
    if (target.kind === 'launcher') {
      const cat = target.launcherCategory || 'model3d'
      const catDesc = getPreviewCategoryDescriptor(cat)
      const CatIcon = CATEGORY_ICON_COMPONENTS[catDesc.iconKey]
      const query = launcherQuery.trim().toLowerCase()
      const matchingFiles = quickFiles.filter((f) => {
        if (cat !== 'all' && cat !== 'website' && !matchesPreviewCategory(extFromPath(f.path), cat)) {
          return false
        }
        if (!query) return true
        return f.name.toLowerCase().includes(query) || f.path.toLowerCase().includes(query)
      })

      const submitLauncherForm = (e: FormEvent) => {
        e.preventDefault()
        const raw = launcherQuery.trim()
        if (!raw) return
        if (cat === 'website' || raw.startsWith('http://') || raw.startsWith('https://')) {
          const webItem = createWebsitePreviewItem(raw)
          if (webItem) {
            ctx.openItem(webItem)
            setLauncherQuery('')
            return
          }
          flashStatus('Enter a valid http(s) URL')
          return
        }
        ctx.openItem(createFilePreviewItem(raw))
        setLauncherQuery('')
      }

      return (
        <div className="mx-auto flex w-full max-w-2xl flex-col gap-4 px-5 py-5">
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-start gap-2.5">
              <div className="mt-0.5 inline-flex size-8 shrink-0 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface)] text-[var(--accent)]">
                <CatIcon className="size-4" />
              </div>
              <div className="min-w-0">
                <div className="text-[14px] font-semibold text-[var(--fg)]">{catDesc.label}</div>
                <div className="mt-0.5 text-[11.5px] leading-relaxed text-[var(--muted)]">
                  {catDesc.description}
                </div>
              </div>
            </div>
            {cat !== 'website' ? (
              <button
                type="button"
                onClick={() => void loadQuickFiles()}
                className="inline-flex h-7 shrink-0 items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
              >
                <RefreshCw className={cn('size-3', quickFilesLoading && 'animate-spin')} />
                <span>Refresh</span>
              </button>
            ) : null}
          </div>

          <form onSubmit={submitLauncherForm} className="flex items-center gap-1.5">
            <input
              type="text"
              value={launcherQuery}
              onChange={(e) => setLauncherQuery(e.target.value)}
              placeholder={catDesc.placeholder}
              className="h-9 min-w-0 flex-1 rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 px-3 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
            />
            <button
              type="submit"
              className="h-9 shrink-0 rounded-xl bg-[var(--accent)] px-3 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              {cat === 'website' ? 'Preview' : 'Open'}
            </button>
            {cat === 'website' ? (
              <button
                type="button"
                onClick={() => {
                  const normalized = normalizeSafeWebsiteUrl(launcherQuery)
                  if (!normalized) {
                    flashStatus('Enter a valid http(s) URL')
                    return
                  }
                  void handleOpenFullscreenInZenkoBrowser(normalized)
                }}
                className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
              >
                <Maximize2 className="size-3.5" />
                <span>ZBrowser</span>
              </button>
            ) : null}
          </form>

          {cat === 'model3d' ? (
            <button
              type="button"
              onClick={() => ctx.openDemo3D()}
              className="group flex items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-3 text-left transition-colors hover:border-[var(--accent)]/65 hover:bg-[var(--surface)]"
            >
              <div className="flex items-center gap-2.5">
                <span className="inline-flex size-8 items-center justify-center rounded-lg bg-[var(--accent)]/14 text-[var(--accent)]">
                  <Sparkles className="size-4" />
                </span>
                <div>
                  <div className="text-[12.5px] font-medium text-[var(--fg)]">
                    Launch Interactive 3D Studio Showcase
                  </div>
                  <div className="text-[11px] text-[var(--muted)]">
                    Test live WebGL2 orbit, Studio PBR / Clay / Wireframe &amp; ZBrowser fullscreen
                  </div>
                </div>
              </div>
              <span className="shrink-0 font-mono text-[10.5px] text-[var(--accent)]">Open 3D →</span>
            </button>
          ) : null}

          {cat === 'website' ? (
            <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/45 p-3 text-[11.5px] text-[var(--muted)]">
              Paste any <span className="font-mono text-[var(--fg)]">https://</span> or local dev URL above to inspect it side-by-side in the Preview Sidebar, or click{' '}
              <span className="font-medium text-[var(--accent)]">ZBrowser</span> to launch it full screen directly inside your standalone ZBrowser.
            </div>
          ) : (
            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between px-0.5 font-mono text-[10px] tracking-wider text-[var(--muted)] uppercase">
                <span>
                  {catDesc.label} in Hub &amp; Workspace
                </span>
                <span>{matchingFiles.length} found</span>
              </div>
              {quickFilesLoading && matchingFiles.length === 0 ? (
                <div className="flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)]/40 px-3.5 py-4 text-xs text-[var(--muted)]">
                  <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                  <span>Scanning Hub &amp; workspace…</span>
                </div>
              ) : matchingFiles.length > 0 ? (
                <div className="grid grid-cols-1 gap-1.5">
                  {matchingFiles.slice(0, 32).map((f) => {
                    const ext = extFromPath(f.path)
                    return (
                      <button
                        key={f.path}
                        type="button"
                        onClick={() => ctx.openFile(f.path, { title: f.name })}
                        className="flex items-center justify-between gap-2.5 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/45 px-3 py-2 text-left transition-colors hover:border-[var(--accent)]/60 hover:bg-[var(--surface)]"
                      >
                        <div className="flex min-w-0 items-center gap-2.5">
                          <ZCraftFileIcon
                            ext={ext}
                            iconStyle={iconStyle}
                            size="sm"
                            className="!size-6 shrink-0"
                          />
                          <div className="min-w-0">
                            <div className="truncate text-[12px] font-medium text-[var(--fg)]">
                              {f.name}
                            </div>
                            <div className="truncate font-mono text-[10px] text-[var(--muted)]">
                              {f.path}
                            </div>
                          </div>
                        </div>
                        <span className="shrink-0 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)] uppercase">
                          {f.source}
                        </span>
                      </button>
                    )
                  })}
                </div>
              ) : (
                <div className="rounded-xl border border-dashed border-[var(--border)] bg-[var(--surface)]/30 px-4 py-6 text-center text-xs text-[var(--muted)]">
                  No matching {catDesc.label.toLowerCase()} files found yet. Generate one with Zenko or enter any relative workspace / <span className="font-mono">hub:</span> path above.
                </div>
              )}
            </div>
          )}
        </div>
      )
    }

    if (target.kind === 'website') {
      const safeUrl = target.url || ''
      if (inlinePreview) {
        return (
          <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
            <Globe className="size-8 text-[var(--accent)]" />
            <div className="font-mono text-xs text-[var(--fg)]">{safeUrl}</div>
            <div className="max-w-xs text-[11.5px] text-[var(--muted)]">
              Live sandboxed website preview renders here with editable URL bar, Reload, and 1-click Full Screen in ZBrowser.
            </div>
          </div>
        )
      }
      return (
        <div className="flex h-full flex-col">
          <div className="relative min-h-0 flex-1 bg-white">
            <iframe
              key={`${target.id}-${safeUrl}-${iframeReloadKey}`}
              src={safeUrl}
              title={target.title}
              sandbox={
                isLoopbackWebsiteUrl(safeUrl)
                  ? 'allow-scripts allow-forms allow-popups allow-popups-to-escape-sandbox'
                  : 'allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox'
              }
              referrerPolicy="no-referrer"
              className="h-full w-full border-0"
            />
          </div>
          <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1.5 text-[11px] text-[var(--muted)]">
            <span className="truncate">
              If a website blocks embedded frames, open it full screen in ZBrowser.
            </span>
            <button
              type="button"
              onClick={() => void handleOpenFullscreenInZenkoBrowser(safeUrl)}
              className="inline-flex shrink-0 cursor-pointer items-center gap-1 font-medium text-[var(--accent)] hover:underline"
            >
              <span>ZBrowser</span>
              <ExternalLink className="size-3" />
            </button>
          </div>
        </div>
      )
    }

    if (target.kind === 'image') {
      const mediaUrl = filePath ? buildZCraftInlineMediaUrl(filePath) : downloadUrl
      const compareCandidates = tabs
        .filter((t) => t.kind === 'image' && t.id !== target.id && Boolean(t.path || t.url))
        .map((t) => ({
          id: t.id,
          title: t.title,
          src: t.path ? buildZCraftInlineMediaUrl(t.path) : (t.url || ''),
          ext: t.ext,
        }))
        .filter((c) => c.src.length > 0)
      return mediaUrl ? (
        <ZenkoImageSvgInspector
          key={mediaUrl}
          src={mediaUrl}
          ext={target.ext}
          title={target.title}
          filePath={filePath || undefined}
          fileBytes={fileMeta?.bytes ?? target.bytes}
          compareCandidates={compareCandidates}
          onOpenResultPath={
            !inlinePreview ? (hubPath) => ctx.openItem(createFilePreviewItem(hubPath)) : undefined
          }
          onOpenFullscreenBrowser={
            !inlinePreview ? () => void handleOpenFullscreenInZenkoBrowser() : undefined
          }
        />
      ) : (
        <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
          Image source unavailable.
        </div>
      )
    }

    if (target.kind === 'zstudio_project') {
      return filePath ? (
        <ZenkoProjectStudioInspector
          key={filePath}
          filePath={filePath}
          title={target.title}
          onOpenResultPath={
            !inlinePreview ? (hubPath) => ctx.openItem(createFilePreviewItem(hubPath)) : undefined
          }
          onOpenFullscreenBrowser={
            !inlinePreview ? () => void handleOpenFullscreenInZenkoBrowser() : undefined
          }
        />
      ) : (
        <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
          ZStudio project path unavailable.
        </div>
      )
    }

    if (target.kind === 'model3d') {
      const meshUrl = filePath ? buildZCraftInlineMediaUrl(filePath) : downloadUrl
      return meshUrl || target.demoPreset ? (
        <ZenkoModel3DViewer
          key={meshUrl || target.demoPreset}
          src={meshUrl || undefined}
          ext={target.ext}
          title={target.title}
          demoPreset={target.demoPreset}
          onOpenResultPath={
            !inlinePreview ? (hubPath) => ctx.openItem(createFilePreviewItem(hubPath)) : undefined
          }
          onOpenFullscreenBrowser={
            !inlinePreview ? () => void handleOpenFullscreenInZenkoBrowser() : undefined
          }
        />
      ) : (
        <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
          3D model source unavailable.
        </div>
      )
    }

    if (target.kind === 'video') {
      const videoUrl = filePath ? buildZCraftInlineMediaUrl(filePath) : null
      return videoUrl ? (
        <ZenkoVideoStudioInspector
          key={videoUrl}
          src={videoUrl}
          title={target.title}
          filePath={filePath || undefined}
          fileBytes={fileMeta?.bytes ?? target.bytes}
          onOpenResultPath={
            !inlinePreview ? (hubPath) => ctx.openItem(createFilePreviewItem(hubPath)) : undefined
          }
          onOpenFullscreenBrowser={
            !inlinePreview ? () => void handleOpenFullscreenInZenkoBrowser() : undefined
          }
        />
      ) : (
        <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
          Video source unavailable.
        </div>
      )
    }

    if (target.kind === 'audio') {
      const audioUrl = filePath ? buildZCraftInlineMediaUrl(filePath) : null
      return audioUrl ? (
        <ZenkoAudioStudioInspector
          key={audioUrl}
          src={audioUrl}
          title={target.title}
          ext={target.ext}
          fileBytes={fileMeta?.bytes ?? target.bytes}
          onOpenFullscreenBrowser={
            !inlinePreview ? () => void handleOpenFullscreenInZenkoBrowser() : undefined
          }
        />
      ) : (
        <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
          Audio source unavailable.
        </div>
      )
    }

    if (viewMode === 'source') {
      return (
        <div className="mx-auto w-full max-w-3xl px-5 py-5">
          {contentLoading && !textPayload ? (
            <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
              <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
              <span>Loading source…</span>
            </div>
          ) : textPayload ? (
            <pre className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 p-4 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]">
              {textPayload}
            </pre>
          ) : (
            <div className="py-10 text-center text-xs text-[var(--muted)]">
              Source text is unavailable for this file.
            </div>
          )}
        </div>
      )
    }

    if (target.kind === 'sheet') {
      if (sheetPrintMode && canRasterPreview && !inlinePreview) {
        return (
          <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-5 py-5">
            {Array.from({ length: totalPages }, (_, idx) => idx + 1).map((pageNum) => (
              <PreviewPageFrame
                key={`${filePath}-${pageNum}`}
                path={filePath}
                ext={target.ext}
                filename={target.title}
                page={pageNum}
                totalPages={totalPages}
                unitPrefix="Sheet"
                badgeStyle={previewConfig.pageBadgeStyle}
                scrollRoot={scrollEl}
                onSwitchToSource={handleSwitchToSource}
              />
            ))}
            {fullPageCount > PREVIEW_MAX_PAGE ? (
              <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/45 px-3.5 py-2.5 text-center font-mono text-[11px] text-[var(--muted)]">
                Showing first {PREVIEW_MAX_PAGE} of {fullPageCount} sheets — download or open locally for all pages.
              </div>
            ) : null}
          </div>
        )
      }
      if (inlinePreview && textPayload) {
        return (
          <div className="mx-auto w-full max-w-3xl px-5 py-5">
            <Markdown>{textPayload}</Markdown>
          </div>
        )
      }
      return (
        <SheetGridViewer
          inspectData={inspectData}
          activeSheet={activeSheet}
          onSelectSheet={(sh) => void handleSelectSheet(sh)}
          loading={contentLoading}
        />
      )
    }

    if (target.kind === 'markdown') {
      return (
        <div className="mx-auto w-full max-w-2xl px-6 py-6">
          {contentLoading && !textPayload ? (
            <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
              <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
              <span>Loading Markdown…</span>
            </div>
          ) : textPayload ? (
            <Markdown>{textPayload}</Markdown>
          ) : (
            <div className="py-8 text-xs text-[var(--muted)]">Empty Markdown document.</div>
          )}
        </div>
      )
    }

    if (target.kind === 'code') {
      if (target.ext === 'html' && textPayload && !inlinePreview) {
        return (
          <iframe
            title={target.title}
            srcDoc={textPayload}
            sandbox="allow-scripts"
            className="h-full w-full border-0 bg-white"
          />
        )
      }
      if (!contentLoading && textPayload && looksLikeBinaryText(textPayload)) {
        return (
          <div className="mx-auto flex w-full max-w-lg flex-col items-center gap-4 px-6 py-12 text-center">
            <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
            <div>
              <div className="text-sm font-medium text-[var(--fg)]">{target.title}</div>
              <div className="mt-1 font-mono text-[11px] text-[var(--muted)]">
                Binary file · {formatHumanBytes(fileMeta?.bytes ?? target.bytes)} · cannot be rendered as plain text
              </div>
            </div>
            <div className="flex flex-wrap items-center justify-center gap-2">
              {canOpenLocal ? (
                <button
                  type="button"
                  onClick={(e) => void handleLocalOpen('file', e)}
                  className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 text-xs font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
                >
                  <ExternalLink className="size-3.5" />
                  <span>Open Locally</span>
                </button>
              ) : null}
              {downloadUrl ? (
                <a
                  href={downloadUrl}
                  download={target.title}
                  className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3 text-xs font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
                >
                  <Download className="size-3.5 text-[var(--muted)]" />
                  <span>Download</span>
                </a>
              ) : null}
            </div>
          </div>
        )
      }
      return (
        <div className="mx-auto w-full max-w-3xl px-5 py-5">
          {contentLoading && !textPayload ? (
            <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
              <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
              <span>Loading file…</span>
            </div>
          ) : (
            <pre className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 p-4 font-mono text-[12px] leading-relaxed text-[var(--fg)]">
              {textPayload || 'Empty file.'}
            </pre>
          )}
        </div>
      )
    }

    // Pure-Rust Blender `.blend` Inspector + Companion Live WebGL2 3D Preview (zero raw binary dump!)
    if (inspectData?.blend_info) {
      const bi = inspectData.blend_info
      const counts = bi.counts ?? {}
      const companionPath = bi.companion_3d_path || null
      const companionExt = companionPath ? extFromPath(companionPath) : 'glb'
      const companionUrl = companionPath ? buildZCraftInlineMediaUrl(companionPath) : null
      const showLive3d = Boolean(companionUrl && blendViewMode === '3d')
      const versionLabel = bi.version
        ? `Blender ${bi.version}`
        : bi.compressed
          ? `Blender (${bi.compressed})`
          : 'Blender Project'
      const statCards: Array<{ label: string; value: number }> = [
        { label: 'Objects', value: counts.objects ?? 0 },
        { label: 'Meshes', value: counts.meshes ?? 0 },
        { label: 'Materials', value: counts.materials ?? 0 },
        { label: 'Textures', value: counts.images ?? 0 },
        { label: 'Actions', value: counts.actions ?? 0 },
        { label: 'Cameras', value: counts.cameras ?? 0 },
      ]
      const inventorySections: Array<{ label: string; items: string[] }> = [
        { label: 'Meshes', items: bi.meshes ?? [] },
        { label: 'Materials', items: bi.materials ?? [] },
        { label: 'Packed Textures', items: bi.images ?? [] },
        { label: 'Objects', items: bi.objects ?? [] },
        { label: 'Actions', items: bi.actions ?? [] },
      ].filter((sec) => sec.items.length > 0)

      if (showLive3d && companionUrl) {
        return (
          <div className="flex h-full flex-col">
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1.5 text-[11px]">
              <div className="flex min-w-0 items-center gap-2 truncate text-[var(--muted)]">
                <span className="rounded border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--accent)]">
                  {versionLabel}
                </span>
                <span className="truncate font-mono">
                  {counts.meshes ?? 0} meshes · {counts.materials ?? 0} mats · {formatHumanBytes(inspectData.bytes ?? fileMeta?.bytes ?? target.bytes)}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setBlendViewMode('scene')}
                  className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
                >
                  <Layers className="size-3 text-[var(--muted)]" />
                  <span>Scene Data</span>
                </button>
              </div>
            </div>
            <div className="min-h-0 flex-1">
              <ZenkoModel3DViewer
                key={companionUrl}
                src={companionUrl}
                ext={companionExt}
                title={target.title}
                onOpenResultPath={
                  !inlinePreview ? (hubPath) => ctx.openItem(createFilePreviewItem(hubPath)) : undefined
                }
                onOpenFullscreenBrowser={
                  !inlinePreview && companionPath
                    ? () =>
                        void handleOpenFullscreenInZenkoBrowser(
                          buildFullscreenPreviewUrl({
                            kind: 'model3d',
                            path: companionPath,
                            title: target.title,
                            ext: companionExt,
                          }) ?? undefined,
                        )
                    : undefined
                }
              />
            </div>
          </div>
        )
      }

      return (
        <div className="mx-auto flex w-full max-w-2xl flex-col gap-4 px-5 py-5">
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-4">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex items-center gap-3">
                <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
                <div>
                  <div className="flex items-center gap-2">
                    <span className="text-sm font-semibold text-[var(--fg)]">{target.title}</span>
                    <span className="rounded border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-1.5 py-0.5 font-mono text-[10px] font-medium text-[var(--accent)]">
                      {versionLabel}
                    </span>
                  </div>
                  <div className="mt-0.5 font-mono text-[11px] text-[var(--muted)]">
                    {formatHumanBytes(inspectData.bytes ?? fileMeta?.bytes ?? target.bytes)}
                    {bi.pointer_bits ? ` · ${bi.pointer_bits}-bit ${bi.endian === 'big' ? 'BE' : 'LE'}` : ''}
                    {bi.total_blocks ? ` · ${bi.total_blocks.toLocaleString()} DNA blocks` : ''}
                  </div>
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                {companionPath ? (
                  <button
                    type="button"
                    onClick={() => setBlendViewMode('3d')}
                    className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
                  >
                    <Box className="size-3.5" />
                    <span>3D Preview</span>
                  </button>
                ) : null}
                {canOpenLocal ? (
                  <button
                    type="button"
                    onClick={(e) => void handleLocalOpen('file', e)}
                    className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
                  >
                    <ExternalLink className="size-3.5 text-[var(--muted)]" />
                    <span>Open in Blender</span>
                  </button>
                ) : null}
                {downloadUrl ? (
                  <a
                    href={downloadUrl}
                    download={target.title}
                    className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
                  >
                    <Download className="size-3.5 text-[var(--muted)]" />
                    <span>Download</span>
                  </a>
                ) : null}
              </div>
            </div>

            {bi.total_blocks ? (
              <div className="mt-4 grid grid-cols-3 gap-2 sm:grid-cols-6">
                {statCards.map((st) => (
                  <div
                    key={st.label}
                    className="rounded-lg border border-[var(--border)]/70 bg-[var(--bg)]/60 px-2.5 py-2 text-center"
                  >
                    <div className="font-mono text-sm font-semibold tabular-nums text-[var(--fg)]">
                      {st.value}
                    </div>
                    <div className="mt-0.5 text-[10px] text-[var(--muted)]">{st.label}</div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="mt-3 rounded-lg border border-[var(--border)]/60 bg-[var(--bg)]/50 px-3 py-2 text-xs text-[var(--muted)]">
                Compressed Blender project file — open in Blender locally or download to edit.
              </div>
            )}
          </div>

          {inventorySections.map((sec) => (
            <div
              key={sec.label}
              className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 p-3.5"
            >
              <div className="mb-2 flex items-center justify-between">
                <span className="font-mono text-[11px] font-medium uppercase tracking-wider text-[var(--muted)]">
                  {sec.label}
                </span>
                <span className="font-mono text-[10.5px] text-[var(--muted)]">
                  {sec.items.length}
                </span>
              </div>
              <div className="flex max-h-40 flex-wrap gap-1.5 overflow-y-auto">
                {sec.items.map((name) => (
                  <span
                    key={name}
                    className="rounded-md border border-[var(--border)]/75 bg-[var(--bg)]/75 px-2 py-0.5 font-mono text-[11px] text-[var(--fg)]"
                  >
                    {name}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      )
    }

    // Generic Binary Asset Card (never dump garbled binary bytes!)
    if (inspectData?.is_binary) {
      return (
        <div className="mx-auto flex w-full max-w-lg flex-col items-center gap-4 px-6 py-12 text-center">
          <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
          <div>
            <div className="text-sm font-semibold text-[var(--fg)]">{target.title}</div>
            <div className="mt-1 font-mono text-[11px] text-[var(--muted)]">
              {inspectData.binary_label || 'Binary File'} · {formatHumanBytes(inspectData.bytes ?? fileMeta?.bytes ?? target.bytes)}
            </div>
          </div>
          <div className="flex flex-wrap items-center justify-center gap-2">
            {canOpenLocal ? (
              <button
                type="button"
                onClick={(e) => void handleLocalOpen('file', e)}
                className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 text-xs font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
              >
                <ExternalLink className="size-3.5" />
                <span>Open Locally</span>
              </button>
            ) : null}
            {downloadUrl ? (
              <a
                href={downloadUrl}
                download={target.title}
                className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3 text-xs font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
              >
                <Download className="size-3.5 text-[var(--muted)]" />
                <span>Download</span>
              </a>
            ) : null}
          </div>
        </div>
      )
    }

    if (contentLoading && target.kind === 'document' && !canRasterPreview) {
      return (
        <div className="flex items-center justify-center gap-2 py-12 text-xs text-[var(--muted)]">
          <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
          <span>Inspecting {target.title}…</span>
        </div>
      )
    }

    // Default `document` kind (PDF, PPTX, DOCX, etc.)
    if (inlinePreview) {
      return (
        <div className="mx-auto flex w-full max-w-xl flex-col gap-3 p-5">
          <div className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] p-5">
            <div className="border-l-2 border-[var(--accent)] pl-3">
              <div className="font-mono text-[10px] tracking-wider text-[var(--accent)] uppercase">
                Live Slide Preview
              </div>
              <div className="mt-1 text-base font-semibold text-[var(--fg)]">AGI &amp; RSI Briefing</div>
              <div className="mt-1 text-xs text-[var(--muted)]">
                Fast cached pure-Rust slide renderer with continuous scroll.
              </div>
            </div>
            {previewConfig.pageBadgeStyle !== 'hidden' ? (
              <span
                className={cn(
                  'absolute right-2.5 bottom-2.5 font-mono text-[10.5px] font-medium tabular-nums',
                  previewConfig.pageBadgeStyle === 'floating_pill'
                    ? 'rounded-md border border-[var(--border)] bg-[var(--bg)]/85 px-2 py-0.5 text-[var(--fg)]'
                    : 'px-1.5 py-0.5 text-[var(--muted)]',
                )}
              >
                Slide 1 / 5
              </span>
            ) : null}
          </div>
        </div>
      )
    }

    if (canRasterPreview) {
      return (
        <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-5 py-5">
          {Array.from({ length: totalPages }, (_, idx) => idx + 1).map((pageNum) => (
            <PreviewPageFrame
              key={`${filePath}-${pageNum}`}
              path={filePath}
              ext={target.ext}
              filename={target.title}
              page={pageNum}
              totalPages={totalPages}
              unitPrefix={unitPrefix}
              badgeStyle={previewConfig.pageBadgeStyle}
              speakerNotes={slideNotesByPage.get(pageNum)}
              showSpeakerNotes={showSlideNotes}
              scrollRoot={scrollEl}
              onSwitchToSource={handleSwitchToSource}
            />
          ))}
          {fullPageCount > PREVIEW_MAX_PAGE ? (
            <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/45 px-3.5 py-2.5 text-center font-mono text-[11px] text-[var(--muted)]">
              Showing first {PREVIEW_MAX_PAGE} of {fullPageCount} {unitPrefix.toLowerCase()}s — download or open locally for all pages.
            </div>
          ) : null}
        </div>
      )
    }

    return (
      <div className="flex flex-col items-center gap-3 py-12 text-center">
        <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
        <div className="text-xs text-[var(--muted)]">{target.title}</div>
      </div>
    )
  }

  const innerBody = (
    <div className="flex h-full w-full min-w-[320px] flex-col overflow-hidden">
      {/* Row 1: Minimal Multi-Tab Header Bar */}
      <div
        className={cn(
          'flex min-h-[44px] shrink-0 items-center justify-between gap-1.5 border-b border-[var(--border)] px-2.5 pt-1.5 pb-0.5',
          sidebarTabsChrome,
        )}
      >
        <div
          onWheel={handleHorizontalWheel}
          className="zenko-micro-scroll-x flex min-w-0 flex-1 items-center gap-1 overflow-x-auto pt-0.5 pb-1.5"
        >
          {tabs.map((tab) => {
            const isActive = tab.id === target.id
            return (
              <div
                key={tab.id}
                role="tab"
                aria-selected={isActive}
                tabIndex={0}
                onClick={() => handleSelectTab(tab.id)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault()
                    handleSelectTab(tab.id)
                  }
                }}
                className={cn(
                  'group flex max-w-[220px] shrink-0 cursor-pointer items-center gap-1.5 px-2 py-1 text-[12.5px] transition-colors duration-150',
                  isActive
                    ? PREVIEW_TAB_ACTIVE_CLASSES[previewConfig.tabStyle]
                    : PREVIEW_TAB_IDLE_CLASSES[previewConfig.tabStyle],
                )}
              >
                <ZenkoTooltip
                  label={
                    tab.kind === 'website'
                      ? tab.url || tab.title
                      : canOpenLocal
                        ? `Open ${tab.title} in desktop app`
                        : tab.title
                  }
                  side="bottom"
                  disabled={!isActive}
                >
                  <button
                    type="button"
                    onClick={(e) => {
                      if (!isActive || tab.kind === 'website') return
                      void handleLocalOpen('file', e)
                    }}
                    aria-label={tab.title}
                    className="inline-flex shrink-0 items-center justify-center rounded transition-transform hover:scale-105"
                  >
                    {isActive && openBusy === 'file' ? (
                      <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                    ) : (
                      <ZCraftFileIcon
                        ext={tab.ext}
                        iconStyle={iconStyle}
                        size="sm"
                        className="!size-5 !rounded-[5px]"
                      />
                    )}
                  </button>
                </ZenkoTooltip>
                <span className="truncate font-medium">{tab.title}</span>
                <ZenkoTooltip label="Close tab" side="bottom">
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation()
                      handleCloseTab(tab.id)
                    }}
                    aria-label={`Close ${tab.title}`}
                    className="inline-flex size-4 shrink-0 items-center justify-center rounded text-[var(--muted)] opacity-70 transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)] hover:opacity-100"
                  >
                    <X className="size-3" />
                  </button>
                </ZenkoTooltip>
              </div>
            )
          })}
        </div>

        <div className="mb-1 flex shrink-0 items-center gap-0.5">
          {previewConfig.showOpenNewTabButton ? (
            <div ref={newTabRef} className="relative shrink-0">
              <ZenkoTooltip label="Open website URL or file" side="bottom">
                <button
                  type="button"
                  onClick={() => void openQuickNewTabPopover()}
                  aria-label="Open new preview tab"
                  className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                >
                  <Plus className="size-3.5" />
                </button>
              </ZenkoTooltip>

              <AnimatePresence>
                {newTabOpen ? (
                  <motion.div
                    initial={{ opacity: 0, y: -4, scale: 0.97 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: -4, scale: 0.97 }}
                    transition={{ duration: 0.16, ease: PANEL_EASE }}
                    className="absolute top-full right-0 z-50 mt-1.5 w-72 overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] p-2 text-[12px] text-[var(--fg)] shadow-[0_14px_34px_rgba(0,0,0,0.42)]"
                  >
                    <form onSubmit={handleQuickOpenSubmit} className="flex items-center gap-1.5">
                      <input
                        type="text"
                        value={newTabInput}
                        onChange={(e) => setNewTabInput(e.target.value)}
                        placeholder={getPreviewCategoryDescriptor(quickCategory).placeholder}
                        autoFocus
                        className="h-8 min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                      />
                      <button
                        type="submit"
                        className="h-8 shrink-0 rounded-lg bg-[var(--accent)] px-2.5 text-[11px] font-medium text-[var(--primary-fg)] hover:opacity-90"
                      >
                        Open
                      </button>
                    </form>

                    <div className="mt-1.5 flex flex-wrap items-center gap-1">
                      {QUICK_FILTER_CATEGORIES.map((catId) => {
                        const meta = getPreviewCategoryDescriptor(catId)
                        const activePill = quickCategory === catId
                        return (
                          <button
                            key={catId}
                            type="button"
                            onClick={() => setQuickCategory(catId)}
                            className={cn(
                              'rounded-md px-1.5 py-0.5 text-[10.5px] font-medium transition-colors',
                              activePill
                                ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                                : 'bg-[var(--bg)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                            )}
                          >
                            {meta.shortLabel}
                          </button>
                        )
                      })}
                    </div>

                    {!inlinePreview ? (
                      <div className="mt-2 max-h-48 overflow-y-auto">
                        {(quickCategory === 'all' || quickCategory === 'model3d') && !newTabInput.trim() ? (
                          <button
                            type="button"
                            onClick={() => {
                              ctx.openDemo3D()
                              setNewTabOpen(false)
                            }}
                            className="mb-1 flex w-full items-center justify-between gap-2 rounded-lg border border-[var(--border)]/70 bg-[var(--bg)]/60 px-2 py-1.5 text-left text-[11.5px] transition-colors hover:border-[var(--accent)]/60"
                          >
                            <span className="inline-flex items-center gap-1.5 truncate text-[var(--fg)]">
                              <Box className="size-3.5 shrink-0 text-[var(--accent)]" />
                              <span>Live 3D Studio Showcase</span>
                            </span>
                            <span className="shrink-0 font-mono text-[10px] text-[var(--accent)]">3D</span>
                          </button>
                        ) : null}
                        {quickCategory === 'website' ? (
                          <div className="px-2 py-2 text-[11px] text-[var(--muted)]">
                            Enter any <span className="font-mono text-[var(--fg)]">https://</span> URL above and press Enter.
                          </div>
                        ) : quickFilesLoading ? (
                          <div className="flex items-center gap-1.5 px-2 py-2 text-[11px] text-[var(--muted)]">
                            <Loader2 className="size-3 animate-spin" />
                            <span>Loading Hub &amp; workspace files…</span>
                          </div>
                        ) : filteredQuickFiles.length > 0 ? (
                          filteredQuickFiles.slice(0, 14).map((f) => (
                            <button
                              key={f.path}
                              type="button"
                              onClick={() => {
                                ctx.openFile(f.path, { title: f.name })
                                setNewTabOpen(false)
                              }}
                              className="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[11.5px] transition-colors hover:bg-[var(--bg)]"
                            >
                              <span className="truncate text-[var(--fg)]">{f.name}</span>
                              <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
                                {f.source}
                              </span>
                            </button>
                          ))
                        ) : (
                          <div className="px-2 py-2 text-[11px] text-[var(--muted)]">
                            No matching files in this category.
                          </div>
                        )}
                      </div>
                    ) : null}
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>
          ) : null}

          {!inlinePreview && target.kind !== 'launcher' ? (
            <ZenkoTooltip label="Full screen in ZBrowser" side="bottom">
              <button
                type="button"
                disabled={browserLaunchBusy}
                onClick={() => void handleOpenFullscreenInZenkoBrowser()}
                aria-label="Open full screen in ZBrowser"
                className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--accent)] disabled:opacity-50"
              >
                {browserLaunchBusy ? (
                  <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                ) : (
                  <Maximize2 className="size-3.5" />
                )}
              </button>
            </ZenkoTooltip>
          ) : null}

          {!inlinePreview && isDesktop ? (
            <ZenkoTooltip label={expanded ? 'Split view' : 'Expand split width'} side="bottom">
              <button
                type="button"
                onClick={() => setExpanded((v) => !v)}
                aria-label={expanded ? 'Return to split view' : 'Expand split width'}
                className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                {expanded ? <Shrink className="size-3.5" /> : <Columns2 className="size-3.5" />}
              </button>
            </ZenkoTooltip>
          ) : null}

          {!inlinePreview ? (
            <ZenkoTooltip label="Close preview" shortcut="Esc" side="bottom">
              <button
                type="button"
                onClick={ctx.closeAll}
                aria-label="Close preview sidebar"
                className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                <PanelRightClose className="size-4" />
              </button>
            </ZenkoTooltip>
          ) : null}
        </div>
      </div>

      {/* Row 2: Context-Aware Minimal Action Sub-Bar */}
      {target.kind !== 'launcher' ? (
      <div
        className={cn(
          'flex h-10 shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] px-3',
          sidebarToolbarChrome,
        )}
      >
        {target.kind === 'website' ? (
          <>
            <form onSubmit={handleWebsiteNavigate} className="flex min-w-0 flex-1 items-center gap-1.5">
              <Globe className="size-3.5 shrink-0 text-[var(--muted)]" />
              <input
                type="text"
                value={websiteDraftUrl}
                onChange={(e) => setWebsiteDraftUrl(e.target.value)}
                aria-label="Website URL"
                className="h-7 min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--surface)]/70 px-2 font-mono text-[11px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
              />
            </form>
            <div className="flex shrink-0 items-center gap-1">
              <ZenkoTooltip label="Reload website" side="bottom">
                <button
                  type="button"
                  onClick={() => setIframeReloadKey((k) => k + 1)}
                  aria-label="Reload website"
                  className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                >
                  <RefreshCw className="size-3.5" />
                </button>
              </ZenkoTooltip>
              <ZenkoTooltip label="Copy URL" side="bottom">
                <button
                  type="button"
                  onClick={() => void handlePrimaryCopy()}
                  aria-label="Copy URL"
                  className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                >
                  {copiedFlash ? (
                    <Check className="size-3.5 text-[var(--accent)]" />
                  ) : (
                    <Copy className="size-3.5" />
                  )}
                </button>
              </ZenkoTooltip>
              <ZenkoTooltip label="Open full screen in ZBrowser" side="bottom">
                <button
                  type="button"
                  disabled={browserLaunchBusy}
                  onClick={() => void handleOpenFullscreenInZenkoBrowser(target.url)}
                  aria-label="Open website in ZBrowser"
                  className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--accent)] disabled:opacity-50"
                >
                  <ExternalLink className="size-3.5" />
                </button>
              </ZenkoTooltip>
            </div>
          </>
        ) : (
          <>
            <div className="flex min-w-0 items-center gap-2.5">
              {showSourceToggle ? (
                <div
                  role="tablist"
                  aria-label="Preview mode"
                  className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--surface)]/75 p-0.5"
                >
                  <ZenkoTooltip label="Visual preview" side="bottom">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={viewMode === 'preview'}
                      onClick={() => setViewMode('preview')}
                      className={cn(
                        'inline-flex size-6 items-center justify-center rounded-md transition-colors',
                        viewMode === 'preview'
                          ? 'bg-[var(--bg)] text-[var(--fg)] shadow-xs'
                          : 'text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      <Eye className="size-3.5" />
                    </button>
                  </ZenkoTooltip>
                  <ZenkoTooltip label="Source / Markdown" side="bottom">
                    <button
                      type="button"
                      role="tab"
                      aria-selected={viewMode === 'source'}
                      onClick={() => setViewMode('source')}
                      className={cn(
                        'inline-flex size-6 items-center justify-center rounded-md transition-colors',
                        viewMode === 'source'
                          ? 'bg-[var(--bg)] text-[var(--fg)] shadow-xs'
                          : 'text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      <Code className="size-3.5" />
                    </button>
                  </ZenkoTooltip>
                </div>
              ) : null}

              <span className="truncate text-[12px] text-[var(--muted)]">{desc.label}</span>

              {target.kind === 'sheet' && viewMode === 'preview' && canRasterPreview && !inlinePreview ? (
                <ZenkoTooltip
                  label={sheetPrintMode ? 'Switch to interactive table' : 'Switch to print page preview'}
                  side="bottom"
                >
                  <button
                    type="button"
                    onClick={() => setSheetPrintMode((v) => !v)}
                    className="rounded-md border border-[var(--border)] bg-[var(--surface)]/75 px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
                  >
                    {sheetPrintMode ? 'Table' : 'Print'}
                  </button>
                </ZenkoTooltip>
              ) : null}

              {hasAnySlideNotes && viewMode === 'preview' && !inlinePreview ? (
                <ZenkoTooltip
                  label={
                    showSlideNotes
                      ? 'Hide speaker notes'
                      : `Show speaker notes (${slideNotesByPage.size})`
                  }
                  side="bottom"
                >
                  <button
                    type="button"
                    onClick={() => setShowSlideNotes((v) => !v)}
                    aria-pressed={showSlideNotes}
                    className={cn(
                      'inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 font-mono text-[10px] transition-colors',
                      showSlideNotes
                        ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--surface)]/75 text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    <MessageSquareText className="size-3" />
                    <span>Notes</span>
                  </button>
                </ZenkoTooltip>
              ) : null}

              {actionStatus ? (
                <span className="truncate font-mono text-[10.5px] text-[var(--accent)]">
                  · {actionStatus}
                </span>
              ) : null}
            </div>

            <div className="flex shrink-0 items-center gap-1">
              {displayDir && !inlinePreview ? (
                <ZenkoTooltip
                  label={
                    canOpenLocal ? `Open folder (${displayDir})` : `Copy path (${displayDir})`
                  }
                  side="bottom"
                >
                  <button
                    type="button"
                    onClick={() => void handleLocalOpen('folder')}
                    disabled={openBusy !== null}
                    aria-label="Open local folder"
                    className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-50"
                  >
                    {openBusy === 'folder' ? (
                      <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                    ) : (
                      <FolderOpen className="size-3.5" />
                    )}
                  </button>
                </ZenkoTooltip>
              ) : null}

              {canOpenLocal && !inlinePreview ? (
                <ZenkoTooltip label="Open in desktop app" side="bottom">
                  <button
                    type="button"
                    onClick={() => void handleLocalOpen('file')}
                    disabled={openBusy !== null}
                    aria-label="Open in desktop app"
                    className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-50"
                  >
                    {openBusy === 'file' ? (
                      <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                    ) : (
                      <ExternalLink className="size-3.5" />
                    )}
                  </button>
                </ZenkoTooltip>
              ) : null}

              {downloadUrl && !inlinePreview ? (
                <ZenkoTooltip label={`Download ${target.title}`} side="bottom">
                  <a
                    href={downloadUrl}
                    download={target.title}
                    aria-label={`Download ${target.title}`}
                    className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                  >
                    <Download className="size-3.5" />
                  </a>
                </ZenkoTooltip>
              ) : null}

              {/* Compact Claude-style Copy + More Actions Dropdown */}
              <div ref={menuRef} className="relative flex items-center">
                <div className="inline-flex items-center overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]/80">
                  <ZenkoTooltip
                    label={
                      viewMode === 'source' || target.kind === 'markdown' || target.kind === 'code'
                        ? 'Copy content'
                        : 'Copy local path'
                    }
                    side="bottom"
                  >
                    <button
                      type="button"
                      onClick={() => void handlePrimaryCopy()}
                      className="inline-flex h-7 items-center gap-1.5 px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:bg-[var(--bg)]"
                    >
                      {copiedFlash ? (
                        <Check className="size-3 text-[var(--accent)]" />
                      ) : (
                        <Copy className="size-3 text-[var(--muted)]" />
                      )}
                      <span>{copiedFlash ? 'Copied' : 'Copy'}</span>
                    </button>
                  </ZenkoTooltip>
                  {filePath && !inlinePreview ? (
                    <ZenkoTooltip label="More actions (Save copy, QA, Path)" side="bottom">
                      <button
                        type="button"
                        onClick={() => void toggleMenu()}
                        aria-label="More file actions"
                        aria-expanded={menuOpen}
                        className="inline-flex h-7 w-6 items-center justify-center border-l border-[var(--border)] text-[var(--muted)] transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)]"
                      >
                        <ChevronDown
                          className={cn(
                            'size-3 transition-transform duration-150',
                            menuOpen && 'rotate-180',
                          )}
                        />
                      </button>
                    </ZenkoTooltip>
                  ) : null}
                </div>

                <AnimatePresence>
                  {menuOpen && filePath && !inlinePreview ? (
                    <motion.div
                      initial={{ opacity: 0, y: -4, scale: 0.97 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={{ opacity: 0, y: -4, scale: 0.97 }}
                      transition={{ duration: 0.16, ease: PANEL_EASE }}
                      className="absolute top-full right-0 z-50 mt-1.5 w-60 overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[12px] text-[var(--fg)] shadow-[0_14px_34px_rgba(0,0,0,0.4)]"
                    >
                      {displayDir ? (
                        <div className="mb-1 rounded-lg bg-[var(--bg)]/70 px-2.5 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                          <div className="truncate">{fileMeta?.display_path || fullLocalPath}</div>
                        </div>
                      ) : null}

                      <button
                        type="button"
                        onClick={() => {
                          setMenuOpen(false)
                          void handleCopyText(fullLocalPath, 'Copied local path')
                        }}
                        className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--bg)]"
                      >
                        <Copy className="size-3.5 text-[var(--muted)]" />
                        <span>Copy local path</span>
                      </button>

                      {canRasterPreview ? (
                        <button
                          type="button"
                          disabled={qaLoading}
                          onClick={() => void runLiveQa()}
                          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--bg)] disabled:opacity-50"
                        >
                          <span className="inline-flex items-center gap-2">
                            {qaLoading ? (
                              <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                            ) : liveQa ? (
                              liveQa.passed ? (
                                <CheckCircle2 className="size-3.5 text-[var(--accent)]" />
                              ) : (
                                <AlertTriangle className="size-3.5 text-[var(--accent)]" />
                              )
                            ) : (
                              <ShieldCheck className="size-3.5 text-[var(--muted)]" />
                            )}
                            <span>{liveQa ? 'ZCraft QA Score' : 'Run QA audit'}</span>
                          </span>
                          {liveQa ? (
                            <span className="font-mono text-[10.5px] text-[var(--accent)]">
                              {liveQa.score_0_100}/100
                            </span>
                          ) : null}
                        </button>
                      ) : null}

                      {destinations.length > 0 ? (
                        <>
                          <div className="my-1.5 border-t border-[var(--border)]" />
                          <div className="px-2.5 pb-1 text-[10.5px] font-medium text-[var(--muted)]">
                            Save copy to…
                          </div>
                          <div className="max-h-40 overflow-y-auto">
                            {destinations.map((dest) => (
                              <button
                                key={dest.id}
                                type="button"
                                disabled={copyBusy}
                                onClick={() => void handleSaveCopy(dest.id)}
                                className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--bg)] disabled:opacity-50"
                              >
                                <FolderPlus className="size-3.5 shrink-0 text-[var(--muted)]" />
                                <span className="truncate">{dest.label}</span>
                              </button>
                            ))}
                          </div>
                        </>
                      ) : null}
                    </motion.div>
                  ) : null}
                </AnimatePresence>
              </div>
            </div>
          </>
        )}
      </div>
      ) : null}

      {/* Main Content Area */}
      <div ref={setScrollEl} className="min-h-0 flex-1 overflow-y-auto">
        {renderActiveContent()}
      </div>
    </div>
  )

  if (inlinePreview) {
    return (
      <div
        data-slot="global-preview-sidebar"
        data-shell-style={previewConfig.shellStyle}
        data-tab-style={previewConfig.tabStyle}
        className={cn(
          'flex h-[340px] w-full max-w-[620px] flex-col overflow-hidden rounded-xl border border-[var(--border)] text-[var(--fg)]',
          PREVIEW_SHELL_CLASSES[previewConfig.shellStyle],
          sidebarChrome,
        )}
      >
        {innerBody}
      </div>
    )
  }

  const useSlideTransform = effectiveAnimStyle !== 'crisp_fade' && effectiveAnimStyle !== 'instant'
  const closedTransform = useSlideTransform ? 'translate3d(100%, 0, 0)' : 'translate3d(0, 0, 0)'

  const placementClass = isDesktop
    ? exiting
      ? 'absolute inset-y-0 right-0 left-auto top-0 z-35 h-full'
      : 'static z-auto h-full shrink-0'
    : 'fixed right-0 left-auto bottom-0 top-[var(--zenko-topbar-offset,0px)] z-40 w-full max-w-[min(100vw,680px)]'

  return (
    <aside
      data-slot="global-preview-sidebar"
      data-shell-style={previewConfig.shellStyle}
      data-tab-style={previewConfig.tabStyle}
      style={{
        width: isDesktop ? desktopWidth : undefined,
        transform: openPhase ? 'translate3d(0, 0, 0)' : closedTransform,
        opacity: openPhase ? 1 : effectiveAnimStyle === 'crisp_fade' ? 0 : 0.35,
      }}
      className={cn(
        'zenko-desktop-panel flex flex-col overflow-hidden text-[var(--fg)]',
        placementClass,
        GPU_PANEL_TRANSITION_CLASS[effectiveAnimStyle],
        !openPhase && 'pointer-events-none',
        PREVIEW_SHELL_CLASSES[previewConfig.shellStyle],
        isDesktop && !expanded && 'max-w-[820px]',
        sidebarChrome,
      )}
    >
      <div className="flex h-full w-full flex-col">{innerBody}</div>
    </aside>
  )
}

/** Mounts the GPU-composited Global Right Preview Sidebar as a sibling of `<main>` at the App root. */
export function GlobalPreviewHost({ hidden = false }: { hidden?: boolean }) {
  const { isOpen, previewConfig } = useGlobalPreview()
  const reducedMotion = useReducedMotion()
  const active = isOpen && !hidden
  const durationMs = reducedMotion ? 0 : PANEL_DURATION_MS[previewConfig.animationStyle]
  const [rendered, setRendered] = useState(active)
  const [openPhase, setOpenPhase] = useState(active)

  useEffect(() => {
    if (active) {
      setRendered(true)
      if (durationMs === 0) {
        setOpenPhase(true)
        return
      }
      let raf2 = 0
      const raf1 = window.requestAnimationFrame(() => {
        raf2 = window.requestAnimationFrame(() => setOpenPhase(true))
      })
      return () => {
        window.cancelAnimationFrame(raf1)
        if (raf2) window.cancelAnimationFrame(raf2)
      }
    }
    setOpenPhase(false)
    if (!rendered) return
    if (durationMs === 0) {
      setRendered(false)
      return
    }
    const timer = window.setTimeout(() => setRendered(false), durationMs + 30)
    return () => window.clearTimeout(timer)
  }, [active, durationMs, rendered])

  if (!rendered) return null
  return (
    <GlobalPreviewSidebar
      key="zenko-global-preview-sidebar"
      hidden={hidden}
      openPhase={openPhase}
      exiting={!active}
    />
  )
}

/** Smoothly glides `<FloatingDock>` away whenever the Right Widget Sidebar or Global Preview Sidebar is open. */
export function GlobalFloatingDockGuard({
  hidden,
  widgetsOpen = false,
  children,
}: {
  hidden: boolean
  widgetsOpen?: boolean
  children: React.ReactNode
}) {
  const { isOpen, previewConfig } = useGlobalPreview()
  const shouldHide = hidden || widgetsOpen || (isOpen && previewConfig.autoHideDock)
  return (
    <AnimatePresence initial={false}>
      {!shouldHide ? (
        <motion.div
          key="zenko-floating-dock-shell"
          initial={{ opacity: 0, x: 18 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: 18 }}
          transition={{ duration: 0.23, ease: PANEL_EASE }}
          className="pointer-events-none fixed inset-0 z-30 [&>*]:pointer-events-auto"
        >
          {children}
        </motion.div>
      ) : null}
    </AnimatePresence>
  )
}
