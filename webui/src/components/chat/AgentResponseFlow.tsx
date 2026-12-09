/**
 * Zenko Agent Response Flow (inspired by 21st.dev `jahed/ai-agent-response`).
 *
 * Implements a unified single-turn execution trace across all 3 Agent Working Modes
 * (`interleaved`, `calm_status`, `vertical_stream`):
 * - Single avatar & single message for the entire turn (never splits on interim prose
 *   or mid-turn context compaction).
 * - Curved left tree-rail connecting Thought Process (live-expanded while streaming,
 *   auto-folded to `Thought process Xs` once complete), unwrapped Tool Calls with
 *   compact file/target chips, and Context Compaction entries.
 * - Multi-phase live rendering: earlier completed work phases fold cleanly into concise
 *   action summaries (`> read 2 files · searched 1 time`) above interim notes while the
 *   active work phase stays expanded below.
 * - Completed turns auto-collapse ALL thoughts, tools, interim notes, and context
 *   compactions into a single expandable `Worked for Xs · summary` disclosure so ONLY
 *   the final output markdown is visible by default.
 *
 * Strictly inherits Zenko's global 60/30/10 CSS theme tokens, global icon pack,
 * and per-component border, corner radius, and background overrides.
 */
import { memo, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  Brain,
  ChevronDown,
  ChevronRight,
  CircleX,
  FileCode2,
  FilePlus2,
  FileText,
  Gauge,
  Globe,
  Loader2,
  Pencil,
  Plug,
  Search,
  Sparkles,
  Terminal,
  Wrench,
} from 'lucide-react'
import type { ApprovalRecord, ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { formatTokenCount } from '@/lib/api'
import { cn } from '@/lib/utils'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  ChatCnToolRenderer,
  extractBatchToolSummary,
  extractJsonStringField,
  unwrapNormalizedTool,
} from '@/components/chat/ChatCnToolRenderer'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { formatChatcnDuration, useChatcnElapsed } from '@/hooks/use-chatcn-elapsed'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import { ReasoningText as BeuiReasoningText } from '@/components/beui-kit/components/agents/loading-states/reasoning-text'
import { ThinkingShimmer as BeuiThinkingShimmer } from '@/components/beui-kit/components/agents/loading-states/thinking-shimmer'
import { AgentProgress as BeuiAgentProgress } from '@/components/beui-kit/components/agents/loading-states/agent-progress'
import { ApprovalCard as BeuiApprovalCard } from '@/components/beui-kit/components/agents/approval-card'
import {
  ToolApproval as BeuiToolApproval,
  ToolApprovalCode as BeuiToolApprovalCode,
} from '@/components/beui-kit/components/agents/tool-approval'
import { StreamingResponse as BeuiStreamingResponse } from '@/components/beui-kit/components/agents/streaming-response'
import {
  Loader as BeuiLoader,
  type LoaderVariant as BeuiLoaderVariant,
} from '@/components/beui-kit/components/motion/loader'

/* ============================================================================
 * Deterministic Tool Classification & Human Summary Tables (Zero Regex)
 * ========================================================================== */

type ActionBucket = 'read' | 'edit' | 'run' | 'search' | 'fetch' | 'audit' | 'other'

interface ToolDescriptor {
  verb: string
  bucket: ActionBucket
  isFileTarget?: boolean
  icon: typeof Wrench
}

const TOOL_DESCRIPTOR_TABLE: Readonly<Record<string, ToolDescriptor>> = {
  read_file: { verb: 'Read', bucket: 'read', isFileTarget: true, icon: FileText },
  file_read: { verb: 'Read', bucket: 'read', isFileTarget: true, icon: FileText },
  view_file: { verb: 'Read', bucket: 'read', isFileTarget: true, icon: FileText },
  edit_file: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  file_edit: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  patch_file: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  apply_patch: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  write_file: { verb: 'Write', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  file_write: { verb: 'Write', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  create_file: { verb: 'Create', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  shell_exec: { verb: 'Run', bucket: 'run', icon: Terminal },
  shell: { verb: 'Run', bucket: 'run', icon: Terminal },
  bash: { verb: 'Run', bucket: 'run', icon: Terminal },
  run_command: { verb: 'Run', bucket: 'run', icon: Terminal },
  pty_exec: { verb: 'Run', bucket: 'run', icon: Terminal },
  code_exec: { verb: 'Execute', bucket: 'run', icon: FileCode2 },
  python_exec: { verb: 'Execute', bucket: 'run', icon: FileCode2 },
  search_files: { verb: 'Search', bucket: 'search', icon: Search },
  search_code: { verb: 'Search', bucket: 'search', icon: Search },
  grep_search: { verb: 'Search', bucket: 'search', icon: Search },
  grep: { verb: 'Search', bucket: 'search', icon: Search },
  ripgrep: { verb: 'Search', bucket: 'search', icon: Search },
  code_search: { verb: 'Search', bucket: 'search', icon: Search },
  find_files: { verb: 'Find', bucket: 'search', icon: Search },
  glob: { verb: 'Find', bucket: 'search', icon: Search },
  list_dir: { verb: 'List', bucket: 'read', isFileTarget: true, icon: FileText },
  web_search: { verb: 'Search', bucket: 'search', icon: Search },
  zsearch: { verb: 'Search', bucket: 'search', icon: Search },
  research_vault: { verb: 'Vault', bucket: 'search', icon: Search },
  web_fetch: { verb: 'Fetch', bucket: 'fetch', icon: Globe },
  fetch_url: { verb: 'Fetch', bucket: 'fetch', icon: Globe },
  zbrowser: { verb: 'Browse', bucket: 'fetch', icon: Globe },
  zcrawl: { verb: 'Crawl', bucket: 'fetch', icon: Globe },
  code_minimalism: { verb: 'Audit', bucket: 'audit', icon: Wrench },
  debt_scan: { verb: 'Audit', bucket: 'audit', icon: Wrench },
  arch_map: { verb: 'Map', bucket: 'audit', icon: Wrench },
  knowledge_graph: { verb: 'Graph', bucket: 'search', icon: Search },
  context_inspect: { verb: 'Inspect', bucket: 'search', icon: Search },
  skill_manage: { verb: 'Skill', bucket: 'other', icon: Sparkles },
  skill_view: { verb: 'Skill', bucket: 'read', icon: Sparkles },
  memory_manage: { verb: 'Memory', bucket: 'other', icon: Brain },
  project_brain: { verb: 'Brain', bucket: 'search', icon: Brain },
  tool_search: { verb: 'Discover', bucket: 'search', icon: Search },
  batch_tools: { verb: 'Batch', bucket: 'other', icon: Wrench },
  git: { verb: 'Git', bucket: 'run', icon: Terminal },
  git_tool: { verb: 'Git', bucket: 'run', icon: Terminal },
}

const BUCKET_PHRASE_ORDER: readonly ActionBucket[] = [
  'run',
  'edit',
  'read',
  'search',
  'fetch',
  'audit',
  'other',
]

function formatBucketPhrase(bucket: ActionBucket, count: number): string {
  const s = count === 1 ? '' : 's'
  const PHRASES: Record<ActionBucket, string> = {
    read: `read ${count} file${s}`,
    edit: `edited ${count} file${s}`,
    run: `ran ${count} command${s}`,
    search: `searched ${count} time${s}`,
    fetch: `fetched ${count} page${s}`,
    audit: `audited ${count} time${s}`,
    other: `ran ${count} tool${s}`,
  }
  return PHRASES[bucket]
}

const TARGET_KEYS = [
  'path',
  'file_path',
  'file',
  'target',
  'command',
  'cmd',
  'query',
  'pattern',
  'url',
  'topic',
  'slug',
  'skill',
  'action',
  'tool',
  'name',
  'title',
] as const

function parseArgsObject(rawArgs?: unknown, argsPreview?: string): Record<string, unknown> {
  if (rawArgs && typeof rawArgs === 'object' && !Array.isArray(rawArgs)) {
    return rawArgs as Record<string, unknown>
  }
  if (argsPreview && argsPreview.trim().startsWith('{')) {
    try {
      const parsed = JSON.parse(argsPreview.trim())
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        return parsed as Record<string, unknown>
      }
    } catch {
      // Ignore partial JSON
    }
  }
  return {}
}

function getToolDescriptor(name: string): ToolDescriptor {
  const low = name.trim().toLowerCase()
  const known = TOOL_DESCRIPTOR_TABLE[low]
  if (known) return known
  if (low.includes('__') || low.startsWith('mcp')) {
    return { verb: 'MCP', bucket: 'other', icon: Plug }
  }
  const words = name.replace(/^tool[-_]/i, '').replace(/[_-]+/g, ' ').trim()
  const verb = words ? words.charAt(0).toUpperCase() + words.slice(1) : 'Tool'
  return { verb, bucket: 'other', icon: Wrench }
}

function extractTargetLabel(tool: NormalizedToolStep): { text: string; isFile: boolean } {
  const unwrapped = unwrapNormalizedTool(tool)
  const desc = getToolDescriptor(unwrapped.name)
  const obj = parseArgsObject(unwrapped.raw_args, unwrapped.args_preview)

  if (unwrapped.name.toLowerCase() === 'batch_tools') {
    const batch = extractBatchToolSummary(obj)
    if (batch) return { text: batch, isFile: false }
  }

  for (const key of TARGET_KEYS) {
    const val = obj[key]
    if (typeof val === 'string' && val.trim()) {
      let clean = val.trim().replace(/\s+/g, ' ')
      const isFile =
        Boolean(desc.isFileTarget) ||
        key === 'path' ||
        key === 'file_path' ||
        key === 'file'
      if (isFile && clean.includes('/')) {
        const parts = clean.split('/').filter(Boolean)
        clean = parts[parts.length - 1] || clean
      }
      if (key === 'url' && clean.startsWith('http')) {
        try {
          const u = new URL(clean)
          clean = `${u.hostname.replace(/^www\./, '')}${u.pathname !== '/' ? u.pathname : ''}`
        } catch {
          // Keep raw
        }
      }
      if (clean.length > 68) clean = `${clean.slice(0, 68)}…`
      return { text: clean, isFile }
    }
  }

  if (unwrapped.args_preview && unwrapped.args_preview.trim().startsWith('{')) {
    const fallbackVal = extractJsonStringField(unwrapped.args_preview, TARGET_KEYS)
    if (fallbackVal) {
      let clean = fallbackVal.replace(/\s+/g, ' ')
      const isFile = Boolean(desc.isFileTarget)
      if (isFile && clean.includes('/')) {
        const parts = clean.split('/').filter(Boolean)
        clean = parts[parts.length - 1] || clean
      }
      if (clean.startsWith('http')) {
        try {
          const u = new URL(clean)
          clean = `${u.hostname.replace(/^www\./, '')}${u.pathname !== '/' ? u.pathname : ''}`
        } catch {
          // Keep truncated URL
        }
      }
      if (clean.length > 68) clean = `${clean.slice(0, 68)}…`
      return { text: clean, isFile }
    }
  }

  if (unwrapped.args_preview && !unwrapped.args_preview.trim().startsWith('{')) {
    const clean = unwrapped.args_preview.trim().replace(/\s+/g, ' ')
    return { text: clean.length > 68 ? `${clean.slice(0, 68)}…` : clean, isFile: false }
  }

  return { text: '', isFile: false }
}

function formatCompactDuration(ms?: number): string {
  if (!ms || ms <= 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  const sec = ms / 1000
  if (sec < 60) return `${sec < 10 ? sec.toFixed(1) : Math.round(sec)}s`
  const m = Math.floor(sec / 60)
  const rem = Math.round(sec % 60)
  return rem > 0 ? `${m}m ${rem}s` : `${m}m`
}

export function summarizeWorkEntries(
  entries: readonly ExecutionTimelineEntry[],
  opts?: {
    totalDurationMs?: number
    includeWorkedPrefix?: boolean
    showDuration?: boolean
    showSummary?: boolean
  },
): string {
  const counts: Record<ActionBucket, number> = {
    read: 0,
    edit: 0,
    run: 0,
    search: 0,
    fetch: 0,
    audit: 0,
    other: 0,
  }
  let toolTotal = 0
  let thoughtCount = 0
  let compactionCount = 0
  let estimatedMs = opts?.totalDurationMs ?? 0

  for (const entry of entries) {
    if (entry.kind === 'thinking') {
      thoughtCount += 1
      if (!opts?.totalDurationMs && entry.durationMs) estimatedMs += entry.durationMs
    } else if (entry.kind === 'compaction') {
      compactionCount += 1
    } else if (entry.kind === 'tools') {
      for (const rawTool of entry.tools) {
        const t = unwrapNormalizedTool(rawTool)
        const desc = getToolDescriptor(t.name)
        counts[desc.bucket] += 1
        toolTotal += 1
        if (!opts?.totalDurationMs && t.duration_ms) estimatedMs += t.duration_ms
      }
    }
  }

  const actionPhrases: string[] = []
  for (const bucket of BUCKET_PHRASE_ORDER) {
    if (counts[bucket] > 0) actionPhrases.push(formatBucketPhrase(bucket, counts[bucket]))
  }
  const phrases: string[] =
    compactionCount > 0
      ? [...actionPhrases.slice(0, 2), 'compacted context']
      : actionPhrases.slice(0, 3)
  if (phrases.length === 0 && thoughtCount > 0) {
    phrases.push(thoughtCount === 1 ? 'thought process' : `${thoughtCount} thought steps`)
  }
  if (phrases.length === 0 && toolTotal > 0) {
    phrases.push(`${toolTotal} step${toolTotal === 1 ? '' : 's'}`)
  }

  const showDur = opts?.showDuration !== false
  const showSum = opts?.showSummary !== false
  const summary = showSum ? phrases.join(' · ') : ''
  if (!opts?.includeWorkedPrefix) {
    return summary || 'working'
  }
  const dur = showDur ? formatCompactDuration(estimatedMs) : ''
  if (dur && summary) return `Worked for ${dur} · ${summary}`
  if (dur) return `Worked for ${dur}`
  if (summary) return `Worked · ${summary}`
  return 'Completed steps'
}

/* ============================================================================
 * Phase Splitter (groups [work...] -> optional interim note -> [work...])
 * ========================================================================== */

interface WorkPhase {
  id: string
  workEntries: ExecutionTimelineEntry[]
  interimNote?: Extract<ExecutionTimelineEntry, { kind: 'note' }>
}

function splitIntoWorkPhases(entries: readonly ExecutionTimelineEntry[]): WorkPhase[] {
  const phases: WorkPhase[] = []
  let currentWork: ExecutionTimelineEntry[] = []

  for (const entry of entries) {
    if (entry.kind === 'note') {
      phases.push({
        id: entry.id,
        workEntries: currentWork,
        interimNote: entry,
      })
      currentWork = []
    } else {
      currentWork.push(entry)
    }
  }

  if (currentWork.length > 0) {
    phases.push({
      id: `phase-tail-${phases.length}`,
      workEntries: currentWork,
    })
  }

  return phases
}

/* ============================================================================
 * Curved Tree-Rail Row Renderers (21st.dev `ai-agent-response` visual grammar)
 * ========================================================================== */

type TreeRailStyle = 'curved' | 'straight' | 'dotted' | 'step_nodes' | 'minimal'
type TreeRailDensity = 'compact' | 'balanced' | 'spacious'

const TREE_DENSITY_PAD: Readonly<Record<TreeRailDensity, string>> = {
  compact: 'py-[1px]',
  balanced: 'py-[3px]',
  spacious: 'py-[6px]',
}

function TreeRailRow({
  isLast,
  railStyle = 'curved',
  density = 'balanced',
  children,
}: {
  isLast: boolean
  railStyle?: TreeRailStyle
  density?: TreeRailDensity
  children: ReactNode
}) {
  const padCls = TREE_DENSITY_PAD[density] || TREE_DENSITY_PAD.balanced
  const indentCls = railStyle === 'minimal' ? 'pl-2' : 'pl-6'
  return (
    <div
      data-slot="agent-tree-row"
      data-rail-style={railStyle}
      className={cn('relative flex min-w-0 items-start', indentCls)}
    >
      {railStyle === 'curved' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className="pointer-events-none absolute left-[7px] top-0 bottom-0 w-px bg-[var(--border-strong)]/65"
            />
          ) : null}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute left-[7px] top-0 h-[15px] w-3.5 rounded-bl-[8px] border-b border-l border-[var(--border-strong)]/65"
          />
        </>
      ) : null}

      {railStyle === 'straight' ? (
        <>
          <span
            aria-hidden="true"
            className={cn(
              'pointer-events-none absolute left-[7px] top-0 w-px bg-[var(--border-strong)]/70',
              isLast ? 'h-[14px]' : 'bottom-0',
            )}
          />
          <span
            aria-hidden="true"
            className="pointer-events-none absolute left-[7px] top-[14px] h-px w-3 bg-[var(--border-strong)]/70"
          />
        </>
      ) : null}

      {railStyle === 'dotted' ? (
        <span
          aria-hidden="true"
          className={cn(
            'pointer-events-none absolute left-[7px] top-0 border-l border-dashed border-[var(--border-strong)]/75',
            isLast ? 'h-[15px]' : 'bottom-0',
          )}
        />
      ) : null}

      {railStyle === 'step_nodes' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className="pointer-events-none absolute left-[7px] top-[14px] bottom-0 w-px bg-[var(--border-strong)]/55"
            />
          ) : null}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute left-[4.5px] top-[11px] size-[6px] rounded-full border border-[var(--accent)] bg-[var(--bg)]"
          />
        </>
      ) : null}

      <div className={cn('min-w-0 flex-1', padCls)}>{children}</div>
    </div>
  )
}

const THOUGHT_VARIANT_CONTAINER: Readonly<Record<string, string>> = {
  minimal: '',
  inline: 'border-l-2 border-[var(--accent)]/55 pl-2.5',
  card: 'rounded-lg border border-[var(--border)] bg-[var(--card)]/75 px-2.5 py-1.5',
  beui_reasoning: '',
}

const ThoughtTreeRow = memo(function ThoughtTreeRow({
  entry,
  startedAt,
  variant = 'minimal',
  showIcons = true,
  showDurations = true,
  chromeClass,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'thinking' }>
  startedAt?: number
  variant?: string
  showIcons?: boolean
  showDurations?: boolean
  chromeClass?: string
}) {
  const isStreaming = Boolean(entry.active)
  const isBeuiReasoning = variant === 'beui_reasoning'
  const [userExpanded, setUserExpanded] = useState(false)
  const open = isStreaming || userExpanded
  const { ms } = useChatcnElapsed({
    running: isStreaming,
    startedAt: isStreaming ? startedAt : undefined,
    durationMs: entry.durationMs,
  })
  const durLabel = showDurations ? formatCompactDuration(ms ?? entry.durationMs) : ''
  const variantCls = THOUGHT_VARIANT_CONTAINER[variant] || ''

  return (
    <div
      data-slot="reasoning"
      data-variant={variant}
      className={cn('min-w-0', variantCls, chromeClass)}
    >
      <button
        type="button"
        onClick={() => {
          if (!isStreaming) setUserExpanded((o) => !o)
        }}
        className={cn(
          'group/thought flex min-w-0 items-center gap-2 text-left text-[13px] leading-5 transition-colors',
          isStreaming
            ? 'cursor-default text-[var(--fg)]'
            : 'cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]',
        )}
      >
        {showIcons ? (
          <Brain
            aria-hidden="true"
            className={cn(
              'size-3.5 shrink-0',
              isStreaming ? 'text-[var(--accent)] animate-pulse' : 'text-[var(--muted)]/85',
            )}
          />
        ) : null}
        {isStreaming ? (
          isBeuiReasoning ? (
            <BeuiReasoningText
              phrases={['Thinking…', 'Analyzing context…', 'Planning next step…']}
            />
          ) : (
            <ShimmerText active={true}>Thinking</ShimmerText>
          )
        ) : (
          <span className="font-normal">Thought process</span>
        )}
        {durLabel ? (
          <span className="font-mono text-[12px] tabular-nums text-[var(--muted)]/65">
            {durLabel}
          </span>
        ) : null}
        {!isStreaming && entry.text.trim().length > 0 ? (
          userExpanded ? (
            <ChevronDown className="size-3 shrink-0 text-[var(--muted)]/60" />
          ) : (
            <ChevronRight className="size-3 shrink-0 text-[var(--muted)]/50 opacity-0 transition-opacity group-hover/thought:opacity-100" />
          )
        ) : null}
      </button>

      {open && entry.text.trim().length > 0 ? (
        <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3 text-[12.5px] leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
          {entry.text}
        </div>
      ) : null}
    </div>
  )
})

const TOOL_ROW_VARIANT_CONTAINER: Readonly<Record<string, string>> = {
  inline: '',
  card: 'rounded-lg border border-[var(--border)] bg-[var(--card)]/75 px-2.5 py-1.5',
  beui_tool_result: 'rounded-lg border border-[var(--border)]/80 bg-[var(--surface)]/70 px-2.5 py-1.5',
  beui_activity: '',
}

const ToolTreeRow = memo(function ToolTreeRow({
  tool: rawTool,
  chatSlot,
  approval,
  onResolveApproval,
  onRetryTool,
}: {
  tool: NormalizedToolStep
  chatSlot: ComponentSlots['chat_page']
  approval?: ApprovalRecord
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const tool = unwrapNormalizedTool(rawTool)
  const desc = getToolDescriptor(tool.name)
  const Icon = desc.icon
  const target = extractTargetLabel(tool)
  const [expanded, setExpanded] = useState(Boolean(approval))
  const showIcons = chatSlot.agent_tree_show_icons !== false
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const durLabel = showDurations ? formatCompactDuration(tool.duration_ms) : ''
  const rawToolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const rowVariantCls = TOOL_ROW_VARIANT_CONTAINER[rawToolVariant] || ''

  if (approval) {
    return (
      <ChatCnToolRenderer
        tool={tool}
        variant={rawToolVariant}
        diffStyle={chatSlot.diff_style}
        chromeClass={toolChrome}
        fileDiffChromeClass={fileDiffChrome}
        specialized={chatSlot.chatcn_specialized_tools !== false}
        showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
        showSubagents={chatSlot.chatcn_show_subagents !== false}
        approval={approval}
        onApprove={onResolveApproval}
        onDeny={onResolveApproval ? (id) => onResolveApproval(id, 'deny') : undefined}
        onRetryTool={onRetryTool}
      />
    )
  }

  return (
    <div
      data-slot="agent-tool-row"
      data-variant={rawToolVariant}
      className={cn('min-w-0', rowVariantCls, toolChrome)}
    >
      <button
        type="button"
        onClick={() => setExpanded((o) => !o)}
        className="group/tool flex w-full min-w-0 cursor-pointer items-center gap-2 text-left text-[13px] leading-5 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        {showIcons ? (
          tool.status === 'running' ? (
            <Loader2
              aria-hidden="true"
              className="size-3.5 shrink-0 animate-spin text-[var(--accent)]"
            />
          ) : tool.status === 'error' ? (
            <CircleX aria-hidden="true" className="size-3.5 shrink-0 text-[var(--destructive)]" />
          ) : (
            <Icon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/85" />
          )
        ) : null}

        <span className="shrink-0 font-normal text-[var(--muted)] group-hover/tool:text-[var(--fg)]">
          {desc.verb}
        </span>

        {target.text ? (
          target.isFile ? (
            <span className="inline-flex max-w-[340px] min-w-0 items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[12px] text-[var(--fg)]/90">
              {showIcons ? (
                <FileText aria-hidden="true" className="size-3 shrink-0 text-[var(--muted)]" />
              ) : null}
              <span className="truncate">{target.text}</span>
            </span>
          ) : (
            <span className="min-w-0 truncate font-mono text-[12.5px] text-[var(--fg)]/80">
              {target.text}
            </span>
          )
        ) : null}

        {durLabel ? (
          <span className="ml-auto shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--muted)]/60">
            {durLabel}
          </span>
        ) : null}
      </button>

      {expanded ? (
        <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
          <ChatCnToolRenderer
            tool={tool}
            variant={rawToolVariant === 'beui_tool_result' ? 'beui_tool_result' : 'card'}
            diffStyle={chatSlot.diff_style}
            chromeClass={toolChrome}
            fileDiffChromeClass={fileDiffChrome}
            specialized={chatSlot.chatcn_specialized_tools !== false}
            showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
            showSubagents={chatSlot.chatcn_show_subagents !== false}
            onRetryTool={onRetryTool}
          />
        </div>
      ) : null}
    </div>
  )
})

const CompactionTreeRow = memo(function CompactionTreeRow({
  entry,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'compaction' }>
}) {
  const [open, setOpen] = useState(false)
  const freed = Math.max(0, entry.estimatedTokensBefore - entry.estimatedTokensAfter)
  const tokLabel =
    freed > 0
      ? `${formatTokenCount(freed, 'compact_decimal')} tokens summarized`
      : 'context summarized'

  const detailText =
    entry.summary ||
    (entry.compactedEventsCount > 0
      ? `Compacted ${entry.compactedEventsCount} earlier events into session summary.`
      : '')

  return (
    <div data-slot="compaction-step" className="min-w-0">
      <button
        type="button"
        onClick={() => {
          if (detailText) setOpen((o) => !o)
        }}
        className={cn(
          'flex w-full min-w-0 items-center gap-2 text-left text-[13px] leading-5 text-[var(--muted)]',
          detailText ? 'cursor-pointer hover:text-[var(--fg)]' : 'cursor-default',
        )}
      >
        <Gauge aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]/85" />
        <span className="shrink-0">Context compacted</span>
        <span className="inline-flex min-w-0 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[11.5px] text-[var(--fg)]/80">
          <span className="truncate">{tokLabel}</span>
        </span>
        {entry.compactedEventsCount > 0 ? (
          <span className="ml-auto shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--muted)]/60">
            {entry.compactedEventsCount} events
          </span>
        ) : null}
      </button>
      {open && detailText ? (
        <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3 text-[12px] leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
          {detailText}
        </div>
      ) : null}
    </div>
  )
})

/* ============================================================================
 * Phase Tree Block (Collapsible curved rail for a single work phase)
 * ========================================================================== */

interface FlatRailItem {
  key: string
  node: ReactNode
}

function buildFlatRailItems({
  entries,
  startedAt,
  chatSlot,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
}: {
  entries: readonly ExecutionTimelineEntry[]
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}): FlatRailItem[] {
  const reasoningVariant = chatSlot.chatcn_reasoning_variant || 'minimal'
  const showIcons = chatSlot.agent_tree_show_icons !== false
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const reasoningChrome = resolveComponentChrome(chatSlot, 'reasoning', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const useBeuiActivity = chatSlot.chatcn_tool_variant === 'beui_activity'
  const items: FlatRailItem[] = []

  for (const entry of entries) {
    if (entry.kind === 'thinking') {
      items.push({
        key: entry.id,
        node: (
          <ThoughtTreeRow
            entry={entry}
            startedAt={startedAt}
            variant={reasoningVariant}
            showIcons={showIcons}
            showDurations={showDurations}
            chromeClass={reasoningChrome}
          />
        ),
      })
    } else if (entry.kind === 'compaction') {
      items.push({
        key: entry.id,
        node: <CompactionTreeRow entry={entry} />,
      })
    } else if (entry.kind === 'tools') {
      if (useBeuiActivity && entry.tools.length > 0 && !entry.tools.some((t) => findApprovalForTool(t))) {
        const anyRunning = entry.tools.some((t) => t.status === 'running')
        const totalSec = Math.max(
          1,
          Math.round(entry.tools.reduce((acc, t) => acc + (t.duration_ms ?? 0), 0) / 1000),
        )
        items.push({
          key: `${entry.id}-beui`,
          node: (
            <BeuiAgentActivity
              status={anyRunning ? 'working' : 'complete'}
              duration={totalSec}
              className={toolChrome}
              items={entry.tools.map((rawT) => {
                const t = unwrapNormalizedTool(rawT)
                const desc = getToolDescriptor(t.name)
                const target = extractTargetLabel(t)
                const action =
                  desc.bucket === 'read' ? 'read' : desc.bucket === 'edit' ? 'edit' : 'run'
                return {
                  id: t.id,
                  type: 'tool' as const,
                  action,
                  target: target.text || desc.verb,
                }
              })}
            />
          ),
        })
      } else {
        for (const t of entry.tools) {
          items.push({
            key: t.id,
            node: (
              <ToolTreeRow
                tool={t}
                chatSlot={chatSlot}
                approval={findApprovalForTool(t)}
                onResolveApproval={onResolveApproval}
                onRetryTool={onRetryTool}
              />
            ),
          })
        }
      }
    }
  }

  return items
}

function PhaseWorkBlock({
  entries,
  defaultOpen,
  isLiveActive,
  startedAt,
  chatSlot,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
}: {
  entries: readonly ExecutionTimelineEntry[]
  defaultOpen: boolean
  isLiveActive: boolean
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const [manualOpen, setManualOpen] = useState<boolean | null>(null)
  const open = manualOpen ?? (isLiveActive || defaultOpen)
  const summary = useMemo(() => summarizeWorkEntries(entries), [entries])
  const items = buildFlatRailItems({
    entries,
    startedAt,
    chatSlot,
    findApprovalForTool,
    onResolveApproval,
    onRetryTool,
  })

  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const railDensity = (chatSlot.agent_tree_density || 'balanced') as TreeRailDensity
  const treeRailChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: 'px-2.5 py-2',
  })

  if (items.length === 0) return null

  return (
    <div data-slot="agent-work-phase" className="min-w-0">
      <button
        type="button"
        onClick={() => setManualOpen(!open)}
        className="flex min-w-0 cursor-pointer items-center gap-1.5 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        {open ? (
          <ChevronDown aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/75" />
        ) : (
          <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/75" />
        )}
        {isLiveActive ? (
          <ShimmerText active={true}>{summary}</ShimmerText>
        ) : (
          <span className="truncate">{summary}</span>
        )}
      </button>

      {open ? (
        <div
          data-slot="agent-tree-rail"
          className={cn('mt-1 flex flex-col', treeRailChrome)}
        >
          {items.map((item, idx) => (
            <TreeRailRow
              key={item.key}
              isLast={idx === items.length - 1}
              railStyle={railStyle}
              density={railDensity}
            >
              {item.node}
            </TreeRailRow>
          ))}
        </div>
      ) : null}
    </div>
  )
}

/* ============================================================================
 * Completed Turn Collapsible "Worked for" Disclosure
 * ========================================================================== */

type WorkedForStyle = 'minimal' | 'pill' | 'bar' | 'card'

const WORKED_FOR_BUTTON_CLASSES: Readonly<Record<WorkedForStyle, string>> = {
  minimal:
    'inline-flex min-w-0 cursor-pointer items-center gap-1.5 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  pill:
    'inline-flex min-w-0 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-3 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  bar:
    'flex w-full min-w-0 cursor-pointer items-center justify-between gap-2 rounded-lg border border-[var(--border)]/80 bg-[var(--surface)]/55 px-3 py-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  card:
    'flex w-full min-w-0 cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] font-medium text-[var(--fg)]/85 transition-colors hover:text-[var(--fg)]',
}

function CompletedWorkedForDrawer({
  phases,
  allEntries,
  totalDurationMs,
  chatSlot,
  renderMarkdown,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
}: {
  phases: readonly WorkPhase[]
  allEntries: readonly ExecutionTimelineEntry[]
  totalDurationMs?: number
  chatSlot: ComponentSlots['chat_page']
  renderMarkdown: (text: string, streaming: boolean) => ReactNode
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const defaultOpenPref = Boolean(chatSlot.worked_for_default_open)
  const [open, setOpen] = useState(defaultOpenPref)
  useEffect(() => {
    setOpen(defaultOpenPref)
  }, [defaultOpenPref])

  const workedStyle = (chatSlot.worked_for_style || 'minimal') as WorkedForStyle
  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const railDensity = (chatSlot.agent_tree_density || 'balanced') as TreeRailDensity
  const workChrome = resolveComponentChrome(chatSlot, 'agent_work', {
    padIfStyled: 'px-3 py-2',
  })
  const workedForChrome = resolveComponentChrome(chatSlot, 'worked_for', {
    padIfStyled: 'px-3 py-1.5',
  })
  const treeRailChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: 'px-2.5 py-2',
  })
  const headerText = useMemo(
    () =>
      summarizeWorkEntries(allEntries, {
        totalDurationMs,
        includeWorkedPrefix: true,
        showDuration: chatSlot.worked_for_show_duration !== false,
        showSummary: chatSlot.worked_for_show_summary !== false,
      }),
    [
      allEntries,
      totalDurationMs,
      chatSlot.worked_for_show_duration,
      chatSlot.worked_for_show_summary,
    ],
  )

  const isCardShell = workedStyle === 'card'
  const isRightChevron = workedStyle === 'bar' || workedStyle === 'card'

  return (
    <div
      data-slot="worked-for-disclosure"
      data-worked-style={workedStyle}
      data-open={open ? 'true' : 'false'}
      className={cn(
        'min-w-0',
        isCardShell && 'rounded-xl border border-[var(--border)] bg-[var(--surface)]/65',
        isCardShell ? workedForChrome : workChrome,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className={cn(
          WORKED_FOR_BUTTON_CLASSES[workedStyle] || WORKED_FOR_BUTTON_CLASSES.minimal,
          !isCardShell && workedForChrome,
        )}
      >
        {!isRightChevron ? (
          open ? (
            <ChevronDown aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/80" />
          ) : (
            <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/80" />
          )
        ) : null}
        <span className="truncate">{headerText}</span>
        {isRightChevron ? (
          open ? (
            <ChevronDown aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/80" />
          ) : (
            <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/80" />
          )
        ) : null}
      </button>

      {open ? (
        <div
          className={cn(
            'flex flex-col gap-3',
            isCardShell ? 'border-t border-[var(--border)]/70 px-3 py-2.5' : 'mt-2',
          )}
        >
          {phases.map((phase) => {
            const items = buildFlatRailItems({
              entries: phase.workEntries,
              chatSlot,
              findApprovalForTool,
              onResolveApproval,
              onRetryTool,
            })
            return (
              <div key={phase.id} className="flex flex-col gap-2">
                {items.length > 0 ? (
                  <div
                    data-slot="agent-tree-rail"
                    className={cn('flex flex-col', treeRailChrome)}
                  >
                    {items.map((item, idx) => (
                      <TreeRailRow
                        key={item.key}
                        isLast={idx === items.length - 1}
                        railStyle={railStyle}
                        density={railDensity}
                      >
                        {item.node}
                      </TreeRailRow>
                    ))}
                  </div>
                ) : null}
                {phase.interimNote?.text.trim() ? (
                  <div className="pl-6 text-[13.5px] text-[var(--fg)]/85">
                    {renderMarkdown(phase.interimNote.text, false)}
                  </div>
                ) : null}
              </div>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

/* ============================================================================
 * Calm Status Line (Mode 2 Live State)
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
    ms !== undefined && ms >= 1000
      ? formatChatcnDuration(ms, { precise: false }).replace(/\u00a0/g, '')
      : undefined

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

/* ============================================================================
 * Main 3-Mode Agent Response Flow
 * ========================================================================== */

export interface AgentResponseFlowProps {
  mode: 'interleaved' | 'calm_status' | 'vertical_stream'
  timeline: readonly ExecutionTimelineEntry[]
  aggregatedThinking: string
  aggregatedTools: readonly NormalizedToolStep[]
  finalText: string
  isLive: boolean
  isRunning: boolean
  startedAt?: number
  thoughtDurationMs?: number
  turnDurationMs?: number
  chatSlot: ComponentSlots['chat_page']
  pendingApprovals?: readonly ApprovalRecord[]
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}

export const AgentResponseFlow = memo(function AgentResponseFlow({
  mode,
  timeline,
  aggregatedThinking,
  aggregatedTools,
  finalText,
  isLive,
  isRunning,
  startedAt,
  thoughtDurationMs,
  turnDurationMs,
  chatSlot,
  pendingApprovals = [],
  onResolveApproval,
  onRetryTool,
}: AgentResponseFlowProps) {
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
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as BeuiLoaderVariant
  const approvalStyle = chatSlot.approval_style || 'chatcn_approval'
  const streamingStyle = chatSlot.streaming_style || 'chatcn_streaming_text'

  const thinkingChrome = resolveComponentChrome(chatSlot, 'thinking_indicator', {
    padIfStyled: 'px-2.5 py-1',
  })
  const runStatusChrome = resolveComponentChrome(chatSlot, 'run_status', {
    padIfStyled: 'px-2.5 py-1',
  })
  const approvalChrome = resolveComponentChrome(chatSlot, 'approval')
  const codeBlockChrome = resolveComponentChrome(chatSlot, 'code_block')
  const streamingChrome = resolveComponentChrome(chatSlot, 'streaming', {
    padIfStyled: 'px-3 py-2',
  })
  const workChrome = resolveComponentChrome(chatSlot, 'agent_work', {
    padIfStyled: 'px-3 py-2',
  })

  const codeBlockOpts = useMemo(
    () => ({
      showLineNumbers: Boolean(chatSlot.chatcn_code_line_numbers),
      defaultWrap: Boolean(chatSlot.chatcn_code_wrap),
      style: chatSlot.code_block_style,
      chromeClass: codeBlockChrome,
    }),
    [
      chatSlot.chatcn_code_line_numbers,
      chatSlot.chatcn_code_wrap,
      chatSlot.code_block_style,
      codeBlockChrome,
    ],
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
    activeToolName: runningTool ? unwrapNormalizedTool(runningTool).name : undefined,
  })

  const matchedApprovalIds = new Set<string>()
  const findApprovalForTool = (tool: NormalizedToolStep): ApprovalRecord | undefined => {
    const unwrapped = unwrapNormalizedTool(tool)
    const match = pendingApprovals.find(
      (a) =>
        !matchedApprovalIds.has(a.id) &&
        (a.tool_name === tool.name || a.tool_name === unwrapped.name),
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
        <div
          className={cn(
            'inline-flex items-center gap-2 text-xs text-[var(--muted)]',
            thinkingChrome,
          )}
        >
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

  const renderUnmatchedApprovals = () => {
    const remaining = pendingApprovals.filter((a) => !matchedApprovalIds.has(a.id))
    if (remaining.length === 0) return null
    return (
      <div className="flex flex-col gap-2">
        {remaining.map((app) => {
          const desc = getToolDescriptor(app.tool_name)
          if (approvalStyle === 'beui_approval_card') {
            return (
              <BeuiApprovalCard
                key={app.id}
                title={`Approve ${desc.verb}?`}
                description={app.args_preview || `Permission required for ${app.tool_name}.`}
                status="pending"
                onApprove={
                  onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined
                }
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
                title={`Allow ${desc.verb}?`}
                description={`Permission required for ${app.tool_name}.`}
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
                onApprove={
                  onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined
                }
                onAlwaysAllow={
                  onResolveApproval ? () => onResolveApproval(app.id, 'always_allow') : undefined
                }
                onDeny={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
          return (
            <ToolCall
              key={app.id}
              name={app.tool_name}
              title={desc.verb}
              detail={app.args_preview?.slice(0, 72)}
              state="approval-requested"
              variant={chatSlot.chatcn_tool_variant === 'card' ? 'card' : 'inline'}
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

  const phases = useMemo(() => splitIntoWorkPhases(timeline), [timeline])
  const hasWorkSteps = timeline.some(
    (e) => e.kind === 'thinking' || e.kind === 'tools' || e.kind === 'compaction',
  )
  const effectiveDurationMs =
    turnDurationMs && turnDurationMs > 0 ? turnDurationMs : thoughtDurationMs

  // Completed Turn Behavior (Shared cleanly across all 3 Agent Working Modes):
  // Collapse ALL thoughts, tools, interim notes, and context compactions into ONE single
  // expandable `Worked for` disclosure so ONLY the clean output markdown shows by default.
  if (!isRunning && (!isLive || pendingApprovals.length === 0)) {
    return (
      <div
        data-slot={`chatcn-flow-${mode}`}
        data-turn-complete="true"
        className="flex w-full min-w-0 flex-col gap-3"
      >
        {hasWorkSteps ? (
          <CompletedWorkedForDrawer
            phases={phases}
            allEntries={timeline}
            totalDurationMs={effectiveDurationMs}
            chatSlot={chatSlot}
            renderMarkdown={renderMarkdown}
            findApprovalForTool={findApprovalForTool}
            onResolveApproval={onResolveApproval}
            onRetryTool={onRetryTool}
          />
        ) : null}
        {renderUnmatchedApprovals()}
        {renderMarkdown(finalText, false)}
      </div>
    )
  }

  // Live Active Turn Renderers (Declarative 3-mode dispatch — zero if/else ladders)
  const LIVE_MODE_RENDERERS: Record<AgentResponseFlowProps['mode'], () => ReactNode> = {
    // Mode 1: Interleaved Agent Response (21st.dev `ai-agent-response` curved tree-rail phases)
    interleaved: () => {
      const hasActiveThinking = timeline.some((e) => e.kind === 'thinking' && e.active)
      const showTrailingThinking =
        isLive &&
        isRunning &&
        finalText.trim().length === 0 &&
        !hasActiveThinking &&
        !runningTool

      return (
        <div
          data-slot="chatcn-flow-interleaved"
          className="flex w-full min-w-0 flex-col gap-3"
        >
          {phases.map((phase, idx) => {
            const isLastPhase = idx === phases.length - 1
            const phaseActive = isLastPhase && finalText.trim().length === 0
            return (
              <div key={phase.id} className="flex flex-col gap-2">
                {phase.workEntries.length > 0 ? (
                  <div className={cn('min-w-0', workChrome)}>
                    <PhaseWorkBlock
                      entries={phase.workEntries}
                      defaultOpen={phaseActive}
                      isLiveActive={phaseActive}
                      startedAt={startedAt}
                      chatSlot={chatSlot}
                      findApprovalForTool={findApprovalForTool}
                      onResolveApproval={onResolveApproval}
                      onRetryTool={onRetryTool}
                    />
                  </div>
                ) : null}
                {phase.interimNote?.text.trim() ? (
                  <div className="py-0.5">
                    {renderMarkdown(
                      phase.interimNote.text,
                      Boolean(phase.interimNote.active && isLive && isRunning),
                    )}
                  </div>
                ) : null}
              </div>
            )
          })}
          {renderUnmatchedApprovals()}
          {renderMarkdown(finalText, isLive && isRunning)}
          {showTrailingThinking ? renderThinkingIndicatorNode('Thinking') : null}
        </div>
      )
    },

    // Mode 2: Calm Live Status (single animated verb + seconds, zero tool clutter while working)
    calm_status: () => (
      <div data-slot="chatcn-flow-calm" className="flex w-full min-w-0 flex-col gap-2.5">
        <div className={cn('min-w-0', workChrome)}>
          <CalmStatusRow
            isRunning={isRunning}
            phase={calmPhase}
            startedAt={startedAt}
            durationMs={thoughtDurationMs}
            variant={runStatusVariant}
            chromeClass={runStatusChrome}
          />
        </div>
        {renderUnmatchedApprovals()}
        {renderMarkdown(finalText, isLive && isRunning)}
      </div>
    ),

    // Mode 3: Vertical Stream (Thinking animation -> live thinking stream -> curved-rail tools & compactions -> output)
    vertical_stream: () => {
      const thinkingActive =
        isLive && isRunning && finalText.trim().length === 0 && !runningTool
      const activeToolLabel = runningTool
        ? getToolDescriptor(unwrapNormalizedTool(runningTool).name).verb
        : undefined
      const compactionEntries = timeline.filter((e) => e.kind === 'compaction')
      const railEntries: ExecutionTimelineEntry[] = [
        ...(aggregatedThinking.trim().length > 0
          ? [
              {
                id: 'vertical-think',
                kind: 'thinking' as const,
                text: aggregatedThinking,
                durationMs: thoughtDurationMs,
                active: thinkingActive,
              },
            ]
          : []),
        ...(aggregatedTools.length > 0
          ? [{ id: 'vertical-tools', kind: 'tools' as const, tools: [...aggregatedTools] }]
          : []),
        ...compactionEntries,
      ]
      const flatItems = buildFlatRailItems({
        entries: railEntries,
        startedAt,
        chatSlot,
        findApprovalForTool,
        onResolveApproval,
        onRetryTool,
      })

      return (
        <div
          data-slot="chatcn-flow-vertical"
          className="flex w-full min-w-0 flex-col gap-3"
        >
          <div className={cn('flex min-w-0 flex-col gap-2.5', workChrome)}>
            {renderThinkingIndicatorNode(
              activeToolLabel
                ? `${activeToolLabel}…`
                : finalText.trim().length > 0
                  ? 'Writing'
                  : 'Thinking',
            )}
            {flatItems.length > 0 ? (
              <div
                data-slot="agent-tree-rail"
                className={cn(
                  'flex flex-col',
                  resolveComponentChrome(chatSlot, 'agent_tree_rail', {
                    padIfStyled: 'px-2.5 py-2',
                  }),
                )}
              >
                {flatItems.map((item, idx) => (
                  <TreeRailRow
                    key={item.key}
                    isLast={idx === flatItems.length - 1}
                    railStyle={(chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle}
                    density={(chatSlot.agent_tree_density || 'balanced') as TreeRailDensity}
                  >
                    {item.node}
                  </TreeRailRow>
                ))}
              </div>
            ) : null}
          </div>
          {renderUnmatchedApprovals()}
          {renderMarkdown(finalText, isLive && isRunning)}
        </div>
      )
    },
  }

  return <>{LIVE_MODE_RENDERERS[mode]()}</>
})
