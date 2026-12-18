import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  CheckCircle2,
  Compass,
  EyeOff,
  FileText,
  FolderOpen,
  FolderSearch,
  History,
  Pencil,
  Sparkles,
  Terminal,
} from 'lucide-react'
import { formatTokenCount } from '@/lib/api'
import { formatTurnTimestamp, resolveComponentChrome } from '@/lib/chrome'
import {
  getCachedVoiceConfig,
  hasTamilScript,
  loadVoiceConfig,
  subscribeVoiceConfig,
  synthesizeWithZenkoVoice,
  type VoiceConfigState,
} from '@/lib/voice'
import { SUBAGENT_VARIANT_CLASS } from '@/lib/variant-styles'
import { formatDayBucket, stripTrailingSourcesBlock } from '@/lib/elements'
import type {
  ApprovalRecord,
  AskUserResolution,
  BrainstormSpec,
  ChatProject,
  ClarificationDecisionNote,
  ClarificationRecord,
  ComponentSlots,
  ExecutionPlan,
  OrchestratorStatus,
  PersonaGreetingSnapshot,
  RewindMode,
  Session,
  SessionEvent,
  SessionTask,
  SkillCrudOperation,
  SubagentRecord,
  UiCustomization,
  WorkspaceCheckpoint,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  AssistantMessageFooter,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import {
  AgentResponseFlow,
  LiveCalmStatusHeaderRow,
  LiveInterleavedHeaderRow,
  LiveVerticalThinkingHeaderRow,
  type AgentResponseFlowProps,
} from '@/components/chat/AgentResponseFlow'
import { Citations as BeuiCitations } from '@/components/beui-kit/components/agents/citations'
import { Message as BeuiMessage, MessageContent as BeuiMessageContent } from '@/components/beui-kit/components/agents/message'
import { MessageBubble as BeuiMessageBubble, MessageBubbleContent as BeuiMessageBubbleContent } from '@/components/beui-kit/components/agents/message-bubble'
import { SmoothUiSources } from '@/components/smoothui/ai-extras'
import KokonutAICitations from '@/components/kokonutui/ai-citations'
import { KokonutPlan } from '@/components/kokonutui/ai-extended'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import { CheckpointMenuButton } from '@/components/chat/Phase6Bar'
import { SkillCrudMenuButton } from '@/components/chat/SkillCrudMenuButton'
import { AskUserCard } from '@/components/chat/AskUserCard'
import { hasActiveTodoDrawerTasks } from '@/components/chat/ComposerTodoDrawer'
import {
  Conversation,
  ConversationContent,
} from '@/components/ui/chatcn/conversation'
import {
  ScrollToBottom,
  type ScrollToBottomIconKey,
  type ScrollToBottomPosition,
  type ScrollToBottomStyle,
} from '@/components/ui/chatcn/scroll-to-bottom'
import {
  Message,
  MessageAvatar,
  MessageContent,
  MessageMeta,
  type MessageLayout,
} from '@/components/ui/chatcn/message'
import {
  MessageAction,
  MessageActionCopy,
  MessageActions,
} from '@/components/ui/chatcn/message-actions'
import { MessageEdit } from '@/components/ui/chatcn/message-edit'
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { EmptyState } from '@/components/ui/chatcn/empty-state'
import { Suggestion, Suggestions } from '@/components/ui/chatcn/suggestions'
import { ConversationDivider } from '@/components/ui/chatcn/conversation-divider'
import { DayDivider as AuiDayDivider } from '@/components/assistant-ui/elements/day-separator'
import {
  ComposerAttachmentsStrip,
  type ComposerAttachmentItem,
} from '@/components/assistant-ui/elements/composer-attachments'
import { Checkpoint } from '@/components/ui/chatcn/checkpoint'
import {
  BeuiNoticeCard,
  BrainstormSpecCard,
  buildTurnActivityBadges,
  LiveOrchestratorPill,
  StoppedRunRenderer,
  TurnChangedFilesManifest,
  TurnErrorRenderer,
  ZenkoActivityBadgesBar,
} from '@/components/chat/ZenkoActivityBadges'
import { AuiAgentPlan } from '@/components/assistant-ui/elements/extended-elements'
import { KobraPlanCard } from '@/components/kobra'
import { Subagent } from '@/components/ui/chatcn/subagent'
import { ContextCompactionDivider } from '@/components/ui/chatcn/context-meter'
import { MessageFeedback } from '@/components/ui/chatcn/message-feedback'
import { ReadAloud } from '@/components/ui/chatcn/read-aloud'
import { CostDisplay } from '@/components/ui/chatcn/cost-display'
import { BeuiProAgentChatCredits } from '@/components/beui-pro'
import { Sources } from '@/components/ui/chatcn/sources'
import {
  AiElementsCheckpoint,
  AiElementsPlan,
  AiElementsSources,
  AiElementsSuggestions,
} from '@/components/ai-elements'
import {
  UiStacksChatFeedbackForm,
  UiStacksCitationRow,
  UiStacksFeedback,
  UiStacksPlanCard,
} from '@/components/uistacks'
import { SystemNotice } from '@/components/ui/chatcn/system-notice'
import { SafetyNotice } from '@/components/ui/chatcn/safety-notice'
import { AgentNotifications } from '@/components/ui/chatcn/agent-notification'
import { Plan } from '@/components/ui/chatcn/plan'
import {
  extractSourcesFromTurn,
  unwrapNormalizedTool,
} from '@/components/chat/ChatCnToolRenderer'

export { AgentResponseFlow as ChatCnAgentFlow }
export type { AgentResponseFlowProps as ChatCnAgentFlowProps }

export const CHAT_WIDTH_CLASS: Record<ComponentSlots['chat_page']['content_width'], string> = {
  narrow: 'max-w-[680px]',
  balanced: 'max-w-[780px]',
  wide: 'max-w-[960px]',
  xl: 'max-w-[1160px]',
  ultra: 'max-w-[1360px]',
  full: 'max-w-none',
  custom: 'max-w-none',
}

export function resolveChatColumnMaxWidthStyle(
  chatSlot?: ComponentSlots['chat_page'],
): CSSProperties | undefined {
  if (!chatSlot || chatSlot.content_width !== 'custom') return undefined
  const px = Math.max(640, Math.min(1680, Math.round(Number(chatSlot.chat_page_max_width_px ?? 960))))
  return { maxWidth: `${px}px` }
}

const TURN_SPACING_GAP: Record<string, string> = {
  compact: 'gap-4',
  balanced: 'gap-6',
  airy: 'gap-9',
}

export const USER_BUBBLE_STYLE_CLASS: Readonly<Record<string, string>> = {
  soft_card:
    'rounded-chatcn-xl border border-[var(--border)] bg-[var(--card)]/90 px-4 py-2.5 text-[var(--fg)]',
  chatcn_message:
    'rounded-chatcn-xl bg-chatcn-fill px-4 py-2.5 text-chatcn-fg shadow-chatcn-border',
  easeui_bubble:
    'rounded-2xl rounded-br-sm border border-[var(--border)] bg-[var(--card)] px-4 py-2.5 text-[var(--fg)] shadow-xs',
  notched_tail:
    'zenko-bubble-notched-tail relative rounded-[20px] rounded-br-[4px] border border-[var(--border)] bg-[var(--card)] px-4 py-2.5 text-[var(--fg)]',
  offset_editorial:
    'zenko-bubble-offset-editorial rounded-[6px] border border-[var(--border-strong)] bg-[var(--card)] px-4 py-2.5 text-[var(--fg)]',
  beveled_corner:
    'zenko-bubble-beveled-corner relative border border-[var(--border)] bg-[var(--card)] px-4.5 py-2.5 text-[var(--fg)]',
  minimal_border:
    'rounded-chatcn-xl border border-[var(--border-strong)] bg-transparent px-4 py-2.5 text-[var(--fg)]',
  background_only:
    'rounded-chatcn-xl border border-transparent bg-[var(--surface)] px-4 py-2.5 text-[var(--fg)]',
  borderless_minimal: 'rounded-none border-0 bg-transparent px-0 py-0.5 text-[var(--fg)]',
  pill: 'rounded-full border border-[var(--border)] bg-[var(--card)] px-5 py-2 text-[var(--fg)]',
}

export const AGENT_SURFACE_STYLE_CLASS: Readonly<Record<string, string>> = {
  flat: '',
  subtle_surface: 'rounded-xl bg-[var(--surface)]/65 px-4 py-3',
  hairline_card: 'rounded-xl border border-[var(--border)] bg-[var(--card)]/80 px-4 py-3',
  accent_rail: 'border-l-2 border-[var(--accent)]/70 pl-3.5 py-0.5',
  beui_message: 'rounded-xl bg-[var(--surface)]/45 px-3.5 py-2.5',
  beui_bubble: 'rounded-2xl border border-[var(--border)]/75 bg-[var(--card)]/75 px-4 py-3',
}

export function ZenkoConversationDivider({
  label,
  style = 'classic_line',
  chromeClass,
}: {
  label: string
  style?: string
  chromeClass?: string
}) {
  if (style === 'aui_day_separator') {
    return (
      <div data-slot="conversation-divider" data-divider-style="aui_day_separator" className="w-full">
        <AuiDayDivider label={label} className={chromeClass} />
      </div>
    )
  }
  if (style === 'chatcn_divider') {
    return (
      <ConversationDivider
        variant="event"
        data-divider-style="chatcn_divider"
        className={chromeClass}
      >
        {label}
      </ConversationDivider>
    )
  }
  if (style === 'pill_badge') {
    return (
      <div
        data-slot="conversation-divider"
        data-divider-style="pill_badge"
        className="flex w-full items-center gap-3"
      >
        <span aria-hidden="true" className="h-px flex-1 bg-[var(--border)]/75" />
        <span
          className={cn(
            'rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-0.5 font-mono text-[11px] font-medium text-[var(--muted)]',
            chromeClass,
          )}
        >
          {label}
        </span>
        <span aria-hidden="true" className="h-px flex-1 bg-[var(--border)]/75" />
      </div>
    )
  }
  if (style === 'dotted_label') {
    return (
      <div
        data-slot="conversation-divider"
        data-divider-style="dotted_label"
        className={cn('flex w-full items-center gap-3', chromeClass)}
      >
        <span aria-hidden="true" className="flex-1 border-t border-dashed border-[var(--border-strong)]/70" />
        <span className="font-mono text-[10.5px] tracking-widest text-[var(--muted)] uppercase">
          {label}
        </span>
        <span aria-hidden="true" className="flex-1 border-t border-dashed border-[var(--border-strong)]/70" />
      </div>
    )
  }
  if (style === 'accent_hairline') {
    return (
      <div
        data-slot="conversation-divider"
        data-divider-style="accent_hairline"
        className={cn('flex w-full items-center gap-3', chromeClass)}
      >
        <span
          aria-hidden="true"
          className="h-px flex-1"
          style={{
            background:
              'linear-gradient(to right, transparent, color-mix(in srgb, var(--accent) 45%, var(--border)))',
          }}
        />
        <span className="inline-flex items-center font-mono text-[11px] font-medium text-[var(--fg)]/80">
          <span>{label}</span>
        </span>
        <span
          aria-hidden="true"
          className="h-px flex-1"
          style={{
            background:
              'linear-gradient(to left, transparent, color-mix(in srgb, var(--accent) 45%, var(--border)))',
          }}
        />
      </div>
    )
  }
  return (
    <div
      data-slot="conversation-divider"
      data-divider-style="classic_line"
      className={cn('flex w-full items-center gap-3', chromeClass)}
    >
      <span aria-hidden="true" className="h-px flex-1 bg-[var(--border)]/80" />
      <span className="font-mono text-[11px] text-[var(--muted)]">{label}</span>
      <span aria-hidden="true" className="h-px flex-1 bg-[var(--border)]/80" />
    </div>
  )
}

export const MODEL_BADGE_CLASS: Record<
  Exclude<NonNullable<ComponentSlots['chat_page']['model_badge_style']>, 'hidden'>,
  string
> = {
  bordered_chip:
    'rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]',
  border_only:
    'rounded-md border border-[var(--border)] bg-transparent px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]',
  soft_fill:
    'rounded-md border border-transparent bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]',
  accent_tint:
    'rounded-md border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] px-2 py-0.5 font-mono text-[11px] text-[var(--accent)]',
  minimal_text: 'px-0.5 py-0.5 font-mono text-[11px] text-[var(--muted)]',
}

export function ZenkoAssistantHeader({
  model,
  timestamp,
  chatSlot,
  className,
}: {
  model?: string
  timestamp?: string
  chatSlot: ComponentSlots['chat_page']
  className?: string
}) {
  if (chatSlot.show_assistant_header === false) return null
  const modelPos = chatSlot.turn_meta_model_position || 'top'
  const showModelTop = modelPos === 'top' || modelPos === 'both'
  const badgeStyle = chatSlot.model_badge_style || 'bordered_chip'
  const shortModel = model ? shortModelDisplay(model) : ''
  const headerChrome = resolveComponentChrome(chatSlot, 'turn_header', {
    padIfStyled: 'px-2 py-1',
  })
  const exactTimestamp = timestamp
    ? new Date(timestamp).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
    : ''

  return (
    <div
      data-slot="assistant-turn-header"
      className={cn('mb-1.5 flex flex-wrap items-center gap-2 text-[12.5px]', headerChrome, className)}
    >
      <span className="font-medium text-[var(--fg)]/88">Zenko</span>
      {showModelTop && shortModel && badgeStyle !== 'hidden' ? (
        <span
          data-slot="assistant-model-badge"
          className={MODEL_BADGE_CLASS[badgeStyle] || MODEL_BADGE_CLASS.bordered_chip}
        >
          {shortModel}
        </span>
      ) : null}
      {chatSlot.show_header_timestamp && timestamp ? (
        <ZenkoTooltip label={exactTimestamp} side="top">
          <time
            dateTime={timestamp}
            className="text-[11.5px] tabular-nums text-[var(--muted)]/75"
          >
            {formatTurnTimestamp(timestamp, chatSlot.timestamp_format)}
          </time>
        </ZenkoTooltip>
      ) : null}
    </div>
  )
}

export interface LiveToolItem {
  call_id: string
  tool_name: string
  args_preview: string
  raw_args?: unknown
  status: 'running' | 'ok' | 'error'
  duration_ms?: number
  diff?: string | null
  output_preview?: string
}

interface AssistantGroup {
  key: string
  model: string
  startedAt: string
  timestamp: string
  durationMs: number
  thinkingMs: number
  thinking: string
  text: string
  finalText: string
  timeline: ExecutionTimelineEntry[]
  tools: {
    call_id?: string
    name: string
    args_preview?: string
    raw_args?: unknown
    is_error: boolean
    duration_ms: number
    diff?: string | null
    content: string
  }[]
  plan?: ExecutionPlan | null
  brainstorms: BrainstormSpec[]
  decisions: ClarificationDecisionNote[]
  skillCruds: SkillCrudOperation[]
  orchestrator?: OrchestratorStatus | null
  tokens: number
  cache_read: number
  cost_usd: number
}

type RenderBlock =
  | { kind: 'user'; event: SessionEvent }
  | { kind: 'assistant'; group: AssistantGroup }
  | {
      kind: 'compaction_checkpoint'
      id: string
      compacted_events_count: number
      estimated_tokens_before: number
      estimated_tokens_after: number
      model: string
      summary: string
    }

const ARG_PREVIEW_PRIORITY_KEYS = [
  'path',
  'file_path',
  'file',
  'target',
  'command',
  'cmd',
  'query',
  'pattern',
  'url',
  'action',
  'tool',
  'slug',
  'skill',
  'name',
  'title',
  'cwd',
  'reason',
] as const

const ARG_PREVIEW_PRIORITY_SET = new Set<string>(ARG_PREVIEW_PRIORITY_KEYS)

function compactArgsPreview(args: unknown): string {
  if (args == null) return ''
  if (typeof args === 'string') return args.length > 240 ? `${args.slice(0, 240)}…` : args
  if (typeof args === 'object' && !Array.isArray(args)) {
    const rec = args as Record<string, unknown>
    const orderedKeys: string[] = []
    for (const k of ARG_PREVIEW_PRIORITY_KEYS) {
      if (Object.prototype.hasOwnProperty.call(rec, k)) orderedKeys.push(k)
    }
    for (const k of Object.keys(rec)) {
      if (!ARG_PREVIEW_PRIORITY_SET.has(k)) orderedKeys.push(k)
    }
    try {
      const compact: Record<string, unknown> = {}
      for (const k of orderedKeys.slice(0, 8)) {
        const v = rec[k]
        compact[k] = typeof v === 'string' && v.length > 160 ? `${v.slice(0, 160)}…` : v
      }
      const s = JSON.stringify(compact)
      return s.length > 260 ? `${s.slice(0, 260)}…` : s
    } catch {
      return ''
    }
  }
  try {
    const s = JSON.stringify(args)
    return s.length > 240 ? `${s.slice(0, 240)}…` : s
  } catch {
    return ''
  }
}

const attachPlanNote = (grp: AssistantGroup, ev: SessionEvent) => {
  if (ev.content_json?.plan) grp.plan = ev.content_json.plan as ExecutionPlan
}

const attachBrainstormNote = (grp: AssistantGroup, ev: SessionEvent) => {
  const spec = ev.content_json?.spec ?? ev.content_json?.brainstorm
  if (spec) grp.brainstorms.push(spec as BrainstormSpec)
}

const formatClarificationDecisionContent = (d: ClarificationDecisionNote): string => {
  const lines: string[] = []
  if (d.question?.trim()) {
    lines.push(`Question: ${d.question.trim()}`)
  }
  if (d.field_values && Object.keys(d.field_values).length > 0) {
    for (const [k, v] of Object.entries(d.field_values)) {
      lines.push(`${k}: ${v}`)
    }
  } else if (d.step_answers && Object.keys(d.step_answers).length > 0) {
    for (const [stepId, vals] of Object.entries(d.step_answers)) {
      const stepLabel = d.steps?.find((s) => s.id === stepId)?.question || stepId
      lines.push(`${stepLabel}: ${vals.join(', ')}`)
    }
  } else {
    const isInternalSlug = (id?: string) =>
      !id || id === 'data_submitted' || id === 'flow_completed' || id === 'custom'
    const rawIds =
      d.selected_option_ids && d.selected_option_ids.length > 0
        ? d.selected_option_ids.filter((id) => !isInternalSlug(id))
        : !isInternalSlug(d.selected_option_id) && d.selected_option_id
          ? [d.selected_option_id]
          : []
    const labels = rawIds.map(
      (id) => d.options?.find((o) => o.id === id)?.label || id,
    )
    if (labels.length > 0) {
      lines.push(`Selected: ${labels.join(', ')}`)
    }
  }
  if (d.custom_answer?.trim()) {
    lines.push(`Answer: ${d.custom_answer.trim()}`)
  }
  if (d.rating?.trim()) {
    lines.push(`Feedback: ${d.rating.trim()}`)
  }
  return lines.join('\n') || 'Answered by user'
}

const attachDecisionNote = (grp: AssistantGroup, ev: SessionEvent) => {
  if (!ev.content_json?.decision) return
  const decision = ev.content_json.decision as ClarificationDecisionNote
  grp.decisions.push(decision)
  const formatted = formatClarificationDecisionContent(decision)
  const questionLabel = (decision.question || decision.title || 'User input').trim()

  // Prefer enriching the matching `ask_user` tool step already in the trace (zero duplication).
  for (let i = grp.timeline.length - 1; i >= 0; i--) {
    const entry = grp.timeline[i]
    if (entry.kind !== 'tools') continue
    for (let j = entry.tools.length - 1; j >= 0; j--) {
      const unwrapped = unwrapNormalizedTool(entry.tools[j])
      if (unwrapped.name.toLowerCase() === 'ask_user') {
        entry.tools[j] = {
          ...entry.tools[j],
          args_preview: entry.tools[j].args_preview || questionLabel,
          raw_args: entry.tools[j].raw_args ?? { question: questionLabel, title: decision.title },
          content: formatted,
          status: 'ok',
        }
        return
      }
    }
  }

  // Otherwise insert a clean tool-like `ask_user` step directly into the Agent Trace.
  const syntheticId = `${ev.id}-ask-user`
  const toolRecord = {
    call_id: syntheticId,
    name: 'ask_user',
    args_preview: questionLabel,
    raw_args: { question: questionLabel, title: decision.title },
    is_error: false,
    duration_ms: 0,
    diff: null,
    content: formatted,
  }
  grp.tools.push(toolRecord)
  const normalized = unwrapNormalizedTool({
    id: syntheticId,
    name: 'ask_user',
    args_preview: questionLabel,
    raw_args: toolRecord.raw_args,
    status: 'ok',
    duration_ms: 0,
    diff: null,
    content: formatted,
  })
  const lastEntry = grp.timeline[grp.timeline.length - 1]
  if (lastEntry && lastEntry.kind === 'tools') {
    lastEntry.tools.push(normalized)
  } else {
    grp.timeline.push({
      id: `${syntheticId}-tools`,
      kind: 'tools',
      tools: [normalized],
    })
  }
}

const attachSkillCrudNote = (grp: AssistantGroup, ev: SessionEvent) => {
  const op = ev.content_json?.op ?? ev.content_json?.skill_crud
  if (op) grp.skillCruds.push(op as SkillCrudOperation)
}

const SYSTEM_NOTE_ATTACHERS: Readonly<
  Record<string, (grp: AssistantGroup, ev: SessionEvent) => void>
> = {
  execution_plan: attachPlanNote,
  plan: attachPlanNote,
  brainstorm_spec: attachBrainstormNote,
  brainstorm: attachBrainstormNote,
  clarification_decision: attachDecisionNote,
  skill_crud: attachSkillCrudNote,
}

function groupEvents(events: SessionEvent[], isRunning = false): RenderBlock[] {
  const blocks: RenderBlock[] = []
  let current: AssistantGroup | null = null
  let pendingFinal: { id: string; text: string } | null = null
  const toolArgsById = new Map<string, string>()
  const toolRawArgsById = new Map<string, unknown>()
  const pendingToolCalls = new Map<
    string,
    { id: string; name: string; args_preview?: string; raw_args?: unknown }
  >()

  const promotePendingToNote = (grp: AssistantGroup) => {
    if (!pendingFinal) return
    if (pendingFinal.text.trim()) {
      grp.timeline.push({
        id: `${pendingFinal.id}-note`,
        kind: 'note',
        text: pendingFinal.text,
      })
    }
    pendingFinal = null
  }

  const flush = (markUnmatchedInterrupted: boolean) => {
    if (current) {
      if (markUnmatchedInterrupted && pendingToolCalls.size > 0) {
        for (const unmatched of pendingToolCalls.values()) {
          const toolRecord = {
            call_id: unmatched.id,
            name: unmatched.name,
            args_preview: unmatched.args_preview,
            raw_args: unmatched.raw_args,
            is_error: true,
            duration_ms: 0,
            diff: null,
            content: 'Interrupted before tool output returned.',
          }
          current.tools.push(toolRecord)
          const normalizedTool: NormalizedToolStep = unwrapNormalizedTool({
            id: unmatched.id,
            name: toolRecord.name,
            args_preview: toolRecord.args_preview,
            raw_args: toolRecord.raw_args,
            status: 'error',
            duration_ms: 0,
            diff: null,
            content: toolRecord.content,
          })
          const lastEntry = current.timeline[current.timeline.length - 1]
          if (lastEntry && lastEntry.kind === 'tools') {
            lastEntry.tools.push(normalizedTool)
          } else {
            current.timeline.push({
              id: `${unmatched.id}-interrupted-tools`,
              kind: 'tools',
              tools: [normalizedTool],
            })
          }
        }
      }
      pendingToolCalls.clear()
      if (pendingFinal) {
        current.finalText = pendingFinal.text
        pendingFinal = null
      } else {
        // If no post-tool final text arrived, promote the latest interim note as the clean answer
        for (let i = current.timeline.length - 1; i >= 0; i--) {
          const item = current.timeline[i]
          if (item.kind === 'note' && item.text.trim()) {
            current.finalText = item.text
            current.timeline.splice(i, 1)
            break
          }
        }
      }
      const hasVisibleContent =
        current.finalText.trim().length > 0 ||
        current.text.trim().length > 0 ||
        current.thinking.trim().length > 0 ||
        current.tools.length > 0 ||
        current.timeline.length > 0 ||
        Boolean(current.plan && current.plan.steps.length > 0) ||
        current.brainstorms.length > 0 ||
        current.decisions.length > 0 ||
        current.skillCruds.length > 0
      if (hasVisibleContent) {
        blocks.push({ kind: 'assistant', group: current })
      }
      current = null
    }
  }

  const ensureCurrent = (ev: SessionEvent, model = 'zenko'): AssistantGroup => {
    if (!current) {
      current = {
        key: ev.id,
        model,
        startedAt: ev.created_at,
        timestamp: ev.created_at,
        durationMs: 0,
        thinkingMs: 0,
        thinking: '',
        text: '',
        finalText: '',
        timeline: [],
        tools: [],
        plan: null,
        brainstorms: [],
        decisions: [],
        skillCruds: [],
        orchestrator: null,
        tokens: 0,
        cache_read: 0,
        cost_usd: 0,
      }
    }
    return current
  }

  for (let evIdx = 0; evIdx < events.length; evIdx++) {
    const ev = events[evIdx]
    if (ev.role === 'system') {
      if (ev.kind === 'compaction_checkpoint') {
        const compactionEntry: Extract<ExecutionTimelineEntry, { kind: 'compaction' }> = {
          id: ev.id,
          kind: 'compaction',
          compactedEventsCount: Number(ev.content_json?.compacted_events_count || 0),
          estimatedTokensBefore: Number(ev.content_json?.estimated_tokens_before || 0),
          estimatedTokensAfter: Number(ev.content_json?.estimated_tokens_after || 0),
          model: String(ev.content_json?.model || 'compactor'),
          summary: String(ev.content_json?.summary || ''),
        }
        // Keep mid-turn compaction (or pre-turn compaction followed by assistant work)
        // INSIDE the same AssistantGroup so it renders inside `Worked for` and NEVER
        // splits one turn into two messages with duplicate avatars!
        let nextNonSystemRole: string | null = null
        for (let j = evIdx + 1; j < events.length; j++) {
          if (events[j].role !== 'system') {
            nextNonSystemRole = events[j].role
            break
          }
        }
        if (current || nextNonSystemRole === 'assistant' || nextNonSystemRole === 'tool') {
          const grp = ensureCurrent(ev)
          promotePendingToNote(grp)
          grp.timeline.push(compactionEntry)
        } else {
          blocks.push({
            kind: 'compaction_checkpoint',
            id: ev.id,
            compacted_events_count: compactionEntry.compactedEventsCount,
            estimated_tokens_before: compactionEntry.estimatedTokensBefore,
            estimated_tokens_after: compactionEntry.estimatedTokensAfter,
            model: compactionEntry.model || 'compactor',
            summary: compactionEntry.summary || '',
          })
        }
        continue
      }
      const attacher = SYSTEM_NOTE_ATTACHERS[String(ev.content_json?.note_kind || '')]
      if (attacher) attacher(ensureCurrent(ev), ev)
      continue
    }
    if (ev.role === 'user') {
      flush(true)
      blocks.push({ kind: 'user', event: ev })
    } else if (ev.role === 'assistant') {
      const model = ev.content_json?.model || 'zenko'
      const thinking = String(ev.content_json?.thinking || '')
      const text = String(ev.content_json?.text || '')
      const durationMs = Number(ev.content_json?.duration_ms || 0)
      const thinkingMs = Number(ev.content_json?.thinking_ms || 0)
      const rawCalls = Array.isArray(ev.content_json?.tool_calls)
        ? ev.content_json.tool_calls
        : []
      for (const tc of rawCalls) {
        if (tc && typeof tc.id === 'string') {
          const preview = compactArgsPreview(tc.arguments)
          toolArgsById.set(tc.id, preview)
          toolRawArgsById.set(tc.id, tc.arguments)
          pendingToolCalls.set(tc.id, {
            id: tc.id,
            name: typeof tc.name === 'string' && tc.name.trim() ? tc.name : 'tool',
            args_preview: preview,
            raw_args: tc.arguments,
          })
        }
      }
      const grp = ensureCurrent(ev, model)
      promotePendingToNote(grp)

      if (model) grp.model = model
      if (thinking) grp.thinking = grp.thinking ? `${grp.thinking}\n\n${thinking}` : thinking
      if (text) grp.text = grp.text ? `${grp.text}\n\n${text}` : text
      if (ev.content_json?.orchestrator_tier || ev.content_json?.orchestrator_stage) {
        grp.orchestrator = {
          tier: String(
            ev.content_json.orchestrator_tier || grp.orchestrator?.tier || 'standard',
          ) as OrchestratorStatus['tier'],
          stage: String(ev.content_json.orchestrator_stage || grp.orchestrator?.stage || 'triaged'),
          detail: grp.orchestrator?.detail || '',
          model: model || grp.orchestrator?.model || null,
        }
      }
      grp.durationMs += durationMs
      grp.thinkingMs += thinkingMs
      grp.tokens += ev.tokens_in + ev.tokens_out
      grp.cache_read += ev.cache_read_tokens
      grp.cost_usd += ev.cost_usd
      grp.timestamp = ev.created_at

      if (thinking.trim()) {
        grp.timeline.push({
          id: `${ev.id}-think`,
          kind: 'thinking',
          text: thinking,
          durationMs: thinkingMs > 0 ? thinkingMs : undefined,
        })
      }
      if (text.trim()) {
        if (rawCalls.length > 0) {
          grp.timeline.push({ id: `${ev.id}-note`, kind: 'note', text })
        } else {
          pendingFinal = { id: ev.id, text }
        }
      }
    } else if (ev.role === 'tool') {
      const grp = ensureCurrent(ev)
      promotePendingToNote(grp)
      const callId =
        typeof ev.content_json?.tool_call_id === 'string'
          ? ev.content_json.tool_call_id
          : undefined
      if (callId) {
        pendingToolCalls.delete(callId)
      }
      const toolIdx = grp.tools.length
      const toolRecord = {
        call_id: callId,
        name: ev.content_json?.tool_name || 'tool',
        args_preview: callId ? toolArgsById.get(callId) : undefined,
        raw_args: callId ? toolRawArgsById.get(callId) : undefined,
        is_error: Boolean(ev.content_json?.is_error),
        duration_ms: Number(ev.content_json?.duration_ms || 0),
        diff: ev.content_json?.diff || null,
        content: String(ev.content_json?.content || ''),
      }
      const normalizedTool: NormalizedToolStep = unwrapNormalizedTool({
        id: callId || `${grp.key}-tool-${toolIdx}`,
        name: toolRecord.name,
        args_preview: toolRecord.args_preview,
        raw_args: toolRecord.raw_args,
        status: toolRecord.is_error ? 'error' : 'ok',
        duration_ms: toolRecord.duration_ms,
        diff: toolRecord.diff,
        content: toolRecord.content,
      })

      // If `clarification_decision` arrived right before this `ask_user` tool result, merge into it
      // so the Agent Trace displays one single clean `Asked` step with real duration & clean answer.
      let mergedSyntheticAskUser = false
      if (normalizedTool.name.toLowerCase() === 'ask_user') {
        for (let i = grp.timeline.length - 1; i >= 0; i--) {
          const entry = grp.timeline[i]
          if (entry.kind !== 'tools') continue
          const synthIdx = entry.tools.findIndex(
            (t) => t.id.endsWith('-ask-user') && t.name.toLowerCase() === 'ask_user',
          )
          if (synthIdx >= 0) {
            const synth = entry.tools[synthIdx]
            entry.tools[synthIdx] = {
              ...normalizedTool,
              args_preview: synth.args_preview || normalizedTool.args_preview,
              raw_args: normalizedTool.raw_args ?? synth.raw_args,
              content: synth.content || normalizedTool.content,
            }
            const grpSynthIdx = grp.tools.findIndex((t) => t.call_id === synth.id)
            if (grpSynthIdx >= 0) {
              grp.tools[grpSynthIdx] = {
                ...toolRecord,
                args_preview: synth.args_preview || toolRecord.args_preview,
                content: synth.content || toolRecord.content,
              }
            }
            mergedSyntheticAskUser = true
            break
          }
        }
      }

      if (!mergedSyntheticAskUser) {
        grp.tools.push(toolRecord)
        const lastEntry = grp.timeline[grp.timeline.length - 1]
        if (lastEntry && lastEntry.kind === 'tools') {
          lastEntry.tools.push(normalizedTool)
        } else {
          grp.timeline.push({
            id: `${ev.id}-tools`,
            kind: 'tools',
            tools: [normalizedTool],
          })
        }
      }
      grp.timestamp = ev.created_at
    }
  }
  flush(!isRunning)
  return blocks
}

function computeGroupThoughtMs(group: AssistantGroup): number {
  if (group.thinkingMs > 0) return group.thinkingMs
  if (group.durationMs > 0) return group.durationMs
  const start = Date.parse(group.startedAt)
  const end = Date.parse(group.timestamp)
  if (Number.isFinite(start) && Number.isFinite(end) && end - start >= 500) return end - start
  const toolsMs = group.tools.reduce((acc, t) => acc + (t.duration_ms || 0), 0)
  if (toolsMs > 0) return toolsMs
  return group.thinking.length > 0 ? Math.max(1000, Math.round((group.thinking.length / 180) * 1000)) : 0
}

function shortModelDisplay(model?: string): string {
  if (!model) return ''
  const slashIdx = model.lastIndexOf('/')
  return slashIdx >= 0 ? model.slice(slashIdx + 1) : model
}

/**
 * Unified customizable gutter avatar for User & Agent messages.
 * Inherits active global 60/30/10 theme, global Icon Family, User/Agent avatar choice,
 * frame style, and per-component border/radius/background overrides.
 */
export function ZenkoChatGutterAvatar({
  role,
  ui,
  status = 'idle',
}: {
  role: 'user' | 'assistant'
  ui: UiCustomization
  status?: 'idle' | 'running' | 'waiting_approval' | 'error'
}) {
  const chatSlot = ui.components.chat_page
  if (role === 'user') {
    const variant = chatSlot.user_avatar || 'icon_user'
    if (variant === 'hidden') return null
    const chrome = resolveComponentChrome(chatSlot, 'user_avatar')
    return (
      <MessageAvatar
        name="You"
        className="!bg-transparent !shadow-none !overflow-visible !size-7 !rounded-none"
      >
        <UserAvatar
          variant={variant}
          frame={chatSlot.user_avatar_frame || 'circle'}
          color={chatSlot.user_avatar_color}
          icons={ui.icons}
          size={26}
          className={chrome}
        />
      </MessageAvatar>
    )
  }

  const orbVariant = ui.motion.orb_style || 'liquid_halo'
  if (orbVariant === 'hidden') return null
  const chrome = resolveComponentChrome(chatSlot, 'agent_avatar')
  return (
    <MessageAvatar
      name="Zenko"
      className="!bg-transparent !shadow-none !overflow-visible !size-7 !rounded-none"
    >
      <AgentAvatar
        variant={orbVariant}
        frame={chatSlot.agent_avatar_frame || 'squircle'}
        color={chatSlot.agent_avatar_color}
        icons={ui.icons}
        size={26}
        status={status}
        className={chrome}
      />
    </MessageAvatar>
  )
}

/* ============================================================================
 * Default Empty-State Starter Suggestions
 * ========================================================================== */

const DEFAULT_STARTERS = [
  {
    id: 'inspect_workspace',
    label: 'Inspect this workspace',
    prompt: 'Map this repository architecture and highlight the key modules and any issues.',
    icon: <FolderSearch className="size-3.5" />,
  },
  {
    id: 'git_status',
    label: 'Check git status & diff',
    prompt: 'Review my current git status and summarize any uncommitted changes.',
    icon: <Terminal className="size-3.5" />,
  },
  {
    id: 'project_memories',
    label: 'Search project memories',
    prompt: 'Recall what we know about this project from memory and the knowledge graph.',
    icon: <Compass className="size-3.5" />,
  },
  {
    id: 'draft_plan',
    label: 'Draft an implementation plan',
    prompt: 'Help me design a clean, minimal implementation plan before editing code.',
    icon: <FileText className="size-3.5" />,
  },
]

export interface ResolvedStarterItem {
  id: string
  label: string
  prompt: string
  icon: ReactNode
  actionKind?: 'prompt' | 'resume_session' | 'open_project'
  targetId?: string
}

export function resolveTimeOfDayGreeting(now: Date = new Date()): string {
  const hour = now.getHours()
  if (hour >= 5 && hour < 12) return 'Good morning'
  if (hour >= 12 && hour < 17) return 'Good afternoon'
  if (hour >= 17 && hour < 22) return 'Good evening'
  return 'Working late'
}

export function resolveEmptyGreeting(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  setupCompleted: boolean,
  now: Date = new Date(),
  personaGreeting?: PersonaGreetingSnapshot | null,
): { title: string; description: string; personaBadge?: string } {
  const mode = chatSlot?.empty_greeting_mode || 'default'
  const subtitleVariant = chatSlot?.empty_subtitle_variant || 'classic'
  const showName = Boolean(chatSlot?.empty_greeting_show_name)
  const cleanName = (
    chatSlot?.empty_greeting_name ||
    (mode === 'persona_adaptive' ? personaGreeting?.user_name : '') ||
    ''
  ).trim()
  const timeGreeting = resolveTimeOfDayGreeting(now)
  const customSub = (chatSlot?.empty_greeting_subtitle || '').trim()
  const agentName = personaGreeting?.agent_name || 'Zenko'
  const defaultDesc = setupCompleted
    ? `Ask ${agentName} anything — code, debug, research, or orchestrate tasks.`
    : 'Configure an AI provider in Settings to start chatting with Zenko.'

  const interpolate = (template: string) =>
    template
      .split('{time_greeting}')
      .join(timeGreeting)
      .split('{name}')
      .join(cleanName || 'there')
      .split('{agent}')
      .join(agentName)

  let title = 'What are we building?'
  if (mode === 'persona_adaptive') {
    const rawCustom = (chatSlot?.empty_greeting_title || '').trim()
    if (rawCustom) {
      title = interpolate(rawCustom)
    } else if (cleanName) {
      title = `${timeGreeting}, ${cleanName}`
    } else if (personaGreeting?.suggested_title) {
      title = personaGreeting.suggested_title
    } else {
      title = timeGreeting
    }
  } else if (mode === 'time_of_day') {
    title = showName && cleanName ? `${timeGreeting}, ${cleanName}` : timeGreeting
  } else if (mode === 'personal_welcome') {
    title = showName && cleanName ? `Welcome back, ${cleanName}` : 'Welcome back'
  } else if (mode === 'minimal_focus') {
    title = showName && cleanName ? `Ready when you are, ${cleanName}` : 'Where should we start?'
  } else if (mode === 'custom') {
    const rawCustom = (chatSlot?.empty_greeting_title || '').trim()
    title = rawCustom ? interpolate(rawCustom) : showName && cleanName ? `${timeGreeting}, ${cleanName}` : 'What are we building?'
  } else if (showName && cleanName) {
    title = `What are we building, ${cleanName}?`
  }

  let description = defaultDesc
  if (customSub) {
    description = interpolate(customSub)
  } else if (
    setupCompleted &&
    (mode === 'persona_adaptive' || subtitleVariant === 'persona_dynamic') &&
    personaGreeting?.suggested_subtitle
  ) {
    description = personaGreeting.suggested_subtitle
  }

  return {
    title,
    description,
    personaBadge:
      subtitleVariant === 'persona_dynamic'
        ? personaGreeting?.recent_project || agentName
        : undefined,
  }
}

const RESEARCH_TITLE_KEYWORDS = ['research', 'search', 'crawl', 'audit', 'study', 'compare', 'investigat', 'analys']

function truncateStarterTitle(raw: string, maxLen = 28): string {
  const clean = raw.trim().replace(/\s+/g, ' ')
  if (clean.length <= maxLen) return clean
  return `${clean.slice(0, maxLen - 1).trimEnd()}…`
}

export function buildEmptyStateStarters({
  chatSlot,
  activeSessionId,
  recentSessions = [],
  projects = [],
}: {
  chatSlot?: ComponentSlots['chat_page']
  activeSessionId?: string | null
  recentSessions?: readonly Session[]
  projects?: readonly ChatProject[]
}): ResolvedStarterItem[] {
  const mode = chatSlot?.starter_suggestions_mode || 'smart_resume'
  if (mode === 'workspace_defaults') {
    return DEFAULT_STARTERS
  }

  const starters: ResolvedStarterItem[] = []
  const candidates = recentSessions.filter(
    (s) => s.id !== activeSessionId && s.title && s.title.trim().toLowerCase() !== 'new chat',
  )

  const latestChat = candidates[0]
  if (latestChat) {
    starters.push({
      id: `resume-chat-${latestChat.id}`,
      label: `Continue: ${truncateStarterTitle(latestChat.title)}`,
      prompt: `Continue where we left off on "${latestChat.title}".`,
      icon: <History className="size-3.5" />,
      actionKind: 'resume_session',
      targetId: latestChat.id,
    })
  } else {
    starters.push({
      id: 'resume-last-chat-fallback',
      label: 'Continue last chat',
      prompt: 'Recall our most recent work from session memory and suggest the best next step.',
      icon: <History className="size-3.5" />,
      actionKind: 'prompt',
    })
  }

  const latestProject = projects[0]
  if (latestProject) {
    starters.push({
      id: `resume-project-${latestProject.id}`,
      label: `Continue project: ${truncateStarterTitle(latestProject.name, 22)}`,
      prompt: `Let's continue working on project "${latestProject.name}". Review current progress and open tasks.`,
      icon: <FolderOpen className="size-3.5" />,
      actionKind: 'open_project',
      targetId: latestProject.id,
    })
  }

  const latestResearch = candidates.find((s) => {
    const lower = s.title.toLowerCase()
    return s.id !== latestChat?.id && RESEARCH_TITLE_KEYWORDS.some((kw) => lower.includes(kw))
  })
  if (latestResearch) {
    starters.push({
      id: `resume-research-${latestResearch.id}`,
      label: `Continue research: ${truncateStarterTitle(latestResearch.title, 22)}`,
      prompt: `Resume research on "${latestResearch.title}" and summarize open findings.`,
      icon: <Sparkles className="size-3.5" />,
      actionKind: 'resume_session',
      targetId: latestResearch.id,
    })
  } else {
    starters.push({
      id: 'continue-last-research',
      label: 'Continue last research',
      prompt: 'Recall our latest research findings from memory & knowledge graph and continue investigating open questions.',
      icon: <Sparkles className="size-3.5" />,
      actionKind: 'prompt',
    })
  }

  for (const fallback of DEFAULT_STARTERS) {
    if (starters.length >= 4) break
    starters.push(fallback)
  }

  return starters.slice(0, 4)
}

/* ============================================================================
 * Main ChatStream Component (100% Built on Official ChatCN Primitives)
 * ========================================================================== */

const ZENKO_TASK_STATUS_MAP: Readonly<Record<string, 'pending' | 'in-progress' | 'done' | 'blocked' | 'failed'>> = {
  pending: 'pending',
  in_progress: 'in-progress',
  running: 'in-progress',
  done: 'done',
  completed: 'done',
  blocked: 'blocked',
  failed: 'failed',
  error: 'failed',
}

function classifyTurnErrorKind(err: { title: string; detail: string }): 'rate_limit' | 'safety' | 'generic' {
  const hay = `${err.title} ${err.detail}`.toLowerCase()
  if (
    hay.includes('429') ||
    hay.includes('rate limit') ||
    hay.includes('rate_limit') ||
    hay.includes('too many requests') ||
    hay.includes('quota')
  ) {
    return 'rate_limit'
  }
  if (hay.includes('safety') || hay.includes('policy') || hay.includes('shield') || hay.includes('blocked')) {
    return 'safety'
  }
  return 'generic'
}

export function ChatStream({
  sessionId = null,
  events,
  siblings,
  checkpoints = [],
  sessionTasks = [],
  subagents = [],
  skillVersion = 0,
  onSkillNotify,
  pendingApprovals,
  pendingClarifications = [],
  liveOrchestrator = null,
  liveThinking,
  liveText,
  liveTools,
  liveTimeline = [],
  isRunning,
  turnStartedAt = null,
  liveTurnError = null,
  stoppedRun = null,
  activeModel,
  ui,
  setupCompleted,
  onQuickPrompt,
  onRetryTurn,
  onContinueStopped,
  onDiscardStopped,
  onRegenerate,
  onRetryTool,
  onRewindCheckpoint,
  onOpenSetup,
  onEditBranch,
  onSwitchBranch,
  onResolveApproval,
  onResolveClarification,
  centeredComposer,
  isTemporaryChat = false,
  recentSessions = [],
  projects = [],
  personaGreeting = null,
  onSelectSession,
  onNewChatInProject,
}: {
  sessionId?: string | null
  events: SessionEvent[]
  siblings: Record<string, string[]>
  checkpoints?: WorkspaceCheckpoint[]
  sessionTasks?: SessionTask[]
  subagents?: SubagentRecord[]
  skillVersion?: number
  onSkillNotify?: (message: string, tone: 'success' | 'error' | 'info') => void
  pendingApprovals: ApprovalRecord[]
  pendingClarifications?: ClarificationRecord[]
  liveOrchestrator?: OrchestratorStatus | null
  liveThinking: string
  liveText: string
  liveTools: LiveToolItem[]
  liveTimeline?: ExecutionTimelineEntry[]
  isRunning: boolean
  turnStartedAt?: number | null
  liveTurnError?: { title: string; detail: string; retrying: boolean } | null
  stoppedRun?: { words: string[]; reason: string } | null
  activeModel: string
  ui: UiCustomization
  setupCompleted: boolean
  onQuickPrompt: (p: string) => void
  onRetryTurn?: () => void
  onContinueStopped?: () => void
  onDiscardStopped?: () => void
  onRegenerate?: (promptText: string, parentId?: string | null) => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  onRewindCheckpoint?: (
    checkpointId: string,
    mode: RewindMode,
    overwriteManual: boolean,
  ) => Promise<void>
  onOpenSetup: () => void
  onInjectPrompt?: (text: string) => void
  onEditBranch: (parentId: string | null, text: string) => void
  onSwitchBranch: (eventId: string) => void
  onResolveApproval: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onResolveClarification?: (id: string, resolution: AskUserResolution) => void | Promise<void>
  centeredComposer?: ReactNode
  isTemporaryChat?: boolean
  recentSessions?: readonly Session[]
  projects?: readonly ChatProject[]
  personaGreeting?: PersonaGreetingSnapshot | null
  onSelectSession?: (sessionId: string) => void
  onNewChatInProject?: (projectId: string) => void
}) {
  const chatSlot = ui.components.chat_page
  const thoughtsLiveVisibility = chatSlot.chatcn_reasoning_live_visibility || 'auto_collapse'
  const [editingEventId, setEditingEventId] = useState<string | null>(null)
  const [liveInterleavedOpen, setLiveInterleavedOpen] = useState(true)
  const liveInterleavedUserToggledRef = useRef(false)
  const [liveVerticalThoughtsOpen, setLiveVerticalThoughtsOpen] = useState(
    thoughtsLiveVisibility !== 'always_hide',
  )
  const liveVerticalUserToggledRef = useRef(false)
  useEffect(() => {
    liveInterleavedUserToggledRef.current = false
    setLiveInterleavedOpen(true)
    liveVerticalUserToggledRef.current = false
    setLiveVerticalThoughtsOpen(thoughtsLiveVisibility !== 'always_hide')
  }, [turnStartedAt, thoughtsLiveVisibility])
  const hasLiveText = liveText.trim().length > 0
  const hasRunningRawTool = liveTools.some((t) => t.status === 'running')
  useEffect(() => {
    if (!isRunning || chatSlot.chatcn_mode === 'calm_status') return
    if (chatSlot.chatcn_mode === 'vertical_stream') {
      if (thoughtsLiveVisibility !== 'auto_collapse' || liveVerticalUserToggledRef.current) return
      if (!hasLiveText || hasRunningRawTool) return
      const timer = window.setTimeout(() => {
        if (!liveVerticalUserToggledRef.current) {
          setLiveVerticalThoughtsOpen(false)
        }
      }, 380)
      return () => window.clearTimeout(timer)
    }
    // Interleaved mode: smoothly glide the live work drawer closed once the final markdown
    // begins streaming (and no tool is active), so the header already matches "Worked for Xs"
    // height before turn completion (zero abrupt collapse or vertical jump).
    if (liveInterleavedUserToggledRef.current) return
    if (hasRunningRawTool) {
      setLiveInterleavedOpen(true)
      return
    }
    if (!hasLiveText) return
    const timer = window.setTimeout(() => {
      if (!liveInterleavedUserToggledRef.current) {
        setLiveInterleavedOpen(false)
      }
    }, 380)
    return () => window.clearTimeout(timer)
  }, [isRunning, chatSlot.chatcn_mode, thoughtsLiveVisibility, hasLiveText, hasRunningRawTool])
  const blocks = useMemo(() => groupEvents(events, isRunning), [events, isRunning])
  const chatBgKey = chatSlot.background || 'clean'
  const columnWidthClass = CHAT_WIDTH_CLASS[chatSlot.content_width] || CHAT_WIDTH_CLASS.balanced
  const columnMaxWidthStyle = resolveChatColumnMaxWidthStyle(chatSlot)

  const chatcnMode = (chatSlot.chatcn_mode || 'interleaved') as
    | 'interleaved'
    | 'calm_status'
    | 'vertical_stream'
  const rawMessageLayout = chatSlot.chatcn_message_layout || 'auto'
  const isBeuiMessageLayout = rawMessageLayout === 'beui_message' || rawMessageLayout === 'beui_bubble'
  const messageLayout: MessageLayout =
    rawMessageLayout === 'flat' || rawMessageLayout === 'compact' ? rawMessageLayout : 'auto'
  const showAgentAvatar =
    chatSlot.show_agent_avatar !== undefined
      ? chatSlot.show_agent_avatar
      : chatSlot.chatcn_show_avatars !== false
  const showUserAvatar =
    chatSlot.show_user_avatar !== undefined
      ? chatSlot.show_user_avatar
      : Boolean(chatSlot.chatcn_show_avatars)
  const showMeta = Boolean(chatSlot.chatcn_show_meta)
  const showMessageActions = chatSlot.chatcn_show_message_actions !== false
  const showFeedback = Boolean(chatSlot.chatcn_show_feedback)
  const rawFeedbackMode = chatSlot.chatcn_feedback_mode || 'chips'
  const feedbackMode = (rawFeedbackMode === 'popover' ? 'popover' : 'chips') as 'chips' | 'popover'
  const showReadAloud = chatSlot.chatcn_show_read_aloud !== false
  const showCostDisplay = Boolean(chatSlot.chatcn_show_cost_display)
  const rawCostVariant = chatSlot.chatcn_cost_variant || 'message'
  const costVariant = (rawCostVariant === 'run' ? 'run' : 'message') as 'message' | 'run'
  const showSources = chatSlot.chatcn_show_sources !== false
  const showScrollToBottom = chatSlot.chatcn_show_scroll_to_bottom !== false
  const showDividers = chatSlot.chatcn_show_dividers !== false
  const showCheckpoints = chatSlot.chatcn_show_checkpoints !== false
  const showSystemNotices = chatSlot.chatcn_show_system_notices !== false
  const showSafetyNotices = chatSlot.chatcn_show_safety_notices !== false
  const showAgentNotifications = chatSlot.chatcn_show_agent_notifications !== false
  const showPlan = chatSlot.chatcn_show_plan !== false
  const showSubagents = chatSlot.chatcn_show_subagents !== false
  const showBrainstorms = chatSlot.chatcn_show_brainstorm_cards !== false
  const showOrchestratorStrip = chatSlot.chatcn_show_orchestrator_strip === true
  const activityBadgesPos = chatSlot.activity_badges_position || 'under_header'
  const systemNoticeVariant = chatSlot.chatcn_system_notice_variant || 'chatcn'
  const safetyNoticeVariant = chatSlot.chatcn_safety_notice_variant || 'chatcn'
  const scrollToBottomStyle = (chatSlot.scroll_to_bottom_style || 'floating_circle') as ScrollToBottomStyle
  const scrollToBottomIcon = (chatSlot.scroll_to_bottom_icon || 'arrow_down') as ScrollToBottomIconKey
  const scrollToBottomPosition = (chatSlot.scroll_to_bottom_position || 'center') as ScrollToBottomPosition
  const useHeroScrollShadow = ui.surface.scroll_indicator === 'heroui_scroll_shadow'
  const sourcesDrawerVariant = chatSlot.chatcn_sources_variant || 'chatcn_source_document'
  const useBeuiSourcesDrawer = sourcesDrawerVariant === 'beui_kit_citations'
  const useAiElementsSources = sourcesDrawerVariant === 'ai_elements_sources'
  const useUiStacksCitationRow = sourcesDrawerVariant === 'uistacks_citation_row'
  const useSmoothUiSources = sourcesDrawerVariant === 'smoothui_sources'
  const useKokonutSourcesDrawer = sourcesDrawerVariant === 'kokonut_citations'
  const useAuiPlan = chatSlot.chatcn_plan_variant === 'aui_agent_plan'
  const useKobraPlan = chatSlot.chatcn_plan_variant === 'kobra_plan_card'
  const useAiElementsPlan = chatSlot.chatcn_plan_variant === 'ai_elements_plan'
  const useUiStacksPlan = chatSlot.chatcn_plan_variant === 'uistacks_plan_card'
  const useKokonutPlan = chatSlot.chatcn_plan_variant === 'kokonut_plan'
  const messageChrome = resolveComponentChrome(chatSlot, 'message')
  const userMessageChrome =
    resolveComponentChrome(chatSlot, 'user_message') || messageChrome
  const agentMessageChrome =
    resolveComponentChrome(chatSlot, 'agent_message') || messageChrome
  const dividerStyle = chatSlot.divider_style || 'classic_line'
  const dividerChrome = resolveComponentChrome(chatSlot, 'chatcn_conversation_divider', {
    padIfStyled: 'px-2.5 py-1',
  })
  const checkpointVariant = chatSlot.chatcn_checkpoint_variant || 'chatcn'
  const checkpointChrome = resolveComponentChrome(chatSlot, 'chatcn_checkpoint', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const systemNoticeChrome = resolveComponentChrome(chatSlot, 'chatcn_system_notice')
  const safetyNoticeChrome = resolveComponentChrome(chatSlot, 'chatcn_safety_notice')
  const userBubbleClass =
    USER_BUBBLE_STYLE_CLASS[chatSlot.user_bubble || 'soft_card'] ||
    USER_BUBBLE_STYLE_CLASS.soft_card
  const agentSurfaceStyle = chatSlot.agent_message_layout || 'flat'
  const agentSurfaceClass =
    AGENT_SURFACE_STYLE_CLASS[agentSurfaceStyle] || ''
  const sourcesChrome = resolveComponentChrome(chatSlot, 'sources')
  const scrollerChrome = resolveComponentChrome(chatSlot, 'scroller')
  const scrollbarChrome = resolveComponentChrome(chatSlot, 'chatcn_scrollbar')
  const emptyStateChrome = resolveComponentChrome(chatSlot, 'chatcn_empty_state')
  const suggestionsChrome = resolveComponentChrome(chatSlot, 'chatcn_suggestions')
  const feedbackChrome = resolveComponentChrome(chatSlot, 'chatcn_message_feedback')
  const readAloudChrome = resolveComponentChrome(chatSlot, 'chatcn_read_aloud')
  const readAloudVariant = chatSlot.chatcn_read_aloud_variant || 'icon_button'
  const subagentVariant = chatSlot.chatcn_subagent_variant || 'card'
  const subagentVariantCls = SUBAGENT_VARIANT_CLASS[subagentVariant] || ''
  const subagentChrome = resolveComponentChrome(chatSlot, 'chatcn_subagent')
  const agentNotifChrome = resolveComponentChrome(chatSlot, 'chatcn_agent_notification')
  const agentNotifVariant = chatSlot.chatcn_agent_notification_variant || 'chatcn'
  const turnMetaChrome = resolveComponentChrome(chatSlot, 'turn_meta', { padIfStyled: 'px-2 py-0.5' })
  const actionsChrome = resolveComponentChrome(chatSlot, 'chatcn_message_actions', {
    padIfStyled: 'px-2 py-1',
  })
  const emptyAlign = (chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'
  const rawSuggestionsVariant = chatSlot.chatcn_suggestions_variant || 'chips'
  const suggestionsVariant = (
    rawSuggestionsVariant === 'rows' || rawSuggestionsVariant === 'cards'
      ? rawSuggestionsVariant
      : 'chips'
  ) as 'chips' | 'rows' | 'cards'

  // Reset inline edit state when switching chats
  useEffect(() => {
    setEditingEventId(null)
  }, [sessionId])

  const [voiceCfg, setVoiceCfg] = useState<VoiceConfigState>(getCachedVoiceConfig)
  const synthesizeReadAloudSentence = useCallback(
    (speechText: string, { signal }: { signal: AbortSignal }) =>
      synthesizeWithZenkoVoice(speechText, { signal }),
    [],
  )
  useEffect(() => {
    const unsub = subscribeVoiceConfig(setVoiceCfg)
    void loadVoiceConfig()
    return unsub
  }, [])

  const normalizedLiveTools = useMemo<NormalizedToolStep[]>(
    () =>
      liveTools.map((t) =>
        unwrapNormalizedTool({
          id: t.call_id,
          name: t.tool_name,
          args_preview: t.args_preview,
          raw_args: t.raw_args,
          status: t.status,
          duration_ms: t.duration_ms,
          diff: t.diff,
          content: t.output_preview || '',
        }),
      ),
    [liveTools],
  )

  const hasLiveTurn =
    isRunning ||
    liveThinking.trim().length > 0 ||
    liveText.trim().length > 0 ||
    liveTools.length > 0 ||
    pendingApprovals.length > 0 ||
    pendingClarifications.length > 0 ||
    Boolean(liveTurnError) ||
    Boolean(stoppedRun)

  // Prevent duplicate assistant message / second avatar when SQLite refreshes mid-turn:
  // if the agent is actively running AND the last block in `blocks` is an in-flight
  // assistant group, merge it into the single live assistant turn!
  const trailingInFlightGroup =
    hasLiveTurn &&
    isRunning &&
    blocks.length > 0 &&
    blocks[blocks.length - 1]?.kind === 'assistant'
      ? (blocks[blocks.length - 1] as { kind: 'assistant'; group: AssistantGroup }).group
      : null

  const visibleBlocks = trailingInFlightGroup ? blocks.slice(0, -1) : blocks
  const lastAssistantBlockIdx = useMemo(() => {
    for (let i = visibleBlocks.length - 1; i >= 0; i--) {
      if (visibleBlocks[i]?.kind === 'assistant') return i
    }
    return -1
  }, [visibleBlocks])

  const effectiveLiveTimeline = useMemo<ExecutionTimelineEntry[]>(() => {
    const baseEntries: ExecutionTimelineEntry[] = []
    if (trailingInFlightGroup) {
      baseEntries.push(...trailingInFlightGroup.timeline)
      if (trailingInFlightGroup.finalText.trim()) {
        baseEntries.push({
          id: `${trailingInFlightGroup.key}-inflight-note`,
          kind: 'note',
          text: trailingInFlightGroup.finalText,
        })
      }
    }
    if (liveTimeline.length > 0) {
      if (baseEntries.length === 0) return liveTimeline
      const existingToolIds = new Set<string>()
      const existingThinkingTexts = new Set<string>()
      for (const e of baseEntries) {
        if (e.kind === 'tools') {
          for (const t of e.tools) existingToolIds.add(t.id)
        } else if (e.kind === 'thinking' && e.text.trim()) {
          existingThinkingTexts.add(e.text.trim())
        }
      }
      const dedupedLive = liveTimeline
        .map((e) =>
          e.kind === 'tools'
            ? { ...e, tools: e.tools.filter((t) => !existingToolIds.has(t.id)) }
            : e,
        )
        .filter((e) => {
          if (e.kind === 'tools') return e.tools.length > 0
          if (e.kind === 'thinking' && !e.active && existingThinkingTexts.has(e.text.trim())) {
            return false
          }
          return true
        })
      return [...baseEntries, ...dedupedLive]
    }
    const fallback: ExecutionTimelineEntry[] = [...baseEntries]
    const hasRunningTool = normalizedLiveTools.some((t) => t.status === 'running')
    if (liveThinking.trim()) {
      fallback.push({
        id: 'live-thinking',
        kind: 'thinking',
        text: liveThinking,
        active: isRunning && !liveText.trim() && !hasRunningTool,
      })
    }
    if (normalizedLiveTools.length > 0) {
      fallback.push({
        id: 'live-tools',
        kind: 'tools',
        tools: normalizedLiveTools,
      })
    }
    return fallback
  }, [trailingInFlightGroup, liveTimeline, liveThinking, normalizedLiveTools, isRunning, liveText])

  const effectiveLiveThinking = trailingInFlightGroup?.thinking
    ? liveThinking
      ? `${trailingInFlightGroup.thinking}\n\n${liveThinking}`
      : trailingInFlightGroup.thinking
    : liveThinking

  const effectiveLiveTools = useMemo<NormalizedToolStep[]>(() => {
    if (!trailingInFlightGroup) return normalizedLiveTools
    const priorTools: NormalizedToolStep[] = trailingInFlightGroup.tools.map((t, i) =>
      unwrapNormalizedTool({
        id: t.call_id || `${trailingInFlightGroup.key}-t-${i}`,
        name: t.name,
        args_preview: t.args_preview,
        raw_args: t.raw_args,
        status: t.is_error ? 'error' : 'ok',
        duration_ms: t.duration_ms,
        diff: t.diff,
        content: t.content,
      }),
    )
    const seen = new Set(priorTools.map((t) => t.id))
    return [...priorTools, ...normalizedLiveTools.filter((t) => !seen.has(t.id))]
  }, [trailingInFlightGroup, normalizedLiveTools])

  const emptyGreeting = useMemo(
    () => resolveEmptyGreeting(chatSlot, setupCompleted, new Date(), personaGreeting),
    [
      chatSlot.empty_greeting_mode,
      chatSlot.empty_subtitle_variant,
      chatSlot.empty_greeting_show_name,
      chatSlot.empty_greeting_name,
      chatSlot.empty_greeting_title,
      chatSlot.empty_greeting_subtitle,
      setupCompleted,
      personaGreeting,
    ],
  )

  const emptyStarters = useMemo(
    () =>
      buildEmptyStateStarters({
        chatSlot,
        activeSessionId: sessionId,
        recentSessions,
        projects,
      }),
    [chatSlot.starter_suggestions_mode, sessionId, recentSessions, projects],
  )

  const handleSelectStarter = useCallback(
    (item: ResolvedStarterItem) => {
      if (item.actionKind === 'resume_session' && item.targetId && onSelectSession) {
        onSelectSession(item.targetId)
        return
      }
      if (item.actionKind === 'open_project' && item.targetId) {
        const latestInProject = recentSessions.find((s) => s.project_id === item.targetId)
        if (latestInProject && onSelectSession) {
          onSelectSession(latestInProject.id)
          return
        }
        if (onNewChatInProject) {
          onNewChatInProject(item.targetId)
          return
        }
      }
      onQuickPrompt(item.prompt)
    },
    [onNewChatInProject, onQuickPrompt, onSelectSession, recentSessions],
  )

  const reduceMotion = useReducedMotion() === true
  const isEmpty = visibleBlocks.length === 0 && !hasLiveTurn

  if (isEmpty) {
    return (
      <div
        data-chat-bg={chatBgKey}
        data-temp-transition="smooth"
        className={cn(
          'zenko-chat-bg zenko-chat-scroll relative z-10 flex min-h-0 flex-1 flex-col overflow-y-auto chatcn-scroll',
          scrollbarChrome,
        )}
      >
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={isTemporaryChat ? 'empty-incognito' : 'empty-standard'}
            initial={
              reduceMotion
                ? { opacity: 0 }
                : { opacity: 0, y: 8, scale: 0.985, filter: 'blur(4px)' }
            }
            animate={{ opacity: 1, y: 0, scale: 1, filter: 'blur(0px)' }}
            exit={
              reduceMotion
                ? { opacity: 0 }
                : { opacity: 0, y: -6, scale: 0.985, filter: 'blur(4px)' }
            }
            transition={{ duration: reduceMotion ? 0.12 : 0.28, ease: [0.22, 1, 0.36, 1] }}
            className="flex min-h-full w-full flex-1 flex-col"
          >
        <EmptyState
          title={
            isTemporaryChat ? (
              <span className="inline-flex flex-col items-center gap-3">
                <motion.span
                  aria-hidden="true"
                  initial={reduceMotion ? undefined : { scale: 0.84, rotate: -6 }}
                  animate={reduceMotion ? undefined : { scale: 1, rotate: 0 }}
                  transition={{ type: 'spring', stiffness: 360, damping: 24 }}
                  className="flex size-12 items-center justify-center rounded-full border border-[color-mix(in_srgb,var(--accent)_38%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)] shadow-[0_10px_28px_rgba(0,0,0,0.22)]"
                >
                  <EyeOff className="size-5" />
                </motion.span>
                <span>Incognito Chat</span>
              </span>
            ) : (
              emptyGreeting.title
            )
          }
          description={
            isTemporaryChat
              ? 'Private temporary session — not saved to chat history or long-term memory.'
              : emptyGreeting.description
          }
          subtitleVariant={
            isTemporaryChat ? 'classic' : chatSlot.empty_subtitle_variant || 'classic'
          }
          greetingAnimation={
            isTemporaryChat ? 'none' : chatSlot.empty_greeting_animation || 'none'
          }
          personaBadge={isTemporaryChat ? undefined : emptyGreeting.personaBadge}
          align={emptyAlign}
          composer={centeredComposer}
          className={emptyStateChrome}
        >
          {setupCompleted ? (
            rawSuggestionsVariant === 'ai_elements_suggestions' ? (
              <AiElementsSuggestions
                items={emptyStarters.map((s) => s.label)}
                onSelect={(label) => {
                  const found = emptyStarters.find((s) => s.label === label)
                  if (found) handleSelectStarter(found)
                  else onQuickPrompt(label)
                }}
                className={cn(
                  centeredComposer ? 'mt-4' : 'mt-8',
                  emptyAlign === 'center' && 'justify-center',
                  suggestionsChrome,
                )}
              />
            ) : (
              <Suggestions
                variant={suggestionsVariant}
                className={cn(
                  centeredComposer ? 'mt-4' : 'mt-8',
                  emptyAlign === 'center' && suggestionsVariant === 'chips'
                    ? 'items-center [&>[role=group]]:justify-center'
                    : 'w-full',
                  suggestionsChrome,
                )}
              >
                {emptyStarters.map((s) => (
                  <Suggestion
                    key={s.id}
                    icon={s.icon}
                    value={s.prompt}
                    onSelect={() => handleSelectStarter(s)}
                  >
                    {s.label}
                  </Suggestion>
                ))}
              </Suggestions>
            )
          ) : (
            <div className="mt-6">
              <button
                type="button"
                onClick={onOpenSetup}
                className="chatcn-focus chatcn-press rounded-chatcn-md bg-chatcn-primary text-chatcn-primary-fg chatcn-text-13 px-4 py-2 font-medium"
              >
                Open Provider Settings
              </button>
            </div>
          )}
        </EmptyState>
          </motion.div>
        </AnimatePresence>
      </div>
    )
  }

  let lastDayKey = ''

  const transcriptBody = (
    <>
        {visibleBlocks.map((block, blockIdx) => {
          const isLatestBlock = blockIdx === visibleBlocks.length - 1 && !hasLiveTurn

          if (block.kind === 'compaction_checkpoint') {
            if (!showSystemNotices) return null
            const freed = Math.max(
              0,
              block.estimated_tokens_before - block.estimated_tokens_after,
            )
            return (
              <div key={block.id} className="flex flex-col gap-2">
                <ContextCompactionDivider freedTokens={freed > 0 ? freed : undefined} />
                {block.compacted_events_count > 0 ? (
                  systemNoticeVariant === 'beui_alert' ? (
                    <BeuiNoticeCard
                      tone="info"
                      title="Context compacted"
                      description={`Compacted ${block.compacted_events_count} earlier events into session summary.`}
                      className={systemNoticeChrome}
                    />
                  ) : (
                    <SystemNotice className={systemNoticeChrome}>
                      Compacted {block.compacted_events_count} earlier events into session summary.
                    </SystemNotice>
                  )
                ) : null}
              </div>
            )
          }

          if (block.kind === 'user') {
            const ev = block.event
            const text = String(ev.content_json?.text || '')
            const parentKey = ev.parent_id ?? 'root'
            const branchList = siblings[parentKey] || [ev.id]
            const branchIdx = Math.max(0, branchList.indexOf(ev.id))
            const dayLabel = formatDayBucket(ev.created_at) || 'Today'
            const showDay = Boolean(showDividers && dayLabel && dayLabel !== lastDayKey)
            if (dayLabel) lastDayKey = dayLabel

            const isEditing = editingEventId === ev.id
            const matchingCheckpoint = checkpoints.find((c) => c.event_id === ev.id)
            const inlineCheckpointNode =
              showCheckpoints &&
              matchingCheckpoint &&
              onRewindCheckpoint &&
              checkpointVariant !== 'compact_button' ? (
                checkpointVariant === 'ai_elements_checkpoint' ? (
                  <AiElementsCheckpoint
                    label={matchingCheckpoint.label || 'Workspace checkpoint'}
                    time={formatTurnTimestamp(matchingCheckpoint.created_at, 'relative')}
                    onRestore={() => {
                      void onRewindCheckpoint(matchingCheckpoint.id, 'code_and_conversation', false)
                    }}
                    className={checkpointChrome}
                  />
                ) : (
                  <Checkpoint
                    label={matchingCheckpoint.label || 'Workspace checkpoint'}
                    time={formatTurnTimestamp(matchingCheckpoint.created_at, 'relative')}
                    files={matchingCheckpoint.changed_files.map((p) => ({ path: p }))}
                    onRestore={() => {
                      void onRewindCheckpoint(matchingCheckpoint.id, 'code_and_conversation', false)
                    }}
                    className={checkpointChrome}
                  />
                )
              ) : null

            const rawAtts = Array.isArray(ev.content_json?.attachments)
              ? (ev.content_json.attachments as Array<Record<string, any>>)
              : []
            const userAttachments: ComposerAttachmentItem[] = rawAtts
              .filter((a) => a && typeof a.name === 'string')
              .map((a, idx) => ({
                id: String(a.id || `${ev.id}-att-${idx}`),
                name: String(a.name),
                mime_type: String(a.mime_type || 'application/octet-stream'),
                size_bytes: Number(a.size_bytes || 0),
                kind: (a.kind || 'document') as ComposerAttachmentItem['kind'],
                preview_url: typeof a.preview_url === 'string' ? a.preview_url : undefined,
                workspace_path: typeof a.workspace_path === 'string' ? a.workspace_path : undefined,
              }))
            const attachmentsVariant =
              chatSlot.composer_attachments_variant || 'aui_composer_attachments'
            const attachmentsShowSize = chatSlot.composer_attachments_show_size !== false
            const attachmentsChrome = resolveComponentChrome(chatSlot, 'composer_attachments')

            return (
              <div key={ev.id} className="flex flex-col gap-4">
                {showDay && dayLabel ? (
                  <ZenkoConversationDivider
                    label={dayLabel}
                    style={dividerStyle}
                    chromeClass={dividerChrome}
                  />
                ) : null}
                {inlineCheckpointNode}
                <Message from="user" layout={messageLayout} latest={isLatestBlock}>
                  {showUserAvatar ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
                  {userAttachments.length > 0 ? (
                    <div className="flex w-full justify-end pb-1">
                      <ComposerAttachmentsStrip
                        items={userAttachments}
                        variant={attachmentsVariant}
                        showSize={attachmentsShowSize}
                        itemChromeClass={attachmentsChrome}
                        readOnly
                        className="justify-end"
                      />
                    </div>
                  ) : null}
                  {isEditing ? (
                    <MessageEdit
                      defaultValue={text}
                      submitLabel="Send"
                      allowUnchanged
                      onSave={(next) => {
                        setEditingEventId(null)
                        if (next.trim()) {
                          onEditBranch(ev.parent_id ?? null, next.trim())
                        }
                      }}
                      onCancel={() => setEditingEventId(null)}
                      className="w-full max-w-[85%]"
                    />
                  ) : text.trim().length > 0 ? (
                    isBeuiMessageLayout ? (
                      <BeuiMessage from="user" className="w-full">
                        <BeuiMessageContent>
                          <BeuiMessageBubble
                            variant={rawMessageLayout === 'beui_bubble' ? 'tint' : 'soft'}
                            align="end"
                            className={userMessageChrome}
                          >
                            <BeuiMessageBubbleContent>{text}</BeuiMessageBubbleContent>
                          </BeuiMessageBubble>
                        </BeuiMessageContent>
                      </BeuiMessage>
                    ) : (
                      <MessageContent className={cn(userBubbleClass, userMessageChrome)}>
                        {text}
                      </MessageContent>
                    )
                  ) : null}
                  {(showMeta || (!isEditing && showMessageActions)) ? (
                    <div
                      data-slot="user-message-footer"
                      className="flex flex-wrap items-center justify-end gap-2"
                    >
                      {!isEditing && showMessageActions ? (
                        <MessageActions className="min-h-6 gap-0.5">
                          {branchList.length > 1 ? (
                            <BranchNavigator
                              count={branchList.length}
                              index={branchIdx}
                              onIndexChange={(idx) => {
                                const targetId = branchList[idx]
                                if (targetId && targetId !== ev.id) onSwitchBranch(targetId)
                              }}
                            />
                          ) : null}
                          <MessageActionCopy value={text} label="Copy message" />
                          <MessageAction
                            label="Edit message"
                            onClick={() => setEditingEventId(ev.id)}
                          >
                            <Pencil className="size-3.5" />
                          </MessageAction>
                          {showCheckpoints && matchingCheckpoint && onRewindCheckpoint ? (
                            <CheckpointMenuButton
                              sessionId={sessionId}
                              checkpoints={checkpoints}
                              turnCheckpointId={matchingCheckpoint.id}
                              onRewind={onRewindCheckpoint}
                            />
                          ) : null}
                        </MessageActions>
                      ) : null}
                      {showMeta ? <MessageMeta time={ev.created_at} /> : null}
                    </div>
                  ) : null}
                </Message>
              </div>
            )
          }

          // Assistant turn
          const grp = block.group
          const normalizedTools: NormalizedToolStep[] = grp.tools.map((t, i) => ({
            id: t.call_id || `${grp.key}-tool-${i}`,
            name: t.name,
            args_preview: t.args_preview,
            raw_args: t.raw_args,
            status: t.is_error ? 'error' : 'ok',
            duration_ms: t.duration_ms,
            diff: t.diff,
            content: t.content,
          }))
          const prevUser =
            blockIdx > 0 && visibleBlocks[blockIdx - 1]?.kind === 'user'
              ? (visibleBlocks[blockIdx - 1] as { kind: 'user'; event: SessionEvent }).event
              : null
          const answerText = grp.finalText || grp.text
          const thoughtMs = computeGroupThoughtMs(grp)
          const activityBadges = buildTurnActivityBadges(grp.tools, grp.skillCruds, chatSlot)
          const turnOrchestrator =
            grp.orchestrator ??
            (blockIdx === lastAssistantBlockIdx && !hasLiveTurn ? liveOrchestrator : null)
          const turnSources = showSources ? extractSourcesFromTurn(grp.tools, answerText) : []
          const displayAnswerText =
            turnSources.length > 0 ? stripTrailingSourcesBlock(answerText) : answerText
          const tokenFormat = chatSlot.token_format || 'compact_whole'
          const shortModel = shortModelDisplay(grp.model)
          const formattedDuration =
            grp.durationMs > 0
              ? grp.durationMs < 1000
                ? `${Math.round(grp.durationMs)} ms`
                : `${(grp.durationMs / 1000).toFixed(1)} s`
              : ''
          const relativeStamp = grp.timestamp
            ? formatTurnTimestamp(grp.timestamp, 'relative')
            : ''
          const exactTimestamp = grp.timestamp
            ? new Date(grp.timestamp).toLocaleString(undefined, {
                dateStyle: 'medium',
                timeStyle: 'short',
              })
            : ''
          const exactTokenTitle =
            grp.tokens > 0
              ? `${formatTokenCount(grp.tokens, 'grouped')} tokens${
                  grp.cache_read > 0 ? ` · ${formatTokenCount(grp.cache_read, 'grouped')} cached` : ''
                }${grp.cost_usd > 0 ? ` · $${grp.cost_usd.toFixed(4)}` : ''}`
              : undefined

          // Customizable bottom turn metadata (model moved to top header by default; every field toggleable)
          const showCostBadges = ui.widgets?.show_cost_badges !== false
          const showTurnTimestamps = ui.widgets?.show_timestamps !== false
          const modelPos = chatSlot.turn_meta_model_position || 'top'
          const showModelBottom = modelPos === 'bottom' || modelPos === 'both'
          const showTokensMeta = chatSlot.turn_meta_show_tokens !== false && showCostBadges
          const showCachedMeta = chatSlot.turn_meta_show_cached !== false && showCostBadges
          const showCostMeta = chatSlot.turn_meta_show_cost !== false && showCostBadges
          const showDurationMeta = chatSlot.turn_meta_show_duration !== false
          const showTimestampMeta = chatSlot.turn_meta_show_timestamp !== false && showTurnTimestamps

          const metaParts: ReactNode[] = []
          if (shortModel && showModelBottom) {
            metaParts.push(
              <span key="model" className="text-[var(--muted)]/85">
                {shortModel}
              </span>,
            )
          }
          if (showTokensMeta && grp.tokens > 0) {
            metaParts.push(
              <ZenkoTooltip key="tokens" label={exactTokenTitle || ''} side="top">
                <span className="tabular-nums">
                  {formatTokenCount(grp.tokens, tokenFormat)} tok
                </span>
              </ZenkoTooltip>,
            )
          }
          if (showCachedMeta && grp.cache_read > 0) {
            metaParts.push(
              <span key="cached" className="tabular-nums">
                {formatTokenCount(grp.cache_read, tokenFormat)} cached
              </span>,
            )
          }
          if (showCostMeta && grp.cost_usd > 0) {
            metaParts.push(
              <span key="cost" className="tabular-nums">
                ${grp.cost_usd.toFixed(4)}
              </span>,
            )
          }
          if (showDurationMeta && formattedDuration) {
            metaParts.push(
              <span key="duration" className="tabular-nums">
                {formattedDuration}
              </span>,
            )
          }
          if (showTimestampMeta && relativeStamp) {
            metaParts.push(
              <ZenkoTooltip key="time" label={exactTimestamp} side="top">
                <time dateTime={grp.timestamp} className="tabular-nums">
                  {relativeStamp}
                </time>
              </ZenkoTooltip>,
            )
          }

          const tokenMetaNode =
            metaParts.length > 0 || (showCostDisplay && (grp.cost_usd > 0 || grp.tokens > 0)) ? (
              <span
                data-slot="turn-meta-footer"
                className={cn(
                  'inline-flex flex-wrap items-center gap-x-1.5 gap-y-0.5 font-mono text-[11px] tabular-nums text-[var(--muted)]/75',
                  turnMetaChrome,
                )}
              >
                {metaParts.map((part, idx) => (
                  <span key={idx} className="inline-flex items-center gap-1.5">
                    {idx > 0 ? <span aria-hidden="true" className="opacity-50">·</span> : null}
                    {part}
                  </span>
                ))}
                {showCostDisplay && (grp.cost_usd > 0 || grp.tokens > 0) ? (
                  rawCostVariant === 'beui_pro_credits' ? (
                    <BeuiProAgentChatCredits
                      totalCostUsd={grp.cost_usd}
                      model={shortModel || grp.model}
                      className={resolveComponentChrome(chatSlot, 'chatcn_cost_display')}
                      segments={[
                        ...(grp.cache_read > 0
                          ? [{ id: 'cache', label: 'Cache read', tokens: grp.cache_read, costUsd: 0 }]
                          : []),
                        ...(grp.tokens > 0
                          ? [{ id: 'total', label: 'Total tokens', tokens: grp.tokens, costUsd: grp.cost_usd }]
                          : []),
                      ]}
                    />
                  ) : (
                    <CostDisplay
                      cost={grp.cost_usd}
                      variant={costVariant}
                      model={grp.model}
                      className={resolveComponentChrome(chatSlot, 'chatcn_cost_display')}
                      breakdown={[
                        ...(grp.cache_read > 0
                          ? [{ key: 'cache', label: 'Cache read', tokens: grp.cache_read, cost: 0 }]
                          : []),
                        ...(grp.tokens > 0
                          ? [{ key: 'total', label: 'Total tokens', tokens: grp.tokens, cost: grp.cost_usd }]
                          : []),
                      ]}
                    />
                  )
                ) : null}
              </span>
            ) : undefined
          const handleRegenerateTurn =
            prevUser && onRegenerate
              ? () =>
                  onRegenerate(
                    String(prevUser.content_json?.text || ''),
                    prevUser.parent_id ?? null,
                  )
              : undefined
          const turnCheckpoint = prevUser
            ? checkpoints.find((c) => c.event_id === prevUser.id)
            : undefined
          const classicSkillAction =
            grp.skillCruds.length > 0 ? (
              <SkillCrudMenuButton
                sessionId={sessionId}
                operations={grp.skillCruds}
                popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
                skillVersion={skillVersion}
                onNotify={onSkillNotify}
              />
            ) : null
          const classicCheckpointAction =
            showCheckpoints && turnCheckpoint && onRewindCheckpoint ? (
              <CheckpointMenuButton
                sessionId={sessionId}
                checkpoints={checkpoints}
                turnCheckpointId={turnCheckpoint.id}
                popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
                restorePointsStyle={chatSlot.restore_points_style || 'uistacks_restore_points'}
                onRewind={onRewindCheckpoint}
              />
            ) : null
          const feedbackControlNode =
            showFeedback && answerText.trim() ? (
              rawFeedbackMode === 'uistacks_feedback' ? (
                <UiStacksFeedback className={feedbackChrome} />
              ) : rawFeedbackMode === 'uistacks_feedback_form' ? (
                <UiStacksChatFeedbackForm className={cn('mt-2 w-full max-w-md', feedbackChrome)} />
              ) : (
                <MessageFeedback reasonMode={feedbackMode} className={feedbackChrome} />
              )
            ) : null
          const extraFooterActions =
            (showReadAloud && answerText.trim()) ||
            classicSkillAction ||
            classicCheckpointAction ||
            (feedbackControlNode && rawFeedbackMode !== 'uistacks_feedback_form') ? (
              <span className="inline-flex items-center gap-1">
                {showReadAloud && answerText.trim() ? (
                  <ReadAloud
                    text={answerText}
                    variant={readAloudVariant}
                    className={readAloudChrome}
                    lang={hasTamilScript(answerText) ? 'ta-IN' : 'en-US'}
                    defaultRate={voiceCfg.tts_rate || 1}
                    provider={voiceCfg.tts_provider}
                    useAdaptivePipeline={voiceCfg.tts_provider !== 'browser'}
                    onSynthesize={
                      voiceCfg.tts_provider !== 'browser'
                        ? synthesizeReadAloudSentence
                        : undefined
                    }
                  />
                ) : null}
                {classicSkillAction}
                {classicCheckpointAction}
                {rawFeedbackMode !== 'uistacks_feedback_form' ? feedbackControlNode : null}
              </span>
            ) : undefined

          return (
            <Message
              key={grp.key}
              from="assistant"
              layout={messageLayout}
              latest={isLatestBlock}
              animate={false}
            >
              {showAgentAvatar ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
              <MessageContent className={cn(agentSurfaceClass, agentMessageChrome)}>
                {chatSlot.show_assistant_header !== false ||
                (showOrchestratorStrip && turnOrchestrator) ||
                (activityBadgesPos === 'in_header' && activityBadges.length > 0) ? (
                  <div className="mb-1.5 flex flex-wrap items-center gap-2">
                    <ZenkoAssistantHeader
                      model={grp.model}
                      timestamp={grp.timestamp}
                      chatSlot={chatSlot}
                      className="mb-0"
                    />
                    {showOrchestratorStrip && turnOrchestrator ? (
                      <LiveOrchestratorPill
                        status={turnOrchestrator}
                        live={false}
                        chatSlot={chatSlot}
                      />
                    ) : null}
                    {activityBadgesPos === 'in_header' && activityBadges.length > 0 ? (
                      <ZenkoActivityBadgesBar
                        items={activityBadges}
                        chatSlot={chatSlot}
                        compact={true}
                        className="mt-0"
                      />
                    ) : null}
                  </div>
                ) : null}
                {activityBadgesPos === 'under_header' && activityBadges.length > 0 ? (
                  <ZenkoActivityBadgesBar
                    items={activityBadges}
                    chatSlot={chatSlot}
                    className="mt-0 mb-2"
                  />
                ) : null}
                <AgentResponseFlow
                  mode={chatcnMode}
                  timeline={grp.timeline}
                  aggregatedThinking={grp.thinking}
                  aggregatedTools={normalizedTools}
                  finalText={displayAnswerText}
                  isLive={false}
                  isRunning={false}
                  thoughtDurationMs={thoughtMs > 0 ? thoughtMs : undefined}
                  turnDurationMs={grp.durationMs > 0 ? grp.durationMs : undefined}
                  chatSlot={chatSlot}
                  onRetryTool={onRetryTool}
                />
                {showPlan && grp.plan && grp.plan.steps.length > 0 ? (
                  <div className="mt-3">
                    {useAuiPlan ? (
                      <AuiAgentPlan
                        title={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        steps={grp.plan.steps.map((s) => ({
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
                    ) : useKobraPlan ? (
                      <KobraPlanCard
                        goal={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        items={grp.plan.steps.map((s) => ({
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
                    ) : useKokonutPlan ? (
                      <KokonutPlan
                        title={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        steps={grp.plan.steps.map((s) => ({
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
                    ) : useUiStacksPlan ? (
                      <UiStacksPlanCard
                        title={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        tasks={grp.plan.steps.map((s, idx) => ({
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
                          created_at: grp.timestamp,
                          updated_at: grp.timestamp,
                        }))}
                      />
                    ) : useAiElementsPlan ? (
                      <AiElementsPlan
                        title={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        steps={grp.plan.steps.map((s) => ({
                          id: s.id,
                          title: s.title,
                          done: s.status === 'completed',
                        }))}
                      />
                    ) : (
                      <Plan
                        title={grp.plan.goal || 'Execution Plan'}
                        className={resolveComponentChrome(chatSlot, 'chatcn_plan')}
                        state={
                          grp.plan.steps.every((s) => s.status === 'completed')
                            ? 'done'
                            : grp.plan.steps.some((s) => s.status === 'in_progress')
                              ? 'running'
                              : 'approved'
                        }
                        steps={grp.plan.steps.map((s) => ({
                          id: s.id,
                          title: s.title,
                          detail: s.verification || undefined,
                          status: ZENKO_TASK_STATUS_MAP[s.status] ?? 'pending',
                        }))}
                      />
                    )}
                  </div>
                ) : null}
                {showBrainstorms && grp.brainstorms.length > 0 ? (
                  <div className="flex flex-col gap-2">
                    {grp.brainstorms.map((spec) => (
                      <BrainstormSpecCard key={spec.id} spec={spec} />
                    ))}
                  </div>
                ) : null}
                <TurnChangedFilesManifest tools={grp.tools} chatSlot={chatSlot} />
                {turnSources.length > 0 ? (
                  <div data-slot="turn-sources-drawer" className="mt-3 [overflow-wrap:normal]">
                    {useSmoothUiSources ? (
                      <SmoothUiSources
                        sources={turnSources.map((s, idx) => ({
                          id: s.id || `${grp.key}-src-${idx}`,
                          title: s.title || s.domain || s.url,
                          url: s.url,
                          domain: s.domain,
                        }))}
                        className={sourcesChrome}
                      />
                    ) : useKokonutSourcesDrawer ? (
                      <KokonutAICitations
                        sources={turnSources.map((s, idx) => ({
                          id: s.id || `${grp.key}-src-${idx}`,
                          title: s.title || s.domain || s.url,
                          url: s.url,
                          site: s.domain,
                        }))}
                        className={sourcesChrome}
                      />
                    ) : useUiStacksCitationRow ? (
                      <UiStacksCitationRow
                        sources={turnSources.map((s, idx) => ({
                          id: s.id || `${grp.key}-src-${idx}`,
                          title: s.title || s.domain || s.url,
                          domain: s.domain || s.url,
                          href: s.url,
                        }))}
                        className={sourcesChrome}
                      />
                    ) : useAiElementsSources ? (
                      <AiElementsSources sources={turnSources} className={sourcesChrome} />
                    ) : useBeuiSourcesDrawer ? (
                      <BeuiCitations
                        citations={turnSources.map((s, idx) => ({
                          id: s.id || `${grp.key}-src-${idx}`,
                          title: s.title || s.domain || s.url,
                          url: s.url,
                          domain: s.domain,
                        }))}
                        className={sourcesChrome}
                      />
                    ) : (
                      <Sources sources={turnSources} className={sourcesChrome} />
                    )}
                  </div>
                ) : null}
                {activityBadgesPos === 'above_footer' ? (
                  <ZenkoActivityBadgesBar items={activityBadges} chatSlot={chatSlot} />
                ) : null}
              </MessageContent>
              {showMessageActions && answerText.trim() ? (
                <>
                  <AssistantMessageFooter
                    style={chatSlot.message_actions_style || 'aui_message_actions'}
                    citationsStyle={chatSlot.citations_style || 'aicss_inline_citations'}
                    chromeClass={actionsChrome}
                    text={answerText}
                    citations={[]}
                    extraActions={extraFooterActions}
                    tokenMeta={tokenMetaNode}
                    onRegenerate={handleRegenerateTurn}
                  />
                  {rawFeedbackMode === 'uistacks_feedback_form' ? feedbackControlNode : null}
                </>
              ) : extraFooterActions || tokenMetaNode ? (
                <div className="mt-1.5 flex flex-wrap items-center gap-2.5">
                  {extraFooterActions}
                  {tokenMetaNode}
                </div>
              ) : null}
              {activityBadgesPos === 'below_footer' && activityBadges.length > 0 ? (
                <ZenkoActivityBadgesBar
                  items={activityBadges}
                  chatSlot={chatSlot}
                  className="mt-1.5"
                />
              ) : null}
            </Message>
          )
        })}

        {/* Session Todos now live in the sticky composer-attached ComposerTodoDrawer */}

        {/* Active Session Subagents */}
        {showSubagents && subagents.length > 0 ? (
          <div
            data-slot="session-subagents-strip"
            data-subagent-variant={subagentVariant}
            className="flex flex-col gap-2"
          >
            {subagents.slice(0, 4).map((sa) => (
              <Subagent
                key={sa.id}
                name={sa.role || 'Subagent'}
                status={
                  sa.status === 'running'
                    ? 'running'
                    : sa.status === 'failed' || sa.status === 'killed'
                      ? 'failed'
                      : 'done'
                }
                task={sa.goal}
                summary={sa.summary || undefined}
                className={cn(subagentVariantCls, subagentChrome)}
              />
            ))}
          </div>
        ) : null}

        {/* Live Active Turn */}
        {hasLiveTurn ? (
          <Message
            from="assistant"
            layout={messageLayout}
            animate={false}
            state={
              liveTurnError
                ? 'error'
                : stoppedRun
                  ? 'stopped'
                  : isRunning
                    ? 'streaming'
                    : 'done'
            }
            latest={true}
          >
            {showAgentAvatar ? (
              <ZenkoChatGutterAvatar
                role="assistant"
                ui={ui}
                status={liveTurnError ? 'error' : isRunning ? 'running' : 'idle'}
              />
            ) : null}
            <MessageContent className={cn(agentSurfaceClass, agentMessageChrome)}>
              {(() => {
                const liveActivityBadges = buildTurnActivityBadges(
                  effectiveLiveTools,
                  trailingInFlightGroup?.skillCruds ?? [],
                  chatSlot,
                )
                const pinInterleavedWorkingHeader =
                  isRunning && chatcnMode === 'interleaved'
                const pinCalmStatusHeader =
                  isRunning && chatcnMode === 'calm_status'
                const pinVerticalThinkingHeader =
                  isRunning && chatcnMode === 'vertical_stream'
                const hasRunningLiveTool =
                  effectiveLiveTools.some((t) => t.status === 'running') ||
                  effectiveLiveTimeline.some(
                    (e) => e.kind === 'tools' && e.tools.some((t) => t.status === 'running'),
                  )
                const hasActiveLiveThought = effectiveLiveTimeline.some(
                  (e) => e.kind === 'thinking' && e.active,
                )
                const verticalThinkingActive =
                  isRunning &&
                  !hasRunningLiveTool &&
                  (hasActiveLiveThought || liveText.trim().length === 0)
                const hasPinnedStatusRow =
                  pinInterleavedWorkingHeader || pinCalmStatusHeader || pinVerticalThinkingHeader
                return (
                  <>
                    <div
                      data-slot="live-agent-header"
                      data-sticky={isRunning ? 'true' : 'false'}
                      data-pinned-working={pinInterleavedWorkingHeader ? 'true' : undefined}
                      data-pinned-calm-status={pinCalmStatusHeader ? 'true' : undefined}
                      data-pinned-vertical-thinking={pinVerticalThinkingHeader ? 'true' : undefined}
                      className={cn(
                        'flex flex-col gap-1.5',
                        isRunning &&
                          'sticky top-0 z-20 -mx-3 -mt-1 bg-[var(--bg)] px-3 pb-2 pt-1',
                      )}
                    >
                      <div className="flex flex-wrap items-center gap-2">
                        <ZenkoAssistantHeader
                          model={activeModel}
                          timestamp={turnStartedAt ? new Date(turnStartedAt).toISOString() : undefined}
                          chatSlot={chatSlot}
                          className="mb-0"
                        />
                        {showOrchestratorStrip && liveOrchestrator ? (
                          <LiveOrchestratorPill
                            status={liveOrchestrator}
                            live={isRunning}
                            chatSlot={chatSlot}
                          />
                        ) : null}
                        {activityBadgesPos === 'in_header' && liveActivityBadges.length > 0 ? (
                          <ZenkoActivityBadgesBar
                            items={liveActivityBadges}
                            chatSlot={chatSlot}
                            compact={true}
                            className="mt-0"
                          />
                        ) : null}
                      </div>
                      {activityBadgesPos === 'under_header' && liveActivityBadges.length > 0 ? (
                        <ZenkoActivityBadgesBar
                          items={liveActivityBadges}
                          chatSlot={chatSlot}
                          className="mt-0"
                        />
                      ) : null}
                      {pinInterleavedWorkingHeader ? (
                        <LiveInterleavedHeaderRow
                          entries={effectiveLiveTimeline}
                          aggregatedTools={effectiveLiveTools}
                          finalText={liveText}
                          isRunning={isRunning}
                          startedAt={turnStartedAt ?? undefined}
                          chatSlot={chatSlot}
                          open={liveInterleavedOpen}
                          onToggle={() => {
                            liveInterleavedUserToggledRef.current = true
                            setLiveInterleavedOpen((o) => !o)
                          }}
                        />
                      ) : null}
                      {pinCalmStatusHeader ? (
                        <LiveCalmStatusHeaderRow
                          entries={effectiveLiveTimeline}
                          aggregatedTools={effectiveLiveTools}
                          finalText={liveText}
                          isRunning={isRunning}
                          startedAt={turnStartedAt ?? undefined}
                          chatSlot={chatSlot}
                        />
                      ) : null}
                      {pinVerticalThinkingHeader ? (
                        <LiveVerticalThinkingHeaderRow
                          entries={effectiveLiveTimeline}
                          hasThoughts={effectiveLiveThinking.trim().length > 0}
                          thinkingActive={verticalThinkingActive}
                          aggregatedTools={effectiveLiveTools}
                          finalText={liveText}
                          isRunning={isRunning}
                          startedAt={turnStartedAt ?? undefined}
                          chatSlot={chatSlot}
                          open={liveVerticalThoughtsOpen}
                          onToggle={() => {
                            liveVerticalUserToggledRef.current = true
                            setLiveVerticalThoughtsOpen((o) => !o)
                          }}
                        />
                      ) : null}
                      {isRunning && hasPinnedStatusRow ? (
                        <div
                          aria-hidden="true"
                          data-slot="live-interleaved-header-shadow"
                          className="pointer-events-none absolute inset-x-0 top-full h-6"
                          style={{
                            background:
                              'linear-gradient(to bottom, var(--bg) 0%, color-mix(in srgb, var(--bg) 55%, transparent) 45%, transparent 100%)',
                          }}
                        />
                      ) : null}
                    </div>
                    <div className={hasPinnedStatusRow ? 'mt-1' : 'mt-1.5'}>
                      <AgentResponseFlow
                        mode={chatcnMode}
                        timeline={effectiveLiveTimeline}
                        aggregatedThinking={effectiveLiveThinking}
                        aggregatedTools={effectiveLiveTools}
                        finalText={liveText}
                        isLive={true}
                        isRunning={isRunning}
                        startedAt={turnStartedAt ?? undefined}
                        chatSlot={chatSlot}
                        pendingApprovals={pendingApprovals}
                        onResolveApproval={onResolveApproval}
                        onRetryTool={onRetryTool}
                        externalInterleavedHeader={pinInterleavedWorkingHeader}
                        interleavedOpen={liveInterleavedOpen}
                        externalCalmHeader={pinCalmStatusHeader}
                        externalVerticalHeader={pinVerticalThinkingHeader}
                        verticalThoughtsOpen={liveVerticalThoughtsOpen}
                      />
                    </div>
                  </>
                )
              })()}

              {showBrainstorms && trailingInFlightGroup && trailingInFlightGroup.brainstorms.length > 0 ? (
                <div className="mt-3 flex flex-col gap-2">
                  {trailingInFlightGroup.brainstorms.map((spec) => (
                    <BrainstormSpecCard key={spec.id} spec={spec} />
                  ))}
                </div>
              ) : null}

              <TurnChangedFilesManifest tools={effectiveLiveTools} chatSlot={chatSlot} />

              {activityBadgesPos === 'above_footer' || activityBadgesPos === 'below_footer' ? (
                <ZenkoActivityBadgesBar
                  items={buildTurnActivityBadges(
                    effectiveLiveTools,
                    trailingInFlightGroup?.skillCruds ?? [],
                    chatSlot,
                  )}
                  chatSlot={chatSlot}
                />
              ) : null}

              {pendingClarifications.length > 0 && onResolveClarification ? (
                <div className={cn('mt-3 flex flex-col gap-2', resolveComponentChrome(chatSlot, 'chatcn_questionnaire'))}>
                  {pendingClarifications.map((cl) => {
                    const qVar = chatSlot.chatcn_questionnaire_variant || 'minimal_hairline'
                    const QUESTION_STYLE_MAP: Readonly<
                      Record<string, ComponentSlots['chat_page']['question_style']>
                    > = {
                      minimal_hairline: 'minimal_hairline',
                      minimal_rail: 'minimal_rail',
                      minimal_sheet: 'minimal_sheet',
                      minimal_pills: 'minimal_pills',
                      minimal_terminal: 'minimal_terminal',
                      compact: 'minimal_hairline',
                      beui_approval_card: 'beui_approval_card',
                      uistacks_clarifying_question: 'uistacks_clarifying_question',
                      beui_pro_questionnaire: 'beui_pro_questionnaire',
                      kobra_question_card: 'kobra_question_card',
                      aui_question_flow: 'aui_question_flow',
                      aui_option_list: 'aui_question_flow',
                      card: 'chatcn_questionnaire',
                      shadcn_questionnaire: 'chatcn_questionnaire',
                    }
                    const mappedStyle = QUESTION_STYLE_MAP[qVar] || 'minimal_hairline'
                    return (
                      <AskUserCard
                        key={cl.id}
                        item={cl}
                        questionStyle={mappedStyle}
                        onResolve={onResolveClarification}
                      />
                    )
                  })}
                </div>
              ) : null}

              {liveTurnError ? (
                <div className="mt-3">
                  {showSafetyNotices && classifyTurnErrorKind(liveTurnError) === 'safety' ? (
                    safetyNoticeVariant === 'beui_alert' ? (
                      <BeuiNoticeCard
                        tone="warning"
                        title={liveTurnError.title}
                        description={liveTurnError.detail}
                        className={safetyNoticeChrome}
                      />
                    ) : (
                      <SafetyNotice kind="refusal" title={liveTurnError.title} className={safetyNoticeChrome}>
                        {liveTurnError.detail}
                      </SafetyNotice>
                    )
                  ) : (
                    <TurnErrorRenderer
                      title={liveTurnError.title}
                      detail={liveTurnError.detail}
                      retrying={liveTurnError.retrying}
                      isRateLimit={classifyTurnErrorKind(liveTurnError) === 'rate_limit'}
                      activeModel={activeModel}
                      onRetry={onRetryTurn}
                      onSwitchModel={onOpenSetup}
                      chatSlot={chatSlot}
                    />
                  )}
                </div>
              ) : null}

              {stoppedRun && !isRunning ? (
                <StoppedRunRenderer
                  words={stoppedRun.words}
                  reason={stoppedRun.reason}
                  onContinue={onContinueStopped}
                  onDiscard={onDiscardStopped}
                  chatSlot={chatSlot}
                />
              ) : null}
            </MessageContent>
          </Message>
        ) : null}
    </>
  )

  const turnGapClass = TURN_SPACING_GAP[chatSlot.turn_spacing || 'balanced'] || 'gap-6'
  const hasDockedTodoDrawer =
    chatSlot.chatcn_show_todo_list !== false && hasActiveTodoDrawerTasks(sessionTasks)
  const composerClearanceClass = hasDockedTodoDrawer ? 'pb-72' : 'pb-48'

  return (
    <Conversation
      data-chat-bg={chatBgKey}
      className="zenko-chat-bg relative z-10 min-h-0 flex-1"
    >
      <ConversationContent
        useHeroScrollShadow={useHeroScrollShadow}
        disableTopFade={isRunning}
        scrollbarSide={chatSlot.chat_scrollbar_side === 'left' ? 'left' : 'right'}
        scrollbarStyle={chatSlot.chat_scrollbar_style || 'accent_thin'}
        viewportClassName={cn(
          'zenko-chat-scroll px-5 sm:px-14 md:px-16',
          composerClearanceClass,
          scrollbarChrome,
        )}
        className={cn('pt-6', columnWidthClass, turnGapClass)}
        style={columnMaxWidthStyle}
      >
        {transcriptBody}
      </ConversationContent>

      {showScrollToBottom ? (
        <ScrollToBottom
          buttonStyle={scrollToBottomStyle}
          iconKey={scrollToBottomIcon}
          position={scrollToBottomPosition}
          className={cn(hasDockedTodoDrawer ? 'bottom-56 z-30' : 'bottom-36 z-30', scrollerChrome)}
        />
      ) : null}
      {showAgentNotifications ? (
        <AgentNotifications
          position="bottom-right"
          expand={agentNotifVariant === 'beui_animated_toast_stack'}
          className={cn(
            agentNotifVariant === 'beui_animated_toast_stack' && 'gap-2.5',
            agentNotifChrome,
          )}
        />
      ) : null}
    </Conversation>
  )
}

export { CheckCircle2 as _ChatStreamHealthIcon }
