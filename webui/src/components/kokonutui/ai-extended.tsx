'use client'

import { useEffect, useMemo, useRef, useState } from 'react'
import {
  Brain,
  Check,
  ChevronDown,
  ChevronRight,
  Circle,
  Copy,
  ListChecks,
  Loader2,
  Search,
  Sparkles,
  Terminal,
} from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { cn } from '@/lib/utils'

/**
 * KokonutUI Extended AI Primitives (`@kokonutui/*`):
 * - `KokonutReasoning` (`ai-reasoning`)
 * - `KokonutPlan` (`ai-plan`)
 * - `KokonutTodo` (`ai-todo`)
 * - `KokonutTerminal` (`ai-terminal`)
 * - `KokonutModelSelector` (`ai-model-selector`)
 *
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens with zero hardcoded hex colors.
 */

const EASE_OUT = [0.23, 1, 0.32, 1] as const

export function KokonutReasoning({
  title = 'Thought process',
  content,
  durationLabel,
  streaming = false,
  defaultOpen = false,
  autoOpenOnStream = true,
  open: controlledOpen,
  onOpenChange,
  className,
}: {
  title?: string
  content: string
  durationLabel?: string
  streaming?: boolean
  defaultOpen?: boolean
  autoOpenOnStream?: boolean
  open?: boolean
  onOpenChange?: (open: boolean) => void
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const scrollRef = useRef<HTMLDivElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)
  const [localOpen, setLocalOpen] = useState(defaultOpen || (autoOpenOnStream && streaming))
  const isOpen =
    controlledOpen !== undefined
      ? controlledOpen
      : (autoOpenOnStream && streaming) || localOpen

  useEffect(() => {
    if (!isOpen || !streaming) return
    const el = scrollRef.current
    if (!el || !pinnedRef.current) return
    el.scrollTop = el.scrollHeight
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight
      }
    })
    return () => window.cancelAnimationFrame(raf)
  }, [content, isOpen, streaming])

  useEffect(() => {
    if (!isOpen || !streaming || typeof ResizeObserver === 'undefined') return
    const inner = contentRef.current
    if (!inner) return
    const ro = new ResizeObserver(() => {
      const el = scrollRef.current
      if (el && pinnedRef.current) {
        el.scrollTop = el.scrollHeight
      }
    })
    ro.observe(inner)
    return () => ro.disconnect()
  }, [isOpen, streaming])

  return (
    <div
      data-slot="kokonut-reasoning"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/80',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => {
          const next = !isOpen
          if (controlledOpen === undefined) {
            if (!streaming || !autoOpenOnStream) setLocalOpen(next)
          }
          onOpenChange?.(next)
        }}
        aria-expanded={isOpen}
        className="flex w-full cursor-pointer items-center gap-2 px-3 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]/70"
      >
        <span
          className="flex size-5 shrink-0 items-center justify-center rounded-md"
          style={{
            color: 'var(--accent)',
            backgroundColor: 'color-mix(in srgb, var(--accent) 13%, var(--card))',
          }}
        >
          <Brain className={cn('size-3', streaming && 'animate-pulse')} />
        </span>
        <span className="font-medium text-[var(--fg)]">
          {streaming ? 'Reasoning…' : title}
        </span>
        {durationLabel ? (
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {durationLabel}
          </span>
        ) : null}
        <ChevronRight
          className={cn(
            'ml-auto size-3.5 text-[var(--muted)] transition-transform duration-200',
            isOpen && 'rotate-90',
          )}
        />
      </button>

      <AnimatePresence initial={false}>
        {isOpen && content.trim() ? (
          <motion.div
            initial={reduce ? false : { height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={reduce ? { opacity: 0 } : { height: 0, opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.22, ease: EASE_OUT }}
            className="overflow-hidden border-t border-[var(--border)]/60"
          >
            <div className="px-3.5 py-2.5">
              <div
                ref={scrollRef}
                onScroll={() => {
                  const el = scrollRef.current
                  if (!el) return
                  pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 28
                }}
                className="scrollbar-hide overflow-y-auto border-l-2 border-[var(--accent)]/45 pl-3 text-[12.5px] leading-relaxed whitespace-pre-wrap text-[var(--muted)]"
                style={{ maxHeight: streaming ? 140 : 220 }}
              >
                <div ref={contentRef} className="min-w-0">
                  {content}
                </div>
              </div>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

export interface KokonutPlanStep {
  id: string
  title: string
  detail?: string
  status: 'done' | 'running' | 'pending'
}

export function KokonutPlan({
  title = 'Execution Plan',
  subtitle,
  steps,
  defaultOpen = true,
  className,
}: {
  title?: string
  subtitle?: string
  steps: readonly KokonutPlanStep[]
  defaultOpen?: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const [open, setOpen] = useState(defaultOpen)
  const doneCount = steps.filter((s) => s.status === 'done').length
  const pct = steps.length > 0 ? Math.round((doneCount / steps.length) * 100) : 0

  return (
    <div
      data-slot="kokonut-plan"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center gap-2.5 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/70"
      >
        <Sparkles className="size-3.5 shrink-0 text-[var(--accent)]" />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-semibold text-[var(--fg)]">{title}</div>
          {subtitle ? (
            <div className="truncate text-[11px] text-[var(--muted)]">{subtitle}</div>
          ) : null}
        </div>
        <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]">
          {doneCount}/{steps.length}
        </span>
        <ChevronDown
          className={cn(
            'size-3.5 shrink-0 text-[var(--muted)] transition-transform duration-200',
            open && 'rotate-180',
          )}
        />
      </button>

      <div className="h-[2px] w-full bg-[var(--border)]/60">
        <motion.div
          className="h-full bg-[var(--accent)]"
          initial={false}
          animate={{ width: `${pct}%` }}
          transition={{ duration: reduce ? 0 : 0.35, ease: EASE_OUT }}
        />
      </div>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.ol
            initial={reduce ? false : { height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={reduce ? { opacity: 0 } : { height: 0, opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.22, ease: EASE_OUT }}
            className="flex flex-col gap-1 overflow-hidden p-2.5"
          >
            {steps.map((step, idx) => (
              <li
                key={step.id}
                className="flex items-start gap-2.5 rounded-lg px-2 py-1.5 text-[12.5px]"
              >
                <span
                  className={cn(
                    'mt-0.5 flex size-4.5 shrink-0 items-center justify-center rounded-full font-mono text-[10px] font-semibold',
                    step.status === 'done'
                      ? 'bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] text-[var(--accent)]'
                      : step.status === 'running'
                        ? 'border border-[var(--accent)] text-[var(--accent)]'
                        : 'border border-[var(--border)] text-[var(--muted)]',
                  )}
                >
                  {step.status === 'done' ? (
                    <Check className="size-2.5" strokeWidth={2.6} />
                  ) : step.status === 'running' ? (
                    <Loader2 className="size-2.5 animate-spin" />
                  ) : (
                    idx + 1
                  )}
                </span>
                <div className="min-w-0 flex-1">
                  <div
                    className={cn(
                      'leading-snug',
                      step.status === 'done'
                        ? 'text-[var(--muted)]'
                        : step.status === 'running'
                          ? 'font-medium text-[var(--fg)]'
                          : 'text-[var(--fg)]/80',
                    )}
                  >
                    {step.title}
                  </div>
                  {step.detail ? (
                    <div className="mt-0.5 text-[11px] text-[var(--muted)]">{step.detail}</div>
                  ) : null}
                </div>
              </li>
            ))}
          </motion.ol>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

export interface KokonutTodoItem {
  id: string
  label: string
  status: 'done' | 'running' | 'pending'
}

export function KokonutTodo({
  title = 'Session Todos',
  items,
  className,
}: {
  title?: string
  items: readonly KokonutTodoItem[]
  className?: string
}) {
  const doneCount = items.filter((i) => i.status === 'done').length
  return (
    <div
      data-slot="kokonut-todo"
      className={cn(
        'w-full rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85 p-3',
        className,
      )}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--fg)]">
          <ListChecks className="size-3.5 text-[var(--accent)]" />
          <span>{title}</span>
        </span>
        <span className="rounded-full bg-[var(--card)] px-2 py-0.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {doneCount} of {items.length} done
        </span>
      </div>
      <ul className="flex flex-col gap-1">
        {items.map((item) => (
          <li
            key={item.id}
            className="flex items-center gap-2 rounded-md px-1.5 py-1 text-[12px]"
          >
            {item.status === 'done' ? (
              <Check className="size-3.5 shrink-0 text-[var(--accent)]" />
            ) : item.status === 'running' ? (
              <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
            ) : (
              <Circle className="size-3 shrink-0 text-[var(--muted)]/55" />
            )}
            <span
              className={cn(
                'min-w-0 flex-1 truncate',
                item.status === 'done'
                  ? 'text-[var(--muted)] line-through'
                  : item.status === 'running'
                    ? 'font-medium text-[var(--fg)]'
                    : 'text-[var(--fg)]/80',
              )}
            >
              {item.label}
            </span>
          </li>
        ))}
      </ul>
    </div>
  )
}

export function KokonutTerminal({
  command,
  cwd = '~/workspace',
  output,
  exitCode = 0,
  durationLabel,
  className,
}: {
  command: string
  cwd?: string
  output: string
  exitCode?: number
  durationLabel?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const ok = exitCode === 0

  const copy = () => {
    navigator.clipboard?.writeText(command).catch(() => {})
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }

  return (
    <div
      data-slot="kokonut-terminal"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg)] font-mono',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)]/80 bg-[var(--surface)] px-3 py-2 text-[11px]">
        <div className="flex min-w-0 items-center gap-2">
          <Terminal className="size-3.5 shrink-0 text-[var(--accent)]" />
          <span className="truncate text-[var(--muted)]">{cwd}</span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {durationLabel ? (
            <span className="tabular-nums text-[var(--muted)]">{durationLabel}</span>
          ) : null}
          <span
            className="rounded-full px-2 py-0.5 text-[10px] font-medium"
            style={{
              color: ok ? 'var(--success)' : 'var(--destructive)',
              backgroundColor: ok
                ? 'color-mix(in srgb, var(--success) 13%, transparent)'
                : 'color-mix(in srgb, var(--destructive) 13%, transparent)',
            }}
          >
            exit {exitCode}
          </span>
          <button
            type="button"
            onClick={copy}
            aria-label={copied ? 'Copied command' : 'Copy command'}
            className="flex size-6 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            {copied ? <Check className="size-3 text-[var(--accent)]" /> : <Copy className="size-3" />}
          </button>
        </div>
      </div>

      <div className="border-b border-[var(--border)]/50 bg-[var(--card)]/45 px-3 py-2 text-[12px] text-[var(--fg)]">
        <span className="mr-2 select-none text-[var(--accent)]">$</span>
        <span className="break-all">{command}</span>
      </div>

      <pre className="zenko-thin-scroll max-h-56 overflow-auto px-3 py-2.5 text-[11.5px] leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
        {output}
      </pre>
    </div>
  )
}

export interface KokonutModelOption {
  id: string
  providerId: string
  providerLabel: string
  label: string
  contextLabel?: string
  badge?: string
}

export function KokonutModelSelector({
  models,
  activeModelId,
  onSelect,
  footer,
  className,
}: {
  models: readonly KokonutModelOption[]
  activeModelId: string
  onSelect: (providerId: string, modelId: string) => void
  footer?: React.ReactNode
  className?: string
}) {
  const [query, setQuery] = useState('')
  const [providerFilter, setProviderFilter] = useState<string>('all')

  const providers = useMemo(() => {
    const map = new Map<string, string>()
    for (const m of models) {
      if (!map.has(m.providerId)) map.set(m.providerId, m.providerLabel)
    }
    return Array.from(map.entries())
  }, [models])

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    return models.filter((m) => {
      if (providerFilter !== 'all' && m.providerId !== providerFilter) return false
      if (!q) return true
      return (
        m.id.toLowerCase().includes(q) ||
        m.label.toLowerCase().includes(q) ||
        m.providerLabel.toLowerCase().includes(q)
      )
    })
  }, [models, providerFilter, query])

  return (
    <div
      data-slot="kokonut-model-selector"
      className={cn(
        'flex w-full flex-col gap-2 rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)] p-2.5 text-[var(--fg)] shadow-2xl',
        className,
      )}
    >
      <div className="relative flex items-center">
        <Search className="pointer-events-none absolute left-2.5 size-3.5 text-[var(--muted)]" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search models…"
          className="h-8 w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] pr-2.5 pl-8 text-[12px] text-[var(--fg)] outline-none placeholder:text-[var(--muted)]/70 focus:border-[var(--accent)]/60"
        />
      </div>

      {providers.length > 1 ? (
        <div className="zenko-thin-scroll flex items-center gap-1 overflow-x-auto pb-0.5">
          <button
            type="button"
            onClick={() => setProviderFilter('all')}
            className={cn(
              'shrink-0 cursor-pointer rounded-full border px-2 py-0.5 text-[10.5px] transition-colors',
              providerFilter === 'all'
                ? 'border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-medium text-[var(--fg)]'
                : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            All
          </button>
          {providers.map(([pid, plabel]) => (
            <button
              key={pid}
              type="button"
              onClick={() => setProviderFilter(pid)}
              className={cn(
                'shrink-0 cursor-pointer rounded-full border px-2 py-0.5 text-[10.5px] transition-colors',
                providerFilter === pid
                  ? 'border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-medium text-[var(--fg)]'
                  : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {plabel}
            </button>
          ))}
        </div>
      ) : null}

      <CompactScrollArea
        autoHeight
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        viewportClassName="max-h-56 pr-2.5"
      >
        <div className="flex flex-col gap-0.5">
        {filtered.length === 0 ? (
          <div className="px-2 py-4 text-center text-[11.5px] text-[var(--muted)]">
            No matching models
          </div>
        ) : (
          filtered.map((m) => {
            const active = m.id === activeModelId
            return (
              <button
                key={`${m.providerId}:${m.id}`}
                type="button"
                onClick={() => onSelect(m.providerId, m.id)}
                className={cn(
                  'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors',
                  active
                    ? 'bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))] text-[var(--fg)]'
                    : 'text-[var(--fg)]/85 hover:bg-[var(--card)]',
                )}
              >
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12.5px] font-medium">{m.label}</div>
                  <div className="truncate font-mono text-[10px] text-[var(--muted)]">
                    {m.providerLabel}
                    {m.contextLabel ? ` · ${m.contextLabel}` : ''}
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {m.badge ? (
                    <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                      {m.badge}
                    </span>
                  ) : null}
                  {active ? <Check className="size-3.5 text-[var(--accent)]" /> : null}
                </div>
              </button>
            )
          })
        )}
        </div>
      </CompactScrollArea>

      {footer ? <div>{footer}</div> : null}
    </div>
  )
}
