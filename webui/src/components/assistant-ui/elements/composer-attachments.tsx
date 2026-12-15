'use client'

/**
 * Assistant-UI `elements/composer-attachments` adapted for Zenko's 60/30/10 theme system.
 *
 * Provides:
 * - `ComposerAttachmentsStrip`: multi-variant staged/sent attachment renderer supporting
 *   Assistant-UI visual tiles (with click-to-zoom image lightbox), ChatCN compact FileCards,
 *   UIStacks attachment cards, and minimal inline pills.
 * - `filesToComposerAttachments`: safe client-side file/paste/folder serializer with size &
 *   count bounds matching `zenko-core` constants.
 * - `formatAttachmentBytes`: concise non-breaking size formatter.
 */

import { useState } from 'react'
import {
  Archive,
  Download,
  FileCode2,
  FileText,
  FolderOpen,
  ImageIcon,
  Plus,
  Table2,
  X,
  ZoomIn,
  type LucideIcon,
} from 'lucide-react'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/chatcn/dialog'
import { FileCard } from '@/components/ui/chatcn/file-card'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { UiStacksAttachment } from '@/components/uistacks'
import { cn } from '@/lib/utils'

export type ComposerAttachmentKind =
  | 'image'
  | 'document'
  | 'code'
  | 'workspace_file'
  | 'workspace_folder'

export type ComposerAttachmentsVariant =
  | 'aui_composer_attachments'
  | 'chatcn_attachment'
  | 'chatcn_file_cards'
  | 'uistacks_attachments'
  | 'minimal_pills'

export interface ComposerAttachmentItem {
  id: string
  name: string
  mime_type: string
  size_bytes: number
  kind: ComposerAttachmentKind
  preview_url?: string
  data_base64?: string
  text_content?: string
  workspace_path?: string
  source?: 'paste' | 'drop' | 'picker' | 'folder' | 'workspace'
}

export const COMPOSER_MAX_ATTACHMENTS = 8
export const COMPOSER_MAX_FILE_BYTES = 10 * 1024 * 1024
export const COMPOSER_MAX_INLINE_TEXT_BYTES = 2 * 1024 * 1024

const CODE_EXTS = new Set([
  'rs', 'ts', 'tsx', 'js', 'jsx', 'mjs', 'cjs', 'py', 'go', 'java', 'kt', 'c', 'cc', 'cpp',
  'h', 'hpp', 'cs', 'rb', 'php', 'swift', 'zig', 'sh', 'bash', 'zsh', 'sql', 'toml', 'yaml',
  'yml', 'json', 'jsonc', 'xml', 'html', 'htm', 'css', 'scss', 'vue', 'svelte', 'lua',
])

const TEXT_EXTS = new Set([
  'txt', 'md', 'markdown', 'mdx', 'csv', 'tsv', 'log', 'ini', 'cfg', 'conf', 'diff', 'patch',
  'rst', 'tex', 'svg',
])

const SHEET_EXTS = new Set(['csv', 'tsv', 'xls', 'xlsx', 'ods'])
const ARCHIVE_EXTS = new Set(['zip', 'tar', 'gz', 'tgz', '7z', 'rar', 'xz'])

function extensionOf(name: string): string {
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : ''
}

export function formatAttachmentBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return ''
  if (bytes < 1024) return `${bytes}\u00a0B`
  const units = ['KB', 'MB', 'GB']
  let val = bytes / 1024
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  const num = val < 10 ? val.toFixed(1).replace(/\.0$/, '') : String(Math.round(val))
  return `${num}\u00a0${units[idx]}`
}

function classifyFileKind(file: File): ComposerAttachmentKind {
  if (file.type.startsWith('image/')) return 'image'
  const ext = extensionOf(file.name)
  if (CODE_EXTS.has(ext)) return 'code'
  return 'document'
}

function isTextReadable(file: File): boolean {
  if (file.size > COMPOSER_MAX_INLINE_TEXT_BYTES) return false
  if (
    file.type.startsWith('text/') ||
    file.type === 'application/json' ||
    file.type === 'application/xml' ||
    file.type === 'application/javascript'
  ) {
    return true
  }
  const ext = extensionOf(file.name)
  return CODE_EXTS.has(ext) || TEXT_EXTS.has(ext)
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(typeof reader.result === 'string' ? reader.result : '')
    reader.onerror = () => reject(reader.error || new Error('Failed to read file'))
    reader.readAsDataURL(file)
  })
}

function readAsText(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(typeof reader.result === 'string' ? reader.result : '')
    reader.onerror = () => reject(reader.error || new Error('Failed to read text file'))
    reader.readAsText(file)
  })
}

function attachmentIconFor(item: ComposerAttachmentItem): LucideIcon {
  if (item.kind === 'workspace_folder') return FolderOpen
  if (item.kind === 'image' || item.mime_type.startsWith('image/')) return ImageIcon
  const ext = extensionOf(item.name)
  if (SHEET_EXTS.has(ext)) return Table2
  if (ARCHIVE_EXTS.has(ext)) return Archive
  if (item.kind === 'code' || CODE_EXTS.has(ext)) return FileCode2
  return FileText
}

function attachmentTagFor(item: ComposerAttachmentItem): string {
  if (item.kind === 'workspace_folder') return 'FOLDER'
  if (item.kind === 'workspace_file') {
    const ext = extensionOf(item.name)
    return ext ? ext.toUpperCase() : 'WORKSPACE'
  }
  const ext = extensionOf(item.name)
  if (ext) return ext.toUpperCase()
  if (item.mime_type.startsWith('image/')) return 'IMG'
  return 'FILE'
}

export async function filesToComposerAttachments(
  files: File[],
  source: 'paste' | 'drop' | 'picker' | 'folder',
  existingCount: number,
): Promise<{ accepted: ComposerAttachmentItem[]; rejected: string[] }> {
  const accepted: ComposerAttachmentItem[] = []
  const rejected: string[] = []
  let remaining = Math.max(0, COMPOSER_MAX_ATTACHMENTS - existingCount)
  let pasteSeq = existingCount + 1

  for (const file of files) {
    if (remaining <= 0) {
      rejected.push(`Limit of ${COMPOSER_MAX_ATTACHMENTS} attachments reached (${file.name} skipped).`)
      continue
    }
    if (file.size > COMPOSER_MAX_FILE_BYTES) {
      rejected.push(`${file.name} exceeds 10 MB limit.`)
      continue
    }
    const relPath = (file as File & { webkitRelativePath?: string }).webkitRelativePath
    let displayName = (relPath && relPath.trim()) || file.name.trim()
    if (!displayName || (source === 'paste' && displayName === 'image.png')) {
      const ext = file.type.split('/')[1]?.replace(/[^a-z0-9]/gi, '') || 'png'
      displayName = `pasted-${file.type.startsWith('image/') ? 'image' : 'file'}-${pasteSeq}.${ext}`
      pasteSeq += 1
    }
    const kind = classifyFileKind(file)
    try {
      const dataUrl = await readAsDataUrl(file)
      const commaIdx = dataUrl.indexOf(',')
      const base64Only = commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl
      let textContent: string | undefined
      if (kind !== 'image' && isTextReadable(file)) {
        try {
          textContent = await readAsText(file)
        } catch {
          textContent = undefined
        }
      }
      accepted.push({
        id: `att_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`,
        name: displayName,
        mime_type: file.type || 'application/octet-stream',
        size_bytes: file.size,
        kind,
        preview_url: kind === 'image' ? dataUrl : undefined,
        data_base64: base64Only,
        text_content: textContent,
        source,
      })
      remaining -= 1
    } catch {
      rejected.push(`Could not read ${displayName}.`)
    }
  }

  return { accepted, rejected }
}

/**
 * Assistant-UI `elements/composer-attachments` strip with full Appearance Studio variant support
 * (`aui_composer_attachments`, `chatcn_file_cards`, `uistacks_attachments`, `minimal_pills`)
 * and independent per-component Border, Corner Radius & Background chrome.
 */
export function ComposerAttachmentsStrip({
  items,
  variant = 'aui_composer_attachments',
  showSize = true,
  onRemove,
  onAdd,
  readOnly = false,
  className,
  itemChromeClass,
}: {
  items: readonly ComposerAttachmentItem[]
  variant?: ComposerAttachmentsVariant | string
  showSize?: boolean
  onRemove?: (id: string) => void
  onAdd?: () => void
  readOnly?: boolean
  className?: string
  itemChromeClass?: string
}) {
  const [lightbox, setLightbox] = useState<ComposerAttachmentItem | null>(null)

  if (items.length === 0) return null

  const normalizedVariant: ComposerAttachmentsVariant =
    variant === 'chatcn_attachment' ||
    variant === 'chatcn_file_cards' ||
    variant === 'uistacks_attachments' ||
    variant === 'minimal_pills'
      ? variant
      : 'aui_composer_attachments'

  const renderTile = (item: ComposerAttachmentItem) => {
    const isImage =
      (item.kind === 'image' || item.mime_type.startsWith('image/')) && Boolean(item.preview_url)
    const Icon = attachmentIconFor(item)
    const sizeText = showSize ? formatAttachmentBytes(item.size_bytes) : ''
    const subtitle =
      item.workspace_path && item.workspace_path !== item.name
        ? item.workspace_path
        : [attachmentTagFor(item), sizeText].filter(Boolean).join(' · ')

    // Variant: ChatCN Attachment (`chatcn.dev/r/attachment.json`)
    if (normalizedVariant === 'chatcn_attachment') {
      return (
        <div
          key={item.id}
          data-slot="attachment"
          data-attachment-variant="chatcn_attachment"
          className={cn(
            'group/att relative inline-flex h-12 max-w-[240px] shrink-0 items-center gap-2.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]/90 px-2 py-1.5 pr-2.5 text-left transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--surface)]',
            itemChromeClass,
          )}
        >
          {isImage ? (
            <button
              type="button"
              onClick={() => setLightbox(item)}
              aria-label={`Preview ${item.name}`}
              className="relative size-8 shrink-0 cursor-pointer overflow-hidden rounded-[6px] border border-[var(--border)] bg-[var(--surface)]"
            >
              <img
                src={item.preview_url}
                alt={item.name}
                className="size-full object-cover"
              />
            </button>
          ) : (
            <span className="grid size-8 shrink-0 place-items-center rounded-[6px] border border-[var(--border)]/80 bg-[var(--surface)] text-[var(--accent)]">
              <Icon className="size-3.5" />
            </span>
          )}
          <div className="flex min-w-0 flex-1 flex-col">
            <span className="truncate text-[12px] font-medium leading-tight text-[var(--fg)]">
              {item.name}
            </span>
            <span className="truncate font-mono text-[10px] leading-tight text-[var(--muted)]">
              {subtitle || item.mime_type}
            </span>
          </div>
          {!readOnly && onRemove ? (
            <Tooltip content={`Remove ${item.name}`}>
              <button
                type="button"
                onClick={() => onRemove(item.id)}
                aria-label={`Remove ${item.name}`}
                className="grid size-5 shrink-0 cursor-pointer place-items-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                <X className="size-3" />
              </button>
            </Tooltip>
          ) : null}
        </div>
      )
    }

    // Variant 2: ChatCN Compact File Cards
    if (normalizedVariant === 'chatcn_file_cards') {
      return (
        <div
          key={item.id}
          data-slot="attachment"
          data-attachment-variant="chatcn_file_cards"
          className="group/att relative max-w-[230px]"
        >
          <FileCard
            name={item.name}
            size={showSize && item.size_bytes > 0 ? item.size_bytes : undefined}
            type={item.mime_type}
            detail={item.workspace_path ? 'workspace' : undefined}
            previewUrl={isImage ? item.preview_url : undefined}
            variant="compact"
            className={cn(
              'pr-6',
              itemChromeClass,
            )}
          />
          {!readOnly && onRemove ? (
            <button
              type="button"
              onClick={() => onRemove(item.id)}
              aria-label={`Remove ${item.name}`}
              className="absolute -right-1.5 -top-1.5 grid size-5 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] shadow-xs transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </div>
      )
    }

    // Variant 3: UIStacks Attachment Strip
    if (normalizedVariant === 'uistacks_attachments') {
      const uiKind =
        item.kind === 'image'
          ? 'image'
          : item.kind === 'code' || item.kind === 'workspace_file'
            ? 'code'
            : 'document'
      return (
        <div
          key={item.id}
          data-slot="attachment"
          data-attachment-variant="uistacks_attachments"
          className="inline-flex max-w-[240px] items-center"
        >
          <UiStacksAttachment
            item={{
              id: item.id,
              name: item.name,
              kind: uiKind,
              size: sizeText || undefined,
              meta: item.workspace_path || undefined,
            }}
            compact={!showSize}
            onRemove={!readOnly ? onRemove : undefined}
            className={itemChromeClass}
          />
        </div>
      )
    }

    // Variant 4: Minimal Inline Pills
    if (normalizedVariant === 'minimal_pills') {
      return (
        <div
          key={item.id}
          data-slot="attachment"
          data-attachment-variant="minimal_pills"
          className={cn(
            'group/att inline-flex max-w-[220px] items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] transition-colors hover:border-[var(--border-strong)]',
            itemChromeClass,
          )}
        >
          {isImage ? (
            <button
              type="button"
              onClick={() => setLightbox(item)}
              className="size-4 shrink-0 cursor-pointer overflow-hidden rounded-full border border-[var(--border)]"
              aria-label={`Preview ${item.name}`}
            >
              <img
                src={item.preview_url}
                alt={item.name}
                className="size-full object-cover"
              />
            </button>
          ) : (
            <Icon className="size-3.5 shrink-0 text-[var(--accent)]" />
          )}
          <span className="min-w-0 truncate font-mono text-[11px]">{item.name}</span>
          {sizeText ? (
            <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">{sizeText}</span>
          ) : null}
          {!readOnly && onRemove ? (
            <button
              type="button"
              onClick={() => onRemove(item.id)}
              aria-label={`Remove ${item.name}`}
              className="grid size-4 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <X className="size-2.5" />
            </button>
          ) : null}
        </div>
      )
    }

    // Default Variant 1: Assistant-UI `elements/composer-attachments`
    if (isImage) {
      return (
        <div
          key={item.id}
          data-slot="attachment"
          data-attachment-variant="aui_composer_attachments"
          className={cn(
            'aui-attachment-tile group/att relative size-14 shrink-0 overflow-visible rounded-xl border border-[var(--border)] bg-[var(--surface)] transition-all hover:border-[var(--accent)]/50',
            itemChromeClass,
          )}
        >
          <Tooltip content={`${item.name}${sizeText ? ` · ${sizeText}` : ''} (click to preview)`}>
            <button
              type="button"
              onClick={() => setLightbox(item)}
              aria-label={`Preview ${item.name}`}
              className="relative block size-full cursor-pointer overflow-hidden rounded-[inherit] bg-[var(--card)]"
            >
              <img
                src={item.preview_url}
                alt={item.name}
                className="size-full object-cover transition-transform duration-150 group-hover/att:scale-105"
              />
              <span className="pointer-events-none absolute inset-0 grid place-items-center bg-[var(--bg)]/45 opacity-0 transition-opacity group-hover/att:opacity-100">
                <ZoomIn className="size-4 text-[var(--fg)]" />
              </span>
            </button>
          </Tooltip>
          {!readOnly && onRemove ? (
            <Tooltip content={`Remove ${item.name}`}>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation()
                  onRemove(item.id)
                }}
                aria-label={`Remove ${item.name}`}
                className="absolute -right-1.5 -top-1.5 z-10 grid size-5 cursor-pointer place-items-center rounded-full border border-[var(--border-strong)] bg-[var(--card)] text-[var(--fg)] shadow-sm transition-transform hover:scale-105 hover:border-[var(--accent)] hover:text-[var(--accent)]"
              >
                <X className="size-3" />
              </button>
            </Tooltip>
          ) : null}
        </div>
      )
    }

    return (
      <div
        key={item.id}
        data-slot="attachment"
        data-attachment-variant="aui_composer_attachments"
        className={cn(
          'aui-attachment-tile group/att relative flex h-14 max-w-[228px] shrink-0 items-center gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-2.5 pr-3 text-left transition-colors hover:border-[var(--border-strong)]',
          itemChromeClass,
        )}
      >
        <span className="grid size-9 shrink-0 place-items-center rounded-lg border border-[var(--border)]/70 bg-[var(--card)] text-[var(--accent)]">
          <Icon className="size-4" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="truncate text-[12px] font-medium leading-tight text-[var(--fg)]">
            {item.name}
          </span>
          <span className="truncate font-mono text-[10px] leading-tight text-[var(--muted)]">
            {subtitle}
          </span>
        </div>
        {!readOnly && onRemove ? (
          <Tooltip content={`Remove ${item.name}`}>
            <button
              type="button"
              onClick={() => onRemove(item.id)}
              aria-label={`Remove ${item.name}`}
              className="absolute -right-1.5 -top-1.5 z-10 grid size-5 cursor-pointer place-items-center rounded-full border border-[var(--border-strong)] bg-[var(--card)] text-[var(--fg)] shadow-sm transition-transform hover:scale-105 hover:border-[var(--accent)] hover:text-[var(--accent)]"
            >
              <X className="size-3" />
            </button>
          </Tooltip>
        ) : null}
      </div>
    )
  }

  return (
    <>
      <div
        data-slot="composer-attachments"
        data-attachments-variant={normalizedVariant}
        className={cn(
          'flex w-full flex-wrap items-center gap-2',
          normalizedVariant === 'minimal_pills' && 'gap-1.5',
          className,
        )}
      >
        {items.map(renderTile)}
        {!readOnly && onAdd && items.length < COMPOSER_MAX_ATTACHMENTS ? (
          <Tooltip content="Add files or search workspace folders">
            <button
              type="button"
              onClick={onAdd}
              aria-label="Add attachment"
              className={cn(
                'grid shrink-0 cursor-pointer place-items-center border border-dashed border-[var(--border-strong)] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]',
                normalizedVariant === 'aui_composer_attachments'
                  ? 'size-14 rounded-xl bg-[var(--surface)]/50'
                  : 'h-7 rounded-full px-2.5 text-[11px]',
              )}
            >
              <Plus className="size-4" />
            </button>
          </Tooltip>
        ) : null}
      </div>

      <Dialog open={Boolean(lightbox)} onOpenChange={(o) => !o && setLightbox(null)}>
        <DialogContent className="max-w-3xl">
          <DialogHeader>
            <DialogTitle className="truncate font-mono text-sm">
              {lightbox?.name || 'Attachment preview'}
            </DialogTitle>
            <DialogDescription className="flex items-center justify-between gap-3 font-mono text-[11px]">
              <span>
                {[lightbox?.mime_type, lightbox ? formatAttachmentBytes(lightbox.size_bytes) : '']
                  .filter(Boolean)
                  .join(' · ')}
              </span>
              {lightbox?.preview_url ? (
                <a
                  href={lightbox.preview_url}
                  download={lightbox.name}
                  className="inline-flex items-center gap-1 text-[var(--accent)] hover:underline"
                >
                  <Download className="size-3.5" />
                  <span>Download</span>
                </a>
              ) : null}
            </DialogDescription>
          </DialogHeader>
          {lightbox?.preview_url ? (
            <div className="flex max-h-[70vh] items-center justify-center overflow-auto rounded-lg border border-[var(--border)] bg-[var(--bg)] p-2">
              <img
                src={lightbox.preview_url}
                alt={lightbox.name}
                className="max-h-[66vh] max-w-full rounded object-contain"
              />
            </div>
          ) : null}
        </DialogContent>
      </Dialog>
    </>
  )
}
