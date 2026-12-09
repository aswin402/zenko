import { type KeyboardEvent } from 'react'
import { motion } from 'motion/react'
import {
  Brain,
  Clock,
  Cpu,
  EyeOff,
  Flame,
  Globe,
  Layers,
  MessageSquare,
  Search,
  Send,
  Zap,
} from 'lucide-react'
import { formatCompactTokens } from '@/lib/api'
import type { ReasoningEffort, ThinkingLevelDescriptor } from '@/lib/types'
import { cn } from '@/lib/utils'
import { UISTACKS_SPRING, useUiStacksReduce } from './chat-primitives'

const FOCUS_RING =
  'outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg)]'

// ─── 10. Connectors Strip ─────────────────────────────────────────────────────

export interface UiStacksConnectorItem {
  id: string
  label: string
  detail?: string
  kind: 'mcp' | 'search' | 'browser' | 'telegram' | 'lsp'
  active: boolean
}

const CONNECTOR_ICON = {
  mcp: Layers,
  search: Search,
  browser: Globe,
  telegram: Send,
  lsp: Cpu,
} as const

export function UiStacksConnectorsStrip({
  connectors,
  variant = 'uistacks_strip',
  onSelectConnector,
  className,
}: {
  connectors: readonly UiStacksConnectorItem[]
  variant?: 'uistacks_strip' | 'compact_dots' | 'minimal_count' | 'hidden'
  onSelectConnector?: (connector: UiStacksConnectorItem) => void
  className?: string
}) {
  if (variant === 'hidden' || connectors.length === 0) return null
  const activeCount = connectors.filter((c) => c.active).length

  if (variant === 'minimal_count') {
    return (
      <div data-uistacks="connectors-strip" className={cn('flex items-center gap-1.5', className)}>
        <button
          type="button"
          onClick={() => onSelectConnector?.(connectors[0])}
          className={cn(
            'inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/45 hover:text-[var(--fg)]',
            FOCUS_RING,
          )}
        >
          <span className="size-1.5 rounded-full bg-[var(--accent)]" />
          <span>{activeCount} connected</span>
        </button>
      </div>
    )
  }

  if (variant === 'compact_dots') {
    return (
      <div data-uistacks="connectors-strip" className={cn('flex flex-wrap items-center gap-2.5 px-1', className)}>
        {connectors.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => onSelectConnector?.(item)}
            className="inline-flex cursor-pointer items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <span
              className="size-1.5 rounded-full"
              style={{
                backgroundColor: item.active ? 'var(--accent)' : 'var(--border-strong)',
              }}
            />
            <span>{item.label}</span>
          </button>
        ))}
      </div>
    )
  }

  return (
    <div
      data-uistacks="connectors-strip"
      className={cn('flex flex-wrap items-center gap-1.5', className)}
      aria-label="Active workspace connectors"
    >
      {connectors.map((item) => {
        const Icon = CONNECTOR_ICON[item.kind]
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => onSelectConnector?.(item)}
            title={item.detail ? `${item.label} — ${item.detail}` : item.label}
            className={cn(
              'inline-flex h-6 max-w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-full border px-2 text-[10.5px] font-medium transition-colors',
              FOCUS_RING,
              item.active
                ? 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]/50'
                : 'border-[var(--border)]/60 bg-transparent text-[var(--muted)]/75 hover:border-[var(--border)] hover:text-[var(--fg)]',
            )}
          >
            <span
              className="size-1.5 shrink-0 rounded-full"
              style={{
                backgroundColor: item.active ? 'var(--accent)' : 'var(--muted)',
                opacity: item.active ? 1 : 0.45,
              }}
            />
            <Icon size={11} className={cn('shrink-0', item.active ? 'text-[var(--accent)]' : 'text-[var(--muted)]')} />
            <span className="truncate">{item.label}</span>
            {item.detail && (
              <span className="hidden font-mono text-[9.5px] text-[var(--muted)] sm:inline">
                {item.detail}
              </span>
            )}
          </button>
        )
      })}
    </div>
  )
}

// ─── 11. Context Meter ────────────────────────────────────────────────────────

export function UiStacksContextMeter({
  used,
  limit,
  compactAt = 0.85,
  chrome = 'bordered_filled',
  className,
}: {
  used: number
  limit: number
  compactAt?: number
  chrome?: 'bordered_filled' | 'border_only' | 'background_only' | 'minimal_bare'
  className?: string
}) {
  const safeLimit = Math.max(1, limit)
  const ratio = Math.min(1, Math.max(0, used / safeLimit))
  const pct = Math.round(ratio * 100)
  const blocks = 8
  const filledBlocks = Math.max(used > 0 ? 1 : 0, Math.round(ratio * blocks))
  const isNearCompact = ratio >= compactAt

  const chromeClass =
    chrome === 'minimal_bare'
      ? 'border-transparent bg-transparent px-1 py-0.5'
      : chrome === 'border_only'
        ? 'border border-[var(--border)] bg-transparent px-2 py-1'
        : chrome === 'background_only'
          ? 'border border-transparent bg-[var(--card)] px-2 py-1'
          : 'border border-[var(--border)] bg-[var(--card)]/90 px-2 py-1'

  return (
    <span
      data-uistacks="context-meter"
      className={cn(
        'inline-flex cursor-pointer items-center gap-2 rounded-full font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
        chromeClass,
        className,
      )}
    >
      <span className="inline-flex items-center gap-[2px]" aria-hidden="true">
        {Array.from({ length: blocks }).map((_, idx) => {
          const lit = idx < filledBlocks
          const markThreshold = idx === Math.floor(compactAt * blocks)
          return (
            <span
              key={idx}
              className="h-2.5 w-[3px] rounded-full transition-colors"
              style={{
                backgroundColor: lit
                  ? isNearCompact
                    ? 'var(--destructive)'
                    : 'var(--accent)'
                  : markThreshold
                    ? 'var(--muted)'
                    : 'var(--border)',
                opacity: lit ? 0.55 + (idx / blocks) * 0.45 : markThreshold ? 0.5 : 0.7,
              }}
            />
          )
        })}
      </span>
      <span className="tabular-nums text-[var(--fg)]">{pct}%</span>
      <span className="hidden tabular-nums opacity-75 sm:inline">
        {formatCompactTokens(used)}/{formatCompactTokens(safeLimit)}
      </span>
    </span>
  )
}

// ─── 12. Effort Slider (Model Thinking Mode) ──────────────────────────────────

export function UiStacksEffortSlider({
  levels,
  value,
  onChange,
  compact = false,
  className,
  innerClassName,
}: {
  levels: readonly ThinkingLevelDescriptor[]
  value: ReasoningEffort | null
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void
  compact?: boolean
  className?: string
  innerClassName?: string
}) {
  const reduce = useUiStacksReduce()
  const activeId = value ?? 'auto'
  const currentIndex = Math.max(
    0,
    levels.findIndex((l) => l.id === activeId),
  )
  const current = levels[currentIndex] || levels[0]
  const maxIndex = Math.max(1, levels.length - 1)
  const fillPct = (currentIndex / maxIndex) * 100

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
      e.preventDefault()
      const next = levels[Math.min(maxIndex, currentIndex + 1)]
      if (next) void onChange?.(next.effort)
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
      e.preventDefault()
      const prev = levels[Math.max(0, currentIndex - 1)]
      if (prev) void onChange?.(prev.effort)
    }
  }

  return (
    <div
      className={cn(
        'flex flex-col gap-2',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 px-0.5">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Brain size={11.5} style={{ color: value ? 'var(--accent)' : 'var(--muted)' }} />
          <span>Effort Slider</span>
        </span>
        <span className="truncate font-mono text-[10px] text-[var(--muted)]">
          <span className="font-semibold text-[var(--accent)]">{current.label}</span>
          {!compact && <span className="opacity-75"> · {current.tagline}</span>}
        </span>
      </div>

      <div
        role="slider"
        tabIndex={0}
        aria-label="Model thinking effort"
        aria-valuemin={0}
        aria-valuemax={maxIndex}
        aria-valuenow={currentIndex}
        aria-valuetext={current.label}
        onKeyDown={handleKeyDown}
        className={cn(
          'relative rounded-[12px] border border-[var(--border)] bg-[var(--bg)]/80 px-3 py-2.5',
          FOCUS_RING,
          innerClassName,
        )}
      >
        <div className="relative h-5 flex items-center">
          <div className="h-1.5 w-full rounded-full bg-[var(--border)]" />
          <motion.div
            className="absolute left-0 h-1.5 rounded-full bg-[var(--accent)]"
            initial={false}
            animate={{ width: `${fillPct}%` }}
            transition={reduce ? { duration: 0 } : UISTACKS_SPRING}
          />
          <motion.span
            className="pointer-events-none absolute top-1/2 size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-[var(--accent)] bg-[var(--surface)] shadow-[0_2px_10px_rgba(0,0,0,0.35)]"
            initial={false}
            animate={{ left: `${fillPct}%` }}
            transition={reduce ? { duration: 0 } : UISTACKS_SPRING}
          />
          <div className="absolute inset-0 flex items-center justify-between">
            {levels.map((lvl, idx) => {
              const selected = idx === currentIndex
              return (
                <button
                  key={lvl.id}
                  type="button"
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => onChange?.(lvl.effort)}
                  aria-label={`Set thinking effort to ${lvl.label}`}
                  className="grid size-5 cursor-pointer place-items-center"
                >
                  <span
                    className={cn(
                      'size-1.5 rounded-full transition-opacity',
                      selected ? 'opacity-0' : idx < currentIndex ? 'bg-[var(--primary-fg)]/70' : 'bg-[var(--muted)]/55',
                    )}
                  />
                </button>
              )
            })}
          </div>
        </div>

        <div className="mt-1.5 flex items-center justify-between gap-1">
          {levels.map((lvl, idx) => {
            const selected = idx === currentIndex
            return (
              <button
                key={lvl.id}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => onChange?.(lvl.effort)}
                className={cn(
                  'cursor-pointer font-mono text-[10px] transition-colors',
                  selected ? 'font-semibold text-[var(--accent)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {lvl.short_label}
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
}

// ─── 13. Effort Heat (Model Thinking Mode) ────────────────────────────────────

const HEAT_LEVEL_OPACITY = [0.22, 0.4, 0.62, 0.82, 1] as const

export function UiStacksEffortHeat({
  levels,
  value,
  onChange,
  compact = false,
  className,
  innerClassName,
}: {
  levels: readonly ThinkingLevelDescriptor[]
  value: ReasoningEffort | null
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void
  compact?: boolean
  className?: string
  innerClassName?: string
}) {
  const activeId = value ?? 'auto'
  const currentIndex = Math.max(
    0,
    levels.findIndex((l) => l.id === activeId),
  )
  const current = levels[currentIndex] || levels[0]

  return (
    <div
      className={cn(
        'flex flex-col gap-2',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 px-0.5">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Flame size={11.5} style={{ color: 'var(--accent)' }} />
          <span>Effort Heat</span>
        </span>
        <span className="truncate font-mono text-[10px] text-[var(--muted)]">
          <span className="font-semibold text-[var(--accent)]">{current.label}</span>
          {!compact && <span className="opacity-75"> · {current.tagline}</span>}
        </span>
      </div>

      <div className={cn('grid grid-cols-5 gap-1.5', innerClassName)}>
        {levels.map((lvl, idx) => {
          const lit = idx <= currentIndex
          const selected = idx === currentIndex
          const intensity = HEAT_LEVEL_OPACITY[Math.min(idx, HEAT_LEVEL_OPACITY.length - 1)]
          return (
            <button
              key={lvl.id}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onChange?.(lvl.effort)}
              title={`${lvl.label} — ${lvl.tagline}`}
              className={cn(
                'group flex cursor-pointer flex-col items-center gap-1.5 rounded-[10px] border p-1.5 transition-all',
                FOCUS_RING,
                selected
                  ? 'border-[var(--accent)]/70 bg-[var(--card)] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_30%,transparent)]'
                  : 'border-[var(--border)] bg-[var(--bg)]/75 hover:border-[var(--border-strong)]',
              )}
            >
              <span className="grid w-full grid-cols-3 gap-[2px]" aria-hidden="true">
                {[0, 1, 2].map((cell) => {
                  const cellLit = lit && (idx > 0 || cell === 1)
                  return (
                    <span
                      key={cell}
                      className="h-2 rounded-[3px] transition-all"
                      style={{
                        backgroundColor: cellLit ? 'var(--accent)' : 'var(--border)',
                        opacity: cellLit ? Math.min(1, intensity - (2 - cell) * 0.08) : 0.45,
                      }}
                    />
                  )
                })}
              </span>
              <span
                className={cn(
                  'truncate font-mono text-[10px] leading-none',
                  selected ? 'font-semibold text-[var(--fg)]' : 'text-[var(--muted)] group-hover:text-[var(--fg)]',
                )}
              >
                {lvl.short_label}
              </span>
            </button>
          )
        })}
      </div>
    </div>
  )
}

// ─── 14. Chat Mode Toggle (Saved Session <-> Temporary Chat) ──────────────────

export function UiStacksChatModeToggle({
  isTemporary,
  onToggle,
  style = 'uistacks_toggle',
  disabled = false,
  className,
}: {
  isTemporary: boolean
  onToggle: (nextTemporary: boolean) => void
  style?: 'uistacks_toggle' | 'pill_switch' | 'minimal_icon' | 'hidden'
  disabled?: boolean
  className?: string
}) {
  const reduce = useUiStacksReduce()
  if (style === 'hidden') return null

  if (style === 'minimal_icon') {
    return (
      <button
        type="button"
        data-uistacks="chat-mode-toggle"
        disabled={disabled}
        onClick={() => onToggle(!isTemporary)}
        aria-pressed={isTemporary}
        title={isTemporary ? 'Temporary Chat active (not saved to sidebar)' : 'Switch to Temporary Chat'}
        className={cn(
          'inline-flex size-7 cursor-pointer items-center justify-center rounded-full border transition-colors disabled:opacity-50',
          FOCUS_RING,
          isTemporary
            ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--accent)]'
            : 'border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
          className,
        )}
      >
        {isTemporary ? <EyeOff size={13} /> : <Clock size={13} />}
      </button>
    )
  }

  if (style === 'pill_switch') {
    return (
      <button
        type="button"
        data-uistacks="chat-mode-toggle"
        disabled={disabled}
        onClick={() => onToggle(!isTemporary)}
        aria-pressed={isTemporary}
        className={cn(
          'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[11px] font-medium transition-colors disabled:opacity-50',
          FOCUS_RING,
          isTemporary
            ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--accent)]'
            : 'border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
          className,
        )}
      >
        {isTemporary ? <EyeOff size={12} /> : <Zap size={12} />}
        <span>{isTemporary ? 'Temporary' : 'Temp Chat'}</span>
      </button>
    )
  }

  return (
    <div
      role="group"
      data-uistacks="chat-mode-toggle"
      aria-label="Chat persistence mode"
      className={cn(
        'relative inline-flex h-7 items-center rounded-full border border-[var(--border)] bg-[var(--bg)] p-0.5',
        className,
      )}
    >
      {[
        { key: 'saved', temp: false, label: 'Chat', Icon: MessageSquare },
        { key: 'temp', temp: true, label: 'Temp', Icon: EyeOff },
      ].map(({ key, temp, label, Icon }) => {
        const active = isTemporary === temp
        return (
          <button
            key={key}
            type="button"
            disabled={disabled}
            aria-pressed={active}
            onClick={() => onToggle(temp)}
            className={cn(
              'relative z-10 inline-flex h-6 cursor-pointer items-center gap-1 rounded-full px-2 text-[10.5px] font-medium transition-colors disabled:opacity-50',
              FOCUS_RING,
              active ? 'text-[var(--fg)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {active && (
              <motion.span
                layoutId="uistacks-chat-mode-pill"
                transition={reduce ? { duration: 0 } : UISTACKS_SPRING}
                className="absolute inset-0 -z-10 rounded-full border"
                style={{
                  borderColor: temp
                    ? 'color-mix(in srgb, var(--accent) 55%, var(--border))'
                    : 'var(--border)',
                  backgroundColor: temp
                    ? 'color-mix(in srgb, var(--accent) 16%, var(--card))'
                    : 'var(--card)',
                }}
              />
            )}
            <Icon size={11} style={active && temp ? { color: 'var(--accent)' } : undefined} />
            <span>{label}</span>
          </button>
        )
      })}
    </div>
  )
}
