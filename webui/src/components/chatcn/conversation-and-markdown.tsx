import { memo, useMemo, useState, type ReactNode } from 'react'
import {
  ArrowUp,
  Brain,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Code,
  Copy,
  CornerDownLeft,
  Cpu,
  History,
  RotateCcw,
  Search,
  Sigma,
  Sparkles,
  Square,
  Table2,
  Workflow,
  WrapText,
} from 'lucide-react'
import { motion } from 'motion/react'
import { cn } from '@/lib/utils'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { formatCompactTokens } from '@/lib/api'
import type {
  ModelInfo,
  ProviderDescriptor,
  ReasoningEffort,
  ThinkingLevelDescriptor,
  WorkspaceCheckpoint,
} from '@/lib/types'
import { SPRING_PRESS } from '@/lib/ease'

/* ============================================================================
 * 1. ChatCnStreamingCaret (`streaming-caret.json`) & ChatCnThinkingIndicator (`thinking-indicator.json`)
 * ========================================================================== */

export const ChatCnStreamingCaret = memo(function ChatCnStreamingCaret({
  active = true,
  className,
}: {
  active?: boolean
  className?: string
}) {
  if (!active) return null
  return (
    <motion.span
      data-slot="chatcn-streaming-caret"
      aria-hidden="true"
      animate={{ opacity: [1, 0.22, 1] }}
      transition={{ duration: 0.9, repeat: Infinity, ease: 'easeInOut' }}
      className={cn(
        'ml-0.5 inline-block h-[1.05em] w-[2.5px] rounded-full align-[-0.14em]',
        className,
      )}
      style={{
        backgroundColor: 'var(--accent)',
        boxShadow: '0 0 8px color-mix(in srgb, var(--accent) 55%, transparent)',
      }}
    />
  )
})

export const ChatCnThinkingIndicator = memo(function ChatCnThinkingIndicator({
  label = 'Thinking',
  elapsedLabel,
  active = true,
  className,
}: {
  label?: string
  elapsedLabel?: string
  active?: boolean
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-thinking-indicator"
      role="status"
      aria-live="polite"
      className={cn(
        'inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/92 px-3 py-1 text-[12px]',
        className,
      )}
    >
      <span className="relative flex h-2.5 w-2.5 items-center justify-center">
        {active && (
          <motion.span
            aria-hidden="true"
            animate={{ scale: [1, 1.9, 1], opacity: [0.65, 0, 0.65] }}
            transition={{ duration: 1.5, repeat: Infinity, ease: 'easeOut' }}
            className="absolute inset-0 rounded-full"
            style={{ backgroundColor: 'var(--accent)' }}
          />
        )}
        <span
          className="relative h-1.5 w-1.5 rounded-full"
          style={{ backgroundColor: active ? 'var(--accent)' : 'var(--muted)' }}
        />
      </span>
      <span className="font-medium text-[var(--fg)]">{label}</span>
      {active && <ChatCnStreamingCaret active />}
      {elapsedLabel && (
        <span className="border-l border-[var(--border)] pl-2 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {elapsedLabel}
        </span>
      )}
    </div>
  )
})

/* ============================================================================
 * 2. ChatCnConversation (`conversation.json`), ChatCnMessage (`message.json`), ChatCnMessageParts (`message-parts.json`)
 * ========================================================================== */

export const ChatCnConversation = memo(function ChatCnConversation({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-conversation"
      className={cn('flex flex-col divide-y divide-[var(--border)]/55', className)}
    >
      {children}
    </div>
  )
})

export const ChatCnMessage = memo(function ChatCnMessage({
  role,
  authorLabel,
  timestamp,
  children,
  className,
}: {
  role: 'user' | 'assistant' | 'system'
  authorLabel?: string
  timestamp?: string
  children: ReactNode
  className?: string
}) {
  return (
    <article
      data-slot="chatcn-message"
      data-role={role}
      className={cn(
        'flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] px-3.5 py-2.5',
        role === 'user'
          ? 'bg-[var(--card)]/90 text-[var(--fg)]'
          : 'bg-[var(--surface)]/75 text-[var(--fg)]',
        className,
      )}
    >
      {(authorLabel || timestamp) && (
        <header className="flex items-center justify-between gap-2 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
          <span className="inline-flex items-center gap-1.5">
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{ backgroundColor: role === 'assistant' ? 'var(--accent)' : 'var(--muted)' }}
            />
            <span>{authorLabel || role}</span>
          </span>
          {timestamp && <span className="tabular-nums">{timestamp}</span>}
        </header>
      )}
      <div className="min-w-0">{children}</div>
    </article>
  )
})

export const ChatCnMessageParts = memo(function ChatCnMessageParts({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div data-slot="chatcn-message-parts" className={cn('flex flex-col gap-2.5', className)}>
      {children}
    </div>
  )
})

/* ============================================================================
 * 3. ChatCnConversationDivider (`conversation-divider.json`)
 * ========================================================================== */

export const ChatCnConversationDivider = memo(function ChatCnConversationDivider({
  label,
  meta,
  styleVariant = 'chatcn_divider',
  className,
}: {
  label: string
  meta?: string
  styleVariant?: 'classic_line' | 'chatcn_divider' | 'aui_day_separator' | 'pill_badge' | 'dotted_label' | 'accent_hairline'
  className?: string
}) {
  if (styleVariant === 'aui_day_separator') {
    return (
      <div
        data-slot="aui-day-separator"
        role="separator"
        className={cn('my-4 flex items-center gap-3', className)}
      >
        <div className="h-px flex-1 bg-[var(--border)]/75" />
        <span className="font-mono text-[10.5px] font-medium tracking-[0.06em] text-[var(--muted)]">
          {label}
          {meta ? ` · ${meta}` : ''}
        </span>
        <div className="h-px flex-1 bg-[var(--border)]/75" />
      </div>
    )
  }

  if (styleVariant === 'dotted_label') {
    return (
      <div
        data-slot="chatcn-conversation-divider"
        role="separator"
        className={cn('my-4 flex items-center gap-3', className)}
      >
        <div className="h-px flex-1 border-t border-dotted border-[var(--border-strong)]" />
        <span className="font-mono text-[10px] uppercase tracking-[0.12em] text-[var(--muted)]">
          {label}
          {meta ? ` · ${meta}` : ''}
        </span>
        <div className="h-px flex-1 border-t border-dotted border-[var(--border-strong)]" />
      </div>
    )
  }

  return (
    <div
      data-slot="chatcn-conversation-divider"
      role="separator"
      className={cn('my-4 flex items-center gap-3', className)}
    >
      <div className="h-px flex-1 bg-gradient-to-r from-transparent via-[var(--border)] to-[var(--border)]" />
      <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-0.5 font-mono text-[10.5px] text-[var(--muted)] shadow-xs">
        <Clock size={10.5} style={{ color: 'var(--accent)' }} />
        <span className="font-medium text-[var(--fg)]/85">{label}</span>
        {meta && <span className="text-[var(--muted)]">· {meta}</span>}
      </span>
      <div className="h-px flex-1 bg-gradient-to-l from-transparent via-[var(--border)] to-[var(--border)]" />
    </div>
  )
})

/* ============================================================================
 * 4. ChatCnCheckpoint (`checkpoint.json`)
 * ========================================================================== */

export const ChatCnCheckpoint = memo(function ChatCnCheckpoint({
  checkpoints,
  onRestore,
  restoringId,
  className,
}: {
  checkpoints: readonly WorkspaceCheckpoint[]
  onRestore?: (checkpointId: string) => void
  restoringId?: string | null
  className?: string
}) {
  if (checkpoints.length === 0) return null
  return (
    <div data-slot="chatcn-checkpoint" className={cn('flex flex-col gap-1.5', className)}>
      {checkpoints.map((cp, idx) => {
        const isRestoring = restoringId === cp.id
        return (
          <div
            key={cp.id}
            className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/75 px-2.5 py-2 text-[11.5px] transition-colors hover:border-[var(--accent)]/45"
          >
            <div className="flex min-w-0 items-center gap-2">
              <span
                className="flex h-5 w-5 shrink-0 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--surface)] font-mono text-[10px]"
                style={{ color: idx === 0 ? 'var(--accent)' : 'var(--muted)' }}
              >
                <History size={11} />
              </span>
              <div className="min-w-0">
                <div className="truncate font-medium text-[var(--fg)]">
                  {cp.label.replace(/^Before:\s*/i, '')}
                </div>
                <div className="font-mono text-[10px] text-[var(--muted)]">
                  {cp.changed_files.length} file{cp.changed_files.length === 1 ? '' : 's'} tracked
                </div>
              </div>
            </div>
            {onRestore && (
              <button
                type="button"
                disabled={isRestoring}
                onClick={() => onRestore(cp.id)}
                className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--accent)] disabled:opacity-50"
              >
                <RotateCcw size={10.5} />
                <span>{isRestoring ? 'Restoring…' : 'Restore'}</span>
              </button>
            )}
          </div>
        )
      })}
    </div>
  )
})

/* ============================================================================
 * 5. ChatCnSendButton (`send-button.json`)
 * ========================================================================== */

export const ChatCnSendButton = memo(function ChatCnSendButton({
  isRunning,
  canSend,
  onSend,
  onStop,
  label = 'Send',
  className,
}: {
  isRunning: boolean
  canSend: boolean
  onSend: () => void
  onStop?: () => void
  label?: string
  className?: string
}) {
  if (isRunning && !canSend && onStop) {
    return (
      <motion.button
        type="button"
        whileTap={{ scale: 0.94 }}
        transition={SPRING_PRESS}
        onClick={onStop}
        data-slot="chatcn-send-button"
        aria-label="Stop generation"
        className={cn(
          'inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[10px] border border-[var(--border)] bg-[var(--card)] px-2.5 font-mono text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--destructive)]/50 hover:text-[var(--destructive)]',
          className,
        )}
      >
        <Square size={11} className="fill-current" />
        <span>Stop</span>
      </motion.button>
    )
  }

  return (
    <motion.button
      type="button"
      whileTap={canSend ? { scale: 0.94 } : undefined}
      transition={SPRING_PRESS}
      disabled={!canSend}
      onClick={onSend}
      data-slot="chatcn-send-button"
      aria-label={label}
      className={cn(
        'inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-[10px] px-2.5 text-[11.5px] font-medium transition-all disabled:cursor-not-allowed disabled:opacity-40',
        canSend
          ? 'bg-[var(--accent)] text-[var(--primary-fg)] shadow-[0_6px_16px_color-mix(in_srgb,var(--accent)_32%,transparent)] hover:opacity-95'
          : 'border border-[var(--border)] bg-[var(--card)] text-[var(--muted)]',
        className,
      )}
    >
      <ArrowUp size={13.5} />
      <span>{label}</span>
      <kbd className="hidden rounded border border-current/25 px-1 font-mono text-[9.5px] opacity-80 sm:inline">
        <CornerDownLeft size={9} className="inline" />
      </kbd>
    </motion.button>
  )
})

/* ============================================================================
 * 6. ChatCnReasoningEffort (`reasoning-effort.json`)
 * ========================================================================== */

const EFFORT_LEVEL_WEIGHT: Record<string, number> = {
  auto: 2,
  low: 1,
  medium: 2,
  high: 3,
  max: 4,
}

export const ChatCnReasoningEffort = memo(function ChatCnReasoningEffort({
  levels,
  value = null,
  onChange,
  compact = false,
  innerClassName,
}: {
  levels: readonly ThinkingLevelDescriptor[]
  value?: ReasoningEffort | null
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void
  compact?: boolean
  innerClassName?: string
}) {
  const activeId = value ?? 'auto'
  const current = levels.find((l) => l.id === activeId) || levels[0]

  return (
    <div
      data-slot="chatcn-reasoning-effort"
      className={cn(
        'flex flex-col gap-1.5',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2',
      )}
    >
      <div className="flex items-center justify-between gap-2 px-1">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Brain size={11.5} style={{ color: 'var(--accent)' }} />
          <span>Reasoning Effort</span>
        </span>
        <span className="font-mono text-[10px] text-[var(--fg)]">{current?.label}</span>
      </div>
      <div
        className={cn(
          'flex items-center gap-1 rounded-[10px] border border-[var(--border)] bg-[var(--bg)]/80 p-1',
          innerClassName,
        )}
      >
        {levels.map((lvl) => {
          const selected = lvl.id === activeId
          const bars = EFFORT_LEVEL_WEIGHT[lvl.id] ?? 2
          return (
            <button
              key={lvl.id}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onChange?.(lvl.effort)}
              title={`${lvl.label} — ${lvl.tagline}`}
              className={cn(
                'relative flex flex-1 cursor-pointer flex-col items-center gap-1 rounded-[7px] px-1.5 py-1.5 text-[10.5px] font-medium transition-colors',
                selected
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
              )}
            >
              <span className="inline-flex items-end gap-[1.5px]" aria-hidden="true">
                {[1, 2, 3, 4].map((n) => (
                  <span
                    key={n}
                    className="w-[2px] rounded-full"
                    style={{
                      height: 3 + n * 1.6,
                      backgroundColor: 'currentColor',
                      opacity: n <= bars ? 1 : 0.25,
                    }}
                  />
                ))}
              </span>
              <span className="truncate leading-none">{lvl.short_label}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
})

/* ============================================================================
 * 7. ChatCnModelPicker (`model-picker.json`)
 * ========================================================================== */

export const ChatCnModelPickerPanel = memo(function ChatCnModelPickerPanel({
  activeProvider,
  activeModel,
  providers,
  configuredProviders,
  models,
  browsingProvider,
  onBrowseProvider,
  onSelect,
  favoriteModels = [],
  onToggleFavoriteModel,
  loading = false,
  footer,
  className,
  density = 'compact',
}: {
  activeProvider: string
  activeModel: string
  providers: readonly ProviderDescriptor[]
  configuredProviders: Readonly<Record<string, boolean>>
  models: readonly ModelInfo[]
  browsingProvider: string
  onBrowseProvider: (providerId: string) => void
  onSelect: (providerId: string, modelId: string) => void
  favoriteModels?: readonly { provider_id: string; model_id: string; label?: string }[]
  onToggleFavoriteModel?: (entry: { provider_id: string; model_id: string; label?: string }) => void
  loading?: boolean
  footer?: ReactNode
  className?: string
  density?: 'compact' | 'comfortable'
}) {
  const [search, setSearch] = useState('')
  const [showingFavorites, setShowingFavorites] = useState(false)
  const favoriteKeySet = useMemo(() => {
    const set = new Set<string>()
    for (const f of favoriteModels) set.add(`${f.provider_id.toLowerCase()}::${f.model_id}`)
    return set
  }, [favoriteModels])
  const isFav = (pid: string, mid: string) => favoriteKeySet.has(`${pid.toLowerCase()}::${mid}`)
  const providerLabels = useMemo(() => {
    const map = new Map<string, string>()
    for (const p of providers) map.set(p.id.toLowerCase(), p.label)
    return map
  }, [providers])
  const browsingDesc = useMemo(
    () => providers.find((p) => p.id === browsingProvider),
    [providers, browsingProvider],
  )
  const orderedProviders = useMemo(() => {
    const ready: ProviderDescriptor[] = []
    const rest: ProviderDescriptor[] = []
    for (const p of providers) {
      if (p.id === activeProvider || !p.requires_api_key || Boolean(configuredProviders[p.id])) {
        ready.push(p)
      } else {
        rest.push(p)
      }
    }
    return [...ready, ...rest]
  }, [providers, activeProvider, configuredProviders])
  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase()
    if (!q) return models.slice(0, 60)
    return models
      .filter((m) => m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q))
      .slice(0, 60)
  }, [models, search])

  return (
    <div
      data-slot="chatcn-model-picker"
      data-density={density}
      className={cn(
        'flex w-[340px] max-w-[92vw] flex-col rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-2.5 text-[12px] text-[var(--fg)] shadow-chatcn-lg',
        className,
      )}
    >
      <div className="relative mb-2">
        <Search
          size={13}
          className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--muted)]"
        />
        <input
          type="text"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder="Filter models..."
          aria-label="Filter models"
          className="h-8 w-full rounded-[9px] border border-[var(--border)] bg-[var(--bg)] pl-8 pr-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
        />
      </div>

      <div className="mb-2 flex items-center gap-1 overflow-x-auto pb-1">
        {favoriteModels.length > 0 && (
          <button
            type="button"
            onClick={() => setShowingFavorites((prev) => !prev)}
            className={cn(
              'inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[10px] transition-colors',
              showingFavorites
                ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--card)]/50 text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <span>★ {favoriteModels.length}</span>
          </button>
        )}
        {orderedProviders.map((p) => {
          const active = !showingFavorites && browsingProvider === p.id
          const configured = Boolean(configuredProviders[p.id])
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => {
                setShowingFavorites(false)
                onBrowseProvider(p.id)
              }}
              className={cn(
                'inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[10px] transition-colors',
                active
                  ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--card)]/50 text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              <span
                className="h-1.5 w-1.5 rounded-full"
                style={{ backgroundColor: configured ? 'var(--accent)' : 'var(--border-strong)' }}
              />
              <span>{p.label}</span>
            </button>
          )
        })}
      </div>

      <CompactScrollArea
        autoHeight
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        viewportClassName="max-h-[210px] pr-2.5"
      >
        <div className="flex flex-col gap-0.5">
        {showingFavorites ? (
          favoriteModels
            .filter((f) => {
              const q = search.trim().toLowerCase()
              if (!q) return true
              return (
                f.model_id.toLowerCase().includes(q) ||
                (f.label || '').toLowerCase().includes(q) ||
                f.provider_id.toLowerCase().includes(q)
              )
            })
            .map((fav) => {
              const selected =
                fav.provider_id.toLowerCase() === activeProvider.toLowerCase() &&
                fav.model_id === activeModel
              const label = fav.label?.trim() || fav.model_id
              const pLabel = providerLabels.get(fav.provider_id.toLowerCase()) || fav.provider_id
              return (
                <div
                  key={`${fav.provider_id}::${fav.model_id}`}
                  className={cn(
                    'group flex w-full items-center justify-between gap-1.5 rounded-[9px] px-2.5 transition-colors',
                    density === 'comfortable' ? 'py-2' : 'py-1.5',
                    selected
                      ? 'bg-[var(--card)] text-[var(--fg)]'
                      : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/70',
                  )}
                >
                  <button
                    type="button"
                    onClick={() => onSelect(fav.provider_id, fav.model_id)}
                    className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 text-left"
                  >
                    <span className="truncate font-mono text-[11.5px] font-medium">{label}</span>
                    <span className="shrink-0 font-mono text-[9.5px] text-[var(--muted)]">
                      {pLabel}
                    </span>
                  </button>
                  {onToggleFavoriteModel && (
                    <button
                      type="button"
                      aria-label={`Remove ${label} from favorites`}
                      onClick={(e) => {
                        e.stopPropagation()
                        onToggleFavoriteModel(fav)
                      }}
                      className="cursor-pointer px-1 text-[11px] text-[var(--accent)] hover:opacity-80"
                    >
                      ★
                    </button>
                  )}
                </div>
              )
            })
        ) : loading ? (
          <div className="px-2 py-6 text-center font-mono text-[11px] text-[var(--muted)]">
            Loading live models…
          </div>
        ) : filtered.length === 0 ? (
          <div className="px-2 py-6 text-center font-mono text-[11px] text-[var(--muted)]">
            No matching models
          </div>
        ) : (
          filtered.map((m) => {
            const selected = browsingProvider === activeProvider && m.id === activeModel
            const starred = isFav(browsingProvider, m.id)
            return (
              <div
                key={m.id}
                className={cn(
                  'group flex w-full items-center justify-between gap-1.5 rounded-[9px] px-2.5 transition-colors',
                  density === 'comfortable' ? 'py-2' : 'py-1.5',
                  selected
                    ? 'bg-[var(--card)] text-[var(--fg)]'
                    : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/70',
                )}
              >
                <button
                  type="button"
                  onClick={() => onSelect(browsingProvider, m.id)}
                  className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 text-left"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <Cpu
                        size={11.5}
                        className="shrink-0"
                        style={{ color: selected ? 'var(--accent)' : 'var(--muted)' }}
                      />
                      <span className="truncate font-mono text-[11.5px] font-medium">{m.name}</span>
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {m.context_length ? (
                      <span className="font-mono text-[9.5px] tabular-nums text-[var(--muted)]">
                        {formatCompactTokens(m.context_length)}
                      </span>
                    ) : null}
                    {(browsingDesc?.uses_oauth || m.is_free) && (
                      <span
                        className="rounded px-1 py-px font-mono text-[9px] font-semibold"
                        style={{
                          backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                          color: 'var(--accent)',
                        }}
                      >
                        {browsingDesc?.uses_oauth ? 'PLAN' : 'FREE'}
                      </span>
                    )}
                    {selected && <Check size={12} style={{ color: 'var(--accent)' }} />}
                  </div>
                </button>
                {onToggleFavoriteModel && (
                  <button
                    type="button"
                    aria-label={starred ? `Remove ${m.name} from favorites` : `Add ${m.name} to favorites`}
                    onClick={(e) => {
                      e.stopPropagation()
                      onToggleFavoriteModel({
                        provider_id: browsingProvider,
                        model_id: m.id,
                        label: m.name || m.id,
                      })
                    }}
                    className={cn(
                      'cursor-pointer px-1 text-[11px] transition-opacity',
                      starred
                        ? 'text-[var(--accent)] opacity-100'
                        : 'text-[var(--muted)] opacity-0 group-hover:opacity-90',
                    )}
                  >
                    {starred ? '★' : '☆'}
                  </button>
                )}
              </div>
            )
          })
        )}
        </div>
      </CompactScrollArea>

      {footer}
    </div>
  )
})

/* ============================================================================
 * 8. ChatCnMarkdown (`markdown.json`), ChatCnInlineCode (`inline-code.json`), ChatCnStreamingText (`streaming-text.json`)
 * ========================================================================== */

export const ChatCnInlineCode = memo(function ChatCnInlineCode({
  children,
  copyable = true,
  className,
}: {
  children: ReactNode
  copyable?: boolean
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const rawText = typeof children === 'string' ? children : ''

  if (!copyable || !rawText) {
    return (
      <code
        data-slot="chatcn-inline-code"
        className={cn(
          'rounded-[5px] border border-[var(--border)] bg-[var(--card)] px-1.5 py-[1px] font-mono text-[0.87em] text-[var(--fg)]',
          className,
        )}
      >
        {children}
      </code>
    )
  }

  return (
    <code
      data-slot="chatcn-inline-code"
      role="button"
      tabIndex={0}
      title={copied ? 'Copied!' : 'Click to copy'}
      onClick={() => {
        if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(rawText)
        setCopied(true)
        window.setTimeout(() => setCopied(false), 1100)
      }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(rawText)
          setCopied(true)
          window.setTimeout(() => setCopied(false), 1100)
        }
      }}
      className={cn(
        'inline-flex cursor-pointer items-center gap-1 rounded-[5px] border border-[var(--border)] bg-[var(--card)] px-1.5 py-[1px] font-mono text-[0.87em] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55',
        copied && 'border-[var(--accent)] text-[var(--accent)]',
        className,
      )}
    >
      <span>{children}</span>
      {copied && <Check size={10} />}
    </code>
  )
})

export const ChatCnMarkdown = memo(function ChatCnMarkdown({
  children,
  variant = 'chatcn_markdown',
  className,
}: {
  children: ReactNode
  variant?: 'default' | 'chatcn_markdown' | 'compact_docs'
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-markdown"
      data-markdown-variant={variant}
      className={cn(
        variant === 'compact_docs' ? 'text-[13px] leading-[1.55]' : 'text-[14px] leading-[1.68]',
        className,
      )}
    >
      {children}
    </div>
  )
})

export const ChatCnStreamingText = memo(function ChatCnStreamingText({
  children,
  streaming = false,
  className,
}: {
  children: ReactNode
  streaming?: boolean
  className?: string
}) {
  return (
    <div data-slot="chatcn-streaming-text" className={cn('min-w-0', className)}>
      {children}
      {streaming && <ChatCnStreamingCaret active />}
    </div>
  )
})

/* ============================================================================
 * 9. ChatCnCodeBlock (`code-block.json`) & ChatCnSnippet (`snippet.json`)
 * ========================================================================== */

export const ChatCnSnippet = memo(function ChatCnSnippet({
  command,
  prefix = '$',
  label,
  className,
}: {
  command: string
  prefix?: string
  label?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const clean = command.trim()
  return (
    <div
      data-slot="chatcn-snippet"
      className={cn(
        'my-2 flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 font-mono text-[12px]',
        className,
      )}
    >
      <div className="flex min-w-0 items-center gap-2 overflow-x-auto">
        {label ? (
          <span className="shrink-0 rounded bg-[var(--card)] px-1.5 py-0.5 text-[10px] uppercase text-[var(--muted)]">
            {label}
          </span>
        ) : (
          <span className="shrink-0 select-none text-[var(--accent)]">{prefix}</span>
        )}
        <code className="truncate text-[var(--fg)]">{clean}</code>
      </div>
      <button
        type="button"
        onClick={() => {
          if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(clean)
          setCopied(true)
          window.setTimeout(() => setCopied(false), 1200)
        }}
        aria-label="Copy snippet"
        className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
      >
        {copied ? <Check size={11} style={{ color: 'var(--accent)' }} /> : <Copy size={11} />}
        <span>{copied ? 'Copied' : 'Copy'}</span>
      </button>
    </div>
  )
})

export const ChatCnCodeBlock = memo(function ChatCnCodeBlock({
  code,
  language = 'text',
  filename,
  className,
}: {
  code: string
  language?: string
  filename?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const [wrapped, setWrapped] = useState(false)
  const [showNumbers, setShowNumbers] = useState(true)
  const lines = useMemo(() => code.replace(/\n$/, '').split('\n'), [code])

  return (
    <figure
      data-slot="chatcn-code-block"
      className={cn(
        'my-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <figcaption className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/70 px-3 py-1.5 font-mono text-[11px] text-[var(--muted)]">
        <div className="flex min-w-0 items-center gap-2">
          <Code size={12} style={{ color: 'var(--accent)' }} />
          <span className="truncate font-medium text-[var(--fg)]">{filename || language}</span>
          {filename && (
            <span className="rounded bg-[var(--bg)] px-1.5 py-px text-[9.5px] uppercase text-[var(--muted)]">
              {language}
            </span>
          )}
          <span className="text-[10px] opacity-70">{lines.length}L</span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => setShowNumbers((v) => !v)}
            title="Toggle line numbers"
            className={cn(
              'cursor-pointer rounded px-1.5 py-0.5 text-[10px] transition-colors hover:bg-[var(--bg)]',
              showNumbers ? 'text-[var(--fg)]' : 'text-[var(--muted)]',
            )}
          >
            #
          </button>
          <button
            type="button"
            onClick={() => setWrapped((v) => !v)}
            title="Toggle word wrap"
            className={cn(
              'cursor-pointer rounded p-1 transition-colors hover:bg-[var(--bg)]',
              wrapped ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
            )}
          >
            <WrapText size={11.5} />
          </button>
          <button
            type="button"
            onClick={() => {
              if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(code)
              setCopied(true)
              window.setTimeout(() => setCopied(false), 1200)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50"
          >
            {copied ? <Check size={11} style={{ color: 'var(--accent)' }} /> : <Copy size={11} />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </figcaption>
      <div className="overflow-x-auto p-3 font-mono text-[12px] leading-[1.6]">
        <table className="w-full border-collapse">
          <tbody>
            {lines.map((line, idx) => (
              <tr key={idx}>
                {showNumbers && (
                  <td className="w-9 select-none pr-3 text-right align-top text-[10.5px] tabular-nums text-[var(--muted)]/55">
                    {idx + 1}
                  </td>
                )}
                <td
                  className={cn(
                    'text-[var(--fg)]/92',
                    wrapped ? 'whitespace-pre-wrap break-words' : 'whitespace-pre',
                  )}
                >
                  {line || ' '}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </figure>
  )
})

/* ============================================================================
 * 10. ChatCnTable (`table.json`)
 * ========================================================================== */

export const ChatCnTable = memo(function ChatCnTable({
  headers,
  rows,
  title,
  className,
}: {
  headers: readonly string[]
  rows: readonly (readonly string[])[]
  title?: string
  className?: string
}) {
  const [filter, setFilter] = useState('')
  const [sortCol, setSortCol] = useState<number | null>(null)
  const [sortAsc, setSortAsc] = useState(true)
  const [copiedCsv, setCopiedCsv] = useState(false)

  const visibleRows = useMemo(() => {
    const q = filter.trim().toLowerCase()
    const filtered = q
      ? rows.filter((r) => r.some((cell) => cell.toLowerCase().includes(q)))
      : [...rows]
    if (sortCol === null) return filtered
    return filtered.sort((a, b) => {
      const av = a[sortCol] ?? ''
      const bv = b[sortCol] ?? ''
      const an = Number(av.replace(/[,%$]/g, ''))
      const bn = Number(bv.replace(/[,%$]/g, ''))
      const cmp =
        Number.isFinite(an) && Number.isFinite(bn) && av.trim() !== '' && bv.trim() !== ''
          ? an - bn
          : av.localeCompare(bv)
      return sortAsc ? cmp : -cmp
    })
  }, [rows, filter, sortCol, sortAsc])

  const copyCsv = () => {
    const escape = (v: string) => (v.includes(',') || v.includes('"') ? `"${v.replace(/"/g, '""')}"` : v)
    const csv = [headers.map(escape).join(','), ...visibleRows.map((r) => r.map(escape).join(','))].join('\n')
    if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(csv)
    setCopiedCsv(true)
    window.setTimeout(() => setCopiedCsv(false), 1200)
  }

  return (
    <div
      data-slot="chatcn-table"
      className={cn(
        'my-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/60 px-3 py-1.5">
        <div className="flex items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)]">
          <Table2 size={12} style={{ color: 'var(--accent)' }} />
          <span className="font-medium text-[var(--fg)]">{title || 'Table'}</span>
          <span className="tabular-nums">({visibleRows.length} rows)</span>
        </div>
        <div className="flex items-center gap-1.5">
          {rows.length > 4 && (
            <input
              type="text"
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder="Filter..."
              aria-label="Filter table rows"
              className="h-6 w-28 rounded border border-[var(--border)] bg-[var(--bg)] px-2 text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
            />
          )}
          <button
            type="button"
            onClick={copyCsv}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
          >
            {copiedCsv ? <Check size={10} style={{ color: 'var(--accent)' }} /> : <Copy size={10} />}
            <span>{copiedCsv ? 'CSV copied' : 'CSV'}</span>
          </button>
        </div>
      </div>

      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-left text-[12.5px]">
          <thead>
            <tr className="border-b border-[var(--border)] bg-[var(--card)]/40">
              {headers.map((h, i) => (
                <th key={i} className="px-3 py-2 font-mono text-[11px] font-semibold text-[var(--fg)]">
                  <button
                    type="button"
                    onClick={() => {
                      if (sortCol === i) setSortAsc((v) => !v)
                      else {
                        setSortCol(i)
                        setSortAsc(true)
                      }
                    }}
                    className="inline-flex cursor-pointer items-center gap-1 hover:text-[var(--accent)]"
                  >
                    <span>{h}</span>
                    {sortCol === i && (
                      <span className="text-[9.5px] text-[var(--accent)]">{sortAsc ? '↑' : '↓'}</span>
                    )}
                  </button>
                </th>
              ))}
            </tr>
          </thead>
          <tbody className="divide-y divide-[var(--border)]/50">
            {visibleRows.map((row, ri) => (
              <tr key={ri} className="transition-colors hover:bg-[var(--card)]/45">
                {headers.map((_, ci) => (
                  <td key={ci} className="px-3 py-1.5 tabular-nums text-[var(--fg)]/90">
                    {row[ci] ?? ''}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
})

/* ============================================================================
 * 11. ChatCnMath (`math.json`) — Deterministic LaTeX-to-Math Typography Renderer
 * ========================================================================== */

const LATEX_SYMBOLS: Readonly<Record<string, string>> = {
  alpha: 'α',
  beta: 'β',
  gamma: 'γ',
  delta: 'δ',
  epsilon: 'ε',
  theta: 'θ',
  lambda: 'λ',
  mu: 'μ',
  pi: 'π',
  sigma: 'σ',
  tau: 'τ',
  phi: 'φ',
  omega: 'ω',
  Gamma: 'Γ',
  Delta: 'Δ',
  Theta: 'Θ',
  Lambda: 'Λ',
  Pi: 'Π',
  Sigma: 'Σ',
  Omega: 'Ω',
  sum: '∑',
  prod: '∏',
  int: '∫',
  infty: '∞',
  partial: '∂',
  nabla: '∇',
  pm: '±',
  times: '×',
  cdot: '·',
  div: '÷',
  leq: '≤',
  le: '≤',
  geq: '≥',
  ge: '≥',
  neq: '≠',
  approx: '≈',
  equiv: '≡',
  rightarrow: '→',
  to: '→',
  leftarrow: '←',
  Rightarrow: '⇒',
  in: '∈',
  notin: '∉',
  subset: '⊂',
  subseteq: '⊆',
  forall: '∀',
  exists: '∃',
  sqrt: '√',
}

const SUP_DIGITS: Readonly<Record<string, string>> = {
  '0': '⁰',
  '1': '¹',
  '2': '²',
  '3': '³',
  '4': '⁴',
  '5': '⁵',
  '6': '⁶',
  '7': '⁷',
  '8': '⁸',
  '9': '⁹',
  '+': '⁺',
  '-': '⁻',
  n: 'ⁿ',
  i: 'ⁱ',
}

const SUB_DIGITS: Readonly<Record<string, string>> = {
  '0': '₀',
  '1': '₁',
  '2': '₂',
  '3': '₃',
  '4': '₄',
  '5': '₅',
  '6': '₆',
  '7': '₇',
  '8': '₈',
  '9': '₉',
  '+': '₊',
  '-': '₋',
  i: 'ᵢ',
  j: 'ⱼ',
  k: 'ₖ',
  n: 'ₙ',
}

function readBraced(src: string, start: number): { content: string; next: number } {
  if (src[start] !== '{') {
    return { content: src[start] || '', next: Math.min(src.length, start + 1) }
  }
  let depth = 0
  let i = start
  while (i < src.length) {
    if (src[i] === '{') depth += 1
    else if (src[i] === '}') {
      depth -= 1
      if (depth === 0) {
        return { content: src.slice(start + 1, i), next: i + 1 }
      }
    }
    i += 1
  }
  return { content: src.slice(start + 1), next: src.length }
}

function formatLatexDeterministic(input: string): string {
  let out = ''
  let i = 0
  const s = input.trim().replace(/^\$\$|\$\$$/g, '').trim()
  while (i < s.length) {
    const ch = s[i]
    if (ch === '\\') {
      let j = i + 1
      while (j < s.length && ((s[j] >= 'a' && s[j] <= 'z') || (s[j] >= 'A' && s[j] <= 'Z'))) {
        j += 1
      }
      const cmd = s.slice(i + 1, j)
      if (cmd === 'frac') {
        const num = readBraced(s, j)
        const den = readBraced(s, num.next)
        out += `(${formatLatexDeterministic(num.content)}) / (${formatLatexDeterministic(den.content)})`
        i = den.next
        continue
      }
      if (cmd === 'sqrt') {
        const body = readBraced(s, j)
        out += `√(${formatLatexDeterministic(body.content)})`
        i = body.next
        continue
      }
      if (cmd === 'text' || cmd === 'mathrm' || cmd === 'mathbf') {
        const body = readBraced(s, j)
        out += body.content
        i = body.next
        continue
      }
      if (cmd && LATEX_SYMBOLS[cmd]) {
        out += LATEX_SYMBOLS[cmd]
        i = j
        continue
      }
      out += cmd ? `\\${cmd}` : s[i + 1] || ''
      i = cmd ? j : i + 2
      continue
    }
    if (ch === '^' || ch === '_') {
      const table = ch === '^' ? SUP_DIGITS : SUB_DIGITS
      const arg = readBraced(s, i + 1)
      const mapped = [...arg.content].map((c) => table[c] ?? c).join('')
      out += mapped
      i = arg.next
      continue
    }
    if (ch === '{' || ch === '}') {
      i += 1
      continue
    }
    out += ch
    i += 1
  }
  return out
}

export const ChatCnMath = memo(function ChatCnMath({
  expression,
  inline = false,
  className,
}: {
  expression: string
  inline?: boolean
  className?: string
}) {
  const [showRaw, setShowRaw] = useState(false)
  const [copied, setCopied] = useState(false)
  const formatted = useMemo(() => formatLatexDeterministic(expression), [expression])

  if (inline) {
    return (
      <span
        data-slot="chatcn-math"
        className={cn(
          'rounded px-1 font-serif text-[1.02em] italic text-[var(--fg)]',
          className,
        )}
      >
        {formatted}
      </span>
    )
  }

  return (
    <div
      data-slot="chatcn-math"
      className={cn(
        'my-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--card)]/60 px-3 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5">
          <Sigma size={12} style={{ color: 'var(--accent)' }} />
          <span className="font-medium text-[var(--fg)]">Math</span>
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setShowRaw((v) => !v)}
            className="cursor-pointer rounded px-1.5 py-0.5 text-[10px] hover:bg-[var(--bg)] hover:text-[var(--fg)]"
          >
            {showRaw ? 'Rendered' : 'LaTeX'}
          </button>
          <button
            type="button"
            onClick={() => {
              if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(expression)
              setCopied(true)
              window.setTimeout(() => setCopied(false), 1200)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[10px] text-[var(--fg)]"
          >
            {copied ? <Check size={10} style={{ color: 'var(--accent)' }} /> : <Copy size={10} />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </div>
      <div className="overflow-x-auto px-4 py-4 text-center">
        {showRaw ? (
          <pre className="text-left font-mono text-[12px] text-[var(--muted)]">{expression}</pre>
        ) : (
          <div className="font-serif text-[18px] tracking-wide text-[var(--fg)]">{formatted}</div>
        )}
      </div>
    </div>
  )
})

/* ============================================================================
 * 12. ChatCnMermaid (`mermaid.json`) — Deterministic SVG Graph Renderer + Source
 * ========================================================================== */

interface MermaidEdge {
  fromId: string
  fromLabel: string
  toId: string
  toLabel: string
  edgeLabel?: string
}

function stripNodeLabel(token: string): { id: string; label: string } {
  const trimmed = token.trim()
  const bracketIdx = trimmed.search(/[\[\(\{]/)
  if (bracketIdx <= 0) return { id: trimmed, label: trimmed }
  const id = trimmed.slice(0, bracketIdx).trim()
  const rest = trimmed.slice(bracketIdx).replace(/^[\[\(\{"'`]+|[\]\)\}"'`]+$/g, '').trim()
  return { id, label: rest || id }
}

function parseMermaidGraph(code: string): { nodes: { id: string; label: string }[]; edges: MermaidEdge[] } {
  const nodeMap = new Map<string, string>()
  const edges: MermaidEdge[] = []
  const lines = code.split('\n').map((l) => l.trim()).filter((l) => l && !l.startsWith('%%'))

  for (const line of lines) {
    if (
      line.startsWith('graph ') ||
      line.startsWith('flowchart ') ||
      line.startsWith('sequenceDiagram') ||
      line.startsWith('stateDiagram')
    ) {
      continue
    }
    const arrows = ['-->', '==>', '-.->', '->', '->>']
    const arrow = arrows.find((a) => line.includes(a))
    if (!arrow) continue
    const idx = line.indexOf(arrow)
    const lhsRaw = line.slice(0, idx).trim()
    let rhsRaw = line.slice(idx + arrow.length).trim()
    let edgeLabel: string | undefined
    if (rhsRaw.startsWith('|')) {
      const endPipe = rhsRaw.indexOf('|', 1)
      if (endPipe > 1) {
        edgeLabel = rhsRaw.slice(1, endPipe).trim()
        rhsRaw = rhsRaw.slice(endPipe + 1).trim()
      }
    }
    const colonIdx = rhsRaw.indexOf(':')
    if (!edgeLabel && arrow.includes('>') && colonIdx > 0 && !rhsRaw.includes('[')) {
      edgeLabel = rhsRaw.slice(colonIdx + 1).trim()
      rhsRaw = rhsRaw.slice(0, colonIdx).trim()
    }
    const from = stripNodeLabel(lhsRaw)
    const to = stripNodeLabel(rhsRaw)
    if (!from.id || !to.id) continue
    if (!nodeMap.has(from.id) || from.label !== from.id) nodeMap.set(from.id, from.label)
    if (!nodeMap.has(to.id) || to.label !== to.id) nodeMap.set(to.id, to.label)
    edges.push({ fromId: from.id, fromLabel: from.label, toId: to.id, toLabel: to.label, edgeLabel })
  }

  return {
    nodes: Array.from(nodeMap.entries()).map(([id, label]) => ({ id, label })),
    edges,
  }
}

export const ChatCnMermaid = memo(function ChatCnMermaid({
  code,
  className,
}: {
  code: string
  className?: string
}) {
  const [tab, setTab] = useState<'diagram' | 'source'>('diagram')
  const [copied, setCopied] = useState(false)
  const parsed = useMemo(() => parseMermaidGraph(code), [code])

  const nodePositions = useMemo(() => {
    const pos = new Map<string, { x: number; y: number }>()
    const cols = Math.min(3, Math.max(1, parsed.nodes.length))
    parsed.nodes.forEach((n, idx) => {
      const col = idx % cols
      const row = Math.floor(idx / cols)
      pos.set(n.id, { x: 24 + col * 190, y: 24 + row * 82 })
    })
    return pos
  }, [parsed.nodes])

  const svgWidth = Math.max(360, Math.min(3, Math.max(1, parsed.nodes.length)) * 190 + 24)
  const svgHeight = Math.max(96, Math.ceil(parsed.nodes.length / 3) * 82 + 24)

  return (
    <div
      data-slot="chatcn-mermaid"
      className={cn(
        'my-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--card)]/60 px-3 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5">
          <Workflow size={12} style={{ color: 'var(--accent)' }} />
          <span className="font-medium text-[var(--fg)]">Mermaid Diagram</span>
          {parsed.nodes.length > 0 && <span>· {parsed.nodes.length} nodes</span>}
        </span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setTab('diagram')}
            className={cn(
              'cursor-pointer rounded px-2 py-0.5 text-[10px]',
              tab === 'diagram' ? 'bg-[var(--bg)] text-[var(--accent)]' : 'hover:text-[var(--fg)]',
            )}
          >
            Diagram
          </button>
          <button
            type="button"
            onClick={() => setTab('source')}
            className={cn(
              'cursor-pointer rounded px-2 py-0.5 text-[10px]',
              tab === 'source' ? 'bg-[var(--bg)] text-[var(--accent)]' : 'hover:text-[var(--fg)]',
            )}
          >
            Source
          </button>
          <button
            type="button"
            onClick={() => {
              if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(code)
              setCopied(true)
              window.setTimeout(() => setCopied(false), 1200)
            }}
            className="ml-1 inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[10px] text-[var(--fg)]"
          >
            {copied ? <Check size={10} style={{ color: 'var(--accent)' }} /> : <Copy size={10} />}
          </button>
        </div>
      </div>

      {tab === 'source' || parsed.nodes.length === 0 ? (
        <pre className="overflow-x-auto p-3 font-mono text-[11.5px] leading-relaxed text-[var(--fg)]/88">
          {code}
        </pre>
      ) : (
        <div className="overflow-x-auto p-3">
          <svg
            width={svgWidth}
            height={svgHeight}
            viewBox={`0 0 ${svgWidth} ${svgHeight}`}
            className="mx-auto block max-w-full"
          >
            <defs>
              <marker
                id="chatcn-arrow"
                viewBox="0 0 10 10"
                refX="8"
                refY="5"
                markerWidth="6"
                markerHeight="6"
                orient="auto-start-reverse"
              >
                <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--accent)" />
              </marker>
            </defs>
            {parsed.edges.map((e, idx) => {
              const from = nodePositions.get(e.fromId)
              const to = nodePositions.get(e.toId)
              if (!from || !to) return null
              const x1 = from.x + 74
              const y1 = from.y + 20
              const x2 = to.x + 74
              const y2 = to.y + 20
              const mx = (x1 + x2) / 2
              const my = (y1 + y2) / 2
              return (
                <g key={idx}>
                  <line
                    x1={x1}
                    y1={y1}
                    x2={x2}
                    y2={y2}
                    stroke="var(--border-strong)"
                    strokeWidth={1.5}
                    markerEnd="url(#chatcn-arrow)"
                  />
                  {e.edgeLabel && (
                    <text
                      x={mx}
                      y={my - 5}
                      textAnchor="middle"
                      fill="var(--muted)"
                      fontSize="9.5"
                      fontFamily="var(--font-mono)"
                    >
                      {e.edgeLabel.slice(0, 22)}
                    </text>
                  )}
                </g>
              )
            })}
            {parsed.nodes.map((n, idx) => {
              const p = nodePositions.get(n.id)
              if (!p) return null
              return (
                <g key={n.id}>
                  <rect
                    x={p.x}
                    y={p.y}
                    width={148}
                    height={40}
                    rx={9}
                    fill="var(--card)"
                    stroke={idx === 0 ? 'var(--accent)' : 'var(--border)'}
                    strokeWidth={idx === 0 ? 1.5 : 1}
                  />
                  <text
                    x={p.x + 74}
                    y={p.y + 24}
                    textAnchor="middle"
                    fill="var(--fg)"
                    fontSize="11"
                    fontFamily="var(--font-mono)"
                  >
                    {n.label.length > 18 ? `${n.label.slice(0, 17)}…` : n.label}
                  </text>
                </g>
              )
            })}
          </svg>
        </div>
      )}
    </div>
  )
})

/* ============================================================================
 * 13. ChatCnJsonViewer (`json-viewer.json`)
 * ========================================================================== */

function JsonTreeNode({
  name,
  value,
  depth,
  defaultExpanded,
}: {
  name?: string
  value: unknown
  depth: number
  defaultExpanded: boolean
}) {
  const isArray = Array.isArray(value)
  const isObject = value !== null && typeof value === 'object'
  const [open, setOpen] = useState(defaultExpanded || depth < 1)

  if (!isObject) {
    const rendered =
      typeof value === 'string'
        ? `"${value.length > 120 ? `${value.slice(0, 120)}…` : value}"`
        : String(value)
    return (
      <div className="flex items-baseline gap-1.5 py-0.5 font-mono text-[11.5px]">
        {name !== undefined && <span className="text-[var(--muted)]">{name}:</span>}
        <span
          style={{
            color:
              typeof value === 'number' || typeof value === 'boolean'
                ? 'var(--accent)'
                : 'var(--fg)',
          }}
        >
          {rendered}
        </span>
      </div>
    )
  }

  const entries = isArray
    ? (value as unknown[]).map((v, i) => [String(i), v] as const)
    : Object.entries(value as Record<string, unknown>)

  return (
    <div className="font-mono text-[11.5px]">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="inline-flex cursor-pointer items-center gap-1 py-0.5 text-left hover:text-[var(--accent)]"
      >
        {open ? (
          <ChevronDown size={11} className="text-[var(--muted)]" />
        ) : (
          <ChevronRight size={11} className="text-[var(--muted)]" />
        )}
        {name !== undefined && <span className="text-[var(--fg)]">{name}:</span>}
        <span className="text-[var(--muted)]">
          {isArray ? `[${entries.length}]` : `{${entries.length}}`}
        </span>
      </button>
      {open && (
        <div className="ml-3.5 border-l border-[var(--border)]/75 pl-2.5">
          {entries.slice(0, 40).map(([k, v]) => (
            <JsonTreeNode
              key={k}
              name={isArray ? undefined : k}
              value={v}
              depth={depth + 1}
              defaultExpanded={depth < 1}
            />
          ))}
          {entries.length > 40 && (
            <div className="py-0.5 text-[10.5px] text-[var(--muted)]">
              … {entries.length - 40} more items
            </div>
          )}
        </div>
      )}
    </div>
  )
}

export const ChatCnJsonViewer = memo(function ChatCnJsonViewer({
  data,
  title = 'JSON',
  className,
}: {
  data: unknown
  title?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const parsed = useMemo(() => {
    if (typeof data !== 'string') return data
    try {
      return JSON.parse(data)
    } catch {
      return null
    }
  }, [data])

  const rawJson = useMemo(() => {
    try {
      return typeof data === 'string' ? data : JSON.stringify(data, null, 2)
    } catch {
      return ''
    }
  }, [data])

  if (parsed === null || parsed === undefined) return null

  return (
    <div
      data-slot="chatcn-json-viewer"
      className={cn(
        'my-3 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--card)]/60 px-3 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5">
          <Sparkles size={11.5} style={{ color: 'var(--accent)' }} />
          <span className="font-medium text-[var(--fg)]">{title}</span>
        </span>
        <button
          type="button"
          onClick={() => {
            if (navigator.clipboard?.writeText) void navigator.clipboard.writeText(rawJson)
            setCopied(true)
            window.setTimeout(() => setCopied(false), 1200)
          }}
          className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 text-[10px] text-[var(--fg)]"
        >
          {copied ? <Check size={10} style={{ color: 'var(--accent)' }} /> : <Copy size={10} />}
          <span>{copied ? 'Copied' : 'Copy JSON'}</span>
        </button>
      </div>
      <div className="max-h-72 overflow-auto p-3">
        <JsonTreeNode value={parsed} depth={0} defaultExpanded />
      </div>
    </div>
  )
})

/* ============================================================================
 * 14. ChatCnAnsiOutput (`ansi-output.json`) — Deterministic Byte/State SGR Parser
 * ========================================================================== */

interface AnsiSpan {
  text: string
  bold: boolean
  dim: boolean
  italic: boolean
  underline: boolean
  tone: 'default' | 'accent' | 'destructive' | 'muted'
}

function parseAnsiDeterministic(input: string): AnsiSpan[] {
  const spans: AnsiSpan[] = []
  let bold = false
  let dim = false
  let italic = false
  let underline = false
  let tone: AnsiSpan['tone'] = 'default'
  let buf = ''
  let i = 0

  const flush = () => {
    if (!buf) return
    spans.push({ text: buf, bold, dim, italic, underline, tone })
    buf = ''
  }

  while (i < input.length) {
    if (input.charCodeAt(i) === 27 && input[i + 1] === '[') {
      let j = i + 2
      while (j < input.length && input[j] !== 'm' && j - i < 24) j += 1
      if (input[j] === 'm') {
        flush()
        const codes = input
          .slice(i + 2, j)
          .split(';')
          .map((c) => Number.parseInt(c || '0', 10))
        for (const code of codes) {
          if (code === 0) {
            bold = false
            dim = false
            italic = false
            underline = false
            tone = 'default'
          } else if (code === 1) bold = true
          else if (code === 2) dim = true
          else if (code === 3) italic = true
          else if (code === 4) underline = true
          else if (code === 22) {
            bold = false
            dim = false
          } else if (code === 31 || code === 91) tone = 'destructive'
          else if (code === 32 || code === 33 || code === 36 || code === 92 || code === 93 || code === 96) {
            tone = 'accent'
          } else if (code === 30 || code === 90) tone = 'muted'
          else if (code === 39) tone = 'default'
        }
        i = j + 1
        continue
      }
    }
    buf += input[i]
    i += 1
  }
  flush()
  return spans
}

export const ChatCnAnsiOutput = memo(function ChatCnAnsiOutput({
  text,
  className,
}: {
  text: string
  className?: string
}) {
  const spans = useMemo(() => parseAnsiDeterministic(text), [text])
  return (
    <pre
      data-slot="chatcn-ansi-output"
      className={cn(
        'overflow-x-auto whitespace-pre-wrap break-words font-mono text-[11.5px] leading-[1.55] text-[var(--fg)]/90',
        className,
      )}
    >
      {spans.map((span, idx) => (
        <span
          key={idx}
          className={cn(
            span.bold && 'font-semibold',
            span.dim && 'opacity-60',
            span.italic && 'italic',
            span.underline && 'underline',
          )}
          style={
            span.tone === 'accent'
              ? { color: 'var(--accent)' }
              : span.tone === 'destructive'
                ? { color: 'var(--destructive)' }
                : span.tone === 'muted'
                  ? { color: 'var(--muted)' }
                  : undefined
          }
        >
          {span.text}
        </span>
      ))}
    </pre>
  )
})
