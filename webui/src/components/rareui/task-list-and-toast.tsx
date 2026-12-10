'use client'

import { useState } from 'react'
import { AlertTriangle, Check, CheckCircle2, ChevronDown, Circle, CircleX, Info, Loader2, X } from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { cn } from '@/lib/utils'

/**
 * RareUI Missing Primitives (`swamimalode07/rare-ui`):
 * - `RareUiTaskList` (`task-list`)
 * - `RareUiToast` (`toast`)
 *
 * Strictly bound to Zenko's 60/30/10 tokens and global icon family.
 */

const SPRING = { type: 'spring' as const, duration: 0.42, bounce: 0.14 }

export interface RareUiTaskItem {
  id: string
  title: string
  status: 'done' | 'in_progress' | 'pending'
  meta?: string
}

export function RareUiTaskList({
  title = 'Active Plan Tasks',
  items,
  defaultOpen = true,
  className,
}: {
  title?: string
  items: readonly RareUiTaskItem[]
  defaultOpen?: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const [open, setOpen] = useState(defaultOpen)
  const doneCount = items.filter((i) => i.status === 'done').length

  return (
    <div
      data-slot="rareui-task-list"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/75"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="size-2 rounded-full bg-[var(--accent)]" />
          <span className="truncate text-[13px] font-semibold tracking-tight">{title}</span>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <span className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] tabular-nums text-[var(--muted)]">
            <span className="text-[var(--accent)]">{doneCount}</span>
            <span>/</span>
            <span>{items.length}</span>
          </span>
          <motion.span
            animate={{ rotate: open ? 180 : 0 }}
            transition={reduce ? { duration: 0 } : SPRING}
            className="text-[var(--muted)]"
          >
            <ChevronDown className="size-3.5" />
          </motion.span>
        </div>
      </button>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            initial={reduce ? false : { height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={reduce ? { opacity: 0 } : { height: 0, opacity: 0 }}
            transition={reduce ? { duration: 0 } : SPRING}
            className="overflow-hidden border-t border-[var(--border)]/70"
          >
            <ol className="flex flex-col gap-1 p-2">
              {items.map((item) => {
                const isDone = item.status === 'done'
                const isRunning = item.status === 'in_progress'
                return (
                  <li
                    key={item.id}
                    className={cn(
                      'flex items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-[12.5px] transition-colors',
                      isRunning && 'bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]',
                    )}
                  >
                    {isDone ? (
                      <span className="flex size-4 shrink-0 items-center justify-center rounded-md bg-[var(--accent)] text-[var(--primary-fg)]">
                        <Check className="size-2.5" strokeWidth={2.7} />
                      </span>
                    ) : isRunning ? (
                      <Loader2 className="size-4 shrink-0 animate-spin text-[var(--accent)]" />
                    ) : (
                      <Circle className="size-3.5 shrink-0 text-[var(--muted)]/55" />
                    )}
                    <span
                      className={cn(
                        'min-w-0 flex-1 truncate',
                        isDone ? 'text-[var(--muted)] line-through' : 'font-medium text-[var(--fg)]',
                      )}
                    >
                      {item.title}
                    </span>
                    {item.meta ? (
                      <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                        {item.meta}
                      </span>
                    ) : null}
                  </li>
                )
              })}
            </ol>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

export type RareUiToastTone = 'info' | 'success' | 'warning' | 'destructive'

const TOAST_TONES: Readonly<Record<RareUiToastTone, { color: string; icon: typeof Info }>> = {
  info: { color: 'var(--accent)', icon: Info },
  success: { color: 'var(--success)', icon: CheckCircle2 },
  warning: { color: 'var(--warning)', icon: AlertTriangle },
  destructive: { color: 'var(--destructive)', icon: CircleX },
}

export function RareUiToast({
  tone = 'info',
  title,
  description,
  onDismiss,
  className,
}: {
  tone?: RareUiToastTone
  title: string
  description?: string
  onDismiss?: () => void
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const spec = TOAST_TONES[tone] ?? TOAST_TONES.info
  const Icon = spec.icon

  return (
    <motion.div
      role="status"
      data-slot="rareui-toast"
      data-tone={tone}
      initial={reduce ? false : { opacity: 0, y: 12, scale: 0.94, filter: 'blur(4px)' }}
      animate={{ opacity: 1, y: 0, scale: 1, filter: 'blur(0px)' }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, y: 8, scale: 0.96, filter: 'blur(3px)' }}
      transition={reduce ? { duration: 0 } : SPRING}
      className={cn(
        'relative flex w-full max-w-sm items-start gap-2.5 overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--card)] px-3.5 py-2.5 text-[var(--fg)] shadow-[0_14px_34px_-12px_rgba(0,0,0,0.48)]',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-2 left-0 w-[3px] rounded-r-full"
        style={{ backgroundColor: spec.color }}
      />
      <Icon className="mt-0.5 ml-1 size-4 shrink-0" style={{ color: spec.color }} />
      <div className="min-w-0 flex-1">
        <div className="text-[12.5px] font-semibold leading-snug text-[var(--fg)]">{title}</div>
        {description ? (
          <div className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">{description}</div>
        ) : null}
      </div>
      {onDismiss ? (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss notification"
          className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
        >
          <X className="size-3.5" />
        </button>
      ) : null}
    </motion.div>
  )
}
