import { useEffect, useRef, useState } from 'react'
import {
  ArrowLeft,
  Check,
  Download,
  EyeOff,
  Folder,
  Palette,
  Pin,
  PinOff,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react'
import type { ChatProject, ComponentSlots, PermissionMode, Session } from '@/lib/types'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { cn } from '@/lib/utils'

type ChatHeaderStyle = NonNullable<ComponentSlots['chat_page']['chat_header_style']>
type ChatHeaderBorder = NonNullable<ComponentSlots['chat_page']['chat_header_border']>
type ChatHeaderBg = NonNullable<ComponentSlots['chat_page']['chat_header_bg']>

const HEADER_BORDER_CLASS: Record<ChatHeaderBorder, string> = {
  hairline: 'border-b border-[var(--border)]',
  subtle: 'border-b border-[var(--border)]/45',
  none: 'border-b border-transparent',
}

const PILL_BORDER_CLASS: Record<ChatHeaderBorder, string> = {
  hairline: 'border border-[var(--border)]',
  subtle: 'border border-[var(--border)]/55',
  none: 'border border-transparent',
}

const HEADER_BG_CLASS: Record<ChatHeaderBg, string> = {
  transparent: 'bg-transparent',
  surface_blur: 'bg-[color-mix(in_srgb,var(--bg)_78%,transparent)] backdrop-blur-md',
  surface_solid: 'bg-[var(--surface)]',
}

export function ChatHeader({
  session,
  project,
  hasMessages,
  isTemporary,
  isSubagent,
  permissionMode,
  isRunning,
  chatSlot,
  onRenameSession,
  onTogglePin,
  onExportMarkdown,
  onOpenCustomize,
  onPromoteTemporary,
  onExitTemporary,
  onReturnToParent,
  onApprovePlan,
}: {
  session: Session | null
  project: ChatProject | null
  hasMessages: boolean
  isTemporary: boolean
  isSubagent: boolean
  permissionMode: PermissionMode
  isRunning: boolean
  chatSlot: ComponentSlots['chat_page']
  onRenameSession?: (title: string) => void
  onTogglePin?: () => void
  onExportMarkdown?: () => void
  onOpenCustomize?: () => void
  onPromoteTemporary?: () => void
  onExitTemporary?: () => void
  onReturnToParent?: () => void
  onApprovePlan?: (mode: 'balanced' | 'autonomous') => void
}) {
  const style: ChatHeaderStyle = chatSlot.chat_header_style || 'auto_minimal'
  const border: ChatHeaderBorder = chatSlot.chat_header_border || 'hairline'
  const bg: ChatHeaderBg = chatSlot.chat_header_bg || 'surface_blur'

  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState('')
  const inputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (editing) {
      inputRef.current?.focus()
      inputRef.current?.select()
    }
  }, [editing])

  const isPlanMode = permissionMode === 'plan'
  const hasTransientState = isTemporary || isSubagent || isPlanMode

  if (style === 'hidden' && !hasTransientState) return null
  if (style === 'auto_minimal' && !hasMessages && !hasTransientState) return null

  const title = isTemporary ? 'Temporary Chat' : session?.title || 'New Chat'

  const startEdit = () => {
    if (isTemporary || !session || !onRenameSession) return
    setDraft(session.title || '')
    setEditing(true)
  }

  const commitEdit = () => {
    setEditing(false)
    const clean = draft.trim()
    if (clean && session && clean !== session.title) {
      onRenameSession?.(clean)
    }
  }

  const transientChips = (
    <>
      {isSubagent && onReturnToParent && (
        <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[11px] text-[var(--fg)]">
          <button
            type="button"
            onClick={onReturnToParent}
            className="inline-flex cursor-pointer items-center gap-1 font-medium text-[var(--accent)] hover:underline"
          >
            <ArrowLeft size={11} />
            Parent
          </button>
          <span className="text-[var(--muted)]">·</span>
          <span className="font-mono text-[10.5px] uppercase text-[var(--muted)]">
            {session?.agent_role || 'subagent'}
            {typeof session?.agent_depth === 'number' ? ` d${session.agent_depth}` : ''}
          </span>
        </span>
      )}

      {isTemporary && (
        <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))] px-2.5 py-0.5 text-[11px] text-[var(--fg)]">
          <EyeOff size={11} style={{ color: 'var(--accent)' }} />
          <span className="font-medium">Temporary</span>
          {onPromoteTemporary && (
            <button
              type="button"
              onClick={onPromoteTemporary}
              className="ml-1 cursor-pointer font-mono text-[10.5px] font-medium text-[var(--accent)] hover:underline"
            >
              Keep
            </button>
          )}
          {onExitTemporary && (
            <button
              type="button"
              onClick={onExitTemporary}
              aria-label="Exit temporary chat"
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X size={11} />
            </button>
          )}
        </span>
      )}

      {isPlanMode && (
        <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-0.5 text-[11px] text-[var(--fg)]">
          <ShieldCheck size={11.5} style={{ color: 'var(--accent)' }} />
          <span className="font-medium">Plan Only</span>
          {onApprovePlan && (
            <>
              <button
                type="button"
                disabled={isRunning}
                onClick={() => onApprovePlan('balanced')}
                className="ml-1 cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-40"
              >
                Balanced
              </button>
              <button
                type="button"
                disabled={isRunning}
                onClick={() => onApprovePlan('autonomous')}
                className="cursor-pointer rounded bg-[var(--accent)] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-40"
              >
                Execute
              </button>
            </>
          )}
        </span>
      )}
    </>
  )

  if (style === 'hidden' && hasTransientState) {
    return (
      <div className="z-10 flex shrink-0 items-center justify-center gap-2 px-4 pt-2.5">
        {transientChips}
      </div>
    )
  }

  const innerContent = (
    <>
      <div className="flex min-w-0 items-center gap-2">
        {project && (
          <span className="hidden shrink-0 items-center gap-1 rounded-md border border-[var(--border)]/70 bg-[var(--surface)] px-1.5 py-0.5 text-[11px] text-[var(--muted)] sm:inline-flex">
            <Folder size={10.5} style={{ color: 'var(--accent)' }} />
            <span className="max-w-[110px] truncate">{project.name}</span>
          </span>
        )}

        {editing ? (
          <form
            onSubmit={(e) => {
              e.preventDefault()
              commitEdit()
            }}
            className="flex min-w-0 items-center gap-1"
          >
            <input
              ref={inputRef}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commitEdit}
              onKeyDown={(e) => {
                if (e.key === 'Escape') setEditing(false)
              }}
              className="h-6 w-48 max-w-full rounded border border-[var(--accent)] bg-[var(--card)] px-2 text-[12.5px] font-medium text-[var(--fg)] outline-none sm:w-64"
            />
            <button
              type="submit"
              aria-label="Save chat title"
              className="grid size-6 shrink-0 cursor-pointer place-items-center rounded text-[var(--accent)] hover:bg-[var(--card)]"
            >
              <Check size={12} />
            </button>
          </form>
        ) : (
          <button
            type="button"
            onClick={startEdit}
            title={!isTemporary && onRenameSession ? 'Click to rename chat' : undefined}
            className={cn(
              'min-w-0 truncate rounded px-1 py-0.5 text-left text-[13px] font-medium text-[var(--fg)]/92 transition-colors',
              !isTemporary && onRenameSession && 'cursor-pointer hover:bg-[var(--card)]/70',
            )}
          >
            {title}
          </button>
        )}

        {isRunning && (
          <span
            aria-label="Agent running"
            className="inline-flex shrink-0 items-center gap-1 font-mono text-[10.5px] text-[var(--accent)]"
          >
            <Sparkles size={10.5} className="animate-pulse" />
            <span className="hidden sm:inline">Working</span>
          </span>
        )}
      </div>

      <div className="flex shrink-0 flex-wrap items-center gap-1.5">
        {transientChips}

        {session && !isTemporary && onTogglePin && (
          <ZenkoTooltip label={session.pinned ? 'Unpin chat' : 'Pin chat'} side="bottom">
            <button
              type="button"
              onClick={onTogglePin}
              aria-label={session.pinned ? 'Unpin chat' : 'Pin chat'}
              className={cn(
                'grid size-7 cursor-pointer place-items-center rounded-md transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]',
                session.pinned ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
              )}
            >
              {session.pinned ? <PinOff size={13} /> : <Pin size={13} />}
            </button>
          </ZenkoTooltip>
        )}

        {hasMessages && onExportMarkdown && (
          <ZenkoTooltip label="Export conversation as Markdown" side="bottom">
            <button
              type="button"
              onClick={onExportMarkdown}
              aria-label="Export conversation as Markdown"
              className="grid size-7 cursor-pointer place-items-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <Download size={13} />
            </button>
          </ZenkoTooltip>
        )}

        {onOpenCustomize && (
          <ZenkoTooltip label="Customize Chat UI (⌘.)" side="bottom">
            <button
              type="button"
              onClick={onOpenCustomize}
              aria-label="Customize Chat UI"
              className="grid size-7 cursor-pointer place-items-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
            >
              <Palette size={13} />
            </button>
          </ZenkoTooltip>
        )}
      </div>
    </>
  )

  if (style === 'floating_pill') {
    return (
      <header className="pointer-events-none z-20 flex shrink-0 justify-center px-4 pt-2.5">
        <div
          className={cn(
            'pointer-events-auto flex w-full max-w-[760px] items-center justify-between gap-2 rounded-full px-3.5 py-1.5 shadow-[0_6px_22px_rgba(0,0,0,0.16)]',
            PILL_BORDER_CLASS[border],
            HEADER_BG_CLASS[bg],
          )}
        >
          {innerContent}
        </div>
      </header>
    )
  }

  return (
    <header
      className={cn(
        'z-20 flex h-11 shrink-0 items-center justify-between gap-3 px-4 sm:px-6',
        HEADER_BORDER_CLASS[border],
        HEADER_BG_CLASS[bg],
      )}
    >
      {innerContent}
    </header>
  )
}
