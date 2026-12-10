'use client'

import { useEffect, useState } from 'react'
import { ArrowUpRight, Check, ChevronDown, Circle, Copy, Loader2 } from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { cn } from '@/lib/utils'

/**
 * SmoothUI AI Extras (`smoothui-cli`):
 * - `SmoothUiTaskList` (`ai-task-list`)
 * - `SmoothUiSources` (`ai-sources`)
 * - `SmoothUiResponse` (`ai-response`)
 *
 * Strictly inherits Zenko's 60/30/10 theme tokens with silky spring curves & reduced-motion guards.
 */

const EASE_SMOOTH = [0.23, 1, 0.32, 1] as const

export interface SmoothUiTaskItem {
  id: string
  title: string
  status: 'done' | 'in_progress' | 'pending'
  detail?: string
}

export function SmoothUiTaskList({
  title = 'Task checklist',
  items,
  defaultOpen = true,
  className,
}: {
  title?: string
  items: readonly SmoothUiTaskItem[]
  defaultOpen?: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const [open, setOpen] = useState(defaultOpen)
  const doneCount = items.filter((i) => i.status === 'done').length
  const pct = items.length > 0 ? Math.round((doneCount / items.length) * 100) : 0

  return (
    <div
      data-slot="smoothui-task-list"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/70"
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <span className="text-[13px] font-medium text-[var(--fg)]">{title}</span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
            {doneCount}/{items.length}
          </span>
        </div>
        <div className="flex items-center gap-2.5">
          <span className="relative h-1.5 w-16 overflow-hidden rounded-full bg-[var(--border)]/70">
            <motion.span
              className="block h-full rounded-full bg-[var(--accent)]"
              initial={false}
              animate={{ width: `${pct}%` }}
              transition={reduce ? { duration: 0 } : { duration: 0.35, ease: EASE_SMOOTH }}
            />
          </span>
          <ChevronDown
            className={cn(
              'size-3.5 text-[var(--muted)] transition-transform duration-200',
              open && 'rotate-180',
            )}
          />
        </div>
      </button>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.ul
            initial={reduce ? false : { height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={reduce ? { opacity: 0 } : { height: 0, opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.24, ease: EASE_SMOOTH }}
            className="divide-y divide-[var(--border)]/50 overflow-hidden border-t border-[var(--border)]/65 px-3.5"
          >
            {items.map((item) => {
              const isDone = item.status === 'done'
              const isActive = item.status === 'in_progress'
              return (
                <li key={item.id} className="flex items-start gap-2.5 py-2 text-[12.5px]">
                  <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center">
                    {isDone ? (
                      <motion.span
                        initial={reduce ? false : { scale: 0.7 }}
                        animate={{ scale: 1 }}
                        className="flex size-4 items-center justify-center rounded-full bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] text-[var(--accent)]"
                      >
                        <Check className="size-2.5" strokeWidth={2.6} />
                      </motion.span>
                    ) : isActive ? (
                      <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                    ) : (
                      <Circle className="size-3 text-[var(--muted)]/50" />
                    )}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div
                      className={cn(
                        'leading-snug transition-colors',
                        isDone
                          ? 'text-[var(--muted)] line-through decoration-[var(--muted)]/50'
                          : isActive
                            ? 'font-medium text-[var(--fg)]'
                            : 'text-[var(--fg)]/80',
                      )}
                    >
                      {item.title}
                    </div>
                    {item.detail ? (
                      <div className="mt-0.5 text-[11px] text-[var(--muted)]">{item.detail}</div>
                    ) : null}
                  </div>
                </li>
              )
            })}
          </motion.ul>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

export interface SmoothUiSourceItem {
  id: string
  title: string
  url: string
  domain?: string
}

function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return url
  }
}

export function SmoothUiSources({
  sources,
  defaultOpen = false,
  className,
}: {
  sources: readonly SmoothUiSourceItem[]
  defaultOpen?: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const [open, setOpen] = useState(defaultOpen)
  if (sources.length === 0) return null

  return (
    <div data-slot="smoothui-sources" className="inline-flex w-full flex-col gap-2">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className={cn(
          'inline-flex w-fit cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--card)]/80 py-1 pr-3 pl-1.5 text-[12px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/45',
          className,
        )}
      >
        <span className="flex -space-x-1.5">
          {sources.slice(0, 4).map((src, idx) => (
            <span
              key={src.id}
              className="flex size-5 items-center justify-center rounded-full border border-[var(--surface)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--surface))] font-mono text-[9.5px] font-semibold uppercase text-[var(--accent)]"
              style={{ zIndex: 4 - idx }}
            >
              {(src.domain || hostOf(src.url)).charAt(0)}
            </span>
          ))}
        </span>
        <span className="font-medium">
          {sources.length} {sources.length === 1 ? 'source' : 'sources'}
        </span>
        <ChevronDown
          className={cn(
            'size-3.5 text-[var(--muted)] transition-transform duration-200',
            open && 'rotate-180',
          )}
        />
      </button>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            initial={reduce ? false : { height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={reduce ? { opacity: 0 } : { height: 0, opacity: 0 }}
            transition={{ duration: reduce ? 0 : 0.22, ease: EASE_SMOOTH }}
            className="grid grid-cols-1 gap-1.5 overflow-hidden sm:grid-cols-2"
          >
            {sources.map((src, i) => {
              const host = src.domain || hostOf(src.url)
              return (
                <a
                  key={src.id}
                  href={src.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="group flex items-center gap-2.5 rounded-xl border border-[var(--border)]/80 bg-[var(--surface)]/75 px-3 py-2 text-left transition-colors hover:border-[var(--accent)]/45 hover:bg-[var(--card)]"
                >
                  <span className="flex size-6 shrink-0 items-center justify-center rounded-lg bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-mono text-[10px] font-semibold text-[var(--accent)]">
                    {i + 1}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[12px] font-medium text-[var(--fg)]">
                      {src.title}
                    </span>
                    <span className="block truncate font-mono text-[10.5px] text-[var(--muted)]">
                      {host}
                    </span>
                  </span>
                  <ArrowUpRight className="size-3.5 shrink-0 text-[var(--muted)] transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-[var(--accent)]" />
                </a>
              )
            })}
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

export function SmoothUiResponse({
  text,
  streaming = false,
  className,
}: {
  text: string
  streaming?: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const [copied, setCopied] = useState(false)
  const [visibleCount, setVisibleCount] = useState(streaming && !reduce ? 0 : text.length)

  useEffect(() => {
    if (!streaming || reduce) {
      setVisibleCount(text.length)
      return
    }
    setVisibleCount(0)
    const id = window.setInterval(() => {
      setVisibleCount((n) => {
        if (n >= text.length) {
          window.clearInterval(id)
          return text.length
        }
        return Math.min(text.length, n + 4)
      })
    }, 24)
    return () => window.clearInterval(id)
  }, [text, streaming, reduce])

  const shown = text.slice(0, visibleCount)
  const done = visibleCount >= text.length

  const copy = () => {
    navigator.clipboard?.writeText(text).catch(() => {})
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }

  return (
    <div
      data-slot="smoothui-response"
      className={cn(
        'flex w-full flex-col gap-2 rounded-[var(--radius-lg)] text-[14px] leading-relaxed text-[var(--fg)]',
        className,
      )}
    >
      <motion.div
        initial={reduce ? false : { opacity: 0.4, filter: 'blur(3px)' }}
        animate={{ opacity: 1, filter: 'blur(0px)' }}
        transition={{ duration: reduce ? 0 : 0.28, ease: EASE_SMOOTH }}
        className="whitespace-pre-wrap"
      >
        {shown}
        {!done ? (
          <span className="ml-1 inline-block h-3.5 w-[2px] animate-pulse rounded-full bg-[var(--accent)] align-middle" />
        ) : null}
      </motion.div>
      {done ? (
        <div className="flex items-center gap-2 pt-0.5 text-[11px] text-[var(--muted)]">
          <button
            type="button"
            onClick={copy}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-0.5 transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            {copied ? <Check className="size-3 text-[var(--accent)]" /> : <Copy className="size-3" />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      ) : null}
    </div>
  )
}
