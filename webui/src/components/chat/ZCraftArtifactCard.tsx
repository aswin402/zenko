/**
 * Minimal ChatGPT-style ZCraft Document Output Card.
 * - Left format icon (colored or non-colored via Studio Customization): click to open natively in desktop app.
 * - Card body / filename: click to open the live preview in the right-side split preview panel.
 * - Right download icon: click to download directly via `/api/zcraft/file?path=...`.
 * Strictly honors active global theme tokens and per-component Customization Studio overrides.
 */
import { useState, type MouseEvent } from 'react'
import { Download, Loader2 } from 'lucide-react'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  ZCraftFileIcon,
  getZCraftFormatDescriptor,
  type ZCraftCardVariant,
  type ZCraftIconStyle,
} from '@/components/chat/ZCraftFileIcon'
import {
  useZCraftPreview,
  type ZCraftPreviewTarget,
  type ZCraftQaPayload,
} from '@/components/chat/ZCraftPreviewContext'
import {
  baseNameFromPath,
  buildZCraftDownloadUrl,
  extFromPath,
  openLocalZCraftPath,
} from '@/lib/zcraft-links'
import { cn } from '@/lib/utils'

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
  protect_pdf: 'Encrypted PDF',
  unlock_pdf: 'Unlocked PDF',
  add_form_fields: 'Authored PDF Forms',
  list_bookmarks: 'Listed Bookmarks',
  set_bookmarks: 'Updated Bookmarks',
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
  create_image: 'Rendered Image',
  edit_image: 'Edited Image',
  patch_project: 'Updated Studio Project',
  create_svg: 'Created Vector SVG',
  create_diagram: 'Generated Diagram',
  render_template: 'Rendered Studio Card',
  create_animation: 'Rendered Animation',
  render_storyboard: 'Rendered Storyboard',
  create_video: 'Rendered Video',
  edit_video: 'Edited Video',
  deck_to_video: 'Converted Deck to Video',
  render_recipe: 'Rendered Motion Recipe',
  render_html: 'Rendered HTML',
  snapshot_frames: 'Captured Keyframe Snapshots',
  compare_renders: 'Visual Diff Heatmap',
  website_to_video: 'Generated Website Promo',
  visualize: 'Visualized Data',
  build_report: 'Built Executive BI Report',
  redact_pii: 'Redacted PII Dataset',
  query_sql: 'Exported SQL Query',
  transform: 'Transformed Dataset',
  forecast: 'Exported Forecast',
  cluster: 'Clustered Dataset',
  diff: 'Compared Documents',
  visual_diff: 'Visual Diff',
}

const CARD_VARIANT_STYLES: Readonly<Record<ZCraftCardVariant, string>> = {
  chatgpt_minimal:
    'rounded-xl border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong,var(--border))] hover:bg-[color-mix(in_srgb,var(--surface)_86%,var(--fg)_4%)]',
  soft_pill:
    'rounded-2xl border border-transparent bg-[var(--surface)] hover:bg-[color-mix(in_srgb,var(--surface)_82%,var(--fg)_6%)]',
  hairline_row:
    'rounded-lg border border-[var(--border)]/80 bg-transparent hover:border-[var(--accent)]/50 hover:bg-[var(--surface)]/55',
  accent_rail:
    'rounded-xl border border-[var(--border)] border-l-2 border-l-[var(--accent)] bg-[var(--surface)] hover:bg-[color-mix(in_srgb,var(--surface)_86%,var(--fg)_4%)]',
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

export function ZCraftDocumentCard({
  target,
  status = 'ok',
  errorText,
  variant,
  iconStyle,
  chromeClass,
  className = '',
  surface = 'output',
  onOpenPreviewOverride,
  onOpenAppOverride,
  interactiveDemo = false,
}: {
  target: ZCraftPreviewTarget
  status?: 'running' | 'ok' | 'error'
  errorText?: string
  variant?: ZCraftCardVariant
  iconStyle?: ZCraftIconStyle
  chromeClass?: string
  className?: string
  surface?: 'activity' | 'output'
  onOpenPreviewOverride?: (target: ZCraftPreviewTarget) => void
  onOpenAppOverride?: (target: ZCraftPreviewTarget) => void
  interactiveDemo?: boolean
}) {
  const ctx = useZCraftPreview()
  const resolvedVariant = variant ?? ctx.cardVariant
  const resolvedIconStyle = iconStyle ?? ctx.iconStyle
  const resolvedChrome = chromeClass ?? ctx.cardChrome

  const [openingApp, setOpeningApp] = useState(false)
  const [statusHint, setStatusHint] = useState<string | null>(null)

  const desc = getZCraftFormatDescriptor(target.ext)
  const canInteract = status === 'ok' && target.path.length > 0
  const downloadUrl = buildZCraftDownloadUrl(target.path)
  const isActiveInPreview = Boolean(
    ctx.activePreview && ctx.activePreview.path === target.path,
  )

  const handleOpenPreview = () => {
    if (!canInteract) return
    if (onOpenPreviewOverride) {
      onOpenPreviewOverride(target)
      return
    }
    if (interactiveDemo) {
      setStatusHint('Opens right-side live preview')
      window.setTimeout(() => setStatusHint(null), 1800)
      return
    }
    ctx.openPreview(target)
  }

  const handleOpenDesktopApp = async (e: MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation()
    if (!canInteract || openingApp) return
    if (onOpenAppOverride) {
      onOpenAppOverride(target)
      return
    }
    if (interactiveDemo) {
      setStatusHint(`Opens ${target.filename} in desktop app`)
      window.setTimeout(() => setStatusHint(null), 1800)
      return
    }
    setOpeningApp(true)
    try {
      const res = await openLocalZCraftPath(target.path, 'file')
      if (!res.ok) {
        // Remote / non-loopback fallback: open live right-side preview panel smoothly
        ctx.openPreview(target)
      }
    } finally {
      setOpeningApp(false)
    }
  }

  return (
    <div
      data-slot="zcraft-artifact-card"
      data-surface={surface}
      data-variant={resolvedVariant}
      data-icon-style={resolvedIconStyle}
      data-active-preview={isActiveInPreview ? 'true' : undefined}
      role={canInteract ? 'button' : undefined}
      tabIndex={canInteract ? 0 : undefined}
      onClick={handleOpenPreview}
      onKeyDown={(e) => {
        if (!canInteract) return
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          handleOpenPreview()
        }
      }}
      className={cn(
        'group flex w-full max-w-[440px] items-center gap-3 px-3 py-2.5 text-[var(--fg)] transition-all duration-150',
        canInteract && 'cursor-pointer',
        CARD_VARIANT_STYLES[resolvedVariant] ?? CARD_VARIANT_STYLES.chatgpt_minimal,
        isActiveInPreview && 'border-[var(--accent)]/60 ring-1 ring-[var(--accent)]/25',
        resolvedChrome,
        className,
      )}
    >
      <ZenkoTooltip
        label={`Open ${target.filename} in desktop app`}
        side="top"
        disabled={!canInteract}
      >
        <button
          type="button"
          disabled={!canInteract || openingApp}
          onClick={(e) => void handleOpenDesktopApp(e)}
          aria-label={`Open ${target.filename} in desktop app`}
          className="relative inline-flex shrink-0 cursor-pointer items-center justify-center rounded-lg transition-transform duration-150 hover:scale-[1.04] active:scale-95 disabled:cursor-default disabled:hover:scale-100"
        >
          {status === 'running' || openingApp ? (
            <span className="inline-flex size-9 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]">
              <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
            </span>
          ) : (
            <ZCraftFileIcon ext={target.ext} iconStyle={resolvedIconStyle} size="md" />
          )}
        </button>
      </ZenkoTooltip>

      <div className="min-w-0 flex-1">
        <div className="truncate text-[13px] font-medium leading-snug text-[var(--fg)] transition-colors group-hover:text-[var(--fg)]">
          {target.filename}
        </div>
        <div className="truncate text-[11px] leading-tight text-[var(--muted)]">
          {statusHint
            ? statusHint
            : status === 'running'
              ? 'Generating…'
              : status === 'error'
                ? errorText?.slice(0, 80) || 'Failed'
                : desc.label}
        </div>
      </div>

      {canInteract ? (
        <ZenkoTooltip label={`Download ${target.filename}`} side="top">
          <a
            href={interactiveDemo ? undefined : downloadUrl}
            download={interactiveDemo ? undefined : target.filename}
            onClick={(e) => {
              e.stopPropagation()
              if (interactiveDemo) {
                e.preventDefault()
                setStatusHint(`Downloads ${target.filename}`)
                window.setTimeout(() => setStatusHint(null), 1800)
              }
            }}
            aria-label={`Download ${target.filename}`}
            className="inline-flex size-8 shrink-0 items-center justify-center rounded-lg text-[var(--muted)] transition-colors duration-150 hover:bg-[var(--bg)] hover:text-[var(--fg)]"
          >
            <Download className="size-4" />
          </a>
        </ZenkoTooltip>
      ) : null}
    </div>
  )
}

export function buildZCraftTargetFromTool(
  tool: NormalizedToolStep,
  args: Record<string, unknown>,
): ZCraftPreviewTarget {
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
  const filename = artifactPath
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
          ? 'pages'
          : 'pages'

  const telemetryPills: string[] = []
  const sizeLabel = formatBytes(bytesVal)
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
    telemetryPills.push('Vault')
  }

  return {
    path: artifactPath,
    filename,
    ext,
    action: ACTION_LABELS[action] ?? action,
    bytes: bytesVal,
    pageCount,
    unitLabel,
    vaultPath: vaultPath || undefined,
    telemetryPills,
    embeddedQa,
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
  const target = buildZCraftTargetFromTool(tool, args)
  return (
    <ZCraftDocumentCard
      target={target}
      status={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'ok'}
      errorText={tool.status === 'error' ? tool.content : undefined}
      className={className}
      surface={surface}
    />
  )
}
