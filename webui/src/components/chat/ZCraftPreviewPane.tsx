/**
 * Claude-Code-style Right-Side Live ZCraft Document Preview Panel.
 * Opens smoothly on the right side of the Chat canvas (auto-hiding the floating right dock),
 * displaying pure-Rust CPU page/slide previews alongside native desktop Open, clickable
 * local directory reveal, Copy path, QA audit, Save copy, and direct Download.
 * Strictly inherits global 60/30/10 CSS theme tokens.
 */
import { useEffect, useState } from 'react'
import { motion } from 'motion/react'
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  FolderPlus,
  Loader2,
  ShieldCheck,
  X,
} from 'lucide-react'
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
  openLocalZCraftPath,
  type ZCraftFileMeta,
} from '@/lib/zcraft-links'

interface ZCraftCopyDestination {
  id: string
  label: string
  kind: string
  path: string
}

function formatBytes(bytes: number | undefined): string | null {
  if (!bytes || !Number.isFinite(bytes) || bytes <= 0) return null
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function ZCraftPreviewPane({
  target,
  iconStyle,
  onClose,
}: {
  target: ZCraftPreviewTarget
  iconStyle: ZCraftIconStyle
  onClose: () => void
}) {
  const [page, setPage] = useState(1)
  const [imgLoading, setImgLoading] = useState(true)
  const [imgError, setImgError] = useState<string | null>(null)
  const [fileMeta, setFileMeta] = useState<ZCraftFileMeta | null>(null)
  const [liveQa, setLiveQa] = useState<ZCraftQaPayload | null>(target.embeddedQa ?? null)
  const [qaLoading, setQaLoading] = useState(false)
  const [copyOpen, setCopyOpen] = useState(false)
  const [destinations, setDestinations] = useState<ZCraftCopyDestination[]>([])
  const [copyBusy, setCopyBusy] = useState(false)
  const [openBusy, setOpenBusy] = useState<'file' | 'folder' | null>(null)
  const [copiedPath, setCopiedPath] = useState(false)
  const [actionStatus, setActionStatus] = useState<string | null>(null)

  const canPreview = ZCRAFT_PREVIEWABLE_EXTS.has(target.ext)
  const desc = getZCraftFormatDescriptor(target.ext)
  const encodedPath = encodeURIComponent(target.path)
  const downloadUrl = buildZCraftDownloadUrl(target.path)
  const previewUrl = buildZCraftPreviewUrl(target.path, page, 144)

  // Reset pagination and reload file metadata whenever a different file is opened.
  useEffect(() => {
    setPage(1)
    setImgLoading(canPreview)
    setImgError(null)
    setLiveQa(target.embeddedQa ?? null)
    setCopyOpen(false)
    setActionStatus(null)
    setCopiedPath(false)
    setFileMeta(null)

    let active = true
    void fetchZCraftFileMeta(target.path).then((meta) => {
      if (active && meta) setFileMeta(meta)
    })
    return () => {
      active = false
    }
  }, [target.path, target.embeddedQa, canPreview])

  const pageCount = target.pageCount ?? liveQa?.unit_count

  // Keyboard shortcuts: Escape closes the preview pane; Left/Right arrows flip slides/pages.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
      if (e.key === 'Escape') {
        e.preventDefault()
        onClose()
        return
      }
      if (!canPreview) return
      if (e.key === 'ArrowLeft' && page > 1) {
        e.preventDefault()
        setImgError(null)
        setImgLoading(true)
        setPage((p) => Math.max(1, p - 1))
      } else if (
        e.key === 'ArrowRight' &&
        !(pageCount && target.ext !== 'docx' && page >= pageCount)
      ) {
        e.preventDefault()
        setImgError(null)
        setImgLoading(true)
        setPage((p) => p + 1)
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [canPreview, onClose, page, pageCount, target.ext])

  const canOpenLocal = Boolean(fileMeta?.can_open_local)
  const displayDir = fileMeta?.display_dir || dirNameFromPath(target.path)
  const fullLocalPath = fileMeta?.local_path || target.path
  const resolvedBytes = target.bytes ?? (fileMeta && fileMeta.bytes > 0 ? fileMeta.bytes : undefined)

  const subtitleParts: string[] =
    target.telemetryPills && target.telemetryPills.length > 0
      ? [...target.telemetryPills]
      : [desc.label, formatBytes(resolvedBytes)].filter((v): v is string => Boolean(v))

  const handleCopyPath = async () => {
    if (!fullLocalPath) return
    try {
      await navigator.clipboard.writeText(fullLocalPath)
      setCopiedPath(true)
      setActionStatus(`Copied ${fileMeta?.display_path || fullLocalPath}`)
      window.setTimeout(() => setCopiedPath(false), 1800)
    } catch {
      setActionStatus(fullLocalPath)
    }
  }

  const handleLocalOpen = async (mode: 'file' | 'folder') => {
    if (openBusy) return
    if (!canOpenLocal) {
      if (mode === 'folder') {
        await handleCopyPath()
      }
      return
    }
    setOpenBusy(mode)
    setActionStatus(null)
    try {
      const res = await openLocalZCraftPath(target.path, mode)
      if (res.ok) {
        setActionStatus(
          mode === 'folder'
            ? `Opened folder ${res.display_dir ?? displayDir}`
            : `Opened ${res.filename ?? target.filename}`,
        )
      } else {
        setActionStatus(res.error ?? `Could not open ${mode}`)
      }
    } finally {
      setOpenBusy(null)
    }
  }

  const toggleCopyMenu = async () => {
    const next = !copyOpen
    setCopyOpen(next)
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
    setActionStatus(null)
    try {
      const resp = await fetch(ZCRAFT_API.copy, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source: target.path, target_id: targetId }),
      })
      const data = (await resp.json()) as { ok?: boolean; display_path?: string; error?: string }
      if (resp.ok && data.ok) {
        setActionStatus(`Saved copy to ${data.display_path ?? targetId}`)
        setCopyOpen(false)
      } else {
        setActionStatus(data.error ?? 'Failed to save copy')
      }
    } catch {
      setActionStatus('Failed to save copy')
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
        if (data.qa) setLiveQa(data.qa)
      }
    } finally {
      setQaLoading(false)
    }
  }

  const canGoNext = !(pageCount && target.ext !== 'docx' && page >= pageCount)

  return (
    <motion.aside
      data-slot="zcraft-preview-pane"
      initial={{ opacity: 0, x: 24 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, x: 24 }}
      transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      className="fixed inset-0 z-40 flex h-full w-full flex-col border-l border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] lg:static lg:z-auto lg:w-[46%] lg:min-w-[400px] lg:max-w-[780px] lg:shrink-0"
    >
      {/* Top Header Bar */}
      <div className="flex items-center justify-between gap-2.5 border-b border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <button
            type="button"
            onClick={() => void handleLocalOpen('file')}
            disabled={!canOpenLocal || openBusy !== null}
            title={
              canOpenLocal
                ? `Open ${target.filename} in desktop app`
                : target.filename
            }
            className="inline-flex shrink-0 cursor-pointer items-center justify-center rounded-lg transition-transform hover:scale-[1.04] disabled:cursor-default disabled:hover:scale-100"
          >
            {openBusy === 'file' ? (
              <span className="inline-flex size-7 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)]">
                <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
              </span>
            ) : (
              <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="sm" />
            )}
          </button>
          <div className="min-w-0">
            <div className="truncate text-[13px] font-medium text-[var(--fg)]">
              {target.filename}
            </div>
            <div className="truncate text-[11px] text-[var(--muted)]">
              {subtitleParts.join(' · ')}
            </div>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          {canOpenLocal ? (
            <button
              type="button"
              onClick={() => void handleLocalOpen('file')}
              disabled={openBusy !== null}
              title={`Open ${target.filename} in desktop app`}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
            >
              {openBusy === 'file' ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <ExternalLink className="size-3.5" />
              )}
              <span className="hidden sm:inline">Open</span>
            </button>
          ) : null}

          {canPreview ? (
            liveQa ? (
              <span
                title={
                  liveQa.passed
                    ? 'ZCraft QA passed'
                    : liveQa.next_actions?.join(' ') || 'QA findings'
                }
                className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)]"
              >
                {liveQa.passed ? (
                  <CheckCircle2 className="size-3 text-[var(--accent)]" />
                ) : (
                  <AlertTriangle className="size-3 text-[var(--accent)]" />
                )}
                <span>{liveQa.score_0_100}/100</span>
              </span>
            ) : (
              <button
                type="button"
                onClick={() => void runLiveQa()}
                disabled={qaLoading}
                title="Run ZCraft QA audit"
                className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)] disabled:opacity-50"
              >
                {qaLoading ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ShieldCheck className="size-3.5" />
                )}
                <span className="hidden sm:inline">QA</span>
              </button>
            )
          ) : null}

          <button
            type="button"
            onClick={() => void toggleCopyMenu()}
            disabled={copyBusy}
            title="Save a copy to another folder"
            className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
          >
            {copyBusy ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <FolderPlus className="size-3.5" />
            )}
            <span className="hidden xl:inline">Save copy</span>
          </button>

          <a
            href={downloadUrl}
            download={target.filename}
            title={`Download ${target.filename}`}
            aria-label={`Download ${target.filename}`}
            className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] transition-colors hover:border-[var(--accent)] hover:text-[var(--accent)]"
          >
            <Download className="size-3.5" />
          </a>

          <button
            type="button"
            onClick={onClose}
            title="Close preview (Esc)"
            aria-label="Close document preview"
            className="inline-flex size-7 items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)]"
          >
            <X className="size-4" />
          </button>
        </div>
      </div>

      {/* Clickable Local Directory Bar */}
      {displayDir ? (
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-3.5 py-1.5 text-[11px]">
          <div className="flex min-w-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => void handleLocalOpen('folder')}
              disabled={openBusy !== null}
              title={
                canOpenLocal
                  ? `Open folder ${fileMeta?.local_dir || displayDir}`
                  : `Copy local path ${fullLocalPath}`
              }
              className="inline-flex max-w-full min-w-0 items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)] disabled:opacity-60"
            >
              {openBusy === 'folder' ? (
                <Loader2 className="size-3 shrink-0 animate-spin text-[var(--accent)]" />
              ) : (
                <FolderOpen className="size-3 shrink-0 text-[var(--accent)]" />
              )}
              <span className="truncate">{displayDir}</span>
            </button>
            <button
              type="button"
              onClick={() => void handleCopyPath()}
              title={`Copy local path (${fullLocalPath})`}
              aria-label="Copy local file path"
              className="inline-flex shrink-0 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)]"
            >
              {copiedPath ? (
                <Check className="size-3 text-[var(--accent)]" />
              ) : (
                <Copy className="size-3" />
              )}
            </button>
          </div>
          {actionStatus ? (
            <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
              {actionStatus}
            </span>
          ) : null}
        </div>
      ) : actionStatus ? (
        <div className="border-b border-[var(--border)] bg-[var(--bg)] px-3.5 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
          {actionStatus}
        </div>
      ) : null}

      {/* Expandable Save Copy Destination Drawer */}
      {copyOpen ? (
        <div className="border-b border-[var(--border)] bg-[var(--surface)]/55 px-3.5 py-2.5">
          <div className="mb-1.5 text-[11px] font-medium text-[var(--muted)]">
            Save a copy of <span className="font-mono text-[var(--fg)]">{target.filename}</span> to:
          </div>
          <div className="flex flex-wrap gap-1.5">
            {destinations.map((dest) => (
              <button
                key={dest.id}
                type="button"
                disabled={copyBusy}
                onClick={() => void handleSaveCopy(dest.id)}
                title={dest.path}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
              >
                <FolderPlus className="size-3 text-[var(--accent)]" />
                <span>{dest.label}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}

      {/* QA Findings Banner (only when QA fails) */}
      {liveQa && !liveQa.passed && liveQa.next_actions && liveQa.next_actions.length > 0 ? (
        <div className="border-b border-[var(--border)] bg-[var(--surface)]/55 px-3.5 py-2 text-[11px] text-[var(--muted)]">
          <span className="font-medium text-[var(--fg)]">QA actions: </span>
          {liveQa.next_actions.join(' ')}
        </div>
      ) : null}

      {/* Main Live Pure-Rust Preview Viewport */}
      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-auto bg-[var(--bg)] p-4">
        {canPreview ? (
          <>
            {imgLoading ? (
              <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                <span>Rendering page {page}…</span>
              </div>
            ) : null}
            {imgError ? (
              <div className="flex flex-col items-center gap-2.5 text-center text-xs text-[var(--muted)]">
                <span>{imgError}</span>
                {canOpenLocal ? (
                  <button
                    type="button"
                    onClick={() => void handleLocalOpen('file')}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5 text-xs font-medium text-[var(--fg)] hover:border-[var(--accent)]"
                  >
                    <ExternalLink className="size-3.5" />
                    <span>Open in desktop app</span>
                  </button>
                ) : null}
              </div>
            ) : (
              <img
                key={`${target.path}-${page}`}
                src={previewUrl}
                alt={`${target.filename} page ${page}`}
                onLoad={() => setImgLoading(false)}
                onError={() => {
                  setImgLoading(false)
                  setImgError(`Page ${page} could not be rendered.`)
                }}
                className={`max-h-full max-w-full rounded-lg border border-[var(--border)] object-contain shadow-sm transition-opacity duration-150 ${
                  imgLoading ? 'hidden' : 'opacity-100'
                }`}
              />
            )}
          </>
        ) : (
          <div className="flex max-w-xs flex-col items-center gap-3 text-center">
            <ZCraftFileIcon ext={target.ext} iconStyle={iconStyle} size="md" />
            <div>
              <div className="text-sm font-medium text-[var(--fg)]">{target.filename}</div>
              <div className="mt-1 text-xs text-[var(--muted)]">
                Inline page preview is available for PDF, PPTX, DOCX, and XLSX files.
              </div>
            </div>
            <div className="flex items-center gap-2">
              {canOpenLocal ? (
                <button
                  type="button"
                  onClick={() => void handleLocalOpen('file')}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5 text-xs font-medium text-[var(--fg)] hover:border-[var(--accent)]"
                >
                  <ExternalLink className="size-3.5" />
                  <span>Open</span>
                </button>
              ) : null}
              <a
                href={downloadUrl}
                download={target.filename}
                className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-xs font-medium text-[var(--primary-fg)] hover:opacity-90"
              >
                <Download className="size-3.5" />
                <span>Download</span>
              </a>
            </div>
          </div>
        )}
      </div>

      {/* Bottom Pagination Bar */}
      {canPreview ? (
        <div className="flex items-center justify-between border-t border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-2 text-[11px] text-[var(--muted)]">
          <span className="font-mono">
            {target.ext === 'pptx' ? 'Slide' : 'Page'} {page}
            {pageCount && target.ext !== 'docx' ? ` / ${pageCount}` : ''}
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={page <= 1}
              onClick={() => {
                setImgError(null)
                setImgLoading(true)
                setPage((p) => Math.max(1, p - 1))
              }}
              aria-label="Previous page"
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-35"
            >
              <ChevronLeft className="size-3.5" />
            </button>
            <button
              type="button"
              disabled={!canGoNext}
              onClick={() => {
                setImgError(null)
                setImgLoading(true)
                setPage((p) => p + 1)
              }}
              aria-label="Next page"
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-35"
            >
              <ChevronRight className="size-3.5" />
            </button>
          </div>
        </div>
      ) : null}
    </motion.aside>
  )
}
