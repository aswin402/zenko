import type { LucideIcon } from 'lucide-react'
import {
  AlertTriangle,
  Bot,
  CircleHelp,
  Compass,
  Layers,
  ListTodo,
  ShieldAlert,
} from 'lucide-react'
import type {
  ApprovalRecord,
  AskUserResolution,
  BackgroundJob,
  ClarificationRecord,
  ComponentSlots,
  PermissionMode,
  QueuedPrompt,
  SessionTask,
  SubagentRecord,
} from '@/lib/types'
import { hasActiveTodoDrawerTasks } from '@/components/chat/ComposerTodoDrawer'

export type ComposerDrawerSlotId =
  | 'approval'
  | 'clarification'
  | 'plan_gate'
  | 'recovery'
  | 'queue_branch'
  | 'todos'
  | 'workers'

export interface DrawerSlotSpec {
  readonly id: ComposerDrawerSlotId
  readonly priority: number
  readonly label: string
  readonly shortLabel: string
  readonly blocking: boolean
  readonly autoExpand: boolean
  readonly icon: LucideIcon
}

export const DRAWER_SLOT_REGISTRY: Readonly<Record<ComposerDrawerSlotId, DrawerSlotSpec>> = {
  approval: {
    id: 'approval',
    priority: 1,
    label: 'Permission Required',
    shortLabel: 'Approval',
    blocking: true,
    autoExpand: true,
    icon: ShieldAlert,
  },
  clarification: {
    id: 'clarification',
    priority: 2,
    label: 'Input Needed',
    shortLabel: 'Question',
    blocking: true,
    autoExpand: true,
    icon: CircleHelp,
  },
  plan_gate: {
    id: 'plan_gate',
    priority: 3,
    label: 'Plan Mode',
    shortLabel: 'Plan',
    blocking: false,
    autoExpand: true,
    icon: Compass,
  },
  recovery: {
    id: 'recovery',
    priority: 4,
    label: 'Turn Interrupted',
    shortLabel: 'Recovery',
    blocking: false,
    autoExpand: true,
    icon: AlertTriangle,
  },
  queue_branch: {
    id: 'queue_branch',
    priority: 5,
    label: 'Queued Prompts',
    shortLabel: 'Queue',
    blocking: false,
    autoExpand: true,
    icon: Layers,
  },
  todos: {
    id: 'todos',
    priority: 6,
    label: 'Session Tasks',
    shortLabel: 'Tasks',
    blocking: false,
    autoExpand: false,
    icon: ListTodo,
  },
  workers: {
    id: 'workers',
    priority: 7,
    label: 'Active Workers',
    shortLabel: 'Workers',
    blocking: false,
    autoExpand: false,
    icon: Bot,
  },
}

export const DRAWER_SLOT_ORDER: readonly ComposerDrawerSlotId[] = (
  Object.values(DRAWER_SLOT_REGISTRY) as DrawerSlotSpec[]
)
  .slice()
  .sort((a, b) => a.priority - b.priority)
  .map((s) => s.id)

/* ── Drawer-Native Frameless Variants & Backward-Compatible Legacy Maps ───── */

export type ApprovalDrawerVariant =
  | 'drawer_minimal'
  | 'drawer_scope_clean'
  | 'drawer_scope_audit'
  | 'drawer_hold_confirm'
  | 'drawer_keycap_bar'
  | 'drawer_compact_mono'

const APPROVAL_VARIANT_ALIASES: Readonly<Record<string, ApprovalDrawerVariant>> = {
  drawer_minimal: 'drawer_minimal',
  drawer_scope_clean: 'drawer_scope_clean',
  drawer_scope_audit: 'drawer_scope_audit',
  drawer_hold_confirm: 'drawer_hold_confirm',
  drawer_keycap_bar: 'drawer_keycap_bar',
  drawer_compact_mono: 'drawer_compact_mono',
  // Legacy standalone-card aliases mapped cleanly to frameless drawer variants
  chatcn_approval: 'drawer_minimal',
  ai_elements_confirmation: 'drawer_minimal',
  beui_approval_card: 'drawer_minimal',
  beautifului_approval_card: 'drawer_minimal',
  aui_approval_card: 'drawer_scope_audit',
  aui_permission_grant: 'drawer_scope_audit',
  uistacks_approval_request: 'drawer_scope_audit',
  beui_tool_approval: 'drawer_keycap_bar',
  kokonut_approval: 'drawer_hold_confirm',
  easeui_tool_approval: 'drawer_compact_mono',
  easeui_approval: 'drawer_compact_mono',
}

export function resolveApprovalDrawerVariant(raw?: string): ApprovalDrawerVariant {
  return (raw && APPROVAL_VARIANT_ALIASES[raw]) || 'drawer_minimal'
}

export type ClarificationDrawerVariant =
  | 'minimal_clean'
  | 'minimal_hairline'
  | 'minimal_rail'
  | 'minimal_pills'
  | 'minimal_terminal'
  | 'drawer_option_clean'
  | 'drawer_option_list'
  | 'drawer_wizard_step'

const CLARIFICATION_VARIANT_ALIASES: Readonly<Record<string, ClarificationDrawerVariant>> = {
  minimal_clean: 'minimal_clean',
  minimal_hairline: 'minimal_hairline',
  minimal_rail: 'minimal_rail',
  minimal_pills: 'minimal_pills',
  minimal_terminal: 'minimal_terminal',
  drawer_option_clean: 'drawer_option_clean',
  drawer_option_list: 'drawer_option_list',
  drawer_wizard_step: 'drawer_wizard_step',
  // Legacy aliases
  minimal_sheet: 'minimal_hairline',
  compact: 'minimal_hairline',
  card: 'drawer_option_list',
  beui_approval_card: 'drawer_option_list',
  aui_option_list: 'drawer_option_list',
  shadcn_questionnaire: 'drawer_option_list',
  beui_pro_questionnaire: 'drawer_option_list',
  kobra_question_card: 'minimal_rail',
  uistacks_clarifying_question: 'minimal_hairline',
  aui_question_flow: 'drawer_wizard_step',
}

export function resolveClarificationDrawerVariant(raw?: string): ClarificationDrawerVariant {
  return (raw && CLARIFICATION_VARIANT_ALIASES[raw]) || 'minimal_hairline'
}

export type RecoveryDrawerVariant =
  | 'drawer_recovery_bar'
  | 'drawer_diagnostic'
  | 'drawer_minimal_strip'
  | 'drawer_accent_rail'

const RECOVERY_VARIANT_ALIASES: Readonly<Record<string, RecoveryDrawerVariant>> = {
  drawer_recovery_bar: 'drawer_recovery_bar',
  drawer_diagnostic: 'drawer_diagnostic',
  drawer_minimal_strip: 'drawer_minimal_strip',
  drawer_accent_rail: 'drawer_accent_rail',
  // Legacy aliases
  beui_alert: 'drawer_recovery_bar',
  rate_limit_inline: 'drawer_recovery_bar',
  rate_limit_docked: 'drawer_recovery_bar',
  aui_stopped_run: 'drawer_recovery_bar',
  aui_error_state: 'drawer_diagnostic',
  easeui_alert: 'drawer_accent_rail',
  compact_bar: 'drawer_minimal_strip',
}

export function resolveRecoveryDrawerVariant(raw?: string): RecoveryDrawerVariant {
  return (raw && RECOVERY_VARIANT_ALIASES[raw]) || 'drawer_recovery_bar'
}

export type PlanGateDrawerVariant =
  | 'drawer_plan_bar'
  | 'drawer_plan_checklist'
  | 'drawer_compact_mono'
  | 'drawer_accent_rail'

const PLAN_GATE_VARIANT_ALIASES: Readonly<Record<string, PlanGateDrawerVariant>> = {
  drawer_plan_bar: 'drawer_plan_bar',
  drawer_plan_checklist: 'drawer_plan_checklist',
  drawer_compact_mono: 'drawer_compact_mono',
  drawer_accent_rail: 'drawer_accent_rail',
  // Legacy mode_float_menu_style aliases
  floating_pill: 'drawer_plan_bar',
  glass_bar: 'drawer_plan_checklist',
  minimal_chip: 'drawer_accent_rail',
  compact_badge: 'drawer_compact_mono',
}

export function resolvePlanGateDrawerVariant(raw?: string): PlanGateDrawerVariant {
  return (raw && PLAN_GATE_VARIANT_ALIASES[raw]) || 'drawer_plan_bar'
}

export type WorkersDrawerVariant =
  | 'drawer_worker_clean'
  | 'drawer_worker_mono'
  | 'drawer_worker_rows'
  | 'drawer_progress_bars'
  | 'drawer_timeline_rail'
  | 'drawer_compact_pills'

const WORKERS_VARIANT_ALIASES: Readonly<Record<string, WorkersDrawerVariant>> = {
  drawer_worker_clean: 'drawer_worker_clean',
  drawer_worker_mono: 'drawer_worker_mono',
  drawer_worker_rows: 'drawer_worker_rows',
  drawer_progress_bars: 'drawer_progress_bars',
  drawer_timeline_rail: 'drawer_timeline_rail',
  drawer_compact_pills: 'drawer_compact_pills',
  // Legacy subagent & background_run aliases
  card: 'drawer_progress_bars',
  compact_row: 'drawer_worker_rows',
  row: 'drawer_worker_rows',
  timeline_rail: 'drawer_timeline_rail',
  status_pill: 'drawer_compact_pills',
  ai_elements_queue: 'drawer_progress_bars',
}

export function resolveWorkersDrawerVariant(raw?: string): WorkersDrawerVariant {
  return (raw && WORKERS_VARIANT_ALIASES[raw]) || 'drawer_worker_rows'
}

export type QueueBranchDrawerVariant =
  | 'drawer_queue_clean'
  | 'drawer_queue_rows'
  | 'drawer_compact_chips'
  | 'drawer_mono_stack'
  | 'drawer_minimal_strip'

const QUEUE_BRANCH_VARIANT_ALIASES: Readonly<Record<string, QueueBranchDrawerVariant>> = {
  drawer_queue_clean: 'drawer_queue_clean',
  drawer_queue_rows: 'drawer_queue_rows',
  drawer_compact_chips: 'drawer_compact_chips',
  drawer_mono_stack: 'drawer_mono_stack',
  drawer_minimal_strip: 'drawer_minimal_strip',
}

export function resolveQueueBranchDrawerVariant(raw?: string): QueueBranchDrawerVariant {
  return (raw && QUEUE_BRANCH_VARIANT_ALIASES[raw]) || 'drawer_queue_rows'
}

/* ── Shared Drawer Payload & Active-Slot Detector ─────────────────────────── */

export interface LiveTurnErrorState {
  title: string
  detail: string
  retrying: boolean
}

export interface StoppedRunState {
  words: string[]
  reason: string
}

export interface ComposerDrawerData {
  pendingApprovals?: readonly ApprovalRecord[]
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void | Promise<void>
  pendingClarifications?: readonly ClarificationRecord[]
  onResolveClarification?: (id: string, resolution: AskUserResolution) => void | Promise<void>
  permissionMode?: PermissionMode
  isRunning?: boolean
  onApprovePlan?: (targetMode: 'autonomous' | 'balanced') => void | Promise<void>
  liveTurnError?: LiveTurnErrorState | null
  stoppedRun?: StoppedRunState | null
  activeModel?: string
  onRetryTurn?: () => void
  onDismissTurnError?: () => void
  onSwitchModel?: () => void
  onContinueStopped?: () => void
  onDiscardStopped?: () => void
  queuedPrompts?: readonly QueuedPrompt[]
  onCancelQueued?: (qid: string) => void
  onPromoteQueued?: (qid: string) => void
  branchEditBanner?: boolean
  onCancelBranchEdit?: () => void
  sessionTasks?: readonly SessionTask[]
  subagents?: readonly SubagentRecord[]
  backgroundJobs?: readonly BackgroundJob[]
  onOpenSubagent?: (agentId: string) => void
  onKillSubagent?: (agentId: string) => void
  onStopJob?: (jobId: string) => void
}

const RATE_LIMIT_TOKENS: readonly string[] = [
  '429',
  'rate limit',
  'rate_limit',
  'too many requests',
  'quota',
]

const SAFETY_TOKENS: readonly string[] = [
  'safety',
  'policy',
  'shield',
  'blocked',
]

export function classifyDrawerErrorKind(
  err: { title: string; detail: string },
): 'rate_limit' | 'safety' | 'generic' {
  const hay = `${err.title} ${err.detail}`.toLowerCase()
  if (RATE_LIMIT_TOKENS.some((tok) => hay.includes(tok))) return 'rate_limit'
  if (SAFETY_TOKENS.some((tok) => hay.includes(tok))) return 'safety'
  return 'generic'
}

export function filterActiveDrawerWorkers(
  subagents: readonly SubagentRecord[] = [],
  backgroundJobs: readonly BackgroundJob[] = [],
): {
  activeSubagents: readonly SubagentRecord[]
  activeJobs: readonly BackgroundJob[]
} {
  return {
    activeSubagents: subagents.filter((a) => a.status === 'running'),
    activeJobs: backgroundJobs.filter((j) => j.status === 'running'),
  }
}

export function computeActiveDrawerSlots(
  data: ComposerDrawerData,
  chatSlot?: ComponentSlots['chat_page'],
): ComposerDrawerSlotId[] {
  const showTodos = chatSlot?.chatcn_show_todo_list !== false
  const showWorkers = chatSlot?.chatcn_show_subagents !== false
  const { activeSubagents, activeJobs } = filterActiveDrawerWorkers(
    data.subagents,
    data.backgroundJobs,
  )

  const predicates: Readonly<Record<ComposerDrawerSlotId, boolean>> = {
    approval: (data.pendingApprovals?.length ?? 0) > 0,
    clarification: (data.pendingClarifications?.length ?? 0) > 0,
    plan_gate: data.permissionMode === 'plan' && Boolean(data.onApprovePlan),
    recovery: Boolean(data.liveTurnError) || (Boolean(data.stoppedRun) && !data.isRunning),
    queue_branch: (data.queuedPrompts?.length ?? 0) > 0 || Boolean(data.branchEditBanner),
    todos: showTodos && hasActiveTodoDrawerTasks(data.sessionTasks ?? []),
    workers: showWorkers && (activeSubagents.length > 0 || activeJobs.length > 0),
  }

  return DRAWER_SLOT_ORDER.filter((slotId) => predicates[slotId])
}

export function hasAnyActiveComposerDrawerSlot(
  data: ComposerDrawerData,
  chatSlot?: ComponentSlots['chat_page'],
): boolean {
  return computeActiveDrawerSlots(data, chatSlot).length > 0
}
