import { memo, type ReactNode } from 'react'
import {
  Brain,
  FileCode2,
  FileText,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  GitBranch,
  Loader2,
  Network,
  Search,
  Upload,
  Wrench,
  type LucideIcon,
} from 'lucide-react'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import type { InlineChipKind } from '@/components/ui/chatcn/inline-chip'
import { formatAttachmentBytes } from '@/components/assistant-ui/elements/composer-attachments'
import { cn } from '@/lib/utils'

export type PromptAttachMenuStyle =
  | 'minimal_icons'
  | 'workbench'
  | 'compact_rail'
  | 'command_sheet'
  | 'floating_cards'

export type WorkspaceAttachKind = 'all' | 'files' | 'dirs'

export interface WorkspaceAttachHit {
  path: string
  name: string
  is_dir: boolean
  size_bytes: number
  ext?: string | null
}

export interface ContextMentionDescriptor {
  id: string
  label: string
  hint: string
  insert: string
  chipKind: InlineChipKind
  icon: LucideIcon
}

export const CONTEXT_MENTION_ITEMS: ReadonlyArray<ContextMentionDescriptor> = [
  {
    id: 'workspace',
    label: '@workspace',
    hint: 'Inspect current repository structure & files',
    insert: '@workspace ',
    chipKind: 'folder',
    icon: FolderOpen,
  },
  {
    id: 'git_diff',
    label: '@git-diff',
    hint: 'Reference uncommitted working tree changes',
    insert: '@git-diff ',
    chipKind: 'file',
    icon: GitBranch,
  },
  {
    id: 'memories',
    label: '@memories',
    hint: 'Recall persisted project memories & decisions',
    insert: '@memories ',
    chipKind: 'symbol',
    icon: Brain,
  },
  {
    id: 'skills',
    label: '@skills',
    hint: 'Match and apply relevant workspace playbooks',
    insert: '@skills ',
    chipKind: 'command',
    icon: Wrench,
  },
  {
    id: 'graph',
    label: '@graph',
    hint: 'Query Knowledge Graph entities & relationships',
    insert: '@graph ',
    chipKind: 'url',
    icon: Network,
  },
]

const WS_KIND_OPTIONS: ReadonlyArray<{ key: WorkspaceAttachKind; label: string }> = [
  { key: 'all', label: 'All' },
  { key: 'files', label: 'Files' },
  { key: 'dirs', label: 'Folders' },
]

const ATTACH_MENU_WIDTH_CLASS: Readonly<Record<PromptAttachMenuStyle, string>> = {
  minimal_icons: 'w-64 p-1.5',
  workbench: 'w-80 p-2',
  compact_rail: 'w-72 p-1.5',
  command_sheet: 'w-80 p-2',
  floating_cards: 'w-80 p-2',
}

export function resolveAttachMenuStyle(raw?: string): PromptAttachMenuStyle {
  if (raw && Object.prototype.hasOwnProperty.call(ATTACH_MENU_WIDTH_CLASS, raw)) {
    return raw as PromptAttachMenuStyle
  }
  return 'workbench'
}

export function resolveAttachMenuWidthClass(style: PromptAttachMenuStyle): string {
  return ATTACH_MENU_WIDTH_CLASS[style] || ATTACH_MENU_WIDTH_CLASS.workbench
}

export interface PromptAttachMenuContentProps {
  menuStyle: PromptAttachMenuStyle
  menuDensity?: 'compact' | 'comfortable'
  showUploads?: boolean
  showWorkspace?: boolean
  showContext?: boolean
  wsQuery: string
  onWsQueryChange: (q: string) => void
  wsKind: WorkspaceAttachKind
  onWsKindChange: (kind: WorkspaceAttachKind) => void
  wsResults: readonly WorkspaceAttachHit[]
  wsLoading: boolean
  stagedPaths: ReadonlySet<string>
  onPickFiles: () => void
  onPickFolder: () => void
  onSelectWorkspaceHit: (hit: WorkspaceAttachHit) => void
  onInsertContextMention: (item: ContextMentionDescriptor) => void
}

function renderHitIcon(hit: WorkspaceAttachHit, accentFolders = true) {
  if (hit.is_dir) {
    return (
      <FolderOpen
        className={cn(
          'size-3.5 shrink-0',
          accentFolders ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
        )}
      />
    )
  }
  if (hit.ext) {
    return <FileCode2 className="size-3.5 shrink-0 text-[var(--muted)]" />
  }
  return <FileText className="size-3.5 shrink-0 text-[var(--muted)]" />
}

function WorkspaceHitsList({
  results,
  loading,
  stagedPaths,
  rowPadCls,
  maxHeightCls = 'max-h-40',
  accentFolders = true,
  onSelect,
}: {
  results: readonly WorkspaceAttachHit[]
  loading: boolean
  stagedPaths: ReadonlySet<string>
  rowPadCls: string
  maxHeightCls?: string
  accentFolders?: boolean
  onSelect: (hit: WorkspaceAttachHit) => void
}) {
  return (
    <div className={cn('space-y-0.5 overflow-y-auto pr-0.5', maxHeightCls)}>
      {loading ? (
        <div className="flex items-center justify-center gap-1.5 py-3 text-[11.5px] text-[var(--muted)]">
          <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
          <span>Scanning workspace…</span>
        </div>
      ) : results.length === 0 ? (
        <div className="py-2.5 text-center text-[11.5px] text-[var(--muted)]">
          No matching files or folders
        </div>
      ) : (
        results.map((hit) => {
          const already = stagedPaths.has(hit.path)
          return (
            <button
              key={hit.path}
              type="button"
              onClick={() => onSelect(hit)}
              className={cn(
                'flex w-full cursor-pointer items-center gap-2 rounded-chatcn-sm px-2 text-left transition-colors hover:bg-chatcn-fill-hover',
                rowPadCls,
                already && 'opacity-55',
              )}
            >
              {renderHitIcon(hit, accentFolders)}
              <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--fg)]">
                {hit.path}
                {hit.is_dir ? '/' : ''}
              </span>
              {!hit.is_dir && hit.size_bytes > 0 ? (
                <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
                  {formatAttachmentBytes(hit.size_bytes)}
                </span>
              ) : null}
            </button>
          )
        })
      )}
    </div>
  )
}

function renderMinimalIconsVariant(props: PromptAttachMenuContentProps): ReactNode {
  const {
    menuDensity = 'compact',
    showUploads = true,
    showWorkspace = true,
    showContext = true,
    wsQuery,
    onWsQueryChange,
    wsResults,
    wsLoading,
    stagedPaths,
    onPickFiles,
    onPickFolder,
    onSelectWorkspaceHit,
    onInsertContextMention,
  } = props
  const rowPadCls = menuDensity === 'comfortable' ? 'py-1.5' : 'py-1'

  return (
    <div data-attach-menu-style="minimal_icons" className="flex flex-col gap-1">
      {showUploads ? (
        <div className="flex flex-col gap-0.5">
          <button
            type="button"
            onClick={onPickFiles}
            className={cn(
              'flex w-full cursor-pointer items-center gap-2.5 rounded-chatcn-sm px-2 text-left text-[12.5px] text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover',
              rowPadCls,
            )}
          >
            <Upload className="size-3.5 shrink-0 text-[var(--accent)]" />
            <span className="flex-1 truncate font-medium">Upload files</span>
            <span className="font-mono text-[10px] text-[var(--muted)]">Ctrl+V</span>
          </button>
          <button
            type="button"
            onClick={onPickFolder}
            className={cn(
              'flex w-full cursor-pointer items-center gap-2.5 rounded-chatcn-sm px-2 text-left text-[12.5px] text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover',
              rowPadCls,
            )}
          >
            <FolderPlus className="size-3.5 shrink-0 text-[var(--muted)]" />
            <span className="flex-1 truncate font-medium">Upload folder</span>
          </button>
        </div>
      ) : null}

      {showWorkspace ? (
        <div className={cn(showUploads && 'border-t border-[var(--border)]/55 pt-1.5')}>
          <div className="relative mb-1">
            <Search className="pointer-events-none absolute left-2 top-1/2 size-3.5 -translate-y-1/2 text-[var(--muted)]" />
            <input
              type="text"
              value={wsQuery}
              onChange={(e) => onWsQueryChange(e.target.value)}
              placeholder="Attach file or folder…"
              aria-label="Search workspace files and folders"
              className="w-full rounded-chatcn-sm bg-[var(--surface)]/75 py-1 pl-7 pr-2 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none ring-1 ring-transparent transition-colors focus:ring-[var(--accent)]/45"
            />
          </div>
          <WorkspaceHitsList
            results={wsResults}
            loading={wsLoading}
            stagedPaths={stagedPaths}
            rowPadCls={rowPadCls}
            maxHeightCls="max-h-36"
            accentFolders={false}
            onSelect={onSelectWorkspaceHit}
          />
        </div>
      ) : null}

      {showContext ? (
        <div
          className={cn(
            'flex items-center justify-between gap-1 px-0.5',
            (showUploads || showWorkspace) && 'border-t border-[var(--border)]/55 pt-1.5',
          )}
        >
          {CONTEXT_MENTION_ITEMS.map((item) => {
            const Icon = item.icon
            return (
              <Tooltip key={item.id} content={`${item.label} — ${item.hint}`}>
                <button
                  type="button"
                  onClick={() => onInsertContextMention(item)}
                  aria-label={item.label}
                  className="inline-flex h-7 flex-1 cursor-pointer items-center justify-center rounded-chatcn-sm text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--accent)]"
                >
                  <Icon className="size-3.5" />
                </button>
              </Tooltip>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

function renderWorkbenchVariant(props: PromptAttachMenuContentProps): ReactNode {
  const {
    menuDensity = 'compact',
    showUploads = true,
    showWorkspace = true,
    showContext = true,
    wsQuery,
    onWsQueryChange,
    wsKind,
    onWsKindChange,
    wsResults,
    wsLoading,
    stagedPaths,
    onPickFiles,
    onPickFolder,
    onSelectWorkspaceHit,
    onInsertContextMention,
  } = props
  const rowPadCls = menuDensity === 'comfortable' ? 'py-1.5' : 'py-1'

  return (
    <div data-attach-menu-style="workbench">
      {showUploads ? (
        <div className={cn('grid grid-cols-2 gap-1.5', (showWorkspace || showContext) && 'pb-2')}>
          <button
            type="button"
            onClick={onPickFiles}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:bg-[var(--card)]"
          >
            <Upload className="size-3.5 text-[var(--accent)]" />
            <span>Upload files</span>
          </button>
          <button
            type="button"
            onClick={onPickFolder}
            className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:bg-[var(--card)]"
          >
            <FolderPlus className="size-3.5 text-[var(--accent)]" />
            <span>Upload folder</span>
          </button>
        </div>
      ) : null}

      {showWorkspace ? (
        <div className={cn(showUploads && 'border-t border-[var(--border)]/70 pt-2', showContext && 'pb-1.5')}>
          <div className="mb-1.5 flex items-center justify-between gap-2 px-0.5">
            <span className="inline-flex items-center gap-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              <FolderSearch className="size-3 text-[var(--accent)]" />
              <span>Search workspace</span>
            </span>
            <div className="flex items-center gap-0.5">
              {WS_KIND_OPTIONS.map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => onWsKindChange(opt.key)}
                  className={cn(
                    'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors',
                    wsKind === opt.key
                      ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>
          <div className="relative mb-1.5">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--muted)]" />
            <input
              type="text"
              value={wsQuery}
              onChange={(e) => onWsQueryChange(e.target.value)}
              placeholder="Filter files or folders…"
              aria-label="Search workspace files and folders"
              className="w-full rounded-chatcn-sm border border-[var(--border)] bg-[var(--bg)] py-1.5 pl-8 pr-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]/60"
            />
          </div>
          <WorkspaceHitsList
            results={wsResults}
            loading={wsLoading}
            stagedPaths={stagedPaths}
            rowPadCls={rowPadCls}
            onSelect={onSelectWorkspaceHit}
          />
        </div>
      ) : null}

      {showContext ? (
        <div className={cn((showUploads || showWorkspace) && 'border-t border-[var(--border)]/70 pt-1.5')}>
          <div className="mb-1 flex items-center justify-between px-0.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
            <span>Context references</span>
            <span>Ctrl+V to paste</span>
          </div>
          <div className="flex flex-wrap gap-1">
            {CONTEXT_MENTION_ITEMS.map((item) => {
              const Icon = item.icon
              return (
                <Tooltip key={item.id} content={item.hint}>
                  <button
                    type="button"
                    onClick={() => onInsertContextMention(item)}
                    className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
                  >
                    <Icon className="size-3 text-[var(--muted)]" />
                    <span>{item.label}</span>
                  </button>
                </Tooltip>
              )
            })}
          </div>
        </div>
      ) : null}
    </div>
  )
}

function renderCompactRailVariant(props: PromptAttachMenuContentProps): ReactNode {
  const {
    showUploads = true,
    showWorkspace = true,
    showContext = true,
    wsQuery,
    onWsQueryChange,
    wsKind,
    onWsKindChange,
    wsResults,
    wsLoading,
    stagedPaths,
    onPickFiles,
    onPickFolder,
    onSelectWorkspaceHit,
    onInsertContextMention,
  } = props

  return (
    <div data-attach-menu-style="compact_rail" className="flex flex-col gap-1.5">
      {showUploads || showWorkspace ? (
        <div className="flex items-center justify-between gap-1">
          {showUploads ? (
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={onPickFiles}
                className="inline-flex cursor-pointer items-center gap-1 rounded-chatcn-sm bg-[var(--surface)] px-2 py-1 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--accent)]"
              >
                <Upload className="size-3 text-[var(--accent)]" />
                <span>Files</span>
              </button>
              <button
                type="button"
                onClick={onPickFolder}
                className="inline-flex cursor-pointer items-center gap-1 rounded-chatcn-sm bg-[var(--surface)] px-2 py-1 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--accent)]"
              >
                <FolderPlus className="size-3 text-[var(--muted)]" />
                <span>Folder</span>
              </button>
            </div>
          ) : null}
          {showWorkspace ? (
            <div className="ml-auto flex items-center gap-0.5 rounded-chatcn-sm bg-[var(--surface)]/70 p-0.5">
              {WS_KIND_OPTIONS.map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => onWsKindChange(opt.key)}
                  className={cn(
                    'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors',
                    wsKind === opt.key
                      ? 'bg-[var(--bg)] text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          ) : null}
        </div>
      ) : null}

      {showWorkspace ? (
        <div className="flex flex-col gap-1">
          <div className="relative">
            <Search className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-[var(--muted)]" />
            <input
              type="text"
              value={wsQuery}
              onChange={(e) => onWsQueryChange(e.target.value)}
              placeholder="Quick filter…"
              aria-label="Search workspace files and folders"
              className="w-full rounded-chatcn-sm border border-[var(--border)]/70 bg-[var(--bg)]/85 py-1 pl-7 pr-2 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]/55"
            />
          </div>
          <WorkspaceHitsList
            results={wsResults}
            loading={wsLoading}
            stagedPaths={stagedPaths}
            rowPadCls="py-0.5"
            maxHeightCls="max-h-36"
            onSelect={onSelectWorkspaceHit}
          />
        </div>
      ) : null}

      {showContext ? (
        <div className="flex flex-wrap items-center gap-1 border-t border-[var(--border)]/55 pt-1.5">
          {CONTEXT_MENTION_ITEMS.map((item) => {
            const Icon = item.icon
            return (
              <Tooltip key={item.id} content={item.hint}>
                <button
                  type="button"
                  onClick={() => onInsertContextMention(item)}
                  className="inline-flex cursor-pointer items-center gap-1 rounded-chatcn-sm bg-[var(--surface)]/80 px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--fg)]"
                >
                  <Icon className="size-3 text-[var(--accent)]/85" />
                  <span>{item.label.slice(1)}</span>
                </button>
              </Tooltip>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

function renderCommandSheetVariant(props: PromptAttachMenuContentProps): ReactNode {
  const {
    menuDensity = 'compact',
    showUploads = true,
    showWorkspace = true,
    showContext = true,
    wsQuery,
    onWsQueryChange,
    wsResults,
    wsLoading,
    stagedPaths,
    onPickFiles,
    onPickFolder,
    onSelectWorkspaceHit,
    onInsertContextMention,
  } = props
  const rowPadCls = menuDensity === 'comfortable' ? 'py-1.5' : 'py-1'
  const q = wsQuery.trim().toLowerCase()
  const filteredMentions = q
    ? CONTEXT_MENTION_ITEMS.filter(
        (m) => m.label.toLowerCase().includes(q) || m.hint.toLowerCase().includes(q),
      )
    : CONTEXT_MENTION_ITEMS

  return (
    <div data-attach-menu-style="command_sheet" className="flex flex-col gap-1.5">
      {showWorkspace || showContext ? (
        <div className="relative border-b border-[var(--border)]/65 pb-1.5">
          <Search className="pointer-events-none absolute left-2 top-2 size-3.5 text-[var(--accent)]" />
          <input
            type="text"
            value={wsQuery}
            onChange={(e) => onWsQueryChange(e.target.value)}
            placeholder="Search files, folders, or @context…"
            aria-label="Search files, folders, or context references"
            className="w-full rounded-chatcn-sm bg-transparent py-1 pl-7 pr-2 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none"
          />
        </div>
      ) : null}

      {showUploads ? (
        <div className="flex flex-col gap-0.5">
          <button
            type="button"
            onClick={onPickFiles}
            className={cn(
              'flex w-full cursor-pointer items-center gap-2 rounded-chatcn-sm px-2 text-left text-[12px] text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover',
              rowPadCls,
            )}
          >
            <Upload className="size-3.5 shrink-0 text-[var(--accent)]" />
            <span className="flex-1 font-medium">Upload files from device</span>
            <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              Ctrl+V
            </span>
          </button>
          <button
            type="button"
            onClick={onPickFolder}
            className={cn(
              'flex w-full cursor-pointer items-center gap-2 rounded-chatcn-sm px-2 text-left text-[12px] text-[var(--fg)] transition-colors hover:bg-chatcn-fill-hover',
              rowPadCls,
            )}
          >
            <FolderPlus className="size-3.5 shrink-0 text-[var(--muted)]" />
            <span className="flex-1 font-medium">Upload local folder</span>
          </button>
        </div>
      ) : null}

      {showWorkspace ? (
        <div className={cn(showUploads && 'border-t border-[var(--border)]/55 pt-1.5')}>
          <WorkspaceHitsList
            results={wsResults}
            loading={wsLoading}
            stagedPaths={stagedPaths}
            rowPadCls={rowPadCls}
            maxHeightCls="max-h-36"
            onSelect={onSelectWorkspaceHit}
          />
        </div>
      ) : null}

      {showContext && filteredMentions.length > 0 ? (
        <div
          className={cn(
            'flex flex-col gap-0.5',
            (showUploads || showWorkspace) && 'border-t border-[var(--border)]/55 pt-1.5',
          )}
        >
          {filteredMentions.map((item) => {
            const Icon = item.icon
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onInsertContextMention(item)}
                className={cn(
                  'flex w-full cursor-pointer items-center gap-2 rounded-chatcn-sm px-2 text-left transition-colors hover:bg-chatcn-fill-hover',
                  rowPadCls,
                )}
              >
                <Icon className="size-3.5 shrink-0 text-[var(--muted)]" />
                <span className="shrink-0 font-mono text-[11.5px] font-medium text-[var(--fg)]">
                  {item.label}
                </span>
                <span className="min-w-0 flex-1 truncate text-[11px] text-[var(--muted)]">
                  {item.hint}
                </span>
              </button>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

function renderFloatingCardsVariant(props: PromptAttachMenuContentProps): ReactNode {
  const {
    menuDensity = 'compact',
    showUploads = true,
    showWorkspace = true,
    showContext = true,
    wsQuery,
    onWsQueryChange,
    wsKind,
    onWsKindChange,
    wsResults,
    wsLoading,
    stagedPaths,
    onPickFiles,
    onPickFolder,
    onSelectWorkspaceHit,
    onInsertContextMention,
  } = props
  const rowPadCls = menuDensity === 'comfortable' ? 'py-1.5' : 'py-1'

  return (
    <div data-attach-menu-style="floating_cards" className="flex flex-col gap-2">
      {showUploads ? (
        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onPickFiles}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)]/75 bg-[var(--surface)]/80 px-2.5 py-2 text-left transition-colors hover:border-[var(--accent)]/55 hover:bg-[var(--card)]"
          >
            <span className="inline-flex size-7 shrink-0 items-center justify-center rounded-md bg-[var(--accent)]/12 text-[var(--accent)]">
              <Upload className="size-3.5" />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[12px] font-medium text-[var(--fg)]">
                Files
              </span>
              <span className="block truncate text-[10px] text-[var(--muted)]">
                Docs, images
              </span>
            </span>
          </button>
          <button
            type="button"
            onClick={onPickFolder}
            className="flex cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)]/75 bg-[var(--surface)]/80 px-2.5 py-2 text-left transition-colors hover:border-[var(--accent)]/55 hover:bg-[var(--card)]"
          >
            <span className="inline-flex size-7 shrink-0 items-center justify-center rounded-md bg-[var(--fg)]/8 text-[var(--fg)]">
              <FolderPlus className="size-3.5" />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[12px] font-medium text-[var(--fg)]">
                Folder
              </span>
              <span className="block truncate text-[10px] text-[var(--muted)]">
                Directory tree
              </span>
            </span>
          </button>
        </div>
      ) : null}

      {showWorkspace ? (
        <div className="rounded-lg border border-[var(--border)]/60 bg-[var(--bg)]/55 p-1.5">
          <div className="mb-1.5 flex items-center gap-1.5">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute left-2 top-1/2 size-3 -translate-y-1/2 text-[var(--muted)]" />
              <input
                type="text"
                value={wsQuery}
                onChange={(e) => onWsQueryChange(e.target.value)}
                placeholder="Filter workspace…"
                aria-label="Search workspace files and folders"
                className="w-full rounded-md bg-[var(--surface)]/85 py-1 pl-7 pr-2 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:ring-1 focus:ring-[var(--accent)]/50"
              />
            </div>
            <div className="flex items-center gap-0.5">
              {WS_KIND_OPTIONS.map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  onClick={() => onWsKindChange(opt.key)}
                  className={cn(
                    'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors',
                    wsKind === opt.key
                      ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>
          <WorkspaceHitsList
            results={wsResults}
            loading={wsLoading}
            stagedPaths={stagedPaths}
            rowPadCls={rowPadCls}
            maxHeightCls="max-h-36"
            onSelect={onSelectWorkspaceHit}
          />
        </div>
      ) : null}

      {showContext ? (
        <div className="flex flex-wrap gap-1">
          {CONTEXT_MENTION_ITEMS.map((item) => {
            const Icon = item.icon
            return (
              <Tooltip key={item.id} content={item.hint}>
                <button
                  type="button"
                  onClick={() => onInsertContextMention(item)}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)]/75 bg-[var(--surface)]/75 px-2 py-1 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
                >
                  <Icon className="size-3 text-[var(--accent)]/85" />
                  <span>{item.label}</span>
                </button>
              </Tooltip>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

const ATTACH_MENU_RENDERERS: Readonly<
  Record<PromptAttachMenuStyle, (props: PromptAttachMenuContentProps) => ReactNode>
> = {
  minimal_icons: renderMinimalIconsVariant,
  workbench: renderWorkbenchVariant,
  compact_rail: renderCompactRailVariant,
  command_sheet: renderCommandSheetVariant,
  floating_cards: renderFloatingCardsVariant,
}

export const PromptAttachMenuContent = memo(function PromptAttachMenuContent(
  props: PromptAttachMenuContentProps,
) {
  const hasAnySection =
    props.showUploads !== false ||
    props.showWorkspace !== false ||
    props.showContext !== false
  if (!hasAnySection) {
    return (
      <div className="px-2 py-3 text-center text-[11.5px] text-[var(--muted)]">
        Enable an attachment section in Appearance Studio
      </div>
    )
  }
  const renderer = ATTACH_MENU_RENDERERS[props.menuStyle] || ATTACH_MENU_RENDERERS.workbench
  return <>{renderer(props)}</>
})
