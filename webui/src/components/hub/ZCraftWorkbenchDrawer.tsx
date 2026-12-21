import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  BookOpenText,
  Bookmark,
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  Eye,
  FileCode,
  FileText,
  FolderPlus,
  LayoutGrid,
  Loader2,
  Lock,
  RotateCw,
  ShieldAlert,
  ShieldCheck,
  Shrink,
  Table2,
  X,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'

type QuickOpId =
  | 'compress'
  | 'rotate_90'
  | 'sanitize'
  | 'bates_stamp'
  | 'protect_pdf'
  | 'redact_pdf'
  | 'notes_pages'
  | 'handouts_4'
  | 'to_markdown'
  | 'to_pdf'

type PromptKind = 'prefix' | 'password' | 'terms'

interface WorkbenchActionDef {
  op: QuickOpId
  label: string
  title: string
  icon: LucideIcon
  formats: readonly string[]
  promptKind?: PromptKind
  placeholder?: string
  defaultValue?: string
}

const WORKBENCH_ACTIONS: readonly WorkbenchActionDef[] = [
  {
    op: 'compress',
    label: 'Compress',
    title: 'Recompress PDF streams losslessly into ZCraft Vault',
    icon: Shrink,
    formats: ['pdf'],
  },
  {
    op: 'rotate_90',
    label: 'Rotate 90°',
    title: 'Rotate all PDF pages +90° clockwise',
    icon: RotateCw,
    formats: ['pdf'],
  },
  {
    op: 'sanitize',
    label: 'Sanitize',
    title: 'Strip hidden metadata, XMP & active PDF scripts',
    icon: ShieldCheck,
    formats: ['pdf'],
  },
  {
    op: 'bates_stamp',
    label: 'Bates Stamp',
    title: 'Stamp sequential Bates numbers & page footers',
    icon: Bookmark,
    formats: ['pdf'],
    promptKind: 'prefix',
    placeholder: 'Bates prefix (e.g. EXH-)',
    defaultValue: 'EXH-',
  },
  {
    op: 'protect_pdf',
    label: 'Protect',
    title: 'Encrypt PDF with PDF 2.0 AES-256 password',
    icon: Lock,
    formats: ['pdf'],
    promptKind: 'password',
    placeholder: 'Enter AES-256 open password…',
  },
  {
    op: 'redact_pdf',
    label: 'Redact',
    title: 'Destructively scrub sensitive literal terms',
    icon: ShieldAlert,
    formats: ['pdf'],
    promptKind: 'terms',
    placeholder: 'Comma-separated terms to redact (e.g. SSN, ACME Corp)',
  },
  {
    op: 'to_pdf',
    label: 'To PDF',
    title: 'Export pure-Rust PDF into ZCraft Vault',
    icon: FileText,
    formats: ['docx', 'xlsx', 'pptx', 'csv', 'md', 'markdown', 'txt', 'png', 'jpg', 'jpeg', 'webp', 'gif'],
  },
  {
    op: 'notes_pages',
    label: 'Notes PDF',
    title: 'Export PowerPoint slides with Speaker Notes pages',
    icon: BookOpenText,
    formats: ['pptx'],
  },
  {
    op: 'handouts_4',
    label: '4-up Handouts',
    title: 'Export 4-slides-per-page Letter handout grid PDF',
    icon: LayoutGrid,
    formats: ['pptx'],
  },
  {
    op: 'to_markdown',
    label: 'To MD',
    title: 'Extract clean Markdown into ZCraft Vault',
    icon: FileCode,
    formats: [
      'pdf', 'docx', 'xlsx', 'pptx', 'csv', 'ods', 'odt', 'rtf', 'tex', 'latex',
      'epub', 'ipynb', 'html', 'htm', 'eml', 'rss', 'atom',
    ],
  },
]

const QA_FORMATS = new Set(['pdf', 'docx', 'xlsx', 'pptx'])

interface SheetMeta {
  name: string
  rows: number
  cols: number
  formula_count: number
}

interface RangeSlice {
  sheet: string
  range: string
  rows: string[][]
  formulas?: Array<[string, string]>
}

interface InspectPayload {
  format: string
  file_name: string
  bytes: number
  page_count: number
  can_preview: boolean
  title?: string | null
  author?: string | null
  markdown?: string
  markdown_truncated?: boolean
  sheets?: SheetMeta[]
  active_sheet?: string | null
  range_slice?: RangeSlice | null
  details?: Record<string, unknown>
}

interface QaPayload {
  qa?: {
    passed?: boolean
    score_0_100?: number
    warnings?: string[]
    errors?: string[]
  }
}

interface DestinationEntry {
  id: string
  label: string
  kind: string
  path: string
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function ZCraftWorkbenchDrawer({
  path,
  onClose,
  onOpenPath,
  onChanged,
  toast,
}: {
  path: string
  onClose: () => void
  onOpenPath: (nextPath: string) => void
  onChanged: () => void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [inspect, setInspect] = useState<InspectPayload | null>(null)
  const [loading, setLoading] = useState(true)
  const [inspectError, setInspectError] = useState<string | null>(null)
  const [tab, setTab] = useState<'visual' | 'markdown' | 'sheet'>('visual')
  const [page, setPage] = useState(1)
  const [dpi, setDpi] = useState<110 | 150>(110)
  const [imgLoading, setImgLoading] = useState(false)
  const [imgError, setImgError] = useState(false)
  const [activeSheet, setActiveSheet] = useState<string | undefined>(undefined)
  const [qaScore, setQaScore] = useState<{ score: number; passed: boolean } | null>(null)
  const [copiedMd, setCopiedMd] = useState(false)
  const [busyOp, setBusyOp] = useState<QuickOpId | null>(null)
  const [pendingAction, setPendingAction] = useState<WorkbenchActionDef | null>(null)
  const [promptInput, setPromptInput] = useState('')
  const [lastOutput, setLastOutput] = useState<{ summary: string; hubPath: string } | null>(null)
  const [copyOpen, setCopyOpen] = useState(false)
  const [destinations, setDestinations] = useState<DestinationEntry[]>([])
  const [copyTargetId, setCopyTargetId] = useState('zcraft_vault')
  const [copying, setCopying] = useState(false)

  const loadInspect = useCallback(
    async (sheetOverride?: string) => {
      setLoading(true)
      setInspectError(null)
      try {
        const qs = new URLSearchParams({ path })
        if (sheetOverride) qs.set('sheet', sheetOverride)
        const data = await api<InspectPayload>(`/api/zcraft/inspect?${qs.toString()}`)
        setInspect(data)
        if (!sheetOverride) {
          setPage(1)
          setImgError(false)
          setActiveSheet(data.active_sheet || undefined)
          setTab(data.can_preview ? 'visual' : 'markdown')
        }
      } catch (err: unknown) {
        setInspectError(err instanceof Error ? err.message : 'Failed to inspect document')
      } finally {
        setLoading(false)
      }
    },
    [path],
  )

  useEffect(() => {
    setLastOutput(null)
    setPendingAction(null)
    setPromptInput('')
    setQaScore(null)
    setCopyOpen(false)
    loadInspect()
  }, [loadInspect])

  useEffect(() => {
    if (!inspect || !QA_FORMATS.has(inspect.format)) return
    let cancelled = false
    api<QaPayload>(`/api/zcraft/qa?path=${encodeURIComponent(path)}`)
      .then((res) => {
        if (!cancelled && res.qa && typeof res.qa.score_0_100 === 'number') {
          setQaScore({ score: res.qa.score_0_100, passed: Boolean(res.qa.passed) })
        }
      })
      .catch(() => {})
    return () => {
      cancelled = true
    }
  }, [inspect?.format, path])

  const format = useMemo(
    () => (inspect?.format || path.split('.').pop() || '').toLowerCase(),
    [inspect?.format, path],
  )

  const applicableActions = useMemo(
    () => WORKBENCH_ACTIONS.filter((a) => a.formats.includes(format)),
    [format],
  )

  const totalPages = Math.max(1, inspect?.page_count || 1)
  const previewSrc = `/api/zcraft/preview?path=${encodeURIComponent(path)}&page=${page}&dpi=${dpi}`

  const executeQuickOp = async (
    action: WorkbenchActionDef,
    paramValue?: string,
  ) => {
    const payload: Record<string, unknown> = { path, op: action.op }
    if (action.promptKind === 'prefix') {
      payload.prefix = (paramValue || action.defaultValue || 'EXH-').trim()
    } else if (action.promptKind === 'password') {
      const pwd = (paramValue || '').trim()
      if (!pwd) {
        toast('Enter a password to encrypt this PDF', 'error')
        return
      }
      payload.password = pwd
    } else if (action.promptKind === 'terms') {
      const terms = (paramValue || '')
        .split(',')
        .map((t) => t.trim())
        .filter(Boolean)
      if (terms.length === 0) {
        toast('Enter at least one term to redact', 'error')
        return
      }
      payload.terms = terms
    }

    setBusyOp(action.op)
    try {
      const res = await api<{ summary?: string; hub_path?: string }>('/api/zcraft/quick-op', {
        method: 'POST',
        body: JSON.stringify(payload),
      })
      const summary = res.summary || 'Completed'
      const hubPath = res.hub_path || ''
      toast(`${summary}${hubPath ? ` → ${hubPath}` : ''}`, 'success')
      setPendingAction(null)
      setPromptInput('')
      if (hubPath) {
        setLastOutput({ summary, hubPath })
      }
      onChanged()
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : 'Quick action failed', 'error')
    } finally {
      setBusyOp(null)
    }
  }

  const toggleCopyPanel = async () => {
    const next = !copyOpen
    setCopyOpen(next)
    if (next && destinations.length === 0) {
      try {
        const res = await api<{ destinations: DestinationEntry[] }>('/api/zcraft/destinations')
        setDestinations(res.destinations || [])
        if (res.destinations?.[0]?.id) setCopyTargetId(res.destinations[0].id)
      } catch (err: unknown) {
        toast(err instanceof Error ? err.message : 'Failed to load destinations', 'error')
      }
    }
  }

  const handleCopyToDest = async () => {
    setCopying(true)
    try {
      const res = await api<{ display_path?: string; bytes?: number }>('/api/zcraft/copy', {
        method: 'POST',
        body: JSON.stringify({ source: path, target_id: copyTargetId }),
      })
      toast(`Saved copy → ${res.display_path || copyTargetId}`, 'success')
      setCopyOpen(false)
      onChanged()
    } catch (err: unknown) {
      toast(err instanceof Error ? err.message : 'Failed to save copy', 'error')
    } finally {
      setCopying(false)
    }
  }

  const detailPairs = useMemo(() => {
    if (!inspect?.details || typeof inspect.details !== 'object') return []
    return Object.entries(inspect.details)
      .filter(([, v]) => v !== null && v !== undefined && v !== '' && typeof v !== 'object')
      .slice(0, 8)
  }, [inspect?.details])

  return (
    <div className="mt-3 flex flex-col gap-3 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg)] p-3.5 transition-all">
      {/* Header Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] pb-2.5">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="rounded border border-[var(--accent)] px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wide text-[var(--accent)]">
            {format || 'doc'}
          </span>
          <strong className="truncate font-mono text-[12.5px] text-[var(--fg)]">
            {inspect?.file_name || path.split('/').pop() || path}
          </strong>
          {inspect ? (
            <span className="font-mono text-[11px] text-[var(--muted)]">
              {formatBytes(inspect.bytes)} · {totalPages}{' '}
              {format === 'pptx' ? 'slide' : format === 'xlsx' ? 'sheet' : 'page'}
              {totalPages === 1 ? '' : 's'}
            </span>
          ) : null}
          {qaScore ? (
            <span
              className="rounded border px-1.5 py-0.5 font-mono text-[10px]"
              style={{
                borderColor: qaScore.passed ? 'var(--accent)' : 'var(--border)',
                color: qaScore.passed ? 'var(--accent)' : 'var(--muted)',
              }}
            >
              QA {qaScore.score}/100
            </span>
          ) : null}
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={toggleCopyPanel}
            className="z-btn z-btn-ghost z-btn-sm"
            title="Save a copy to Workspace, Vault, or Host Folder"
          >
            <FolderPlus className="size-3.5 text-[var(--accent)]" />
            <span>Save Copy</span>
          </button>
          <a
            href={`/api/zcraft/file?path=${encodeURIComponent(path)}`}
            download={inspect?.file_name || path.split('/').pop() || 'document'}
            className="z-btn z-btn-secondary z-btn-sm"
          >
            <Download className="size-3.5 text-[var(--accent)]" />
            <span>Download</span>
          </a>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close ZCraft Workbench"
            className="z-btn z-btn-ghost z-btn-sm"
          >
            <X className="size-3.5" />
          </button>
        </div>
      </div>

      {/* Optional Save Copy To… inline bar */}
      {copyOpen ? (
        <div className="flex flex-wrap items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2">
          <span className="font-mono text-[11px] text-[var(--muted)]">Copy to:</span>
          <div className="min-w-[210px] flex-1">
            <ZenkoSelect
              ariaLabel="Copy destination"
              value={copyTargetId}
              onChange={setCopyTargetId}
              options={destinations.map((d) => ({ value: d.id, label: d.label }))}
            />
          </div>
          <button
            type="button"
            disabled={copying || destinations.length === 0}
            onClick={handleCopyToDest}
            className="z-btn z-btn-primary z-btn-sm"
          >
            {copying ? <Loader2 className="size-3 animate-spin" /> : <Check className="size-3" />}
            <span>Save</span>
          </button>
          <button
            type="button"
            onClick={() => setCopyOpen(false)}
            className="z-btn z-btn-ghost z-btn-sm"
          >
            Cancel
          </button>
        </div>
      ) : null}

      {/* View Mode Tabs + Page Controls */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-0.5 font-mono text-[11px]">
          {inspect?.can_preview ? (
            <button
              type="button"
              onClick={() => setTab('visual')}
              className={`inline-flex items-center gap-1 rounded px-2.5 py-1 transition-colors ${
                tab === 'visual'
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]'
              }`}
            >
              <Eye className="size-3" />
              <span>Visual</span>
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => setTab('markdown')}
            className={`inline-flex items-center gap-1 rounded px-2.5 py-1 transition-colors ${
              tab === 'markdown'
                ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]'
            }`}
          >
            <FileCode className="size-3" />
            <span>Markdown</span>
          </button>
          {format === 'xlsx' && inspect?.range_slice ? (
            <button
              type="button"
              onClick={() => setTab('sheet')}
              className={`inline-flex items-center gap-1 rounded px-2.5 py-1 transition-colors ${
                tab === 'sheet'
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]'
              }`}
            >
              <Table2 className="size-3" />
              <span>Sheet Grid</span>
            </button>
          ) : null}
        </div>

        {tab === 'visual' && inspect?.can_preview ? (
          <div className="flex items-center gap-1.5 font-mono text-[11px]">
            <button
              type="button"
              disabled={page <= 1}
              onClick={() => {
                setImgError(false)
                setImgLoading(true)
                setPage((p) => Math.max(1, p - 1))
              }}
              aria-label="Previous page"
              className="rounded border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-40"
            >
              <ChevronLeft className="size-3.5" />
            </button>
            <span className="px-1 text-[var(--muted)]">
              {page} / {totalPages}
            </span>
            <button
              type="button"
              disabled={page >= totalPages}
              onClick={() => {
                setImgError(false)
                setImgLoading(true)
                setPage((p) => Math.min(totalPages, p + 1))
              }}
              aria-label="Next page"
              className="rounded border border-[var(--border)] bg-[var(--surface)] p-1 text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-40"
            >
              <ChevronRight className="size-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                setImgError(false)
                setImgLoading(true)
                setDpi((cur) => (cur === 110 ? 150 : 110))
              }}
              title="Toggle raster preview resolution"
              className="ml-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10.5px] text-[var(--muted)] hover:border-[var(--accent)] hover:text-[var(--fg)]"
            >
              {dpi} DPI
            </button>
          </div>
        ) : null}

        {tab === 'markdown' && inspect?.markdown ? (
          <button
            type="button"
            onClick={() => {
              navigator.clipboard?.writeText(inspect.markdown || '').then(() => {
                setCopiedMd(true)
                setTimeout(() => setCopiedMd(false), 1600)
              })
            }}
            className="z-btn z-btn-ghost z-btn-sm"
          >
            {copiedMd ? (
              <Check className="size-3 text-[var(--accent)]" />
            ) : (
              <Copy className="size-3 text-[var(--accent)]" />
            )}
            <span>{copiedMd ? 'Copied' : 'Copy MD'}</span>
          </button>
        ) : null}
      </div>

      {/* Main Content Surface */}
      {loading ? (
        <div className="flex h-48 items-center justify-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] font-mono text-[12px] text-[var(--muted)]">
          <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
          <span>Inspecting document…</span>
        </div>
      ) : inspectError ? (
        <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-3 font-mono text-[12px] text-[var(--muted)]">
          {inspectError}
        </div>
      ) : tab === 'visual' && inspect?.can_preview ? (
        <div className="relative flex min-h-[260px] items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-3">
          {imgLoading ? (
            <div className="pointer-events-none absolute inset-0 flex items-center justify-center bg-[var(--surface)]/75">
              <Loader2 className="size-5 animate-spin text-[var(--accent)]" />
            </div>
          ) : null}
          {imgError ? (
            <div className="flex flex-col items-center gap-2 py-8 text-center font-mono text-[12px] text-[var(--muted)]">
              <span>Preview unavailable for page {page} (document may be password-protected).</span>
              <button
                type="button"
                onClick={() => setTab('markdown')}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                Switch to Markdown
              </button>
            </div>
          ) : (
            <img
              key={previewSrc}
              src={previewSrc}
              alt={`${inspect.file_name} page ${page}`}
              onLoad={() => setImgLoading(false)}
              onError={() => {
                setImgLoading(false)
                setImgError(true)
              }}
              className="mx-auto max-h-[460px] w-auto rounded border border-[var(--border)] object-contain"
            />
          )}
        </div>
      ) : tab === 'sheet' && inspect?.range_slice ? (
        <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-2.5">
          {inspect.sheets && inspect.sheets.length > 1 ? (
            <div className="flex flex-wrap items-center gap-1">
              {inspect.sheets.map((s) => (
                <button
                  key={s.name}
                  type="button"
                  onClick={() => {
                    setActiveSheet(s.name)
                    loadInspect(s.name)
                  }}
                  className={`rounded border px-2 py-0.5 font-mono text-[10.5px] transition-colors ${
                    (activeSheet || inspect.active_sheet) === s.name
                      ? 'border-[var(--accent)] text-[var(--accent)]'
                      : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]'
                  }`}
                >
                  {s.name} ({s.rows}×{s.cols})
                </button>
              ))}
            </div>
          ) : null}
          <CompactScrollArea autoHeight viewportClassName="max-h-[340px]">
            <table className="w-full border-collapse font-mono text-[11px]">
              <tbody>
                {inspect.range_slice.rows.map((row, rIdx) => (
                  <tr
                    key={rIdx}
                    className={
                      rIdx === 0
                        ? 'border-b border-[var(--accent)] bg-[var(--bg)] font-semibold text-[var(--fg)]'
                        : 'border-b border-[var(--border)]/60 text-[var(--fg)]'
                    }
                  >
                    {row.map((cell, cIdx) => (
                      <td
                        key={cIdx}
                        className="max-w-[200px] truncate whitespace-nowrap px-2 py-1"
                        title={cell}
                      >
                        {cell}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </CompactScrollArea>
        </div>
      ) : (
        <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-3">
          {detailPairs.length > 0 ? (
            <div className="flex flex-wrap gap-1.5 border-b border-[var(--border)] pb-2 font-mono text-[10.5px]">
              {detailPairs.map(([k, v]) => (
                <span
                  key={k}
                  className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--muted)]"
                >
                  {k.replace(/_/g, ' ')}: <strong className="text-[var(--fg)]">{String(v)}</strong>
                </span>
              ))}
            </div>
          ) : null}
          <CompactScrollArea autoHeight viewportClassName="max-h-[340px] pr-2">
            <pre className="whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-[var(--fg)]">
              {inspect?.markdown || '(No text content extracted)'}
            </pre>
            {inspect?.markdown_truncated ? (
              <p className="mt-2 font-mono text-[10.5px] text-[var(--muted)]">
                Preview capped at 24,000 characters — run “To MD” for the full Markdown export.
              </p>
            ) : null}
          </CompactScrollArea>
        </div>
      )}

      {/* Format-Aware Quick Actions Strip */}
      {applicableActions.length > 0 ? (
        <div className="flex flex-col gap-2 border-t border-[var(--border)] pt-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {applicableActions.map((act) => {
              const Icon = act.icon
              const isPending = pendingAction?.op === act.op
              const isBusy = busyOp === act.op
              return (
                <button
                  key={act.op}
                  type="button"
                  disabled={busyOp !== null}
                  title={act.title}
                  onClick={() => {
                    if (act.promptKind) {
                      if (isPending) {
                        setPendingAction(null)
                        setPromptInput('')
                      } else {
                        setPendingAction(act)
                        setPromptInput(act.defaultValue || '')
                      }
                    } else {
                      executeQuickOp(act)
                    }
                  }}
                  className={`inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] border px-2.5 py-1 font-mono text-[11px] transition-colors disabled:opacity-50 ${
                    isPending
                      ? 'border-[var(--accent)] bg-[var(--surface)] text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]'
                  }`}
                >
                  {isBusy ? (
                    <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
                  ) : (
                    <Icon className="size-3 text-[var(--accent)]" />
                  )}
                  <span>{act.label}</span>
                </button>
              )
            })}
          </div>

          {pendingAction ? (
            <form
              className="flex flex-wrap items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2"
              onSubmit={(e) => {
                e.preventDefault()
                executeQuickOp(pendingAction, promptInput)
              }}
            >
              <input
                type={pendingAction.promptKind === 'password' ? 'password' : 'text'}
                value={promptInput}
                onChange={(e) => setPromptInput(e.target.value)}
                placeholder={pendingAction.placeholder}
                autoFocus
                className="min-w-[200px] flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="submit"
                disabled={busyOp !== null}
                className="z-btn z-btn-primary z-btn-sm"
              >
                {busyOp === pendingAction.op ? (
                  <Loader2 className="size-3 animate-spin" />
                ) : (
                  <Check className="size-3" />
                )}
                <span>Run {pendingAction.label}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setPendingAction(null)
                  setPromptInput('')
                }}
                className="z-btn z-btn-ghost z-btn-sm"
              >
                Cancel
              </button>
            </form>
          ) : null}
        </div>
      ) : null}

      {/* Latest Action Output Banner */}
      {lastOutput ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--accent)]/60 bg-[var(--surface)] px-3 py-1.5 font-mono text-[11px]">
          <span className="truncate text-[var(--fg)]">
            {lastOutput.summary} → <span className="text-[var(--accent)]">{lastOutput.hubPath}</span>
          </span>
          <button
            type="button"
            onClick={() => onOpenPath(lastOutput.hubPath)}
            className="z-btn z-btn-secondary z-btn-sm"
          >
            <Eye className="size-3 text-[var(--accent)]" />
            <span>Open Output</span>
          </button>
        </div>
      ) : null}
    </div>
  )
}
