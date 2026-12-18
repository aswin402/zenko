'use client'

import { memo, useState, type ReactNode } from 'react'
import { ListChecks, Play, Shield, X } from 'lucide-react'
import {
  DrawerMetaChip,
  DrawerPillButton,
} from '@/components/chat/composer-drawer/primitives'
import {
  resolvePlanGateDrawerVariant,
  type PlanGateDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
import type { ComponentSlots, SessionTask } from '@/lib/types'

interface PlanGateRenderProps {
  isRunning: boolean
  busy: boolean
  taskCount: number
  onApprove: (targetMode: 'autonomous' | 'balanced') => void
}

function PlanBarBody({ isRunning, busy, taskCount, onApprove }: PlanGateRenderProps) {
  const disabled = isRunning || busy
  return (
    <div className="flex flex-wrap items-center justify-between gap-2.5">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <Shield className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="truncate text-[12px] text-[var(--fg)]/90">Read-only planning</span>
        {taskCount > 0 ? (
          <DrawerMetaChip>
            <ListChecks className="size-2.5" />
            <span>
              {taskCount} {taskCount === 1 ? 'step' : 'steps'}
            </span>
          </DrawerMetaChip>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <DrawerPillButton tone="ghost" disabled={disabled} onClick={() => onApprove('balanced')}>
          <X className="size-3" />
          <span>Exit</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" disabled={disabled} onClick={() => onApprove('autonomous')}>
          <Play className="size-3" />
          <span>Approve &amp; Run</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function PlanChecklistBody({ isRunning, busy, taskCount, onApprove }: PlanGateRenderProps) {
  const disabled = isRunning || busy
  return (
    <div className="flex flex-wrap items-center justify-between gap-2">
      <div className="flex flex-wrap items-center gap-1.5">
        <DrawerMetaChip accent>
          <Shield className="size-2.5" />
          <span>read-only</span>
        </DrawerMetaChip>
        <DrawerMetaChip>
          <ListChecks className="size-2.5" />
          <span>{taskCount > 0 ? `${taskCount} steps` : 'drafting'}</span>
        </DrawerMetaChip>
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <DrawerPillButton tone="subtle" disabled={disabled} onClick={() => onApprove('balanced')}>
          <X className="size-3" />
          <span>Balanced</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" disabled={disabled} onClick={() => onApprove('autonomous')}>
          <Play className="size-3" />
          <span>Approve &amp; Run</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function CompactMonoPlanBody({ isRunning, busy, taskCount, onApprove }: PlanGateRenderProps) {
  const disabled = isRunning || busy
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px]">
      <div className="flex items-center gap-1.5 text-[var(--muted)]">
        <Shield className="size-3 text-[var(--accent)]" />
        <span className="text-[var(--fg)]">plan</span>
        <span>· read-only{taskCount > 0 ? ` · ${taskCount} steps` : ''}</span>
      </div>
      <div className="flex items-center gap-1">
        <DrawerPillButton tone="ghost" compact disabled={disabled} onClick={() => onApprove('balanced')}>
          <X className="size-2.5" />
          <span>exit</span>
        </DrawerPillButton>
        <DrawerPillButton tone="primary" compact disabled={disabled} onClick={() => onApprove('autonomous')}>
          <Play className="size-2.5" />
          <span>run</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function AccentRailPlanBody(props: PlanGateRenderProps) {
  return (
    <div className="border-l-2 border-[var(--accent)] pl-3">
      <PlanBarBody {...props} />
    </div>
  )
}

const PLAN_GATE_RENDERERS: Readonly<
  Record<PlanGateDrawerVariant, (props: PlanGateRenderProps) => ReactNode>
> = {
  drawer_plan_bar: PlanBarBody,
  drawer_plan_checklist: PlanChecklistBody,
  drawer_compact_mono: CompactMonoPlanBody,
  drawer_accent_rail: AccentRailPlanBody,
}

export const PlanGatePanel = memo(function PlanGatePanel({
  isRunning = false,
  sessionTasks = [],
  chatSlot,
  onApprovePlan,
}: {
  isRunning?: boolean
  sessionTasks?: readonly SessionTask[]
  chatSlot?: ComponentSlots['chat_page']
  onApprovePlan?: (targetMode: 'autonomous' | 'balanced') => void | Promise<void>
}) {
  const [busy, setBusy] = useState(false)
  const variant = resolvePlanGateDrawerVariant(chatSlot?.mode_float_menu_style)
  const Renderer = PLAN_GATE_RENDERERS[variant]

  if (!onApprovePlan) return null

  const handleApprove = async (targetMode: 'autonomous' | 'balanced') => {
    if (busy || isRunning) return
    setBusy(true)
    try {
      await onApprovePlan(targetMode)
    } finally {
      setBusy(false)
    }
  }

  return (
    <div data-slot="drawer-plan-gate-panel" data-plan-variant={variant} className="px-3.5 pb-2.5 pt-1">
      <Renderer
        isRunning={isRunning}
        busy={busy}
        taskCount={sessionTasks.length}
        onApprove={(mode) => void handleApprove(mode)}
      />
    </div>
  )
})
