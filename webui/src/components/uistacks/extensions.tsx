'use client'

import { useState, type ReactNode } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronUp,
  Clock,
  ExternalLink,
  Eye,
  EyeOff,
  FileCode2,
  FileText,
  FolderOpen,
  GitBranch,
  ImageIcon,
  Lock,
  Paperclip,
  Search,
  Send,
  Sparkles,
  ThumbsDown,
  ThumbsUp,
  Wrench,
  X,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { SiteFavicon } from '@/components/ui/SiteFavicon'
import { UISTACKS_EASE, UISTACKS_SPRING, useUiStacksReduce } from './chat-primitives'

const FOCUS_RING =
  'outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg)]'

// ─── 1. Inline Citation (`@uistacks-pro/citation`) ────────────────────────────

export interface UiStacksInlineCitationProps {
  index: number
  title: string
  domain: string
  excerpt?: string
  href?: string
  className?: string
}

export function UiStacksCitation({
  index,
  title,
  domain,
  excerpt,
  href,
  className,
}: UiStacksInlineCitationProps) {
  const [open, setOpen] = useState(false)
  const reduce = useUiStacksReduce()

  return (
    <span data-uistacks="citation" className="relative inline-flex items-baseline">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        aria-label={`Source ${index}: ${title}`}
        className={cn(
          'mx-0.5 inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] leading-none font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]',
          open && 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_12%,var(--surface))] text-[var(--accent)]',
          FOCUS_RING,
          className,
        )}
      >
        <SiteFavicon url={href} domain={domain} size={12} />
        <span className="tabular-nums">{index}</span>
        <span className="max-w-[90px] truncate font-sans text-[10px]">{domain}</span>
      </button>
      <AnimatePresence>
        {open ? (
          <motion.span
            initial={reduce ? { opacity: 0 } : { opacity: 0, y: 4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, y: 3, scale: 0.98 }}
            transition={reduce ? { duration: 0.1 } : UISTACKS_SPRING}
            className="absolute bottom-full left-0 z-30 mb-1.5 block w-64 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] p-2.5 text-left shadow-xl"
          >
            <span className="flex items-start justify-between gap-2">
              <span className="line-clamp-2 text-[11.5px] font-medium text-[var(--fg)]">{title}</span>
              {href ? (
                <a
                  href={href}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="shrink-0 text-[var(--muted)] hover:text-[var(--accent)]"
                  aria-label={`Open ${domain}`}
                >
                  <ExternalLink className="size-3" />
                </a>
              ) : null}
            </span>
            <span className="mt-0.5 block font-mono text-[10px] text-[var(--accent)]">{domain}</span>
            {excerpt ? (
              <span className="mt-1.5 block line-clamp-3 text-[11px] leading-relaxed text-[var(--muted)]">
                {excerpt}
              </span>
            ) : null}
          </motion.span>
        ) : null}
      </AnimatePresence>
    </span>
  )
}

// ─── 2. Feedback Bar (`@uistacks-pro/feedback`) ───────────────────────────────

export function UiStacksFeedback({
  onRate,
  className,
}: {
  onRate?: (vote: 'up' | 'down' | null) => void
  className?: string
}) {
  const [vote, setVote] = useState<'up' | 'down' | null>(null)
  const reduce = useUiStacksReduce()

  const toggle = (next: 'up' | 'down') => {
    const resolved = vote === next ? null : next
    setVote(resolved)
    onRate?.(resolved)
  }

  return (
    <div
      data-uistacks="feedback"
      className={cn(
        'inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-1.5 py-0.5',
        className,
      )}
    >
      <motion.button
        type="button"
        whileTap={reduce ? undefined : { scale: 0.9 }}
        onClick={() => toggle('up')}
        aria-pressed={vote === 'up'}
        aria-label="Helpful response"
        className={cn(
          'grid size-6 cursor-pointer place-items-center rounded-full transition-colors',
          vote === 'up'
            ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
            : 'text-[var(--muted)] hover:text-[var(--fg)]',
          FOCUS_RING,
        )}
      >
        <ThumbsUp className="size-3" />
      </motion.button>
      <motion.button
        type="button"
        whileTap={reduce ? undefined : { scale: 0.9 }}
        onClick={() => toggle('down')}
        aria-pressed={vote === 'down'}
        aria-label="Needs improvement"
        className={cn(
          'grid size-6 cursor-pointer place-items-center rounded-full transition-colors',
          vote === 'down'
            ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
            : 'text-[var(--muted)] hover:text-[var(--fg)]',
          FOCUS_RING,
        )}
      >
        <ThumbsDown className="size-3" />
      </motion.button>
      <AnimatePresence mode="wait">
        {vote ? (
          <motion.span
            key={vote}
            initial={{ opacity: 0, width: 0 }}
            animate={{ opacity: 1, width: 'auto' }}
            exit={{ opacity: 0, width: 0 }}
            transition={{ duration: reduce ? 0 : 0.16, ease: UISTACKS_EASE }}
            className="overflow-hidden pr-1.5 font-mono text-[10px] whitespace-nowrap text-[var(--muted)]"
          >
            {vote === 'up' ? 'Marked helpful' : 'Flagged'}
          </motion.span>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

// ─── 3. Chat Feedback Form (`@uistacks-pro/chat-feedback-form`) ──────────────

const DEFAULT_FEEDBACK_REASONS = [
  'Inaccurate code',
  'Missed context',
  'Too verbose',
  'Wrong tool call',
] as const

export function UiStacksChatFeedbackForm({
  reasons = DEFAULT_FEEDBACK_REASONS,
  onSubmit,
  onDismiss,
  className,
}: {
  reasons?: readonly string[]
  onSubmit?: (payload: { reasons: string[]; note: string }) => void
  onDismiss?: () => void
  className?: string
}) {
  const [selected, setSelected] = useState<string[]>([])
  const [note, setNote] = useState('')
  const [submitted, setSubmitted] = useState(false)

  const toggleReason = (r: string) =>
    setSelected((prev) => (prev.includes(r) ? prev.filter((x) => x !== r) : [...prev, r]))

  if (submitted) {
    return (
      <div
        data-uistacks="chat-feedback-form"
        className={cn(
          'flex items-center justify-between gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-[12px] text-[var(--fg)]',
          className,
        )}
      >
        <span className="inline-flex items-center gap-1.5">
          <Check className="size-3.5 text-[var(--accent)]" />
          Feedback recorded for this turn.
        </span>
        <button
          type="button"
          onClick={() => {
            setSubmitted(false)
            setSelected([])
            setNote('')
          }}
          className="cursor-pointer font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
        >
          Reset
        </button>
      </div>
    )
  }

  return (
    <div
      data-uistacks="chat-feedback-form"
      className={cn(
        'flex flex-col gap-2.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/90 p-3',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-[12px] font-medium text-[var(--fg)]">What could be improved?</span>
        {onDismiss ? (
          <button
            type="button"
            onClick={onDismiss}
            aria-label="Close feedback form"
            className="cursor-pointer rounded p-0.5 text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <X className="size-3.5" />
          </button>
        ) : null}
      </div>
      <div className="flex flex-wrap gap-1.5">
        {reasons.map((reason) => {
          const active = selected.includes(reason)
          return (
            <button
              key={reason}
              type="button"
              onClick={() => toggleReason(reason)}
              className={cn(
                'cursor-pointer rounded-full border px-2.5 py-0.5 text-[11px] transition-colors',
                active
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                FOCUS_RING,
              )}
            >
              {reason}
            </button>
          )
        })}
      </div>
      <textarea
        rows={2}
        value={note}
        onChange={(e) => setNote(e.target.value)}
        placeholder="Optional note on expected behavior…"
        className="w-full resize-none rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)]/60 focus:outline-none"
      />
      <div className="flex justify-end gap-2">
        <button
          type="button"
          onClick={() => {
            onSubmit?.({ reasons: selected, note: note.trim() })
            setSubmitted(true)
          }}
          disabled={selected.length === 0 && !note.trim()}
          className={cn(
            'cursor-pointer rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 py-1 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity disabled:cursor-not-allowed disabled:opacity-45',
            FOCUS_RING,
          )}
        >
          Send feedback
        </button>
      </div>
    </div>
  )
}

// ─── 4. Attachment Card (`@uistacks-pro/attachment`) ─────────────────────────

export interface UiStacksAttachmentItem {
  id: string
  name: string
  kind: 'code' | 'document' | 'image' | 'diff'
  size?: string
  meta?: string
}

const ATTACHMENT_ICON = {
  code: FileCode2,
  document: FileText,
  image: ImageIcon,
  diff: GitBranch,
} as const

export function UiStacksAttachment({
  item,
  compact = false,
  onRemove,
  className,
}: {
  item: UiStacksAttachmentItem
  compact?: boolean
  onRemove?: (id: string) => void
  className?: string
}) {
  const Icon = ATTACHMENT_ICON[item.kind] || FileText
  return (
    <div
      data-uistacks="attachment"
      className={cn(
        'group inline-flex max-w-full items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] transition-colors hover:border-[var(--border-strong)]',
        compact ? 'px-2 py-1' : 'px-2.5 py-2',
        className,
      )}
    >
      <span className="grid size-6 shrink-0 place-items-center rounded-md bg-[var(--card)] text-[var(--accent)]">
        <Icon className="size-3.5" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-[12px] font-medium text-[var(--fg)]">{item.name}</div>
        {!compact && (item.size || item.meta) ? (
          <div className="truncate font-mono text-[10px] text-[var(--muted)]">
            {[item.size, item.meta].filter(Boolean).join(' · ')}
          </div>
        ) : null}
      </div>
      {onRemove ? (
        <button
          type="button"
          onClick={() => onRemove(item.id)}
          aria-label={`Remove ${item.name}`}
          className="grid size-5 shrink-0 cursor-pointer place-items-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <X className="size-3" />
        </button>
      ) : null}
    </div>
  )
}

// ─── 5. Prompt Attachments Strip (`@uistacks-pro/prompt-attachments`) ────────

export function UiStacksPromptAttachments({
  items,
  onRemove,
  onAdd,
  styleVariant = 'strip',
  className,
}: {
  items: readonly UiStacksAttachmentItem[]
  onRemove?: (id: string) => void
  onAdd?: () => void
  styleVariant?: 'strip' | 'compact'
  className?: string
}) {
  return (
    <div
      data-uistacks="prompt-attachments"
      data-attachments-style={styleVariant}
      className={cn(
        'flex flex-wrap items-center',
        styleVariant === 'compact' ? 'gap-1' : 'gap-1.5',
      )}
    >
      {items.map((item) => (
        <UiStacksAttachment
          key={item.id}
          item={item}
          compact
          onRemove={onRemove}
          className={cn(
            styleVariant === 'compact' && 'rounded-full px-2 py-0.5 text-[10.5px]',
            className,
          )}
        />
      ))}
      {onAdd ? (
        <button
          type="button"
          onClick={onAdd}
          className={cn(
            'inline-flex cursor-pointer items-center gap-1 border border-dashed border-[var(--border-strong)] text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]',
            styleVariant === 'compact'
              ? 'rounded-full px-2 py-0.5 text-[10.5px]'
              : 'rounded-[var(--radius-sm)] px-2 py-1',
            FOCUS_RING,
          )}
        >
          <Paperclip className="size-3" />
          <span>Attach</span>
        </button>
      ) : null}
    </div>
  )
}

// ─── 6. Review Stack (`@uistacks-pro/review-stack`) ──────────────────────────

export interface UiStacksReviewCard {
  id: string
  title: string
  path: string
  summary: string
  additions?: number
  deletions?: number
}

export function UiStacksReviewStack({
  items,
  variant = 'stacked',
  onDecision,
  className,
}: {
  items: readonly UiStacksReviewCard[]
  variant?: 'stacked' | 'compact_list'
  onDecision?: (id: string, decision: 'accept' | 'reject') => void
  className?: string
}) {
  const [index, setIndex] = useState(0)
  const [decisions, setDecisions] = useState<Record<string, 'accept' | 'reject'>>({})
  const safeIdx = Math.min(index, Math.max(0, items.length - 1))
  const current = items[safeIdx]

  const act = (id: string, decision: 'accept' | 'reject') => {
    setDecisions((prev) => ({ ...prev, [id]: decision }))
    onDecision?.(id, decision)
    if (safeIdx < items.length - 1) setIndex((i) => i + 1)
  }

  if (variant === 'compact_list') {
    return (
      <div
        data-uistacks="review-stack"
        className={cn(
          'flex flex-col divide-y divide-[var(--border)]/70 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
          className,
        )}
      >
        {items.map((item) => {
          const state = decisions[item.id]
          return (
            <div key={item.id} className="flex items-center justify-between gap-3 px-3 py-2">
              <div className="min-w-0">
                <div className="truncate text-[12px] font-medium text-[var(--fg)]">{item.title}</div>
                <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">{item.path}</div>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {state ? (
                  <span className="font-mono text-[10.5px] uppercase text-[var(--accent)]">
                    {state}ed
                  </span>
                ) : (
                  <>
                    <button
                      type="button"
                      onClick={() => act(item.id, 'reject')}
                      className="cursor-pointer rounded border border-[var(--border)] px-2 py-0.5 text-[11px] text-[var(--muted)] hover:text-[var(--fg)]"
                    >
                      Skip
                    </button>
                    <button
                      type="button"
                      onClick={() => act(item.id, 'accept')}
                      className="cursor-pointer rounded bg-[var(--accent)] px-2 py-0.5 text-[11px] font-medium text-[var(--primary-fg)]"
                    >
                      Accept
                    </button>
                  </>
                )}
              </div>
            </div>
          )
        })}
      </div>
    )
  }

  if (!current) return null

  return (
    <div data-uistacks="review-stack" className="relative pt-2">
      {items.length > 1 ? (
        <div
          aria-hidden="true"
          className="mx-3 h-2 rounded-t-[var(--radius)] border border-b-0 border-[var(--border)]/60 bg-[var(--card)]/55"
        />
      ) : null}
      <div
        className={cn(
          'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5 shadow-sm',
          className,
        )}
      >
        <div className="flex items-center justify-between gap-2">
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            Review {safeIdx + 1} / {items.length}
          </span>
          <div className="flex items-center gap-1.5 font-mono text-[10.5px]">
            {typeof current.additions === 'number' ? (
              <span className="text-[var(--accent)]">+{current.additions}</span>
            ) : null}
            {typeof current.deletions === 'number' ? (
              <span className="text-[var(--muted)]">−{current.deletions}</span>
            ) : null}
          </div>
        </div>
        <div className="mt-1.5 text-[13px] font-medium text-[var(--fg)]">{current.title}</div>
        <div className="mt-0.5 font-mono text-[11px] text-[var(--muted)]">{current.path}</div>
        <p className="mt-2 text-[12px] leading-relaxed text-[var(--fg)]/85">{current.summary}</p>
        <div className="mt-3 flex items-center justify-between gap-2 border-t border-[var(--border)]/70 pt-2.5">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setIndex((i) => Math.max(0, i - 1))}
              disabled={safeIdx === 0}
              className="grid size-6 cursor-pointer place-items-center rounded border border-[var(--border)] text-[var(--muted)] disabled:opacity-40"
              aria-label="Previous review item"
            >
              <ChevronUp className="size-3" />
            </button>
            <button
              type="button"
              onClick={() => setIndex((i) => Math.min(items.length - 1, i + 1))}
              disabled={safeIdx >= items.length - 1}
              className="grid size-6 cursor-pointer place-items-center rounded border border-[var(--border)] text-[var(--muted)] disabled:opacity-40"
              aria-label="Next review item"
            >
              <ChevronDown className="size-3" />
            </button>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => act(current.id, 'reject')}
              className="cursor-pointer rounded-[var(--radius-sm)] border border-[var(--border)] px-2.5 py-1 text-[11.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              Skip
            </button>
            <button
              type="button"
              onClick={() => act(current.id, 'accept')}
              className="cursor-pointer rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 py-1 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              {decisions[current.id] === 'accept' ? 'Accepted ✓' : 'Accept change'}
            </button>
          </div>
        </div>
      </div>
    </div>
  )
}

// ─── 7. Docked Prompt Composer (`@uistacks-pro/prompt-composer-docked`) ──────

export function UiStacksPromptComposerDocked({
  value,
  onChange,
  onSubmit,
  placeholder = 'Message Zenko…',
  toolbarLeft,
  toolbarRight,
  className,
}: {
  value: string
  onChange: (next: string) => void
  onSubmit?: () => void
  placeholder?: string
  toolbarLeft?: ReactNode
  toolbarRight?: ReactNode
  className?: string
}) {
  return (
    <div
      data-uistacks="prompt-composer-docked"
      className={cn(
        'w-full border-t border-[var(--border)] bg-[var(--surface)]/92 px-3.5 py-2.5 backdrop-blur-md',
        className,
      )}
    >
      <textarea
        rows={2}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        className="w-full resize-none bg-transparent text-[14px] leading-relaxed text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:outline-none"
      />
      <div className="mt-2 flex items-center justify-between gap-2 border-t border-[var(--border)]/60 pt-2">
        <div className="flex min-w-0 items-center gap-1.5">{toolbarLeft}</div>
        <div className="flex shrink-0 items-center gap-1.5">
          {toolbarRight}
          <button
            type="button"
            onClick={onSubmit}
            className={cn(
              'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90',
              FOCUS_RING,
            )}
          >
            <Send className="size-3" />
            <span>Send</span>
          </button>
        </div>
      </div>
    </div>
  )
}

// ─── 8. Mention Prompt Bar (`@uistacks-pro/mention-prompt`) ──────────────────

const DEFAULT_MENTION_SCOPES = [
  { id: 'workspace', token: '@workspace', label: 'Workspace', icon: FolderOpen },
  { id: 'git-diff', token: '@git-diff', label: 'Git Diff', icon: GitBranch },
  { id: 'memories', token: '@memories', label: 'Memories', icon: Sparkles },
  { id: 'skills', token: '@skills', label: 'Skills', icon: Wrench },
] as const

export function UiStacksMentionPrompt({
  onInsertMention,
  activeMentions = ['@workspace'],
  styleVariant = 'pills',
  className,
}: {
  onInsertMention?: (token: string) => void
  activeMentions?: readonly string[]
  styleVariant?: 'pills' | 'inline_menu'
  className?: string
}) {
  const [selected, setSelected] = useState<string[]>([...activeMentions])

  const toggle = (token: string) => {
    setSelected((prev) =>
      prev.includes(token) ? prev.filter((x) => x !== token) : [...prev, token],
    )
    onInsertMention?.(token)
  }

  return (
    <div
      data-uistacks="mention-prompt"
      data-mention-style={styleVariant}
      className={cn(
        styleVariant === 'inline_menu'
          ? 'flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 px-2.5 py-1.5'
          : 'flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-2.5',
        className,
      )}
    >
      <div className="flex flex-wrap items-center gap-1.5">
        {DEFAULT_MENTION_SCOPES.map((scope) => {
          const Icon = scope.icon
          const active = selected.includes(scope.token)
          return (
            <button
              key={scope.id}
              type="button"
              onClick={() => toggle(scope.token)}
              className={cn(
                'inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[11px] transition-colors',
                active
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--card)]/65 text-[var(--muted)] hover:text-[var(--fg)]',
                FOCUS_RING,
              )}
            >
              <Icon className="size-3" />
              <span>{scope.token}</span>
            </button>
          )
        })}
      </div>
      <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--muted)]">
        <span className="truncate font-mono">
          {selected.length > 0 ? `${selected.join(' ')} Audit auth middleware` : 'Type @ to attach workspace scopes'}
        </span>
        <span className="shrink-0 font-mono text-[10px] tabular-nums">
          {selected.length} scoped
        </span>
      </div>
    </div>
  )
}

// ─── 9. Redacted Text (`@uistacks-pro/redacted-text`) ────────────────────────

export function UiStacksRedactedText({
  value,
  label = 'Sensitive token',
  defaultRevealed = false,
  mode = 'blur',
  className,
}: {
  value: string
  label?: string
  defaultRevealed?: boolean
  mode?: 'blur' | 'blocks' | 'pill'
  className?: string
}) {
  const [revealed, setRevealed] = useState(defaultRevealed)

  return (
    <span
      data-uistacks="redacted-text"
      className={cn(
        'inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 align-baseline font-mono text-[12px]',
        className,
      )}
    >
      <Lock className="size-3 shrink-0 text-[var(--accent)]" />
      <span
        className={cn(
          'transition-all duration-150',
          !revealed && mode === 'blur' && 'select-none blur-[4px]',
        )}
      >
        {revealed
          ? value
          : mode === 'blocks'
            ? '••••••••••••'
            : mode === 'pill'
              ? `[REDACTED · ${label}]`
              : value}
      </span>
      <button
        type="button"
        onClick={() => setRevealed((v) => !v)}
        aria-label={revealed ? `Hide ${label}` : `Reveal ${label}`}
        className="ml-0.5 inline-flex cursor-pointer items-center gap-1 rounded px-1 py-0.5 text-[10px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
      >
        {revealed ? <EyeOff className="size-3" /> : <Eye className="size-3" />}
        <span>{revealed ? 'Hide' : 'Reveal'}</span>
      </button>
    </span>
  )
}

// ─── 10. In-Chat Search (`@uistacks-pro/chat-search`) ────────────────────────

export function UiStacksChatSearch({
  query: controlledQuery,
  onQueryChange,
  totalMatches = 4,
  onClose,
  variant = 'floating',
  className,
}: {
  query?: string
  onQueryChange?: (q: string) => void
  totalMatches?: number
  onClose?: () => void
  variant?: 'floating' | 'inline_bar'
  className?: string
}) {
  const [localQuery, setLocalQuery] = useState(controlledQuery ?? 'verifyToken')
  const [currentIdx, setCurrentIdx] = useState(1)
  const query = controlledQuery !== undefined ? controlledQuery : localQuery
  const setQuery = (next: string) => {
    setLocalQuery(next)
    setCurrentIdx(1)
    onQueryChange?.(next)
  }

  const hits = query.trim() ? totalMatches : 0

  return (
    <div
      data-uistacks="chat-search"
      className={cn(
        'flex items-center gap-2 border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5',
        variant === 'floating' ? 'rounded-full shadow-md' : 'rounded-[var(--radius)]',
        className,
      )}
    >
      <Search className="size-3.5 shrink-0 text-[var(--muted)]" />
      <input
        type="text"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Find in conversation…"
        aria-label="Search conversation"
        className="min-w-0 flex-1 bg-transparent text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:outline-none"
      />
      <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
        {hits > 0 ? `${currentIdx} / ${hits}` : '0 hits'}
      </span>
      <div className="flex shrink-0 items-center gap-0.5">
        <button
          type="button"
          disabled={hits === 0}
          onClick={() => setCurrentIdx((i) => (i <= 1 ? hits : i - 1))}
          aria-label="Previous match"
          className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35"
        >
          <ArrowUp className="size-3" />
        </button>
        <button
          type="button"
          disabled={hits === 0}
          onClick={() => setCurrentIdx((i) => (i >= hits ? 1 : i + 1))}
          aria-label="Next match"
          className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35"
        >
          <ArrowDown className="size-3" />
        </button>
        {onClose ? (
          <button
            type="button"
            onClick={onClose}
            aria-label="Close search"
            className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <X className="size-3" />
          </button>
        ) : null}
      </div>
    </div>
  )
}

export { Clock as _UiStacksClockMarker }
