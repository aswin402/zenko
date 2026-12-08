import { memo, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  CheckCircle2,
  Compass,
  FileText,
  FolderSearch,
  Pencil,
  Search,
  Sparkles,
  Terminal,
  Wrench,
} from 'lucide-react'
import { formatTokenCount } from '@/lib/api'
import { extractCitationsFromTurn } from '@/lib/citations'
import { formatTurnTimestamp, resolveComponentChrome } from '@/lib/chrome'
import { extractMemoryAndSkillChips, formatDayBucket } from '@/lib/elements'
import type {
  ApprovalRecord,
  AskUserResolution,
  BrainstormSpec,
  ClarificationDecisionNote,
  ClarificationRecord,
  ComponentSlots,
  ExecutionPlan,
  OrchestratorStatus,
  RewindMode,
  SessionEvent,
  SessionTask,
  SkillCrudOperation,
  UiCustomization,
  WorkspaceCheckpoint,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  AssistantMessageFooter,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import { ReasoningText as BeuiReasoningText } from '@/components/beui-kit/components/agents/loading-states/reasoning-text'
import { ThinkingShimmer as BeuiThinkingShimmer } from '@/components/beui-kit/components/agents/loading-states/thinking-shimmer'
import { AgentProgress as BeuiAgentProgress } from '@/components/beui-kit/components/agents/loading-states/agent-progress'
import { ApprovalCard as BeuiApprovalCard } from '@/components/beui-kit/components/agents/approval-card'
import { ToolApproval as BeuiToolApproval, ToolApprovalCode as BeuiToolApprovalCode } from '@/components/beui-kit/components/agents/tool-approval'
import { Citations as BeuiCitations } from '@/components/beui-kit/components/agents/citations'
import { Message as BeuiMessage, MessageContent as BeuiMessageContent } from '@/components/beui-kit/components/agents/message'
import { MessageBubble as BeuiMessageBubble, MessageBubbleContent as BeuiMessageBubbleContent } from '@/components/beui-kit/components/agents/message-bubble'
import { MessageScroller as BeuiMessageScroller } from '@/components/beui-kit/components/agents/message-scroller'
import { StreamingResponse as BeuiStreamingResponse } from '@/components/beui-kit/components/agents/streaming-response'
import { TodoList as BeuiTodoList } from '@/components/beui-kit/components/agents/todo-list'
import { Loader as BeuiLoader, type LoaderVariant as BeuiLoaderVariant } from '@/components/beui-kit/components/motion/loader'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import { CheckpointMenuButton } from '@/components/chat/Phase6Bar'
import { SkillCrudMenuButton } from '@/components/chat/SkillCrudMenuButton'
import { AskUserCard, AskUserReceipt } from '@/components/chat/AskUserCard'
import {
  Conversation,
  ConversationContent,
} from '@/components/ui/chatcn/conversation'
import { ScrollToBottom } from '@/components/ui/chatcn/scroll-to-bottom'
import {
  Message,
  MessageAvatar,
  MessageContent,
  MessageMeta,
  MessageStatus,
  type MessageLayout,
} from '@/components/ui/chatcn/message'
import {
  MessageAction,
  MessageActionCopy,
  MessageActions,
} from '@/components/ui/chatcn/message-actions'
import { MessageEdit } from '@/components/ui/chatcn/message-edit'
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { MessageError } from '@/components/ui/chatcn/message-error'
import { EmptyState } from '@/components/ui/chatcn/empty-state'
import { Suggestion, Suggestions } from '@/components/ui/chatcn/suggestions'
import { ConversationDivider } from '@/components/ui/chatcn/conversation-divider'
import { ContextCompactionDivider } from '@/components/ui/chatcn/context-meter'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { Reasoning, type ReasoningVariant } from '@/components/ui/chatcn/reasoning'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { MemoryChip } from '@/components/ui/chatcn/memory-chip'
import { MessageFeedback } from '@/components/ui/chatcn/message-feedback'
import { ReadAloud } from '@/components/ui/chatcn/read-aloud'
import { CostDisplay } from '@/components/ui/chatcn/cost-display'
import { Sources } from '@/components/ui/chatcn/sources'
import { SystemNotice } from '@/components/ui/chatcn/system-notice'
import { RateLimitBanner } from '@/components/ui/chatcn/rate-limit-banner'
import { SafetyNotice } from '@/components/ui/chatcn/safety-notice'
import { AgentNotifications } from '@/components/ui/chatcn/agent-notification'
import { Trace, TraceItem } from '@/components/ui/chatcn/trace'
import { TraceGroup } from '@/components/ui/chatcn/trace-group'
import { Plan } from '@/components/ui/chatcn/plan'
import { TodoList } from '@/components/ui/chatcn/todo-list'
import {
  ChatCnToolRenderer,
  buildChatCnChromeAttrs,
  extractSourcesFromTurn,
} from '@/components/chat/ChatCnToolRenderer'
import { formatChatcnDuration, useChatcnElapsed } from '@/hooks/use-chatcn-elapsed'

export const CHAT_WIDTH_CLASS: Record<ComponentSlots['chat_page']['content_width'], string> = {
  narrow: 'max-w-[680px]',
  balanced: 'max-w-[780px]',
  wide: 'max-w-[960px]',
  full: 'max-w-none',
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

const TOOL_TITLE_TABLE: Readonly<Record<string, string>> = {
  read_file: 'Read file',
  file_read: 'Read file',
  write_file: 'Write file',
  edit_file: 'Edit file',
  patch_file: 'Edit file',
  search_files: 'Search code',
  grep_search: 'Search code',
  ripgrep: 'Search code',
  code_search: 'Search code',
  glob: 'Find files',
  list_dir: 'List directory',
  shell_exec: 'Run command',
  shell: 'Run command',
  run_command: 'Run command',
  web_search: 'Search web',
  zsearch: 'Search web',
  web_fetch: 'Fetch page',
  zbrowser: 'Browse web',
  memory_manage: 'Memory',
  skill_manage: 'Skill',
  knowledge_graph: 'Knowledge graph',
  arch_map: 'Architecture map',
  context_fs: 'Context FS',
}

function humanToolTitle(name: string): string {
  const key = name.trim().toLowerCase()
  const mapped = TOOL_TITLE_TABLE[key]
  if (mapped) return mapped
  const words = name.replace(/^tool[-_]/i, '').replace(/[_-]+/g, ' ').trim()
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : 'Tool'
}

function tryParseJson(raw?: string): unknown {
  if (!raw) return undefined
  const t = raw.trim()
  if (!t.startsWith('{') && !t.startsWith('[')) return t
  try {
    return JSON.parse(t)
  } catch {
    return t
  }
}

function extractToolDetail(name: string, argsPreview?: string, rawArgs?: unknown): string | undefined {
  const obj =
    rawArgs && typeof rawArgs === 'object'
      ? (rawArgs as Record<string, unknown>)
      : (() => {
          const parsed = tryParseJson(argsPreview)
          return parsed && typeof parsed === 'object' && !Array.isArray(parsed)
            ? (parsed as Record<string, unknown>)
            : null
        })()
  if (obj) {
    for (const k of ARG_PREVIEW_PRIORITY_KEYS) {
      const v = obj[k]
      if (typeof v === 'string' && v.trim()) {
        const clean = v.trim().replace(/\s+/g, ' ')
        return clean.length > 72 ? `${clean.slice(0, 72)}…` : clean
      }
    }
  }
  if (argsPreview && !argsPreview.trim().startsWith('{')) {
    const clean = argsPreview.trim().replace(/\s+/g, ' ')
    return clean.length > 72 ? `${clean.slice(0, 72)}…` : clean
  }
  return name.includes(':') ? name.split(':').slice(1).join(':') : undefined
}

const SYSTEM_NOTE_ATTACHERS: Readonly<
  Record<string, (grp: AssistantGroup, ev: SessionEvent) => void>
> = {
  plan: (grp, ev) => {
    if (ev.content_json?.plan) grp.plan = ev.content_json.plan as ExecutionPlan
  },
  brainstorm: (grp, ev) => {
    if (ev.content_json?.brainstorm) {
      grp.brainstorms.push(ev.content_json.brainstorm as BrainstormSpec)
    }
  },
  clarification_decision: (grp, ev) => {
    if (ev.content_json?.decision) {
      grp.decisions.push(ev.content_json.decision as ClarificationDecisionNote)
    }
  },
  skill_crud: (grp, ev) => {
    if (ev.content_json?.skill_crud) {
      grp.skillCruds.push(ev.content_json.skill_crud as SkillCrudOperation)
    }
  },
}

function groupEvents(events: SessionEvent[]): RenderBlock[] {
  const blocks: RenderBlock[] = []
  let current: AssistantGroup | null = null
  let pendingFinal: { id: string; text: string } | null = null
  const toolArgsById = new Map<string, string>()
  const toolRawArgsById = new Map<string, unknown>()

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

  const flush = () => {
    if (current) {
      if (pendingFinal) {
        current.finalText = pendingFinal.text
        pendingFinal = null
      }
      blocks.push({ kind: 'assistant', group: current })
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
        tokens: 0,
        cache_read: 0,
        cost_usd: 0,
      }
    }
    return current
  }

  for (const ev of events) {
    if (ev.role === 'system') {
      if (ev.kind === 'compaction_checkpoint') {
        flush()
        blocks.push({
          kind: 'compaction_checkpoint',
          id: ev.id,
          compacted_events_count: Number(ev.content_json?.compacted_events_count || 0),
          estimated_tokens_before: Number(ev.content_json?.estimated_tokens_before || 0),
          estimated_tokens_after: Number(ev.content_json?.estimated_tokens_after || 0),
          model: String(ev.content_json?.model || 'compactor'),
          summary: String(ev.content_json?.summary || ''),
        })
        continue
      }
      const attacher = SYSTEM_NOTE_ATTACHERS[String(ev.content_json?.note_kind || '')]
      if (attacher) attacher(ensureCurrent(ev), ev)
      continue
    }
    if (ev.role === 'user') {
      flush()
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
          toolArgsById.set(tc.id, compactArgsPreview(tc.arguments))
          toolRawArgsById.set(tc.id, tc.arguments)
        }
      }
      const grp = ensureCurrent(ev, model)
      promotePendingToNote(grp)

      if (model) grp.model = model
      if (thinking) grp.thinking = grp.thinking ? `${grp.thinking}\n\n${thinking}` : thinking
      if (text) grp.text = grp.text ? `${grp.text}\n\n${text}` : text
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
      grp.tools.push(toolRecord)
      const normalizedTool: NormalizedToolStep = {
        id: callId || `${grp.key}-tool-${toolIdx}`,
        name: toolRecord.name,
        args_preview: toolRecord.args_preview,
        status: toolRecord.is_error ? 'error' : 'ok',
        duration_ms: toolRecord.duration_ms,
        diff: toolRecord.diff,
        content: toolRecord.content,
      }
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
      grp.timestamp = ev.created_at
    }
  }
  flush()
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

/* ============================================================================
 * Calm Status Line (Mode 2 — matches ChatCN `Writing 3s` screenshot)
 * ========================================================================== */

type CalmPhase = 'thinking' | 'searching' | 'working' | 'writing'

const CALM_PHASE_META: Record<CalmPhase, { label: string; icon: typeof Pencil }> = {
  thinking: { label: 'Thinking', icon: Sparkles },
  searching: { label: 'Searching', icon: Search },
  working: { label: 'Working', icon: Wrench },
  writing: { label: 'Writing', icon: Pencil },
}

function deriveCalmPhase(opts: {
  isRunning: boolean
  liveText: string
  liveThinking: string
  activeToolName?: string
}): CalmPhase {
  if (opts.liveText.trim().length > 0) return 'writing'
  if (opts.activeToolName) {
    const n = opts.activeToolName.toLowerCase()
    if (n.includes('search') || n.includes('fetch') || n.includes('browse') || n.includes('grep')) {
      return 'searching'
    }
    return 'working'
  }
  return 'thinking'
}

const CalmStatusRow = memo(function CalmStatusRow({
  isRunning,
  phase,
  startedAt,
  durationMs,
  variant = 'plain',
  chromeClass,
}: {
  isRunning: boolean
  phase: CalmPhase
  startedAt?: number
  durationMs?: number
  variant?: 'plain' | 'badge' | 'beui_progress'
  chromeClass?: string
}) {
  const { ms } = useChatcnElapsed({ running: isRunning, startedAt, durationMs })
  const meta = CALM_PHASE_META[phase]
  const Icon = meta.icon
  const secondsLabel =
    ms !== undefined && ms >= 1000 ? formatChatcnDuration(ms, { precise: false }).replace(/\u00a0/g, '') : undefined

  if (variant === 'beui_progress') {
    if (!isRunning) return null
    return (
      <BeuiAgentProgress
        label={meta.label}
        elapsedSeconds={ms !== undefined ? Math.floor(ms / 1000) : 0}
        className={chromeClass}
      />
    )
  }

  if (variant === 'badge') {
    return (
      <RunStatus
        status={isRunning ? 'running' : 'done'}
        label={isRunning ? meta.label : 'Done'}
        startedAt={startedAt}
        durationMs={durationMs}
        variant="badge"
        className={chromeClass}
      />
    )
  }

  if (!isRunning) return null

  return (
    <div
      role="status"
      data-slot="chatcn-calm-status"
      className={cn('chatcn-text-14 flex h-6 items-center gap-2 select-none', chromeClass)}
    >
      <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
      <ShimmerText active={isRunning}>{meta.label}</ShimmerText>
      {secondsLabel ? (
        <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">{secondsLabel}</span>
      ) : null}
    </div>
  )
})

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
 * 3-Mode ChatCN Agent Flow Component (reused live + in Appearance Studio)
 * ========================================================================== */

export interface ChatCnAgentFlowProps {
  mode: 'interleaved' | 'calm_status' | 'vertical_stream'
  timeline: readonly ExecutionTimelineEntry[]
  aggregatedThinking: string
  aggregatedTools: readonly NormalizedToolStep[]
  finalText: string
  isLive: boolean
  isRunning: boolean
  startedAt?: number
  thoughtDurationMs?: number
  chatSlot: ComponentSlots['chat_page']
  pendingApprovals?: readonly ApprovalRecord[]
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}

export const ChatCnAgentFlow = memo(function ChatCnAgentFlow({
  mode,
  timeline,
  aggregatedThinking,
  aggregatedTools,
  finalText,
  isLive,
  isRunning,
  startedAt,
  thoughtDurationMs,
  chatSlot,
  pendingApprovals = [],
  onResolveApproval,
  onRetryTool,
}: ChatCnAgentFlowProps) {
  const rawReasoningVariant = chatSlot.chatcn_reasoning_variant || 'minimal'
  const reasoningVariant: ReasoningVariant =
    rawReasoningVariant === 'inline' || rawReasoningVariant === 'card'
      ? rawReasoningVariant
      : 'minimal'
  const isBeuiReasoning = rawReasoningVariant === 'beui_reasoning'
  const rawToolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const toolVariant = rawToolVariant as 'inline' | 'card' | 'beui_activity' | 'beui_tool_result'
  const rawThinkingVariant = chatSlot.chatcn_thinking_variant || 'label'
  const thinkingVariant: ThinkingIndicatorVariant =
    rawThinkingVariant === 'timer' || rawThinkingVariant === 'motif'
      ? rawThinkingVariant
      : 'label'
  const runStatusVariant = (chatSlot.chatcn_run_status_variant || 'plain') as
    | 'plain'
    | 'badge'
    | 'beui_progress'
  const markdownDensity = (chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'
  const cadence = chatSlot.chatcn_streaming_cadence !== false
  const caret = chatSlot.chatcn_streaming_caret !== false
  const specializedTools = chatSlot.chatcn_specialized_tools !== false
  const traceGrouping = Boolean(chatSlot.chatcn_trace_grouping)
  const traceDensity = (chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'
  const showCommitCards = chatSlot.chatcn_show_commit_cards !== false
  const showSubagents = chatSlot.chatcn_show_subagents !== false
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as BeuiLoaderVariant
  const approvalStyle = chatSlot.approval_style || 'chatcn_approval'
  const streamingStyle = chatSlot.streaming_style || 'chatcn_streaming_text'

  const reasoningChrome = resolveComponentChrome(chatSlot, 'reasoning', { padIfStyled: 'px-3 py-2' })
  const thinkingChrome = resolveComponentChrome(chatSlot, 'thinking_indicator', { padIfStyled: 'px-2.5 py-1' })
  const runStatusChrome = resolveComponentChrome(chatSlot, 'run_status', { padIfStyled: 'px-2.5 py-1' })
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call')
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const approvalChrome = resolveComponentChrome(chatSlot, 'approval')
  const codeBlockChrome = resolveComponentChrome(chatSlot, 'code_block')
  const streamingChrome = resolveComponentChrome(chatSlot, 'streaming', { padIfStyled: 'px-3 py-2' })

  const codeBlockOpts = useMemo(
    () => ({
      showLineNumbers: Boolean(chatSlot.chatcn_code_line_numbers),
      defaultWrap: Boolean(chatSlot.chatcn_code_wrap),
      style: chatSlot.code_block_style,
      chromeClass: codeBlockChrome,
    }),
    [chatSlot.chatcn_code_line_numbers, chatSlot.chatcn_code_wrap, chatSlot.code_block_style, codeBlockChrome],
  )
  const richBlockOpts = useMemo(
    () => ({
      enableMath: chatSlot.chatcn_enable_math !== false,
      enableMermaid: chatSlot.chatcn_enable_mermaid !== false,
      enableJsonViewer: chatSlot.chatcn_enable_json_viewer !== false,
      enableAnsi: chatSlot.chatcn_enable_ansi !== false,
    }),
    [
      chatSlot.chatcn_enable_math,
      chatSlot.chatcn_enable_mermaid,
      chatSlot.chatcn_enable_json_viewer,
      chatSlot.chatcn_enable_ansi,
    ],
  )

  const runningTool = aggregatedTools.find((t) => t.status === 'running')
  const calmPhase = deriveCalmPhase({
    isRunning,
    liveText: finalText,
    liveThinking: aggregatedThinking,
    activeToolName: runningTool?.name,
  })

  const matchedApprovalIds = new Set<string>()
  const findApprovalForTool = (tool: NormalizedToolStep): ApprovalRecord | undefined => {
    const match = pendingApprovals.find(
      (a) => !matchedApprovalIds.has(a.id) && a.tool_name === tool.name,
    )
    if (match) matchedApprovalIds.add(match.id)
    return match
  }

  const renderThinkingIndicatorNode = (label: string) => {
    if (rawThinkingVariant === 'beui_shimmer') {
      return (
        <div className={cn('inline-flex items-center', thinkingChrome)}>
          <BeuiThinkingShimmer>{label}</BeuiThinkingShimmer>
        </div>
      )
    }
    if (rawThinkingVariant === 'beui_loader') {
      return (
        <div className={cn('inline-flex items-center gap-2 text-xs text-[var(--muted)]', thinkingChrome)}>
          <BeuiLoader variant={loaderVariant} size={16} />
          <BeuiThinkingShimmer>{label}</BeuiThinkingShimmer>
        </div>
      )
    }
    return (
      <ThinkingIndicator
        active={true}
        variant={thinkingVariant}
        label={label}
        startedAt={startedAt}
        delay={0}
        className={thinkingChrome}
      />
    )
  }

  const renderReasoningBlock = (opts: {
    key?: string
    text: string
    streaming: boolean
    durationMs?: number
    variant: ReasoningVariant
    defaultOpen: boolean
  }) => {
    if (isBeuiReasoning) {
      if (opts.streaming) {
        return (
          <div key={opts.key} className={cn('flex flex-col gap-1.5', reasoningChrome)}>
            <BeuiReasoningText
              phrases={['Analyzing context…', 'Tracing dependencies…', 'Synthesizing plan…']}
            />
            {opts.text.trim() ? (
              <p className="text-xs leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
                {opts.text}
              </p>
            ) : null}
          </div>
        )
      }
      return (
        <Reasoning
          key={opts.key}
          text={opts.text}
          state="done"
          durationMs={opts.durationMs}
          variant="inline"
          defaultOpen={opts.defaultOpen}
          className={reasoningChrome}
        />
      )
    }
    return (
      <Reasoning
        key={opts.key}
        text={opts.text}
        state={opts.streaming ? 'streaming' : 'done'}
        startedAt={opts.streaming ? startedAt : undefined}
        durationMs={opts.durationMs}
        variant={opts.variant}
        defaultOpen={opts.defaultOpen}
        className={reasoningChrome}
      />
    )
  }

  const renderUnmatchedApprovals = () => {
    const remaining = pendingApprovals.filter((a) => !matchedApprovalIds.has(a.id))
    if (remaining.length === 0) return null
    return (
      <div className="flex flex-col gap-2">
        {remaining.map((app) => {
          if (approvalStyle === 'beui_approval_card') {
            return (
              <BeuiApprovalCard
                key={app.id}
                title={`Approve ${humanToolTitle(app.tool_name)}?`}
                description={extractToolDetail(app.tool_name, app.args_preview) || `Permission required for ${app.tool_name}.`}
                status="pending"
                onApprove={onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined}
                onReject={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
          if (approvalStyle === 'beui_tool_approval') {
            return (
              <BeuiToolApproval
                key={app.id}
                tool={app.tool_name}
                title={`Allow ${humanToolTitle(app.tool_name)}?`}
                description={extractToolDetail(app.tool_name, app.args_preview) || `Permission required for ${app.tool_name}.`}
                status="pending"
                parameters={
                  app.args_preview
                    ? [
                        {
                          id: 'args',
                          label: 'Arguments',
                          value: <BeuiToolApprovalCode code={app.args_preview} language="json" />,
                        },
                      ]
                    : undefined
                }
                onApprove={onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined}
                onAlwaysAllow={onResolveApproval ? () => onResolveApproval(app.id, 'always_allow') : undefined}
                onDeny={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
          return (
            <ToolCall
              key={app.id}
              name={app.tool_name}
              title={humanToolTitle(app.tool_name)}
              detail={extractToolDetail(app.tool_name, app.args_preview)}
              state="approval-requested"
              variant={toolVariant === 'card' ? 'card' : 'inline'}
              input={tryParseJson(app.args_preview)}
              approval={{ id: app.id, reason: `Permission required for ${app.tool_name}.` }}
              className={approvalChrome}
              onApprove={
                onResolveApproval
                  ? (id, scope) =>
                      onResolveApproval(id, scope === 'always' ? 'always_allow' : 'approve')
                  : undefined
              }
              onDeny={onResolveApproval ? (id) => onResolveApproval(id, 'deny') : undefined}
            />
          )
        })}
      </div>
    )
  }

  const renderMarkdown = (text: string, streaming: boolean) => {
    if (text.trim().length === 0) return null
    const md = (
      <Markdown
        streaming={streaming}
        cadence={streaming && cadence}
        caret={caret}
        density={markdownDensity}
        codeBlock={codeBlockOpts}
        richBlocks={richBlockOpts}
      >
        {text}
      </Markdown>
    )
    if (streamingStyle === 'beui_streaming') {
      return (
        <BeuiStreamingResponse
          status={streaming ? 'streaming' : 'complete'}
          copyText={text}
          className={streamingChrome}
        >
          {md}
        </BeuiStreamingResponse>
      )
    }
    return streamingChrome ? <div className={streamingChrome}>{md}</div> : md
  }

  const renderToolList = (tools: readonly NormalizedToolStep[], keyPrefix: string) => {
    if (toolVariant === 'beui_activity' && tools.length > 0 && pendingApprovals.length === 0) {
      const anyRunning = tools.some((t) => t.status === 'running')
      const totalSec = Math.max(
        1,
        Math.round(tools.reduce((acc, t) => acc + (t.duration_ms ?? 0), 0) / 1000),
      )
      return (
        <BeuiAgentActivity
          key={`${keyPrefix}-beui-activity`}
          status={anyRunning ? 'working' : 'complete'}
          duration={totalSec}
          className={toolChrome}
          items={tools.map((t) => {
            const low = t.name.toLowerCase()
            const action = low.includes('read')
              ? 'read'
              : low.includes('edit') || low.includes('write')
                ? 'edit'
                : 'run'
            return {
              id: t.id,
              type: 'tool' as const,
              action,
              target: extractToolDetail(t.name, t.args_preview, t.raw_args) || humanToolTitle(t.name),
            }
          })}
        />
      )
    }

    const renderOne = (tool: NormalizedToolStep) => (
      <ChatCnToolRenderer
        key={tool.id}
        tool={tool}
        variant={toolVariant}
        diffStyle={chatSlot.diff_style}
        chromeClass={toolChrome}
        fileDiffChromeClass={fileDiffChrome}
        specialized={specializedTools}
        showCommitCards={showCommitCards}
        showSubagents={showSubagents}
        approval={findApprovalForTool(tool)}
        onApprove={onResolveApproval}
        onDeny={onResolveApproval ? (id) => onResolveApproval(id, 'deny') : undefined}
        onRetryTool={onRetryTool}
      />
    )

    if (traceGrouping && tools.length >= 2) {
      const anyRunning = tools.some((t) => t.status === 'running')
      const anyError = tools.some((t) => t.status === 'error')
      const groupStatus = anyRunning ? 'running' : anyError ? 'error' : 'done'
      const totalMs = tools.reduce((acc, t) => acc + (t.duration_ms ?? 0), 0)
      return (
        <TraceGroup
          key={`${keyPrefix}-grp`}
          status={groupStatus}
          title={`${tools.length} tool calls`}
          activeTitle={`Running ${tools.length} tool calls`}
          current={runningTool ? humanToolTitle(runningTool.name) : undefined}
          durationMs={totalMs > 0 ? totalMs : undefined}
          defaultOpen={anyRunning || anyError}
        >
          <Trace density={traceDensity}>
            {tools.map((tool) => (
              <TraceItem key={tool.id}>{renderOne(tool)}</TraceItem>
            ))}
          </Trace>
        </TraceGroup>
      )
    }

    return (
      <div key={keyPrefix} className="flex min-w-0 flex-col gap-0.5">
        {tools.map(renderOne)}
      </div>
    )
  }

  // Declarative 3-mode renderer table (zero if/else ladders)
  const MODE_RENDERERS: Record<ChatCnAgentFlowProps['mode'], () => ReactNode> = {
    // 1. Interleaved Trace: Thought > + Specialized Tool rows + Interim Text + single Thinking shimmer
    interleaved: () => {
      const hasActiveThinking = timeline.some((e) => e.kind === 'thinking' && e.active)
      const showTrailingThinking =
        isLive &&
        isRunning &&
        finalText.trim().length === 0 &&
        !hasActiveThinking &&
        !runningTool

      return (
        <div data-slot="chatcn-flow-interleaved" className="flex w-full min-w-0 flex-col gap-2">
          {timeline.map((entry) => {
            if (entry.kind === 'thinking') {
              return renderReasoningBlock({
                key: entry.id,
                text: entry.text,
                streaming: Boolean(entry.active),
                durationMs: entry.durationMs,
                variant: reasoningVariant,
                defaultOpen: false,
              })
            }
            if (entry.kind === 'note') {
              return (
                <div key={entry.id} className="py-1">
                  {renderMarkdown(entry.text, Boolean(entry.active && isLive && isRunning))}
                </div>
              )
            }
            return renderToolList(entry.tools, entry.id)
          })}
          {renderUnmatchedApprovals()}
          {renderMarkdown(finalText, isLive && isRunning)}
          {showTrailingThinking ? renderThinkingIndicatorNode('Thinking') : null}
        </div>
      )
    },

    // 2. Calm Status: Animated `Writing 3s` / `Thinking` line + clean streaming response
    calm_status: () => (
      <div data-slot="chatcn-flow-calm" className="flex w-full min-w-0 flex-col gap-2.5">
        {isLive ? (
          <CalmStatusRow
            isRunning={isRunning}
            phase={calmPhase}
            startedAt={startedAt}
            durationMs={thoughtDurationMs}
            variant={runStatusVariant}
            chromeClass={runStatusChrome}
          />
        ) : null}
        {renderUnmatchedApprovals()}
        {renderMarkdown(finalText, isLive && isRunning)}
      </div>
    ),

    // 3. Vertical Stream: Thinking animation -> Live Thinking stream -> Tool Calls -> Output
    vertical_stream: () => {
      const thinkingActive =
        isLive && isRunning && finalText.trim().length === 0 && !runningTool
      const verticalReasoningVariant: ReasoningVariant =
        reasoningVariant === 'minimal' ? 'inline' : reasoningVariant
      return (
        <div data-slot="chatcn-flow-vertical" className="flex w-full min-w-0 flex-col gap-3">
          {isLive && isRunning
            ? renderThinkingIndicatorNode(
                runningTool
                  ? humanToolTitle(runningTool.name)
                  : finalText.trim().length > 0
                    ? 'Writing'
                    : 'Thinking',
              )
            : null}
          {aggregatedThinking.trim().length > 0
            ? renderReasoningBlock({
                text: aggregatedThinking,
                streaming: thinkingActive,
                durationMs: thoughtDurationMs,
                variant: verticalReasoningVariant,
                defaultOpen: isLive,
              })
            : null}
          {aggregatedTools.length > 0 ? renderToolList(aggregatedTools, 'vertical-tools') : null}
          {renderUnmatchedApprovals()}
          {renderMarkdown(finalText, isLive && isRunning)}
        </div>
      )
    },
  }

  return <>{MODE_RENDERERS[mode]()}</>
})

/* ============================================================================
 * Default Empty-State Starter Suggestions
 * ========================================================================== */

const DEFAULT_STARTERS = [
  {
    label: 'Inspect this workspace',
    prompt: 'Map this repository architecture and highlight the key modules and any issues.',
    icon: <FolderSearch className="size-3.5" />,
  },
  {
    label: 'Check git status & diff',
    prompt: 'Review my current git status and summarize any uncommitted changes.',
    icon: <Terminal className="size-3.5" />,
  },
  {
    label: 'Search project memories',
    prompt: 'Recall what we know about this project from memory and the knowledge graph.',
    icon: <Compass className="size-3.5" />,
  },
  {
    label: 'Draft an implementation plan',
    prompt: 'Help me design a clean, minimal implementation plan before editing code.',
    icon: <FileText className="size-3.5" />,
  },
]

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
  if (hay.includes('429') || hay.includes('rate limit') || hay.includes('quota')) {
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
  skillVersion = 0,
  onSkillNotify,
  pendingApprovals,
  pendingClarifications = [],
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
}: {
  sessionId?: string | null
  events: SessionEvent[]
  siblings: Record<string, string[]>
  checkpoints?: WorkspaceCheckpoint[]
  sessionTasks?: SessionTask[]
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
}) {
  const [editingEventId, setEditingEventId] = useState<string | null>(null)
  const blocks = useMemo(() => groupEvents(events), [events])
  const chatSlot = ui.components.chat_page
  const chromeAttrs = buildChatCnChromeAttrs(chatSlot)
  const chatBgKey = chatSlot.background || 'clean'
  const columnWidthClass = CHAT_WIDTH_CLASS[chatSlot.content_width] || CHAT_WIDTH_CLASS.balanced

  const chatcnMode = (chatSlot.chatcn_mode || 'interleaved') as
    | 'interleaved'
    | 'calm_status'
    | 'vertical_stream'
  const rawMessageLayout = chatSlot.chatcn_message_layout || 'auto'
  const isBeuiMessageLayout = rawMessageLayout === 'beui_message' || rawMessageLayout === 'beui_bubble'
  const messageLayout: MessageLayout =
    rawMessageLayout === 'flat' || rawMessageLayout === 'compact' ? rawMessageLayout : 'auto'
  const showAvatars = Boolean(chatSlot.chatcn_show_avatars)
  const showMeta = Boolean(chatSlot.chatcn_show_meta)
  const showMessageActions = chatSlot.chatcn_show_message_actions !== false
  const showFeedback = Boolean(chatSlot.chatcn_show_feedback)
  const feedbackMode = (chatSlot.chatcn_feedback_mode || 'chips') as 'chips' | 'popover'
  const showReadAloud = Boolean(chatSlot.chatcn_show_read_aloud)
  const showCostDisplay = Boolean(chatSlot.chatcn_show_cost_display)
  const costVariant = (chatSlot.chatcn_cost_variant || 'message') as 'message' | 'run'
  const showSources = chatSlot.chatcn_show_sources !== false
  const showMemoryChips = chatSlot.chatcn_show_memory_chips !== false
  const showScrollToBottom = chatSlot.chatcn_show_scroll_to_bottom !== false
  const showDividers = chatSlot.chatcn_show_dividers !== false
  const showCheckpoints = chatSlot.chatcn_show_checkpoints !== false
  const showSystemNotices = chatSlot.chatcn_show_system_notices !== false
  const showSafetyNotices = chatSlot.chatcn_show_safety_notices !== false
  const showAgentNotifications = chatSlot.chatcn_show_agent_notifications !== false
  const showPlan = chatSlot.chatcn_show_plan !== false
  const showTodoList = chatSlot.chatcn_show_todo_list !== false
  const useBeuiScroller = chatSlot.scroller_style === 'beui_scroller'
  const useBeuiCitations = chatSlot.citations_style === 'beui_kit_citations'
  const useBeuiTodo = chatSlot.task_list_style === 'beui_todo'
  const messageChrome = resolveComponentChrome(chatSlot, 'message')
  const sourcesChrome = resolveComponentChrome(chatSlot, 'sources')
  const todoChrome = resolveComponentChrome(chatSlot, 'todo_list')
  const scrollerChrome = resolveComponentChrome(chatSlot, 'scroller')
  const rateLimitVariant = (chatSlot.chatcn_rate_limit_variant || 'inline') as 'inline' | 'docked'
  const emptyAlign = (chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'
  const suggestionsVariant = (chatSlot.chatcn_suggestions_variant || 'chips') as
    | 'chips'
    | 'rows'
    | 'cards'

  // Reset inline edit state when switching chats
  useEffect(() => {
    setEditingEventId(null)
  }, [sessionId])

  const normalizedLiveTools = useMemo<NormalizedToolStep[]>(
    () =>
      liveTools.map((t) => ({
        id: t.call_id,
        name: t.tool_name,
        args_preview: t.args_preview,
        status: t.status,
        duration_ms: t.duration_ms,
        diff: t.diff,
        content: t.output_preview || '',
      })),
    [liveTools],
  )

  const effectiveLiveTimeline = useMemo<ExecutionTimelineEntry[]>(() => {
    if (liveTimeline.length > 0) return liveTimeline
    const fallback: ExecutionTimelineEntry[] = []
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
  }, [liveTimeline, liveThinking, normalizedLiveTools, isRunning, liveText])

  const hasLiveTurn =
    isRunning ||
    liveThinking.trim().length > 0 ||
    liveText.trim().length > 0 ||
    liveTools.length > 0 ||
    pendingApprovals.length > 0 ||
    pendingClarifications.length > 0 ||
    Boolean(liveTurnError) ||
    Boolean(stoppedRun)

  const isEmpty = blocks.length === 0 && !hasLiveTurn

  if (isEmpty) {
    return (
      <div
        {...chromeAttrs}
        data-chat-bg={chatBgKey}
        className="zenko-chat-bg flex min-h-0 flex-1 flex-col overflow-y-auto chatcn-scroll"
      >
        <EmptyState
          title="What are we building?"
          description={
            setupCompleted
              ? 'Ask Zenko anything — code, debug, research, or orchestrate tasks.'
              : 'Configure an AI provider in Settings to start chatting with Zenko.'
          }
          align={emptyAlign}
          composer={centeredComposer}
        >
          {setupCompleted ? (
            <Suggestions
              variant={suggestionsVariant}
              className={cn(
                centeredComposer ? 'mt-4' : 'mt-8',
                emptyAlign === 'center' && suggestionsVariant === 'chips'
                  ? 'items-center [&>[role=group]]:justify-center'
                  : 'w-full',
              )}
            >
              {DEFAULT_STARTERS.map((s) => (
                <Suggestion
                  key={s.label}
                  icon={s.icon}
                  value={s.prompt}
                  onSelect={onQuickPrompt}
                >
                  {s.label}
                </Suggestion>
              ))}
            </Suggestions>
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
      </div>
    )
  }

  let lastDayKey = ''

  const transcriptBody = (
    <>
        {blocks.map((block, blockIdx) => {
          const isLatestBlock = blockIdx === blocks.length - 1 && !hasLiveTurn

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
                  <SystemNotice>
                    Compacted {block.compacted_events_count} earlier events into session summary.
                  </SystemNotice>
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
            const dayLabel = formatDayBucket(ev.created_at)
            const showDay = Boolean(showDividers && dayLabel && dayLabel !== lastDayKey)
            if (dayLabel) lastDayKey = dayLabel

            const isEditing = editingEventId === ev.id
            const matchingCheckpoint = checkpoints.find((c) => c.event_id === ev.id)

            return (
              <div key={ev.id} className="flex flex-col gap-4">
                {showDay && dayLabel ? (
                  <ConversationDivider>{dayLabel}</ConversationDivider>
                ) : null}
                <Message from="user" layout={messageLayout} latest={isLatestBlock}>
                  {showAvatars ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
                  {isEditing ? (
                    <MessageEdit
                      defaultValue={text}
                      onSave={(next) => {
                        setEditingEventId(null)
                        if (next.trim() && next.trim() !== text.trim()) {
                          onEditBranch(ev.parent_id ?? null, next.trim())
                        }
                      }}
                      onCancel={() => setEditingEventId(null)}
                      className="w-full max-w-[85%]"
                    />
                  ) : isBeuiMessageLayout ? (
                    <BeuiMessage from="user" className="w-full">
                      <BeuiMessageContent>
                        <BeuiMessageBubble
                          variant={rawMessageLayout === 'beui_bubble' ? 'tint' : 'soft'}
                          align="end"
                          className={messageChrome}
                        >
                          <BeuiMessageBubbleContent>{text}</BeuiMessageBubbleContent>
                        </BeuiMessageBubble>
                      </BeuiMessageContent>
                    </BeuiMessage>
                  ) : (
                    <MessageContent className={messageChrome}>{text}</MessageContent>
                  )}
                  {showMeta ? <MessageMeta time={ev.created_at} /> : null}
                  {!isEditing && showMessageActions ? (
                    <MessageActions>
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
            blockIdx > 0 && blocks[blockIdx - 1]?.kind === 'user'
              ? (blocks[blockIdx - 1] as { kind: 'user'; event: SessionEvent }).event
              : null
          const answerText = grp.finalText || grp.text
          const thoughtMs = computeGroupThoughtMs(grp)
          const { memories } = extractMemoryAndSkillChips(
            grp.tools.map((t) => ({ name: t.name, args_preview: t.args_preview })),
          )
          const turnSources = showSources ? extractSourcesFromTurn(grp.tools, answerText) : []
          const citations = showSources ? extractCitationsFromTurn(answerText, grp.tools) : []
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

          // Single unified bottom metadata row (zero duplication between upper MessageMeta & footer)
          const showCostBadges = ui.widgets?.show_cost_badges !== false
          const showTurnTimestamps = ui.widgets?.show_timestamps !== false
          const metaParts: ReactNode[] = []
          if (shortModel && (showMeta || showCostBadges)) {
            metaParts.push(
              <span key="model" className="text-[var(--muted)]/85">
                {shortModel}
              </span>,
            )
          }
          if (showCostBadges && grp.tokens > 0) {
            metaParts.push(
              <ZenkoTooltip key="tokens" label={exactTokenTitle || ''} side="top">
                <span className="tabular-nums">
                  {formatTokenCount(grp.tokens, tokenFormat)} tok
                  {grp.cache_read > 0 ? ` · ${formatTokenCount(grp.cache_read, tokenFormat)} cached` : ''}
                  {grp.cost_usd > 0 ? ` · $${grp.cost_usd.toFixed(4)}` : ''}
                </span>
              </ZenkoTooltip>,
            )
          } else if (showMeta && grp.cost_usd > 0) {
            metaParts.push(
              <span key="cost" className="tabular-nums">
                ${grp.cost_usd.toFixed(4)}
              </span>,
            )
          }
          if (formattedDuration && (showMeta || showCostBadges)) {
            metaParts.push(
              <span key="duration" className="tabular-nums">
                {formattedDuration}
              </span>,
            )
          }
          if (relativeStamp && (showMeta || showTurnTimestamps)) {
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
              <span className="inline-flex flex-wrap items-center gap-x-1.5 gap-y-0.5 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                {metaParts.map((part, idx) => (
                  <span key={idx} className="inline-flex items-center gap-1.5">
                    {idx > 0 ? <span aria-hidden="true" className="opacity-50">·</span> : null}
                    {part}
                  </span>
                ))}
                {showCostDisplay && (grp.cost_usd > 0 || grp.tokens > 0) ? (
                  <CostDisplay
                    cost={grp.cost_usd}
                    variant={costVariant}
                    model={grp.model}
                    breakdown={[
                      ...(grp.cache_read > 0
                        ? [{ key: 'cache', label: 'Cache read', tokens: grp.cache_read, cost: 0 }]
                        : []),
                      ...(grp.tokens > 0
                        ? [{ key: 'total', label: 'Total tokens', tokens: grp.tokens, cost: grp.cost_usd }]
                        : []),
                    ]}
                  />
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
          const extraFooterActions =
            (showReadAloud && answerText.trim()) || (showFeedback && answerText.trim()) ? (
              <span className="inline-flex items-center gap-1">
                {showReadAloud && answerText.trim() ? <ReadAloud text={answerText} /> : null}
                {showFeedback && answerText.trim() ? (
                  <MessageFeedback reasonMode={feedbackMode} />
                ) : null}
              </span>
            ) : undefined

          return (
            <Message
              key={grp.key}
              from="assistant"
              layout={messageLayout}
              latest={isLatestBlock}
            >
              {showAvatars ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
              <MessageContent className={isBeuiMessageLayout ? undefined : messageChrome}>
                <ChatCnAgentFlow
                  mode={chatcnMode}
                  timeline={grp.timeline}
                  aggregatedThinking={grp.thinking}
                  aggregatedTools={normalizedTools}
                  finalText={answerText}
                  isLive={false}
                  isRunning={false}
                  thoughtDurationMs={thoughtMs > 0 ? thoughtMs : undefined}
                  chatSlot={chatSlot}
                  onRetryTool={onRetryTool}
                />
                {showPlan && grp.plan && grp.plan.steps.length > 0 ? (
                  <div className="mt-3">
                    <Plan
                      title={grp.plan.goal || 'Execution Plan'}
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
                  </div>
                ) : null}
                {turnSources.length > 0 ? (
                  <div className="mt-3">
                    {useBeuiCitations ? (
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
                {grp.decisions.length > 0 ? (
                  <div className="mt-3 flex flex-col gap-1.5">
                    {grp.decisions.map((d, idx) => (
                      <AskUserReceipt key={`${grp.key}-dec-${idx}`} decision={d} />
                    ))}
                  </div>
                ) : null}
                {grp.skillCruds.length > 0 || (showMemoryChips && memories.length > 0) ? (
                  <div className="mt-3 flex flex-wrap items-center gap-1.5">
                    {grp.skillCruds.length > 0 ? (
                      <SkillCrudMenuButton
                        sessionId={sessionId}
                        operations={grp.skillCruds}
                        skillVersion={skillVersion}
                        onNotify={onSkillNotify}
                      />
                    ) : null}
                    {showMemoryChips && memories.length > 0 ? (
                      <MemoryChip
                        memories={memories.map((mem, i) => ({
                          id: `${grp.key}-m-${i}`,
                          text: mem.text,
                        }))}
                      />
                    ) : null}
                  </div>
                ) : null}
              </MessageContent>
              {showMessageActions && answerText.trim() ? (
                <AssistantMessageFooter
                  style={chatSlot.message_actions_style || 'aui_message_actions'}
                  citationsStyle={chatSlot.citations_style || 'beui_citations'}
                  text={answerText}
                  citations={citations}
                  extraActions={extraFooterActions}
                  tokenMeta={tokenMetaNode}
                  onRegenerate={handleRegenerateTurn}
                />
              ) : tokenMetaNode ? (
                <div className="mt-1.5 flex items-center">{tokenMetaNode}</div>
              ) : null}
            </Message>
          )
        })}

        {/* Session TodoList (active milestones) */}
        {showTodoList && sessionTasks.length > 0 ? (
          useBeuiTodo ? (
            <BeuiTodoList
              title="Session Tasks"
              defaultOpen={sessionTasks.some((t) => t.status === 'in_progress')}
              className={todoChrome}
              items={sessionTasks.map((t) => ({
                id: t.id,
                title: t.title,
                status:
                  t.status === 'done'
                    ? 'completed'
                    : t.status === 'in_progress'
                      ? 'in-progress'
                      : 'pending',
              }))}
            />
          ) : (
            <TodoList
              title="Session Tasks"
              collapsible
              defaultOpen={sessionTasks.some((t) => t.status === 'in_progress')}
              className={todoChrome}
              items={sessionTasks.map((t) => ({
                id: t.id,
                title: t.title,
                activeTitle: t.active_label || undefined,
                status: ZENKO_TASK_STATUS_MAP[t.status] ?? 'pending',
                detail: t.description || undefined,
              }))}
            />
          )
        ) : null}

        {/* Live Active Turn */}
        {hasLiveTurn ? (
          <Message
            from="assistant"
            layout={messageLayout}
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
            {showAvatars ? (
              <ZenkoChatGutterAvatar
                role="assistant"
                ui={ui}
                status={liveTurnError ? 'error' : isRunning ? 'running' : 'idle'}
              />
            ) : null}
            <MessageContent>
              <ChatCnAgentFlow
                mode={chatcnMode}
                timeline={effectiveLiveTimeline}
                aggregatedThinking={liveThinking}
                aggregatedTools={normalizedLiveTools}
                finalText={liveText}
                isLive={true}
                isRunning={isRunning}
                startedAt={turnStartedAt ?? undefined}
                chatSlot={chatSlot}
                pendingApprovals={pendingApprovals}
                onResolveApproval={onResolveApproval}
                onRetryTool={onRetryTool}
              />

              {pendingClarifications.length > 0 && onResolveClarification ? (
                <div className="mt-3 flex flex-col gap-2">
                  {pendingClarifications.map((cl) => (
                    <AskUserCard
                      key={cl.id}
                      item={cl}
                      questionStyle="chatcn_questionnaire"
                      onResolve={onResolveClarification}
                    />
                  ))}
                </div>
              ) : null}

              {liveTurnError ? (
                <div className="mt-3">
                  {classifyTurnErrorKind(liveTurnError) === 'rate_limit' ? (
                    <RateLimitBanner
                      state="reached"
                      variant={rateLimitVariant}
                      model={activeModel}
                      title={liveTurnError.title}
                      onSwitchModel={onOpenSetup}
                    />
                  ) : showSafetyNotices && classifyTurnErrorKind(liveTurnError) === 'safety' ? (
                    <SafetyNotice kind="refusal" title={liveTurnError.title}>
                      {liveTurnError.detail}
                    </SafetyNotice>
                  ) : (
                    <MessageError
                      title={liveTurnError.title}
                      details={liveTurnError.detail}
                      onRetry={!liveTurnError.retrying ? onRetryTurn : undefined}
                    />
                  )}
                </div>
              ) : null}

              {stoppedRun && !isRunning ? (
                <div className="mt-2 flex items-center gap-2">
                  <MessageStatus onContinue={onContinueStopped} />
                  {onDiscardStopped ? (
                    <button
                      type="button"
                      onClick={onDiscardStopped}
                      className="chatcn-text-12 text-chatcn-fg-subtle hover:text-chatcn-fg cursor-pointer"
                    >
                      Dismiss
                    </button>
                  ) : null}
                </div>
              ) : null}
            </MessageContent>
          </Message>
        ) : null}
    </>
  )

  return (
    <Conversation
      {...chromeAttrs}
      data-chat-bg={chatBgKey}
      className="zenko-chat-bg min-h-0 flex-1"
    >
      {useBeuiScroller ? (
        <BeuiMessageScroller
          followOutput={true}
          className={cn('min-h-0 flex-1', scrollerChrome)}
        >
          <div
            className={cn(
              'mx-auto flex w-full flex-col gap-6 px-5 pb-6 pt-6 sm:px-14 md:px-16',
              columnWidthClass,
            )}
          >
            {transcriptBody}
          </div>
        </BeuiMessageScroller>
      ) : (
        <ConversationContent
          viewportClassName="px-5 pb-6 pt-6 sm:px-14 md:px-16"
          className={columnWidthClass}
        >
          {transcriptBody}
        </ConversationContent>
      )}

      {showScrollToBottom && !useBeuiScroller ? <ScrollToBottom className={scrollerChrome} /> : null}
      {showAgentNotifications ? <AgentNotifications position="bottom-right" /> : null}
    </Conversation>
  )
}

export { CheckCircle2 as _ChatStreamHealthIcon }
