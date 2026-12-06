import { memo, useCallback, useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import {
  AlertTriangle,
  ArrowRight,
  Bell,
  BookOpen,
  Brain,
  Check,
  ChevronDown,
  Clock,
  Copy,
  Eye,
  Gauge,
  Info,
  MessageSquare,
  Quote,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Undo2,
  X,
} from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { cn } from '@/lib/utils'
import { formatCompactTokens } from '@/lib/api'
import type { ContextBreakdown } from '@/lib/types'
import { SPRING_PRESS } from '@/lib/ease'

/* ============================================================================
 * 1. ChatCnMemoryChip (`memory-chip.json`) — Self-improvement / Memory & Skills
 * ========================================================================== */

export interface ChatCnMemoryEntry {
  id: string
  label: string
  kind: 'skill' | 'vault' | 'memory' | 'learning' | string
  detail?: string
}

const MEMORY_KIND_LABEL: Record<string, string> = {
  skill: 'SKILL',
  vault: 'VAULT',
  memory: 'MEMORY',
  learning: 'SELF-IMPROVE',
  brain: 'WIKI',
  okf: 'OKF',
}

export const ChatCnMemoryChip = memo(function ChatCnMemoryChip({
  entries,
  title,
  onInspect,
  onUndo,
  compact = false,
  className,
}: {
  entries: readonly ChatCnMemoryEntry[]
  title?: string
  onInspect?: (entry: ChatCnMemoryEntry) => void
  onUndo?: (entry: ChatCnMemoryEntry) => void
  compact?: boolean
  className?: string
}) {
  const [expanded, setExpanded] = useState(false)
  const [revertedIds, setRevertedIds] = useState<Record<string, boolean>>({})

  if (entries.length === 0) return null

  const activeEntries = entries.filter((e) => !revertedIds[e.id])
  if (activeEntries.length === 0) return null

  const primary = activeEntries[0]
  const extraCount = activeEntries.length - 1
  const headline =
    title ||
    (activeEntries.length === 1
      ? `${MEMORY_KIND_LABEL[primary.kind] || 'MEMORY'}: ${primary.label}`
      : `Memory & Skills (${activeEntries.length})`)

  return (
    <div
      data-slot="chatcn-memory-chip"
      className={cn('inline-flex max-w-full flex-col gap-1.5', className)}
    >
      <div className="inline-flex max-w-full flex-wrap items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)]/90 px-2.5 py-0.5 text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/45">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          aria-expanded={expanded}
          className="inline-flex min-w-0 cursor-pointer items-center gap-1.5 text-left"
        >
          <span
            aria-hidden="true"
            className="inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full"
            style={{
              backgroundColor: 'color-mix(in srgb, var(--accent) 14%, var(--card))',
              color: 'var(--accent)',
            }}
          >
            {primary.kind === 'skill' ? <Sparkles size={10} /> : <Brain size={10} />}
          </span>
          <span className="truncate font-mono text-[10.5px] font-medium text-[var(--fg)]">
            {headline}
          </span>
          {extraCount > 0 && !title && (
            <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
              +{extraCount}
            </span>
          )}
          <ChevronDown
            size={11}
            className={cn(
              'shrink-0 text-[var(--muted)] transition-transform duration-150',
              expanded && 'rotate-180',
            )}
          />
        </button>

        {!compact && (
          <div className="ml-0.5 flex items-center gap-1 border-l border-[var(--border)] pl-1.5">
            <button
              type="button"
              onClick={() => {
                if (onInspect) onInspect(primary)
                else setExpanded((v) => !v)
              }}
              className="inline-flex cursor-pointer items-center gap-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--accent)]"
            >
              <Eye size={10} />
              <span>View</span>
            </button>
            {onUndo && (
              <button
                type="button"
                onClick={() => {
                  setRevertedIds((prev) => ({ ...prev, [primary.id]: true }))
                  onUndo(primary)
                }}
                className="inline-flex cursor-pointer items-center gap-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
              >
                <Undo2 size={10} />
                <span>Undo</span>
              </button>
            )}
          </div>
        )}
      </div>

      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            initial={{ opacity: 0, y: -3 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -3 }}
            transition={{ duration: 0.14 }}
            className="w-full max-w-[440px] rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-2 text-[11.5px] shadow-[0_10px_28px_rgba(0,0,0,0.28)]"
          >
            <div className="mb-1.5 flex items-center justify-between px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              <span className="inline-flex items-center gap-1.5">
                <BookOpen size={11} style={{ color: 'var(--accent)' }} />
                <span>Loaded Self-Improvement & Memory</span>
              </span>
              <span>{activeEntries.length} active</span>
            </div>
            <div className="flex flex-col gap-1">
              {activeEntries.map((item) => (
                <div
                  key={item.id}
                  className="flex items-start justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)]/65 bg-[var(--card)]/55 px-2 py-1.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span
                        className="rounded px-1 py-px font-mono text-[9.5px] font-semibold uppercase"
                        style={{
                          backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                          color: 'var(--accent)',
                        }}
                      >
                        {MEMORY_KIND_LABEL[item.kind] || item.kind}
                      </span>
                      <span className="truncate font-mono text-[11px] font-medium text-[var(--fg)]">
                        {item.label}
                      </span>
                    </div>
                    {item.detail && (
                      <p className="mt-0.5 line-clamp-2 text-[11px] text-[var(--muted)]">
                        {item.detail}
                      </p>
                    )}
                  </div>
                  {onUndo && (
                    <button
                      type="button"
                      onClick={() => {
                        setRevertedIds((prev) => ({ ...prev, [item.id]: true }))
                        onUndo(item)
                      }}
                      title="Revert item"
                      className="shrink-0 cursor-pointer rounded p-1 text-[var(--muted)] transition-colors hover:bg-[var(--bg)] hover:text-[var(--fg)]"
                    >
                      <Undo2 size={11} />
                    </button>
                  )}
                </div>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
})

/* ============================================================================
 * 2. ChatCnRateLimitBanner (`rate-limit-banner.json`)
 * ========================================================================== */

export const ChatCnRateLimitBanner = memo(function ChatCnRateLimitBanner({
  title = 'Provider rate limit reached',
  detail,
  retryAfterSeconds = 30,
  usagePercent,
  variant = 'chatcn_banners',
  onRetry,
  onSwitchModel,
  onDismiss,
  className,
}: {
  title?: string
  detail?: string
  retryAfterSeconds?: number
  usagePercent?: number
  variant?: 'chatcn_banners' | 'compact_strip' | 'minimal_inline'
  onRetry?: () => void
  onSwitchModel?: () => void
  onDismiss?: () => void
  className?: string
}) {
  const [remaining, setRemaining] = useState(Math.max(0, Math.round(retryAfterSeconds)))

  useEffect(() => {
    setRemaining(Math.max(0, Math.round(retryAfterSeconds)))
  }, [retryAfterSeconds])

  useEffect(() => {
    if (remaining <= 0) return
    const timer = window.setInterval(() => {
      setRemaining((s) => (s > 0 ? s - 1 : 0))
    }, 1000)
    return () => window.clearInterval(timer)
  }, [remaining])

  if (variant === 'minimal_inline') {
    return (
      <div
        data-slot="chatcn-rate-limit-banner"
        role="status"
        className={cn(
          'flex flex-wrap items-center gap-2 py-1 text-[12px] text-[var(--muted)]',
          className,
        )}
      >
        <Clock size={13} style={{ color: 'var(--accent)' }} />
        <span className="font-medium text-[var(--fg)]">{title}</span>
        {remaining > 0 && <span className="font-mono text-[11px]">Retry in {remaining}s</span>}
        {onRetry && (
          <button
            type="button"
            onClick={onRetry}
            className="cursor-pointer font-mono text-[11px] font-medium text-[var(--accent)] hover:underline"
          >
            Retry now
          </button>
        )}
      </div>
    )
  }

  if (variant === 'compact_strip') {
    return (
      <div
        data-slot="chatcn-rate-limit-banner"
        role="status"
        className={cn(
          'flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--accent)]/35 bg-[var(--surface)] px-3 py-1.5 text-[12px]',
          className,
        )}
      >
        <div className="flex min-w-0 items-center gap-2">
          <Gauge size={13.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
          <span className="truncate font-medium text-[var(--fg)]">{title}</span>
          {remaining > 0 && (
            <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
              {remaining}s
            </span>
          )}
        </div>
        <div className="flex items-center gap-1.5">
          {onSwitchModel && (
            <button
              type="button"
              onClick={onSwitchModel}
              className="cursor-pointer rounded px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              Switch model
            </button>
          )}
          {onRetry && (
            <button
              type="button"
              onClick={onRetry}
              className="cursor-pointer rounded bg-[var(--accent)] px-2 py-0.5 font-mono text-[10.5px] font-medium text-[var(--primary-fg)]"
            >
              Retry
            </button>
          )}
          {onDismiss && (
            <button
              type="button"
              aria-label="Dismiss rate limit banner"
              onClick={onDismiss}
              className="cursor-pointer p-0.5 text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X size={12} />
            </button>
          )}
        </div>
      </div>
    )
  }

  const pct =
    usagePercent !== undefined
      ? Math.min(100, Math.max(0, usagePercent))
      : retryAfterSeconds > 0
        ? Math.min(100, Math.round(((retryAfterSeconds - remaining) / retryAfterSeconds) * 100))
        : 100

  return (
    <div
      data-slot="chatcn-rate-limit-banner"
      role="status"
      className={cn(
        'flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--accent)]/40 bg-[var(--surface)] p-3 shadow-[0_8px_24px_rgba(0,0,0,0.2)]',
        className,
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-2.5">
          <div
            className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-[var(--accent)]/35"
            style={{
              backgroundColor: 'color-mix(in srgb, var(--accent) 12%, var(--card))',
              color: 'var(--accent)',
            }}
          >
            <Clock size={14} />
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] tabular-nums text-[var(--accent)]">
                {remaining > 0 ? `Resets in ${remaining}s` : 'Ready to retry'}
              </span>
            </div>
            {detail && (
              <p className="mt-0.5 text-[11.5px] leading-relaxed text-[var(--muted)]">{detail}</p>
            )}
          </div>
        </div>
        {onDismiss && (
          <button
            type="button"
            aria-label="Dismiss rate limit banner"
            onClick={onDismiss}
            className="shrink-0 cursor-pointer rounded-md p-1 text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <X size={13} />
          </button>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="h-1.5 min-w-[140px] flex-1 overflow-hidden rounded-full bg-[var(--card)]">
          <div
            className="h-full rounded-full transition-[width] duration-500"
            style={{ width: `${pct}%`, backgroundColor: 'var(--accent)' }}
          />
        </div>
        <div className="flex items-center gap-1.5">
          {onSwitchModel && (
            <button
              type="button"
              onClick={onSwitchModel}
              className="inline-flex cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50"
            >
              <span>Switch model</span>
              <ArrowRight size={11} />
            </button>
          )}
          {onRetry && (
            <button
              type="button"
              onClick={onRetry}
              className="inline-flex cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--accent)] px-2.5 py-1 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              <RefreshCw size={11} />
              <span>Retry</span>
            </button>
          )}
        </div>
      </div>
    </div>
  )
})

/* ============================================================================
 * 3. ChatCnSafetyNotice (`safety-notice.json`)
 * ========================================================================== */

export const ChatCnSafetyNotice = memo(function ChatCnSafetyNotice({
  title = 'Safety & policy guardrail active',
  description,
  category = 'Policy Guard',
  variant = 'chatcn_banners',
  actionLabel,
  onAction,
  onDismiss,
  className,
}: {
  title?: string
  description: string
  category?: string
  variant?: 'chatcn_banners' | 'compact_strip' | 'minimal_inline'
  actionLabel?: string
  onAction?: () => void
  onDismiss?: () => void
  className?: string
}) {
  if (variant === 'minimal_inline') {
    return (
      <div
        data-slot="chatcn-safety-notice"
        role="alert"
        className={cn(
          'flex flex-wrap items-center gap-2 py-1 text-[12px] text-[var(--muted)]',
          className,
        )}
      >
        <ShieldAlert size={13} style={{ color: 'var(--accent)' }} />
        <span className="font-medium text-[var(--fg)]">{title}:</span>
        <span>{description}</span>
        {onAction && actionLabel && (
          <button
            type="button"
            onClick={onAction}
            className="cursor-pointer font-mono text-[11px] text-[var(--accent)] hover:underline"
          >
            {actionLabel}
          </button>
        )}
      </div>
    )
  }

  return (
    <div
      data-slot="chatcn-safety-notice"
      role="alert"
      className={cn(
        'flex items-start justify-between gap-3 rounded-[var(--radius)] border border-[var(--border)] border-l-2 border-l-[var(--accent)] bg-[var(--surface)]',
        variant === 'compact_strip' ? 'px-3 py-2' : 'p-3',
        className,
      )}
    >
      <div className="flex min-w-0 items-start gap-2.5">
        <div
          className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md"
          style={{
            backgroundColor: 'color-mix(in srgb, var(--accent) 12%, var(--card))',
            color: 'var(--accent)',
          }}
        >
          <ShieldAlert size={13.5} />
        </div>
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
            <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
              {category}
            </span>
          </div>
          <p className="mt-0.5 text-[11.5px] leading-relaxed text-[var(--muted)]">{description}</p>
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        {onAction && actionLabel && (
          <button
            type="button"
            onClick={onAction}
            className="cursor-pointer rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 font-mono text-[10.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
          >
            {actionLabel}
          </button>
        )}
        {onDismiss && (
          <button
            type="button"
            aria-label="Dismiss safety notice"
            onClick={onDismiss}
            className="cursor-pointer rounded p-1 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <X size={12.5} />
          </button>
        )}
      </div>
    </div>
  )
})

/* ============================================================================
 * 4. ChatCnSystemNotice (`system-notice.json`)
 * ========================================================================== */

const NOTICE_TONE_ICON = {
  info: Info,
  warning: AlertTriangle,
  accent: Sparkles,
} as const

export const ChatCnSystemNotice = memo(function ChatCnSystemNotice({
  title,
  message,
  tone = 'info',
  actionLabel,
  onAction,
  onDismiss,
  className,
}: {
  title?: string
  message: string
  tone?: keyof typeof NOTICE_TONE_ICON
  actionLabel?: string
  onAction?: () => void
  onDismiss?: () => void
  className?: string
}) {
  const Icon = NOTICE_TONE_ICON[tone] || Info
  return (
    <div
      data-slot="chatcn-system-notice"
      role="status"
      className={cn(
        'flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/75 px-3 py-2 text-[12px]',
        className,
      )}
    >
      <div className="flex min-w-0 items-center gap-2">
        <Icon
          size={13.5}
          className="shrink-0"
          style={{ color: tone === 'info' ? 'var(--muted)' : 'var(--accent)' }}
        />
        <span className="min-w-0 text-[var(--fg)]/90">
          {title && <strong className="mr-1.5 font-semibold text-[var(--fg)]">{title}</strong>}
          <span className="text-[var(--muted)]">{message}</span>
        </span>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {onAction && actionLabel && (
          <button
            type="button"
            onClick={onAction}
            className="cursor-pointer rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
          >
            {actionLabel}
          </button>
        )}
        {onDismiss && (
          <button
            type="button"
            aria-label="Dismiss notice"
            onClick={onDismiss}
            className="cursor-pointer p-0.5 text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <X size={12} />
          </button>
        )}
      </div>
    </div>
  )
})

/* ============================================================================
 * 5. ChatCnAgentNotification (`agent-notification.json`)
 * ========================================================================== */

const AGENT_NOTIF_TONE_LABEL: Record<'info' | 'success' | 'error', string> = {
  info: 'AGENT',
  success: 'DONE',
  error: 'ALERT',
}

export const ChatCnAgentNotification = memo(function ChatCnAgentNotification({
  title,
  description,
  tone = 'info',
  agentName = 'Zenko',
  timestamp,
  onDismiss,
  className,
}: {
  title: string
  description?: string
  tone?: 'info' | 'success' | 'error'
  agentName?: string
  timestamp?: string
  onDismiss?: () => void
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-agent-notification"
      role="status"
      className={cn(
        'flex w-full max-w-[360px] items-start gap-2.5 rounded-[14px] border bg-[var(--surface)]/98 p-3 text-[12px] shadow-[0_14px_38px_rgba(0,0,0,0.42)]',
        tone === 'error' ? 'border-[var(--destructive)]/50' : 'border-[var(--border)]',
        className,
      )}
    >
      <div
        className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--card)]"
        style={{
          color: tone === 'error' ? 'var(--destructive)' : 'var(--accent)',
        }}
      >
        <Bell size={13.5} />
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[9.5px] font-semibold uppercase tracking-wider text-[var(--accent)]">
              {AGENT_NOTIF_TONE_LABEL[tone]}
            </span>
            <span className="font-mono text-[10px] text-[var(--muted)]">· {agentName}</span>
          </div>
          {timestamp && (
            <span className="font-mono text-[9.5px] tabular-nums text-[var(--muted)]">
              {timestamp}
            </span>
          )}
        </div>
        <p className="mt-0.5 font-medium leading-snug text-[var(--fg)]">{title}</p>
        {description && (
          <p className="mt-0.5 text-[11px] leading-snug text-[var(--muted)]">{description}</p>
        )}
      </div>
      {onDismiss && (
        <button
          type="button"
          aria-label="Dismiss notification"
          onClick={onDismiss}
          className="shrink-0 cursor-pointer rounded p-0.5 text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <X size={12.5} />
        </button>
      )}
    </div>
  )
})

/* ============================================================================
 * 6. ChatCnContextMeter (`context-meter.json`)
 * ========================================================================== */

export const ChatCnContextMeter = memo(function ChatCnContextMeter({
  usedTokens,
  maxTokens,
  breakdown,
  compact = false,
  className,
}: {
  usedTokens: number
  maxTokens: number
  breakdown?: ContextBreakdown | null
  compact?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(false)
  const safeMax = Math.max(1, maxTokens)
  const pct = Math.min(100, Math.max(0, Math.round((usedTokens / safeMax) * 100)))
  const segments = 10
  const lit = Math.round((pct / 100) * segments)

  const tiers = [
    {
      label: 'System & Skills',
      value:
        breakdown !== null && breakdown !== undefined
          ? (breakdown.tier1_tokens ?? 0) + (breakdown.tier2_tokens ?? 0)
          : Math.round(usedTokens * 0.22),
    },
    { label: 'Conversation', value: breakdown?.history_tokens ?? Math.round(usedTokens * 0.56) },
    { label: 'Tool Schemas', value: breakdown?.tool_schema_tokens ?? Math.round(usedTokens * 0.22) },
  ]

  return (
    <div
      data-slot="chatcn-context-meter"
      className={cn('relative inline-flex items-center', className)}
      onMouseEnter={() => setOpen(true)}
      onMouseLeave={() => setOpen(false)}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={`Context usage ${pct}% (${formatCompactTokens(usedTokens)} / ${formatCompactTokens(safeMax)})`}
        className="inline-flex h-7 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2.5 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50"
      >
        <span className="inline-flex items-center gap-[2px]" aria-hidden="true">
          {Array.from({ length: segments }, (_, i) => (
            <span
              key={i}
              className="h-2.5 w-[3px] rounded-[1px] transition-colors"
              style={{
                backgroundColor: i < lit ? 'var(--accent)' : 'var(--border)',
                opacity: i < lit ? 0.55 + (i / segments) * 0.45 : 0.7,
              }}
            />
          ))}
        </span>
        <span className="tabular-nums font-semibold">{pct}%</span>
        {!compact && (
          <span className="hidden text-[10px] text-[var(--muted)] sm:inline">
            {formatCompactTokens(usedTokens)}/{formatCompactTokens(safeMax)}
          </span>
        )}
      </button>

      <AnimatePresence>
        {open && (
          <motion.div
            initial={{ opacity: 0, y: 4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 4, scale: 0.98 }}
            transition={{ duration: 0.14 }}
            className="absolute bottom-full right-0 z-40 mb-2 w-60 rounded-[12px] border border-[var(--border)] bg-[var(--surface)] p-3 text-[11px] shadow-[0_14px_38px_rgba(0,0,0,0.45)]"
          >
            <div className="mb-2 flex items-center justify-between font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              <span>Context Window</span>
              <span className="tabular-nums text-[var(--accent)]">{pct}% used</span>
            </div>
            <div className="mb-2.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--card)]">
              <div
                className="h-full rounded-full"
                style={{ width: `${pct}%`, backgroundColor: 'var(--accent)' }}
              />
            </div>
            <div className="flex flex-col gap-1.5">
              {tiers.map((tier) => (
                <div key={tier.label} className="flex items-center justify-between text-[11px]">
                  <span className="text-[var(--muted)]">{tier.label}</span>
                  <span className="font-mono tabular-nums text-[var(--fg)]">
                    {formatCompactTokens(tier.value)}
                  </span>
                </div>
              ))}
              <div className="mt-1 flex items-center justify-between border-t border-[var(--border)] pt-1.5 font-mono text-[10.5px]">
                <span className="text-[var(--muted)]">Remaining</span>
                <span className="tabular-nums text-[var(--fg)]">
                  {formatCompactTokens(Math.max(0, safeMax - usedTokens))}
                </span>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
})

/* ============================================================================
 * 7. ChatCnSelectionToolbar (`selection-toolbar.json`)
 * ========================================================================== */

export const ChatCnSelectionToolbar = memo(function ChatCnSelectionToolbar({
  containerRef,
  variant = 'chatcn_floating',
  onQuote,
  onExplain,
  onFollowUp,
  previewText,
}: {
  containerRef?: React.RefObject<HTMLElement | null>
  variant?: 'chatcn_floating' | 'compact_pill' | 'hidden'
  onQuote?: (text: string) => void
  onExplain?: (text: string) => void
  onFollowUp?: (text: string) => void
  /** When set, renders an inline static demo toolbar for Appearance Studio previews. */
  previewText?: string
}) {
  const [selection, setSelection] = useState<{ text: string; x: number; y: number } | null>(null)
  const [copied, setCopied] = useState(false)
  const toolbarRef = useRef<HTMLDivElement>(null)

  const handleCopy = useCallback((text: string) => {
    if (navigator.clipboard?.writeText) {
      void navigator.clipboard.writeText(text)
    }
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1200)
  }, [])

  useEffect(() => {
    if (previewText || variant === 'hidden' || !containerRef) return

    const syncSelection = () => {
      const root = containerRef.current
      if (!root) return
      const sel = window.getSelection()
      if (!sel || sel.isCollapsed || sel.rangeCount === 0) {
        setSelection(null)
        return
      }
      const text = sel.toString().trim()
      if (text.length < 3) {
        setSelection(null)
        return
      }
      const range = sel.getRangeAt(0)
      const ancestor = range.commonAncestorContainer
      const nodeEl = ancestor.nodeType === Node.ELEMENT_NODE ? (ancestor as Element) : ancestor.parentElement
      if (!nodeEl || !root.contains(nodeEl) || !nodeEl.closest('[data-assistant-selectable]')) {
        setSelection(null)
        return
      }
      const rect = range.getBoundingClientRect()
      if (rect.width === 0 && rect.height === 0) {
        setSelection(null)
        return
      }
      const x = Math.min(window.innerWidth - 180, Math.max(180, rect.left + rect.width / 2))
      const y = Math.max(52, rect.top - 10)
      setSelection({ text: text.slice(0, 600), x, y })
    }

    const onMouseDown = (e: MouseEvent) => {
      if (toolbarRef.current?.contains(e.target as Node)) return
      setSelection(null)
    }

    document.addEventListener('mouseup', syncSelection)
    document.addEventListener('keyup', syncSelection)
    document.addEventListener('mousedown', onMouseDown)
    return () => {
      document.removeEventListener('mouseup', syncSelection)
      document.removeEventListener('keyup', syncSelection)
      document.removeEventListener('mousedown', onMouseDown)
    }
  }, [containerRef, previewText, variant])

  if (variant === 'hidden') return null

  const activeText = previewText ?? selection?.text ?? ''
  if (!activeText) return null

  const compact = variant === 'compact_pill'

  const bar = (
    <motion.div
      ref={toolbarRef}
      data-slot="chatcn-selection-toolbar"
      initial={{ opacity: 0, y: 4, scale: 0.96 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: 4, scale: 0.96 }}
      transition={SPRING_PRESS}
      style={
        previewText
          ? undefined
          : {
              position: 'fixed',
              left: selection?.x ?? 0,
              top: selection?.y ?? 0,
              transform: 'translate(-50%, -100%)',
            }
      }
      className={cn(
        'z-50 inline-flex items-center gap-0.5 border border-[var(--border)] bg-[var(--surface)]/98 p-1 text-[11.5px] text-[var(--fg)] shadow-[0_14px_36px_rgba(0,0,0,0.48)] backdrop-blur-md',
        compact ? 'rounded-full' : 'rounded-[11px]',
      )}
    >
      {onQuote && (
        <button
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            onQuote(activeText)
            setSelection(null)
          }}
          title="Quote in reply"
          className="inline-flex cursor-pointer items-center gap-1 rounded-[7px] px-2 py-1 text-[var(--fg)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
        >
          <Quote size={12} />
          {!compact && <span>Quote</span>}
        </button>
      )}
      {onExplain && (
        <button
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            onExplain(activeText)
            setSelection(null)
          }}
          title="Explain selection"
          className="inline-flex cursor-pointer items-center gap-1 rounded-[7px] px-2 py-1 text-[var(--fg)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
        >
          <Sparkles size={12} />
          {!compact && <span>Explain</span>}
        </button>
      )}
      {onFollowUp && (
        <button
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            onFollowUp(activeText)
            setSelection(null)
          }}
          title="Ask follow-up"
          className="inline-flex cursor-pointer items-center gap-1 rounded-[7px] px-2 py-1 text-[var(--fg)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
        >
          <MessageSquare size={12} />
          {!compact && <span>Ask</span>}
        </button>
      )}
      <div className="mx-0.5 h-3.5 w-px bg-[var(--border)]" />
      <button
        type="button"
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => handleCopy(activeText)}
        title="Copy selected text"
        className="inline-flex cursor-pointer items-center gap-1 rounded-[7px] px-2 py-1 text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
      >
        {copied ? <Check size={12} style={{ color: 'var(--accent)' }} /> : <Copy size={12} />}
        {!compact && <span>{copied ? 'Copied' : 'Copy'}</span>}
      </button>
    </motion.div>
  )

  if (previewText) return bar
  if (typeof document === 'undefined') return null
  return createPortal(<AnimatePresence>{bar}</AnimatePresence>, document.body)
})
