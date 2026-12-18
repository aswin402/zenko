/**
 * Shared declarative renderers for turn-level agent & user-input artifacts:
 * - Execution Plans (`TurnPlanView`)
 * - Answered Clarifications / `ask_user` Q&A (`ClarificationTraceView`)
 * - Plan Approvals (`PlanApprovedTraceView`)
 * - Changed Files Manifest collector (`collectChangedFilesFromTools`)
 *
 * Shared cleanly between Agent Activity (`ChatCnToolRenderer`), post-markdown
 * placement (`ChatStream`), and Appearance Studio (`ChatCnRichPreviews`).
 */
import { memo, type ReactNode } from 'react'
import { Check, CheckCircle2, MessageSquare } from 'lucide-react'
import type {
  ClarificationDecisionNote,
  ComponentSlots,
  ExecutionPlan,
} from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { extractJsonField, parseUnifiedDiff } from '@/lib/elements'
import { cn } from '@/lib/utils'
import { Plan } from '@/components/ui/chatcn/plan'
import { AuiAgentPlan } from '@/components/assistant-ui/elements/extended-elements'
import { KobraPlanCard } from '@/components/kobra'
import { AiElementsPlan } from '@/components/ai-elements'
import { UiStacksPlanCard } from '@/components/uistacks'
import { KokonutPlan } from '@/components/kokonutui/ai-extended'

export type TurnArtifactPlacement = 'agent_activity' | 'below_markdown' | 'hidden'
export type ClarificationTraceStyle = 'qa_compact' | 'qa_minimal' | 'qa_card' | 'hidden'

export interface ChangedFileEntry {
  path: string
  status: 'added' | 'modified' | 'deleted'
  additions: number
  deletions: number
}

export interface PlanApprovalNote {
  id: string
  previous_mode?: string
  new_mode?: string
  task_count?: number
  text?: string
}

const VALID_PLACEMENTS = new Set<TurnArtifactPlacement>([
  'agent_activity',
  'below_markdown',
  'hidden',
])

export function resolveTurnArtifactPlacement(
  raw: string | undefined,
  enabledFlag: boolean | undefined,
): TurnArtifactPlacement {
  if (enabledFlag === false) return 'hidden'
  if (raw && VALID_PLACEMENTS.has(raw as TurnArtifactPlacement)) {
    return raw as TurnArtifactPlacement
  }
  return 'agent_activity'
}

const VALID_CLARIFICATION_STYLES = new Set<ClarificationTraceStyle>([
  'qa_compact',
  'qa_minimal',
  'qa_card',
  'hidden',
])

export function resolveClarificationTraceStyle(
  raw: string | undefined,
): ClarificationTraceStyle {
  if (raw && VALID_CLARIFICATION_STYLES.has(raw as ClarificationTraceStyle)) {
    return raw as ClarificationTraceStyle
  }
  return 'qa_compact'
}

/* ── Shared Execution Plan Renderer (zero if/else ladder) ────────────────── */

const PLAN_STEP_STATUS_TO_CHATCN: Readonly<
  Record<string, 'pending' | 'in-progress' | 'done' | 'blocked' | 'failed'>
> = {
  completed: 'done',
  done: 'done',
  in_progress: 'in-progress',
  running: 'in-progress',
  pending: 'pending',
  blocked: 'blocked',
  failed: 'failed',
  error: 'failed',
  skipped: 'pending',
}

interface PlanRenderCtx {
  plan: ExecutionPlan
  chrome: string
  sessionId?: string
  timestamp?: string
}

type PlanRendererFn = (ctx: PlanRenderCtx) => ReactNode

const PLAN_VARIANT_RENDERERS: Readonly<Record<string, PlanRendererFn>> = {
  aui_agent_plan: ({ plan, chrome }) => (
    <AuiAgentPlan
      title={plan.goal || 'Execution Plan'}
      className={chrome}
      steps={plan.steps.map((s) => ({
        id: s.id,
        title: s.title,
        status:
          s.status === 'completed'
            ? 'done'
            : s.status === 'in_progress'
              ? 'in_progress'
              : 'pending',
      }))}
    />
  ),
  kobra_plan_card: ({ plan, chrome }) => (
    <KobraPlanCard
      goal={plan.goal || 'Execution Plan'}
      className={chrome}
      items={plan.steps.map((s) => ({
        id: s.id,
        text: s.title,
        status:
          s.status === 'completed'
            ? 'done'
            : s.status === 'in_progress'
              ? 'active'
              : 'pending',
      }))}
    />
  ),
  kokonut_plan: ({ plan, chrome }) => (
    <KokonutPlan
      title={plan.goal || 'Execution Plan'}
      className={chrome}
      steps={plan.steps.map((s) => ({
        id: s.id,
        title: s.title,
        detail: s.verification || undefined,
        status:
          s.status === 'completed'
            ? 'done'
            : s.status === 'in_progress'
              ? 'running'
              : 'pending',
      }))}
    />
  ),
  uistacks_plan_card: ({ plan, chrome, sessionId, timestamp }) => (
    <UiStacksPlanCard
      title={plan.goal || 'Execution Plan'}
      className={chrome}
      tasks={plan.steps.map((s, idx) => ({
        id: s.id,
        session_id: sessionId || 'session',
        title: s.title,
        description: s.verification || '',
        status:
          s.status === 'completed'
            ? 'done'
            : s.status === 'in_progress'
              ? 'in_progress'
              : 'pending',
        depends_on: [],
        priority: idx,
        created_at: timestamp || '',
        updated_at: timestamp || '',
      }))}
    />
  ),
  ai_elements_plan: ({ plan, chrome }) => (
    <AiElementsPlan
      title={plan.goal || 'Execution Plan'}
      className={chrome}
      steps={plan.steps.map((s) => ({
        id: s.id,
        title: s.title,
        done: s.status === 'completed',
      }))}
    />
  ),
  chatcn: ({ plan, chrome }) => (
    <Plan
      title={plan.goal || 'Execution Plan'}
      className={chrome}
      state={
        plan.steps.every((s) => s.status === 'completed')
          ? 'done'
          : plan.steps.some((s) => s.status === 'in_progress')
            ? 'running'
            : 'approved'
      }
      steps={plan.steps.map((s) => ({
        id: s.id,
        title: s.title,
        detail: s.verification || undefined,
        status: PLAN_STEP_STATUS_TO_CHATCN[s.status] ?? 'pending',
      }))}
    />
  ),
}

export const TurnPlanView = memo(function TurnPlanView({
  plan,
  chatSlot,
  sessionId,
  timestamp,
}: {
  plan: ExecutionPlan
  chatSlot?: ComponentSlots['chat_page']
  sessionId?: string
  timestamp?: string
}) {
  const variant = chatSlot?.chatcn_plan_variant || 'ai_elements_plan'
  const chrome = chatSlot ? resolveComponentChrome(chatSlot, 'chatcn_plan') : ''
  const renderer = PLAN_VARIANT_RENDERERS[variant] ?? PLAN_VARIANT_RENDERERS.chatcn
  return <>{renderer({ plan, chrome, sessionId, timestamp })}</>
})

/* ── Shared Changed Files Collector ──────────────────────────────────────── */

const EDIT_TOOL_NAMES = new Set([
  'edit_file',
  'file_edit',
  'hash_edit',
  'patch_file',
  'apply_patch',
  'write_file',
  'file_write',
  'create_file',
])

const CREATE_TOOL_NAMES = new Set(['write_file', 'file_write', 'create_file'])

export function collectChangedFilesFromTools(
  tools: readonly {
    name: string
    args_preview?: string
    raw_args?: unknown
    diff?: string | null
    is_error?: boolean
    status?: string
  }[],
): ChangedFileEntry[] {
  const byPath = new Map<string, ChangedFileEntry>()
  for (const t of tools) {
    if (t.is_error || t.status === 'error') continue
    const lower = (t.name || '').toLowerCase()
    if (!t.diff && !EDIT_TOOL_NAMES.has(lower)) continue
    const parsed = t.diff ? parseUnifiedDiff(t.diff) : null
    const rawObj =
      t.raw_args && typeof t.raw_args === 'object' && !Array.isArray(t.raw_args)
        ? (t.raw_args as Record<string, unknown>)
        : null
    const rawPath =
      (rawObj &&
        (['path', 'file_path', 'file', 'target']
          .map((k) => rawObj[k])
          .find((v): v is string => typeof v === 'string' && v.trim().length > 0))) ||
      undefined
    const argPath =
      rawPath || extractJsonField(t.args_preview, ['path', 'file_path', 'file', 'target'])
    const filePath = (argPath || parsed?.filename || '').trim()
    if (!filePath || filePath === 'patch.diff') continue
    const prev = byPath.get(filePath)
    const isCreate = CREATE_TOOL_NAMES.has(lower)
    byPath.set(filePath, {
      path: filePath,
      status: prev?.status || (isCreate && !t.diff ? 'added' : 'modified'),
      additions: (prev?.additions || 0) + (parsed?.additions || 0),
      deletions: (prev?.deletions || 0) + (parsed?.deletions || 0),
    })
  }
  return Array.from(byPath.values())
}

/* ── Answered Clarification / `ask_user` Q&A Trace View ──────────────────── */

interface ParsedQaPair {
  label: string
  value: string
  isAnswer?: boolean
}

const KNOWN_QA_PREFIXES: ReadonlyArray<{ prefix: string; label: string; isAnswer: boolean }> = [
  { prefix: 'Question:', label: 'Question', isAnswer: false },
  { prefix: 'Selected:', label: 'Selected', isAnswer: true },
  { prefix: 'Answer:', label: 'Answer', isAnswer: true },
  { prefix: 'Feedback:', label: 'Feedback', isAnswer: true },
]

function isInternalDecisionSlug(id?: string): boolean {
  return !id || id === 'data_submitted' || id === 'flow_completed' || id === 'custom'
}

export function extractClarificationQaPairs(
  decision: ClarificationDecisionNote | undefined,
  fallbackQuestion: string | undefined,
  fallbackContent: string | undefined,
): { title: string; pairs: ParsedQaPair[] } {
  const pairs: ParsedQaPair[] = []
  if (decision) {
    const title = (decision.title || decision.question || fallbackQuestion || 'User input').trim()
    if (decision.question?.trim() && decision.question.trim() !== title) {
      pairs.push({ label: 'Question', value: decision.question.trim(), isAnswer: false })
    } else if (decision.question?.trim()) {
      pairs.push({ label: 'Question', value: decision.question.trim(), isAnswer: false })
    }
    if (decision.field_values && Object.keys(decision.field_values).length > 0) {
      for (const [k, v] of Object.entries(decision.field_values)) {
        if (String(v).trim()) pairs.push({ label: k, value: String(v).trim(), isAnswer: true })
      }
    } else if (decision.step_answers && Object.keys(decision.step_answers).length > 0) {
      for (const [stepId, vals] of Object.entries(decision.step_answers)) {
        const stepLabel = decision.steps?.find((s) => s.id === stepId)?.question || stepId
        if (vals.length > 0) {
          pairs.push({ label: stepLabel, value: vals.join(', '), isAnswer: true })
        }
      }
    } else {
      const rawIds =
        decision.selected_option_ids && decision.selected_option_ids.length > 0
          ? decision.selected_option_ids.filter((id) => !isInternalDecisionSlug(id))
          : !isInternalDecisionSlug(decision.selected_option_id) && decision.selected_option_id
            ? [decision.selected_option_id]
            : []
      const labels = rawIds.map(
        (id) => decision.options?.find((o) => o.id === id)?.label || id,
      )
      if (labels.length > 0) {
        pairs.push({ label: 'Selected', value: labels.join(', '), isAnswer: true })
      }
    }
    if (decision.custom_answer?.trim()) {
      pairs.push({ label: 'Answer', value: decision.custom_answer.trim(), isAnswer: true })
    }
    if (decision.rating?.trim()) {
      pairs.push({ label: 'Feedback', value: decision.rating.trim(), isAnswer: true })
    }
    if (pairs.length === 0) {
      pairs.push({ label: 'Status', value: 'Answered by user', isAnswer: true })
    }
    return { title, pairs }
  }

  const title = (fallbackQuestion || 'User input').trim()
  if (fallbackContent?.trim()) {
    const trimmed = fallbackContent.trim()
    // Deterministic line parser (zero regex) for formatted `Question: ... / Selected: ...` lines
    for (const rawLine of trimmed.split('\n')) {
      const line = rawLine.trim()
      if (!line) continue
      const matchedPrefix = KNOWN_QA_PREFIXES.find((p) => line.startsWith(p.prefix))
      if (matchedPrefix) {
        const val = line.slice(matchedPrefix.prefix.length).trim()
        if (val) pairs.push({ label: matchedPrefix.label, value: val, isAnswer: matchedPrefix.isAnswer })
        continue
      }
      const colonIdx = line.indexOf(':')
      if (colonIdx > 0 && colonIdx < 48 && !line.startsWith('{')) {
        const label = line.slice(0, colonIdx).trim()
        const val = line.slice(colonIdx + 1).trim()
        if (label && val) {
          pairs.push({ label, value: val, isAnswer: true })
          continue
        }
      }
      pairs.push({ label: 'Answer', value: line, isAnswer: true })
    }
  }
  if (pairs.length === 0) {
    pairs.push({ label: 'Status', value: 'Answered by user', isAnswer: true })
  }
  return { title, pairs }
}

const CLARIFICATION_STYLE_SHELL: Readonly<Record<Exclude<ClarificationTraceStyle, 'hidden'>, string>> = {
  qa_compact: 'space-y-1.5 py-1 text-[12px]',
  qa_minimal: 'space-y-1 py-0.5 text-[12px]',
  qa_card: 'space-y-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/70 px-3 py-2.5 text-[12px]',
}

export const ClarificationTraceView = memo(function ClarificationTraceView({
  decision,
  question,
  content,
  style = 'qa_compact',
  className,
}: {
  decision?: ClarificationDecisionNote
  question?: string
  content?: string
  style?: Exclude<ClarificationTraceStyle, 'hidden'>
  className?: string
}) {
  const { pairs } = extractClarificationQaPairs(decision, question, content)
  const shell = CLARIFICATION_STYLE_SHELL[style] ?? CLARIFICATION_STYLE_SHELL.qa_compact

  if (style === 'qa_minimal') {
    const qPair = pairs.find((p) => !p.isAnswer)
    const answers = pairs.filter((p) => p.isAnswer)
    return (
      <div
        data-slot="clarification-trace-view"
        data-clarification-trace-style={style}
        className={cn(shell, className)}
      >
        {qPair ? (
          <div className="text-[11.5px] text-[var(--muted)]">{qPair.value}</div>
        ) : null}
        <div className="flex flex-wrap items-center gap-1.5">
          {answers.map((a, idx) => (
            <span
              key={idx}
              className="inline-flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg)]"
            >
              <Check className="size-3 shrink-0 text-[var(--accent)]" />
              <span>{a.value}</span>
            </span>
          ))}
        </div>
      </div>
    )
  }

  return (
    <div
      data-slot="clarification-trace-view"
      data-clarification-trace-style={style}
      className={cn(shell, className)}
    >
      {pairs.map((pair, idx) => (
        <div key={idx} className="flex items-start gap-2 leading-relaxed">
          <span className="mt-0.5 inline-flex shrink-0 items-center gap-1 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
            {pair.isAnswer ? (
              <Check className="size-3 text-[var(--accent)]" />
            ) : (
              <MessageSquare className="size-3 text-[var(--muted)]/80" />
            )}
            {pair.label}
          </span>
          <span
            className={cn(
              'min-w-0 flex-1 break-words',
              pair.isAnswer ? 'font-medium text-[var(--fg)]' : 'text-[var(--fg)]/80',
            )}
          >
            {pair.value}
          </span>
        </div>
      ))}
    </div>
  )
})

/* ── Plan Approval Trace View ────────────────────────────────────────────── */

export const PlanApprovedTraceView = memo(function PlanApprovedTraceView({
  previousMode,
  newMode,
  taskCount,
  text,
  className,
}: {
  previousMode?: string
  newMode?: string
  taskCount?: number
  text?: string
  className?: string
}) {
  return (
    <div
      data-slot="plan-approved-trace"
      className={cn(
        'flex flex-wrap items-center gap-2 py-1 text-[12px] text-[var(--fg)]/90',
        className,
      )}
    >
      <CheckCircle2 className="size-3.5 shrink-0 text-[var(--accent)]" />
      <span className="font-medium text-[var(--fg)]">Plan approved</span>
      {previousMode && newMode ? (
        <span className="font-mono text-[11px] text-[var(--muted)]">
          {previousMode} → {newMode}
        </span>
      ) : null}
      {typeof taskCount === 'number' && taskCount > 0 ? (
        <span className="rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2 py-px font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
          {taskCount} {taskCount === 1 ? 'task' : 'tasks'}
        </span>
      ) : null}
      {!previousMode && !newMode && text ? (
        <span className="text-[11.5px] text-[var(--muted)]">{text}</span>
      ) : null}
    </div>
  )
})
