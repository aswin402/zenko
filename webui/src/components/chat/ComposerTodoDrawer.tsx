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
  X,
} from 'lucide-react'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { OriginUiCheckbox, OriginUiLabel } from '@/components/ui/originui-checkbox'
import { resolveComponentChrome } from '@/lib/chrome'
import type { ComponentSlots, SessionTask } from '@/lib/types'
import { cn } from '@/lib/utils'

export type TodoDrawerStyleKey =
  | 'minimal_rings'
  | 'minimal_accent_arc'
  | 'minimal_numbered'
  | 'minimal_checklist'
  | 'minimal_compact_mono'
  | 'beui_todo'
  | 'originui_checkbox'
  | 'aui_todo_list'
  | 'microkit_ring_check'
  | 'kokonut_ai_todo'

interface MinimalDrawerStyleSpec {
  id: TodoDrawerStyleKey
  rowHeightPx: number
  headerPad: string
  bodyPad: string
  headerDivider: boolean
  activeRingColor: string
  accentNotch: boolean
  numbered: boolean
  squareCheck: boolean
  monoText: boolean
  activeCaret: boolean
  showProgressBar?: boolean
  itemKind?: 'default' | 'beui' | 'originui' | 'aui' | 'microkit' | 'kokonut'
}

const MINIMAL_DRAWER_STYLE_TABLE: Readonly<Record<TodoDrawerStyleKey, MinimalDrawerStyleSpec>> = {
  minimal_rings: {
    id: 'minimal_rings',
    rowHeightPx: 30,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-0.5',
    headerDivider: false,
    activeRingColor: 'var(--fg)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    itemKind: 'default',
  },
  minimal_accent_arc: {
    id: 'minimal_accent_arc',
    rowHeightPx: 30,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-0.5',
    headerDivider: false,
    activeRingColor: 'var(--accent)',
    accentNotch: true,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    itemKind: 'default',
  },
  minimal_numbered: {
    id: 'minimal_numbered',
    rowHeightPx: 30,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-0.5',
    headerDivider: true,
    activeRingColor: 'var(--fg)',
    accentNotch: false,
    numbered: true,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    itemKind: 'default',
  },
  minimal_checklist: {
    id: 'minimal_checklist',
    rowHeightPx: 30,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-0.5',
    headerDivider: true,
    activeRingColor: 'var(--fg)',
    accentNotch: false,
    numbered: false,
    squareCheck: true,
    monoText: false,
    activeCaret: false,
    itemKind: 'default',
  },
  minimal_compact_mono: {
    id: 'minimal_compact_mono',
    rowHeightPx: 26,
    headerPad: 'px-3 py-2',
    bodyPad: 'px-3 pb-2 pt-0.5',
    headerDivider: false,
    activeRingColor: 'var(--fg)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: true,
    activeCaret: true,
    itemKind: 'default',
  },
  beui_todo: {
    id: 'beui_todo',
    rowHeightPx: 32,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-1',
    headerDivider: true,
    activeRingColor: 'var(--accent)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    showProgressBar: true,
    itemKind: 'beui',
  },
  originui_checkbox: {
    id: 'originui_checkbox',
    rowHeightPx: 32,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-1',
    headerDivider: true,
    activeRingColor: 'var(--accent)',
    accentNotch: false,
    numbered: false,
    squareCheck: true,
    monoText: false,
    activeCaret: false,
    itemKind: 'originui',
  },
  aui_todo_list: {
    id: 'aui_todo_list',
    rowHeightPx: 32,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-1',
    headerDivider: true,
    activeRingColor: 'var(--accent)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    itemKind: 'aui',
  },
  microkit_ring_check: {
    id: 'microkit_ring_check',
    rowHeightPx: 32,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-1',
    headerDivider: false,
    activeRingColor: 'var(--accent)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    itemKind: 'microkit',
  },
  kokonut_ai_todo: {
    id: 'kokonut_ai_todo',
    rowHeightPx: 32,
    headerPad: 'px-3.5 py-2.5',
    bodyPad: 'px-3.5 pb-2.5 pt-1',
    headerDivider: true,
    activeRingColor: 'var(--accent)',
    accentNotch: false,
    numbered: false,
    squareCheck: false,
    monoText: false,
    activeCaret: false,
    showProgressBar: true,
    itemKind: 'kokonut',
  },
}

const LEGACY_STYLE_FALLBACK: Readonly<Record<string, TodoDrawerStyleKey>> = {
  uistacks_checks_list: 'originui_checkbox',
  dissolve_task_check: 'microkit_ring_check',
  kokonut_todo: 'kokonut_ai_todo',
  smoothui_task_list: 'minimal_numbered',
  interior_task_steps: 'minimal_numbered',
  kobra_task_list: 'minimal_numbered',
  rareui_task_list: 'minimal_compact_mono',
}

export function resolveTodoDrawerStyle(raw?: string): MinimalDrawerStyleSpec {
  if (raw && raw in MINIMAL_DRAWER_STYLE_TABLE) {
    return MINIMAL_DRAWER_STYLE_TABLE[raw as TodoDrawerStyleKey]
  }
  const mapped = raw ? LEGACY_STYLE_FALLBACK[raw] : undefined
  return MINIMAL_DRAWER_STYLE_TABLE[mapped || 'minimal_rings']
}

/** Crisp 14px partial-arc spinning ring matching Image 3's minimal status indicator. */
function MinimalSpinningRing({
  color,
  reducedMotion,
}: {
  color: string
  reducedMotion: boolean
}) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className={cn('size-3.5 shrink-0', !reducedMotion && 'animate-spin')}
      style={{ animationDuration: '1.15s' }}
      fill="none"
    >
      <circle
        cx="8"
        cy="8"
        r="6"
        stroke="currentColor"
        strokeOpacity="0.18"
        strokeWidth="1.5"
      />
      <path
        d="M8 2a6 6 0 0 1 6 6"
        stroke={color}
        strokeWidth="1.65"
        strokeLinecap="round"
      />
    </svg>
  )
}

/** Microkit-style animated SVG progress ring that fills smoothly into a drawn checkmark. */
function MicrokitProgressRingCheck({
  status,
  reducedMotion,
}: {
  status: 'done' | 'active' | 'pending'
  reducedMotion: boolean
}) {
  const radius = 6
  const circumference = 2 * Math.PI * radius
  const dashOffset =
    status === 'done' ? 0 : status === 'active' ? circumference * 0.35 : circumference * 0.92
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      className={cn(
        'size-4 shrink-0',
        status === 'active' && !reducedMotion && 'animate-spin',
      )}
      style={status === 'active' ? { animationDuration: '1.6s' } : undefined}
      fill="none"
    >
      <circle
        cx="8"
        cy="8"
        r={radius}
        stroke="currentColor"
        strokeOpacity="0.2"
        strokeWidth="1.5"
      />
      <motion.circle
        cx="8"
        cy="8"
        r={radius}
        stroke="var(--accent)"
        strokeWidth="1.65"
        strokeLinecap="round"
        strokeDasharray={circumference}
        initial={false}
        animate={{ strokeDashoffset: dashOffset }}
        transition={reducedMotion ? { duration: 0 } : { duration: 0.35, ease: [0.22, 1, 0.36, 1] }}
        transform="rotate(-90 8 8)"
      />
      {status === 'done' ? (
        <motion.path
          d="M5.2 8.2L7.1 10.1L10.9 6.1"
          stroke="var(--accent)"
          strokeWidth="1.7"
          strokeLinecap="round"
          strokeLinejoin="round"
          initial={reducedMotion ? false : { pathLength: 0, opacity: 0 }}
          animate={{ pathLength: 1, opacity: 1 }}
          transition={reducedMotion ? { duration: 0 } : { duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
        />
      ) : null}
    </svg>
  )
}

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
 * Sticky, minimal composer-attached sliding Todo Drawer.
 *
 * Uses a single uniform 1px top/side hairline border (`border border-b-0 rounded-t-[14px]`)
 * matching the composer shell seamlessly, displays a bounded N-row stack (default 4 rows),
 * and smoothly glides completed items upward and out of sight while upcoming todos rise into
 * view. Supports 5 curated minimal styles, collapse/expand, completed-task peek, and close (`×`).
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
  const spec = resolveTodoDrawerStyle(chatSlot?.task_list_style)
  const todoChrome = resolveComponentChrome(chatSlot, 'todo_list')

  useEffect(() => {
    const fingerprint = tasks.map((t) => t.id).join('|')
    if (
      tasks.length > prevTaskCountRef.current ||
      (tasks.length > 0 && fingerprint !== prevFingerprintRef.current && prevTaskCountRef.current === 0)
    ) {
      setDismissed(false)
      setExpanded(true)
    }
    prevTaskCountRef.current = tasks.length
    prevFingerprintRef.current = fingerprint
  }, [tasks])

  const { doneCount, totalCount, activeTask, visibleTasks, hiddenBelowCount, allDone } =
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
          visibleTasks: tasks,
          hiddenBelowCount: 0,
          allDone: allCompleted,
        }
      }

      const slice = remaining.slice(0, maxRows)
      return {
        doneCount: done.length,
        totalCount: tasks.length,
        activeTask: active,
        visibleTasks: slice,
        hiddenBelowCount: Math.max(0, remaining.length - slice.length),
        allDone: false,
      }
    }, [tasks, autoHideDone, showCompletedPeek, maxRows])

  if (tasks.length === 0) return null

  const isScrollMode = !autoHideDone || showCompletedPeek || allDone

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
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/92 px-2.5 py-1 text-[11px] font-medium text-[var(--muted)] backdrop-blur-md transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
        >
          <ListTodo aria-hidden="true" className="size-3 shrink-0 text-[var(--muted)]" />
          <span>Session Tasks</span>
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
      data-todo-style={spec.id}
      data-max-rows={maxRows}
      data-auto-hide-done={autoHideDone ? 'true' : 'false'}
      data-expanded={expanded ? 'true' : 'false'}
      initial={reducedMotion ? false : { opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={reducedMotion ? { duration: 0 } : { duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
      className={cn(
        'relative mx-2.5 -mb-[1px] overflow-hidden rounded-t-[14px] border border-b-0 border-[var(--border)] bg-[var(--card)]/96 backdrop-blur-md',
        todoChrome,
        className,
      )}
    >
      {/* Calm Minimal Header Row */}
      <div className={cn('flex min-w-0 items-center justify-between gap-2', spec.headerPad)}>
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          aria-expanded={expanded}
          data-slot="todo-drawer-toggle"
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left transition-colors hover:text-[var(--fg)]"
        >
          {allDone ? (
            <CheckCircle2 aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]" />
          ) : (
            <ListTodo
              aria-hidden="true"
              className="size-3.5 shrink-0 text-[var(--muted)]"
            />
          )}
          <span
            className={cn(
              'shrink-0 text-[12.5px] font-medium text-[var(--fg)]/92',
              spec.monoText && 'font-mono text-[11.5px]',
            )}
          >
            {allDone ? `All ${totalCount} tasks done` : 'Session Tasks'}
          </span>
          {!expanded && activeTask && !allDone ? (
            <span className="min-w-0 truncate text-[12px] text-[var(--muted)]">
              · {activeTask.active_label || activeTask.title}
            </span>
          ) : null}
        </button>

        <div className="flex shrink-0 items-center gap-1.5">
          {autoHideDone && doneCount > 0 && !allDone ? (
            <Tooltip
              content={
                showCompletedPeek
                  ? 'Return to sliding active stack'
                  : 'Peek at completed tasks'
              }
            >
              <button
                type="button"
                onClick={() => {
                  setShowCompletedPeek((v) => !v)
                  if (!expanded) setExpanded(true)
                }}
                data-slot="todo-drawer-peek-done"
                className={cn(
                  'cursor-pointer rounded-md border px-1.5 py-0.5 font-mono text-[10px] leading-none transition-colors',
                  showCompletedPeek
                    ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                    : 'border-transparent text-[var(--muted)] hover:border-[var(--border)] hover:text-[var(--fg)]',
                )}
              >
                {showCompletedPeek ? 'Stack' : `${doneCount} done`}
              </button>
            </Tooltip>
          ) : null}

          {spec.showProgressBar && totalCount > 0 ? (
            <span
              aria-hidden="true"
              data-slot="todo-drawer-progress"
              className="inline-flex h-1 w-12 overflow-hidden rounded-full bg-[var(--border)]/65"
            >
              <span
                className="h-full rounded-full bg-[var(--accent)] transition-all duration-300"
                style={{ width: `${Math.round((doneCount / totalCount) * 100)}%` }}
              />
            </span>
          ) : null}

          <span
            data-slot="todo-drawer-counter"
            className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]"
          >
            {doneCount}/{totalCount}
          </span>

          <Tooltip content={expanded ? 'Collapse task drawer' : 'Expand task drawer'}>
            <button
              type="button"
              onClick={() => setExpanded((o) => !o)}
              aria-label={expanded ? 'Collapse task drawer' : 'Expand task drawer'}
              className="grid size-5 cursor-pointer place-items-center rounded text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              {expanded ? <ChevronDown className="size-3.5" /> : <ChevronUp className="size-3.5" />}
            </button>
          </Tooltip>

          <Tooltip content="Close task drawer">
            <button
              type="button"
              onClick={() => setDismissed(true)}
              aria-label="Close task drawer"
              data-slot="todo-drawer-close"
              className="grid size-5 cursor-pointer place-items-center rounded text-[var(--muted)]/80 transition-colors hover:text-[var(--fg)]"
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
              reducedMotion ? { duration: 0 } : { duration: 0.18, ease: [0.22, 1, 0.36, 1] }
            }
            className={cn(
              'overflow-hidden',
              spec.headerDivider && 'border-t border-[var(--border)]/50',
            )}
          >
            <div className={cn('relative', spec.bodyPad)}>
              <div
                ref={scrollRef}
                data-slot="todo-drawer-stack"
                data-visible-count={visibleTasks.length}
                className={cn(
                  'flex flex-col',
                  isScrollMode ? 'scrollbar-hide overflow-y-auto pr-2.5' : 'overflow-hidden',
                )}
                style={{
                  maxHeight: `${maxRows * spec.rowHeightPx + 4}px`,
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
                        initial={reducedMotion ? false : { opacity: 0, y: 10 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={
                          reducedMotion
                            ? { opacity: 0 }
                            : {
                                opacity: 0,
                                y: -14,
                                transition: { duration: 0.2, ease: [0.22, 1, 0.36, 1] },
                              }
                        }
                        transition={
                          reducedMotion
                            ? { duration: 0 }
                            : { duration: 0.22, ease: [0.22, 1, 0.36, 1] }
                        }
                        data-slot="todo-drawer-row"
                        data-task-status={task.status}
                        style={{ height: `${spec.rowHeightPx}px` }}
                        className={cn(
                          'relative flex min-w-0 items-center gap-2.5 text-[12.5px] leading-tight',
                          spec.accentNotch &&
                            isActive &&
                            'pl-2 before:absolute before:left-0 before:top-1.5 before:bottom-1.5 before:w-[2px] before:rounded-full before:bg-[var(--accent)]',
                          spec.monoText && 'font-mono text-[11.5px]',
                        )}
                      >
                        {spec.itemKind === 'originui' ? (
                          <div className="flex min-w-0 flex-1 items-center gap-2.5" data-todo-item-kind="originui">
                            <OriginUiCheckbox
                              id={`zenko-todo-${task.id}`}
                              checked={isDone ? true : isActive ? 'indeterminate' : false}
                              aria-label={label}
                              className="pointer-events-none"
                            />
                            <OriginUiLabel
                              htmlFor={`zenko-todo-${task.id}`}
                              className={cn(
                                'min-w-0 flex-1 truncate font-normal',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </OriginUiLabel>
                          </div>
                        ) : spec.itemKind === 'beui' ? (
                          <div className="flex min-w-0 flex-1 items-center gap-2.5" data-todo-item-kind="beui">
                            <span
                              className={cn(
                                'grid size-4 shrink-0 place-items-center rounded-full border transition-colors',
                                isDone
                                  ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                                  : isActive
                                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_16%,transparent)]'
                                    : 'border-[var(--border-strong)] bg-transparent',
                              )}
                            >
                              {isDone ? (
                                <Check className="size-2.5 stroke-[2.5]" />
                              ) : isActive ? (
                                <span className="size-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
                              ) : null}
                            </span>
                            <span
                              className={cn(
                                'min-w-0 flex-1 truncate',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </span>
                            {isActive ? (
                              <span className="shrink-0 rounded-full bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-1.5 py-0.5 font-mono text-[9.5px] font-medium text-[var(--accent)]">
                                running
                              </span>
                            ) : null}
                          </div>
                        ) : spec.itemKind === 'aui' ? (
                          <div className="flex min-w-0 flex-1 items-center gap-2" data-todo-item-kind="aui">
                            <span className="grid size-4 shrink-0 place-items-center text-[var(--muted)]">
                              {isDone ? (
                                <CheckCircle2 className="size-3.5 text-[var(--accent)]" />
                              ) : isActive ? (
                                <MinimalSpinningRing color="var(--accent)" reducedMotion={reducedMotion} />
                              ) : (
                                <Circle className="size-3 text-[var(--muted)]/50" />
                              )}
                            </span>
                            <span
                              className={cn(
                                'min-w-0 flex-1 truncate',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </span>
                            <span
                              className={cn(
                                'shrink-0 rounded-md border px-1.5 py-px font-mono text-[9.5px]',
                                isDone
                                  ? 'border-[var(--border)] text-[var(--muted)]/65'
                                  : isActive
                                    ? 'border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_10%,transparent)] text-[var(--accent)]'
                                    : 'border-[var(--border)]/65 text-[var(--muted)]/75',
                              )}
                            >
                              {isDone ? 'done' : isActive ? 'active' : 'queued'}
                            </span>
                          </div>
                        ) : spec.itemKind === 'microkit' ? (
                          <div className="flex min-w-0 flex-1 items-center gap-2.5" data-todo-item-kind="microkit">
                            <MicrokitProgressRingCheck
                              status={isDone ? 'done' : isActive ? 'active' : 'pending'}
                              reducedMotion={reducedMotion}
                            />
                            <span
                              className={cn(
                                'min-w-0 flex-1 truncate',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </span>
                          </div>
                        ) : spec.itemKind === 'kokonut' ? (
                          <div
                            data-todo-item-kind="kokonut"
                            className={cn(
                              'flex min-w-0 flex-1 items-center gap-2 rounded-lg px-2 py-0.5 transition-colors',
                              isActive && 'bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))]',
                            )}
                          >
                            <span
                              className={cn(
                                'grid size-4 shrink-0 place-items-center rounded-md border text-[10px] font-mono',
                                isDone
                                  ? 'border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
                                  : isActive
                                    ? 'border-[var(--accent)] text-[var(--accent)]'
                                    : 'border-[var(--border)] text-[var(--muted)]/60',
                              )}
                            >
                              {isDone ? <Check className="size-2.5 stroke-[2.5]" /> : idx + 1}
                            </span>
                            <span
                              className={cn(
                                'min-w-0 flex-1 truncate',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </span>
                          </div>
                        ) : (
                          <>
                            <span className="grid size-4 shrink-0 place-items-center text-[var(--muted)]">
                              {isDone ? (
                                spec.squareCheck ? (
                                  <span className="grid size-3.5 place-items-center rounded-[3px] border border-[var(--border-strong)] text-[var(--muted)]">
                                    <Check className="size-2.5" strokeWidth={2.2} />
                                  </span>
                                ) : (
                                  <CheckCircle2 className="size-3.5 text-[var(--muted)]/80" />
                                )
                              ) : isActive ? (
                                <MinimalSpinningRing
                                  color={spec.activeRingColor}
                                  reducedMotion={reducedMotion}
                                />
                              ) : spec.numbered ? (
                                <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]/75">
                                  {String(idx + 1).padStart(2, '0')}
                                </span>
                              ) : spec.squareCheck ? (
                                <span className="size-3.5 rounded-[3px] border border-[var(--border-strong)]/80" />
                              ) : (
                                <Circle className="size-3.5 text-[var(--muted)]/50" strokeDasharray="2.5 2" />
                              )}
                            </span>

                            {spec.activeCaret && isActive ? (
                              <span aria-hidden="true" className="-ml-1 shrink-0 text-[var(--accent)]">
                                ›
                              </span>
                            ) : null}

                            <span
                              className={cn(
                                'min-w-0 flex-1 truncate',
                                isDone
                                  ? 'text-[var(--muted)]/60 line-through'
                                  : isActive
                                    ? 'font-medium text-[var(--fg)]'
                                    : 'text-[var(--muted)]/85',
                              )}
                            >
                              {label}
                            </span>
                          </>
                        )}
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
                  insetPx={4}
                  chatScoped={true}
                />
              ) : null}

              {hiddenBelowCount > 0 ? (
                <div
                  data-slot="todo-drawer-more-hint"
                  className="pt-1 pl-6 font-mono text-[10.5px] text-[var(--muted)]/65"
                >
                  +{hiddenBelowCount} more {hiddenBelowCount === 1 ? 'task' : 'tasks'}
                </div>
              ) : null}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </motion.div>
  )
})
