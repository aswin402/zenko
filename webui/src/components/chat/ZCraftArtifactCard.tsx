/**
 * Live 60/30/10 ZCraft Document Artifact Preview & Download Card.
 * Strictly inherits the active global theme (`--bg`, `--surface`, `--fg`, `--muted`, `--border`,
 * `--accent`, `--primary-fg`) with zero hardcoded colors.
 */
import { useEffect, useState } from 'react'
import {
  AlertTriangle,
  Archive,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FileText,
  FolderOpen,
  FolderPlus,
  Layers,
  Loader2,
  ShieldCheck,
  Table2,
} from 'lucide-react'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  ZCRAFT_API,
  ZCRAFT_PREVIEWABLE_EXTS,
  baseNameFromPath,
  buildZCraftDownloadUrl,
  buildZCraftPreviewUrl,
  dirNameFromPath,
  extFromPath,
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

interface ZCraftQaPayload {
  format: string
  passed: boolean
  score_0_100: number
  unit_count: number
  unit_label: string
  errors?: string[]
  warnings?: string[]
  next_actions?: string[]
}

const ACTION_LABELS: Readonly<Record<string, string>> = {
  create_pdf: 'Created PDF',
  create_docx: 'Created Word Doc',
  create_xlsx: 'Created Workbook',
  create_pptx: 'Created Deck',
  edit_docx: 'Edited Word Doc',
  redline_docx: 'Redlined Word Doc',
  review_docx: 'Reviewed Word Doc',
  mail_merge: 'Bulk Mail Merge',
  fill_template: 'Rendered Template',
  edit_xlsx: 'Edited Workbook',
  read_range: 'Read Excel Range',
  transform_xlsx: 'Transformed Workbook',
  pivot_xlsx: 'Built Pivot Table',
  formula_check: 'Audited Formulas',
  edit_pptx: 'Edited Deck',
  organize_pptx: 'Organized Deck',
  convert: 'Converted Document',
  merge_pdf: 'Merged PDF',
  split_pdf: 'Split PDF',
  organize_pdf: 'Organized PDF',
  compress_pdf: 'Compressed PDF',
  redact_pdf: 'Redacted PDF',
  images_to_pdf: 'Packed Images to PDF',
  stamp_pdf: 'Stamped PDF',
  sanitize_pdf: 'Sanitized PDF',
  watermark_pdf: 'Watermarked PDF',
  search_pdf: 'Searched PDF',
  list_annotations: 'Listed PDF Annotations',
  annotate_pdf: 'Annotated PDF',
  protect_pdf: 'Encrypted PDF (AES-256)',
  unlock_pdf: 'Unlocked PDF',
  add_form_fields: 'Authored PDF Form Fields',
  list_bookmarks: 'Listed PDF Bookmarks',
  set_bookmarks: 'Updated PDF Bookmarks',
  set_page_labels: 'Updated Page Labels',
  fill_form: 'Filled PDF Form',
  list_forms: 'Listed PDF Forms',
  inspect: 'Inspected Document',
  to_markdown: 'Converted to Markdown',
  dump: 'Exported Blueprint',
  batch: 'Atomic Batch Edit',
  preview: 'Rasterized Preview',
  verify: 'Verified Document',
  digest_archive: 'Digested Archive',
  diff: 'Compared Documents',
}

function parseJsonSafe(raw: string | undefined): Record<string, unknown> {
  if (!raw) return {}
  try {
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : {}
  } catch {
    return {}
  }
}

function formatBytes(bytes: number | undefined): string | null {
  if (!bytes || !Number.isFinite(bytes) || bytes <= 0) return null
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

function FormatIcon({ ext }: { ext: string }) {
  switch (ext) {
    case 'xlsx':
    case 'ods':
    case 'csv':
      return <Table2 className="size-4 shrink-0 text-[var(--accent)]" />
    case 'pptx':
      return <Layers className="size-4 shrink-0 text-[var(--accent)]" />
    case 'zip':
      return <Archive className="size-4 shrink-0 text-[var(--accent)]" />
    default:
      return <FileText className="size-4 shrink-0 text-[var(--accent)]" />
  }
}

export function ZCraftArtifactCard({
  tool,
  args,
  className = '',
  surface = 'activity',
}: {
  tool: NormalizedToolStep
  args: Record<string, unknown>
  className?: string
  surface?: 'activity' | 'output'
}) {
  const out = parseJsonSafe(tool.content)
  const receipt =
    out.receipt && typeof out.receipt === 'object'
      ? (out.receipt as Record<string, unknown>)
      : {}
  const embeddedQa =
    out.qa && typeof out.qa === 'object'
      ? (out.qa as ZCraftQaPayload)
      : out.report && typeof out.report === 'object' && 'score_0_100' in (out.report as object)
        ? (out.report as ZCraftQaPayload)
        : null

  const action = typeof args.action === 'string' ? args.action : 'zcraft'
  const vaultPath = typeof out.vault_path === 'string' && out.vault_path ? out.vault_path : ''
  const artifactPath =
    (typeof out.output === 'string' && out.output) ||
    vaultPath ||
    (typeof out.source === 'string' && out.source) ||
    (typeof out.path === 'string' && out.path) ||
    (typeof args.output === 'string' && args.output) ||
    (typeof args.path === 'string' && args.path) ||
    ''

  const ext = extFromPath(artifactPath)
  const displayName = artifactPath
    ? baseNameFromPath(artifactPath)
    : ACTION_LABELS[action] ?? 'ZCraft'
  const bytesVal =
    (typeof receipt.bytes === 'number' ? receipt.bytes : undefined) ??
    (typeof out.bytes === 'number' ? out.bytes : undefined)

  const pageCount =
    (typeof receipt.pages === 'number' ? receipt.pages : undefined) ??
    (typeof receipt.slide_count === 'number' ? receipt.slide_count : undefined) ??
    (typeof receipt.sheet_count === 'number' ? receipt.sheet_count : undefined) ??
    (typeof receipt.total_pages === 'number' ? receipt.total_pages : undefined) ??
    embeddedQa?.unit_count

  const unitLabel =
    ext === 'pptx'
      ? 'slides'
      : ext === 'xlsx'
        ? 'sheets'
        : ext === 'docx'
          ? 'paragraphs'
          : 'pages'

  const canPreview =
    tool.status === 'ok' && artifactPath.length > 0 && ZCRAFT_PREVIEWABLE_EXTS.has(ext)
  const canDownload = tool.status === 'ok' && artifactPath.length > 0

  const [previewOpen, setPreviewOpen] = useState(false)
  const [page, setPage] = useState(1)
  const [imgLoading, setImgLoading] = useState(false)
  const [imgError, setImgError] = useState<string | null>(null)
  const [liveQa, setLiveQa] = useState<ZCraftQaPayload | null>(embeddedQa)
  const [qaLoading, setQaLoading] = useState(false)
  const [copyOpen, setCopyOpen] = useState(false)
  const [destinations, setDestinations] = useState<ZCraftCopyDestination[]>([])
  const [actionStatus, setActionStatus] = useState<string | null>(null)
  const [copyBusy, setCopyBusy] = useState(false)
  const [openBusy, setOpenBusy] = useState<'file' | 'folder' | null>(null)
  const [copiedPath, setCopiedPath] = useState(false)
  const [fileMeta, setFileMeta] = useState<ZCraftFileMeta | null>(null)

  useEffect(() => {
    if (!canDownload || !artifactPath) return
    let active = true
    void fetchZCraftFileMeta(artifactPath).then((meta) => {
      if (active && meta) setFileMeta(meta)
    })
    return () => {
      active = false
    }
  }, [artifactPath, canDownload])

  const encodedPath = encodeURIComponent(artifactPath)
  const previewUrl = buildZCraftPreviewUrl(artifactPath, page, 120)
  const downloadUrl = buildZCraftDownloadUrl(artifactPath)
  const resolvedBytes = bytesVal ?? (fileMeta && fileMeta.bytes > 0 ? fileMeta.bytes : undefined)
  const displayDir = fileMeta?.display_dir || dirNameFromPath(artifactPath)
  const fullLocalPath = fileMeta?.local_path || artifactPath
  const canOpenLocal = Boolean(canDownload && fileMeta?.can_open_local)

  const handleCopyPath = async () => {
    if (!fullLocalPath) return
    try {
      await navigator.clipboard.writeText(fullLocalPath)
      setCopiedPath(true)
      setActionStatus(`Copied path: ${fileMeta?.display_path || fullLocalPath}`)
      window.setTimeout(() => setCopiedPath(false), 1800)
    } catch {
      setActionStatus(fullLocalPath)
    }
  }

  const handleLocalOpen = async (mode: 'file' | 'folder') => {
    if (!artifactPath || openBusy) return
    if (!canOpenLocal) {
      if (mode === 'folder') {
        await handleCopyPath()
        return
      }
      if (canPreview) {
        setImgError(null)
        if (!previewOpen) setImgLoading(true)
        setPreviewOpen((v) => !v)
      }
      return
    }
    setOpenBusy(mode)
    setActionStatus(null)
    try {
      const res = await openLocalZCraftPath(artifactPath, mode)
      if (res.ok) {
        setActionStatus(
          mode === 'folder'
            ? `Opened folder ${res.display_dir ?? displayDir}`
            : `Opened ${res.filename ?? displayName}`,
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
        // Fallback silently if offline
      }
    }
  }

  const handleSaveCopy = async (targetId: string) => {
    if (!artifactPath || copyBusy) return
    setCopyBusy(true)
    setActionStatus(null)
    try {
      const resp = await fetch(ZCRAFT_API.copy, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ source: artifactPath, target_id: targetId }),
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
    if (!artifactPath || qaLoading) return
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

  const telemetryPills: string[] = []
  const sizeLabel = formatBytes(resolvedBytes)
  if (sizeLabel) telemetryPills.push(sizeLabel)
  if (pageCount && pageCount > 0) telemetryPills.push(`${pageCount} ${unitLabel}`)
  const formulaReport = receipt.formula_report as Record<string, unknown> | undefined
  if (formulaReport && typeof formulaReport.formula_count === 'number') {
    telemetryPills.push(
      `${formulaReport.formula_count} formulas · ${formulaReport.zero_errors ? '0 errors' : `${formulaReport.error_count ?? 1} err`}`,
    )
  }
  const layoutAudit = receipt.layout_audit as Record<string, unknown> | undefined
  if (layoutAudit && typeof layoutAudit.zero_overflows === 'boolean') {
    telemetryPills.push(
      layoutAudit.zero_overflows && layoutAudit.zero_overlaps ? '0 overflows' : 'layout warning',
    )
  }
  if (typeof out.total_files === 'number') {
    telemetryPills.push(`${out.total_files} files`)
  }
  if (vaultPath) {
    telemetryPills.push('Vault ✓')
  }

  return (
    <div
      data-slot="zcraft-artifact-card"
      data-surface={surface}
      className={`rounded-xl border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] transition-colors ${className}`}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <button
            type="button"
            disabled={!canDownload}
            onClick={() => void handleLocalOpen('file')}
            title={
              canOpenLocal
                ? `Open ${displayName} on this device`
                : canPreview
                  ? `Preview ${displayName}`
                  : displayName
            }
            className="flex size-8 shrink-0 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)] transition-colors hover:border-[var(--accent)] disabled:cursor-default disabled:hover:border-[var(--border)]"
          >
            {tool.status === 'running' || openBusy === 'file' ? (
              <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
            ) : (
              <FormatIcon ext={ext} />
            )}
          </button>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              {canDownload ? (
                <button
                  type="button"
                  onClick={() => void handleLocalOpen('file')}
                  title={
                    canOpenLocal
                      ? `Open ${displayName} in default desktop app`
                      : canPreview
                        ? `Toggle live preview for ${displayName}`
                        : `Path: ${fullLocalPath}`
                  }
                  className="truncate text-left text-xs font-medium text-[var(--fg)] transition-colors hover:text-[var(--accent)]"
                >
                  {displayName}
                </button>
              ) : (
                <span className="truncate text-xs font-medium text-[var(--fg)]">{displayName}</span>
              )}
              {ext ? (
                <span className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  {ext}
                </span>
              ) : null}
              {liveQa ? (
                <span className="inline-flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg)]">
                  {liveQa.passed ? (
                    <CheckCircle2 className="size-3 text-[var(--accent)]" />
                  ) : (
                    <AlertTriangle className="size-3 text-[var(--accent)]" />
                  )}
                  QA {liveQa.score_0_100}/100
                </span>
              ) : null}
            </div>
            <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--muted)]">
              <span>{ACTION_LABELS[action] ?? action}</span>
              {telemetryPills.map((pill) => (
                <span key={pill} className="before:mr-1.5 before:content-['·']">
                  {pill}
                </span>
              ))}
            </div>
            {canDownload && displayDir ? (
              <div className="mt-1 flex items-center gap-1 text-[11px]">
                <button
                  type="button"
                  onClick={() => void handleLocalOpen('folder')}
                  disabled={openBusy !== null}
                  title={
                    canOpenLocal
                      ? `Open folder ${fileMeta?.local_dir || displayDir}`
                      : `Copy path ${fullLocalPath}`
                  }
                  className="inline-flex max-w-full min-w-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)] disabled:opacity-60"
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
                  className="inline-flex shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--bg)] p-1 text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)]"
                >
                  {copiedPath ? (
                    <Check className="size-2.5 text-[var(--accent)]" />
                  ) : (
                    <Copy className="size-2.5" />
                  )}
                </button>
              </div>
            ) : null}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {canOpenLocal ? (
            <button
              type="button"
              onClick={() => void handleLocalOpen('file')}
              disabled={openBusy !== null}
              title={`Open ${displayName} natively`}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
            >
              {openBusy === 'file' ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <ExternalLink className="size-3.5" />
              )}
              <span>Open</span>
            </button>
          ) : null}

          {canPreview ? (
            <button
              type="button"
              onClick={() => {
                setImgError(null)
                if (!previewOpen) setImgLoading(true)
                setPreviewOpen((v) => !v)
              }}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]"
            >
              {previewOpen ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
              <span>{previewOpen ? 'Hide' : 'Preview'}</span>
            </button>
          ) : null}

          {canPreview && !liveQa ? (
            <button
              type="button"
              onClick={() => void runLiveQa()}
              disabled={qaLoading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)] disabled:opacity-50"
            >
              {qaLoading ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <ShieldCheck className="size-3.5" />
              )}
              <span>QA</span>
            </button>
          ) : null}

          {canDownload ? (
            <button
              type="button"
              onClick={() => void toggleCopyMenu()}
              disabled={copyBusy}
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
            >
              {copyBusy ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <FolderPlus className="size-3.5" />
              )}
              <span>Save copy</span>
            </button>
          ) : null}

          {canDownload ? (
            <a
              href={downloadUrl}
              download={displayName}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              <Download className="size-3.5" />
              <span>Download</span>
            </a>
          ) : null}
        </div>
      </div>

      {copyOpen && canDownload ? (
        <div className="border-t border-[var(--border)] bg-[var(--bg)] px-3 py-2">
          <div className="mb-1.5 text-[11px] font-medium text-[var(--muted)]">
            Save a copy of <span className="font-mono text-[var(--fg)]">{displayName}</span> to:
          </div>
          <div className="flex flex-wrap gap-1.5">
            {destinations.map((dest) => (
              <button
                key={dest.id}
                type="button"
                disabled={copyBusy}
                onClick={() => void handleSaveCopy(dest.id)}
                title={dest.path}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)] disabled:opacity-50"
              >
                <FolderPlus className="size-3 text-[var(--accent)]" />
                <span>{dest.label}</span>
              </button>
            ))}
          </div>
        </div>
      ) : null}

      {actionStatus ? (
        <div className="border-t border-[var(--border)] px-3 py-1.5 font-mono text-[11px] text-[var(--muted)]">
          {actionStatus}
        </div>
      ) : null}

      {tool.status === 'error' && tool.content ? (
        <div className="border-t border-[var(--border)] px-3 py-2 font-mono text-[11px] text-[var(--muted)]">
          {tool.content.slice(0, 320)}
        </div>
      ) : null}

      {liveQa && !liveQa.passed && liveQa.next_actions && liveQa.next_actions.length > 0 ? (
        <div className="border-t border-[var(--border)] px-3 py-2 text-[11px] text-[var(--muted)]">
          <span className="font-medium text-[var(--fg)]">QA actions: </span>
          {liveQa.next_actions.join(' ')}
        </div>
      ) : null}

      {previewOpen && canPreview ? (
        <div className="border-t border-[var(--border)] bg-[var(--bg)] p-3">
          <div className="mb-2 flex items-center justify-between text-[11px] text-[var(--muted)]">
            <span className="font-mono">
              Pure-Rust CPU Preview · Page {page}
              {pageCount && ext !== 'docx' ? ` / ${pageCount}` : ''}
            </span>
            <div className="flex items-center gap-1">
              <button
                type="button"
                disabled={page <= 1}
                onClick={() => {
                  setImgError(null)
                  setImgLoading(true)
                  setPage((p) => Math.max(1, p - 1))
                }}
                aria-label="Previous page"
                className="rounded border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--fg)] disabled:opacity-35"
              >
                <ChevronLeft className="size-3.5" />
              </button>
              <button
                type="button"
                disabled={Boolean(pageCount && ext !== 'docx' && page >= pageCount)}
                onClick={() => {
                  setImgError(null)
                  setImgLoading(true)
                  setPage((p) => p + 1)
                }}
                aria-label="Next page"
                className="rounded border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--fg)] disabled:opacity-35"
              >
                <ChevronRight className="size-3.5" />
              </button>
            </div>
          </div>
          <div className="relative flex min-h-[140px] items-center justify-center overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]">
            {imgLoading ? (
              <div className="flex items-center gap-2 py-8 text-xs text-[var(--muted)]">
                <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                <span>Rasterizing page {page}…</span>
              </div>
            ) : null}
            {imgError ? (
              <div className="py-6 text-xs text-[var(--muted)]">{imgError}</div>
            ) : (
              <img
                src={previewUrl}
                alt={`${displayName} page ${page}`}
                onLoad={() => setImgLoading(false)}
                onError={() => {
                  setImgLoading(false)
                  setImgError(`Page ${page} is not available for preview.`)
                }}
                className={`max-h-[460px] w-auto object-contain transition-opacity ${imgLoading ? 'hidden' : 'opacity-100'}`}
              />
            )}
          </div>
        </div>
      ) : null}
    </div>
  )
}
