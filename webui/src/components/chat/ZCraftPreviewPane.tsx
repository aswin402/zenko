/**
 * Minimal Claude-Artifacts-inspired Right-Side Live ZCraft Document Preview Panel.
 * Features:
 * - Multi-tab header bar with clickable format icon (desktop open), Expand/Split toggle, & Close panel
 * - Ultra-minimal action sub-bar with Preview/Source toggle, clickable local folder, Download, & compact Copy/More menu
 * - Continuous vertical multi-page/slide scroll canvas with subtle bottom-right `Slide 1 / 5` pills
 * - Silky split-width expansion/collapse & themed ZenkoTooltip on every control (zero native browser tooltips)
 */
import { useCallback, useEffect, useRef, useState, type MouseEvent } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronDown,
  Code,
  Copy,
  Download,
  ExternalLink,
  Eye,
  FolderOpen,
  FolderPlus,
  Loader2,
  Maximize2,
  PanelRightClose,
  ShieldCheck,
  Shrink,
  X,
} from 'lucide-react'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { Markdown } from '@/components/ui/chatcn/markdown'
import {
  ZCraftFileIcon,
  getZCraftFormatDescriptor,
  type ZCraftIconStyle,
} from '@/components/chat/ZCraftFileIcon'
import type {
  ZCraftPreviewTarget,
  ZCraftQaPayload,
} from '@/components/chat/ZCraftPreviewContext'
import {
  ZCRAFT_API,
  ZCRAFT_PREVIEWABLE_EXTS,
  buildZCraftDownloadUrl,
  buildZCraftPreviewUrl,
  dirNameFromPath,
  fetchZCraftFileMeta,
  getPreviewDpiForExt,
  openLocalZCraftPath,
  type ZCraftFileMeta,
} from '@/lib/zcraft-links'
import { cn } from '@/lib/utils'

interface ZCraftCopyDestination {
  id: string
  label: string
  kind: string
  path: string
}

interface ZCraftInspectSnapshot {
  page_count?: number
  markdown?: string
  markdown_truncated?: boolean
  can_preview?: boolean
}

const TEXT_DOC_EXTS = new Set(['md', 'markdown', 'txt', 'json', 'yaml', 'yml', 'toml', 'csv'])
const PANEL_EASE: [number, number, number, number] = [0.22, 1, 0.36, 1]

function PreviewPageFrame({
  path,
  ext,
  filename,
  page,
  totalPages,
  unitPrefix,
  onInvalidPage,
}: {
  path: string
  ext: string
  filename: string
  page: number
  totalPages: number
  unitPrefix: string
  onInvalidPage: (page: number) => void
}) {
  const [loaded, setLoaded] = useState(false)
  const [failed, setFailed] = useState(false)
  const dpi = getPreviewDpiForExt(ext)
  const src = buildZCraftPreviewUrl(path, page, dpi)

  useEffect(() => {
    setLoaded(false)
    setFailed(false)
  }, [path, page, dpi])

  if (failed) return null

  return (
    <div className="relative w-full overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/35 shadow-[0_6px_24px_rgba(0,0,0,0.18)]">
      {!loaded ? (
        <div className="flex aspect-[16/10] w-full items-center justify-center bg-[var(--surface)]/55">
          <Loader2 className="size-4 animate-spin text-[var(--muted)]" />
        </div>
      ) : null}
      <img
        src={src}
        alt={`${filename} ${unitPrefix} ${page}`}
        loading={page <= 6 ? 'eager' : 'lazy'}
        decoding="async"
        onLoad={() => setLoaded(true)}
        onError={() => {
          setFailed(true)
          onInvalidPage(page)
        }}
        className={cn(
          'block h-auto w-full object-contain transition-opacity duration-200',
          loaded ? 'opacity-100' : 'hidden opacity-0',
        )}
      />
      {loaded && totalPages > 0 ? (
        <span className="pointer-events-none absolute right-2.5 bottom-2.5 rounded-md border border-[var(--border)]/80 bg-[var(--bg)]/85 px-2 py-0.5 font-mono text-[10.5px] font-medium tabular-nums text-[var(--fg)] backdrop-blur-md">
          {unitPrefix} {page} / {totalPages}
        </span>
      ) : null}
    </div>
  )
}

export function ZCraftPreviewPane({
  tabs,
  target,
  iconStyle,
  onSelectTab,
  onCloseTab,
  onClose,
}: {
  tabs: readonly ZCraftPreviewTarget[]
  target: ZCraftPreviewTarget
  iconStyle: ZCraftIconStyle
  onSelectTab: (path: string) => void
  onCloseTab: (path: string) => void
  onClose: () => void
}) {
  const reducedMotion = useReducedMotion()
  const [isDesktop, setIsDesktop] = useState(() =>
    typeof window !== 'undefined' ? window.innerWidth >= 1024 : true,
  )
  const [expanded, setExpanded] = useState(false)
  const [viewMode, setViewMode] = useState<'preview' | 'source'>('preview')
  const [fileMeta, setFileMeta] = useState<ZCraftFileMeta | null>(null)
  const [inspectData, setInspectData] = useState<ZCraftInspectSnapshot | null>(null)
  const [inspectLoading, setInspectLoading] = useState(false)
  const [pageCap, setPageCap] = useState<number | null>(null)
  const [liveQa, setLiveQa] = useState<ZCraftQaPayload | null>(target.embeddedQa ?? null)
  const [qaLoading, setQaLoading] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const [destinations, setDestinations] = useState<ZCraftCopyDestination[]>([])
  const [copyBusy, setCopyBusy] = useState(false)
  const [openBusy, setOpenBusy] = useState<'file' | 'folder' | null>(null)
  const [copiedFlash, setCopiedFlash] = useState(false)
  const [actionStatus, setActionStatus] = useState<string | null>(null)
  const menuRef = useRef<HTMLDivElement>(null)
  const statusTimerRef = useRef<number | null>(null)

  const canRasterPreview = ZCRAFT_PREVIEWABLE_EXTS.has(target.ext)
  const isTextDoc = TEXT_DOC_EXTS.has(target.ext)
  const desc = getZCraftFormatDescriptor(target.ext)
  const encodedPath = encodeURIComponent(target.path)
  const downloadUrl = buildZCraftDownloadUrl(target.path)

  const flashStatus = useCallback((msg: string) => {
    setActionStatus(msg)
    if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current)
    statusTimerRef.current = window.setTimeout(() => setActionStatus(null), 2400)
  }, [])

  useEffect(() => {
    return () => {
      if (statusTimerRef.current !== null) window.clearTimeout(statusTimerRef.current)
    }
  }, [])

  useEffect(() => {
    const onResize = () => setIsDesktop(window.innerWidth >= 1024)
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  // Close compact action dropdown when clicking outside.
  useEffect(() => {
    if (!menuOpen) return
    const onPointerDown = (e: PointerEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false)
      }
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [menuOpen])

  // Escape closes the dropdown first, or collapses the preview pane.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
      if (e.key === 'Escape') {
        e.preventDefault()
        if (menuOpen) {
          setMenuOpen(false)
        } else {
          onClose()
        }
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [menuOpen, onClose])

  // Load lightweight metadata + inspect snapshot (exact page count + extracted Markdown) per tab.
  useEffect(() => {
    setViewMode(canRasterPreview || isTextDoc ? 'preview' : 'source')
    setPageCap(null)
    setLiveQa(target.embeddedQa ?? null)
    setMenuOpen(false)
    setActionStatus(null)
    setFileMeta(null)
    setInspectData(null)
    setInspectLoading(true)

    let active = true
    void fetchZCraftFileMeta(target.path).then((meta) => {
      if (active && meta) setFileMeta(meta)
    })

    void fetch(`/api/zcraft/inspect?path=${encodedPath}`)
      .then((resp) => (resp.ok ? resp.json() : null))
      .then((data: ZCraftInspectSnapshot | null) => {
        if (active && data) setInspectData(data)
      })
      .catch(() => {})
      .finally(() => {
        if (active) setInspectLoading(false)
      })

    return () => {
      active = false
    }
  }, [target.path, target.embeddedQa, canRasterPreview, isTextDoc, encodedPath])

  const canOpenLocal = Boolean(fileMeta?.can_open_local)
  const displayDir = fileMeta?.display_dir || dirNameFromPath(target.path)
  const fullLocalPath = fileMeta?.local_path || target.path
  const extractedMarkdown = inspectData?.markdown?.trim() || ''

  const rawPageCount = Math.max(
    1,
    Math.min(
      60,
      inspectData?.page_count ?? target.pageCount ?? liveQa?.unit_count ?? 1,
    ),
  )
  const totalPages = pageCap !== null ? Math.max(1, Math.min(rawPageCount, pageCap)) : rawPageCount
  const unitPrefix = target.ext === 'pptx' ? 'Slide' : 'Page'

  const handleInvalidPage = useCallback((failedPage: number) => {
    if (failedPage > 1) {
      setPageCap((prev) => (prev === null ? failedPage - 1 : Math.min(prev, failedPage - 1)))
    }
  }, [])

  const handleCopyText = async (text: string, label: string) => {
    if (!text) return
    try {
      await navigator.clipboard.writeText(text)
      setCopiedFlash(true)
      flashStatus(label)
      window.setTimeout(() => setCopiedFlash(false), 1600)
    } catch {
      flashStatus(label)
    }
  }

  const handlePrimaryCopy = async () => {
    if (viewMode === 'source' && extractedMarkdown) {
      await handleCopyText(extractedMarkdown, 'Copied text')
    } else if (isTextDoc && extractedMarkdown) {
      await handleCopyText(extractedMarkdown, 'Copied Markdown')
    } else {
      await handleCopyText(fullLocalPath, 'Copied local path')
    }
  }

  const handleLocalOpen = async (mode: 'file' | 'folder', e?: MouseEvent) => {
    e?.stopPropagation()
    if (openBusy) return
    if (!canOpenLocal) {
      if (mode === 'folder') {
        await handleCopyText(fullLocalPath, 'Copied local path')
      }
      return
    }
    setOpenBusy(mode)
    try {
      const res = await openLocalZCraftPath(target.path, mode)
      if (res.ok) {
        flashStatus(
          mode === 'folder'
            ? `Opened ${res.display_dir ?? displayDir}`
            : `Opened ${res.filename ?? target.filename}`,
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
    if (next && destinations.length === 0) {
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
    if (copyBusy) return
    setCopyBusy(true)
    try {
      const resp = await fetch(ZCRAFT_API.copy, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source: target.path, target_id: targetId }),
      })
      const data = (await resp.json()) as { ok?: boolean; display_path?: string; error?: string }
      if (resp.ok && data.ok) {
        flashStatus(`Saved to ${data.display_path ?? targetId}`)
        setMenuOpen(false)
      } else {
        flashStatus(data.error ?? 'Failed to save copy')
      }
    } catch {
      flashStatus('Failed to save copy')
    } finally {
      setCopyBusy(false)
    }
  }

  const runLiveQa = async () => {
    if (qaLoading) return
    setQaLoading(true)
    try {
      const resp = await fetch(`${ZCRAFT_API.qa}?path=${encodedPath}`)
      if (resp.ok) {
        const data = (await resp.json()) as { qa?: ZCraftQaPayload }
        if (data.qa) {
          setLiveQa(data.qa)
          flashStatus(`QA ${data.qa.score_0_100}/100`)
        }
      }
    } finally {
      setQaLoading(false)
    }
  }

  const showSourceToggle = canRasterPreview || isTextDoc

  return (
    <motion.aside
      data-slot="zcraft-preview-pane"
      initial={
        reducedMotion
          ? { opacity: 0 }
          : isDesktop
            ? { width: 0, opacity: 0 }
            : { x: '100%', opacity: 0 }
      }
      animate={
        reducedMotion
          ? { opacity: 1 }
          : isDesktop
            ? { width: expanded ? '100%' : '46%', opacity: 1 }
            : { x: 0, opacity: 1 }
      }
      exit={
        reducedMotion
          ? { opacity: 0 }
          : isDesktop
            ? { width: 0, opacity: 0 }
            : { x: '100%', opacity: 0 }
      }
      transition={{ duration: reducedMotion ? 0.14 : 0.34, ease: PANEL_EASE }}
      className={cn(
        'fixed inset-0 z-40 flex h-full flex-col overflow-hidden border-l border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] lg:static lg:z-auto lg:shrink-0',
        isDesktop && (expanded ? 'lg:min-w-0' : 'lg:max-w-[780px]'),
      )}
    >
      <motion.div
        initial={reducedMotion ? false : { x: 14, opacity: 0.6 }}
        animate={{ x: 0, opacity: 1 }}
        exit={reducedMotion ? undefined : { x: 14, opacity: 0 }}
        transition={{ duration: reducedMotion ? 0.12 : 0.28, ease: PANEL_EASE }}
        className="flex h-full w-full min-w-[340px] flex-col"
      >
        {/* Row 1: Minimal Multi-Tab Bar (Claude Artifacts style) */}
        <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-2.5">
          <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto no-scrollbar">
            {tabs.map((tab) => {
              const isActive = tab.path === target.path
              return (
                <div
                  key={tab.path}
                  role="tab"
                  aria-selected={isActive}
                  tabIndex={0}
                  onClick={() => onSelectTab(tab.path)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault()
                      onSelectTab(tab.path)
                    }
                  }}
                  className={cn(
                    'group flex max-w-[230px] shrink-0 cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[12.5px] transition-colors duration-150',
                    isActive
                      ? 'border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]'
                      : 'border border-transparent text-[var(--muted)] hover:bg-[var(--surface)]/55 hover:text-[var(--fg)]',
                  )}
                >
                  <ZenkoTooltip
                    label={
                      canOpenLocal
                        ? `Open ${tab.filename} in desktop app`
                        : tab.filename
                    }
                    side="bottom"
                    disabled={!isActive}
                  >
                    <button
                      type="button"
                      onClick={(e) => {
                        if (!isActive) return
                        void handleLocalOpen('file', e)
                      }}
                      aria-label={`Open ${tab.filename} in desktop app`}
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
                  <span className="truncate font-medium">{tab.filename}</span>
                  <ZenkoTooltip label="Close tab" side="bottom">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation()
                        onCloseTab(tab.path)
                      }}
                      aria-label={`Close ${tab.filename}`}
                      className="inline-flex size-4 shrink-0 items-center justify-center rounded text-[var(--muted)] opacity-70 transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)] hover:opacity-100"
                    >
                      <X className="size-3" />
                    </button>
                  </ZenkoTooltip>
                </div>
              )
            })}
          </div>

          <div className="flex shrink-0 items-center gap-0.5">
            {isDesktop ? (
              <ZenkoTooltip
                label={expanded ? 'Split view' : 'Expand preview'}
                side="bottom"
              >
                <button
                  type="button"
                  onClick={() => setExpanded((v) => !v)}
                  aria-label={expanded ? 'Return to split view' : 'Expand preview'}
                  className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                >
                  {expanded ? (
                    <Shrink className="size-3.5" />
                  ) : (
                    <Maximize2 className="size-3.5" />
                  )}
                </button>
              </ZenkoTooltip>
            ) : null}

            <ZenkoTooltip label="Close preview" shortcut="Esc" side="bottom">
              <button
                type="button"
                onClick={onClose}
                aria-label="Close document preview"
                className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                <PanelRightClose className="size-4" />
              </button>
            </ZenkoTooltip>
          </div>
        </div>

        {/* Row 2: Ultra-Minimal Action Sub-Bar */}
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-3">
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
                <ZenkoTooltip label="Text / Markdown source" side="bottom">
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

            {actionStatus ? (
              <span className="truncate font-mono text-[10.5px] text-[var(--accent)]">
                · {actionStatus}
              </span>
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {displayDir ? (
              <ZenkoTooltip
                label={
                  canOpenLocal
                    ? `Open folder (${displayDir})`
                    : `Copy path (${displayDir})`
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

            {canOpenLocal ? (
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

            <ZenkoTooltip label={`Download ${target.filename}`} side="bottom">
              <a
                href={downloadUrl}
                download={target.filename}
                aria-label={`Download ${target.filename}`}
                className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                <Download className="size-3.5" />
              </a>
            </ZenkoTooltip>

            {/* Compact Claude-style Copy + Actions Dropdown */}
            <div ref={menuRef} className="relative flex items-center">
              <div className="inline-flex items-center overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]/80">
                <ZenkoTooltip
                  label={
                    viewMode === 'source' || isTextDoc
                      ? 'Copy document text'
                      : 'Copy local file path'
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
                <ZenkoTooltip label="More actions (Save copy, QA, Folder)" side="bottom">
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
              </div>

              <AnimatePresence>
                {menuOpen ? (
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
        </div>

        {/* Main Scrollable Document Canvas */}
        <div className="min-h-0 flex-1 overflow-y-auto bg-[var(--bg)]">
          {viewMode === 'preview' && canRasterPreview ? (
            <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-5 py-5">
              {Array.from({ length: totalPages }, (_, idx) => idx + 1).map((pageNum) => (
                <PreviewPageFrame
                  key={`${target.path}-${pageNum}`}
                  path={target.path}
                  ext={target.ext}
                  filename={target.filename}
                  page={pageNum}
                  totalPages={totalPages}
                  unitPrefix={unitPrefix}
                  onInvalidPage={handleInvalidPage}
                />
              ))}
            </div>
          ) : viewMode === 'preview' && isTextDoc ? (
            <div className="mx-auto w-full max-w-2xl px-6 py-6">
              {inspectLoading && !extractedMarkdown ? (
                <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
                  <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                  <span>Loading document…</span>
                </div>
              ) : extractedMarkdown ? (
                <Markdown>{extractedMarkdown}</Markdown>
              ) : (
                <div className="py-8 text-xs text-[var(--muted)]">No previewable text content.</div>
              )}
            </div>
          ) : (
            <div className="mx-auto w-full max-w-3xl px-5 py-5">
              {inspectLoading && !extractedMarkdown ? (
                <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
                  <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                  <span>Extracting document text…</span>
                </div>
              ) : extractedMarkdown ? (
                <pre className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 p-4 font-mono text-[12px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]">
                  {extractedMarkdown}
                </pre>
              ) : (
                <div className="flex flex-col items-center gap-3 py-12 text-center">
                  <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
                  <div className="text-xs text-[var(--muted)]">
                    Direct source view is not available for this binary file.
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      </motion.div>
    </motion.aside>
  )
}
