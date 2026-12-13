'use client'

import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Circle,
  ListTodo,
  Loader2,
  X,
} from 'lucide-react'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { resolveComponentChrome } from '@/lib/chrome'
import type { ComponentSlots, SessionTask } from '@/lib/types'
import { cn } from '@/lib/utils'

interface DrawerSkinSpec {
  id: string
  drawerBg: string
  activeRowBg: string
  numbered?: boolean
  squareCheck?: boolean
  monoText?: boolean
}

const DRAWER_SKIN_TABLE: Readonly<Record<string, DrawerSkinSpec>> = {
  chatcn_todo_list: {
    id: 'chatcn_todo_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--surface)_94%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_8%,transparent)]',
  },
  beui_todo: {
    id: 'beui_todo',
    drawerBg: 'bg-[color-mix(in_srgb,var(--card)_92%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_11%,transparent)]',
    squareCheck: true,
  },
  aui_todo_list: {
    id: 'aui_todo_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--surface)_96%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--fg)_5%,transparent)]',
  },
  kokonut_todo: {
    id: 'kokonut_todo',
    drawerBg: 'bg-[color-mix(in_srgb,var(--card)_95%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_9%,transparent)]',
    squareCheck: true,
  },
  smoothui_task_list: {
    id: 'smoothui_task_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--surface)_92%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]',
    numbered: true,
  },
  rareui_task_list: {
    id: 'rareui_task_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--bg)_92%,var(--surface))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]',
    monoText: true,
  },
  uistacks_checks_list: {
    id: 'uistacks_checks_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--surface)_95%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_8%,transparent)]',
    squareCheck: true,
    monoText: true,
  },
  interior_task_steps: {
    id: 'interior_task_steps',
    drawerBg: 'bg-[color-mix(in_srgb,var(--surface)_94%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_9%,transparent)]',
    numbered: true,
  },
  dissolve_task_check: {
    id: 'dissolve_task_check',
    drawerBg: 'bg-[color-mix(in_srgb,var(--card)_92%,var(--bg))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_9%,transparent)]',
    squareCheck: true,
  },
  kobra_task_list: {
    id: 'kobra_task_list',
    drawerBg: 'bg-[color-mix(in_srgb,var(--bg)_94%,var(--card))]',
    activeRowBg: 'bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]',
    numbered: true,
    monoText: true,
  },
}

const ROW_HEIGHT_PX = 32

function isTaskFinished(task: SessionTask): boolean {
  return task.status === 'done'
}

export interface ComposerTodoDrawerProps {
  tasks: readonly SessionTask[]
  chatSlot?: ComponentSlots['chat_page']
  /** Optional override for Studio preview demos. */
  defaultExpanded?: boolean
  className?: string
}

/**
 * Sticky, composer-attached sliding Todo Drawer.
 *
 * Docks flush along the top rim of the Prompt Composer (`PromptComposer`), stays pinned as
 * chat messages stream, shows a bounded N-row stack (default 4 rows), and smoothly glides
 * completed items upward & out of sight while upcoming tasks slide up from below. Users can
 * collapse to a 1-line docked tab, peek at completed items, or close (`×`) the drawer entirely.
 */
export const ComposerTodoDrawer = memo(function ComposerTodoDrawer({
  tasks,
  chatSlot,
  defaultExpanded = true,
  className,
}: ComposerTodoDrawerProps) {
  const reducedMotion = useReducedMotion() === true
  const [expanded, setExpanded] = useState(defaultExpanded)
  const [dismissed, setDismissed] = useState(false)
  const [showCompletedPeek, setShowCompletedPeek] = useState(false)
  const scrollRef = useRef<HTMLDivElement>(null)
  const prevTaskCountRef = useRef(tasks.length)
  const prevFingerprintRef = useRef(tasks.map((t) => t.id).join('|'))

  const maxRows = Math.max(2, Math.min(6, Math.round(Number(chatSlot?.todo_drawer_max_rows ?? 4))))
  const autoHideDone = chatSlot?.todo_drawer_auto_hide_done !== false
  const styleKey = chatSlot?.task_list_style || 'chatcn_todo_list'
  const skin = DRAWER_SKIN_TABLE[styleKey] || DRAWER_SKIN_TABLE.chatcn_todo_list
  const todoChrome = resolveComponentChrome(chatSlot, 'todo_list')

  // Auto-reopen the drawer if the agent adds new tasks or starts a fresh plan
  useEffect(() => {
    const fingerprint = tasks.map((t) => t.id).join('|')
    if (tasks.length > prevTaskCountRef.current || (tasks.length > 0 && fingerprint !== prevFingerprintRef.current && prevTaskCountRef.current === 0)) {
      setDismissed(false)
      setExpanded(true)
    }
    prevTaskCountRef.current = tasks.length
    prevFingerprintRef.current = fingerprint
  }, [tasks])

  const { doneCount, totalCount, activeTask, remainingTasks, visibleTasks, hiddenBelowCount, allDone } =
    useMemo(() => {
      const done = tasks.filter(isTaskFinished)
      const remaining = tasks.filter((t) => !isTaskFinished(t))
      const active =
        remaining.find((t) => t.status === 'in_progress') || remaining[0] || undefined
      const allCompleted = tasks.length > 0 && remaining.length === 0

      if (!autoHideDone || showCompletedPeek || allCompleted) {
        return {
          doneCount: done.length,
          totalCount: tasks.length,
          activeTask: active,
          remainingTasks: remaining,
          visibleTasks: tasks,
          hiddenBelowCount: 0,
          allDone: allCompleted,
        }
      }

      // 4-line sliding stack: completed items move up & tuck out of view while the next
      // active/pending items rise smoothly into the bounded viewport.
      const slice = remaining.slice(0, maxRows)
      return {
        doneCount: done.length,
        totalCount: tasks.length,
        activeTask: active,
        remainingTasks: remaining,
        visibleTasks: slice,
        hiddenBelowCount: Math.max(0, remaining.length - slice.length),
        allDone: false,
      }
    }, [tasks, autoHideDone, showCompletedPeek, maxRows])

  if (tasks.length === 0) return null

  const progressPct = totalCount > 0 ? Math.round((doneCount / totalCount) * 100) : 0
  const isScrollMode = !autoHideDone || showCompletedPeek || allDone

  // Compact re-open chip when user explicitly closed (`×`) the drawer
  if (dismissed) {
    return (
      <div
        data-slot="composer-todo-drawer-reopen"
        className={cn('mx-2.5 flex justify-end pb-1', className)}
      >
        <button
          type="button"
          onClick={() => {
            setDismissed(false)
            setExpanded(true)
          }}
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/92 px-2.5 py-1 text-[11px] font-medium text-[var(--muted)] backdrop-blur-md transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
        >
          <ListTodo
            aria-hidden="true"
            className={cn(
              'size-3 shrink-0',
              allDone ? 'text-[var(--success)]' : 'text-[var(--accent)]',
            )}
          />
          <span>Tasks</span>
          <span className="font-mono text-[10.5px] tabular-nums text-[var(--fg)]/80">
            {doneCount}/{totalCount}
          </span>
        </button>
      </div>
    )
  }

  return (
    <motion.div
      data-slot="composer-todo-drawer"
      data-todo-style={skin.id}
      data-max-rows={maxRows}
      data-auto-hide-done={autoHideDone ? 'true' : 'false'}
      data-expanded={expanded ? 'true' : 'false'}
      initial={reducedMotion ? false : { opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={reducedMotion ? { duration: 0 } : { duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
      className={cn(
        'relative mx-2.5 -mb-[1px] overflow-hidden rounded-t-[14px] border border-b-0 border-[var(--border)] backdrop-blur-md',
        skin.drawerBg,
        todoChrome,
        className,
      )}
    >
      {/* Top hairline progress track */}
      <div
        aria-hidden="true"
        className="h-[2px] w-full bg-[color-mix(in_srgb,var(--border)_60%,transparent)]"
      >
        <motion.div
          className="h-full"
          initial={false}
          animate={{ width: `${progressPct}%` }}
          transition={reducedMotion ? { duration: 0 } : { duration: 0.32, ease: [0.22, 1, 0.36, 1] }}
          style={{
            backgroundColor: allDone ? 'var(--success)' : 'var(--accent)',
          }}
        />
      </div>

      {/* Docked Drawer Header Row */}
      <div className="flex h-8 min-w-0 items-center justify-between gap-2 px-3">
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          aria-expanded={expanded}
          data-slot="todo-drawer-toggle"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left transition-colors hover:text-[var(--fg)]"
        >
          {allDone ? (
            <CheckCircle2 aria-hidden="true" className="size-3.5 shrink-0 text-[var(--success)]" />
          ) : (
            <ListTodo
              aria-hidden="true"
              className={cn(
                'size-3.5 shrink-0',
                activeTask?.status === 'in_progress'
                  ? 'text-[var(--accent)]'
                  : 'text-[var(--muted)]',
              )}
            />
          )}
          <span className="shrink-0 text-[12px] font-medium text-[var(--fg)]/92">
            {allDone ? `All ${totalCount} tasks done` : 'Session Tasks'}
          </span>
          {!expanded && activeTask && !allDone ? (
            <span className="min-w-0 truncate text-[11.5px] text-[var(--muted)]">
              · {activeTask.active_label || activeTask.title}
            </span>
          ) : null}
        </button>

        <div className="flex shrink-0 items-center gap-1.5">
          {autoHideDone && doneCount > 0 && !allDone ? (
            <Tooltip content={showCompletedPeek ? 'Return to 4-line active stack' : 'Peek at completed tasks'}>
              <button
                type="button"
                onClick={() => {
                  setShowCompletedPeek((v) => !v)
                  if (!expanded) setExpanded(true)
                }}
                data-slot="todo-drawer-peek-done"
                className={cn(
                  'cursor-pointer rounded-full border px-1.5 py-0.5 font-mono text-[10px] leading-none transition-colors',
                  showCompletedPeek
                    ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)]/60 text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {showCompletedPeek ? 'Active stack' : `${doneCount} done`}
              </button>
            </Tooltip>
          ) : null}

          <span
            data-slot="todo-drawer-counter"
            className="font-mono text-[11px] tabular-nums text-[var(--muted)]"
          >
            {doneCount}/{totalCount}
          </span>

          <Tooltip content={expanded ? 'Collapse task drawer' : 'Expand task drawer'}>
            <button
              type="button"
              onClick={() => setExpanded((o) => !o)}
              aria-label={expanded ? 'Collapse task drawer' : 'Expand task drawer'}
              className="grid size-5 cursor-pointer place-items-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              {expanded ? <ChevronDown className="size-3.5" /> : <ChevronUp className="size-3.5" />}
            </button>
          </Tooltip>

          <Tooltip content="Hide task drawer">
            <button
              type="button"
              onClick={() => setDismissed(true)}
              aria-label="Close task drawer"
              data-slot="todo-drawer-close"
              className="grid size-5 cursor-pointer place-items-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <X className="size-3" />
            </button>
          </Tooltip>
        </div>
      </div>

      {/* Bounded 4-Line Sliding Stack Viewport */}
      <AnimatePresence initial={false}>
        {expanded ? (
          <motion.div
            key="todo-drawer-body"
            initial={reducedMotion ? false : { opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={reducedMotion ? { opacity: 0 } : { opacity: 0, height: 0 }}
            transition={
              reducedMotion ? { duration: 0 } : { duration: 0.2, ease: [0.22, 1, 0.36, 1] }
            }
            className="overflow-hidden border-t border-[var(--border)]/55"
          >
            <div className="relative px-2 py-1">
              <div
                ref={scrollRef}
                data-slot="todo-drawer-stack"
                data-visible-count={visibleTasks.length}
                className={cn(
                  'flex flex-col',
                  isScrollMode ? 'scrollbar-hide overflow-y-auto pr-2.5' : 'overflow-hidden',
                )}
                style={{
                  maxHeight: `${maxRows * ROW_HEIGHT_PX + 4}px`,
                }}
              >
                <AnimatePresence mode="popLayout" initial={false}>
                  {visibleTasks.map((task) => {
                    const idx = tasks.findIndex((t) => t.id === task.id)
                    const isDone = isTaskFinished(task)
                    const isActive = task.status === 'in_progress'
                    const label = (isActive && task.active_label) || task.title

                    return (
                      <motion.div
                        key={task.id}
                        layout={reducedMotion ? false : 'position'}
                        initial={reducedMotion ? false : { opacity: 0, y: 12 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={
                          reducedMotion
                            ? { opacity: 0 }
                            : { opacity: 0, y: -16, transition: { duration: 0.22, ease: [0.22, 1, 0.36, 1] } }
                        }
                        transition={
                          reducedMotion
                            ? { duration: 0 }
                            : { duration: 0.24, ease: [0.22, 1, 0.36, 1] }
                        }
                        data-slot="todo-drawer-row"
                        data-task-status={task.status}
                        className={cn(
                          'flex h-8 min-w-0 items-center gap-2.5 rounded-lg px-2 text-[12px] leading-tight transition-colors',
                          isActive && skin.activeRowBg,
                          skin.monoText && 'font-mono text-[11.5px]',
                        )}
                      >
                        <span className="grid size-4 shrink-0 place-items-center">
                          {isDone ? (
                            skin.squareCheck ? (
                              <span className="grid size-3.5 place-items-center rounded-[4px] bg-[var(--success)]/18 text-[var(--success)]">
                                <Check className="size-2.5" strokeWidth={2.5} />
                              </span>
                            ) : (
                              <CheckCircle2 className="size-3.5 text-[var(--success)]" />
                            )
                          ) : isActive ? (
                            <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                          ) : skin.numbered ? (
                            <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]/80">
                              {idx + 1}.
                            </span>
                          ) : skin.squareCheck ? (
                            <span className="size-3.5 rounded-[4px] border border-[var(--border-strong)]" />
                          ) : (
                            <Circle className="size-3.5 text-[var(--muted)]/55" strokeDasharray="3 2" />
                          )}
                        </span>

                        <span
                          className={cn(
                            'min-w-0 flex-1 truncate',
                            isDone
                              ? 'text-[var(--muted)]/65 line-through'
                              : isActive
                                ? 'font-medium text-[var(--fg)]'
                                : 'text-[var(--muted)]',
                          )}
                        >
                          {label}
                        </span>

                        {isActive ? (
                          <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[10px] text-[var(--accent)]">
                            <span
                              aria-hidden="true"
                              className="size-1.5 animate-pulse rounded-full bg-[var(--accent)]"
                            />
                            <span>active</span>
                          </span>
                        ) : null}
                      </motion.div>
                    )
                  })}
                </AnimatePresence>
              </div>

              {isScrollMode ? (
                <CompactScrollOverlay
                  targetRef={scrollRef}
                  minThumbPx={10}
                  maxThumbPx={18}
                  insetPx={6}
                  chatScoped={true}
                />
              ) : null}

              {hiddenBelowCount > 0 ? (
                <div
                  data-slot="todo-drawer-more-hint"
                  className="flex items-center justify-between px-2 pt-0.5 pb-0.5 font-mono text-[10px] text-[var(--muted)]/75"
                >
                  <span>
                    +{hiddenBelowCount} more {hiddenBelowCount === 1 ? 'task' : 'tasks'} queued below
                  </span>
                  <span>{remainingTasks.length} remaining</span>
                </div>
              ) : null}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </motion.div>
  )
})
