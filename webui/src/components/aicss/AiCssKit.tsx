'use client'

/**
 * AICSS (`aicss.dev`) Pure-CSS AI UI Primitives adapted strictly to Zenko's
 * 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--card`, `--border`,
 * `--border-strong`, `--fg`, `--muted`, `--accent`) with zero external deps:
 * - `AiCssThinkingReasoning` (`thinking-reasoning`)
 * - `AiCssOrb` (`orbs`)
 * - `AiCssStreamingText` (`streaming-text`)
 * - `AiCssInlineCitations` (`inline-citations`)
 * - `AiCssReasoningEffort` (`reasoning-effort`)
 */

import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { ArrowUpRight, Brain, ChevronDown, Sparkles } from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import type { ReasoningEffort, ThinkingLevelDescriptor } from '@/lib/types'
import { cn } from '@/lib/utils'
import { renderThoughtInline } from '@/lib/thought-format'
import { SiteFavicon } from '@/components/ui/SiteFavicon'

/* ── 1. AICSS Orb (`aicss.dev/r/orbs.json`) ──────────────────────────────── */

export interface AiCssOrbProps {
  size?: number
  color?: string
  secondaryColor?: string
  label?: string
  pill?: boolean
  paused?: boolean
  className?: string
}

export function AiCssOrb({
  size = 24,
  color,
  secondaryColor,
  label,
  pill = false,
  paused = false,
  className,
}: AiCssOrbProps) {
  const accent = color || 'var(--accent)'
  const core = secondaryColor || 'color-mix(in srgb, var(--fg) 70%, var(--accent))'

  const orbNode = (
    <span
      data-slot="aicss-orb"
      aria-hidden="true"
      className={cn(
        'relative inline-flex shrink-0 items-center justify-center overflow-hidden rounded-full',
        !pill && className,
      )}
      style={
        {
          width: size,
          height: size,
          background: `radial-gradient(circle at 32% 30%, ${core} 0%, ${accent} 48%, color-mix(in srgb, ${accent} 24%, var(--bg)) 100%)`,
          boxShadow: `0 0 ${Math.max(8, Math.round(size * 0.45))}px color-mix(in srgb, ${accent} 42%, transparent), inset 0 1px 2px rgba(255,255,255,0.28)`,
        } as CSSProperties
      }
    >
      <span
        className={cn('pointer-events-none absolute -inset-[35%] rounded-full opacity-80', !paused && 'aicss-orb-swirl')}
        style={{
          background: `conic-gradient(from 0deg, transparent 0%, color-mix(in srgb, ${core} 85%, transparent) 24%, transparent 52%, color-mix(in srgb, ${accent} 90%, transparent) 78%, transparent 100%)`,
          filter: 'blur(2.5px)',
        }}
      />
      <span
        className="pointer-events-none absolute inset-[18%] rounded-full"
        style={{
          background: `radial-gradient(circle at 35% 32%, rgba(255,255,255,0.55) 0%, transparent 64%)`,
        }}
      />
    </span>
  )

  if (!pill && !label) return orbNode

  return (
    <span
      data-slot="aicss-orb-pill"
      className={cn(
        'inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/85 py-1 pr-3 pl-1.5 text-[12px] font-medium text-[var(--fg)]',
        className,
      )}
    >
      {orbNode}
      {label ? <span className="aicss-shimmer-label">{label}</span> : null}
    </span>
  )
}

/* ── 2. AICSS Thinking & Reasoning (`@aicss/cli add thinking-reasoning`) ── */

export interface AiCssThinkingReasoningProps {
  title?: string
  content: string
  durationLabel?: string
  streaming?: boolean
  defaultOpen?: boolean
  autoOpenOnStream?: boolean
  open?: boolean
  onOpenChange?: (open: boolean) => void
  hideHeader?: boolean
  flush?: boolean
  hideIcon?: boolean
  /** Enable bounded auto-scrolling viewport with vertical fade mask (`aicss.dev/r/thinking-reasoning.json`). */
  scrollable?: boolean
  maxHeightPx?: number
  /** Optional custom header node (e.g. user's configured ThinkingAnimationRow) replacing the default orb+title. */
  headerNode?: ReactNode
  className?: string
}

export function AiCssThinkingReasoning({
  title = 'Thinking',
  content,
  durationLabel,
  streaming = false,
  defaultOpen = false,
  autoOpenOnStream = true,
  open: controlledOpen,
  onOpenChange,
  hideHeader = false,
  flush = false,
  hideIcon = false,
  scrollable = false,
  maxHeightPx = 168,
  headerNode,
  className,
}: AiCssThinkingReasoningProps) {
  const reduce = useReducedMotion() ?? false
  const [localOpen, setLocalOpen] = useState(defaultOpen || (autoOpenOnStream && streaming))
  const open = controlledOpen !== undefined ? controlledOpen : localOpen
  const toggleOpen = () => {
    const next = !open
    if (controlledOpen === undefined) setLocalOpen(next)
    onOpenChange?.(next)
  }
  const scrollRef = useRef<HTMLDivElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)

  useEffect(() => {
    if (controlledOpen !== undefined) return
    if (streaming && autoOpenOnStream) setLocalOpen(true)
    else if (!streaming && !defaultOpen) setLocalOpen(false)
  }, [streaming, autoOpenOnStream, defaultOpen, controlledOpen])

  const useScrollViewport = scrollable || streaming

  useEffect(() => {
    if (!open || !useScrollViewport) return
    const el = scrollRef.current
    if (!el || !pinnedRef.current) return
    el.scrollTop = el.scrollHeight
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight
      }
    })
    return () => window.cancelAnimationFrame(raf)
  }, [content, open, useScrollViewport])

  useEffect(() => {
    if (!open || !streaming || !useScrollViewport || typeof ResizeObserver === 'undefined') return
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
  }, [open, streaming, useScrollViewport])

  const handleScroll = () => {
    const el = scrollRef.current
    if (!el) return
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight
    pinnedRef.current = distFromBottom <= 24
  }

  const hasContent = content.trim().length > 0
  if (hideHeader && !hasContent) {
    return null
  }

  return (
    <div
      data-slot="aicss-thinking-reasoning"
      data-streaming={streaming ? 'true' : undefined}
      data-scrollable={useScrollViewport ? 'true' : undefined}
      data-flush={flush ? 'true' : undefined}
      data-external-header={hideHeader ? 'true' : undefined}
      className={cn(
        hideHeader || flush
          ? 'w-full overflow-hidden'
          : 'w-full overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/75',
        className,
      )}
    >
      {!hideHeader ? (
        <button
          type="button"
          onClick={toggleOpen}
          aria-expanded={open}
          className={cn(
            'flex w-full cursor-pointer items-center justify-between gap-2.5 text-left transition-colors',
            flush
              ? 'px-0 py-0.5 text-[13px] leading-5 text-[var(--muted)] hover:text-[var(--fg)]'
              : 'px-3 py-2 hover:bg-[var(--card)]/70',
          )}
        >
          <span className="inline-flex min-w-0 items-center gap-2">
            {headerNode ? (
              headerNode
            ) : (
              <>
                {!hideIcon ? (
                  <Brain
                    aria-hidden="true"
                    className={cn(
                      'size-3.5 shrink-0 text-[var(--accent)]',
                      streaming && 'animate-pulse',
                    )}
                  />
                ) : null}
                <span
                  className={cn(
                    'truncate text-[12.5px] font-medium',
                    streaming ? 'aicss-shimmer-label text-[var(--fg)]' : 'text-[var(--fg)]/90',
                  )}
                >
                  {title}
                </span>
                {durationLabel ? (
                  <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                    {durationLabel}
                  </span>
                ) : null}
              </>
            )}
          </span>
          <ChevronDown
            className={cn(
              'size-3.5 shrink-0 text-[var(--muted)] transition-transform duration-200',
              open && 'rotate-180',
            )}
          />
        </button>
      ) : null}

      <AnimatePresence initial={false}>
        {open && hasContent ? (
          <motion.div
            key="aicss-reasoning-body"
            initial={reduce ? false : { opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, height: 0 }}
            transition={{
              height: { duration: reduce ? 0 : 0.24, ease: [0.22, 1, 0.36, 1] },
              opacity: { duration: reduce ? 0 : 0.18, ease: [0.22, 1, 0.36, 1] },
            }}
            className="overflow-hidden will-change-[height,opacity]"
          >
            <div className={hideHeader ? 'py-0.5 pl-1' : 'px-3 pb-2 pt-0.5'}>
              <div
                ref={scrollRef}
                onScroll={handleScroll}
                data-slot="aicss-thinking-scroll"
                className={cn(
                  'zenko-chat-scroll border-l border-[var(--accent)]/45 pl-2.5 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap text-[var(--muted)]',
                  useScrollViewport && 'overflow-y-auto pr-1.5 py-1.5',
                )}
                style={
                  useScrollViewport
                    ? {
                        maxHeight: `${maxHeightPx}px`,
                        maskImage:
                          'linear-gradient(to bottom, transparent 0px, black 16px, black calc(100% - 12px), transparent 100%)',
                        WebkitMaskImage:
                          'linear-gradient(to bottom, transparent 0px, black 16px, black calc(100% - 12px), transparent 100%)',
                      }
                    : undefined
                }
              >
                <div ref={contentRef} className="min-w-0">
                  {renderThoughtInline(content)}
                </div>
              </div>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

/* ── 3. AICSS Streaming Text (`aicss.dev/r/streaming-text.json`) ─────────── */

export interface AiCssStreamingTextProps {
  text: string
  streaming?: boolean
  speedMs?: number
  className?: string
}

export function AiCssStreamingText({
  text,
  streaming = true,
  speedMs = 38,
  className,
}: AiCssStreamingTextProps) {
  const reduce = useReducedMotion() === true
  const tokens = useMemo(() => text.split(/(\s+)/).filter(Boolean), [text])
  const [shownCount, setShownCount] = useState(() => (reduce || !streaming ? tokens.length : 0))

  useEffect(() => {
    if (reduce || !streaming) {
      setShownCount(tokens.length)
      return
    }
    setShownCount(0)
    const id = window.setInterval(() => {
      setShownCount((prev) => {
        if (prev >= tokens.length) {
          window.clearInterval(id)
          return tokens.length
        }
        return Math.min(tokens.length, prev + 2)
      })
    }, speedMs)
    return () => window.clearInterval(id)
  }, [text, tokens.length, streaming, speedMs, reduce])

  const isLive = streaming && !reduce && shownCount < tokens.length

  return (
    <div
      data-slot="aicss-streaming-text"
      className={cn('text-[14.5px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]', className)}
    >
      {tokens.slice(0, shownCount).map((tok, i) =>
        /^\s+$/.test(tok) ? (
          <span key={i}>{tok}</span>
        ) : (
          <span key={i} className={reduce ? undefined : 'aicss-stream-word'}>
            {tok}
          </span>
        ),
      )}
      {isLive ? (
        <span
          aria-hidden="true"
          className="ml-1 inline-block size-2 rounded-full bg-[var(--accent)] align-middle animate-pulse"
        />
      ) : null}
    </div>
  )
}

/* ── 4. AICSS Inline Citations (`aicss.dev/r/inline-citations.json`) ─────── */

export interface AiCssCitationSource {
  id: string
  title: string
  url: string
  domain?: string
  excerpt?: string
}

export interface AiCssInlineCitationsProps {
  sources: readonly AiCssCitationSource[]
  /** Optional sentence lead-in when showing inline badges. */
  leadText?: string
  className?: string
}

function extractDomain(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return url
  }
}

export function AiCssInlineCitations({
  sources,
  leadText,
  className,
}: AiCssInlineCitationsProps) {
  const [activeId, setActiveId] = useState<string | null>(null)
  if (sources.length === 0) return null
  const active = sources.find((s) => s.id === activeId) ?? null

  return (
    <div data-slot="aicss-inline-citations" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-1.5 text-[13.5px] leading-relaxed text-[var(--fg)]">
        {leadText ? <span>{leadText}</span> : null}
        {sources.map((src, idx) => {
          const isOpen = activeId === src.id
          const domain = src.domain || extractDomain(src.url)
          return (
            <button
              key={src.id}
              type="button"
              onClick={() => setActiveId((prev) => (prev === src.id ? null : src.id))}
              aria-expanded={isOpen}
              className={cn(
                'inline-flex cursor-pointer items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[11px] leading-tight transition-colors',
                isOpen
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--surface)]/80 text-[var(--muted)] hover:border-[var(--accent)]/50 hover:text-[var(--fg)]',
                className,
              )}
            >
              <SiteFavicon url={src.url} domain={domain} size={13} />
              <span className="font-semibold text-[var(--accent)]">[{idx + 1}]</span>
              <span className="max-w-[110px] truncate">{domain}</span>
            </button>
          )
        })}
      </div>

      {active ? (
        <a
          href={active.url}
          target="_blank"
          rel="noopener noreferrer"
          className="group flex items-start justify-between gap-2.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]/90 px-3 py-2 text-left transition-colors hover:border-[var(--accent)]/50"
        >
          <div className="min-w-0 flex-1">
            <div className="truncate text-[12.5px] font-medium text-[var(--fg)]">
              {active.title}
            </div>
            <div className="mt-0.5 font-mono text-[10.5px] text-[var(--accent)]">
              {active.domain || extractDomain(active.url)}
            </div>
            {active.excerpt ? (
              <p className="mt-1 line-clamp-2 text-[11.5px] leading-relaxed text-[var(--muted)]">
                {active.excerpt}
              </p>
            ) : null}
          </div>
          <ArrowUpRight className="mt-0.5 size-3.5 shrink-0 text-[var(--muted)] transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-[var(--accent)]" />
        </a>
      ) : null}
    </div>
  )
}

/* ── 5. AICSS Reasoning Effort (`aicss.dev/r/reasoning-effort.json`) ─────── */

export interface AiCssReasoningEffortProps {
  levels: readonly ThinkingLevelDescriptor[]
  value: ReasoningEffort | null
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void
  compact?: boolean
  className?: string
  innerClassName?: string
}

export function AiCssReasoningEffort({
  levels,
  value,
  onChange,
  compact = false,
  className,
  innerClassName,
}: AiCssReasoningEffortProps) {
  const reduce = useReducedMotion() === true
  const activeId = value ?? 'auto'
  const currentIdx = Math.max(
    0,
    levels.findIndex((l) => l.id === activeId),
  )
  const current = levels[currentIdx] || levels[0]

  return (
    <div
      data-slot="aicss-reasoning-effort"
      className={cn(
        'flex flex-col gap-2',
        compact ? 'pt-1' : 'mt-2 border-t border-[var(--border)] pt-2.5',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 px-0.5">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Sparkles size={11} style={{ color: value ? 'var(--accent)' : 'var(--muted)' }} />
          <span>Reasoning Effort</span>
        </span>
        <span className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--fg)]">
          <span className="inline-flex items-end gap-[2px]" aria-hidden="true">
            {levels.map((lvl, idx) => (
              <span
                key={lvl.id}
                className="w-[2.5px] rounded-full transition-colors"
                style={{
                  height: `${5 + idx * 2}px`,
                  backgroundColor:
                    idx <= currentIdx ? 'var(--accent)' : 'var(--border-strong)',
                  opacity: idx <= currentIdx ? 1 : 0.45,
                }}
              />
            ))}
          </span>
          <span className="ml-1 text-[var(--accent)]">{current?.label || 'Auto'}</span>
        </span>
      </div>

      <div
        role="radiogroup"
        aria-label="Reasoning effort"
        className={cn(
          'relative grid gap-1 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/80 p-1',
          innerClassName,
        )}
        style={{ gridTemplateColumns: `repeat(${Math.max(1, levels.length)}, minmax(0, 1fr))` }}
      >
        {levels.map((lvl) => {
          const active = lvl.id === activeId
          return (
            <button
              key={lvl.id}
              type="button"
              role="radio"
              aria-checked={active}
              title={lvl.description || lvl.tagline}
              onClick={() => void onChange?.(lvl.effort)}
              className={cn(
                'relative z-10 cursor-pointer rounded-[calc(var(--radius)-4px)] px-2 py-1.5 text-center font-mono text-[11px] font-medium transition-colors',
                active ? 'text-[var(--fg)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {active ? (
                <motion.span
                  layoutId="aicss-reasoning-pill"
                  transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 460, damping: 34 }}
                  className="pointer-events-none absolute inset-0 -z-10 rounded-[calc(var(--radius)-4px)] border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] shadow-xs"
                />
              ) : null}
              <span className="truncate">{lvl.short_label || lvl.label}</span>
            </button>
          )
        })}
      </div>
    </div>
  )
}
