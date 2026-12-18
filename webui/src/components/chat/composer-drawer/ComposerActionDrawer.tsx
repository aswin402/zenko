'use client'

import { memo, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { ChevronDown, GitBranch, Pause } from 'lucide-react'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import {
  DrawerButtonStyleContext,
  resolveDrawerButtonConfig,
  resolveDrawerShapeClass,
} from '@/components/chat/composer-drawer/primitives'
import {
  TodoDrawerBody,
  computeTodoDrawerSnapshot,
  resolveTodoDrawerStyle,
} from '@/components/chat/ComposerTodoDrawer'
import { ApprovalPanel } from '@/components/chat/composer-drawer/panels/ApprovalPanel'
import { ClarificationPanel } from '@/components/chat/composer-drawer/panels/ClarificationPanel'
import { PlanGatePanel } from '@/components/chat/composer-drawer/panels/PlanGatePanel'
import { QueueBranchPanel } from '@/components/chat/composer-drawer/panels/QueueBranchPanel'
import { RecoveryPanel } from '@/components/chat/composer-drawer/panels/RecoveryPanel'
import { WorkersPanel } from '@/components/chat/composer-drawer/panels/WorkersPanel'
import {
  DRAWER_SLOT_REGISTRY,
  computeActiveDrawerSlots,
  filterActiveDrawerWorkers,
  type ComposerDrawerData,
  type ComposerDrawerSlotId,
} from '@/components/chat/composer-drawer/registry'
import {
  computeNextDrawerState,
  createInitialDrawerState,
  drawerSelectSlot,
  drawerToggleExpanded,
  resolveVisibleDrawerSlot,
} from '@/components/chat/composer-drawer/state'
import { resolveComponentChrome } from '@/lib/chrome'
import { resolveDrawerMotion } from '@/lib/menu-motion'
import type { ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'

export interface ComposerActionDrawerProps {
  data: ComposerDrawerData
  chatSlot?: ComponentSlots['chat_page']
  /** Active chat session identifier so collapse/selection state resets cleanly across session switches. */
  sessionKey?: string | null
  /** Global chat-box menu animation preset inherited when drawer animation is 'inherit'. */
  menuOpenAnimation?: string
  /** Optional Studio preview overrides. */
  previewInitialSlot?: ComposerDrawerSlotId | null
  defaultExpanded?: boolean
  className?: string
}

type DrawerSwitcherStyleKey =
  | 'minimal_text'
  | 'underline_tabs'
  | 'soft_pills'
  | 'accent_tint'
  | 'bordered_pills'
  | 'segmented_bar'

interface DrawerSwitcherStyleSpec {
  readonly listClass: string
  readonly tabBase: string
  readonly useShape: boolean
  readonly active: string
  readonly inactive: string
  readonly activeBadge: string
  readonly inactiveBadge: string
}

const DRAWER_SWITCHER_STYLE_TABLE: Readonly<Record<DrawerSwitcherStyleKey, DrawerSwitcherStyleSpec>> = {
  minimal_text: {
    listClass: 'gap-1',
    tabBase: 'border border-transparent px-2 py-0.5 text-[11.5px]',
    useShape: true,
    active: 'bg-[var(--surface)]/75 font-medium text-[var(--fg)]',
    inactive: 'bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/45 hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--fg)]/75',
    inactiveBadge: 'text-[var(--muted)]/80',
  },
  underline_tabs: {
    listClass: 'gap-2.5',
    tabBase: 'border-b-2 px-0.5 py-0.5 text-[11.5px]',
    useShape: false,
    active: 'border-[var(--accent)] font-medium text-[var(--fg)]',
    inactive: 'border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--accent)]',
    inactiveBadge: 'text-[var(--muted)]/80',
  },
  soft_pills: {
    listClass: 'gap-1',
    tabBase: 'border border-transparent px-2.5 py-0.5 text-[11.5px]',
    useShape: true,
    active: 'bg-[var(--surface)] font-medium text-[var(--fg)]',
    inactive: 'bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/55 hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--muted)]',
    inactiveBadge: 'text-[var(--muted)]/75',
  },
  accent_tint: {
    listClass: 'gap-1',
    tabBase: 'border px-2.5 py-0.5 text-[11.5px]',
    useShape: true,
    active:
      'border-[color-mix(in_srgb,var(--accent)_38%,transparent)] bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] font-medium text-[var(--accent)]',
    inactive: 'border-transparent bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/55 hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--accent)]/90',
    inactiveBadge: 'text-[var(--muted)]/75',
  },
  bordered_pills: {
    listClass: 'gap-1',
    tabBase: 'border px-2 py-0.5 text-[11.5px]',
    useShape: true,
    active: 'border-[var(--border-strong)] bg-[var(--surface)] font-medium text-[var(--fg)]',
    inactive: 'border-transparent bg-transparent text-[var(--muted)] hover:border-[var(--border)]/70 hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--muted)]',
    inactiveBadge: 'text-[var(--muted)]/80',
  },
  segmented_bar: {
    listClass: 'gap-0.5 rounded-[var(--radius-sm)] bg-[var(--surface)]/80 p-0.5',
    tabBase: 'border border-transparent px-2 py-0.5 text-[11.5px]',
    useShape: true,
    active: 'bg-[var(--card)] font-medium text-[var(--fg)] shadow-xs',
    inactive: 'bg-transparent text-[var(--muted)] hover:text-[var(--fg)]',
    activeBadge: 'text-[var(--fg)]/75',
    inactiveBadge: 'text-[var(--muted)]/75',
  },
}

function resolveDrawerSwitcherStyle(raw?: string): {
  key: DrawerSwitcherStyleKey
  spec: DrawerSwitcherStyleSpec
} {
  const key = (
    raw && raw in DRAWER_SWITCHER_STYLE_TABLE ? raw : 'minimal_text'
  ) as DrawerSwitcherStyleKey
  return { key, spec: DRAWER_SWITCHER_STYLE_TABLE[key] }
}

function formatSlotBadge(
  slotId: ComposerDrawerSlotId,
  data: ComposerDrawerData,
  todoDone: number,
  todoTotal: number,
): string {
  switch (slotId) {
    case 'approval':
      return String(data.pendingApprovals?.length ?? 0)
    case 'clarification':
      return String(data.pendingClarifications?.length ?? 0)
    case 'plan_gate':
      return 'plan'
    case 'recovery':
      return data.liveTurnError ? 'error' : 'paused'
    case 'queue_branch': {
      const q = data.queuedPrompts?.length ?? 0
      if (q > 0 && data.branchEditBanner) return `${q}+1`
      if (q > 0) return String(q)
      return 'branch'
    }
    case 'todos':
      return `${todoDone}/${todoTotal}`
    case 'workers': {
      const { activeSubagents, activeJobs } = filterActiveDrawerWorkers(
        data.subagents,
        data.backgroundJobs,
      )
      return String(activeSubagents.length + activeJobs.length)
    }
  }
}

function formatCollapsedPreview(
  slotId: ComposerDrawerSlotId,
  data: ComposerDrawerData,
  activeTodoLabel?: string,
): string | null {
  switch (slotId) {
    case 'approval':
      return data.pendingApprovals?.[0]?.tool_name || null
    case 'clarification':
      return data.pendingClarifications?.[0]?.question || null
    case 'plan_gate':
      return 'Read-only planning active'
    case 'recovery':
      return data.liveTurnError?.title || data.stoppedRun?.reason || 'Generation paused'
    case 'queue_branch':
      return (
        data.queuedPrompts?.[0]?.text ||
        (data.branchEditBanner ? 'Editing previous turn' : null)
      )
    case 'todos':
      return activeTodoLabel || null
    case 'workers': {
      const { activeSubagents, activeJobs } = filterActiveDrawerWorkers(
        data.subagents,
        data.backgroundJobs,
      )
      return activeSubagents[0]?.role || activeJobs[0]?.label || activeJobs[0]?.command || null
    }
  }
}

/**
 * Common docked Prompt Input Shell Action Drawer.
 *
 * Normally completely hidden when idle. Whenever Zenko activates any of the 7
 * interactive or live-status workflows (Approvals, Clarifications, Plan Gate,
 * Turn Recovery, Queued/Branch Prompts, Session Todos, or Active Workers), it
 * glides open flush above the PromptInput shell with priority preemption,
 * automatic blocking auto-expand + restore, and a compact multi-slot header
 * switcher that only appears when 2+ panels are simultaneously active.
 */
export const ComposerActionDrawer = memo(function ComposerActionDrawer({
  data,
  chatSlot,
  sessionKey,
  menuOpenAnimation,
  previewInitialSlot = null,
  defaultExpanded = true,
  className,
}: ComposerActionDrawerProps) {
  const reducedMotion = useReducedMotion() === true
  const bodyScrollRef = useRef<HTMLDivElement>(null)
  const prevSessionKeyRef = useRef(sessionKey)
  const [showTodoCompletedPeek, setShowTodoCompletedPeek] = useState(false)

  const autoExpandBlocking = chatSlot?.composer_drawer_auto_expand_blocking !== false
  const showMultiSwitcher = chatSlot?.composer_drawer_show_switcher !== false
  const { key: switcherStyleKey, spec: switcherStyle } = resolveDrawerSwitcherStyle(
    chatSlot?.composer_drawer_switcher_style,
  )
  const drawerChrome = resolveComponentChrome(chatSlot, 'composer_drawer')
  const buttonConfig = useMemo(() => resolveDrawerButtonConfig(chatSlot), [chatSlot])
  const shapeCls = resolveDrawerShapeClass(buttonConfig.shape)
  const resolvedAnimKey =
    chatSlot?.composer_drawer_animation && chatSlot.composer_drawer_animation !== 'inherit'
      ? chatSlot.composer_drawer_animation
      : menuOpenAnimation ||
        (typeof document !== 'undefined' ? document.documentElement.dataset.menuOpenAnim : undefined) ||
        chatSlot?.composer_menu_animation ||
        'transitions_dropdown'
  const drawerMotion = useMemo(
    () => resolveDrawerMotion(resolvedAnimKey, reducedMotion),
    [resolvedAnimKey, reducedMotion],
  )

  const activeSlots = useMemo(
    () => computeActiveDrawerSlots(data, chatSlot),
    [data, chatSlot],
  )

  const [machine, setMachine] = useState(() =>
    createInitialDrawerState(previewInitialSlot, defaultExpanded),
  )

  useEffect(() => {
    if (prevSessionKeyRef.current !== sessionKey) {
      prevSessionKeyRef.current = sessionKey
      setShowTodoCompletedPeek(false)
      setMachine(
        computeNextDrawerState(
          createInitialDrawerState(previewInitialSlot, defaultExpanded),
          activeSlots,
          autoExpandBlocking,
        ),
      )
      return
    }
    setMachine((prev) => computeNextDrawerState(prev, activeSlots, autoExpandBlocking))
  }, [sessionKey, activeSlots, autoExpandBlocking, previewInitialSlot, defaultExpanded])

  const visibleSlot = resolveVisibleDrawerSlot(machine, activeSlots)
  const isOpen = visibleSlot !== null && activeSlots.length > 0

  // Todo header telemetry (reused cleanly for header counter & peek button)
  const todoTasks = data.sessionTasks ?? []
  const maxTodoRows = Math.max(2, Math.min(6, Math.round(Number(chatSlot?.todo_drawer_max_rows ?? 4))))
  const autoHideDoneTodos = chatSlot?.todo_drawer_auto_hide_done !== false
  const todoSpec = resolveTodoDrawerStyle(chatSlot?.task_list_style)
  const todoSnapshot = useMemo(
    () => computeTodoDrawerSnapshot(todoTasks, autoHideDoneTodos, showTodoCompletedPeek, maxTodoRows),
    [todoTasks, autoHideDoneTodos, showTodoCompletedPeek, maxTodoRows],
  )

  const slotSpec = visibleSlot ? DRAWER_SLOT_REGISTRY[visibleSlot] : null
  const SlotIcon =
    visibleSlot === 'recovery' && data.stoppedRun && !data.liveTurnError
      ? Pause
      : visibleSlot === 'queue_branch' &&
          (data.queuedPrompts?.length ?? 0) === 0 &&
          data.branchEditBanner
        ? GitBranch
        : slotSpec?.icon ?? Pause
  const hasMultipleSlots = activeSlots.length >= 2 && showMultiSwitcher
  const activeTodoLabel =
    todoSnapshot.activeTask?.active_label || todoSnapshot.activeTask?.title || undefined
  const collapsedSummary =
    visibleSlot && !machine.expanded
      ? formatCollapsedPreview(visibleSlot, data, activeTodoLabel)
      : null
  const primaryBadge = visibleSlot
    ? formatSlotBadge(visibleSlot, data, todoSnapshot.doneCount, todoSnapshot.totalCount)
    : ''

  const renderSlotBody = (slotId: ComposerDrawerSlotId): ReactNode => {
    switch (slotId) {
      case 'approval':
        return (
          <ApprovalPanel
            approvals={data.pendingApprovals ?? []}
            chatSlot={chatSlot}
            onResolve={data.onResolveApproval}
          />
        )
      case 'clarification':
        return (
          <ClarificationPanel
            clarifications={data.pendingClarifications ?? []}
            chatSlot={chatSlot}
            onResolve={data.onResolveClarification}
          />
        )
      case 'plan_gate':
        return (
          <PlanGatePanel
            isRunning={data.isRunning}
            sessionTasks={data.sessionTasks}
            chatSlot={chatSlot}
            onApprovePlan={data.onApprovePlan}
          />
        )
      case 'recovery':
        return (
          <RecoveryPanel
            liveTurnError={data.liveTurnError}
            stoppedRun={data.stoppedRun}
            activeModel={data.activeModel}
            chatSlot={chatSlot}
            onRetryTurn={data.onRetryTurn}
            onDismissTurnError={data.onDismissTurnError}
            onSwitchModel={data.onSwitchModel}
            onContinueStopped={data.onContinueStopped}
            onDiscardStopped={data.onDiscardStopped}
          />
        )
      case 'queue_branch':
        return (
          <QueueBranchPanel
            queuedPrompts={data.queuedPrompts}
            branchEditBanner={data.branchEditBanner}
            chatSlot={chatSlot}
            onPromoteQueued={data.onPromoteQueued}
            onCancelQueued={data.onCancelQueued}
            onCancelBranchEdit={data.onCancelBranchEdit}
          />
        )
      case 'todos':
        return (
          <TodoDrawerBody
            tasks={todoTasks}
            chatSlot={chatSlot}
            showCompletedPeek={showTodoCompletedPeek}
          />
        )
      case 'workers':
        return (
          <WorkersPanel
            subagents={data.subagents}
            backgroundJobs={data.backgroundJobs}
            chatSlot={chatSlot}
            onOpenSubagent={data.onOpenSubagent}
            onKillSubagent={data.onKillSubagent}
            onStopJob={data.onStopJob}
          />
        )
    }
  }

  const showHeaderDivider = Boolean(chatSlot?.composer_drawer_header_divider)
  const needsScrollCap = visibleSlot !== 'todos'

  return (
    <DrawerButtonStyleContext.Provider value={buttonConfig}>
      <AnimatePresence initial={false}>
        {isOpen && visibleSlot && slotSpec ? (
          <motion.div
            key="composer-action-drawer-envelope"
            data-slot="composer-action-drawer-envelope"
            data-drawer-anim={resolvedAnimKey}
            initial={drawerMotion.outerInitial}
            animate={drawerMotion.outerAnimate}
            exit={drawerMotion.outerExit}
            transition={drawerMotion.outerTransition}
            className="relative -mb-[1px] w-full min-w-0 overflow-hidden"
          >
            <motion.div
              data-slot="composer-action-drawer"
              data-active-slot={visibleSlot}
              data-slot-count={activeSlots.length}
              data-expanded={machine.expanded ? 'true' : 'false'}
              data-drawer-anim={resolvedAnimKey}
              initial={drawerMotion.innerInitial}
              animate={drawerMotion.innerAnimate}
              exit={drawerMotion.innerExit}
              transition={drawerMotion.innerTransition}
              style={{ transformOrigin: drawerMotion.transformOrigin }}
              className={cn(
                'relative mx-2.5 overflow-hidden rounded-t-[14px] border border-b-0 border-[var(--border)] bg-[var(--card)]/96 backdrop-blur-md will-change-[transform,opacity,filter]',
                drawerChrome,
                className,
              )}
            >
      {/* Unified Minimal Header Row (Single Title when 1 slot, Compact Switcher Pills when 2+ slots) */}
      <div
        className={cn(
          'flex min-w-0 items-center justify-between gap-2',
          visibleSlot === 'todos' ? todoSpec.headerPad : 'px-3.5 py-2',
        )}
      >
        {hasMultipleSlots ? (
          <div
            role="tablist"
            aria-label="Active composer panels"
            data-slot="composer-drawer-switcher"
            data-switcher-style={switcherStyleKey}
            className={cn(
              'scrollbar-hide flex min-w-0 flex-1 items-center overflow-x-auto',
              switcherStyle.listClass,
            )}
          >
            {activeSlots.map((id) => {
              const s = DRAWER_SLOT_REGISTRY[id]
              const Icon = s.icon
              const isSelected = id === visibleSlot
              const badge = formatSlotBadge(id, data, todoSnapshot.doneCount, todoSnapshot.totalCount)
              return (
                <button
                  key={id}
                  role="tab"
                  type="button"
                  aria-selected={isSelected}
                  data-slot={`drawer-tab-${id}`}
                  onClick={() => setMachine((prev) => drawerSelectSlot(prev, id))}
                  className={cn(
                    'inline-flex shrink-0 cursor-pointer items-center gap-1.5 transition-colors',
                    switcherStyle.tabBase,
                    switcherStyle.useShape && shapeCls,
                    isSelected ? switcherStyle.active : switcherStyle.inactive,
                  )}
                >
                  <Icon
                    aria-hidden="true"
                    className={cn(
                      'size-3 shrink-0',
                      isSelected || s.blocking ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
                    )}
                  />
                  <span>{s.shortLabel}</span>
                  <span
                    className={cn(
                      'font-mono text-[10px] tabular-nums',
                      isSelected ? switcherStyle.activeBadge : switcherStyle.inactiveBadge,
                    )}
                  >
                    {badge}
                  </span>
                </button>
              )
            })}
          </div>
        ) : (
          <button
            type="button"
            onClick={() => setMachine((prev) => drawerToggleExpanded(prev))}
            aria-expanded={machine.expanded}
            data-slot="composer-drawer-toggle"
            className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left transition-colors hover:text-[var(--fg)]"
          >
            <SlotIcon
              aria-hidden="true"
              className={cn(
                'size-3.5 shrink-0',
                slotSpec.blocking ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
              )}
            />
            <span
              className={cn(
                'shrink-0 text-[12.5px] font-medium text-[var(--fg)]/92',
                visibleSlot === 'todos' && todoSpec.monoText && 'font-mono text-[11.5px]',
              )}
            >
              {visibleSlot === 'recovery' && data.stoppedRun && !data.liveTurnError
                ? 'Generation Paused'
                : visibleSlot === 'queue_branch' &&
                    (data.queuedPrompts?.length ?? 0) === 0 &&
                    data.branchEditBanner
                  ? 'Branch Edit'
                  : slotSpec.label}
            </span>
            {collapsedSummary ? (
              <span className="min-w-0 truncate text-[12px] text-[var(--muted)]">
                · {collapsedSummary}
              </span>
            ) : null}
          </button>
        )}

        {/* Right Header Telemetry & Collapse Chevron */}
        <div className="flex shrink-0 items-center gap-1.5">
          {visibleSlot === 'todos' && autoHideDoneTodos && todoSnapshot.doneCount > 0 ? (
            <Tooltip
              content={
                showTodoCompletedPeek
                  ? 'Return to sliding active stack'
                  : 'Peek at completed tasks'
              }
            >
              <button
                type="button"
                onClick={() => {
                  setShowTodoCompletedPeek((v) => !v)
                  if (!machine.expanded) {
                    setMachine((prev) => ({ ...prev, expanded: true }))
                  }
                }}
                data-slot="todo-drawer-peek-done"
                className={cn(
                  'cursor-pointer border px-1.5 py-0.5 font-mono text-[10px] leading-none transition-colors',
                  shapeCls,
                  showTodoCompletedPeek
                    ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                    : 'border-transparent text-[var(--muted)] hover:border-[var(--border)] hover:text-[var(--fg)]',
                )}
              >
                {showTodoCompletedPeek ? 'Stack' : `${todoSnapshot.doneCount} done`}
              </button>
            </Tooltip>
          ) : null}

          {visibleSlot === 'todos' && todoSpec.showProgressBar && todoSnapshot.totalCount > 0 ? (
            <span
              aria-hidden="true"
              data-slot="todo-drawer-progress"
              className="inline-flex h-1 w-12 overflow-hidden rounded-full bg-[var(--border)]/65"
            >
              <span
                className="h-full rounded-full bg-[var(--accent)] transition-all duration-300"
                style={{
                  width: `${Math.round((todoSnapshot.doneCount / todoSnapshot.totalCount) * 100)}%`,
                }}
              />
            </span>
          ) : null}

          {!hasMultipleSlots ? (
            <span
              data-slot="composer-drawer-counter"
              className="font-mono text-[11px] tabular-nums text-[var(--muted)]"
            >
              {primaryBadge}
            </span>
          ) : null}

          <Tooltip content={machine.expanded ? 'Collapse drawer' : 'Expand drawer'}>
            <button
              type="button"
              onClick={() => setMachine((prev) => drawerToggleExpanded(prev))}
              aria-label={machine.expanded ? 'Collapse drawer' : 'Expand drawer'}
              className="grid size-5 cursor-pointer place-items-center rounded text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              <motion.span
                aria-hidden="true"
                animate={{ rotate: machine.expanded ? 0 : 180 }}
                transition={
                  reducedMotion || resolvedAnimKey === 'instant'
                    ? { duration: 0 }
                    : { duration: 0.22, ease: [0.22, 1, 0.36, 1] }
                }
                className="grid place-items-center"
              >
                <ChevronDown className="size-3.5" />
              </motion.span>
            </button>
          </Tooltip>
        </div>
      </div>

      {/* Expandable Frameless Slot Body */}
      <AnimatePresence initial={false}>
        {machine.expanded ? (
          <motion.div
            key="composer-drawer-collapse-shell"
            initial={reducedMotion || resolvedAnimKey === 'instant' ? false : { opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={
              reducedMotion || resolvedAnimKey === 'instant'
                ? { opacity: 0 }
                : { opacity: 0, height: 0 }
            }
            transition={drawerMotion.bodyTransition}
            className={cn(
              'overflow-hidden',
              showHeaderDivider && 'border-t border-[var(--border)]/50',
            )}
          >
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={visibleSlot}
                initial={drawerMotion.slotInitial}
                animate={drawerMotion.slotAnimate}
                exit={drawerMotion.slotExit}
                transition={drawerMotion.slotTransition}
                className="relative"
              >
                {needsScrollCap ? (
                  <div className="relative">
                    <div
                      ref={bodyScrollRef}
                      className="scrollbar-hide max-h-[290px] overflow-y-auto pt-1.5"
                    >
                      {renderSlotBody(visibleSlot)}
                    </div>
                    <CompactScrollOverlay
                      targetRef={bodyScrollRef}
                      minThumbPx={10}
                      maxThumbPx={18}
                      insetPx={4}
                      chatScoped={true}
                    />
                  </div>
                ) : (
                  renderSlotBody(visibleSlot)
                )}
              </motion.div>
            </AnimatePresence>
          </motion.div>
        ) : null}
      </AnimatePresence>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </DrawerButtonStyleContext.Provider>
  )
})
