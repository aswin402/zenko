'use client'

/**
 * Official shadcn/ui AI Elements (`elements.ai-sdk.dev`) — Shimmer, Chain of Thought,
 * Sources, Suggestions, Context Gauge, and Checkpoint — adapted strictly to Zenko's
 * 60/30/10 CSS theme tokens with zero extra npm dependencies.
 */
import { memo, useMemo, useState, type CSSProperties, type ReactNode } from 'react'
import { motion } from 'motion/react'
import {
  BookOpen,
  Bookmark,
  Brain,
  Check,
  ChevronDown,
  Circle,
  RotateCcw,
  Search,
} from 'lucide-react'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { cn } from '@/lib/utils'
import { SiteFavicon } from '@/components/ui/SiteFavicon'

/* ── 1. AI Elements Shimmer (`ai-elements/shimmer.tsx`) ──────────────────── */

export const AiElementsShimmer = memo(function AiElementsShimmer({
  children,
  duration = 2,
  spread = 2,
  className,
}: {
  children: string
  duration?: number
  spread?: number
  className?: string
}) {
  const dynamicSpread = useMemo(() => (children?.length ?? 0) * spread, [children, spread])

  return (
    <motion.span
      data-slot="ai-elements-shimmer"
      animate={{ backgroundPosition: '0% center' }}
      initial={{ backgroundPosition: '100% center' }}
      transition={{ duration, ease: 'linear', repeat: Number.POSITIVE_INFINITY }}
      className={cn(
        'relative inline-block bg-[length:250%_100%,auto] bg-clip-text text-[13.5px] font-medium text-transparent [background-repeat:no-repeat,padding-box]',
        className,
      )}
      style={
        {
          '--spread': `${dynamicSpread}px`,
          backgroundImage:
            'linear-gradient(90deg, transparent calc(50% - var(--spread)), var(--fg), transparent calc(50% + var(--spread))), linear-gradient(var(--muted), var(--muted))',
        } as CSSProperties
      }
    >
      {children}
    </motion.span>
  )
})

/* ── 2. AI Elements Chain of Thought (`ai-elements/chain-of-thought.tsx`) ── */

export interface AiElementsCotStep {
  id: string
  label: string
  description?: string
  status?: 'complete' | 'active' | 'pending'
  badges?: readonly string[]
  kind?: 'search' | 'thought' | 'action'
}

export const AiElementsChainOfThought = memo(function AiElementsChainOfThought({
  title = 'Chain of Thought',
  durationLabel,
  steps,
  defaultOpen = true,
  className,
}: {
  title?: string
  durationLabel?: string
  steps: readonly AiElementsCotStep[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)

  return (
    <div
      data-slot="ai-elements-cot"
      className={cn('not-prose w-full space-y-2.5 text-[13px]', className)}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="inline-flex cursor-pointer items-center gap-2 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        <Brain className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="font-medium text-[var(--fg)]/90">{title}</span>
        {durationLabel ? (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {durationLabel}
          </span>
        ) : null}
        <ChevronDown
          className={cn('size-3.5 transition-transform duration-150', open ? 'rotate-180' : '')}
        />
      </button>

      {open ? (
        <div className="space-y-3 pl-1">
          {steps.map((step, idx) => {
            const isLast = idx === steps.length - 1
            const st = step.status || 'complete'
            const StepIcon = step.kind === 'search' ? Search : Circle
            return (
              <div
                key={step.id}
                className={cn(
                  'flex gap-2.5 text-[13px]',
                  st === 'complete'
                    ? 'text-[var(--muted)]'
                    : st === 'active'
                      ? 'text-[var(--fg)]'
                      : 'text-[var(--muted)]/55',
                )}
              >
                <div className="relative mt-0.5 flex flex-col items-center">
                  <StepIcon
                    className={cn(
                      'size-4 shrink-0',
                      st === 'active' ? 'text-[var(--accent)] animate-pulse' : 'text-[var(--muted)]',
                    )}
                  />
                  {!isLast ? (
                    <span className="mt-1 w-px flex-1 bg-[var(--border-strong)]/70" />
                  ) : null}
                </div>
                <div className="min-w-0 flex-1 space-y-1.5 pb-1">
                  <div className="leading-snug text-[var(--fg)]/90">{step.label}</div>
                  {step.description ? (
                    <div className="text-[12px] leading-relaxed text-[var(--muted)]">
                      {step.description}
                    </div>
                  ) : null}
                  {step.badges && step.badges.length > 0 ? (
                    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                      {step.badges.map((b) => (
                        <span
                          key={b}
                          className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)]/85"
                        >
                          {b}
                        </span>
                      ))}
                    </div>
                  ) : null}
                </div>
              </div>
            )
          })}
        </div>
      ) : null}
    </div>
  )
})

/* ── 3. AI Elements Sources (`ai-elements/sources.tsx`) ──────────────────── */

export interface AiElementsSourceItem {
  id?: string
  url: string
  title?: string
  domain?: string
}

export const AiElementsSources = memo(function AiElementsSources({
  sources,
  defaultOpen = false,
  className,
}: {
  sources: readonly AiElementsSourceItem[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  if (sources.length === 0) return null

  return (
    <div data-slot="ai-elements-sources" className="not-prose text-xs text-[var(--accent)]">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className={cn(
          'inline-flex cursor-pointer items-center gap-2 rounded-full border border-transparent px-2 py-1 font-medium text-[var(--accent)] transition-opacity hover:opacity-85',
          className,
        )}
      >
        <span className="flex -space-x-1">
          {sources.slice(0, 3).map((src) => (
            <SiteFavicon
              key={src.id || src.url}
              url={src.url}
              domain={src.domain}
              size={16}
              className="border border-[var(--bg)]"
            />
          ))}
        </span>
        <span>
          Used {sources.length} {sources.length === 1 ? 'source' : 'sources'}
        </span>
        <ChevronDown className={cn('size-3.5 transition-transform', open && 'rotate-180')} />
      </button>
      {open ? (
        <div className="mt-2 flex flex-col gap-1.5 pl-0.5">
          {sources.map((src) => (
            <a
              key={src.id || src.url}
              href={src.url}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-2 text-[var(--fg)]/88 transition-colors hover:text-[var(--accent)]"
            >
              <SiteFavicon url={src.url} domain={src.domain} size={15} />
              <span className="truncate font-medium">{src.title || src.url}</span>
              {src.domain ? (
                <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">
                  {src.domain}
                </span>
              ) : null}
            </a>
          ))}
        </div>
      ) : null}
    </div>
  )
})

/* ── 4. AI Elements Suggestions (`ai-elements/suggestion.tsx`) ───────────── */

export const AiElementsSuggestions = memo(function AiElementsSuggestions({
  items,
  onSelect,
  className,
}: {
  items: readonly string[]
  onSelect?: (prompt: string) => void
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-suggestions"
      className={cn('flex w-full flex-wrap items-center gap-2', className)}
    >
      {items.map((item) => (
        <button
          key={item}
          type="button"
          onClick={() => onSelect?.(item)}
          className="cursor-pointer rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-1.5 text-[12.5px] text-[var(--fg)]/90 transition-colors hover:border-[var(--accent)]/60 hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          {item}
        </button>
      ))}
    </div>
  )
})

/* ── 5. AI Elements Context Gauge (`ai-elements/context.tsx`) ────────────── */

export interface AiElementsContextSegment {
  key: string
  label: string
  tokens: number
}

export const AiElementsContext = memo(function AiElementsContext({
  usedTokens,
  maxTokens,
  model,
  segments = [],
  className,
  panelClassName,
}: {
  usedTokens: number
  maxTokens: number
  model?: string
  segments?: readonly AiElementsContextSegment[]
  className?: string
  panelClassName?: string
}) {
  const pct = maxTokens > 0 ? Math.min(1, Math.max(0, usedTokens / maxTokens)) : 0
  const pctLabel = `${(pct * 100).toFixed(1)}%`
  const r = 7.5
  const circ = 2 * Math.PI * r
  const offset = circ * (1 - pct)

  const formatTok = (n: number) =>
    n >= 1000 ? `${(n / 1000).toFixed(n >= 10000 ? 0 : 1)}k` : String(n)

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-slot="ai-elements-context"
          className={cn(
            'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2.5 text-[12px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
            className,
          )}
        >
          <span className="font-mono text-[11px] tabular-nums">{pctLabel}</span>
          <svg width="18" height="18" viewBox="0 0 20 20" aria-hidden="true">
            <circle
              cx="10"
              cy="10"
              r={r}
              fill="none"
              stroke="var(--border-strong)"
              strokeWidth="2"
              opacity="0.45"
            />
            <circle
              cx="10"
              cy="10"
              r={r}
              fill="none"
              stroke="var(--accent)"
              strokeWidth="2"
              strokeDasharray={circ}
              strokeDashoffset={offset}
              strokeLinecap="round"
              transform="rotate(-90 10 10)"
            />
          </svg>
        </button>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className={cn(
          'w-64 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-3 text-xs shadow-xl',
          panelClassName,
        )}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)]/70 pb-2">
          <span className="font-medium text-[var(--fg)]">{pctLabel} used</span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {formatTok(usedTokens)} / {formatTok(maxTokens)}
          </span>
        </div>
        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-[var(--border)]/70">
          <div
            className="h-full rounded-full bg-[var(--accent)] transition-all"
            style={{ width: `${Math.round(pct * 100)}%` }}
          />
        </div>
        {segments.length > 0 ? (
          <div className="mt-2.5 space-y-1.5">
            {segments.map((seg) => (
              <div key={seg.key} className="flex items-center justify-between text-[11.5px]">
                <span className="text-[var(--muted)]">{seg.label}</span>
                <span className="font-mono tabular-nums text-[var(--fg)]">
                  {formatTok(seg.tokens)}
                </span>
              </div>
            ))}
          </div>
        ) : null}
        {model ? (
          <div className="mt-2.5 border-t border-[var(--border)]/60 pt-2 font-mono text-[10.5px] text-[var(--muted)]">
            {model}
          </div>
        ) : null}
      </PopoverContent>
    </Popover>
  )
})

/* ── 6. AI Elements Checkpoint (`ai-elements/checkpoint.tsx`) ────────────── */

export const AiElementsCheckpoint = memo(function AiElementsCheckpoint({
  label = 'Checkpoint',
  time,
  onRestore,
  className,
}: {
  label?: string
  time?: string
  onRestore?: () => void
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-checkpoint"
      className={cn('flex items-center gap-2.5 text-xs text-[var(--muted)]', className)}
    >
      <Bookmark className="size-3.5 shrink-0 text-[var(--accent)]" />
      <span className="truncate font-medium text-[var(--fg)]/85">{label}</span>
      {time ? <span className="shrink-0 font-mono text-[11px]">{time}</span> : null}
      <span className="h-px flex-1 bg-[var(--border)]" />
      {onRestore ? (
        <button
          type="button"
          onClick={onRestore}
          className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] text-[var(--fg)]/85 transition-colors hover:border-[var(--accent)] hover:text-[var(--fg)]"
        >
          <RotateCcw className="size-3" />
          <span>Restore</span>
        </button>
      ) : null}
    </div>
  )
})

export function StatusDot({ done }: { done: boolean }) {
  return done ? (
    <Check className="size-3 text-[var(--accent)]" />
  ) : (
    <Circle className="size-2.5 text-[var(--muted)]" />
  )
}

export type { ReactNode }
