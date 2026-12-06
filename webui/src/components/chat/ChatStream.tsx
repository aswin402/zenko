import { memo, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {
  ArrowDown,
  ArrowUpRight,
  BrainIcon,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Copy,
  Edit3,
  FolderSearch,
  ListChecks,
  Search,
  type LucideIcon,
} from 'lucide-react'
import { motion } from 'motion/react'
import { EASE_OUT } from '@/lib/ease'
import { formatTokenCount, type TokenDisplayFormat } from '@/lib/api'
import {
  formatTurnTimestamp,
  resolveBgClass,
  resolveBorderClass,
  resolveComponentChrome,
} from '@/lib/chrome'
import { extractCitationsFromTurn } from '@/lib/citations'
import {
  extractMemoryAndSkillChips,
  formatDayBucket,
  splitIntoStreamingSegments,
} from '@/lib/elements'
import type {
  ApprovalRecord,
  AskUserResolution,
  BrainstormSpec,
  ClarificationDecisionNote,
  ClarificationRecord,
  ComponentSlots,
  ExecutionPlan,
  OrchestratorStatus,
  PlanStepStatus,
  RewindMode,
  SessionEvent,
  SessionTask,
  SessionTaskStatus,
  SkillCrudOperation,
  UiCustomization,
  WorkspaceCheckpoint,
} from '@/lib/types'
import { safeHref } from '@/components/assistant-ui/utils/href'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { cn } from '@/lib/utils'
import type { AgentActivityItem } from '@/components/agents/agent-activity'
import { MessageScroller } from '@/components/agents/message-scroller'
import { StreamingResponse } from '@/components/agents/streaming-response'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import { MessageBubble as EaseMessageBubble } from '@/components/easeui/message-bubble'
import { StreamingResponse as EaseStreamingResponse } from '@/components/easeui/streaming-response'
import { StreamingResponse as RareStreamingResponse } from '@/components/rareui/streaming-response'
import {
  LineHoverLink,
  type LineHoverVariant,
} from '@/components/vengeanceui/line-hover-link'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import {
  Alert,
  AlertAction,
  AlertContent,
  AlertDescription,
  AlertIcon,
  AlertTitle,
} from '@/components/motion/alert'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CheckpointMenuButton } from '@/components/chat/Phase6Bar'
import { SkillCrudMenuButton } from '@/components/chat/SkillCrudMenuButton'
import { AskUserCard, AskUserReceipt } from '@/components/chat/AskUserCard'
import { DayDivider } from '@/components/assistant-ui/elements/day-separator'
import { StreamingText } from '@/components/assistant-ui/elements/streaming-text'
import { TodoList, type TodoStatus } from '@/components/assistant-ui/elements/todo-list'
import { InteriorStreamingText } from '@/components/interior/streaming-text'
import { InteriorTaskSteps } from '@/components/interior/task-steps'
import { DissolveTaskList } from '@/components/dissolve/task-check'
import {
  KobraPlanCard,
  KobraStreamingText,
  KobraTaskList,
} from '@/components/kobra'
import { UiStacksChecksList, UiStacksPlanCard } from '@/components/uistacks'
import {
  ChatCnConversationDivider,
  ChatCnInlineCode,
  ChatCnMarkdown,
  ChatCnMessage,
  ChatCnPlan,
  ChatCnSelectionToolbar,
  ChatCnStreamingText,
  ChatCnTask,
  ChatCnTodoList,
} from '@/components/chatcn'
import { TransitionsStreamingText } from '@/components/transitions/TransitionsPack'
import {
  ApprovalElement,
  AssistantMessageFooter,
  CitationsDisplay,
  ErrorStateDisplay,
  MarkdownCodeBlock,
  MarkdownDataTable,
  SkillAndMemoryBadges,
  StoppedRunDisplay,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'
import {
  AgentExecutionChain,
  type ExecutionTimelineEntry,
} from '@/components/chat/AgentExecutionChain'

export const CHAT_WIDTH_CLASS: Record<ComponentSlots['chat_page']['content_width'], string> = {
  narrow: 'max-w-[680px]',
  balanced: 'max-w-[780px]',
  wide: 'max-w-[960px]',
  full: 'max-w-none',
}

export const USER_BUBBLE_CLASS: Record<ComponentSlots['chat_page']['user_bubble'], string> = {
  soft_card:
    'rounded-[15px] border border-[var(--border)] bg-[var(--card)] px-4 py-2.5 text-[var(--fg)]',
  chatcn_message: '',
  easeui_bubble: '',
  accent_tint:
    'rounded-[15px] border border-[var(--accent)]/35 bg-[var(--accent)]/12 px-4 py-2.5 text-[var(--fg)]',
  solid_accent:
    'rounded-[15px] border border-transparent bg-[var(--accent)] px-4 py-2.5 text-[var(--primary-fg)]',
  minimal_border:
    'rounded-[14px] border border-[var(--border)] bg-transparent px-4 py-2.5 text-[var(--fg)]',
  background_only:
    'rounded-[15px] border border-transparent bg-[var(--card)] px-4 py-2.5 text-[var(--fg)]',
  borderless_minimal: 'border-0 bg-transparent px-1 py-1 text-[var(--fg)]',
  pill: 'rounded-3xl border border-[var(--border)] bg-[var(--card)] px-5 py-2.5 text-[var(--fg)]',
}

const ASSISTANT_SURFACE_BORDER_OVERRIDE: Record<
  NonNullable<ComponentSlots['chat_page']['assistant_surface_border']>,
  string
> = {
  inherit: '',
  hairline: 'rounded-[var(--radius)] border border-[var(--border)] p-4',
  accent_left: 'border-l-2 border-l-[var(--accent)] pl-4 py-1',
  top_rule: 'border-t border-[var(--border)] pt-4',
  dashed: 'rounded-[var(--radius)] border border-dashed border-[var(--border-strong)] p-4',
  none: '!border-0',
}

const ASSISTANT_SURFACE_BG_OVERRIDE: Record<
  NonNullable<ComponentSlots['chat_page']['assistant_surface_bg']>,
  string
> = {
  inherit: '',
  transparent: '!bg-transparent',
  surface_tint: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_72%,transparent)] p-4',
  card_solid: 'rounded-[var(--radius)] !bg-[var(--card)] p-4',
  canvas_match: 'rounded-[var(--radius)] !bg-[var(--bg)] p-4',
  glass: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_68%,transparent)] backdrop-blur-md p-4',
}

const ASSISTANT_SURFACE_RADIUS_OVERRIDE: Record<
  NonNullable<ComponentSlots['chat_page']['assistant_surface_radius']>,
  string
> = {
  inherit: '',
  sharp: '!rounded-[2px]',
  rounded: '!rounded-[12px]',
  soft: '!rounded-[18px]',
}

const TURN_SPACING_CLASS: Record<
  NonNullable<ComponentSlots['chat_page']['turn_spacing']>,
  string
> = {
  compact: 'gap-4',
  balanced: 'gap-7',
  airy: 'gap-10',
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

interface WelcomeStarter {
  id: string
  title: string
  subtitle: string
  prompt: string
  icon: LucideIcon
}

const WELCOME_STARTERS: readonly WelcomeStarter[] = [
  {
    id: 'workspace',
    title: 'Map Workspace',
    subtitle: 'Summarize architecture & crates',
    prompt: 'Inspect this workspace and summarize the architecture',
    icon: FolderSearch,
  },
  {
    id: 'memory',
    title: 'Memory & Skills',
    subtitle: 'Review active context & playbooks',
    prompt: 'Check memory snapshots and active skills',
    icon: BrainIcon,
  },
  {
    id: 'todos',
    title: 'Scan TODOs',
    subtitle: 'Find open tasks & tech debt',
    prompt: 'Search the codebase for TODOs',
    icon: Search,
  },
]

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

function formatDurationSeconds(ms: number): string {
  const secs = Math.max(1, Math.round(ms / 1000))
  if (secs < 60) return `${secs}s`
  const mins = Math.floor(secs / 60)
  const rem = secs % 60
  return rem === 0 ? `${mins}m` : `${mins}m ${rem}s`
}

function computeGroupThoughtMs(group: AssistantGroup): number {
  if (group.thinkingMs > 0) return group.thinkingMs
  if (group.durationMs > 0) return group.durationMs
  const start = Date.parse(group.startedAt)
  const end = Date.parse(group.timestamp)
  if (Number.isFinite(start) && Number.isFinite(end) && end - start >= 500) {
    return end - start
  }
  const toolsMs = group.tools.reduce((acc, t) => acc + (t.duration_ms || 0), 0)
  if (toolsMs > 0) return toolsMs
  if (group.thinking.length > 0) {
    return Math.max(1000, Math.round((group.thinking.length / 180) * 1000))
  }
  return 0
}

const ARG_PREVIEW_PRIORITY_KEYS = [
  'path',
  'file_path',
  'file',
  'target',
  'command',
  'cmd',
  'action',
  'tool',
  'slug',
  'skill',
  'name',
  'doc_name',
  'scope',
  'bundle_name',
  'id',
  'query',
  'pattern',
  'url',
  'cwd',
  'title',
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
    const maxBudget = 240
    let out = '{'
    let written = 0
    for (const k of orderedKeys) {
      const v = rec[k]
      let valJson: string
      try {
        if (typeof v === 'string') {
          valJson = JSON.stringify(v.length > 120 ? `${v.slice(0, 120)}…` : v)
        } else {
          const raw = JSON.stringify(v)
          valJson = raw.length > 120 ? JSON.stringify(`${raw.slice(0, 100)}…`) : raw
        }
      } catch {
        continue
      }
      const entry = `${written > 0 ? ',' : ''}${JSON.stringify(k)}:${valJson}`
      if (out.length + entry.length + 1 > maxBudget) {
        if (written === 0) return `${`{${JSON.stringify(k)}:${valJson}}`.slice(0, maxBudget)}…`
        break
      }
      out += entry
      written += 1
    }
    return `${out}}`
  }
  try {
    const s = JSON.stringify(args)
    return s.length > 240 ? `${s.slice(0, 240)}…` : s
  } catch {
    return ''
  }
}

type RenderBlock =
  | { kind: 'user'; event: SessionEvent }
  | {
      kind: 'compaction_checkpoint'
      id: string
      compacted_events_count: number
      estimated_tokens_before: number
      estimated_tokens_after: number
      model: string
      summary: string
    }
  | { kind: 'assistant'; group: AssistantGroup }

const SYSTEM_NOTE_ATTACHERS: Record<
  string,
  (group: AssistantGroup, ev: SessionEvent) => void
> = {
  brainstorm_spec: (group, ev) => {
    if (ev.content_json?.spec) {
      group.brainstorms.push(ev.content_json.spec as BrainstormSpec)
    }
  },
  execution_plan: (group, ev) => {
    if (ev.content_json?.plan) {
      group.plan = ev.content_json.plan as ExecutionPlan
    }
  },
  clarification_decision: (group, ev) => {
    if (ev.content_json?.decision) {
      group.decisions.push(ev.content_json.decision as ClarificationDecisionNote)
    }
  },
  skill_crud: (group, ev) => {
    if (ev.content_json?.op) {
      group.skillCruds.push(ev.content_json.op as SkillCrudOperation)
    }
  },
}

const MUTATING_SKILL_CRUD_ACTIONS = new Set([
  'create',
  'save',
  'upsert',
  'patch',
  'edit',
  'write_subfile',
  'write_file',
  'remove_subfile',
  'remove_file',
  'toggle',
  'enable',
  'disable',
  'rollback',
  'restore',
  'delete',
  'remove',
])

function extractFallbackSkillCruds(tools: AssistantGroup['tools']): SkillCrudOperation[] {
  const ops: SkillCrudOperation[] = []
  for (const t of tools) {
    if (t.is_error) continue
    let rawArgs = t.raw_args as Record<string, unknown> | undefined
    let toolName = t.name
    if (toolName === 'invoke_tool' && rawArgs && typeof rawArgs === 'object') {
      const innerTool = typeof rawArgs.tool === 'string' ? rawArgs.tool : ''
      if (innerTool === 'skill_manage') {
        toolName = innerTool
        rawArgs = (rawArgs.args || rawArgs.arguments) as Record<string, unknown> | undefined
      }
    }
    if (toolName !== 'skill_manage' || !rawArgs || typeof rawArgs !== 'object') continue
    const action = typeof rawArgs.action === 'string' ? rawArgs.action.trim().toLowerCase() : ''
    if (!MUTATING_SKILL_CRUD_ACTIONS.has(action)) continue
    const slug = typeof rawArgs.slug === 'string' ? rawArgs.slug.trim() : ''
    if (!slug) continue
    const isDraft = t.content.includes('`draft`') || t.content.includes('status=draft')
    const isDeleted = action === 'delete' || action === 'remove'
    ops.push({
      slug,
      name: typeof rawArgs.name === 'string' && rawArgs.name.trim() ? rawArgs.name.trim() : slug,
      action,
      status: isDeleted ? 'deleted' : isDraft ? 'draft' : 'active',
      enabled: !isDraft && !isDeleted,
      author: 'agent',
      source: 'global',
      subfile: typeof rawArgs.file_path === 'string' ? rawArgs.file_path : null,
      snapshot_id: typeof rawArgs.snapshot_id === 'string' ? rawArgs.snapshot_id : null,
      diff: t.diff || null,
      token_estimate: 0,
    })
  }
  return ops
}

function classifyActivityAction(toolName: string): 'read' | 'edit' | 'run' | string {
  const lower = toolName.toLowerCase()
  if (lower.includes('read') || lower.includes('list') || lower.includes('grep') || lower.includes('find')) {
    return 'read'
  }
  if (lower.includes('edit') || lower.includes('write') || lower.includes('patch') || lower.includes('create')) {
    return 'edit'
  }
  if (lower.includes('shell') || lower.includes('exec') || lower.includes('run') || lower.includes('test')) {
    return 'run'
  }
  return toolName
}

function countDiffDelta(diff?: string | null): { additions?: number; deletions?: number } {
  if (!diff) return {}
  let additions = 0
  let deletions = 0
  for (const line of diff.split('\n')) {
    if (line.startsWith('+') && !line.startsWith('+++')) additions += 1
    else if (line.startsWith('-') && !line.startsWith('---')) deletions += 1
  }
  return additions > 0 || deletions > 0 ? { additions, deletions } : {}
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
      if (attacher) {
        // Attach plans, brainstorms, and user decisions INSIDE the active assistant turn
        // instead of flushing and splitting one turn into detached chat blocks.
        attacher(ensureCurrent(ev), ev)
      }
      continue
    }
    if (ev.role === 'user') {
      flush()
      blocks.push({ kind: 'user', event: ev })
    } else if (ev.role === 'assistant') {
      const model = ev.content_json?.model || 'openrouter'
      const thinking = String(ev.content_json?.thinking || '')
      const text = String(ev.content_json?.text || '')
      const durationMs = Number(ev.content_json?.duration_ms || 0)
      const thinkingMs = Number(ev.content_json?.thinking_ms || 0)
      const rawCalls = Array.isArray(ev.content_json?.tool_calls) ? ev.content_json.tool_calls : []
      for (const tc of rawCalls) {
        if (tc && typeof tc.id === 'string') {
          toolArgsById.set(tc.id, compactArgsPreview(tc.arguments))
          toolRawArgsById.set(tc.id, tc.arguments)
        }
      }
      const grp = ensureCurrent(ev, model)
      // Any previously buffered text before another assistant iteration is interim commentary.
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
          grp.timeline.push({
            id: `${ev.id}-note`,
            kind: 'note',
            text,
          })
        } else {
          pendingFinal = { id: ev.id, text }
        }
      }
    } else if (ev.role === 'tool') {
      const grp = ensureCurrent(ev)
      promotePendingToNote(grp)
      const callId = typeof ev.content_json?.tool_call_id === 'string' ? ev.content_json.tool_call_id : undefined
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

export const MarkdownProse = memo(function MarkdownProse({
  text,
  codeBlockStyle = 'aui_code_runner',
  tableStyle,
  linkHoverStyle = 'zenko_underline',
  markdownStyle = 'default',
  richBlocksStyle = 'chatcn_rich',
  chatSlot,
}: {
  text: string
  codeBlockStyle?: ComponentSlots['chat_page']['code_block_style']
  tableStyle?: UiCustomization['surface']['table_style']
  linkHoverStyle?: UiCustomization['surface']['link_hover_style']
  markdownStyle?: ComponentSlots['chat_page']['markdown_style']
  richBlocksStyle?: ComponentSlots['chat_page']['rich_blocks_style']
  chatSlot?: ComponentSlots['chat_page']
}) {
  const tableChrome = resolveComponentChrome(chatSlot, 'data_tables', {
    padIfStyled: 'p-1.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  const markdownComponents = useMemo(
    () => ({
      pre({ children }: { children?: React.ReactNode }) {
        return <>{children}</>
      },
      code({ className, children }: { className?: string; children?: React.ReactNode }) {
        const isBlock = Boolean(className) || String(children).includes('\n')
        if (isBlock) {
          return (
            <MarkdownCodeBlock
              className={className}
              style={codeBlockStyle}
              richBlocksStyle={richBlocksStyle}
              chatSlot={chatSlot}
            >
              {children}
            </MarkdownCodeBlock>
          )
        }
        if (markdownStyle === 'chatcn_markdown') {
          return <ChatCnInlineCode>{children}</ChatCnInlineCode>
        }
        return <code>{children}</code>
      },
      table({ children }: { children?: React.ReactNode }) {
        return (
          <MarkdownDataTable tableStyle={tableStyle} chromeClass={tableChrome}>
            {children}
          </MarkdownDataTable>
        )
      },
      a({ href, children, ...props }: React.AnchorHTMLAttributes<HTMLAnchorElement>) {
        const validated = safeHref(typeof href === 'string' ? href : undefined)
        const isExternal = Boolean(
          validated && (validated.startsWith('http://') || validated.startsWith('https://')),
        )
        if (!validated) {
          return <span className="zenko-prose-link">{children}</span>
        }
        if (linkHoverStyle && linkHoverStyle.startsWith('skiper40_')) {
          const skiperVariant = linkHoverStyle.slice('skiper40_'.length)
          return (
            <a
              {...props}
              href={validated}
              target={isExternal ? '_blank' : undefined}
              rel={isExternal ? 'noopener noreferrer' : undefined}
              className={cn('skiper40-link', `skiper40-link--${skiperVariant}`)}
            >
              {children}
            </a>
          )
        }
        if (linkHoverStyle && linkHoverStyle !== 'zenko_underline') {
          return (
            <LineHoverLink
              {...props}
              variant={linkHoverStyle as LineHoverVariant}
              href={validated}
              target={isExternal ? '_blank' : undefined}
              rel={isExternal ? 'noopener noreferrer' : undefined}
            >
              {children}
            </LineHoverLink>
          )
        }
        return (
          <a
            {...props}
            href={validated}
            target={isExternal ? '_blank' : undefined}
            rel={isExternal ? 'noopener noreferrer' : undefined}
            className="zenko-prose-link"
          >
            {children}
            {isExternal && (
              <ArrowUpRight size={12} aria-hidden="true" className="zenko-prose-link-icon" />
            )}
          </a>
        )
      },
    }),
    [codeBlockStyle, tableStyle, linkHoverStyle, markdownStyle, richBlocksStyle, chatSlot, tableChrome],
  )

  const body = (
    <div className="zenko-prose" data-slot="message-content" data-assistant-selectable="">
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={markdownComponents}>
        {text}
      </ReactMarkdown>
    </div>
  )

  if (markdownStyle && markdownStyle !== 'default') {
    return <ChatCnMarkdown variant={markdownStyle}>{body}</ChatCnMarkdown>
  }
  return body
})

const CompactionCheckpointPill = memo(function CompactionCheckpointPill({
  compacted_events_count,
  estimated_tokens_before,
  estimated_tokens_after,
  model,
  summary,
  tokenFormat = 'compact_whole',
}: {
  compacted_events_count: number
  estimated_tokens_before: number
  estimated_tokens_after: number
  model: string
  summary: string
  tokenFormat?: TokenDisplayFormat
}) {
  const [open, setOpen] = useState(false)
  return (
    <div className="my-1 flex w-full flex-col items-center">
      <DayDivider
        onClick={() => setOpen((v) => !v)}
        label={
          <span>
            Auto-compacted · {compacted_events_count} events ·{' '}
            {formatTokenCount(estimated_tokens_before, tokenFormat)} →{' '}
            {formatTokenCount(estimated_tokens_after, tokenFormat)} tok · {model}
          </span>
        }
        trailing={
          <ChevronDown size={11.5} className={cn('transition-transform', open && 'rotate-180')} />
        }
      />
      {open && summary && (
        <div className="zenko-aui-paper mt-2 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-3.5 text-[12px] text-[var(--muted)]">
          <div className="text-[12px]">
            <MarkdownProse text={summary} />
          </div>
        </div>
      )}
    </div>
  )
})

const AssistantTurnView = memo(function AssistantTurnView({
  sessionId = null,
  group,
  fallbackTasks = [],
  ui,
  promptForRegen,
  parentForRegen,
  checkpoints = [],
  turnCheckpointId = null,
  showCheckpointCount = false,
  skillVersion = 0,
  onSkillNotify,
  onRegenerate,
  onRetryTool,
  onRewindCheckpoint,
}: {
  sessionId?: string | null
  group: AssistantGroup
  fallbackTasks?: SessionTask[]
  ui: UiCustomization
  promptForRegen?: string
  parentForRegen?: string | null
  checkpoints?: WorkspaceCheckpoint[]
  turnCheckpointId?: string | null
  showCheckpointCount?: boolean
  skillVersion?: number
  onSkillNotify?: (message: string, tone: 'success' | 'error' | 'info') => void
  onRegenerate?: (prompt: string, parentId?: string | null) => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  onRewindCheckpoint?: (
    checkpointId: string,
    mode: RewindMode,
    overwriteManual: boolean,
  ) => Promise<void>
}) {
  const handleRegenerate = useMemo(
    () =>
      onRegenerate && promptForRegen
        ? () => onRegenerate(promptForRegen, parentForRegen)
        : undefined,
    [onRegenerate, promptForRegen, parentForRegen],
  )
  const shouldStartOpen =
    Boolean(ui.components.chat_page.chain_default_open) ||
    ui.components.chat_page.chain_collapse_on_complete === false
  const [stepsOpen, setStepsOpen] = useState(shouldStartOpen)
  useEffect(() => {
    setStepsOpen(shouldStartOpen)
  }, [shouldStartOpen])
  const hasThinking = Boolean(ui.widgets.show_thinking && group.thinking)
  const hasInlinePlan = Boolean(group.plan) || fallbackTasks.length > 0
  const hasNotesInTimeline =
    ui.components.chat_page.show_intermediate_notes !== false &&
    ui.components.chat_page.execution_flow_mode !== 'grouped_legacy' &&
    group.timeline.some((e) => e.kind === 'note')
  const thoughtStepCount =
    group.timeline.filter((e) => e.kind === 'thinking').length || (hasThinking ? 1 : 0)
  const noteStepCount = hasNotesInTimeline
    ? group.timeline.filter((e) => e.kind === 'note').length
    : 0
  const stepCount =
    group.tools.length +
    (hasThinking ? thoughtStepCount : 0) +
    noteStepCount +
    (hasInlinePlan ? 1 : 0) +
    group.brainstorms.length +
    group.decisions.length
  const displayResponseText =
    ui.components.chat_page.execution_flow_mode === 'grouped_legacy' ||
    ui.components.chat_page.show_intermediate_notes === false
      ? group.text
      : group.finalText || (hasNotesInTimeline ? '' : group.text)
  const thoughtMs = useMemo(() => computeGroupThoughtMs(group), [group])
  const thoughtSeconds = thoughtMs > 0 ? Math.max(1, Math.round(thoughtMs / 1000)) : 0
  const thoughtLabel = thoughtMs > 0 ? formatDurationSeconds(thoughtMs) : ''
  const { chips: badgeChips, skills: usedSkills, badges: vaultBadges } = useMemo(
    () => extractMemoryAndSkillChips(group.tools),
    [group.tools],
  )
  const shortModel = group.model.includes('/') ? group.model.split('/').pop() : group.model
  const chatSlot = ui.components.chat_page
  const tokenFormat: TokenDisplayFormat = chatSlot.token_format || 'compact_whole'
  const skillBadgeStyle = chatSlot.skill_badge_style || 'aui_memory_chips'
  const skillBadgePlacement = chatSlot.skill_badge_placement || 'header_inline'
  const memoryBadgeStyle =
    !chatSlot.memory_badge_style || chatSlot.memory_badge_style === 'inherit'
      ? skillBadgeStyle
      : chatSlot.memory_badge_style
  const memoryBadgePlacement =
    !chatSlot.memory_badge_placement || chatSlot.memory_badge_placement === 'inherit'
      ? skillBadgePlacement
      : chatSlot.memory_badge_placement
  const actionsStyle = chatSlot.message_actions_style || 'aui_message_actions'
  const codeBlockStyle = chatSlot.code_block_style || 'aui_code_runner'
  const modelBadgeChrome = resolveComponentChrome(chatSlot, 'model_badge', {
    padIfStyled: 'px-2 py-0.5',
    radiusClass: 'rounded-md',
  })
  const timestampChrome = resolveComponentChrome(chatSlot, 'timestamps', {
    padIfStyled: 'px-1.5 py-0.5',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const tokenCostChrome = resolveComponentChrome(chatSlot, 'token_cost', {
    padIfStyled: 'px-2 py-0.5',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const skillBadgeChrome = resolveComponentChrome(chatSlot, 'skill_badges', {
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const memoryBadgeChrome = resolveComponentChrome(chatSlot, 'memory_badges', {
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const actionsChrome = resolveComponentChrome(chatSlot, 'message_actions', {
    padIfStyled: 'px-2.5 py-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const citationsChrome = resolveComponentChrome(chatSlot, 'citations', {
    padIfStyled: 'px-2 py-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })

  const citations = useMemo(
    () => (chatSlot.show_citations ? extractCitationsFromTurn(group.text, group.tools) : []),
    [chatSlot.show_citations, group.text, group.tools],
  )

  const normalizedTools = useMemo<NormalizedToolStep[]>(
    () =>
      group.tools.map((t, idx) => ({
        id: t.call_id || `${group.key}-tool-${idx}`,
        name: t.name,
        args_preview: t.args_preview,
        status: t.is_error ? 'error' : 'ok',
        duration_ms: t.duration_ms,
        diff: t.diff,
        content: t.content,
      })),
    [group.key, group.tools],
  )

  const activityItems = useMemo<AgentActivityItem[]>(() => {
    const list: AgentActivityItem[] = []
    if (hasThinking) {
      list.push({
        id: `${group.key}-think`,
        type: 'trace',
        kind: 'thinking',
        label: thoughtLabel ? `Thought for ${thoughtLabel}` : 'Reasoning',
        detail: group.thinking.slice(0, 140).split('\n').join(' '),
      })
    }
    group.tools.forEach((t, idx) => {
      const delta = countDiffDelta(t.diff)
      list.push({
        id: `${group.key}-tool-${idx}`,
        type: 'tool',
        action: classifyActivityAction(t.name),
        target: `${t.name}${t.args_preview ? ` (${t.args_preview.slice(0, 48)})` : ''} · ${t.is_error ? 'err' : 'ok'} · ${t.duration_ms}ms`,
        ...delta,
      })
    })
    return list
  }, [group.key, group.thinking, group.tools, hasThinking, thoughtLabel])

  const useBeuiInlineActions =
    chatSlot.streaming_style === 'beui_stream' && actionsStyle === 'beui_inline'

  const turnSkillCruds = useMemo(
    () => (group.skillCruds.length > 0 ? group.skillCruds : extractFallbackSkillCruds(group.tools)),
    [group.skillCruds, group.tools],
  )

  const skillCrudActionNode =
    turnSkillCruds.length > 0 ? (
      <SkillCrudMenuButton
        sessionId={sessionId}
        operations={turnSkillCruds}
        popoverStyle={ui.surface.popover_style || 'gooey'}
        minimalTrigger={actionsStyle === 'minimal' && !useBeuiInlineActions}
        skillVersion={skillVersion}
        onNotify={onSkillNotify}
      />
    ) : null

  const checkpointActionNode =
    onRewindCheckpoint && checkpoints.length > 0 && (Boolean(turnCheckpointId) || showCheckpointCount) ? (
      <CheckpointMenuButton
        sessionId={sessionId}
        checkpoints={checkpoints}
        turnCheckpointId={turnCheckpointId}
        popoverStyle={ui.surface.popover_style || 'gooey'}
        restorePointsStyle={chatSlot.restore_points_style || 'uistacks_restore_points'}
        showCount={showCheckpointCount && checkpoints.length > 1}
        minimalTrigger={actionsStyle === 'minimal' && !useBeuiInlineActions}
        onRewind={onRewindCheckpoint}
      />
    ) : null

  const footerExtraActions =
    skillCrudActionNode || checkpointActionNode ? (
      <span className="inline-flex items-center gap-1">
        {skillCrudActionNode}
        {checkpointActionNode}
      </span>
    ) : null

  const exactTokenTitle =
    group.tokens > 0
      ? `${formatTokenCount(group.tokens, 'grouped')} tokens${
          group.cache_read > 0 ? ` · ${formatTokenCount(group.cache_read, 'grouped')} cached` : ''
        }${group.cost_usd > 0 ? ` · $${group.cost_usd.toFixed(4)}` : ''}`
      : undefined

  const tokenMetaNode =
    ui.widgets.show_cost_badges && group.tokens > 0 ? (
      <ZenkoTooltip label={exactTokenTitle || ''} side="top">
        <span
          className={cn(
            'font-mono text-[11px] tabular-nums text-[var(--muted)]/75',
            tokenCostChrome,
          )}
        >
          {formatTokenCount(group.tokens, tokenFormat)} tok
          {group.cache_read > 0 ? ` · ${formatTokenCount(group.cache_read, tokenFormat)} cached` : ''}
          {group.cost_usd > 0 ? ` · $${group.cost_usd.toFixed(4)}` : ''}
        </span>
      </ZenkoTooltip>
    ) : undefined

  const isSingleThinkingOnlyView =
    hasThinking &&
    group.tools.length === 0 &&
    !hasInlinePlan &&
    group.brainstorms.length === 0 &&
    group.decisions.length === 0 &&
    (chatSlot.thinking_style === 'kobra_reasoning' ||
      chatSlot.thinking_style === 'transitions_reasoning' ||
      chatSlot.thinking_style === 'inline_quote')

  const hasStandardStepsTrigger =
    stepCount > 0 &&
    chatSlot.thinking_style !== 'hidden' &&
    chatSlot.thinking_style !== 'aimran_stretchtext' &&
    !isSingleThinkingOnlyView

  const effectiveSkillPlacement =
    skillBadgePlacement === 'steps_row' && !hasStandardStepsTrigger
      ? 'below_header'
      : skillBadgePlacement
  const effectiveMemoryPlacement =
    memoryBadgePlacement === 'steps_row' && !hasStandardStepsTrigger
      ? 'below_header'
      : memoryBadgePlacement

  const completedSummaryText = useMemo(() => {
    const stepWord = `${stepCount} ${stepCount === 1 ? 'step' : 'steps'}`
    const todoTotal = fallbackTasks.length > 0 ? fallbackTasks.length : (group.plan?.steps.length ?? 0)
    const todoDone =
      fallbackTasks.length > 0
        ? fallbackTasks.filter((t) => t.status === 'done').length
        : (group.plan?.steps.filter((s) => s.status === 'completed').length ?? 0)
    const todoTag = todoTotal > 0 ? ` · ${todoDone}/${todoTotal} todos` : ''
    return `Completed ${stepWord}${todoTag}`
  }, [stepCount, fallbackTasks, group.plan])

  return (
    <motion.div
      data-slot="message"
      data-from="assistant"
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.2, ease: EASE_OUT }}
      className="group relative flex items-start gap-3 sm:block"
    >
      {chatSlot.show_avatars && ui.motion.orb_style !== 'hidden' && (
        <div className="mt-0.5 shrink-0 sm:absolute sm:right-full sm:top-0.5 sm:mr-3 sm:mt-0">
          <AgentAvatar
            variant={ui.motion.orb_style}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={28}
          />
        </div>
      )}

      <div
        className={cn(
          'min-w-0 w-full flex-1 transition-colors',
          ui.layout.chat_layout === 'bubble_split' &&
            'rounded-2xl border border-[var(--border)] bg-[var(--surface)]/80 p-4',
          ui.layout.chat_layout === 'uistacks_ai_column' &&
            'rounded-[16px] border border-[var(--border)]/80 bg-[var(--surface)]/60 p-4',
          ui.layout.chat_layout === 'chatcn_conversation' &&
            'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/80 p-4',
          ASSISTANT_SURFACE_BORDER_OVERRIDE[chatSlot.assistant_surface_border || 'inherit'],
          ASSISTANT_SURFACE_BG_OVERRIDE[chatSlot.assistant_surface_bg || 'inherit'],
          ASSISTANT_SURFACE_RADIUS_OVERRIDE[chatSlot.assistant_surface_radius || 'inherit'],
        )}
      >
        {/* Meta row: Zenko + customizable model badge + optional inline skills/vault badges + quiet time */}
        <div className="mb-2 flex flex-wrap items-center gap-2 text-[12.5px]">
          <span className="font-medium text-[var(--fg)]/85">Zenko</span>
          {chatSlot.model_badge_style !== 'hidden' && (
            <span
              className={cn(
                MODEL_BADGE_CLASS[chatSlot.model_badge_style || 'bordered_chip'] ||
                  MODEL_BADGE_CLASS.bordered_chip,
                modelBadgeChrome,
              )}
            >
              {shortModel}
            </span>
          )}
          {effectiveSkillPlacement === 'header_inline' && (
            <SkillAndMemoryBadges
              inline
              kindFilter="skills"
              style={skillBadgeStyle}
              chromeClass={skillBadgeChrome}
              chips={badgeChips}
              skills={usedSkills}
              badges={vaultBadges}
              onToggleSteps={() => setStepsOpen((v) => !v)}
            />
          )}
          {effectiveMemoryPlacement === 'header_inline' && (
            <SkillAndMemoryBadges
              inline
              kindFilter="memory"
              style={memoryBadgeStyle}
              chromeClass={memoryBadgeChrome}
              chips={badgeChips}
              skills={usedSkills}
              badges={vaultBadges}
              onToggleSteps={() => setStepsOpen((v) => !v)}
            />
          )}
          {ui.widgets.show_timestamps && (
            <span className={cn('text-[11.5px] text-[var(--muted)]/75', timestampChrome)}>
              {formatTurnTimestamp(group.timestamp, chatSlot.timestamp_format)}
            </span>
          )}
        </div>

        {/* Dedicated row placement for Skill Badges & Memory/Vault Badges */}
        {(effectiveSkillPlacement === 'below_header' || effectiveMemoryPlacement === 'below_header') && (
          <div className="mb-1 flex flex-wrap items-center gap-1.5">
            {effectiveSkillPlacement === 'below_header' && (
              <SkillAndMemoryBadges
                inline
                kindFilter="skills"
                style={skillBadgeStyle}
                chromeClass={skillBadgeChrome}
                chips={badgeChips}
                skills={usedSkills}
                badges={vaultBadges}
                onToggleSteps={() => setStepsOpen((v) => !v)}
              />
            )}
            {effectiveMemoryPlacement === 'below_header' && (
              <SkillAndMemoryBadges
                inline
                kindFilter="memory"
                style={memoryBadgeStyle}
                chromeClass={memoryBadgeChrome}
                chips={badgeChips}
                skills={usedSkills}
                badges={vaultBadges}
                onToggleSteps={() => setStepsOpen((v) => !v)}
              />
            )}
          </div>
        )}

        {/* Unified Hierarchical Agent Execution Chain (Interleaved | TUI Stream | Step Cards | Compact Rail | Classic) */}
        {stepCount > 0 && chatSlot.thinking_style !== 'hidden' && (
          <AgentExecutionChain
            timeline={group.timeline}
            isLive={false}
            isRunning={false}
            summaryText={completedSummaryText}
            thoughtDurationLabel={thoughtLabel || undefined}
            thoughtDurationSeconds={thoughtSeconds}
            aggregatedThinking={group.thinking}
            aggregatedTools={normalizedTools}
            activityItems={activityItems}
            chatSlot={chatSlot}
            showThinking={ui.widgets.show_thinking}
            open={stepsOpen}
            onOpenChange={setStepsOpen}
            headerBadges={
              effectiveSkillPlacement === 'steps_row' || effectiveMemoryPlacement === 'steps_row' ? (
                <div className="inline-flex flex-wrap items-center gap-1.5">
                  {effectiveSkillPlacement === 'steps_row' && (
                    <SkillAndMemoryBadges
                      inline
                      kindFilter="skills"
                      style={skillBadgeStyle}
                      chromeClass={skillBadgeChrome}
                      chips={badgeChips}
                      skills={usedSkills}
                      badges={vaultBadges}
                      onToggleSteps={() => setStepsOpen((v) => !v)}
                    />
                  )}
                  {effectiveMemoryPlacement === 'steps_row' && (
                    <SkillAndMemoryBadges
                      inline
                      kindFilter="memory"
                      style={memoryBadgeStyle}
                      chromeClass={memoryBadgeChrome}
                      chips={badgeChips}
                      skills={usedSkills}
                      badges={vaultBadges}
                      onToggleSteps={() => setStepsOpen((v) => !v)}
                    />
                  )}
                </div>
              ) : undefined
            }
            extraSections={
              hasInlinePlan || group.brainstorms.length > 0 || group.decisions.length > 0 ? (
                <div className="flex flex-col gap-2.5">
                  {hasInlinePlan && (
                    <InlinePlanActivity
                      plan={group.plan ?? null}
                      tasks={fallbackTasks}
                      taskListStyle={chatSlot.task_list_style}
                    />
                  )}
                  {group.brainstorms.map((spec) => (
                    <InlineBrainstormActivity key={spec.id} spec={spec} />
                  ))}
                  {group.decisions.length > 0 && (
                    <div className="flex flex-col gap-2">
                      <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                        User Input ({group.decisions.length})
                      </span>
                      {group.decisions.map((dec, idx) => (
                        <AskUserReceipt key={`${group.key}-dec-${idx}`} decision={dec} />
                      ))}
                    </div>
                  )}
                </div>
              ) : undefined
            }
            onRetryTool={onRetryTool}
          />
        )}

        {/* Response Body + Message Actions (Copy + Retry + Citations + tok · cached) */}
        {displayResponseText &&
          (chatSlot.streaming_style === 'easeui_stream' ? (
            <>
              <EaseStreamingResponse
                status="complete"
                copyText={displayResponseText}
                onRetry={handleRegenerate}
                showFeedback
              >
                <MarkdownProse
                  text={displayResponseText}
                  codeBlockStyle={codeBlockStyle}
                  tableStyle={ui.surface.table_style}
                  linkHoverStyle={ui.surface.link_hover_style}
                  markdownStyle={chatSlot.markdown_style}
                  richBlocksStyle={chatSlot.rich_blocks_style}
                  chatSlot={chatSlot}
                />
              </EaseStreamingResponse>
              {(citations.length > 0 || footerExtraActions || tokenMetaNode) && (
                <div className={cn('mt-1.5 flex flex-wrap items-center gap-2.5', actionsChrome)}>
                  {footerExtraActions}
                  <CitationsDisplay
                    citations={citations}
                    style={chatSlot.citations_style}
                    chromeClass={citationsChrome}
                  />
                  {tokenMetaNode}
                </div>
              )}
            </>
          ) : chatSlot.streaming_style === 'rareui_stream' ? (
            <>
              <RareStreamingResponse
                text={displayResponseText}
                status="done"
                ink="var(--accent)"
                actions={true}
                linkHoverStyle={ui.surface.link_hover_style}
                onRetry={handleRegenerate}
              />
              {(citations.length > 0 || footerExtraActions || tokenMetaNode) && (
                <div className={cn('mt-1.5 flex flex-wrap items-center gap-2.5', actionsChrome)}>
                  {footerExtraActions}
                  <CitationsDisplay
                    citations={citations}
                    style={chatSlot.citations_style}
                    chromeClass={citationsChrome}
                  />
                  {tokenMetaNode}
                </div>
              )}
            </>
          ) : useBeuiInlineActions ? (
            <>
              <StreamingResponse
                status="complete"
                copyText={displayResponseText}
                onRetry={handleRegenerate}
                extraActions={footerExtraActions}
                sources={
                  !chatSlot.citations_style || chatSlot.citations_style === 'beui_citations'
                    ? citations
                    : []
                }
                announce={false}
                contentClassName="text-[0.94rem]"
                footerMeta={tokenMetaNode}
              >
                <MarkdownProse
                  text={displayResponseText}
                  codeBlockStyle={codeBlockStyle}
                  tableStyle={ui.surface.table_style}
                  linkHoverStyle={ui.surface.link_hover_style}
                  markdownStyle={chatSlot.markdown_style}
                  richBlocksStyle={chatSlot.rich_blocks_style}
                  chatSlot={chatSlot}
                />
              </StreamingResponse>
              {citations.length > 0 &&
                chatSlot.citations_style &&
                chatSlot.citations_style !== 'beui_citations' && (
                  <div className="mt-1.5">
                    <CitationsDisplay
                      citations={citations}
                      style={chatSlot.citations_style}
                      chromeClass={citationsChrome}
                    />
                  </div>
                )}
            </>
          ) : chatSlot.streaming_style === 'chatcn_streaming_text' ? (
            <>
              <ChatCnStreamingText streaming={false}>
                <MarkdownProse
                  text={displayResponseText}
                  codeBlockStyle={codeBlockStyle}
                  tableStyle={ui.surface.table_style}
                  linkHoverStyle={ui.surface.link_hover_style}
                  markdownStyle={chatSlot.markdown_style}
                  richBlocksStyle={chatSlot.rich_blocks_style}
                  chatSlot={chatSlot}
                />
              </ChatCnStreamingText>
              <AssistantMessageFooter
                style={actionsStyle}
                citationsStyle={chatSlot.citations_style}
                chromeClass={actionsChrome}
                citationsChromeClass={citationsChrome}
                text={displayResponseText}
                citations={citations}
                extraActions={footerExtraActions}
                tokenMeta={tokenMetaNode}
                onRegenerate={handleRegenerate}
                onToggleSteps={stepCount > 0 ? () => setStepsOpen((v) => !v) : undefined}
              />
            </>
          ) : (
            <>
              <MarkdownProse
                text={displayResponseText}
                codeBlockStyle={codeBlockStyle}
                tableStyle={ui.surface.table_style}
                linkHoverStyle={ui.surface.link_hover_style}
                markdownStyle={chatSlot.markdown_style}
                richBlocksStyle={chatSlot.rich_blocks_style}
                chatSlot={chatSlot}
              />
              <AssistantMessageFooter
                style={actionsStyle}
                citationsStyle={chatSlot.citations_style}
                chromeClass={actionsChrome}
                citationsChromeClass={citationsChrome}
                text={displayResponseText}
                citations={citations}
                extraActions={footerExtraActions}
                tokenMeta={tokenMetaNode}
                onRegenerate={handleRegenerate}
                onToggleSteps={stepCount > 0 ? () => setStepsOpen((v) => !v) : undefined}
              />
            </>
          ))}
      </div>
    </motion.div>
  )
})

function InlineBrainstormActivity({ spec }: { spec: BrainstormSpec }) {
  const stageLabel = spec.stage || (spec.selected_option_id ? 'committed' : 'exploring')
  return (
    <div className="flex flex-col gap-2 text-[12px]">
      <div className="flex flex-wrap items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
        <BrainIcon size={12} style={{ color: 'var(--accent)' }} />
        <span>Brainstorm</span>
        <span className="text-[var(--accent)]">· {stageLabel}</span>
        <span>· {spec.options.length} options</span>
      </div>
      <p className="text-[12.5px] leading-relaxed text-[var(--fg)]/85">{spec.problem}</p>
      {spec.options.length > 0 && (
        <div className="flex flex-col gap-1.5">
          {spec.options.map((opt) => {
            const isSelected = Boolean(spec.selected_option_id) && opt.id === spec.selected_option_id
            return (
              <div
                key={opt.id}
                className={cn(
                  'border-l pl-2.5 py-0.5',
                  isSelected ? 'border-[var(--accent)]' : 'border-[var(--border)]/70',
                )}
              >
                <div className="flex items-center gap-2">
                  <span className="font-medium text-[var(--fg)]/90">{opt.title}</span>
                  {isSelected && (
                    <span className="font-mono text-[10px] uppercase text-[var(--accent)]">
                      selected
                    </span>
                  )}
                  <span className="font-mono text-[10px] text-[var(--muted)]">
                    rev:{opt.reversibility} · blast:{opt.blast_radius} · safe:{opt.safety_score}/10
                  </span>
                </div>
                {opt.summary && <p className="text-[11.5px] text-[var(--muted)]">{opt.summary}</p>}
              </div>
            )
          })}
        </div>
      )}
      {spec.selection_rationale && (
        <p className="text-[11.5px] text-[var(--muted)]">
          <span className="font-medium text-[var(--fg)]/80">Rationale:</span> {spec.selection_rationale}
        </p>
      )}
      {spec.verification_plan.length > 0 && (
        <div className="font-mono text-[10.5px] text-[var(--muted)]">
          Verify: {spec.verification_plan.join(' · ')}
        </div>
      )}
    </div>
  )
}

const PLAN_STATUS_TO_TODO: Record<PlanStepStatus, TodoStatus> = {
  pending: 'pending',
  in_progress: 'active',
  completed: 'done',
  blocked: 'cancelled',
}

const TASK_STATUS_TO_TODO: Record<SessionTaskStatus, TodoStatus> = {
  pending: 'pending',
  in_progress: 'active',
  blocked: 'cancelled',
  done: 'done',
  failed: 'failed',
}

function InlinePlanActivity({
  plan,
  tasks = [],
  taskListStyle = 'aui_todo_list',
}: {
  plan: ExecutionPlan | null
  tasks?: SessionTask[]
  taskListStyle?: ComponentSlots['chat_page']['task_list_style']
}) {
  const todoItems = useMemo(() => {
    if (tasks.length > 0) {
      return tasks.map((t) => ({
        id: t.id,
        text: t.title,
        status: TASK_STATUS_TO_TODO[t.status] || 'pending',
        description:
          t.active_label ||
          (t.owner_agent
            ? `owner: ${t.owner_agent.slice(0, 12)}`
            : t.verification_cmd
              ? `verify: ${t.verification_cmd}`
              : undefined),
        reason: t.status === 'failed' ? t.notes || t.verification_evidence || undefined : undefined,
      }))
    }
    if (!plan) return []
    return plan.steps.map((step) => ({
      id: step.id,
      text: step.title,
      status: PLAN_STATUS_TO_TODO[step.status] || 'pending',
      description:
        step.depends_on.length > 0
          ? `after: ${step.depends_on.join(', ')}${step.verification ? ` · verify: ${step.verification}` : ''}`
          : step.verification
            ? `verify: ${step.verification}`
            : undefined,
    }))
  }, [plan, tasks])

  if (todoItems.length === 0) return null

  const title = plan?.goal || 'Tracked Plan'
  const activeIdx = todoItems.findIndex((i) => i.status === 'active')
  const failedIdx = todoItems.findIndex((i) => i.status === 'failed')
  const doneCount = todoItems.filter((i) => i.status === 'done').length
  const currentStep = failedIdx >= 0 ? failedIdx : activeIdx >= 0 ? activeIdx : doneCount

  const renderPlanBody = () => {
    const asSessionTasks: SessionTask[] =
      tasks.length > 0
        ? tasks
        : todoItems.map((i, idx) => ({
            id: i.id,
            session_id: '',
            title: i.text,
            description: i.description || '',
            status:
              i.status === 'done'
                ? 'done'
                : i.status === 'active'
                  ? 'in_progress'
                  : i.status === 'failed'
                    ? 'failed'
                    : 'pending',
            depends_on: [],
            priority: idx,
            created_at: '',
            updated_at: '',
          }))

    switch (taskListStyle) {
      case 'chatcn_plan':
        return (
          <ChatCnPlan
            title={title}
            steps={todoItems.map((i) => ({
              id: i.id,
              label: i.text,
              status:
                i.status === 'done'
                  ? 'done'
                  : i.status === 'failed'
                    ? 'failed'
                    : i.status === 'active'
                      ? 'active'
                      : 'pending',
              detail: i.description,
            }))}
          />
        )
      case 'chatcn_todo_list':
        return (
          <ChatCnTodoList
            title={title}
            steps={todoItems.map((i) => ({
              id: i.id,
              label: i.text,
              status:
                i.status === 'done'
                  ? 'done'
                  : i.status === 'failed'
                    ? 'failed'
                    : i.status === 'active'
                      ? 'active'
                      : 'pending',
              detail: i.description,
            }))}
          />
        )
      case 'chatcn_task':
        return (
          <div className="flex flex-col gap-1.5">
            {todoItems.map((i, idx) => (
              <ChatCnTask
                key={i.id}
                index={idx}
                step={{
                  id: i.id,
                  label: i.text,
                  status:
                    i.status === 'done'
                      ? 'done'
                      : i.status === 'failed'
                        ? 'failed'
                        : i.status === 'active'
                          ? 'active'
                          : 'pending',
                  detail: i.description,
                }}
              />
            ))}
          </div>
        )
      case 'uistacks_plan_card':
        return <UiStacksPlanCard title={title} tasks={asSessionTasks} />
      case 'uistacks_checks_list':
        return <UiStacksChecksList title={title} tasks={asSessionTasks} />
      case 'interior_task_steps':
        return (
          <InteriorTaskSteps
            title={title}
            current={currentStep}
            failed={failedIdx >= 0}
            steps={todoItems.map((i) => ({
              id: i.id,
              label: i.text,
              meta: i.description,
              status:
                i.status === 'done'
                  ? 'done'
                  : i.status === 'active'
                    ? 'active'
                    : i.status === 'failed'
                      ? 'error'
                      : 'pending',
            }))}
          />
        )
      case 'dissolve_task_check':
        return <DissolveTaskList title={title} items={todoItems} />
      case 'kobra_task_list':
        return <KobraTaskList title={title} items={todoItems} />
      case 'kobra_plan_card':
        return <KobraPlanCard goal={title} items={todoItems} />
      default:
        return <TodoList title={title} className="max-w-none" items={todoItems} />
    }
  }

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
        <ListChecks size={12} style={{ color: 'var(--accent)' }} />
        <span>Plan &amp; Todos</span>
      </div>
      {renderPlanBody()}
    </div>
  )
}

function LiveAssistantTurn({
  persistedGroup,
  sessionTasks = [],
  liveOrchestrator,
  liveThinking,
  liveText,
  liveTools,
  liveTimeline = [],
  isRunning,
  turnStartedAt,
  activeModel,
  ui,
}: {
  persistedGroup: AssistantGroup | null
  sessionTasks?: SessionTask[]
  liveOrchestrator: OrchestratorStatus | null
  liveThinking: string
  liveText: string
  liveTools: LiveToolItem[]
  liveTimeline?: ExecutionTimelineEntry[]
  isRunning: boolean
  turnStartedAt: number | null
  activeModel: string
  ui: UiCustomization
}) {
  const [liveOpen, setLiveOpen] = useState(
    () => ui.components.chat_page.chain_auto_expand_live !== false,
  )
  const mountMsRef = useRef<number>(Date.now())
  const [nowMs, setNowMs] = useState<number>(() => Date.now())

  useEffect(() => {
    if (!isRunning) return
    setNowMs(Date.now())
    const id = window.setInterval(() => setNowMs(Date.now()), 1000)
    return () => window.clearInterval(id)
  }, [isRunning])

  const chatSlot = ui.components.chat_page

  const effectiveModel = liveOrchestrator?.model || persistedGroup?.model || activeModel
  const shortModel = effectiveModel.includes('/')
    ? effectiveModel.split('/').pop()
    : effectiveModel

  const mergedThinking = useMemo(() => {
    const a = persistedGroup?.thinking?.trim() || ''
    const b = liveThinking.trim()
    if (!a) return liveThinking
    if (!b) return persistedGroup?.thinking || ''
    if (a.endsWith(b)) return persistedGroup?.thinking || ''
    return `${persistedGroup?.thinking}\n\n${liveThinking}`
  }, [persistedGroup?.thinking, liveThinking])

  const mergedText = useMemo(() => {
    const useFinalOnly =
      chatSlot.execution_flow_mode !== 'grouped_legacy' &&
      chatSlot.show_intermediate_notes !== false
    const a = useFinalOnly
      ? persistedGroup?.finalText?.trim() || ''
      : persistedGroup?.text?.trim() || ''
    const b = liveText.trim()
    if (!a) return liveText
    if (!b) return a
    if (a.endsWith(b)) return a
    return `${a}\n\n${liveText}`
  }, [
    persistedGroup?.finalText,
    persistedGroup?.text,
    liveText,
    chatSlot.execution_flow_mode,
    chatSlot.show_intermediate_notes,
  ])

  const mergedTools = useMemo<LiveToolItem[]>(() => {
    const out: LiveToolItem[] = []
    const seen = new Set<string>()
    if (persistedGroup) {
      persistedGroup.tools.forEach((t, idx) => {
        const id = t.call_id || `persisted-${persistedGroup.key}-${idx}`
        seen.add(id)
        out.push({
          call_id: id,
          tool_name: t.name,
          args_preview: t.args_preview || '',
          raw_args: t.raw_args,
          status: t.is_error ? 'error' : 'ok',
          duration_ms: t.duration_ms,
          diff: t.diff,
          output_preview: t.content,
        })
      })
    }
    for (const t of liveTools) {
      if (t.call_id && seen.has(t.call_id)) continue
      if (t.call_id) seen.add(t.call_id)
      out.push(t)
    }
    return out
  }, [persistedGroup, liveTools])

  const startedMs = useMemo(() => {
    if (persistedGroup?.startedAt) {
      const parsed = Date.parse(persistedGroup.startedAt)
      if (Number.isFinite(parsed)) return parsed
    }
    return turnStartedAt ?? mountMsRef.current
  }, [persistedGroup?.startedAt, turnStartedAt])

  const elapsedMs = Math.max(1000, nowMs - startedMs)
  const elapsedLabel = formatDurationSeconds(elapsedMs)

  const liveActivityItems = useMemo<AgentActivityItem[]>(() => {
    const items: AgentActivityItem[] = []
    if (liveOrchestrator) {
      items.push({
        id: 'live-orch',
        type: 'step',
        status: 'active',
        label: `${liveOrchestrator.tier} · ${liveOrchestrator.stage}`,
        meta: liveOrchestrator.detail || undefined,
      })
    }
    for (const t of mergedTools) {
      const delta = countDiffDelta(t.diff)
      items.push({
        id: t.call_id,
        type: 'tool',
        action: classifyActivityAction(t.tool_name),
        target: `${t.tool_name}${t.args_preview ? ` (${t.args_preview.slice(0, 56)})` : ''}${
          t.status === 'running'
            ? ' · running'
            : t.duration_ms !== undefined
              ? ` · ${t.duration_ms}ms`
              : ''
        }`,
        ...delta,
      })
    }
    return items
  }, [liveOrchestrator, mergedTools])

  const runningTool = mergedTools.find((t) => t.status === 'running')
  const liveTodoTag = useMemo(() => {
    const total = sessionTasks.length > 0 ? sessionTasks.length : (persistedGroup?.plan?.steps.length ?? 0)
    if (total === 0) return ''
    const done =
      sessionTasks.length > 0
        ? sessionTasks.filter((t) => t.status === 'done').length
        : (persistedGroup?.plan?.steps.filter((s) => s.status === 'completed').length ?? 0)
    return ` · ${done}/${total} todos`
  }, [sessionTasks, persistedGroup?.plan])
  const liveStatusText = useMemo(() => {
    if (runningTool) return `Running ${runningTool.tool_name}...${liveTodoTag}`
    if (liveText) {
      return `Writing response · ${mergedTools.length} ${mergedTools.length === 1 ? 'tool' : 'tools'}${liveTodoTag}`
    }
    if (mergedThinking) return `Thinking...${liveTodoTag}`
    if (liveOrchestrator?.stage) return `${liveOrchestrator.stage}...${liveTodoTag}`
    return `Thinking...${liveTodoTag}`
  }, [runningTool, liveText, mergedTools.length, mergedThinking, liveOrchestrator?.stage, liveTodoTag])

  const hasLivePlan = Boolean(persistedGroup?.plan) || sessionTasks.length > 0
  const liveBrainstorms = persistedGroup?.brainstorms || []
  const liveDecisions = persistedGroup?.decisions || []
  const { chips: liveBadgeChips, skills: liveUsedSkills, badges: liveVaultBadges } = useMemo(
    () =>
      extractMemoryAndSkillChips(
        mergedTools.map((t) => ({
          name: t.tool_name,
          args_preview: t.args_preview,
          raw_args: t.raw_args,
          content: t.output_preview,
          is_error: t.status === 'error',
        })),
      ),
    [mergedTools],
  )
  const liveSkillBadgeStyle = chatSlot.skill_badge_style || 'aui_memory_chips'
  const liveSkillBadgePlacement =
    (chatSlot.skill_badge_placement || 'header_inline') === 'steps_row' &&
    chatSlot.thinking_style === 'hidden'
      ? 'below_header'
      : chatSlot.skill_badge_placement || 'header_inline'
  const liveMemoryBadgeStyle =
    !chatSlot.memory_badge_style || chatSlot.memory_badge_style === 'inherit'
      ? liveSkillBadgeStyle
      : chatSlot.memory_badge_style
  const liveMemoryBadgePlacementRaw =
    !chatSlot.memory_badge_placement || chatSlot.memory_badge_placement === 'inherit'
      ? liveSkillBadgePlacement
      : chatSlot.memory_badge_placement
  const liveMemoryBadgePlacement =
    liveMemoryBadgePlacementRaw === 'steps_row' && chatSlot.thinking_style === 'hidden'
      ? 'below_header'
      : liveMemoryBadgePlacementRaw
  const liveModelBadgeChrome = resolveComponentChrome(chatSlot, 'model_badge', {
    padIfStyled: 'px-2 py-0.5',
    radiusClass: 'rounded-md',
  })
  const liveSkillBadgeChrome = resolveComponentChrome(chatSlot, 'skill_badges', {
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const liveMemoryBadgeChrome = resolveComponentChrome(chatSlot, 'memory_badges', {
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const mergedTimeline = useMemo<ExecutionTimelineEntry[]>(() => {
    const out: ExecutionTimelineEntry[] = []
    const seenToolIds = new Set<string>()
    const seenThoughtTexts = new Set<string>()
    const seenNoteTexts = new Set<string>()

    if (persistedGroup?.timeline) {
      for (const entry of persistedGroup.timeline) {
        if (entry.kind === 'tools') {
          const batch = entry.tools.map((t) => {
            seenToolIds.add(t.id)
            return t
          })
          if (batch.length > 0) out.push({ ...entry, tools: batch })
        } else if (entry.kind === 'thinking') {
          seenThoughtTexts.add(entry.text.trim())
          out.push(entry)
        } else if (entry.kind === 'note') {
          seenNoteTexts.add(entry.text.trim())
          out.push(entry)
        }
      }
    }

    for (const entry of liveTimeline) {
      if (entry.kind === 'tools') {
        const fresh = entry.tools.filter((t) => !seenToolIds.has(t.id))
        fresh.forEach((t) => seenToolIds.add(t.id))
        if (fresh.length > 0) {
          const prev = out[out.length - 1]
          if (prev && prev.kind === 'tools') {
            prev.tools = [...prev.tools, ...fresh]
          } else {
            out.push({ ...entry, tools: fresh })
          }
        }
      } else if (entry.kind === 'thinking') {
        const trimmed = entry.text.trim()
        if (!trimmed || seenThoughtTexts.has(trimmed)) continue
        out.push(entry)
      } else if (entry.kind === 'note') {
        const trimmed = entry.text.trim()
        if (!trimmed || seenNoteTexts.has(trimmed)) continue
        out.push(entry)
      }
    }

    if (out.length === 0) {
      if (mergedThinking.trim()) {
        out.push({
          id: 'live-think-fallback',
          kind: 'thinking',
          text: mergedThinking,
          active: isRunning && !liveText && !mergedTools.some((t) => t.status === 'running'),
        })
      }
      if (mergedTools.length > 0) {
        out.push({
          id: 'live-tools-fallback',
          kind: 'tools',
          tools: mergedTools.map((t) => ({
            id: t.call_id,
            name: t.tool_name,
            args_preview: t.args_preview,
            status: t.status,
            duration_ms: t.duration_ms,
            diff: t.diff,
            content: t.output_preview || '',
          })),
        })
      }
    }

    return out
  }, [persistedGroup?.timeline, liveTimeline, mergedThinking, mergedTools, isRunning, liveText])

  const liveNormalizedTools = useMemo<NormalizedToolStep[]>(
    () =>
      mergedTools.map((t) => ({
        id: t.call_id,
        name: t.tool_name,
        args_preview: t.args_preview,
        status: t.status,
        duration_ms: t.duration_ms,
        diff: t.diff,
        content: t.output_preview || '',
      })),
    [mergedTools],
  )

  const hasWorkDetails =
    mergedTimeline.length > 0 ||
    Boolean(ui.widgets.show_thinking && mergedThinking) ||
    hasLivePlan ||
    liveBrainstorms.length > 0 ||
    liveDecisions.length > 0 ||
    mergedTools.length > 0 ||
    liveActivityItems.length > 0

  return (
    <div data-slot="message" data-from="assistant" className="relative flex items-start gap-3 sm:block">
      {chatSlot.show_avatars && ui.motion.orb_style !== 'hidden' && (
        <div className="mt-0.5 shrink-0 sm:absolute sm:right-full sm:top-0.5 sm:mr-3 sm:mt-0">
          <AgentAvatar
            variant={ui.motion.orb_style}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={28}
            status="running"
          />
        </div>
      )}
      <div
        className={cn(
          'min-w-0 w-full flex-1 transition-colors',
          ui.layout.chat_layout === 'bubble_split' &&
            'rounded-2xl border border-[var(--border)] bg-[var(--surface)]/80 p-4',
          ui.layout.chat_layout === 'uistacks_ai_column' &&
            'rounded-[16px] border border-[var(--border)]/80 bg-[var(--surface)]/60 p-4',
          ui.layout.chat_layout === 'chatcn_conversation' &&
            'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/80 p-4',
          ASSISTANT_SURFACE_BORDER_OVERRIDE[chatSlot.assistant_surface_border || 'inherit'],
          ASSISTANT_SURFACE_BG_OVERRIDE[chatSlot.assistant_surface_bg || 'inherit'],
          ASSISTANT_SURFACE_RADIUS_OVERRIDE[chatSlot.assistant_surface_radius || 'inherit'],
        )}
      >
        {/* Single Unified Zenko Header */}
        <div className="mb-2 flex flex-wrap items-center gap-2 text-[12.5px]">
          <span className="font-medium text-[var(--fg)]/85">Zenko</span>
          {chatSlot.model_badge_style !== 'hidden' && (
            <span
              className={cn(
                MODEL_BADGE_CLASS[chatSlot.model_badge_style || 'bordered_chip'] ||
                  MODEL_BADGE_CLASS.bordered_chip,
                liveModelBadgeChrome,
              )}
            >
              {shortModel}
            </span>
          )}
          {liveSkillBadgePlacement === 'header_inline' && (
            <SkillAndMemoryBadges
              inline
              kindFilter="skills"
              style={liveSkillBadgeStyle}
              chromeClass={liveSkillBadgeChrome}
              chips={liveBadgeChips}
              skills={liveUsedSkills}
              badges={liveVaultBadges}
              onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
            />
          )}
          {liveMemoryBadgePlacement === 'header_inline' && (
            <SkillAndMemoryBadges
              inline
              kindFilter="memory"
              style={liveMemoryBadgeStyle}
              chromeClass={liveMemoryBadgeChrome}
              chips={liveBadgeChips}
              skills={liveUsedSkills}
              badges={liveVaultBadges}
              onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
            />
          )}
          {liveOrchestrator && (
            <span className="rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
              {liveOrchestrator.tier} · {liveOrchestrator.stage}
            </span>
          )}
        </div>

        {(liveSkillBadgePlacement === 'below_header' || liveMemoryBadgePlacement === 'below_header') && (
          <div className="mb-1 flex flex-wrap items-center gap-1.5">
            {liveSkillBadgePlacement === 'below_header' && (
              <SkillAndMemoryBadges
                inline
                kindFilter="skills"
                style={liveSkillBadgeStyle}
                chromeClass={liveSkillBadgeChrome}
                chips={liveBadgeChips}
                skills={liveUsedSkills}
                badges={liveVaultBadges}
                onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
              />
            )}
            {liveMemoryBadgePlacement === 'below_header' && (
              <SkillAndMemoryBadges
                inline
                kindFilter="memory"
                style={liveMemoryBadgeStyle}
                chromeClass={liveMemoryBadgeChrome}
                chips={liveBadgeChips}
                skills={liveUsedSkills}
                badges={liveVaultBadges}
                onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
              />
            )}
          </div>
        )}

        {/* Unified Live Hierarchical Execution Chain (Thinking Animation -> Thoughts -> Tools -> Interim Commentary) */}
        {chatSlot.thinking_style !== 'hidden' && (
          <AgentExecutionChain
            timeline={mergedTimeline}
            isLive={true}
            isRunning={isRunning}
            liveStatusText={liveStatusText}
            elapsedLabel={elapsedLabel}
            summaryText={liveStatusText}
            thoughtDurationLabel={elapsedLabel}
            aggregatedThinking={mergedThinking}
            aggregatedTools={liveNormalizedTools}
            activityItems={liveActivityItems}
            chatSlot={chatSlot}
            showThinking={ui.widgets.show_thinking}
            open={liveOpen}
            onOpenChange={setLiveOpen}
            headerBadges={
              liveSkillBadgePlacement === 'steps_row' || liveMemoryBadgePlacement === 'steps_row' ? (
                <div className="inline-flex flex-wrap items-center gap-1.5">
                  {liveSkillBadgePlacement === 'steps_row' && (
                    <SkillAndMemoryBadges
                      inline
                      kindFilter="skills"
                      style={liveSkillBadgeStyle}
                      chromeClass={liveSkillBadgeChrome}
                      chips={liveBadgeChips}
                      skills={liveUsedSkills}
                      badges={liveVaultBadges}
                      onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
                    />
                  )}
                  {liveMemoryBadgePlacement === 'steps_row' && (
                    <SkillAndMemoryBadges
                      inline
                      kindFilter="memory"
                      style={liveMemoryBadgeStyle}
                      chromeClass={liveMemoryBadgeChrome}
                      chips={liveBadgeChips}
                      skills={liveUsedSkills}
                      badges={liveVaultBadges}
                      onToggleSteps={() => hasWorkDetails && setLiveOpen((v) => !v)}
                    />
                  )}
                </div>
              ) : undefined
            }
            extraSections={
              hasLivePlan || liveBrainstorms.length > 0 || liveDecisions.length > 0 ? (
                <div className="flex flex-col gap-2.5">
                  {hasLivePlan && (
                    <InlinePlanActivity
                      plan={persistedGroup?.plan ?? null}
                      tasks={sessionTasks}
                      taskListStyle={chatSlot.task_list_style}
                    />
                  )}
                  {liveBrainstorms.map((spec) => (
                    <InlineBrainstormActivity key={spec.id} spec={spec} />
                  ))}
                  {liveDecisions.length > 0 && (
                    <div className="flex flex-col gap-2">
                      <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                        User Input ({liveDecisions.length})
                      </span>
                      {liveDecisions.map((dec, idx) => (
                        <AskUserReceipt key={`live-dec-${idx}`} decision={dec} />
                      ))}
                    </div>
                  )}
                </div>
              ) : undefined
            }
          />
        )}

        {/* Live Streaming Response Words (ChatCN | Interior | Kobra | Transitions | StreamingText | BeUI | EaseUI | RareUI | Editorial) */}
        {mergedText &&
          (chatSlot.streaming_style === 'chatcn_streaming_text' ? (
            <ChatCnStreamingText streaming={isRunning}>
              <MarkdownProse
                text={mergedText}
                codeBlockStyle={chatSlot.code_block_style || 'aui_code_runner'}
                tableStyle={ui.surface.table_style}
                linkHoverStyle={ui.surface.link_hover_style}
                markdownStyle={chatSlot.markdown_style}
                richBlocksStyle={chatSlot.rich_blocks_style}
                chatSlot={chatSlot}
              />
            </ChatCnStreamingText>
          ) : chatSlot.streaming_style === 'interior_stream' ? (
            <InteriorStreamingText
              text={mergedText}
              liveAppend={true}
              tokensPerSecond={34}
              showSkip={false}
            />
          ) : chatSlot.streaming_style === 'kobra_stream' ? (
            <KobraStreamingText text={mergedText} streaming={isRunning} />
          ) : chatSlot.streaming_style === 'transitions_stream' ? (
            <TransitionsStreamingText text={mergedText} streaming={isRunning} />
          ) : chatSlot.streaming_style === 'aui_streaming_text' ? (
            (() => {
              const { segments, wordCount } = splitIntoStreamingSegments(mergedText)
              return (
                <StreamingText
                  segments={segments}
                  count={wordCount}
                  streaming={isRunning}
                />
              )
            })()
          ) : chatSlot.streaming_style === 'easeui_stream' ? (
            <EaseStreamingResponse status={isRunning ? 'streaming' : 'complete'}>
              <MarkdownProse
                text={mergedText}
                codeBlockStyle={chatSlot.code_block_style || 'aui_code_runner'}
                tableStyle={ui.surface.table_style}
                linkHoverStyle={ui.surface.link_hover_style}
                markdownStyle={chatSlot.markdown_style}
                richBlocksStyle={chatSlot.rich_blocks_style}
                chatSlot={chatSlot}
              />
            </EaseStreamingResponse>
          ) : chatSlot.streaming_style === 'rareui_stream' ? (
            <RareStreamingResponse
              text={mergedText}
              status={isRunning ? 'streaming' : 'done'}
              ink="var(--accent)"
              actions={false}
              linkHoverStyle={ui.surface.link_hover_style}
            />
          ) : chatSlot.streaming_style === 'beui_stream' ? (
            <StreamingResponse status="streaming" announce={false} showActions={false}>
              <MarkdownProse
                text={mergedText}
                codeBlockStyle={chatSlot.code_block_style || 'aui_code_runner'}
                tableStyle={ui.surface.table_style}
                linkHoverStyle={ui.surface.link_hover_style}
                markdownStyle={chatSlot.markdown_style}
                richBlocksStyle={chatSlot.rich_blocks_style}
                chatSlot={chatSlot}
              />
            </StreamingResponse>
          ) : (
            <MarkdownProse
              text={mergedText}
              codeBlockStyle={chatSlot.code_block_style || 'aui_code_runner'}
              tableStyle={ui.surface.table_style}
              linkHoverStyle={ui.surface.link_hover_style}
              markdownStyle={chatSlot.markdown_style}
              richBlocksStyle={chatSlot.rich_blocks_style}
              chatSlot={chatSlot}
            />
          ))}
      </div>
    </div>
  )
}

function UserMessageCopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)
  const handleCopy = () => {
    navigator.clipboard?.writeText(text).catch(() => {})
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1500)
  }
  return (
    <button
      type="button"
      onClick={handleCopy}
      aria-label={copied ? 'Copied prompt' : 'Copy prompt'}
      className="inline-flex cursor-pointer items-center gap-1 transition-colors hover:text-[var(--fg)]"
    >
      {copied ? (
        <>
          <Check size={11.5} style={{ color: 'var(--accent)' }} />
          <span className="text-[var(--fg)]">Copied</span>
        </>
      ) : (
        <>
          <Copy size={11.5} />
          <span>Copy</span>
        </>
      )}
    </button>
  )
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
  onInjectPrompt,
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
  const bottomRef = useRef<HTMLDivElement>(null)
  const streamContainerRef = useRef<HTMLDivElement>(null)
  const [showJumpToLatest, setShowJumpToLatest] = useState(false)
  const blocks = useMemo(() => groupEvents(events), [events])
  const chatSlot = ui.components.chat_page
  const scrollerStyle = chatSlot.scroller_style || 'beui_rail'
  const welcomeLayout = chatSlot.welcome_layout || 'centered_composer'
  const welcomeStarterStyle = chatSlot.welcome_starter_style || 'minimal_chips'
  const welcomeShowGlow = Boolean(chatSlot.welcome_show_glow)
  const turnSpacingClass = TURN_SPACING_CLASS[chatSlot.turn_spacing || 'balanced'] || TURN_SPACING_CLASS.balanced
  const showUserLabel = Boolean(chatSlot.show_user_label)

  // Observe bottom sentinel for floating Jump-to-Latest pill when scrolled up
  useEffect(() => {
    const sentinel = bottomRef.current
    if (!sentinel || typeof IntersectionObserver === 'undefined') return
    const obs = new IntersectionObserver(
      (entries) => {
        const entry = entries[0]
        setShowJumpToLatest(Boolean(entry && !entry.isIntersecting && blocks.length > 0))
      },
      { threshold: 0.1 },
    )
    obs.observe(sentinel)
    return () => obs.disconnect()
  }, [blocks.length])

  // Keyboard ergonomics: Alt+ArrowUp/Down jump between user turns, Cmd/Ctrl+Shift+C copies latest reply
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
        const root = streamContainerRef.current
        if (!root) return
        const nodes = Array.from(root.querySelectorAll<HTMLElement>('[data-slot="message"][data-from="user"]'))
        if (nodes.length === 0) return
        e.preventDefault()
        const midY = window.innerHeight * 0.4
        let target: HTMLElement | undefined
        if (e.key === 'ArrowUp') {
          target = [...nodes].reverse().find((el) => el.getBoundingClientRect().top < midY - 24) || nodes[0]
        } else {
          target = nodes.find((el) => el.getBoundingClientRect().top > midY + 24) || nodes[nodes.length - 1]
        }
        target?.scrollIntoView({ behavior: 'smooth', block: 'center' })
      } else if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === 'c') {
        const lastAssistant = [...blocks].reverse().find((b) => b.kind === 'assistant')
        if (lastAssistant && lastAssistant.kind === 'assistant') {
          const text = lastAssistant.group.finalText || lastAssistant.group.text
          if (text) {
            e.preventDefault()
            navigator.clipboard?.writeText(text).catch(() => {})
          }
        }
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [blocks])

  // Unified single-turn merge: if the session is actively running and earlier iterations
  // of THIS turn were already persisted into SQLite, merge that trailing assistant block
  // into LiveAssistantTurn so we NEVER render duplicate Zenko headers for one prompt —
  // while guarding against stealing a previous completed turn before the new user prompt lands!
  const hasLiveTurn = isRunning || Boolean(liveText || liveThinking || liveTools.length > 0)
  const lastBlock = blocks[blocks.length - 1]
  const lastAssistantStartedMs =
    lastBlock?.kind === 'assistant' && lastBlock.group.startedAt
      ? Date.parse(lastBlock.group.startedAt)
      : NaN
  const belongsToCurrentTurn =
    !turnStartedAt ||
    !Number.isFinite(lastAssistantStartedMs) ||
    lastAssistantStartedMs >= turnStartedAt - 1500
  const mergeLastIntoLive =
    hasLiveTurn && lastBlock?.kind === 'assistant' && belongsToCurrentTurn
  const historicalBlocks = mergeLastIntoLive ? blocks.slice(0, -1) : blocks
  const activePersistedGroup = mergeLastIntoLive ? lastBlock.group : null

  // Only manual-scroll when using CompactScrollArea fallback (BeUI MessageScroller manages followOutput natively!)
  useEffect(() => {
    if (scrollerStyle === 'beui_rail' || scrollerStyle === 'beui_scroller') return
    bottomRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' })
  }, [scrollerStyle, events.length, liveText, liveThinking, liveTools.length, pendingApprovals.length])

  const widthClass = CHAT_WIDTH_CLASS[chatSlot.content_width] || CHAT_WIDTH_CLASS.balanced
  const userBubbleChromeOverride = cn(
    resolveBorderClass(chatSlot.user_bubble_border),
    resolveBgClass(chatSlot.user_bubble_bg),
  )
  const userBubbleClass = cn(
    USER_BUBBLE_CLASS[chatSlot.user_bubble] || USER_BUBBLE_CLASS.soft_card,
    userBubbleChromeOverride,
  )
  const userTimestampChrome = resolveComponentChrome(chatSlot, 'timestamps', {
    padIfStyled: 'px-1.5 py-0.5',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const dayDividerChrome = resolveComponentChrome(chatSlot, 'day_dividers', {
    padIfStyled: 'px-2.5 py-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })

  const renderWelcomeStarters = () => {
    if (welcomeStarterStyle === 'hidden') return null
    if (welcomeStarterStyle === 'minimal_chips') {
      return (
        <div className="flex w-full flex-wrap items-center justify-center gap-2">
          {WELCOME_STARTERS.map((starter) => {
            const IconComp = starter.icon
            return (
              <button
                key={starter.id}
                type="button"
                onClick={() => onQuickPrompt(starter.prompt)}
                className="group inline-flex cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-1.5 text-[12.5px] text-[var(--fg)]/88 transition-all hover:border-[var(--accent)]/60 hover:bg-[var(--card)]"
              >
                <IconComp size={13} className="text-[var(--muted)] transition-colors group-hover:text-[var(--accent)]" />
                <span>{starter.title}</span>
              </button>
            )
          })}
        </div>
      )
    }
    if (welcomeStarterStyle === 'prompt_list') {
      return (
        <div className="flex w-full max-w-lg flex-col divide-y divide-[var(--border)]/60 rounded-[var(--radius)] border border-[var(--border)]/75 bg-[var(--surface)]/55 text-left">
          {WELCOME_STARTERS.map((starter) => {
            const IconComp = starter.icon
            return (
              <button
                key={starter.id}
                type="button"
                onClick={() => onQuickPrompt(starter.prompt)}
                className="group flex cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/75"
              >
                <span className="inline-flex min-w-0 items-center gap-2.5">
                  <IconComp size={13.5} className="shrink-0 text-[var(--muted)] group-hover:text-[var(--accent)]" />
                  <span className="truncate text-[13px] font-medium text-[var(--fg)]/90">
                    {starter.prompt}
                  </span>
                </span>
                <ArrowUpRight size={13} className="shrink-0 text-[var(--muted)]/50 group-hover:text-[var(--accent)]" />
              </button>
            )
          })}
        </div>
      )
    }
    return (
      <div className="grid w-full grid-cols-1 gap-2.5 text-left sm:grid-cols-3">
        {WELCOME_STARTERS.map((starter) => {
          const IconComp = starter.icon
          return (
            <button
              key={starter.id}
              type="button"
              onClick={() => onQuickPrompt(starter.prompt)}
              className="group flex cursor-pointer flex-col gap-2 rounded-xl border border-[var(--border)]/80 bg-[var(--surface)]/55 px-4 py-3.5 text-left transition-all duration-150 hover:-translate-y-0.5 hover:border-[var(--accent)]/65 hover:bg-[var(--card)]/85"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--card)] text-[var(--muted)] transition-colors group-hover:text-[var(--accent)]">
                  <IconComp size={14} />
                </span>
                <ArrowUpRight
                  size={13}
                  className="text-[var(--muted)]/40 transition-all group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-[var(--accent)]"
                />
              </div>
              <div className="flex flex-col gap-0.5">
                <span className="text-[13px] font-medium text-[var(--fg)]">
                  {starter.title}
                </span>
                <span className="text-[11.5px] leading-snug text-[var(--muted)]">
                  {starter.subtitle}
                </span>
              </div>
            </button>
          )
        })}
      </div>
    )
  }

  const streamContent = (
    <div
      ref={streamContainerRef}
      className={cn(
        'mx-auto flex w-full flex-col',
        turnSpacingClass,
        widthClass,
        ui.layout.chat_layout === 'terminal_stream' && 'font-mono',
        blocks.length === 0 && !isRunning && welcomeLayout === 'centered_composer' && 'min-h-full justify-center',
      )}
    >
      {blocks.length === 0 && !isRunning && (
        <motion.div
          initial={{ opacity: 0, y: 10 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.28, ease: EASE_OUT }}
          className={cn(
            'mx-auto flex w-full flex-col items-center text-center',
            welcomeLayout === 'centered_composer'
              ? 'max-w-[740px] py-10'
              : welcomeLayout === 'compact_greeting'
                ? 'max-w-[660px] py-12'
                : welcomeLayout === 'minimal_blank'
                  ? 'max-w-[540px] py-20'
                  : 'max-w-[660px] py-20',
          )}
        >
          {welcomeLayout !== 'minimal_blank' && (
            <div className={cn('relative flex items-center justify-center', welcomeLayout === 'compact_greeting' ? 'mb-3.5' : 'mb-5')}>
              {welcomeShowGlow && (
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute h-28 w-28 rounded-full blur-2xl"
                  style={{
                    background: 'radial-gradient(circle, color-mix(in srgb, var(--accent) 26%, transparent) 0%, transparent 72%)',
                  }}
                />
              )}
              <AgentAvatar
                variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
                frame={chatSlot.agent_avatar_frame || 'squircle'}
                icons={ui.icons}
                size={welcomeLayout === 'compact_greeting' ? 44 : 56}
                className={cn(
                  'relative',
                  (chatSlot.agent_avatar_frame || 'squircle') !== 'bare' &&
                    'shadow-[0_10px_28px_rgba(0,0,0,0.28)]',
                )}
              />
            </div>
          )}

          {welcomeLayout !== 'minimal_blank' ? (
            <>
              <h1
                className={cn(
                  'font-semibold tracking-[-0.035em] text-[var(--fg)]',
                  welcomeLayout === 'compact_greeting'
                    ? 'mb-1.5 text-[21px] sm:text-[23px]'
                    : 'mb-2 text-[25px] sm:text-[28px]',
                )}
                style={{ fontFamily: 'var(--font-display)' }}
              >
                What should Zenko work on?
              </h1>
              {welcomeLayout !== 'compact_greeting' && (
                <p className="mb-6 max-w-xl text-[13.5px] text-[var(--muted)]">
                  Autonomous local-first engineering — always on, always yours.
                </p>
              )}
            </>
          ) : (
            <p className="mb-6 font-mono text-[12px] text-[var(--muted)]/80">
              Ready — ask anything or run a task.
            </p>
          )}

          {!setupCompleted && (
            <div className="mb-6 w-full max-w-md text-left">
              {ui.surface.alert_style === 'easeui_alert' ? (
                <EaseAlert variant="warning">
                  <div className="flex flex-1 flex-col gap-2">
                    <div>
                      <EaseAlertTitle>Connect a provider to get started</EaseAlertTitle>
                      <EaseAlertDescription>
                        Add your OpenRouter, MiniMax, Ollama, or Telegram credentials in Setup.
                      </EaseAlertDescription>
                    </div>
                    <button
                      type="button"
                      onClick={onOpenSetup}
                      className="z-btn z-btn-primary z-btn-sm w-fit"
                    >
                      Configure Providers &amp; Telegram
                    </button>
                  </div>
                </EaseAlert>
              ) : ui.surface.alert_style !== 'compact' ? (
                <Alert variant="info">
                  <AlertIcon />
                  <AlertContent>
                    <AlertTitle>Connect a provider to get started</AlertTitle>
                    <AlertDescription>
                      Add your OpenRouter, MiniMax, Ollama, or Telegram credentials in Setup.
                    </AlertDescription>
                    <AlertAction>
                      <button
                        type="button"
                        onClick={onOpenSetup}
                        className="z-btn z-btn-primary z-btn-sm"
                      >
                        Configure Providers & Telegram
                      </button>
                    </AlertAction>
                  </AlertContent>
                </Alert>
              ) : (
                <button
                  type="button"
                  onClick={onOpenSetup}
                  className="z-btn z-btn-primary w-full px-4 py-2.5 text-[13px]"
                >
                  Configure OpenRouter & Telegram
                </button>
              )}
            </div>
          )}

          {welcomeLayout === 'centered_composer' && centeredComposer && (
            <div className="mb-5 w-full text-left">{centeredComposer}</div>
          )}

          {renderWelcomeStarters()}
        </motion.div>
      )}

      {(() => {
        const showDays = chatSlot.show_day_separators !== false
        let prevDay = ''
        let prevUserPrompt = ''
        let prevUserParentId: string | null | undefined = undefined
        let lastAssistantIdx = -1
        historicalBlocks.forEach((b, i) => {
          if (b.kind === 'assistant') lastAssistantIdx = i
        })

        return historicalBlocks.map((block, blockIdx) => {
          const blockIso =
            block.kind === 'user'
              ? block.event.created_at
              : block.kind === 'assistant'
                ? block.group.startedAt
                : undefined
          const dayLabel = showDays && blockIso ? formatDayBucket(blockIso) : ''
          const renderDay = Boolean(dayLabel && dayLabel !== prevDay)
          if (dayLabel) prevDay = dayLabel

          const dividerStyle = chatSlot.divider_style || 'classic_line'
          const dayNode = renderDay ? (
            <div key={`day-${block.kind}-${blockIso}`} className={cn(dayDividerChrome)}>
              {dividerStyle === 'chatcn_divider' || dividerStyle === 'dotted_label' ? (
                <ChatCnConversationDivider label={dayLabel} styleVariant={dividerStyle} />
              ) : (
                <DayDivider label={dayLabel} />
              )}
            </div>
          ) : null

          if (block.kind === 'compaction_checkpoint') {
            return (
              <CompactionCheckpointPill
                key={block.id}
                compacted_events_count={block.compacted_events_count}
                estimated_tokens_before={block.estimated_tokens_before}
                estimated_tokens_after={block.estimated_tokens_after}
                model={block.model}
                summary={block.summary}
                tokenFormat={ui.components.chat_page.token_format || 'compact_whole'}
              />
            )
          }
          if (block.kind === 'user') {
            const ev = block.event
            const text = String(ev.content_json?.text || '')
            prevUserPrompt = text
            prevUserParentId = ev.parent_id ?? null
            const sibs = siblings[ev.id] || []
            const idx = sibs.indexOf(ev.id)
            const isAiColumn = ui.layout.chat_layout === 'uistacks_ai_column'
            return (
              <div
                key={ev.id}
                className={cn(
                  'zenko-turn-item flex flex-col gap-5 sm:-mx-12 sm:px-12',
                  isAiColumn && 'border-t border-[var(--border)]/55 pt-5 first:border-t-0 first:pt-0',
                )}
              >
                {dayNode}
                <div
                  data-slot="message"
                  data-from="user"
                  className={cn('group relative flex flex-col', isAiColumn ? 'items-start' : 'items-end')}
                >
                  {(showUserLabel || ui.widgets.show_timestamps) && (
                    <div className={cn('mb-1.5 flex items-center gap-2 text-[11.5px] text-[var(--muted)]', !isAiColumn && 'mr-10 sm:mr-0')}>
                      {showUserLabel && <span className="font-medium text-[var(--fg)]/80">You</span>}
                      {ui.widgets.show_timestamps && (
                        <span className={cn('text-[var(--muted)]/75', userTimestampChrome)}>
                          {formatTurnTimestamp(ev.created_at, chatSlot.timestamp_format)}
                        </span>
                      )}
                    </div>
                  )}
                  <div className={cn('relative flex items-start gap-2.5 sm:block', isAiColumn ? 'w-full max-w-none' : 'max-w-[82%]')}>
                    {chatSlot.user_bubble === 'chatcn_message' ? (
                      <ChatCnMessage
                        role="user"
                        authorLabel={showUserLabel ? 'You' : undefined}
                        timestamp={
                          ui.widgets.show_timestamps
                            ? formatTurnTimestamp(ev.created_at, chatSlot.timestamp_format)
                            : undefined
                        }
                        className={cn(
                          'whitespace-pre-wrap text-[14px] leading-relaxed',
                          userBubbleChromeOverride,
                        )}
                      >
                        {text}
                      </ChatCnMessage>
                    ) : chatSlot.user_bubble === 'easeui_bubble' ? (
                      <EaseMessageBubble
                        align={isAiColumn ? 'start' : 'end'}
                        tone="neutral"
                        className={cn('whitespace-pre-wrap', userBubbleChromeOverride)}
                      >
                        {text}
                      </EaseMessageBubble>
                    ) : (
                      <div
                        data-slot="message-bubble-content"
                        className={cn('text-[14.5px] leading-relaxed whitespace-pre-wrap', userBubbleClass)}
                      >
                        {text}
                      </div>
                    )}
                    {chatSlot.show_avatars && chatSlot.user_avatar !== 'hidden' && (
                      <div
                        className={cn(
                          'mt-0.5 shrink-0 sm:absolute sm:top-0.5 sm:mt-0',
                          isAiColumn ? 'sm:right-full sm:mr-3' : 'sm:left-full sm:ml-3',
                        )}
                      >
                        <UserAvatar
                          variant={chatSlot.user_avatar || 'icon_user'}
                          frame={chatSlot.user_avatar_frame || 'circle'}
                          icons={ui.icons}
                          size={28}
                        />
                      </div>
                    )}
                  </div>
                  <div className={cn('mt-1 flex items-center gap-3 text-[11px] text-[var(--muted)] opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100', !isAiColumn && 'mr-10 sm:mr-0')}>
                    <UserMessageCopyButton text={text} />
                    <button
                      type="button"
                      onClick={() => onEditBranch(ev.parent_id ?? null, text)}
                      className="inline-flex cursor-pointer items-center gap-1 hover:text-[var(--fg)]"
                    >
                      <Edit3 size={11.5} /> Edit
                    </button>
                    {sibs.length > 1 && (
                      <span className="inline-flex items-center gap-1 font-mono">
                        <button
                          type="button"
                          disabled={idx <= 0}
                          onClick={() => idx > 0 && onSwitchBranch(sibs[idx - 1])}
                          className="cursor-pointer disabled:opacity-30"
                        >
                          <ChevronLeft size={12} />
                        </button>
                        {idx + 1}/{sibs.length}
                        <button
                          type="button"
                          disabled={idx >= sibs.length - 1}
                          onClick={() => idx < sibs.length - 1 && onSwitchBranch(sibs[idx + 1])}
                          className="cursor-pointer disabled:opacity-30"
                        >
                          <ChevronRight size={12} />
                        </button>
                      </span>
                    )}
                  </div>
                </div>
              </div>
            )
          }

          const promptForRegen = prevUserPrompt
          const parentForRegen = prevUserParentId
          const matchedCheckpoint =
            checkpoints.find(
              (cp) => !cp.is_safety_backup && (cp.event_id ?? null) === (parentForRegen ?? null),
            ) ?? null
          return (
            <div key={block.group.key} className="zenko-turn-item flex flex-col gap-5 sm:-mx-12 sm:px-12">
              {dayNode}
              <AssistantTurnView
                sessionId={sessionId}
                group={block.group}
                fallbackTasks={
                  blockIdx === lastAssistantIdx && !hasLiveTurn && !block.group.plan
                    ? sessionTasks
                    : undefined
                }
                ui={ui}
                promptForRegen={promptForRegen}
                parentForRegen={parentForRegen}
                checkpoints={checkpoints}
                turnCheckpointId={matchedCheckpoint?.id ?? null}
                showCheckpointCount={blockIdx === lastAssistantIdx}
                skillVersion={skillVersion}
                onSkillNotify={onSkillNotify}
                onRegenerate={onRegenerate}
                onRetryTool={onRetryTool}
                onRewindCheckpoint={onRewindCheckpoint}
              />
            </div>
          )
        })
      })()}

      {/* Single Unified Live Streaming Turn — zero duplicate Zenko headers! */}
      {hasLiveTurn && (
        <LiveAssistantTurn
          persistedGroup={activePersistedGroup}
          sessionTasks={sessionTasks}
          liveOrchestrator={liveOrchestrator}
          liveThinking={liveThinking}
          liveText={liveText}
          liveTools={liveTools}
          liveTimeline={liveTimeline}
          isRunning={isRunning}
          turnStartedAt={turnStartedAt}
          activeModel={activeModel}
          ui={ui}
        />
      )}

      {/* Agent Error State (customizable via chat_page.error_state_style) */}
      {liveTurnError && onRetryTurn && (
        <ErrorStateDisplay
          style={chatSlot.error_state_style}
          title={liveTurnError.title}
          detail={liveTurnError.detail}
          retrying={liveTurnError.retrying}
          onRetry={onRetryTurn}
        />
      )}

      {/* User Stopped Run State (customizable via chat_page.stopped_run_style) */}
      {stoppedRun && !isRunning && (
        <StoppedRunDisplay
          style={chatSlot.stopped_run_style}
          words={stoppedRun.words}
          reason={stoppedRun.reason}
          onContinue={onContinueStopped}
          onDiscard={onDiscardStopped}
        />
      )}

      {/* Interactive Ask-User Prompts (@assistant-ui Elements | BeUI Pro Questionnaire | Kobra Question Card) */}
      {onResolveClarification &&
        pendingClarifications.map((item) => (
          <AskUserCard
            key={item.id}
            item={item}
            questionStyle={chatSlot.question_style}
            onResolve={onResolveClarification}
          />
        ))}

      {/* HITL Tool Approval Cards — PermissionGrant (Default) | BeUI ToolApproval | Compact Card */}
      {pendingApprovals.map((apr) => (
        <ApprovalElement
          key={apr.id}
          approval={apr}
          style={chatSlot.approval_style}
          onResolve={onResolveApproval}
        />
      ))}

      <ChatCnSelectionToolbar
        containerRef={streamContainerRef}
        variant={chatSlot.selection_toolbar_style || 'chatcn_floating'}
        onQuote={(txt) => onInjectPrompt?.(`> ${txt.replace(/\n/g, '\n> ')}\n\n`)}
        onExplain={(txt) => onQuickPrompt(`Explain this in detail:\n\n> ${txt}`)}
        onFollowUp={(txt) => onInjectPrompt?.(`Regarding "${txt.slice(0, 160)}": `)}
      />

      <div ref={bottomRef} />
    </div>
  )

  const jumpToLatestButton = showJumpToLatest && (
    <button
      type="button"
      onClick={() => bottomRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' })}
      className="fixed bottom-28 left-1/2 z-30 inline-flex -translate-x-1/2 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[color-mix(in_srgb,var(--card)_92%,transparent)] px-3 py-1.5 text-[11.5px] font-medium text-[var(--fg)] shadow-[0_8px_24px_rgba(0,0,0,0.28)] backdrop-blur-md transition-all hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
    >
      <ArrowDown size={12.5} style={{ color: 'var(--accent)' }} />
      <span>{isRunning ? 'Live response' : 'Jump to latest'}</span>
    </button>
  )

  if (scrollerStyle === 'beui_rail' || scrollerStyle === 'beui_scroller') {
    return (
      <div className="relative flex min-h-0 flex-1 flex-col">
        <MessageScroller
          key={sessionId || 'new'}
          navigation={scrollerStyle === 'beui_rail' ? 'rail' : undefined}
          followOutput
          smooth
          busy={isRunning}
          className="min-h-0 flex-1"
          viewportClassName="px-5 pb-6 pt-6 sm:px-14 md:px-16 scrollbar-hide"
        >
          {streamContent}
        </MessageScroller>
        {jumpToLatestButton}
      </div>
    )
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <CompactScrollArea
        key={sessionId || 'new'}
        smooth={scrollerStyle === 'smooth'}
        className="min-h-0 flex-1"
        viewportClassName="px-5 pb-6 pt-6 sm:px-14 md:px-16"
      >
        {streamContent}
      </CompactScrollArea>
      {jumpToLatestButton}
    </div>
  )
}
