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
import { memo, useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  Activity,
  Brain,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  CircleX,
  FileCode2,
  FilePlus2,
  FileText,
  Gauge,
  Globe,
  Layers,
  ListChecks,
  Loader2,
  MessageSquare,
  Pencil,
  Plug,
  Search,
  Sparkles,
  Terminal,
  Wrench,
} from 'lucide-react'
import type { ApprovalRecord, ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  formatTokenCount,
  normalizeReasoningStreamStyle,
  normalizeReasoningVariant,
} from '@/lib/api'
import { cn } from '@/lib/utils'
import { renderThoughtInline } from '@/lib/thought-format'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import { ReactBitsCallChip } from '@/components/reactbits/ReactBitsMicroKit'
import { ToolHeaderStatusIndicator } from '@/components/chat/ToolHeaderStatus'
import {
  ChatCnToolRenderer,
  extractBatchToolSummary,
  extractJsonStringField,
  unwrapNormalizedTool,
} from '@/components/chat/ChatCnToolRenderer'
import { ZCraftArtifactCard } from '@/components/chat/ZCraftArtifactCard'
import {
  LiveModelMediaGenerationCard,
  MediaToolRenderCard,
} from '@/components/chat/MediaGenerationSurface'
import {
  ZSTUDIO_DIAGNOSTIC_QA_ACTIONS,
  canonicalMediaPathKey,
  classifyMediaGenerationModel,
  classifyMediaGenerationTool,
  extractConsumedInputMediaKeys,
  extractReferencedMediaKeysFromText,
  mediaKindFromExt,
  resolveMediaGenEnabled,
  resolveMediaGenOptions,
  type MediaGenerationDescriptor,
} from '@/lib/media-generation'
import { ZCRAFT_OUTPUT_ACTIONS, extFromPath, normalizeZCraftAction } from '@/lib/zcraft-links'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { useChatcnElapsed } from '@/hooks/use-chatcn-elapsed'
import {
  LiveStateStatusRow,
  ThinkingAnimationRow,
  ThinkingLoaderGlyph,
  ensureEllipsis,
  resolvePhaseWord,
  stripTrailingEllipsis,
  type AgentLivePhase,
} from '@/components/chat/ThinkingActivityKit'
import {
  AgentActivity as BeuiAgentActivity,
  type AgentActivityItem as BeuiAgentActivityItem,
} from '@/components/beui-kit/components/agents/agent-activity'
import { ApprovalCard as BeuiApprovalCard } from '@/components/beui-kit/components/agents/approval-card'
import {
  ToolApproval as BeuiToolApproval,
  ToolApprovalCode as BeuiToolApprovalCode,
} from '@/components/beui-kit/components/agents/tool-approval'
import {
  ToolResult as BeuiToolResult,
  ToolResultOutput as BeuiToolResultOutput,
} from '@/components/beui-kit/components/agents/tool-result'
import { StreamingResponse as BeuiStreamingResponse } from '@/components/beui-kit/components/agents/streaming-response'
import {
  AiElementsConfirmation,
  AiElementsTool,
} from '@/components/ai-elements'
import { UiStacksApprovalRequest } from '@/components/uistacks'
import { KokonutReasoning } from '@/components/kokonutui/ai-extended'
import KokonutAIToolApproval from '@/components/kokonutui/ai-tool-approval'
import { TransitionsReasoningStream } from '@/components/transitions/TransitionsPack'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { AiCssThinkingReasoning } from '@/components/aicss/AiCssKit'
import { AuiApprovalCard } from '@/components/assistant-ui/elements/extended-elements'
import { ToolCall as AuiToolCall } from '@/components/assistant-ui/elements/tool-call'
import { PermissionGrant as AuiPermissionGrant } from '@/components/assistant-ui/elements/permission-grant'
import { StreamingResponse as EaseStreamingResponse } from '@/components/easeui/streaming-response'
import { ToolChip as EaseToolChip } from '@/components/easeui/tool-chip'
import { ToolApproval as EaseToolApproval } from '@/components/easeui/tool-approval'
import {
  BeautifulUiApprovalCard,
  BeautifulUiToolChips,
} from '@/components/beautifului/BeautifulUiKit'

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
  hash_edit: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  patch_file: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  apply_patch: { verb: 'Edit', bucket: 'edit', isFileTarget: true, icon: Pencil },
  write_file: { verb: 'Write', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  file_write: { verb: 'Write', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  create_file: { verb: 'Create', bucket: 'edit', isFileTarget: true, icon: FilePlus2 },
  desktop_open: { verb: 'Open', bucket: 'read', isFileTarget: true, icon: FileText },
  shell_exec: { verb: 'Run', bucket: 'run', icon: Terminal },
  shell: { verb: 'Run', bucket: 'run', icon: Terminal },
  bash: { verb: 'Run', bucket: 'run', icon: Terminal },
  run_command: { verb: 'Run', bucket: 'run', icon: Terminal },
  pty_exec: { verb: 'Run', bucket: 'run', icon: Terminal },
  code_exec: { verb: 'Execute', bucket: 'run', icon: FileCode2 },
  python_exec: { verb: 'Execute', bucket: 'run', icon: FileCode2 },
  script_block: { verb: 'Execute', bucket: 'run', icon: FileCode2 },
  job_list: { verb: 'Jobs', bucket: 'run', icon: Terminal },
  job_read: { verb: 'Job log', bucket: 'run', icon: Terminal },
  job_wait: { verb: 'Wait job', bucket: 'run', icon: Terminal },
  job_input: { verb: 'Job input', bucket: 'run', icon: Terminal },
  job_stop: { verb: 'Stop job', bucket: 'run', icon: Terminal },
  goal_loop: { verb: 'Goal loop', bucket: 'run', icon: Gauge },
  spawn_agent: { verb: 'Subagent', bucket: 'other', icon: Sparkles },
  agent_list: { verb: 'Agents', bucket: 'other', icon: Sparkles },
  agent_wait: { verb: 'Wait agent', bucket: 'other', icon: Sparkles },
  agent_kill: { verb: 'Stop agent', bucket: 'other', icon: Sparkles },
  agent_worktree: { verb: 'Worktree', bucket: 'other', icon: Sparkles },
  agent_message: { verb: 'Handoff', bucket: 'other', icon: Sparkles },
  orchestrate_control: { verb: 'Orchestrate', bucket: 'other', icon: Sparkles },
  ask_user: { verb: 'Asked', bucket: 'other', icon: MessageSquare },
  execution_plan: { verb: 'Plan', bucket: 'other', icon: ListChecks },
  brainstorm_spec: { verb: 'Spec', bucket: 'other', icon: Layers },
  plan_approved: { verb: 'Approved', bucket: 'other', icon: CheckCircle2 },
  changed_files: { verb: 'Changed', bucket: 'edit', icon: FileCode2 },
  session_task: { verb: 'Tasks', bucket: 'other', icon: ListChecks },
  zpowers: { verb: 'Workflow', bucket: 'other', icon: Sparkles },
  zsearch_recall: { verb: 'Recall', bucket: 'search', icon: Search },
  knowledge_catalog: { verb: 'Catalog', bucket: 'search', icon: Search },
  session_search: { verb: 'History', bucket: 'search', icon: Search },
  memory_tool: { verb: 'Memory', bucket: 'other', icon: Brain },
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
  'question',
  'pattern',
  'url',
  'topic',
  'slug',
  'skill',
  'action',
  'tool',
  'name',
  'title',
  'goal',
  'summary',
  'label',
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

function collapseWhitespace(raw: string): string {
  let out = ''
  let prevSpace = false
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i]
    const isWs = ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r'
    if (isWs) {
      if (!prevSpace && out.length > 0) out += ' '
      prevSpace = true
    } else {
      out += ch
      prevSpace = false
    }
  }
  return out.trim()
}

function humanizeToolName(raw: string): string {
  const trimmed = raw.trim()
  const lower = trimmed.toLowerCase()
  const stripped =
    lower.startsWith('tool-') || lower.startsWith('tool_') ? trimmed.slice(5) : trimmed
  let spaced = ''
  for (let i = 0; i < stripped.length; i++) {
    const ch = stripped[i]
    spaced += ch === '_' || ch === '-' ? ' ' : ch
  }
  const words = collapseWhitespace(spaced)
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : 'Tool'
}

function stripWwwPrefix(host: string): string {
  return host.toLowerCase().startsWith('www.') ? host.slice(4) : host
}

export function getToolDescriptor(name?: string): ToolDescriptor {
  const safeName = typeof name === 'string' ? name : ''
  const low = safeName.trim().toLowerCase()
  const known = TOOL_DESCRIPTOR_TABLE[low]
  if (known) return known
  if (low.includes('__') || low.startsWith('mcp')) {
    return { verb: 'MCP', bucket: 'other', icon: Plug }
  }
  return { verb: humanizeToolName(safeName), bucket: 'other', icon: Wrench }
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
      let clean = collapseWhitespace(val)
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
          clean = `${stripWwwPrefix(u.hostname)}${u.pathname !== '/' ? u.pathname : ''}`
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
      let clean = collapseWhitespace(fallbackVal)
      const isFile = Boolean(desc.isFileTarget)
      if (isFile && clean.includes('/')) {
        const parts = clean.split('/').filter(Boolean)
        clean = parts[parts.length - 1] || clean
      }
      if (clean.startsWith('http')) {
        try {
          const u = new URL(clean)
          clean = `${stripWwwPrefix(u.hostname)}${u.pathname !== '/' ? u.pathname : ''}`
        } catch {
          // Keep truncated URL
        }
      }
      if (clean.length > 68) clean = `${clean.slice(0, 68)}…`
      return { text: clean, isFile }
    }
  }

  if (unwrapped.args_preview && !unwrapped.args_preview.trim().startsWith('{')) {
    const clean = collapseWhitespace(unwrapped.args_preview)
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

const WORKED_FOR_LABEL_PRESETS: Readonly<Record<string, string>> = {
  worked_for: 'Worked for',
  completed_in: 'Completed in',
  crafted_in: 'Crafted in',
  solved_in: 'Solved in',
  engineered_in: 'Engineered in',
  processed_in: 'Processed in',
}

export function resolveWorkedForPrefix(chatSlot?: ComponentSlots['chat_page']): string {
  const preset = chatSlot?.worked_for_label_preset || 'worked_for'
  if (preset === 'custom') {
    const custom = chatSlot?.worked_for_custom_label?.trim()
    if (custom) return custom
  }
  return WORKED_FOR_LABEL_PRESETS[preset] || 'Worked for'
}

const AGENT_ACTIVITY_LABEL_PRESETS: Readonly<Record<string, string>> = {
  agent_activity: 'Agent Activity',
  tool_trace: 'Tool Trace',
  execution_log: 'Execution Log',
  actions_taken: 'Actions Taken',
  steps_run: 'Steps Run',
  workbench: 'Workbench',
}

export function resolveAgentActivityLabel(chatSlot?: ComponentSlots['chat_page']): string {
  const preset = chatSlot?.agent_activity_label_preset || 'agent_activity'
  if (preset === 'custom') {
    const custom = chatSlot?.agent_activity_custom_label?.trim()
    if (custom) return custom
  }
  return AGENT_ACTIVITY_LABEL_PRESETS[preset] || 'Agent Activity'
}

export function summarizeWorkEntries(
  entries: readonly ExecutionTimelineEntry[],
  opts?: {
    totalDurationMs?: number
    includeWorkedPrefix?: boolean
    prefixWord?: 'Worked' | 'Working'
    prefixPhrase?: string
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
  const customPhrase = opts?.prefixPhrase?.trim()
  const prefix = opts?.prefixWord ?? 'Worked'
  const leadPhrase = customPhrase || `${prefix} for`
  const shortLead = customPhrase || prefix
  if (dur && summary) return `${leadPhrase} ${dur} · ${summary}`
  if (dur) return `${leadPhrase} ${dur}`
  if (summary) return `${shortLead} · ${summary}`
  return prefix === 'Working' ? 'Working' : 'Completed steps'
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

type TreeRailStyle =
  | 'curved'
  | 'hierarchy_line'
  | 'ai_elements_cot'
  | 'dissolve_progress'
  | 'lp_check_timeline'
  | 'lp_route_pulse'
  | 'straight'
  | 'dotted'
  | 'step_nodes'
  | 'minimal'
type TreeRailAnimation = 'none' | 'dissolve_flow' | 'progressive_fill' | 'pulse_travel' | 'check_pop'
type TreeRailDensity = 'compact' | 'balanced' | 'spacious'
type TreeStepStatus = 'done' | 'active' | 'pending'

const TREE_RAIL_COLOR_PALETTE: Readonly<Record<string, string>> = {
  theme_border: 'color-mix(in srgb, var(--border-strong) 72%, transparent)',
  theme_accent: 'color-mix(in srgb, var(--accent) 78%, transparent)',
  foreground: 'color-mix(in srgb, var(--fg) 58%, transparent)',
  muted: 'color-mix(in srgb, var(--muted) 60%, transparent)',
  emerald: 'rgba(16, 185, 129, 0.72)',
  cyan: 'rgba(6, 182, 212, 0.72)',
  amber: 'rgba(245, 158, 11, 0.75)',
}

export function resolveTreeRailColor(chatSlot?: ComponentSlots['chat_page']): string {
  const custom = chatSlot?.agent_tree_rail_color?.trim()
  if (custom) return custom
  const tone = chatSlot?.agent_tree_rail_color_tone || 'theme_border'
  if (tone === 'theme_border' && chatSlot?.agent_tree_rail_style === 'hierarchy_line') {
    return 'color-mix(in srgb, var(--border) 62%, transparent)'
  }
  return TREE_RAIL_COLOR_PALETTE[tone] || TREE_RAIL_COLOR_PALETTE.theme_border
}

const TREE_DENSITY_PAD: Readonly<Record<TreeRailDensity, string>> = {
  compact: 'py-[1px]',
  balanced: 'py-[3px]',
  spacious: 'py-[6px]',
}

const TRACE_MOTION_EASE = [0.22, 1, 0.36, 1] as const

function SmoothDisclosure({
  open,
  children,
  className,
  duration = 0.24,
}: {
  open: boolean
  children: ReactNode
  className?: string
  duration?: number
}) {
  const reduce = useReducedMotion() ?? false
  return (
    <AnimatePresence initial={false}>
      {open ? (
        <motion.div
          initial={reduce ? false : { opacity: 0, height: 0 }}
          animate={{ opacity: 1, height: 'auto' }}
          exit={reduce ? { opacity: 0 } : { opacity: 0, height: 0 }}
          transition={{
            height: { duration: reduce ? 0 : duration, ease: TRACE_MOTION_EASE },
            opacity: {
              duration: reduce ? 0 : Math.min(duration * 0.78, 0.18),
              ease: TRACE_MOTION_EASE,
            },
          }}
          className={cn('overflow-hidden will-change-[height,opacity]', className)}
        >
          {children}
        </motion.div>
      ) : null}
    </AnimatePresence>
  )
}

function TreeRailRow({
  isLast,
  railStyle = 'curved',
  railAnimation = 'none',
  density = 'balanced',
  railColor = TREE_RAIL_COLOR_PALETTE.theme_border,
  stepIcon,
  stepStatus = 'done',
  stepIndex = 0,
  animateEnter = false,
  children,
}: {
  isLast: boolean
  railStyle?: TreeRailStyle
  railAnimation?: TreeRailAnimation
  density?: TreeRailDensity
  railColor?: string
  stepIcon?: ReactNode
  stepStatus?: TreeStepStatus
  stepIndex?: number
  animateEnter?: boolean
  children: ReactNode
}) {
  const reduce = useReducedMotion() ?? false
  const padCls = TREE_DENSITY_PAD[density] || TREE_DENSITY_PAD.balanced
  const isTimelineStyle =
    railStyle === 'dissolve_progress' ||
    railStyle === 'lp_check_timeline' ||
    railStyle === 'lp_route_pulse'
  const indentCls =
    railStyle === 'minimal'
      ? 'pl-2'
      : railStyle === 'hierarchy_line'
        ? 'pl-3'
        : railStyle === 'ai_elements_cot' || railStyle === 'step_nodes' || isTimelineStyle
          ? 'pl-7'
          : 'pl-6'
  const spineAnimCls =
    railAnimation !== 'none' ? `zenko-rail-spine-${railAnimation}` : ''
  const nodeAnimCls =
    railAnimation !== 'none' ? `zenko-rail-node-${railAnimation}` : ''
  const stepDelayStyle = {
    '--rail-step-idx': stepIndex,
    '--rail-accent': 'var(--accent)',
    '--rail-base': railColor,
  } as React.CSSProperties

  const RowEl = animateEnter && !reduce ? motion.div : 'div'
  const enterProps =
    animateEnter && !reduce
      ? {
          initial: { opacity: 0, y: 4 },
          animate: { opacity: 1, y: 0 },
          transition: { duration: 0.2, ease: TRACE_MOTION_EASE },
        }
      : {}

  return (
    <RowEl
      {...enterProps}
      data-slot="agent-tree-row"
      data-rail-style={railStyle}
      data-rail-anim={railAnimation}
      data-step-status={stepStatus}
      data-rail-color={railColor}
      style={stepDelayStyle}
      className={cn('relative flex min-w-0 items-start', indentCls)}
    >
      {railStyle === 'hierarchy_line' ? (
        <span
          aria-hidden="true"
          className={cn(
            'pointer-events-none absolute left-[3px] top-0 bottom-0 w-px origin-left scale-x-[0.8]',
            spineAnimCls,
          )}
          style={{ backgroundColor: railColor }}
        />
      ) : null}

      {railStyle === 'curved' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn('pointer-events-none absolute left-[7px] top-0 bottom-0 w-px', spineAnimCls)}
              style={{ backgroundColor: railColor }}
            />
          ) : null}
          <span
            aria-hidden="true"
            className={cn(
              'pointer-events-none absolute left-[7px] top-0 h-[15px] w-3.5 rounded-bl-[8px] border-b border-l',
              nodeAnimCls,
            )}
            style={{ borderColor: railColor }}
          />
        </>
      ) : null}

      {railStyle === 'straight' ? (
        <>
          <span
            aria-hidden="true"
            className={cn(
              'pointer-events-none absolute left-[7px] top-0 w-px',
              isLast ? 'h-[14px]' : 'bottom-0',
              spineAnimCls,
            )}
            style={{ backgroundColor: railColor }}
          />
          <span
            aria-hidden="true"
            className={cn('pointer-events-none absolute left-[7px] top-[14px] h-px w-3', nodeAnimCls)}
            style={{ backgroundColor: railColor }}
          />
        </>
      ) : null}

      {railStyle === 'dotted' ? (
        <span
          aria-hidden="true"
          className={cn(
            'pointer-events-none absolute left-[7px] top-0 border-l border-dashed',
            isLast ? 'h-[15px]' : 'bottom-0',
            spineAnimCls,
          )}
          style={{ borderColor: railColor }}
        />
      ) : null}

      {railStyle === 'step_nodes' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn('pointer-events-none absolute left-[8.5px] top-[21px] bottom-0 w-px', spineAnimCls)}
              style={{ backgroundColor: railColor }}
            />
          ) : null}
          <span
            aria-hidden="true"
            data-slot="tree-rail-node-icon"
            className={cn(
              'pointer-events-none absolute left-0 top-[3.5px] flex size-[18px] items-center justify-center rounded-full border bg-[var(--bg)] text-[var(--muted)]',
              nodeAnimCls,
            )}
            style={{ borderColor: railColor }}
          >
            {stepIcon ?? <Sparkles className="size-[10px]" />}
          </span>
        </>
      ) : null}

      {railStyle === 'ai_elements_cot' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn('pointer-events-none absolute left-[8.5px] top-[20px] bottom-0 w-px', spineAnimCls)}
              style={{ backgroundColor: railColor }}
            />
          ) : null}
          <span
            aria-hidden="true"
            data-slot="tree-rail-node-icon"
            data-borderless-icon="true"
            className={cn(
              'pointer-events-none absolute left-0 top-[3.5px] flex size-[18px] items-center justify-center bg-[var(--bg)] text-[var(--fg)]/80',
              nodeAnimCls,
            )}
          >
            {stepIcon ?? <Sparkles className="size-[11px]" />}
          </span>
        </>
      ) : null}

      {railStyle === 'dissolve_progress' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn(
                'pointer-events-none absolute left-[8.5px] top-[20px] bottom-0 w-[1.5px] overflow-hidden rounded-full',
                spineAnimCls || 'zenko-rail-spine-dissolve_flow',
              )}
              style={{
                background:
                  stepStatus === 'done'
                    ? `linear-gradient(to bottom, var(--accent), color-mix(in srgb, var(--accent) 45%, ${railColor}))`
                    : railColor,
              }}
            />
          ) : null}
          <span
            aria-hidden="true"
            data-slot="tree-rail-node-icon"
            className={cn(
              'pointer-events-none absolute left-[1.5px] top-[5px] flex size-[15px] items-center justify-center rounded-full transition-all',
              stepStatus === 'active'
                ? 'zenko-dissolve-step-active bg-[color-mix(in_srgb,var(--accent)_18%,var(--bg))] text-[var(--accent)]'
                : stepStatus === 'done'
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
              nodeAnimCls,
            )}
          >
            {stepStatus === 'done' ? (
              <Check className="size-[9.5px] stroke-[2.6]" />
            ) : stepStatus === 'active' ? (
              <span className="size-[6px] rounded-full bg-[var(--accent)]" />
            ) : (
              <span className="size-[5px] rounded-full bg-[var(--muted)]/55" />
            )}
          </span>
        </>
      ) : null}

      {railStyle === 'lp_check_timeline' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn(
                'pointer-events-none absolute left-[8.5px] top-[21px] bottom-0 w-[2px] rounded-full',
                spineAnimCls || 'zenko-rail-spine-progressive_fill',
              )}
              style={{
                backgroundColor: stepStatus === 'done' ? 'var(--accent)' : railColor,
              }}
            />
          ) : null}
          <span
            aria-hidden="true"
            data-slot="tree-rail-node-icon"
            className={cn(
              'pointer-events-none absolute left-[0.5px] top-[4px] flex size-[17px] items-center justify-center rounded-full transition-transform',
              stepStatus === 'done'
                ? 'bg-[var(--accent)] text-[var(--primary-fg)] shadow-[0_0_0_2px_var(--bg)]'
                : stepStatus === 'active'
                  ? 'zenko-lp-node-pulse border-2 border-[var(--accent)] bg-[var(--bg)] text-[var(--accent)]'
                  : 'border border-[var(--border-strong)] bg-[var(--bg)] text-[var(--muted)]',
              nodeAnimCls || (stepStatus === 'done' ? 'zenko-rail-node-check_pop' : ''),
            )}
          >
            {stepStatus === 'done' ? (
              <Check className="size-[10px] stroke-[2.6]" />
            ) : stepStatus === 'active' ? (
              <span className="size-[5px] rounded-full bg-[var(--accent)]" />
            ) : (
              <span className="size-[4px] rounded-full bg-[var(--muted)]/45" />
            )}
          </span>
        </>
      ) : null}

      {railStyle === 'lp_route_pulse' ? (
        <>
          {!isLast ? (
            <span
              aria-hidden="true"
              className={cn(
                'pointer-events-none absolute left-[8.5px] top-[19px] bottom-0 w-[2px] overflow-hidden rounded-full',
                spineAnimCls || 'zenko-rail-spine-pulse_travel',
              )}
              style={{
                backgroundColor:
                  stepStatus === 'done'
                    ? 'color-mix(in srgb, var(--accent) 55%, var(--border))'
                    : railColor,
              }}
            >
              <span className="zenko-route-traveler block h-4 w-full rounded-full" />
            </span>
          ) : null}
          <span
            aria-hidden="true"
            data-slot="tree-rail-node-icon"
            className={cn(
              'pointer-events-none absolute left-[1.5px] top-[5px] flex size-[15px] items-center justify-center rounded-full',
              stepStatus === 'active'
                ? 'zenko-lp-node-pulse border-2 border-[var(--accent)] bg-[var(--bg)]'
                : stepStatus === 'done'
                  ? 'border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_18%,var(--bg))] text-[var(--accent)]'
                  : 'border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
              nodeAnimCls,
            )}
          >
            <span
              className="size-[5px] rounded-full"
              style={{
                backgroundColor:
                  stepStatus === 'pending' ? 'var(--muted)' : 'var(--accent)',
              }}
            />
          </span>
        </>
      ) : null}

      <div className={cn('min-w-0 flex-1 overflow-x-hidden', padCls)}>{children}</div>
    </RowEl>
  )
}

function splitReasoningToActivityItems(text: string): BeuiAgentActivityItem[] {
  const paragraphs = text
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
  if (paragraphs.length === 0) {
    return [{ id: 'thought-0', type: 'text', content: text.trim() || 'Reasoning…' }]
  }
  return paragraphs.map((line, idx) => ({
    id: `thought-${idx}`,
    type: 'text',
    content: line,
  }))
}

function mapToolsToBeuiActivityItems(tools: readonly NormalizedToolStep[]): BeuiAgentActivityItem[] {
  return tools.map((rawT) => {
    const t = unwrapNormalizedTool(rawT)
    const desc = getToolDescriptor(t.name)
    const target = extractTargetLabel(t)
    const action =
      desc.bucket === 'read'
        ? 'read'
        : desc.bucket === 'edit'
          ? 'edit'
          : desc.bucket === 'run'
            ? 'run'
            : desc.verb.toLowerCase()
    return {
      id: t.id,
      type: 'tool',
      action,
      target: target.text || desc.verb,
    }
  })
}

const THOUGHT_VARIANT_CONTAINER: Readonly<Record<string, string>> = {
  minimal: '',
  inline: 'border-l-2 border-[var(--accent)]/55 pl-2.5',
  card: 'rounded-lg border border-[var(--border)] bg-[var(--card)]/75 px-3 py-2',
  terminal_monologue:
    'rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85 px-3 py-2 font-mono',
}

const THOUGHT_AUTO_COLLAPSE_SETTLE_MS = 600

const ThoughtTreeRow = memo(function ThoughtTreeRow({
  entry,
  startedAt,
  variant = 'minimal',
  streamStyle = 'transitions_reasoning',
  liveVisibility = 'auto_collapse',
  showIcons = true,
  showDurations = true,
  chromeClass,
  suppressActiveTitle = false,
  flushInRail = false,
  keepOpenWhileWorking = false,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'thinking' }>
  startedAt?: number
  variant?: string
  streamStyle?: string
  liveVisibility?: 'auto_collapse' | 'always_hide' | 'always_show'
  showIcons?: boolean
  showDurations?: boolean
  chromeClass?: string
  suppressActiveTitle?: boolean
  flushInRail?: boolean
  keepOpenWhileWorking?: boolean
}) {
  const isStreaming = Boolean(entry.active)
  const wantOpen = isStreaming || keepOpenWhileWorking
  const showActiveThinkingTitle = isStreaming && !suppressActiveTitle
  const normVariant = normalizeReasoningVariant(variant)
  const normStream = normalizeReasoningStreamStyle(streamStyle)
  const autoOpenOnStream = liveVisibility !== 'always_hide'
  const resolveAutoOpen = (wanted: boolean) =>
    liveVisibility === 'always_hide'
      ? false
      : liveVisibility === 'always_show'
        ? true
        : wanted
  const [autoOpen, setAutoOpen] = useState<boolean>(() => resolveAutoOpen(wantOpen))
  const [manualOpen, setManualOpen] = useState<boolean | null>(null)
  const prevWantOpenRef = useRef(wantOpen)

  useEffect(() => {
    setManualOpen(null)
    setAutoOpen(resolveAutoOpen(wantOpen))
  }, [liveVisibility])

  useEffect(() => {
    const wasWanted = prevWantOpenRef.current
    prevWantOpenRef.current = wantOpen
    if (liveVisibility !== 'auto_collapse') return
    if (wantOpen) {
      setAutoOpen(true)
      return
    }
    if (!wasWanted) return
    const timer = window.setTimeout(() => {
      setManualOpen(null)
      setAutoOpen(false)
    }, THOUGHT_AUTO_COLLAPSE_SETTLE_MS)
    return () => window.clearTimeout(timer)
  }, [wantOpen, liveVisibility])

  const open = manualOpen ?? autoOpen
  const hasText = entry.text.trim().length > 0
  const toggleManual = () => {
    if (!hasText) return
    setManualOpen((prev) => !(prev ?? autoOpen))
  }
  const { ms } = useChatcnElapsed({
    running: isStreaming,
    startedAt: isStreaming ? startedAt : undefined,
    durationMs: entry.durationMs,
  })
  const durLabel = showDurations ? formatCompactDuration(ms ?? entry.durationMs) : ''

  // Explicit Thinking Styles that own their full disclosure frame (`kokonut_reasoning`, `terminal_monologue`)
  if (normVariant === 'kokonut_reasoning') {
    return (
      <div
        data-slot="reasoning"
        data-variant="kokonut_reasoning"
        data-stream-style={normStream}
        data-live-visibility={liveVisibility}
        className="min-w-0"
      >
        <KokonutReasoning
          title={showActiveThinkingTitle ? 'Thinking' : 'Thought process'}
          content={entry.text}
          durationLabel={durLabel || undefined}
          streaming={isStreaming}
          open={open}
          onOpenChange={(next) => setManualOpen(next)}
          defaultOpen={open}
          autoOpenOnStream={autoOpenOnStream}
          className={chromeClass}
        />
      </div>
    )
  }

  if (normVariant === 'terminal_monologue') {
    return (
      <div
        data-slot="reasoning"
        data-variant="terminal_monologue"
        data-stream-style={normStream}
        data-live-visibility={liveVisibility}
        className={cn('min-w-0', THOUGHT_VARIANT_CONTAINER.terminal_monologue, chromeClass)}
      >
        <button
          type="button"
          onClick={toggleManual}
          aria-expanded={open}
          className={cn(
            'flex w-full min-w-0 items-center justify-between gap-2 text-left text-[11px] uppercase tracking-wider transition-colors',
            hasText ? 'cursor-pointer' : 'cursor-default',
            isStreaming
              ? 'text-[var(--accent)]'
              : 'text-[var(--accent)]/90 hover:text-[var(--accent)]',
          )}
        >
          <span className="inline-flex min-w-0 items-center gap-2">
            <span>{showActiveThinkingTitle ? '$ thinking' : '$ thought'}</span>
            {durLabel ? (
              <span className="text-[10.5px] normal-case tabular-nums text-[var(--muted)]">
                {durLabel}
              </span>
            ) : null}
          </span>
          {hasText ? (
            <ChevronDown
              aria-hidden="true"
              className={cn(
                'size-3.5 shrink-0 text-[var(--muted)] transition-transform duration-150',
                open && 'rotate-180',
              )}
            />
          ) : null}
        </button>
        <SmoothDisclosure open={open && hasText} duration={0.22}>
          <div className="mt-1.5 min-w-0">
            <WorkedForThoughtsStreamBody
              text={entry.text}
              streamStyle="terminal_monologue"
              maxHeightPx={isStreaming ? 104 : 180}
              streaming={isStreaming}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  // Default `minimal` Thinking Style delegates directly to the active Reasoning Stream component
  if (normVariant === 'minimal') {
    if (normStream === 'beui_agent_activity') {
      const secs = Math.max(1, Math.round((ms ?? entry.durationMs ?? 1000) / 1000))
      return (
        <div
          data-slot="reasoning"
          data-variant="minimal"
          data-stream-style="beui_agent_activity"
          data-live-visibility={liveVisibility}
          className="min-w-0"
        >
          <BeuiAgentActivity
            items={splitReasoningToActivityItems(entry.text)}
            contentType="text"
            status={isStreaming ? 'working' : 'complete'}
            duration={secs}
            open={open}
            onOpenChange={(next) => setManualOpen(next)}
            defaultOpen={open}
            collapseOnComplete={liveVisibility === 'auto_collapse' && !keepOpenWhileWorking}
            maxHeight={168}
            className={chromeClass}
          />
        </div>
      )
    }

    if (normStream === 'aicss_thinking_reasoning') {
      return (
        <div
          data-slot="reasoning"
          data-variant="minimal"
          data-stream-style="aicss_thinking_reasoning"
          data-live-visibility={liveVisibility}
          className="min-w-0"
        >
          <AiCssThinkingReasoning
            title={showActiveThinkingTitle ? 'Thinking' : 'Thought process'}
            content={entry.text}
            durationLabel={durLabel || undefined}
            streaming={isStreaming}
            open={open}
            onOpenChange={(next) => setManualOpen(next)}
            defaultOpen={open}
            autoOpenOnStream={autoOpenOnStream}
            scrollable={true}
            flush={flushInRail}
            hideIcon={!showIcons}
            maxHeightPx={isStreaming ? 104 : 180}
            className={chromeClass}
          />
        </div>
      )
    }

    if (normStream === 'transitions_reasoning') {
      return (
        <div
          data-slot="reasoning"
          data-variant="minimal"
          data-stream-style="transitions_reasoning"
          data-live-visibility={liveVisibility}
          className="min-w-0"
        >
          <TransitionsReasoningStream
            text={entry.text}
            streaming={isStreaming}
            title={showActiveThinkingTitle ? 'Thinking' : 'Thought process'}
            durationLabel={durLabel || undefined}
            open={open}
            onOpenChange={(next) => setManualOpen(next)}
            defaultOpen={open}
            autoOpenOnStream={autoOpenOnStream}
            flush={flushInRail}
            hideIcon={!showIcons}
            height={104}
            className={chromeClass}
          />
        </div>
      )
    }
  }

  // `inline`, `card`, or `minimal` + (`accent_rail_scroll` | `terminal_monologue`)
  const variantCls = THOUGHT_VARIANT_CONTAINER[normVariant] || ''

  return (
    <div
      data-slot="reasoning"
      data-variant={normVariant}
      data-stream-style={normStream}
      data-live-visibility={liveVisibility}
      className={cn('min-w-0', variantCls, chromeClass)}
    >
      <button
        type="button"
        onClick={toggleManual}
        aria-expanded={open}
        className={cn(
          'group/thought flex w-full min-w-0 items-center gap-2 text-left text-[13px] leading-5 transition-colors',
          hasText ? 'cursor-pointer' : 'cursor-default',
          isStreaming
            ? 'text-[var(--fg)]'
            : 'text-[var(--muted)] hover:text-[var(--fg)]',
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
        {showActiveThinkingTitle ? (
          <ShimmerText active={true}>Thinking</ShimmerText>
        ) : (
          <span className="font-normal">Thought process</span>
        )}
        {durLabel ? (
          <span className="font-mono text-[12px] tabular-nums text-[var(--muted)]/65">
            {durLabel}
          </span>
        ) : null}
        {hasText ? (
          <ChevronRight
            aria-hidden="true"
            className={cn(
              'ml-auto size-3.5 shrink-0 text-[var(--muted)]/65 transition-transform duration-200',
              open && 'rotate-90 text-[var(--muted)]',
            )}
          />
        ) : null}
      </button>

      <SmoothDisclosure open={open && hasText} duration={0.22}>
        <div className="mt-1.5 min-w-0">
          <WorkedForThoughtsStreamBody
            text={entry.text}
            streamStyle={normStream}
            maxHeightPx={isStreaming ? 104 : 180}
            hideLeftRail={normVariant === 'inline'}
            streaming={isStreaming}
          />
        </div>
      </SmoothDisclosure>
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
  hideRowIcon = false,
  dockedApprovals = false,
}: {
  tool: NormalizedToolStep
  chatSlot: ComponentSlots['chat_page']
  approval?: ApprovalRecord
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  hideRowIcon?: boolean
  dockedApprovals?: boolean
}) {
  const tool = unwrapNormalizedTool(rawTool)
  const desc = getToolDescriptor(tool.name)
  const Icon = desc.icon
  const target = extractTargetLabel(tool)
  const [expanded, setExpanded] = useState(Boolean(approval))
  const showIcons = chatSlot.agent_tree_show_icons !== false && !hideRowIcon
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const durLabel = showDurations ? formatCompactDuration(tool.duration_ms) : ''
  const rawToolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const rowVariantCls = TOOL_ROW_VARIANT_CONTAINER[rawToolVariant] || ''

  if (approval && dockedApprovals) {
    return (
      <div
        data-slot="agent-tool-row"
        data-approval-docked="true"
        className="flex min-w-0 items-center gap-2 py-0.5 text-[13px] leading-5 text-[var(--muted)]"
      >
        {showIcons ? <Icon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" /> : null}
        <span className="shrink-0 font-medium text-[var(--fg)]/90">{desc.verb}</span>
        {target.text ? (
          <span className="min-w-0 truncate rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg)]/85">
            {target.text}
          </span>
        ) : null}
        <span className="ml-auto shrink-0 rounded border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_10%,transparent)] px-1.5 py-px font-mono text-[10px] text-[var(--accent)]">
          Awaiting approval
        </span>
      </div>
    )
  }

  if (approval) {
    return (
      <ChatCnToolRenderer
        tool={tool}
        chatSlot={chatSlot}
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

  if (rawToolVariant === 'reactbits_call_chip') {
    const rbStatus =
      tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'done'
    return (
      <div
        data-slot="agent-tool-row"
        data-variant="reactbits_call_chip"
        className="min-w-0 overflow-hidden"
      >
        <ReactBitsCallChip
          mode="row"
          status={rbStatus}
          label={desc.verb}
          target={target.text || tool.name}
          durationMs={tool.duration_ms}
          showDuration={showDurations}
          expanded={expanded}
          onClick={() => setExpanded((o) => !o)}
          onRetry={
            onRetryTool ? () => onRetryTool(tool.name, tool.args_preview) : undefined
          }
          icon={showIcons ? <Icon aria-hidden="true" className="size-3.5 shrink-0" /> : undefined}
          trailing={
            <>
              <ToolHeaderStatusIndicator
                status={rbStatus}
                durationMs={tool.duration_ms}
                chatSlot={chatSlot}
                rawToolVariant={rawToolVariant}
              />
              <ChevronRight
                aria-hidden="true"
                className={cn(
                  'size-3.5 text-[var(--muted)]/65 transition-transform duration-150',
                  expanded && 'rotate-90 text-[var(--fg)]',
                )}
              />
            </>
          }
          className={toolChrome}
        />
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (
    rawToolVariant === 'inline_aui_merged' ||
    rawToolVariant === 'beui_aui_merged' ||
    rawToolVariant === 'inline_aui_run_status' ||
    rawToolVariant === 'beui_aui_run_status'
  ) {
    const isBeuiMerged =
      rawToolVariant === 'beui_aui_merged' || rawToolVariant === 'beui_aui_run_status'
    const isRun = tool.status === 'running'
    const isErr = tool.status === 'error'
    const toolStatus = isRun ? 'running' : isErr ? 'error' : 'done'
    return (
      <div
        data-slot="agent-tool-row"
        data-variant={rawToolVariant}
        className={cn(
          'min-w-0 overflow-hidden',
          isBeuiMerged &&
            'rounded-[var(--radius-sm)] border border-[var(--border)]/65 bg-[var(--surface)]/50 transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--surface)]/85',
          toolChrome,
        )}
      >
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          aria-expanded={expanded}
          className={cn(
            'group/tool flex w-full min-w-0 cursor-pointer items-center gap-2 text-left text-[13px] leading-5 text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
            isBeuiMerged ? 'px-2.5 py-1.5' : 'py-0.5',
          )}
        >
          {showIcons ? (
            isBeuiMerged ? (
              <span
                aria-hidden="true"
                className={cn(
                  'flex size-5 shrink-0 items-center justify-center rounded-md border bg-[var(--card)] transition-colors',
                  isErr
                    ? 'border-[var(--destructive)]/50 text-[var(--destructive)]'
                    : isRun
                      ? 'border-[var(--accent)]/50 text-[var(--accent)]'
                      : 'border-[var(--border)] text-[var(--muted)] group-hover/tool:text-[var(--accent)]',
                )}
              >
                {isRun ? (
                  <Loader2 className="size-3 animate-spin" />
                ) : isErr ? (
                  <CircleX className="size-3" />
                ) : (
                  <Icon className="size-3" />
                )}
              </span>
            ) : isRun ? (
              <Loader2
                aria-hidden="true"
                className="size-3.5 shrink-0 animate-spin text-[var(--accent)]"
              />
            ) : isErr ? (
              <CircleX aria-hidden="true" className="size-3.5 shrink-0 text-[var(--destructive)]" />
            ) : (
              <Icon
                aria-hidden="true"
                className="size-3.5 shrink-0 text-[var(--muted)]/85 group-hover/tool:text-[var(--accent)]"
              />
            )
          ) : null}

          <span className="shrink-0 font-medium text-[var(--fg)]/88">
            {isRun ? <ShimmerText active={true}>{`${desc.verb}…`}</ShimmerText> : desc.verb}
          </span>

          {target.text ? (
            <span
              className={cn(
                'inline-flex max-w-[340px] min-w-0 items-center gap-1.5 rounded-md border px-1.5 py-0.5 font-mono text-[11.5px]',
                isBeuiMerged
                  ? 'border-[var(--border)]/75 bg-[var(--card)]/85 text-[var(--fg)]/88'
                  : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]/90',
              )}
            >
              {target.isFile && showIcons ? (
                <FileText aria-hidden="true" className="size-3 shrink-0 text-[var(--muted)]" />
              ) : null}
              <span className="truncate">{target.text}</span>
            </span>
          ) : null}

          <span className="ml-auto inline-flex shrink-0 items-center gap-1.5">
            <ToolHeaderStatusIndicator
              status={toolStatus}
              durationMs={tool.duration_ms}
              chatSlot={chatSlot}
              rawToolVariant={rawToolVariant}
            />
            <ChevronRight
              aria-hidden="true"
              className={cn(
                'size-3.5 text-[var(--muted)]/65 transition-transform duration-150',
                expanded && 'rotate-90 text-[var(--fg)]',
              )}
            />
          </span>
        </button>

        <SmoothDisclosure open={expanded} duration={0.22}>
          <div
            className={cn(
              'min-w-0',
              isBeuiMerged
                ? 'border-t border-[var(--border)]/60 px-2.5 pb-2.5 pt-2'
                : 'mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3',
            )}
          >
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (rawToolVariant === 'aui_tool_call') {
    return (
      <AuiToolCall
        label={desc.verb}
        activeLabel={`${desc.verb}…`}
        query={target.text || tool.name}
        request={tool.args_preview || JSON.stringify(tool.raw_args || {})}
        result={tool.diff || tool.content || ''}
        running={tool.status === 'running'}
        failed={tool.status === 'error'}
        open={expanded}
        onOpenChange={setExpanded}
        className={toolChrome}
      />
    )
  }

  if (rawToolVariant === 'easeui_tool_chip') {
    return (
      <div data-slot="agent-tool-row" data-variant="easeui_tool_chip" className="min-w-0 overflow-hidden">
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          className="inline-flex max-w-full cursor-pointer text-left"
        >
          <EaseToolChip
            label={target.text ? `${desc.verb} · ${target.text}` : desc.verb}
            status={tool.status === 'running' ? 'running' : 'done'}
            className={cn('max-w-full truncate', toolChrome)}
          />
        </button>
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (rawToolVariant === 'beautifului_tool_chips') {
    const chipKind: 'think' | 'read' | 'write' | 'run' =
      desc.bucket === 'read' ? 'read' : desc.bucket === 'edit' ? 'write' : 'run'
    return (
      <div data-slot="agent-tool-row" data-variant="beautifului_tool_chips" className="min-w-0 overflow-hidden">
        <BeautifulUiToolChips
          inline
          onToggleStep={() => setExpanded((o) => !o)}
          className={toolChrome}
          steps={[
            {
              id: tool.id,
              kind: chipKind,
              label: desc.verb,
              chip: target.text || tool.name,
              detail: tool.diff || tool.content || tool.args_preview || undefined,
              status: tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'done',
            },
          ]}
        />
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (rawToolVariant === 'kokonut_tool_calls') {
    const isErr = tool.status === 'error'
    const isRun = tool.status === 'running'
    return (
      <div data-slot="agent-tool-row" data-variant="kokonut_tool_calls" className={cn('min-w-0 overflow-hidden', toolChrome)}>
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          className="group/tool flex w-full min-w-0 cursor-pointer items-center gap-2 overflow-hidden py-0.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
        >
          <span
            aria-hidden="true"
            className="flex size-5 shrink-0 items-center justify-center rounded-full border bg-[var(--card)]"
            style={{
              borderColor: isErr ? 'var(--destructive)' : 'var(--border)',
              color: isErr ? 'var(--destructive)' : 'var(--accent)',
            }}
          >
            {isRun ? <Loader2 className="size-2.5 animate-spin" /> : <Icon className="size-2.5" />}
          </span>
          <span className="shrink-0 font-medium text-[var(--fg)]/88">
            {isRun ? `${desc.verb}…` : desc.verb}
          </span>
          {target.text ? (
            <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--muted)]">
              {target.text}
            </span>
          ) : null}
          <span className="ml-auto inline-flex shrink-0 items-center">
            <ToolHeaderStatusIndicator
              status={isRun ? 'running' : isErr ? 'error' : 'done'}
              durationMs={tool.duration_ms}
              chatSlot={chatSlot}
              rawToolVariant={rawToolVariant}
            />
          </span>
        </button>
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-2.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (rawToolVariant === 'beui_activity') {
    const isErr = tool.status === 'error'
    const isRun = tool.status === 'running'
    return (
      <div data-slot="agent-tool-row" data-variant="beui_activity" className={cn('min-w-0 overflow-hidden', toolChrome)}>
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          className="group/tool flex w-full min-w-0 cursor-pointer items-center gap-2 overflow-hidden rounded-md px-1 py-0.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:bg-[var(--surface)]/70 hover:text-[var(--fg)]"
        >
          {isRun ? (
            <Loader2 aria-hidden="true" className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
          ) : isErr ? (
            <CircleX aria-hidden="true" className="size-3.5 shrink-0 text-[var(--destructive)]" />
          ) : (
            <Icon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/85 group-hover/tool:text-[var(--accent)]" />
          )}
          <span className="shrink-0 text-[var(--fg)]/85">{desc.verb}</span>
          {target.text ? (
            <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--muted)]/85">
              {target.text}
            </span>
          ) : null}
          <span className="ml-auto inline-flex shrink-0 items-center">
            <ToolHeaderStatusIndicator
              status={isRun ? 'running' : isErr ? 'error' : 'done'}
              durationMs={tool.duration_ms}
              chatSlot={chatSlot}
              rawToolVariant={rawToolVariant}
            />
          </span>
        </button>
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (
    rawToolVariant === 'chatcn_trace' ||
    rawToolVariant === 'chatcn_trace_group' ||
    rawToolVariant === 'shadcn_trace' ||
    rawToolVariant === 'aui_tool_timeline' ||
    rawToolVariant === 'aui_run_activity'
  ) {
    const isErr = tool.status === 'error'
    const isRun = tool.status === 'running'
    const isCompactTrace = chatSlot.chatcn_trace_density === 'compact'
    return (
      <div
        data-slot="agent-tool-row"
        data-variant={rawToolVariant}
        className={cn(
          'min-w-0 overflow-hidden',
          rawToolVariant === 'shadcn_trace' && 'rounded-md border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2 py-0.5',
          toolChrome,
        )}
      >
        <button
          type="button"
          onClick={() => setExpanded((o) => !o)}
          className={cn(
            'group/tool flex w-full min-w-0 cursor-pointer items-center gap-2 overflow-hidden text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
            isCompactTrace ? 'py-0' : 'py-0.5',
          )}
        >
          <span
            aria-hidden="true"
            className={cn(
              'size-1.5 shrink-0 rounded-full',
              isRun
                ? 'animate-pulse bg-[var(--accent)]'
                : isErr
                  ? 'bg-[var(--destructive)]'
                  : 'bg-[var(--accent)]/75',
            )}
          />
          {showIcons ? <Icon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/80" /> : null}
          <span className="shrink-0 font-medium text-[var(--fg)]/85">{desc.verb}</span>
          {target.text ? (
            <span className="min-w-0 flex-1 truncate rounded bg-[var(--surface)]/80 px-1.5 py-0.5 font-mono text-[11.5px] text-[var(--muted)]">
              {target.text}
            </span>
          ) : null}
          <span className="ml-auto inline-flex shrink-0 items-center">
            <ToolHeaderStatusIndicator
              status={isRun ? 'running' : isErr ? 'error' : 'done'}
              durationMs={tool.duration_ms}
              chatSlot={chatSlot}
              rawToolVariant={rawToolVariant}
            />
          </span>
        </button>
        <SmoothDisclosure open={expanded} duration={0.22}>
          <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
            <ChatCnToolRenderer
              tool={tool}
              chatSlot={chatSlot}
              variant="card"
              drawerOnly={true}
              diffStyle={chatSlot.diff_style}
              bashVariant={chatSlot.chatcn_tool_bash_variant}
              codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
              webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
              fileDiffChromeClass={fileDiffChrome}
              specialized={chatSlot.chatcn_specialized_tools !== false}
              showCommitCards={chatSlot.chatcn_show_commit_cards !== false}
              showSubagents={chatSlot.chatcn_show_subagents !== false}
              onRetryTool={onRetryTool}
            />
          </div>
        </SmoothDisclosure>
      </div>
    )
  }

  if (rawToolVariant === 'beui_tool_result') {
    const rawOutput = tool.diff || tool.content || tool.args_preview || 'Completed.'
    return (
      <BeuiToolResult
        tool={tool.name}
        title={target.text ? `${desc.verb} · ${target.text}` : desc.verb}
        status={
          tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'success'
        }
        kind={desc.bucket === 'run' ? 'terminal' : desc.bucket === 'read' ? 'request' : 'custom'}
        meta={durLabel || undefined}
        defaultOpen={expanded}
        className={toolChrome}
      >
        <BeuiToolResultOutput language={tool.diff ? 'diff' : 'bash'}>
          {rawOutput}
        </BeuiToolResultOutput>
      </BeuiToolResult>
    )
  }

  if (rawToolVariant === 'ai_elements_tool') {
    return (
      <AiElementsTool
        name={target.text ? `${desc.verb} · ${target.text}` : desc.verb}
        state={
          tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'completed'
        }
        input={tool.raw_args ?? tool.args_preview}
        output={tool.status === 'error' ? undefined : tool.diff || tool.content}
        errorText={tool.status === 'error' ? tool.content : undefined}
        className={toolChrome}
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

        <span className="ml-auto inline-flex shrink-0 items-center">
          <ToolHeaderStatusIndicator
            status={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'done'}
            durationMs={tool.duration_ms}
            chatSlot={chatSlot}
            rawToolVariant={rawToolVariant}
          />
        </span>
      </button>

      {expanded ? (
        <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3">
          <ChatCnToolRenderer
            tool={tool}
            chatSlot={chatSlot}
            variant="card"
            drawerOnly={true}
            diffStyle={chatSlot.diff_style}
            bashVariant={chatSlot.chatcn_tool_bash_variant}
            codeExecVariant={chatSlot.chatcn_tool_code_exec_variant}
            webSearchVariant={chatSlot.chatcn_tool_web_search_variant}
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
  hideIcon = false,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'compaction' }>
  hideIcon?: boolean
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
        {!hideIcon ? (
          <Gauge aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]/85" />
        ) : null}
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
      <SmoothDisclosure open={open && Boolean(detailText)} duration={0.22}>
        <div className="mt-1.5 ml-1.5 border-l border-[var(--border)] pl-3 text-[12px] leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
          {detailText}
        </div>
      </SmoothDisclosure>
    </div>
  )
})

/* ============================================================================
 * Phase Tree Block (Collapsible curved rail for a single work phase)
 * ========================================================================== */

interface FlatRailItem {
  key: string
  stepIcon?: ReactNode
  stepStatus?: TreeStepStatus
  node: ReactNode
}

function buildFlatRailItems({
  entries,
  startedAt,
  chatSlot,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
  suppressActiveThinkingTitle = false,
  keepThoughtsOpenWhileWorking = false,
  dockedApprovals = false,
}: {
  entries: readonly ExecutionTimelineEntry[]
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  suppressActiveThinkingTitle?: boolean
  keepThoughtsOpenWhileWorking?: boolean
  dockedApprovals?: boolean
}): FlatRailItem[] {
  const reasoningVariant = normalizeReasoningVariant(chatSlot.chatcn_reasoning_variant)
  const reasoningStreamStyle = normalizeReasoningStreamStyle(chatSlot.chatcn_reasoning_stream_style)
  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const usesRailNodeIcon = railStyle === 'ai_elements_cot' || railStyle === 'step_nodes'
  const showIcons = chatSlot.agent_tree_show_icons !== false
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const reasoningStreamChrome = resolveComponentChrome(chatSlot, 'reasoning_stream', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const reasoningChrome = resolveComponentChrome(chatSlot, 'reasoning', {
    padIfStyled: 'px-2.5 py-1.5',
  })
  const combinedReasoningChrome = cn(reasoningStreamChrome, reasoningChrome)
  const items: FlatRailItem[] = []

  for (const entry of entries) {
    if (entry.kind === 'thinking') {
      items.push({
        key: entry.id,
        stepStatus: entry.active ? 'active' : 'done',
        stepIcon: (
          <Brain
            aria-hidden="true"
            className={cn('size-[11px]', entry.active ? 'animate-pulse text-[var(--accent)]' : 'text-[var(--muted)]')}
          />
        ),
        node: (
          <ThoughtTreeRow
            entry={entry}
            startedAt={startedAt}
            variant={reasoningVariant}
            streamStyle={reasoningStreamStyle}
            liveVisibility={chatSlot.chatcn_reasoning_live_visibility || 'auto_collapse'}
            showIcons={showIcons && !usesRailNodeIcon}
            showDurations={showDurations}
            chromeClass={combinedReasoningChrome}
            suppressActiveTitle={suppressActiveThinkingTitle}
            flushInRail={true}
            keepOpenWhileWorking={keepThoughtsOpenWhileWorking}
          />
        ),
      })
    } else if (entry.kind === 'compaction') {
      items.push({
        key: entry.id,
        stepStatus: 'done',
        stepIcon: <Gauge aria-hidden="true" className="size-[11px] text-[var(--accent)]" />,
        node: <CompactionTreeRow entry={entry} hideIcon={usesRailNodeIcon} />,
      })
    } else if (entry.kind === 'tools') {
      // Every individual tool call gets its own TreeRailRow so ALL tool call variants
      // preserve crisp Agent Tree Rail connector lines without nested "Ran/Used N tools" gates.
      for (const t of entry.tools) {
        const unwrapped = unwrapNormalizedTool(t)
        const TIcon = getToolDescriptor(unwrapped.name).icon
        const railToolIcon =
          unwrapped.status === 'running' ? (
            <Loader2 aria-hidden="true" className="size-[11px] animate-spin text-[var(--accent)]" />
          ) : unwrapped.status === 'error' ? (
            <CircleX aria-hidden="true" className="size-[11px] text-[var(--destructive)]" />
          ) : (
            <TIcon aria-hidden="true" className="size-[11px] text-[var(--fg)]/80" />
          )
        items.push({
          key: t.id,
          stepStatus: unwrapped.status === 'running' ? 'active' : 'done',
          stepIcon: railToolIcon,
          node: (
            <ToolTreeRow
              tool={t}
              chatSlot={chatSlot}
              approval={findApprovalForTool(t)}
              onResolveApproval={onResolveApproval}
              onRetryTool={onRetryTool}
              hideRowIcon={usesRailNodeIcon}
              dockedApprovals={dockedApprovals}
            />
          ),
        })
      }
    }
  }

  return items
}

const VERTICAL_THINKING_FRAME_CLASS: Readonly<Record<string, string>> = {
  minimal: 'w-full',
  inline: 'w-full border-l-2 border-[var(--accent)]/55 pl-3',
  card: 'w-full overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/75',
  kokonut_reasoning:
    'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/80',
  terminal_monologue:
    'w-full overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85 font-mono',
}

const FRAMED_REASONING_VARIANTS = new Set([
  'card',
  'kokonut_reasoning',
  'terminal_monologue',
])

/**
 * Scrollable auto-scrolling 5-line thinking stream for Vertical Streaming mode.
 * Honors the separated Reasoning Stream style (`chatcn_reasoning_stream_style`, default
 * `transitions_reasoning` — Transitions.dev Reasoning Stream), the user's Thinking Animation
 * (`chatcn_thinking_variant`), Thinking Loader (`chatcn_thinking_loader_style` + dot colors),
 * and per-component Border/Radius/Background chrome (`reasoning_stream` / `reasoning`).
 */
const VERTICAL_THOUGHT_VIEWPORT_PX = 104
const VERTICAL_TOOLS_VIEWPORT_PX = 146

const VerticalScrollableThinkingStream = memo(function VerticalScrollableThinkingStream({
  content,
  thinkingActive,
  phase = 'thinking',
  keepOpenWhileWorking = false,
  activeToolLabel,
  startedAt,
  durationLabel,
  chatSlot,
  externalHeader = false,
  controlledOpen,
}: {
  content: string
  thinkingActive: boolean
  phase?: AgentLivePhase
  keepOpenWhileWorking?: boolean
  activeToolLabel?: string
  startedAt?: number
  durationLabel?: string
  chatSlot: ComponentSlots['chat_page']
  externalHeader?: boolean
  controlledOpen?: boolean
}) {
  const liveVisibility = chatSlot.chatcn_reasoning_live_visibility || 'auto_collapse'
  const autoOpenOnStream = liveVisibility !== 'always_hide'
  const wantOpen = thinkingActive || keepOpenWhileWorking
  const [localOpen, setLocalOpen] = useState(liveVisibility !== 'always_hide')
  const open = externalHeader ? (controlledOpen ?? (liveVisibility !== 'always_hide')) : localOpen
  const scrollRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)

  const reasoningVariant = normalizeReasoningVariant(chatSlot.chatcn_reasoning_variant)
  const showIcons = chatSlot.agent_tree_show_icons !== false
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const isFramed = FRAMED_REASONING_VARIANTS.has(reasoningVariant)
  const reasoningStreamChrome =
    resolveComponentChrome(chatSlot, 'reasoning_stream', {
      padIfStyled: isFramed ? undefined : 'px-3 py-2',
    }) ||
    resolveComponentChrome(chatSlot, 'reasoning', {
      padIfStyled: isFramed ? undefined : 'px-3 py-2',
    })
  const railColor = resolveTreeRailColor(chatSlot)

  useEffect(() => {
    if (!externalHeader) {
      setLocalOpen(liveVisibility !== 'always_hide')
    }
  }, [liveVisibility, externalHeader])

  useEffect(() => {
    if (externalHeader) return
    if (wantOpen) {
      setLocalOpen(liveVisibility !== 'always_hide')
      return
    }
    if (liveVisibility !== 'auto_collapse') return
    const timer = window.setTimeout(() => {
      setLocalOpen(false)
    }, THOUGHT_AUTO_COLLAPSE_SETTLE_MS)
    return () => window.clearTimeout(timer)
  }, [wantOpen, externalHeader, liveVisibility])

  useEffect(() => {
    if (!open) return
    const el = scrollRef.current
    if (!el || !pinnedRef.current) return
    el.scrollTop = el.scrollHeight
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight
      }
    })
    return () => window.cancelAnimationFrame(raf)
  }, [content, open])

  const headerLabel = thinkingActive
    ? resolvePhaseWord('thinking', chatSlot)
    : activeToolLabel
      ? `Thoughts · ${ensureEllipsis(activeToolLabel)}`
      : 'Thoughts'

  const renderThinkingHeader = () => {
    if (thinkingActive) {
      return (
        <ThinkingAnimationRow
          label={headerLabel}
          phase={phase}
          startedAt={startedAt}
          chatSlot={chatSlot}
        />
      )
    }
    return (
      <span className="inline-flex min-w-0 items-center gap-2 text-[13px] leading-5 text-[var(--muted)]">
        {showIcons ? (
          <Brain aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]/85" />
        ) : null}
        <span className="truncate font-normal text-[var(--fg)]/88">{headerLabel}</span>
        {showDurations && durationLabel ? (
          <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--muted)]/75">
            {durationLabel}
          </span>
        ) : null}
      </span>
    )
  }

  const resolvedStreamStyle = normalizeReasoningStreamStyle(chatSlot.chatcn_reasoning_stream_style)
  const verticalVariantFrameCls =
    !externalHeader && reasoningVariant !== 'minimal'
      ? VERTICAL_THINKING_FRAME_CLASS[reasoningVariant] || ''
      : ''

  if (resolvedStreamStyle === 'transitions_reasoning') {
    return (
      <div
        data-slot="vertical-thinking-stream"
        data-stream-style="transitions_reasoning"
        data-reasoning-variant={reasoningVariant}
        data-thinking-variant={chatSlot.chatcn_thinking_variant || 'label'}
        data-streaming={thinkingActive ? 'true' : undefined}
        data-external-header={externalHeader ? 'true' : undefined}
        data-scrollable="true"
        data-visible-lines="5"
        className={cn('min-w-0', verticalVariantFrameCls)}
      >
        <TransitionsReasoningStream
          text={content}
          streaming={thinkingActive}
          title={headerLabel}
          durationLabel={showDurations ? durationLabel : undefined}
          headerNode={renderThinkingHeader()}
          height={VERTICAL_THOUGHT_VIEWPORT_PX}
          defaultOpen={autoOpenOnStream}
          autoOpenOnStream={autoOpenOnStream}
          open={externalHeader ? open : undefined}
          hideHeader={externalHeader}
          className={cn(verticalVariantFrameCls && 'border-0 bg-transparent', reasoningStreamChrome)}
        />
      </div>
    )
  }

  if (resolvedStreamStyle === 'beui_agent_activity') {
    const beuiFrameCls =
      VERTICAL_THINKING_FRAME_CLASS[reasoningVariant] || VERTICAL_THINKING_FRAME_CLASS.minimal
    if (externalHeader) {
      const activityItems = splitReasoningToActivityItems(content)
      return (
        <SmoothDisclosure open={open} duration={0.24}>
          <div
            data-slot="vertical-thinking-stream"
            data-stream-style="beui_agent_activity"
            data-reasoning-variant={reasoningVariant}
            data-thinking-variant={chatSlot.chatcn_thinking_variant || 'label'}
            data-streaming={thinkingActive ? 'true' : undefined}
            data-external-header="true"
            data-scrollable="true"
            data-visible-lines="5"
            className={cn('relative min-w-0', beuiFrameCls, isFramed && 'px-3 py-2', reasoningStreamChrome)}
          >
            <div
              ref={scrollRef}
              onScroll={() => {
                const el = scrollRef.current
                if (!el) return
                pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 24
              }}
              data-slot="beui-thinking-scroll"
              data-visible-lines="5"
              className={cn(
                'scrollbar-hide flex flex-col gap-1 overflow-y-auto pr-3 py-1 text-[12px] leading-[1.6] text-[var(--muted)]',
                reasoningVariant !== 'inline' && 'border-l border-[var(--accent)]/45 pl-3',
              )}
              style={{
                maxHeight: VERTICAL_THOUGHT_VIEWPORT_PX,
                maskImage:
                  'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
                WebkitMaskImage:
                  'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
              }}
            >
              {activityItems.map((it) =>
                it.type === 'text' ? (
                  <div key={it.id} className="min-w-0 whitespace-pre-wrap">
                    {renderThoughtInline(it.content)}
                  </div>
                ) : null,
              )}
            </div>
            <CompactScrollOverlay
              targetRef={scrollRef}
              minThumbPx={8}
              maxThumbPx={14}
              insetPx={5}
              chatScoped={true}
              strictMax={true}
            />
          </div>
        </SmoothDisclosure>
      )
    }
    return (
      <div
        data-slot="vertical-thinking-stream"
        data-stream-style="beui_agent_activity"
        data-reasoning-variant={reasoningVariant}
        data-thinking-variant={chatSlot.chatcn_thinking_variant || 'label'}
        data-streaming={thinkingActive ? 'true' : undefined}
        data-scrollable="true"
        data-visible-lines="5"
        className={cn('min-w-0', beuiFrameCls, isFramed && 'px-3 py-2', reasoningStreamChrome)}
      >
        <BeuiAgentActivity
          items={splitReasoningToActivityItems(content)}
          contentType="text"
          status={thinkingActive ? 'working' : 'complete'}
          duration={
            durationLabel ? Math.max(1, Number.parseInt(durationLabel, 10) || 1) : 1
          }
          open={open}
          onOpenChange={setLocalOpen}
          defaultOpen={autoOpenOnStream}
          collapseOnComplete={liveVisibility === 'auto_collapse' && !keepOpenWhileWorking}
          maxHeight={VERTICAL_THOUGHT_VIEWPORT_PX}
          renderWorkingStatus={() => renderThinkingHeader()}
          renderCompletedStatus={() => renderThinkingHeader()}
          contentClassName="text-[12px] leading-relaxed text-[var(--muted)]"
        />
      </div>
    )
  }

  if (resolvedStreamStyle === 'aicss_thinking_reasoning') {
    return (
      <div
        data-slot="vertical-thinking-stream"
        data-stream-style="aicss_thinking_reasoning"
        data-reasoning-variant={reasoningVariant}
        data-thinking-variant={chatSlot.chatcn_thinking_variant || 'label'}
        data-streaming={thinkingActive ? 'true' : undefined}
        data-external-header={externalHeader ? 'true' : undefined}
        data-scrollable="true"
        data-visible-lines="5"
        className={cn('min-w-0', verticalVariantFrameCls)}
      >
        <AiCssThinkingReasoning
          title={headerLabel}
          content={content}
          durationLabel={showDurations ? durationLabel : undefined}
          streaming={thinkingActive}
          scrollable={true}
          maxHeightPx={VERTICAL_THOUGHT_VIEWPORT_PX}
          defaultOpen={autoOpenOnStream}
          autoOpenOnStream={autoOpenOnStream}
          open={externalHeader ? open : undefined}
          hideHeader={externalHeader}
          headerNode={renderThinkingHeader()}
          className={cn(verticalVariantFrameCls && 'border-0 bg-transparent', reasoningStreamChrome)}
        />
      </div>
    )
  }

  const isTerminalMonologue = resolvedStreamStyle === 'terminal_monologue'
  const isAccentRail = resolvedStreamStyle === 'accent_rail_scroll'
  const frameCls = isTerminalMonologue
    ? 'w-full overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85'
    : isAccentRail
      ? 'w-full'
      : VERTICAL_THINKING_FRAME_CLASS[reasoningVariant] || VERTICAL_THINKING_FRAME_CLASS.minimal

  return (
    <div
      data-slot="vertical-thinking-stream"
      data-stream-style={resolvedStreamStyle}
      data-reasoning-variant={reasoningVariant}
      data-thinking-variant={chatSlot.chatcn_thinking_variant || 'label'}
      data-streaming={thinkingActive ? 'true' : undefined}
      data-external-header={externalHeader ? 'true' : undefined}
      data-scrollable="true"
      data-visible-lines="5"
      className={cn('min-w-0', !externalHeader && frameCls, reasoningStreamChrome)}
    >
      {!externalHeader ? (
        <button
          type="button"
          onClick={() => setLocalOpen((o) => !o)}
          aria-expanded={open}
          className={cn(
            'flex w-full cursor-pointer items-center justify-between gap-2 text-left transition-colors',
            isFramed || isTerminalMonologue
              ? 'px-3 py-1.5 hover:bg-[var(--card)]/70'
              : 'py-0.5 hover:text-[var(--fg)]',
          )}
        >
          <span className="min-w-0 flex-1">{renderThinkingHeader()}</span>
          <ChevronDown
            aria-hidden="true"
            className={cn(
              'size-3.5 shrink-0 text-[var(--muted)]/75 transition-transform duration-200',
              open && 'rotate-180',
            )}
          />
        </button>
      ) : null}

      <SmoothDisclosure open={open} duration={0.24}>
        <div
          className={cn(
            'relative',
            isFramed || isTerminalMonologue
              ? 'px-3 pb-2 pt-0.5'
              : 'mt-1 ml-1',
          )}
        >
          <div
            ref={scrollRef}
            onScroll={() => {
              const el = scrollRef.current
              if (!el) return
              pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 24
            }}
            data-slot="aicss-thinking-scroll"
            data-visible-lines="5"
            className={cn(
              'scrollbar-hide overflow-y-auto pl-3 pr-3 py-1 whitespace-pre-wrap text-[var(--muted)]',
              isTerminalMonologue
                ? 'border-l border-[var(--accent)]/55 font-mono text-[11.5px] leading-[1.6]'
                : isAccentRail
                  ? 'border-l-2 border-[var(--accent)]/70 text-[12px] leading-[1.6]'
                  : 'border-l text-[12px] leading-[1.6]',
            )}
            style={{
              maxHeight: VERTICAL_THOUGHT_VIEWPORT_PX,
              borderColor: isAccentRail || isTerminalMonologue ? undefined : railColor,
              maskImage:
                'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
              WebkitMaskImage:
                'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
            }}
          >
            {renderThoughtInline(content)}
          </div>
          <CompactScrollOverlay
            targetRef={scrollRef}
            minThumbPx={8}
            maxThumbPx={14}
            insetPx={5}
            chatScoped={true}
            strictMax={true}
          />
        </div>
      </SmoothDisclosure>
    </div>
  )
})

const FRAMED_TOOL_VARIANTS = new Set(['card', 'beui_tool_result'])

/**
 * Bounded auto-scrolling tool calls stream for Vertical Streaming mode.
 * Keeps the latest 5 tool calls smoothly visible & pinned at the bottom with a soft top/bottom
 * vertical fade mask, pausing auto-scroll if the user scrolls up or down to inspect calls.
 */
const VerticalScrollableToolsFeed = memo(function VerticalScrollableToolsFeed({
  items,
  tools,
  chatSlot,
  activeToolLabel,
}: {
  items: readonly FlatRailItem[]
  tools: readonly NormalizedToolStep[]
  chatSlot: ComponentSlots['chat_page']
  activeToolLabel?: string
}) {
  const scrollRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)

  useEffect(() => {
    const el = scrollRef.current
    if (!el || !pinnedRef.current) return
    el.scrollTop = el.scrollHeight
  }, [items.length, activeToolLabel])

  if (items.length === 0) return null

  const toolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const verticalStreamStyle = chatSlot.vertical_stream_style || 'transitions_reasoning'
  const reasoningStreamStyle = chatSlot.chatcn_reasoning_stream_style || 'transitions_reasoning'
  const isFramed = FRAMED_TOOL_VARIANTS.has(toolVariant)
  const showIcons = chatSlot.agent_tree_show_icons !== false
  const activityBoxLabel = resolveAgentActivityLabel(chatSlot)
  const activityChrome = resolveComponentChrome(chatSlot, 'worked_for_activity')
  const isActivityBorderless = chatSlot.component_chrome?.worked_for_activity?.border === 'none'
  const railChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: isFramed ? undefined : 'px-3 py-2',
  })

  if (
    tools.length > 0 &&
    verticalStreamStyle === 'beui_agent_activity' &&
    reasoningStreamStyle === 'beui_agent_activity'
  ) {
    const hasRunning = tools.some((t) => t.status === 'running')
    const totalSec = Math.max(
      1,
      Math.round(tools.reduce((acc, t) => acc + (t.duration_ms ?? 0), 0) / 1000),
    )
    const activityItems = mapToolsToBeuiActivityItems(tools)
    return (
      <div
        data-slot="vertical-tools-stream"
        data-stream-style="beui_agent_activity"
        data-tool-variant={toolVariant}
        data-visible-tools="5"
        data-scrollable="true"
        data-activity-borderless={isActivityBorderless ? 'true' : undefined}
        className={cn(
          'w-full min-w-0',
          isFramed &&
            !isActivityBorderless &&
            'overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/70 px-3 py-2',
          isFramed && isActivityBorderless && 'overflow-hidden rounded-[var(--radius)] bg-transparent px-1 py-1',
          activityChrome,
        )}
      >
        <BeuiAgentActivity
          items={activityItems}
          contentType="tool"
          status={hasRunning ? 'working' : 'complete'}
          duration={totalSec}
          defaultOpen={true}
          collapseOnComplete={false}
          maxHeight={VERTICAL_TOOLS_VIEWPORT_PX}
          renderWorkingStatus={() => (
            <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-[var(--fg)]/88">
              {showIcons ? <Wrench className="size-3 shrink-0 text-[var(--accent)]" /> : null}
              <ShimmerText active={true}>
                {activeToolLabel ? `${activeToolLabel}…` : 'Running tools…'}
              </ShimmerText>
              <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                · {tools.length} {tools.length === 1 ? 'step' : 'steps'}
              </span>
            </span>
          )}
          renderCompletedStatus={() => (
            <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-[var(--muted)]">
              {showIcons ? <Wrench className="size-3 shrink-0 text-[var(--accent)]" /> : null}
              <span className="text-[var(--fg)]/85">{activityBoxLabel}</span>
              <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                · {tools.length} {tools.length === 1 ? 'step' : 'steps'}
              </span>
            </span>
          )}
        />
      </div>
    )
  }

  return (
    <div
      data-slot="vertical-tools-stream"
      data-tool-variant={toolVariant}
      data-visible-tools="5"
      data-scrollable="true"
      data-activity-borderless={isActivityBorderless ? 'true' : undefined}
      className={cn(
        'w-full min-w-0 overflow-hidden rounded-[var(--radius)]',
        isActivityBorderless
          ? 'border-0 bg-transparent'
          : 'border border-[var(--border)]/70 bg-[var(--surface)]/55',
        activityChrome,
      )}
    >
      <div className="flex items-center justify-between gap-2 px-3 py-1.5">
        {chatSlot.worked_for_activity_style === 'kokonut_used_tools' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <span className="flex shrink-0 items-center">
              {tools.slice(0, 5).map((rawT, i) => {
                const t = unwrapNormalizedTool(rawT)
                const TIcon = getToolDescriptor(t.name).icon
                return (
                  <span
                    key={t.id || i}
                    className="-ml-1.5 flex size-4 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--accent)] first:ml-0"
                    style={{ zIndex: 5 - i }}
                  >
                    <TIcon className="size-2.5" />
                  </span>
                )
              })}
            </span>
            <span className="truncate text-[var(--fg)]/88">
              {activeToolLabel
                ? `${activeToolLabel}…`
                : `Used ${items.length} ${items.length === 1 ? 'tool' : 'tools'}`}
            </span>
          </span>
        ) : chatSlot.worked_for_activity_style === 'beui_ran_tools' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
            <span className="truncate text-[var(--fg)]/88">
              {activeToolLabel
                ? `${activeToolLabel}…`
                : `Ran ${items.length} ${items.length === 1 ? 'tool' : 'tools'}`}
            </span>
          </span>
        ) : chatSlot.worked_for_activity_style === 'chatcn_trace_group' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <Layers aria-hidden="true" className="size-3 shrink-0 text-[var(--accent)]" />
            <span className="truncate text-[var(--fg)]/88">
              {activeToolLabel
                ? `${activeToolLabel}…`
                : `${items.length} tool ${items.length === 1 ? 'span' : 'spans'}`}
            </span>
          </span>
        ) : chatSlot.worked_for_activity_style === 'shadcn_trace' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]" />
            <span className="truncate font-semibold text-[var(--fg)]/90">
              {activeToolLabel ? `Execution Trace · ${activeToolLabel}…` : 'Execution Trace'}
            </span>
          </span>
        ) : chatSlot.worked_for_activity_style === 'aui_tool_timeline' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <Sparkles aria-hidden="true" className="size-3 shrink-0 text-[var(--accent)]" />
            <span className="truncate text-[var(--fg)]/88">
              {activeToolLabel ? `${activeToolLabel}…` : 'Tool Timeline'}
            </span>
          </span>
        ) : chatSlot.worked_for_activity_style === 'aui_run_activity' ? (
          <span className="inline-flex min-w-0 items-center gap-2 text-[12px] font-medium text-[var(--muted)]">
            <Activity aria-hidden="true" className="size-3 shrink-0 text-[var(--accent)]" />
            <span className="truncate text-[var(--fg)]/88">
              {activeToolLabel ? `Run Activity · ${activeToolLabel}…` : 'Run Activity'}
            </span>
          </span>
        ) : (
          <span className="inline-flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-[var(--muted)]">
            {showIcons ? <Wrench className="size-3 shrink-0 text-[var(--accent)]" /> : null}
            <span className="truncate text-[var(--fg)]/85">
              {activeToolLabel ? `${activeToolLabel}…` : activityBoxLabel}
            </span>
          </span>
        )}
        <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {items.length} {items.length === 1 ? 'call' : 'calls'}
        </span>
      </div>
      <div className="relative min-w-0">
        <div
          ref={scrollRef}
          onScroll={() => {
            const el = scrollRef.current
            if (!el) return
            pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 24
          }}
          data-slot="vertical-tools-scroll"
          data-visible-tools="5"
          data-rail-style={(chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle}
          className={cn(
            'scrollbar-hide flex flex-col overflow-y-auto overflow-x-hidden pl-3 pr-3.5 py-1.5',
            railChrome,
          )}
          style={{
            maxHeight: VERTICAL_TOOLS_VIEWPORT_PX,
            maskImage:
              items.length > 5
                ? 'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)'
                : undefined,
            WebkitMaskImage:
              items.length > 5
                ? 'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)'
                : undefined,
          }}
        >
          {items.map((item, idx) => (
            <TreeRailRow
              key={item.key}
              isLast={idx === items.length - 1}
              railStyle={(chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle}
              railAnimation={(chatSlot.agent_tree_rail_animation || 'none') as TreeRailAnimation}
              density={(chatSlot.agent_tree_density || 'balanced') as TreeRailDensity}
              railColor={resolveTreeRailColor(chatSlot)}
              stepIcon={item.stepIcon}
              stepStatus={item.stepStatus}
              stepIndex={idx}
              animateEnter={true}
            >
              {item.node}
            </TreeRailRow>
          ))}
        </div>
        <CompactScrollOverlay
          targetRef={scrollRef}
          minThumbPx={8}
          maxThumbPx={14}
          insetPx={5}
          chatScoped={true}
          strictMax={true}
        />
      </div>
    </div>
  )
})

/* ============================================================================
 * Completed Turn Collapsible "Worked for" Disclosure
 * ========================================================================== */

type WorkedForStyle =
  | 'minimal'
  | 'icon_shimmer'
  | 'pulse_chevron'
  | 'timeline_spark'
  | 'sliding_badge'

function normalizeWorkedForStyle(raw?: string): WorkedForStyle {
  if (
    raw === 'icon_shimmer' ||
    raw === 'pulse_chevron' ||
    raw === 'timeline_spark' ||
    raw === 'sliding_badge'
  ) {
    return raw
  }
  return 'minimal'
}

const WORKED_FOR_BUTTON_CLASSES: Readonly<Record<WorkedForStyle, string>> = {
  minimal:
    'group/wf inline-flex min-w-0 cursor-pointer items-center gap-1.5 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  icon_shimmer:
    'group/wf inline-flex min-w-0 cursor-pointer items-center gap-2 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  pulse_chevron:
    'group/wf inline-flex min-w-0 cursor-pointer items-center gap-2 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  timeline_spark:
    'group/wf inline-flex min-w-0 cursor-pointer items-center gap-2 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  sliding_badge:
    'group/wf inline-flex min-w-0 cursor-pointer items-center gap-2 py-0.5 text-left text-[13px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
}

function renderWorkedForLeadIcon(style: WorkedForStyle, open: boolean): ReactNode {
  switch (style) {
    case 'icon_shimmer':
      return (
        <motion.span
          aria-hidden="true"
          animate={{ rotate: open ? 90 : 0, scale: open ? 1.08 : 1 }}
          transition={{ type: 'spring', stiffness: 420, damping: 26 }}
          className="inline-flex size-4 shrink-0 items-center justify-center text-[var(--accent)]"
        >
          <Sparkles className="size-3.5" />
        </motion.span>
      )
    case 'pulse_chevron':
      return (
        <span
          aria-hidden="true"
          className="relative inline-flex size-4 shrink-0 items-center justify-center rounded-full border border-[color-mix(in_srgb,var(--accent)_45%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)] transition-transform duration-200 group-hover/wf:scale-110"
        >
          <Check className="size-2.5" strokeWidth={2.5} />
        </span>
      )
    case 'timeline_spark':
      return (
        <motion.span
          aria-hidden="true"
          animate={{ y: open ? 1 : 0 }}
          transition={{ type: 'spring', stiffness: 440, damping: 24 }}
          className="inline-flex size-4 shrink-0 items-center justify-center rounded-[5px] border border-[var(--border)] bg-[var(--surface)] text-[var(--accent)] transition-colors group-hover/wf:border-[var(--accent)]/55"
        >
          <Layers className="size-3" />
        </motion.span>
      )
    case 'sliding_badge':
      return (
        <motion.span
          aria-hidden="true"
          animate={{ x: open ? 2 : 0 }}
          transition={{ type: 'spring', stiffness: 480, damping: 24 }}
          className="inline-flex size-4 shrink-0 items-center justify-center text-[var(--accent)] transition-transform duration-200 group-hover/wf:translate-x-0.5"
        >
          <Activity className="size-3.5" />
        </motion.span>
      )
    default:
      return null
  }
}

export type WorkedForGroupStyle =
  | 'card'
  | 'beui_ran_tools'
  | 'kokonut_used_tools'
  | 'chatcn_trace_group'
  | 'shadcn_trace'
  | 'aui_tool_timeline'
  | 'aui_run_activity'
  | 'minimal'
  | 'pill'
  | 'accent_rail'
  | 'glass'

const WORKED_FOR_GROUP_WRAPPER_CLASSES: Readonly<Record<WorkedForGroupStyle, string>> = {
  card: 'min-w-0 overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]/65 bg-[var(--surface)]/45',
  beui_ran_tools: 'min-w-0 overflow-hidden',
  kokonut_used_tools: 'min-w-0 overflow-hidden',
  chatcn_trace_group:
    'min-w-0 overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]/75 bg-[var(--card)]/70',
  shadcn_trace:
    'min-w-0 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/65 shadow-xs',
  aui_tool_timeline: 'min-w-0 overflow-hidden',
  aui_run_activity:
    'min-w-0 overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]/70 bg-[var(--surface)]/50',
  minimal: 'min-w-0',
  pill: 'min-w-0',
  accent_rail: 'min-w-0 border-l-2 border-[var(--accent)]/65 pl-2.5',
  glass:
    'min-w-0 overflow-hidden rounded-[var(--radius)] border border-[var(--border)]/70 bg-[color-mix(in_srgb,var(--surface)_68%,transparent)] backdrop-blur-md shadow-xs',
}

const WORKED_FOR_GROUP_BUTTON_CLASSES: Readonly<Record<WorkedForGroupStyle, string>> = {
  card: 'flex w-full cursor-pointer items-center justify-between gap-2 px-2.5 py-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  beui_ran_tools:
    'inline-flex min-w-0 cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2.5 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  kokonut_used_tools:
    'inline-flex min-w-0 cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2.5 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  chatcn_trace_group:
    'flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  shadcn_trace:
    'flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  aui_tool_timeline:
    'inline-flex min-w-0 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)]/70 bg-[var(--surface)]/65 px-2.5 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  aui_run_activity:
    'flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  minimal:
    'inline-flex min-w-0 cursor-pointer items-center gap-2 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  pill: 'inline-flex min-w-0 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)]/75 bg-[var(--surface)]/75 px-3 py-1 text-left text-[12px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  accent_rail:
    'flex w-full cursor-pointer items-center justify-between gap-2 py-1 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  glass:
    'flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
}

export function WorkedForSubgroup({
  slot,
  label,
  meta,
  icon: Icon,
  groupStyle = 'card',
  chromeClass,
  defaultOpen = false,
  toolCount,
  durationMs,
  tools,
  children,
}: {
  slot: string
  label: string
  meta?: string
  icon: typeof Brain
  groupStyle?: WorkedForGroupStyle
  chromeClass?: string
  defaultOpen?: boolean
  toolCount?: number
  durationMs?: number
  tools?: readonly NormalizedToolStep[]
  children: ReactNode
}) {
  const [open, setOpen] = useState(defaultOpen)
  const isWrapperFramed =
    groupStyle === 'card' ||
    groupStyle === 'glass' ||
    groupStyle === 'accent_rail' ||
    groupStyle === 'chatcn_trace_group' ||
    groupStyle === 'shadcn_trace' ||
    groupStyle === 'aui_run_activity'
  const isInlineCompact =
    groupStyle === 'minimal' ||
    groupStyle === 'pill' ||
    groupStyle === 'beui_ran_tools' ||
    groupStyle === 'kokonut_used_tools' ||
    groupStyle === 'aui_tool_timeline'
  const effectiveCount = toolCount ?? tools?.length ?? 0
  const noun = effectiveCount === 1 ? 'tool' : 'tools'
  const durStr = durationMs && durationMs > 0 ? formatCompactDuration(durationMs) : ''
  const failedCount = tools ? tools.filter((t) => t.status === 'error').length : 0

  return (
    <div
      data-slot={slot}
      data-group-style={groupStyle}
      data-open={open ? 'true' : 'false'}
      className={cn(
        WORKED_FOR_GROUP_WRAPPER_CLASSES[groupStyle] || WORKED_FOR_GROUP_WRAPPER_CLASSES.card,
        isWrapperFramed && chromeClass,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className={cn(
          WORKED_FOR_GROUP_BUTTON_CLASSES[groupStyle] || WORKED_FOR_GROUP_BUTTON_CLASSES.card,
          !isWrapperFramed && chromeClass,
        )}
      >
        {groupStyle === 'beui_ran_tools' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <span
              aria-hidden="true"
              className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]"
            />
            <span className="truncate font-medium text-[var(--fg)]/90">
              {`Ran ${effectiveCount} ${noun}`}
            </span>
            {durStr ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                · {durStr}
              </span>
            ) : null}
          </span>
        ) : groupStyle === 'kokonut_used_tools' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <span className="flex shrink-0 items-center">
              {(tools && tools.length > 0 ? tools.slice(0, 5) : [{ id: 'fallback', name: 'tool', status: 'ok' as const }]).map(
                (rawT, i) => {
                  const t = unwrapNormalizedTool(rawT as NormalizedToolStep)
                  const TIcon = getToolDescriptor(t.name).icon
                  const isErr = t.status === 'error'
                  return (
                    <span
                      key={t.id || i}
                      className="-ml-1.5 flex size-4.5 items-center justify-center rounded-full border bg-[var(--card)] first:ml-0"
                      style={{
                        zIndex: 5 - i,
                        borderColor: isErr ? 'var(--destructive)' : 'var(--border)',
                        color: isErr ? 'var(--destructive)' : 'var(--accent)',
                      }}
                    >
                      <TIcon className="size-2.5" />
                    </span>
                  )
                },
              )}
            </span>
            <span className="truncate font-medium text-[var(--fg)]/90">
              {`Used ${effectiveCount} ${noun}${failedCount > 0 ? `, ${failedCount} failed` : ''}`}
            </span>
            {durStr ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                {durStr}
              </span>
            ) : null}
          </span>
        ) : groupStyle === 'chatcn_trace_group' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <Layers aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
            <span className="truncate font-medium text-[var(--fg)]/90">
              {`${effectiveCount} tool ${effectiveCount === 1 ? 'span' : 'spans'}`}
            </span>
            {durStr ? (
              <span className="shrink-0 rounded bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                {durStr}
              </span>
            ) : null}
          </span>
        ) : groupStyle === 'shadcn_trace' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <span
              aria-hidden="true"
              className={cn(
                'size-2 shrink-0 rounded-full',
                failedCount > 0 ? 'bg-[var(--destructive)]' : 'bg-[var(--accent)]',
              )}
            />
            <span className="truncate font-semibold text-[var(--fg)]">Execution Trace</span>
            <span className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] tabular-nums text-[var(--muted)]">
              {effectiveCount} {effectiveCount === 1 ? 'span' : 'spans'}
            </span>
            {durStr ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                {durStr}
              </span>
            ) : null}
          </span>
        ) : groupStyle === 'aui_tool_timeline' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <Sparkles aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
            <span className="truncate font-medium text-[var(--fg)]/90">
              {`Tool timeline · ${effectiveCount} ${effectiveCount === 1 ? 'step' : 'steps'}`}
            </span>
            {durStr ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                {durStr}
              </span>
            ) : null}
          </span>
        ) : groupStyle === 'aui_run_activity' ? (
          <span className="inline-flex min-w-0 items-center gap-2">
            <Activity aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
            <span className="truncate font-medium text-[var(--fg)]/90">
              {`Run Activity · ${effectiveCount} ${noun}`}
            </span>
            {durStr ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                · {durStr}
              </span>
            ) : null}
          </span>
        ) : (
          <span className="inline-flex min-w-0 items-center gap-2">
            <Icon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]/85" />
            <span className="truncate font-medium text-[var(--fg)]/88">{label}</span>
            {meta ? (
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                {meta}
              </span>
            ) : null}
          </span>
        )}
        {open ? (
          <ChevronDown aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/75" />
        ) : (
          <ChevronRight aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/75" />
        )}
      </button>
      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            key="subgroup-body"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="overflow-hidden"
          >
            <div className={cn('min-w-0 overflow-x-hidden', isInlineCompact ? 'mt-1.5 pl-1' : 'px-2.5 pb-2.5 pt-0.5')}>
              {children}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

/**
 * Scrollable Reasoning Stream body rendered inside an expanded Worked For -> Thoughts box.
 * Uses the user's Reasoning Stream style (defaulting to Transitions.dev masked mono viewport)
 * without duplicating headers or drawing horizontal divider lines.
 */
export function WorkedForThoughtsStreamBody({
  text,
  streamStyle = 'transitions_reasoning',
  maxHeightPx = 168,
  hideLeftRail = false,
  streaming = false,
}: {
  text: string
  streamStyle?: string
  maxHeightPx?: number
  hideLeftRail?: boolean
  streaming?: boolean
}) {
  const scrollRef = useRef<HTMLDivElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)
  const normStream = normalizeReasoningStreamStyle(streamStyle)

  useEffect(() => {
    if (!streaming) return
    const el = scrollRef.current
    if (!el || !pinnedRef.current) return
    el.scrollTop = el.scrollHeight
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight
      }
    })
    return () => window.cancelAnimationFrame(raf)
  }, [text, streaming])

  useEffect(() => {
    if (!streaming || typeof ResizeObserver === 'undefined') return
    const inner = contentRef.current
    if (!inner) return
    const ro = new ResizeObserver(() => {
      const el = scrollRef.current
      if (el && pinnedRef.current) {
        el.scrollTop = el.scrollHeight
      }
    })
    ro.observe(inner)
    return () => ro.disconnect()
  }, [streaming])

  const handleScroll = () => {
    const el = scrollRef.current
    if (!el) return
    pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 28
  }

  if (normStream === 'beui_agent_activity') {
    const activityItems = splitReasoningToActivityItems(text)
    return (
      <div className="relative min-w-0">
        <div
          ref={scrollRef}
          onScroll={handleScroll}
          data-slot="worked-for-thoughts-scroll"
          data-stream-style="beui_agent_activity"
          data-scrollable="true"
          className="scrollbar-hide overflow-y-auto overflow-x-hidden pr-3 py-1 text-[12px] leading-[1.6] text-[var(--muted)]"
          style={{
            maxHeight: maxHeightPx,
            maskImage:
              'linear-gradient(to bottom, transparent 0px, black 12px, black calc(100% - 10px), transparent 100%)',
            WebkitMaskImage:
              'linear-gradient(to bottom, transparent 0px, black 12px, black calc(100% - 10px), transparent 100%)',
          }}
        >
          <div ref={contentRef} className="flex flex-col gap-1.5">
            {activityItems.map((item) =>
              item.type === 'text' ? (
                <div key={item.id} className="min-w-0 whitespace-pre-wrap">
                  {renderThoughtInline(item.content)}
                </div>
              ) : null,
            )}
          </div>
        </div>
        <CompactScrollOverlay
          targetRef={scrollRef}
          minThumbPx={8}
          maxThumbPx={14}
          insetPx={5}
          chatScoped={true}
          strictMax={true}
        />
      </div>
    )
  }

  const isTerminal = normStream === 'terminal_monologue'
  const isAccentRail = normStream === 'accent_rail_scroll'
  const isAicss = normStream === 'aicss_thinking_reasoning'

  return (
    <div className="relative min-w-0">
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        data-slot="worked-for-thoughts-scroll"
        data-stream-style={normStream}
        data-scrollable="true"
        className={cn(
          'scrollbar-hide overflow-y-auto overflow-x-hidden break-words pr-3 py-1 whitespace-pre-wrap text-[var(--muted)]',
          isTerminal
            ? 'rounded-[var(--radius-sm)] bg-[var(--bg)]/70 px-2.5 pr-3 py-1.5 font-mono text-[11.5px] leading-[1.6]'
            : hideLeftRail
              ? isAccentRail || isAicss
                ? 'text-[12px] leading-[1.6]'
                : 'font-mono text-[11.5px] leading-[1.6]'
              : isAccentRail
                ? 'border-l-2 border-[var(--accent)]/70 pl-3 text-[12px] leading-[1.6]'
                : isAicss
                  ? 'border-l border-[var(--accent)]/50 pl-3 text-[12px] leading-[1.6]'
                  : 'border-l border-[var(--accent)]/45 pl-2.5 font-mono text-[11.5px] leading-[1.6]',
        )}
        style={{
          maxHeight: maxHeightPx,
          maskImage:
            'linear-gradient(to bottom, transparent 0px, black 12px, black calc(100% - 10px), transparent 100%)',
          WebkitMaskImage:
            'linear-gradient(to bottom, transparent 0px, black 12px, black calc(100% - 10px), transparent 100%)',
        }}
      >
        <div ref={contentRef} className="min-w-0">
          {isTerminal ? (
            <div className="mb-1 text-[10px] uppercase tracking-wider text-[var(--accent)]">
              $ thought stream
            </div>
          ) : null}
          {renderThoughtInline(text)}
        </div>
      </div>
      <CompactScrollOverlay
        targetRef={scrollRef}
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        chatScoped={true}
      />
    </div>
  )
}

/**
 * Scrollable Tool Calls / Agent Activity body rendered inside an expanded Worked For -> Agent Activity box.
 * Lets the user smoothly scroll up/down through all tool calls & compactions with soft edge fade.
 */
export function WorkedForActivityScrollBody({
  items,
  chatSlot,
  railStyle,
  railDensity,
  railColor,
  treeRailChrome,
  maxHeightPx = 196,
}: {
  items: readonly FlatRailItem[]
  chatSlot: ComponentSlots['chat_page']
  railStyle: TreeRailStyle
  railDensity: TreeRailDensity
  railColor: string
  treeRailChrome?: string
  maxHeightPx?: number
}) {
  const scrollRef = useRef<HTMLDivElement>(null)
  return (
    <div className="relative min-w-0">
      <div
        ref={scrollRef}
        data-slot="worked-for-tools-scroll"
        data-scrollable="true"
        data-tool-variant={chatSlot.chatcn_tool_variant || 'inline'}
        className={cn(
          'scrollbar-hide flex w-full min-w-0 flex-col overflow-y-auto overflow-x-hidden pr-2.5 py-0.5',
          treeRailChrome,
        )}
        style={{
          maxHeight: maxHeightPx,
          maskImage:
            items.length > 4
              ? 'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)'
              : undefined,
          WebkitMaskImage:
            items.length > 4
              ? 'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)'
              : undefined,
        }}
      >
        <div data-slot="agent-tree-rail" className="flex w-full min-w-0 flex-col overflow-x-hidden">
          {items.map((item, idx) => (
            <TreeRailRow
              key={item.key}
              isLast={idx === items.length - 1}
              railStyle={railStyle}
              railAnimation={(chatSlot.agent_tree_rail_animation || 'none') as TreeRailAnimation}
              density={railDensity}
              railColor={railColor}
              stepIcon={item.stepIcon}
              stepStatus={item.stepStatus}
              stepIndex={idx}
            >
              {item.node}
            </TreeRailRow>
          ))}
        </div>
      </div>
      <CompactScrollOverlay
        targetRef={scrollRef}
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        chatScoped={true}
      />
    </div>
  )
}

/**
 * Reusable standalone Worked For -> Agent Activity collapsible drawer used by Studio preview
 * so live chat and Appearance Studio render identical scrollable tool calls.
 */
export function WorkedForActivityDrawer({
  tools,
  chatSlot,
  defaultOpen = true,
  maxHeightPx = 188,
}: {
  tools: readonly NormalizedToolStep[]
  chatSlot: ComponentSlots['chat_page']
  defaultOpen?: boolean
  maxHeightPx?: number
}) {
  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const railDensity = (chatSlot.agent_tree_density || 'balanced') as TreeRailDensity
  const railColor = resolveTreeRailColor(chatSlot)
  const treeRailChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: 'px-2.5 py-2',
  })
  const activityGroupStyle = (chatSlot.worked_for_activity_style || 'card') as WorkedForGroupStyle
  const activityChrome = resolveComponentChrome(chatSlot, 'worked_for_activity')
  const items = buildFlatRailItems({
    entries: [{ id: 'wf-preview-tools', kind: 'tools', tools: [...tools] }],
    chatSlot,
    findApprovalForTool: () => undefined,
  })
  const totalToolMs = tools.reduce((acc, t) => acc + (t.duration_ms ?? 0), 0)
  const activityLabel = resolveAgentActivityLabel(chatSlot)
  return (
    <WorkedForSubgroup
      slot="worked-for-agent-activity"
      label={activityLabel}
      meta={`${tools.length} ${tools.length === 1 ? 'step' : 'steps'}`}
      icon={Wrench}
      groupStyle={activityGroupStyle}
      chromeClass={activityChrome}
      defaultOpen={defaultOpen}
      toolCount={tools.length}
      durationMs={totalToolMs}
      tools={tools}
    >
      <WorkedForActivityScrollBody
        items={items}
        chatSlot={chatSlot}
        railStyle={railStyle}
        railDensity={railDensity}
        railColor={railColor}
        treeRailChrome={treeRailChrome}
        maxHeightPx={maxHeightPx}
      />
    </WorkedForSubgroup>
  )
}

function InterleavedAutoScrollViewport({
  watchKey,
  maxHeightPx,
  autoScroll = true,
  children,
}: {
  watchKey: string | number
  maxHeightPx: number
  autoScroll?: boolean
  children: ReactNode
}) {
  const scrollRef = useRef<HTMLDivElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const pinnedRef = useRef(true)
  const [hasTopOverflow, setHasTopOverflow] = useState(false)

  const syncTopOverflow = () => {
    const el = scrollRef.current
    if (!el) return
    setHasTopOverflow(el.scrollTop > 2)
  }

  useEffect(() => {
    if (!autoScroll) {
      syncTopOverflow()
      return
    }
    const el = scrollRef.current
    if (!el || !pinnedRef.current) {
      syncTopOverflow()
      return
    }
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight
        setHasTopOverflow(scrollRef.current.scrollTop > 2)
      }
    })
    el.scrollTop = el.scrollHeight
    setHasTopOverflow(el.scrollTop > 2)
    return () => window.cancelAnimationFrame(raf)
  }, [watchKey, autoScroll])

  useEffect(() => {
    if (!autoScroll || typeof ResizeObserver === 'undefined') return
    const inner = contentRef.current
    if (!inner) return
    const ro = new ResizeObserver(() => {
      const el = scrollRef.current
      if (el && pinnedRef.current) {
        el.scrollTop = el.scrollHeight
        setHasTopOverflow(el.scrollTop > 2)
      }
    })
    ro.observe(inner)
    return () => ro.disconnect()
  }, [autoScroll])

  return (
    <div className="relative min-w-0">
      <div
        aria-hidden="true"
        data-slot="interleaved-top-scroll-shadow"
        data-active={hasTopOverflow ? 'true' : 'false'}
        className="pointer-events-none absolute inset-x-0 top-0 z-10 h-9 transition-opacity duration-200"
        style={{
          opacity: hasTopOverflow ? 1 : 0,
          background:
            'linear-gradient(to bottom, var(--bg) 0%, color-mix(in srgb, var(--bg) 78%, transparent) 42%, transparent 100%)',
        }}
      />
      <div
        ref={scrollRef}
        onScroll={() => {
          const el = scrollRef.current
          if (!el) return
          pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 36
          setHasTopOverflow(el.scrollTop > 2)
        }}
        data-slot="interleaved-autoscroll-viewport"
        data-scrollable="true"
        className="scrollbar-hide flex min-w-0 flex-col overflow-y-auto overflow-x-hidden pt-2 pb-4 pr-2.5"
        style={{
          maxHeight: maxHeightPx,
          maskImage: hasTopOverflow
            ? 'linear-gradient(to bottom, transparent 0px, black 22px, black calc(100% - 8px), transparent 100%)'
            : 'linear-gradient(to bottom, black 0px, black calc(100% - 8px), transparent 100%)',
          WebkitMaskImage: hasTopOverflow
            ? 'linear-gradient(to bottom, transparent 0px, black 22px, black calc(100% - 8px), transparent 100%)'
            : 'linear-gradient(to bottom, black 0px, black calc(100% - 8px), transparent 100%)',
        }}
      >
        <div ref={contentRef} className="flex min-w-0 flex-col gap-2">
          {children}
        </div>
      </div>
      <CompactScrollOverlay
        targetRef={scrollRef}
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        chatScoped={true}
      />
    </div>
  )
}

const LIVE_VERB_PROGRESSIVE: Readonly<Record<string, string>> = {
  Read: 'Reading',
  Edit: 'Editing',
  Write: 'Writing',
  Create: 'Creating',
  Open: 'Opening',
  Run: 'Running',
  Execute: 'Executing',
  Search: 'Searching',
  Find: 'Finding',
  List: 'Listing',
  Fetch: 'Fetching',
  Browse: 'Browsing',
  Crawl: 'Crawling',
  Audit: 'Auditing',
  Map: 'Mapping',
  Vault: 'Checking vault',
  Recall: 'Recalling',
  Catalog: 'Checking catalog',
  History: 'Searching history',
  Memory: 'Updating memory',
  Skill: 'Using skill',
  Graph: 'Querying graph',
  Inspect: 'Inspecting',
  Brain: 'Checking brain',
  Discover: 'Discovering tools',
  Batch: 'Running tools',
  Git: 'Running git',
  Subagent: 'Running subagent',
  Orchestrate: 'Orchestrating',
}

function resolveRunningToolFromState(
  entries: readonly ExecutionTimelineEntry[],
  aggregatedTools?: readonly NormalizedToolStep[],
): NormalizedToolStep | undefined {
  if (aggregatedTools && aggregatedTools.length > 0) {
    for (let i = aggregatedTools.length - 1; i >= 0; i--) {
      if (aggregatedTools[i]?.status === 'running') return aggregatedTools[i]
    }
  }
  for (let i = entries.length - 1; i >= 0; i--) {
    const e = entries[i]
    if (e?.kind === 'tools') {
      for (let j = e.tools.length - 1; j >= 0; j--) {
        if (e.tools[j]?.status === 'running') return e.tools[j]
      }
    }
  }
  return undefined
}

function deriveLivePhaseLabel(
  entries: readonly ExecutionTimelineEntry[],
  aggregatedTools?: readonly NormalizedToolStep[],
  finalText?: string,
  chatSlot?: ComponentSlots['chat_page'],
): { label: string; phase: AgentLivePhase; activeToolVerb?: string } {
  const runningTool = resolveRunningToolFromState(entries, aggregatedTools)
  const hasActiveThinking = hasActiveThinkingEntry(entries)
  const phase = deriveAgentLivePhase({
    isRunning: true,
    liveText: finalText ?? '',
    hasActiveThinking,
    runningTool,
  })
  if (runningTool) {
    const { toolName } = inspectRunningToolAction(runningTool)
    const desc = getToolDescriptor(toolName)
    const vocabKey = chatSlot?.agent_phase_vocabulary || 'zenko_default'
    if (vocabKey !== 'zenko_default') {
      const customWord = stripTrailingEllipsis(resolvePhaseWord(phase, chatSlot))
      return {
        label: ensureEllipsis(customWord),
        phase,
        activeToolVerb: customWord,
      }
    }
    const progressive = stripTrailingEllipsis(
      LIVE_VERB_PROGRESSIVE[desc.verb] || resolvePhaseWord(phase, chatSlot),
    )
    return {
      label: ensureEllipsis(progressive),
      phase,
      activeToolVerb: progressive,
    }
  }
  if (phase === 'writing') {
    const word = resolvePhaseWord('writing', chatSlot)
    return { label: ensureEllipsis(word), phase: 'writing' }
  }
  return { label: resolvePhaseWord(phase, chatSlot), phase }
}

/**
 * Unified pinned live header row for Interleaved Trace mode.
 * Replaces plain "Working for …" with the user's configured ThinkingLoaderGlyph +
 * dynamic animated phase label ("Thinking" / "Fetching…" / "Running…" / "Writing…") +
 * elapsed clock + step summary + collapse chevron — zero detached bottom thinking row.
 */
export function LiveInterleavedHeaderRow({
  entries,
  aggregatedTools,
  finalText,
  isRunning,
  startedAt,
  chatSlot,
  open,
  onToggle,
}: {
  entries: readonly ExecutionTimelineEntry[]
  aggregatedTools?: readonly NormalizedToolStep[]
  finalText?: string
  isRunning: boolean
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  open: boolean
  onToggle: () => void
}) {
  const { ms: elapsedMs } = useChatcnElapsed({
    running: isRunning,
    startedAt,
  })
  const workedStyle = normalizeWorkedForStyle(chatSlot.worked_for_style)
  const workedForChrome = resolveComponentChrome(chatSlot, 'worked_for', {
    padIfStyled: 'px-3 py-1.5',
  })
  const hasSteps = entries.some(
    (e) => e.kind === 'thinking' || e.kind === 'tools' || e.kind === 'compaction' || e.kind === 'note',
  )
  const livePhase = useMemo(
    () => deriveLivePhaseLabel(entries, aggregatedTools, finalText, chatSlot),
    [entries, aggregatedTools, finalText, chatSlot],
  )
  const durLabel =
    chatSlot.worked_for_show_duration !== false ? formatCompactDuration(elapsedMs) : ''
  const stepSummary = useMemo(
    () =>
      hasSteps && chatSlot.worked_for_show_summary !== false
        ? summarizeWorkEntries(entries, {
            includeWorkedPrefix: false,
            showDuration: false,
            showSummary: true,
          })
        : '',
    [entries, hasSteps, chatSlot.worked_for_show_summary],
  )
  const chevron = hasSteps ? (
    <motion.span
      aria-hidden="true"
      animate={{ rotate: open ? 90 : 0 }}
      transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
      className="inline-flex shrink-0 text-[var(--muted)]/80"
    >
      <ChevronRight className="size-3.5" />
    </motion.span>
  ) : null

  return (
    <button
      type="button"
      data-slot="live-interleaved-header"
      data-live-phase={livePhase.phase}
      data-open={open ? 'true' : 'false'}
      onClick={hasSteps ? onToggle : undefined}
      className={cn(
        WORKED_FOR_BUTTON_CLASSES[workedStyle],
        !hasSteps && 'cursor-default',
        workedForChrome,
      )}
    >
      {chevron}
      <span className="inline-flex min-w-0 items-center gap-2">
        {isRunning ? (
          <ThinkingAnimationRow
            label={livePhase.label}
            phase={livePhase.phase}
            startedAt={undefined}
            chatSlot={chatSlot}
            className="shrink-0"
          />
        ) : (
          <span className="truncate font-medium text-[var(--fg)]/88">{livePhase.label}</span>
        )}
        {durLabel ? (
          <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--muted)]/75">
            {durLabel}
          </span>
        ) : null}
        {stepSummary && stepSummary !== 'working' ? (
          <span className="min-w-0 truncate text-[12px] text-[var(--muted)]/80">
            · {stepSummary}
          </span>
        ) : null}
      </span>
    </button>
  )
}

/**
 * Unified pinned live header row for Calm Live Status mode.
 * Sticks directly inside `live-agent-header` beneath `Zenko <model>` and tracks the exact
 * live agent activity (`thinking` / `planning` / `searching` / `reading` / `editing` /
 * `running` / `analyzing` / `writing`) without random phase cycling.
 */
export function LiveCalmStatusHeaderRow({
  entries,
  aggregatedTools,
  finalText,
  isRunning,
  startedAt,
  durationMs,
  chatSlot,
}: {
  entries: readonly ExecutionTimelineEntry[]
  aggregatedTools?: readonly NormalizedToolStep[]
  finalText: string
  isRunning: boolean
  startedAt?: number
  durationMs?: number
  chatSlot: ComponentSlots['chat_page']
}) {
  const workChrome = resolveComponentChrome(chatSlot, 'agent_work', {
    padIfStyled: 'px-3 py-1.5',
  })
  const runningTool = resolveRunningToolFromState(entries, aggregatedTools)
  const phase = deriveAgentLivePhase({
    isRunning,
    liveText: finalText,
    hasActiveThinking: hasActiveThinkingEntry(entries),
    runningTool,
  })
  return (
    <div
      data-slot="live-calm-status-header"
      data-live-phase={phase}
      className={cn('min-w-0', workChrome)}
    >
      <LiveStateStatusRow
        isRunning={isRunning}
        phase={phase}
        startedAt={startedAt}
        durationMs={durationMs}
        chatSlot={chatSlot}
      />
    </div>
  )
}

/**
 * Unified pinned live header row for Vertical Stream mode.
 * Pins the live ThinkingLoaderGlyph + Thinking / Thoughts · <Tool>… + collapse chevron
 * directly inside `live-agent-header` (matching Interleaved Trace Mode cleanly).
 */
export function LiveVerticalThinkingHeaderRow({
  entries = [],
  hasThoughts,
  thinkingActive,
  aggregatedTools,
  finalText,
  isRunning,
  startedAt,
  chatSlot,
  open,
  onToggle,
}: {
  entries?: readonly ExecutionTimelineEntry[]
  hasThoughts: boolean
  thinkingActive: boolean
  aggregatedTools: readonly NormalizedToolStep[]
  finalText: string
  isRunning: boolean
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  open: boolean
  onToggle: () => void
}) {
  const { ms: elapsedMs } = useChatcnElapsed({
    running: isRunning,
    startedAt,
  })
  const liveActivity = useMemo(
    () => deriveLivePhaseLabel(entries, aggregatedTools, finalText, chatSlot),
    [entries, aggregatedTools, finalText, chatSlot],
  )
  const showDurations = chatSlot.agent_tree_show_durations !== false
  const durLabel = showDurations ? formatCompactDuration(elapsedMs) : ''
  const isThinkingPhase = liveActivity.phase === 'thinking' || (thinkingActive && !liveActivity.activeToolVerb)
  const liveLabel = isThinkingPhase
    ? resolvePhaseWord('thinking', chatSlot)
    : liveActivity.activeToolVerb
      ? hasThoughts
        ? `Thoughts · ${ensureEllipsis(liveActivity.activeToolVerb)}`
        : ensureEllipsis(liveActivity.activeToolVerb)
      : liveActivity.phase === 'writing'
        ? hasThoughts
          ? `Thoughts · ${ensureEllipsis(resolvePhaseWord('writing', chatSlot))}`
          : ensureEllipsis(resolvePhaseWord('writing', chatSlot))
        : 'Thoughts'

  return (
    <button
      type="button"
      data-slot="live-vertical-thinking-header"
      data-live-phase={liveActivity.phase}
      data-open={open ? 'true' : 'false'}
      onClick={hasThoughts ? onToggle : undefined}
      aria-expanded={hasThoughts ? open : undefined}
      className={cn(
        'flex w-full min-w-0 items-center justify-between gap-2 py-0.5 text-left transition-colors',
        hasThoughts ? 'cursor-pointer hover:text-[var(--fg)]' : 'cursor-default',
      )}
    >
      <span className="inline-flex min-w-0 items-center gap-2">
        {isRunning ? (
          <ThinkingAnimationRow
            label={liveLabel}
            phase={liveActivity.phase}
            startedAt={undefined}
            chatSlot={chatSlot}
            className="min-w-0"
          />
        ) : (
          <span className="inline-flex min-w-0 items-center gap-2 text-[13px] leading-5 text-[var(--muted)]">
            <Brain aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]/85" />
            <span className="truncate font-normal text-[var(--fg)]/88">{liveLabel}</span>
          </span>
        )}
        {durLabel ? (
          <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--muted)]/75">
            {durLabel}
          </span>
        ) : null}
      </span>
      {hasThoughts ? (
        <ChevronDown
          aria-hidden="true"
          className={cn(
            'size-3.5 shrink-0 text-[var(--muted)]/75 transition-transform duration-200',
            open && 'rotate-180',
          )}
        />
      ) : null}
    </button>
  )
}

function LiveInterleavedWorkSection({
  phases,
  allEntries,
  aggregatedTools,
  finalText,
  isRunning,
  isLive,
  startedAt,
  chatSlot,
  renderMarkdown,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
  externalHeader = false,
  controlledOpen,
  dockedApprovals = false,
}: {
  phases: readonly WorkPhase[]
  allEntries: readonly ExecutionTimelineEntry[]
  aggregatedTools?: readonly NormalizedToolStep[]
  finalText?: string
  isRunning: boolean
  isLive: boolean
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  renderMarkdown: (text: string, streaming: boolean) => ReactNode
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  externalHeader?: boolean
  controlledOpen?: boolean
  dockedApprovals?: boolean
}) {
  const [localOpen, setLocalOpen] = useState(true)
  const open = externalHeader ? (controlledOpen ?? true) : localOpen
  const workedStyle = normalizeWorkedForStyle(chatSlot.worked_for_style)
  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const railDensity = (chatSlot.agent_tree_density || 'balanced') as TreeRailDensity
  const railColor = resolveTreeRailColor(chatSlot)
  const workChrome = resolveComponentChrome(chatSlot, 'agent_work', {
    padIfStyled: 'px-3 py-2',
  })
  const treeRailChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: 'px-2.5 py-2',
  })
  if (phases.length === 0) {
    if (externalHeader) return null
    return (
      <div data-slot="live-interleaved-work" className={cn('min-w-0', workChrome)}>
        <LiveInterleavedHeaderRow
          entries={allEntries}
          aggregatedTools={aggregatedTools}
          finalText={finalText}
          isRunning={isRunning}
          startedAt={startedAt}
          chatSlot={chatSlot}
          open={open}
          onToggle={() => setLocalOpen((o) => !o)}
        />
      </div>
    )
  }

  return (
    <div
      data-slot="live-interleaved-work"
      data-worked-style={workedStyle}
      data-open={open ? 'true' : 'false'}
      data-external-header={externalHeader ? 'true' : undefined}
      className={cn('min-w-0', workChrome)}
    >
      {!externalHeader ? (
        <LiveInterleavedHeaderRow
          entries={allEntries}
          aggregatedTools={aggregatedTools}
          finalText={finalText}
          isRunning={isRunning}
          startedAt={startedAt}
          chatSlot={chatSlot}
          open={open}
          onToggle={() => setLocalOpen((o) => !o)}
        />
      ) : null}

      <SmoothDisclosure open={open} duration={0.26}>
        <div className={cn(externalHeader ? 'pb-2.5' : 'mt-1.5')}>
          <InterleavedAutoScrollViewport
            watchKey={`${phases.length}-${allEntries.length}-${allEntries.reduce(
              (acc, e) =>
                acc +
                (e.kind === 'thinking'
                  ? e.text.length + (e.active ? 7 : 0)
                  : e.kind === 'note'
                    ? e.text.length
                    : e.kind === 'tools'
                      ? e.tools.length * 17
                      : 1),
              0,
            )}`}
            maxHeightPx={284}
            autoScroll={open}
          >
            {phases.map((phase) => {
              const items = buildFlatRailItems({
                entries: phase.workEntries,
                startedAt,
                chatSlot,
                findApprovalForTool,
                onResolveApproval,
                onRetryTool,
                suppressActiveThinkingTitle: isRunning,
                dockedApprovals,
              })
              return (
                <div key={phase.id} className="flex flex-col gap-2">
                  {items.length > 0 ? (
                    <div
                      data-slot="agent-tree-rail"
                      className={cn('flex flex-col', treeRailChrome)}
                    >
                      <AnimatePresence initial={false}>
                        {items.map((item, idx) => (
                          <TreeRailRow
                            key={item.key}
                            isLast={idx === items.length - 1}
                            railStyle={railStyle}
                            railAnimation={(chatSlot.agent_tree_rail_animation || 'none') as TreeRailAnimation}
                            density={railDensity}
                            railColor={railColor}
                            stepIcon={item.stepIcon}
                            stepStatus={item.stepStatus}
                            stepIndex={idx}
                            animateEnter={true}
                          >
                            {item.node}
                          </TreeRailRow>
                        ))}
                      </AnimatePresence>
                    </div>
                  ) : null}
                  {phase.interimNote?.text.trim() ? (
                    <div className="py-0.5 pl-6 text-[13.5px] text-[var(--fg)]/85">
                      {renderMarkdown(
                        phase.interimNote.text,
                        Boolean(phase.interimNote.active && isLive && isRunning),
                      )}
                    </div>
                  ) : null}
                </div>
              )
            })}
          </InterleavedAutoScrollViewport>
        </div>
      </SmoothDisclosure>
    </div>
  )
}

function CompletedWorkedForDrawer({
  mode,
  phases,
  allEntries,
  totalDurationMs,
  chatSlot,
  renderMarkdown,
  findApprovalForTool,
  onResolveApproval,
  onRetryTool,
  dockedApprovals = false,
}: {
  mode: AgentResponseFlowProps['mode']
  phases: readonly WorkPhase[]
  allEntries: readonly ExecutionTimelineEntry[]
  totalDurationMs?: number
  chatSlot: ComponentSlots['chat_page']
  renderMarkdown: (text: string, streaming: boolean) => ReactNode
  findApprovalForTool: (tool: NormalizedToolStep) => ApprovalRecord | undefined
  onResolveApproval?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
  dockedApprovals?: boolean
}) {
  const defaultOpenPref = Boolean(chatSlot.worked_for_default_open)
  const [open, setOpen] = useState(defaultOpenPref)
  useEffect(() => {
    setOpen(defaultOpenPref)
  }, [defaultOpenPref])

  const workedStyle = normalizeWorkedForStyle(chatSlot.worked_for_style)
  const railStyle = (chatSlot.agent_tree_rail_style || 'curved') as TreeRailStyle
  const railDensity = (chatSlot.agent_tree_density || 'balanced') as TreeRailDensity
  const railColor = resolveTreeRailColor(chatSlot)
  const workChrome = resolveComponentChrome(chatSlot, 'agent_work', {
    padIfStyled: 'px-3 py-2',
  })
  const workedForChrome = resolveComponentChrome(chatSlot, 'worked_for', {
    padIfStyled: 'px-3 py-1.5',
  })
  const treeRailChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', {
    padIfStyled: 'px-2.5 py-2',
  })
  const workedPrefixPhrase = resolveWorkedForPrefix(chatSlot)
  const activityLabel = resolveAgentActivityLabel(chatSlot)
  const headerText = useMemo(
    () =>
      summarizeWorkEntries(allEntries, {
        totalDurationMs,
        includeWorkedPrefix: true,
        prefixPhrase: workedPrefixPhrase,
        showDuration: chatSlot.worked_for_show_duration !== false,
        showSummary: chatSlot.worked_for_show_summary !== false,
      }),
    [
      allEntries,
      totalDurationMs,
      workedPrefixPhrase,
      chatSlot.worked_for_show_duration,
      chatSlot.worked_for_show_summary,
    ],
  )
  const leadIcon = renderWorkedForLeadIcon(workedStyle, open)

  return (
    <div
      data-slot="worked-for-disclosure"
      data-worked-style={workedStyle}
      data-open={open ? 'true' : 'false'}
      className={cn('min-w-0', workChrome)}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className={cn(WORKED_FOR_BUTTON_CLASSES[workedStyle], workedForChrome)}
      >
        {leadIcon}
        <span
          className={cn(
            'truncate',
            workedStyle === 'icon_shimmer' && 'group-hover/wf:text-[var(--fg)]',
          )}
        >
          {headerText}
        </span>
        <motion.span
          aria-hidden="true"
          animate={{ rotate: open ? 90 : 0 }}
          transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
          className="inline-flex shrink-0 text-[var(--muted)]/80"
        >
          <ChevronRight className="size-3.5" />
        </motion.span>
      </button>

      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            key="worked-for-body"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
            className="overflow-hidden"
          >
            <div className="mt-2 flex flex-col gap-2.5">
          {mode === 'vertical_stream' ? (
            (() => {
              const thoughtEntries = allEntries.filter(
                (e): e is Extract<ExecutionTimelineEntry, { kind: 'thinking' }> => e.kind === 'thinking',
              )
              const combinedThoughts = thoughtEntries
                .map((e) => e.text.trim())
                .filter(Boolean)
                .join('\n\n')
              const activityEntries = allEntries.filter(
                (e) => e.kind === 'tools' || e.kind === 'compaction',
              )
              const interimNoteEntries = allEntries.filter(
                (e): e is Extract<ExecutionTimelineEntry, { kind: 'note' }> =>
                  e.kind === 'note' && e.text.trim().length > 0,
              )
              const activityItems = buildFlatRailItems({
                entries: activityEntries,
                chatSlot,
                findApprovalForTool,
                onResolveApproval,
                onRetryTool,
                dockedApprovals,
              })
              const toolCount = activityEntries.reduce(
                (acc, e) => acc + (e.kind === 'tools' ? e.tools.length : 1),
                0,
              )
              const thoughtDur = thoughtEntries.reduce((acc, e) => acc + (e.durationMs ?? 0), 0)
              const thoughtsGroupStyle = (chatSlot.worked_for_thoughts_style ||
                'card') as WorkedForGroupStyle
              const activityGroupStyle = (chatSlot.worked_for_activity_style ||
                'card') as WorkedForGroupStyle
              const thoughtsChrome = resolveComponentChrome(chatSlot, 'worked_for_thoughts')
              const activityChrome = resolveComponentChrome(chatSlot, 'worked_for_activity')
              const thoughtStreamStyle =
                chatSlot.chatcn_reasoning_stream_style || 'transitions_reasoning'
              return (
                <>
                  {combinedThoughts.length > 0 ? (
                    <WorkedForSubgroup
                      slot="worked-for-thoughts"
                      label="Thoughts"
                      meta={
                        thoughtDur > 0
                          ? formatCompactDuration(thoughtDur)
                          : `${thoughtEntries.length} ${thoughtEntries.length === 1 ? 'note' : 'notes'}`
                      }
                      icon={Brain}
                      groupStyle={thoughtsGroupStyle}
                      chromeClass={thoughtsChrome}
                      defaultOpen={false}
                    >
                      <WorkedForThoughtsStreamBody
                        text={combinedThoughts}
                        streamStyle={thoughtStreamStyle}
                        maxHeightPx={168}
                      />
                    </WorkedForSubgroup>
                  ) : null}

                  {activityItems.length > 0 ? (
                    <WorkedForSubgroup
                      slot="worked-for-agent-activity"
                      label={activityLabel}
                      meta={`${toolCount} ${toolCount === 1 ? 'step' : 'steps'}`}
                      icon={Wrench}
                      groupStyle={activityGroupStyle}
                      chromeClass={activityChrome}
                      defaultOpen={false}
                      toolCount={toolCount}
                      durationMs={totalDurationMs}
                      tools={activityEntries.flatMap((e) => (e.kind === 'tools' ? e.tools : []))}
                    >
                      <WorkedForActivityScrollBody
                        items={activityItems}
                        chatSlot={chatSlot}
                        railStyle={railStyle}
                        railDensity={railDensity}
                        railColor={railColor}
                        treeRailChrome={treeRailChrome}
                        maxHeightPx={210}
                      />
                    </WorkedForSubgroup>
                  ) : null}

                  {interimNoteEntries.length > 0 ? (
                    <div
                      data-slot="worked-for-interim-notes"
                      className="flex flex-col gap-2 pl-2 text-[13.5px] text-[var(--fg)]/85"
                    >
                      {interimNoteEntries.map((note) => (
                        <div key={note.id} data-slot="worked-for-interim-note">
                          {renderMarkdown(note.text, false)}
                        </div>
                      ))}
                    </div>
                  ) : null}
                </>
              )
            })()
          ) : (
            <InterleavedAutoScrollViewport
              watchKey={`${phases.length}-${allEntries.length}`}
              maxHeightPx={236}
              autoScroll={open}
            >
              {phases.map((phase) => {
                const items = buildFlatRailItems({
                  entries: phase.workEntries,
                  chatSlot,
                  findApprovalForTool,
                  onResolveApproval,
                  onRetryTool,
                  dockedApprovals,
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
                            railAnimation={(chatSlot.agent_tree_rail_animation || 'none') as TreeRailAnimation}
                            density={railDensity}
                            railColor={railColor}
                            stepIcon={item.stepIcon}
                            stepStatus={item.stepStatus}
                            stepIndex={idx}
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
            </InterleavedAutoScrollViewport>
          )}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  )
}

/* ============================================================================
 * Unified Declarative Live Phase Derivation (Shared Across All 3 Working Modes)
 * ========================================================================== */

const TOOL_EXACT_PHASE: Readonly<Record<string, AgentLivePhase>> = {
  // Planning & orchestration
  plan_update: 'planning',
  record_brainstorm: 'planning',
  session_task: 'planning',
  orchestrate_control: 'planning',
  // Searching & web discovery
  code_search: 'searching',
  glob_find: 'searching',
  glob: 'searching',
  find_files: 'searching',
  search_files: 'searching',
  search_code: 'searching',
  grep_search: 'searching',
  grep: 'searching',
  ripgrep: 'searching',
  web_search: 'searching',
  zsearch: 'searching',
  zsearch_recall: 'searching',
  zcrawl: 'searching',
  zbrowser: 'searching',
  web_fetch: 'searching',
  fetch_url: 'searching',
  tool_search: 'searching',
  session_search: 'searching',
  // Reading & inspection
  read_file: 'reading',
  file_read: 'reading',
  view_file: 'reading',
  list_dir: 'reading',
  skill_view: 'reading',
  desktop_open: 'reading',
  job_list: 'reading',
  job_read: 'reading',
  agent_list: 'reading',
  // Editing & authoring
  edit_file: 'editing',
  file_edit: 'editing',
  hash_edit: 'editing',
  patch_file: 'editing',
  apply_patch: 'editing',
  write_file: 'editing',
  file_write: 'editing',
  create_file: 'editing',
  skill_manage: 'editing',
  // Running commands & subagents
  shell_exec: 'running',
  shell: 'running',
  bash: 'running',
  run_command: 'running',
  pty_exec: 'running',
  code_exec: 'running',
  python_exec: 'running',
  script_block: 'running',
  job_wait: 'running',
  job_input: 'running',
  job_stop: 'running',
  goal_loop: 'running',
  spawn_agent: 'running',
  agent_wait: 'running',
  agent_kill: 'running',
  agent_worktree: 'running',
  agent_message: 'running',
  delegate_codex: 'running',
  delegate_gemini: 'running',
  // Analysis & auditing
  code_minimalism: 'analyzing',
  debt_scan: 'analyzing',
  arch_map: 'analyzing',
  knowledge_graph: 'analyzing',
  context_inspect: 'analyzing',
  skill_eval: 'analyzing',
}

const GIT_ACTION_PHASE: Readonly<Record<string, AgentLivePhase>> = {
  status: 'reading',
  diff: 'analyzing',
  log: 'reading',
  blame: 'reading',
  show: 'reading',
  tag: 'reading',
  tags: 'reading',
  branch: 'reading',
  stage: 'editing',
  add: 'editing',
  unstage: 'editing',
  commit: 'editing',
}

const SCOPED_TOOL_ACTION_PHASE: Readonly<
  Record<string, Readonly<Record<string, AgentLivePhase>>>
> = {
  git_tool: GIT_ACTION_PHASE,
  git: GIT_ACTION_PHASE,
  zpowers: {
    write_spec: 'planning',
    write_plan: 'planning',
    fast_track: 'planning',
    status: 'reading',
    log_debug: 'analyzing',
    run_review: 'analyzing',
    record_review: 'analyzing',
    write_walkthrough: 'writing',
  },
  research_vault: {
    recall: 'searching',
    search: 'searching',
    list: 'reading',
    read: 'reading',
    get: 'reading',
    refresh: 'searching',
    upsert: 'editing',
  },
  project_brain: {
    search: 'searching',
    query: 'searching',
    list_pages: 'reading',
    list: 'reading',
    status: 'reading',
    overview: 'reading',
    read_page: 'reading',
    read_root: 'reading',
    read: 'reading',
    impact: 'analyzing',
    lint: 'analyzing',
    init: 'editing',
    create_page: 'editing',
    update_truth: 'editing',
    update_root: 'editing',
    append_timeline: 'editing',
    archive_page: 'editing',
    ingest_raw: 'editing',
  },
  knowledge_catalog: {
    search: 'searching',
    list: 'reading',
    read: 'reading',
    upsert: 'editing',
  },
  memory_tool: {
    search: 'searching',
    retrieve: 'searching',
    browse: 'reading',
    manifest: 'reading',
    read: 'reading',
    get_var: 'reading',
    list_vars: 'reading',
    outcomes: 'analyzing',
    relations: 'analyzing',
    write: 'editing',
    save: 'editing',
    set_var: 'editing',
    compress_doc: 'analyzing',
  },
  lsp: {
    status: 'reading',
    diagnostics: 'analyzing',
    definition: 'searching',
    type_definition: 'searching',
    implementation: 'searching',
    references: 'searching',
    hover: 'reading',
    document_symbols: 'reading',
    workspace_symbols: 'searching',
    incoming_calls: 'analyzing',
    outgoing_calls: 'analyzing',
    rename: 'editing',
  },
  code_refactor: {
    preview: 'analyzing',
    apply: 'editing',
  },
}

const PHASE_TOOL_RULES: readonly { patterns: readonly string[]; phase: AgentLivePhase }[] = [
  { patterns: ['plan', 'todo', 'task', 'brainstorm', 'roadmap'], phase: 'planning' },
  { patterns: ['search', 'fetch', 'browse', 'crawl', 'grep', 'glob', 'find', 'web'], phase: 'searching' },
  { patterns: ['read', 'view', 'cat', 'list', 'ls', 'inspect', 'recall'], phase: 'reading' },
  { patterns: ['edit', 'write', 'patch', 'replace', 'create', 'save', 'delete'], phase: 'editing' },
  { patterns: ['shell', 'bash', 'exec', 'pty', 'run', 'test', 'cargo', 'npm'], phase: 'running' },
  { patterns: ['analyz', 'audit', 'review', 'diff', 'graph', 'trace', 'eval'], phase: 'analyzing' },
]

function hasActiveThinkingEntry(entries?: readonly ExecutionTimelineEntry[]): boolean {
  if (!entries || entries.length === 0) return false
  for (let i = entries.length - 1; i >= 0; i--) {
    const entry = entries[i]
    if (entry?.kind === 'thinking' && entry.active) return true
    if (entry?.kind === 'tools' || entry?.kind === 'note') break
  }
  return false
}

function inspectRunningToolAction(tool: NormalizedToolStep): {
  toolName: string
  action?: string
} {
  const unwrapped = unwrapNormalizedTool(tool)
  let name = unwrapped.name.trim().toLowerCase()
  let argsObj = parseArgsObject(unwrapped.raw_args, unwrapped.args_preview)

  if (name === 'batch_tools' && Array.isArray(argsObj.calls) && argsObj.calls.length > 0) {
    const first = argsObj.calls[0]
    if (first && typeof first === 'object' && !Array.isArray(first)) {
      const rec = first as Record<string, unknown>
      const rawInnerName =
        (typeof rec.tool === 'string' && rec.tool.trim()) ||
        (typeof rec.name === 'string' && rec.name.trim()) ||
        ''
      let innerArgs = parseArgsObject(rec.args ?? rec.arguments)
      let innerName = rawInnerName.toLowerCase()
      if (innerName === 'invoke_tool') {
        const proxyTarget =
          (typeof innerArgs.tool === 'string' && innerArgs.tool.trim()) ||
          (typeof innerArgs.name === 'string' && innerArgs.name.trim()) ||
          ''
        if (proxyTarget) {
          innerName = proxyTarget.toLowerCase()
          innerArgs = parseArgsObject(innerArgs.args ?? innerArgs.arguments)
        }
      }
      if (innerName) {
        name = innerName
        argsObj = innerArgs
      }
    }
  }

  const rawAction =
    (typeof argsObj.action === 'string' && argsObj.action.trim()) ||
    (typeof argsObj.command === 'string' && argsObj.command.trim()) ||
    (typeof argsObj.op === 'string' && argsObj.op.trim()) ||
    undefined
  return {
    toolName: name,
    action: rawAction ? rawAction.toLowerCase() : undefined,
  }
}

function classifyToolPhase(toolName: string, action?: string): AgentLivePhase {
  const low = toolName.trim().toLowerCase()
  const scoped = SCOPED_TOOL_ACTION_PHASE[low]
  if (scoped && action && scoped[action]) {
    return scoped[action]
  }
  const exact = TOOL_EXACT_PHASE[low]
  if (exact) return exact
  const hit = PHASE_TOOL_RULES.find((rule) => rule.patterns.some((p) => low.includes(p)))
  return hit ? hit.phase : 'working'
}

function deriveAgentLivePhase(opts: {
  isRunning: boolean
  liveText: string
  hasActiveThinking?: boolean
  runningTool?: NormalizedToolStep
  activeToolName?: string
}): AgentLivePhase {
  // 1. Active tool ALWAYS takes priority over any earlier interim text.
  if (opts.runningTool) {
    const { toolName, action } = inspectRunningToolAction(opts.runningTool)
    return classifyToolPhase(toolName, action)
  }
  if (opts.activeToolName) {
    return classifyToolPhase(opts.activeToolName)
  }
  // 2. Active thinking stream takes priority while the model is reasoning.
  if (opts.hasActiveThinking) return 'thinking'
  // 3. Streaming answer prose.
  if (opts.liveText.trim().length > 0) return 'writing'
  return 'thinking'
}

interface SurfacedZCraftOutput {
  key: string
  tool: NormalizedToolStep
  args: Record<string, unknown>
}

function parseJsonObjectSafe(raw: unknown): Record<string, unknown> {
  if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
    return raw as Record<string, unknown>
  }
  if (typeof raw !== 'string' || !raw.trim()) return {}
  try {
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : {}
  } catch {
    return {}
  }
}

/**
 * Deterministically parses `batch_tools` result sections (`--- [i/N] `tool` (OK, ...) ---`)
 * into a 0-based index -> body map without regex so batched ZCraft tool outputs surface cleanly.
 */
function parseBatchResultSections(
  content: string | undefined,
): Map<number, { toolName: string; ok: boolean; body: string }> {
  const sections = new Map<number, { toolName: string; ok: boolean; body: string }>()
  if (!content) return sections
  const marker = '--- ['
  let cursor = content.indexOf(marker)
  while (cursor !== -1) {
    const headerEnd = content.indexOf('\n', cursor)
    if (headerEnd === -1) break
    const header = content.slice(cursor + marker.length, headerEnd)
    const slashIdx = header.indexOf('/')
    const numStr = slashIdx > 0 ? header.slice(0, slashIdx).trim() : ''
    const oneBased = Number.parseInt(numStr, 10)
    const tickStart = header.indexOf('`')
    const tickEnd = tickStart >= 0 ? header.indexOf('`', tickStart + 1) : -1
    const toolName =
      tickStart >= 0 && tickEnd > tickStart
        ? header.slice(tickStart + 1, tickEnd).trim().toLowerCase()
        : ''
    const nextMarker = content.indexOf(`\n${marker}`, headerEnd)
    const body = (
      nextMarker === -1 ? content.slice(headerEnd + 1) : content.slice(headerEnd + 1, nextMarker)
    ).trim()
    if (Number.isFinite(oneBased) && oneBased >= 1) {
      sections.set(oneBased - 1, { toolName, ok: header.includes('(OK'), body })
    }
    cursor = nextMarker === -1 ? -1 : nextMarker + 1
  }
  return sections
}

function expandNormalizedZCraftCandidates(
  rawTool: NormalizedToolStep,
): Array<{ tool: NormalizedToolStep; args: Record<string, unknown>; inferredOutput?: boolean }> {
  if (rawTool.status !== 'ok') return []
  const unwrapped = unwrapNormalizedTool(rawTool)
  const lowerName = (unwrapped.name || '').trim().toLowerCase()

  if (lowerName === 'zcraft' || lowerName === 'zstudio') {
    const args = parseJsonObjectSafe(unwrapped.raw_args ?? unwrapped.args_preview)
    return [{ tool: unwrapped, args }]
  }

  if (lowerName === 'zdata') {
    const directOut = parseJsonObjectSafe(unwrapped.content)
    if (directOut.output || directOut.vault_path) {
      const args = parseJsonObjectSafe(unwrapped.raw_args ?? unwrapped.args_preview)
      return [{ tool: unwrapped, args }]
    }
    return []
  }

  // Also surface completed write_file, Python/shell_exec/script_block, and external/MCP media renders.
  const directArgs = parseJsonObjectSafe(unwrapped.raw_args ?? unwrapped.args_preview)
  const directOut = parseJsonObjectSafe(unwrapped.content)
  if (classifyMediaGenerationTool(lowerName, directArgs, directOut, unwrapped.content)) {
    return [{ tool: unwrapped, args: directArgs, inferredOutput: true }]
  }

  if (lowerName === 'batch_tools') {
    const outer = parseJsonObjectSafe(unwrapped.raw_args ?? unwrapped.args_preview)
    const calls = Array.isArray(outer.calls) ? outer.calls : []
    const sectionMap = parseBatchResultSections(unwrapped.content)
    const expanded: Array<{
      tool: NormalizedToolStep
      args: Record<string, unknown>
      inferredOutput?: boolean
    }> = []

    if (calls.length > 0) {
      for (let i = 0; i < calls.length; i++) {
        const entry = calls[i]
        if (!entry || typeof entry !== 'object') continue
        const rec = entry as Record<string, unknown>
        let innerName = String(rec.tool ?? rec.name ?? rec.tool_name ?? '')
          .trim()
          .toLowerCase()
        let innerArgs = parseJsonObjectSafe(rec.args ?? rec.arguments ?? rec.input)
        // Unwrap nested `invoke_tool` calls inside `batch_tools` (e.g. `{ tool: "invoke_tool", args: { tool: "zcraft" | "zstudio", args: ... } }`).
        if (innerName === 'invoke_tool') {
          const nestedTool = String(innerArgs.tool ?? innerArgs.name ?? innerArgs.tool_name ?? '')
            .trim()
            .toLowerCase()
          if (nestedTool) {
            innerName = nestedTool
            innerArgs = parseJsonObjectSafe(
              innerArgs.args ?? innerArgs.arguments ?? innerArgs.input,
            )
          }
        }
        const sec = sectionMap.get(i)
        if (sec && !sec.ok) continue
        const secOut = parseJsonObjectSafe(sec?.body)
        const isZDataFileOutput =
          innerName === 'zdata' && Boolean(secOut.output || secOut.vault_path)
        const isMediaCandidate =
          innerName !== 'zcraft' &&
          innerName !== 'zstudio' &&
          !isZDataFileOutput &&
          Boolean(classifyMediaGenerationTool(innerName, innerArgs, secOut, sec?.body))
        if (
          innerName !== 'zcraft' &&
          innerName !== 'zstudio' &&
          !isZDataFileOutput &&
          !isMediaCandidate
        ) {
          continue
        }
        expanded.push({
          tool: {
            ...unwrapped,
            name: innerName,
            raw_args: innerArgs,
            args_preview: '',
            content: sec?.body ?? '',
          },
          args: innerArgs,
          inferredOutput: isMediaCandidate || undefined,
        })
      }
      return expanded
    }

    // Fallback when `raw_args` was truncated/absent: recover produced files straight from OK `zcraft`/`zstudio`/`zdata` result sections.
    for (const [, sec] of sectionMap.entries()) {
      if (
        (sec.toolName !== 'zcraft' && sec.toolName !== 'zstudio' && sec.toolName !== 'zdata') ||
        !sec.ok
      ) {
        continue
      }
      const parsedOut = parseJsonObjectSafe(sec.body)
      if (parsedOut.success === true && (parsedOut.output || parsedOut.vault_path)) {
        expanded.push({
          tool: {
            ...unwrapped,
            name: sec.toolName,
            raw_args: {},
            args_preview: '',
            content: sec.body,
          },
          args: {},
          inferredOutput: true,
        })
      }
    }
    return expanded
  }

  return []
}

interface SurfacedLiveMediaGen {
  key: string
  tool: NormalizedToolStep
  args: Record<string, unknown>
  descriptor: MediaGenerationDescriptor
}

/**
 * Extracts active (`running`) media generation tools (`zstudio` renders AND third-party/MCP
 * image/SVG/video generation tools, including inside `invoke_tool` or `batch_tools`) so live
 * animations surface directly in the response stream even when the tool trace is collapsed.
 */
function extractActiveMediaTools(tools: readonly NormalizedToolStep[]): SurfacedLiveMediaGen[] {
  const out: SurfacedLiveMediaGen[] = []
  const seen = new Set<string>()

  const pushCandidate = (
    key: string,
    tool: NormalizedToolStep,
    args: Record<string, unknown>,
  ) => {
    const descriptor = classifyMediaGenerationTool(tool.name, args)
    if (!descriptor || seen.has(key)) return
    seen.add(key)
    out.push({ key, tool, args, descriptor })
  }

  for (let idx = 0; idx < tools.length; idx++) {
    const rawTool = tools[idx]
    if (rawTool.status !== 'running') continue
    const unwrapped = unwrapNormalizedTool(rawTool)
    const lowerName = (unwrapped.name || '').trim().toLowerCase()
    const args = parseJsonObjectSafe(unwrapped.raw_args ?? unwrapped.args_preview)

    if (lowerName === 'batch_tools') {
      const calls = Array.isArray(args.calls) ? args.calls : []
      for (let i = 0; i < calls.length; i++) {
        const entry = calls[i]
        if (!entry || typeof entry !== 'object') continue
        const rec = entry as Record<string, unknown>
        let innerName = String(rec.tool ?? rec.name ?? rec.tool_name ?? '')
          .trim()
          .toLowerCase()
        let innerArgs = parseJsonObjectSafe(rec.args ?? rec.arguments ?? rec.input)
        if (innerName === 'invoke_tool') {
          const nested = String(innerArgs.tool ?? innerArgs.name ?? innerArgs.tool_name ?? '')
            .trim()
            .toLowerCase()
          if (nested) {
            innerName = nested
            innerArgs = parseJsonObjectSafe(
              innerArgs.args ?? innerArgs.arguments ?? innerArgs.input,
            )
          }
        }
        if (!innerName) continue
        pushCandidate(
          `live-media-${idx}-${i}-${innerName}`,
          { ...unwrapped, name: innerName, raw_args: innerArgs, args_preview: '' },
          innerArgs,
        )
      }
      continue
    }

    pushCandidate(`live-media-${idx}-${lowerName}`, unwrapped, args)
  }

  return out
}

/**
 * Extracts completed, deduplicated ZCraft output artifacts from a turn's tool trace (direct
 * `zcraft`, `invoke_tool("zcraft")`, and `batch_tools` batches) so they surface directly beneath
 * the assistant's reply outside the collapsed `Worked for` drawer. Latest edit per file wins.
 */
function extractSurfacedZCraftOutputs(
  tools: readonly NormalizedToolStep[],
  finalText = '',
): SurfacedZCraftOutput[] {
  interface CandidateEntry extends SurfacedZCraftOutput {
    canonicalKey: string
    basenameKey: string
    action: string
    mediaKind: string | null
    order: number
    consumedInputs: Set<string>
  }

  const byCanon = new Map<string, CandidateEntry>()
  let order = 0

  for (const rawTool of tools) {
    for (const { tool, args, inferredOutput } of expandNormalizedZCraftCandidates(rawTool)) {
      const rawAction =
        (typeof args.action === 'string' && args.action) ||
        extractJsonStringField(tool.args_preview, ['action']) ||
        ''
      const action = normalizeZCraftAction(rawAction)
      if (!inferredOutput && !ZCRAFT_OUTPUT_ACTIONS.has(action)) continue
      const normalizedArgs: Record<string, unknown> = { ...args, action }
      const out = parseJsonObjectSafe(tool.content)
      // Do not surface broken output cards for rolled-back atomic `batch` transactions.
      const receipt =
        out.receipt && typeof out.receipt === 'object'
          ? (out.receipt as Record<string, unknown>)
          : null
      if (
        out.rolled_back === true ||
        out.committed === false ||
        receipt?.rolled_back === true ||
        receipt?.committed === false ||
        (typeof out.exit_code === 'number' && out.exit_code !== 0)
      ) {
        continue
      }
      const mediaDescHint = classifyMediaGenerationTool(
        tool.name,
        normalizedArgs,
        out,
        tool.content,
      )
      const artifactPath =
        (typeof out.vault_path === 'string' && out.vault_path.trim()) ||
        (typeof out.output === 'string' && out.output.trim()) ||
        (typeof out.image_url === 'string' && out.image_url.trim()) ||
        (typeof out.video_url === 'string' && out.video_url.trim()) ||
        (typeof out.media_url === 'string' && out.media_url.trim()) ||
        (typeof out.data_url === 'string' && out.data_url.trim()) ||
        mediaDescHint?.outputPath ||
        (typeof normalizedArgs.output === 'string' && normalizedArgs.output.trim()) ||
        (typeof normalizedArgs.path === 'string' && normalizedArgs.path.trim()) ||
        extractJsonStringField(tool.args_preview, ['output', 'path']) ||
        ''
      if (!artifactPath) continue
      const enrichedArgs: Record<string, unknown> =
        !normalizedArgs.output && artifactPath
          ? { ...normalizedArgs, output: artifactPath }
          : normalizedArgs
      const canonicalKey = canonicalMediaPathKey(artifactPath)
      const slashIdx = canonicalKey.lastIndexOf('/')
      const colonIdx = canonicalKey.lastIndexOf(':')
      const basenameKey = canonicalKey.slice(Math.max(slashIdx, colonIdx) + 1)
      const outExt = extFromPath(artifactPath)
      const mediaKind = mediaDescHint?.kind ?? mediaKindFromExt(outExt) ?? null
      const consumedInputs = extractConsumedInputMediaKeys(tool.name, normalizedArgs, artifactPath)

      if (byCanon.has(canonicalKey)) byCanon.delete(canonicalKey)
      byCanon.set(canonicalKey, {
        key: canonicalKey,
        canonicalKey,
        basenameKey,
        action,
        mediaKind,
        order: order++,
        consumedInputs,
        tool,
        args: enrichedArgs,
      })
    }
  }

  let entries = Array.from(byCanon.values())
  if (entries.length <= 1) {
    return entries.map(({ key, tool, args }) => ({ key, tool, args }))
  }

  // 1. Lineage pruning: suppress intermediate outputs consumed as inputs by a later build step.
  entries = entries.filter((cand) => {
    const consumedByLater = entries.some(
      (later) =>
        later.order > cand.order &&
        (later.consumedInputs.has(cand.canonicalKey) ||
          (cand.basenameKey.length > 0 && later.consumedInputs.has(cand.basenameKey))),
    )
    return !consumedByLater
  })

  // 2. Final-answer deliverable alignment & diagnostic QA suppression:
  //    When the assistant's final message explicitly links concrete media deliverable(s), keep
  //    those deliverables per media kind and suppress earlier scratch/voice-test/QA artifacts
  //    (they remain inspectable inside the collapsed tool trace drawer).
  const referencedKeys = extractReferencedMediaKeysFromText(finalText)
  const isReferenced = (entry: CandidateEntry) =>
    referencedKeys.has(entry.canonicalKey) ||
    (entry.basenameKey.length > 0 && referencedKeys.has(entry.basenameKey))

  const hasNonQaDeliverable = entries.some((e) => !ZSTUDIO_DIAGNOSTIC_QA_ACTIONS.has(e.action))
  if (hasNonQaDeliverable) {
    entries = entries.filter(
      (e) => !ZSTUDIO_DIAGNOSTIC_QA_ACTIONS.has(e.action) || isReferenced(e),
    )
  }

  if (referencedKeys.size > 0) {
    const referencedKinds = new Set<string>()
    for (const e of entries) {
      if (e.mediaKind && isReferenced(e)) {
        referencedKinds.add(e.mediaKind)
      }
    }
    if (referencedKinds.size > 0) {
      entries = entries.filter(
        (e) => !e.mediaKind || !referencedKinds.has(e.mediaKind) || isReferenced(e),
      )
    }
  }

  return entries.map(({ key, tool, args }) => ({ key, tool, args }))
}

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
  /** When true, the caller renders `LiveInterleavedHeaderRow` inside the sticky turn header. */
  externalInterleavedHeader?: boolean
  /** Controlled open state when `externalInterleavedHeader` is true. */
  interleavedOpen?: boolean
  /** When true, the caller renders `LiveCalmStatusHeaderRow` inside the sticky turn header. */
  externalCalmHeader?: boolean
  /** When true, the caller renders `LiveVerticalThinkingHeaderRow` inside the sticky turn header. */
  externalVerticalHeader?: boolean
  /** Controlled open state for vertical thinking stream when `externalVerticalHeader` is true. */
  verticalThoughtsOpen?: boolean
  /** When true, interactive approval controls live in ComposerActionDrawer; trace rows only show status. */
  dockedApprovals?: boolean
  /** Active model ID for the turn (used to detect direct image/video generation models while streaming). */
  activeModel?: string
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
  externalInterleavedHeader = false,
  interleavedOpen,
  externalCalmHeader = false,
  externalVerticalHeader = false,
  verticalThoughtsOpen,
  dockedApprovals = false,
  activeModel,
}: AgentResponseFlowProps) {
  const markdownDensity = (chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'
  const cadence = chatSlot.chatcn_streaming_cadence !== false
  const caret = chatSlot.chatcn_streaming_caret !== false
  const approvalStyle = chatSlot.approval_style || 'chatcn_approval'
  const streamingStyle = chatSlot.streaming_style || 'chatcn_streaming_text'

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
  const mathChrome = resolveComponentChrome(chatSlot, 'chatcn_math')
  const mermaidChrome = resolveComponentChrome(chatSlot, 'chatcn_mermaid')
  const jsonChrome = resolveComponentChrome(chatSlot, 'chatcn_json_viewer')
  const ansiChrome = resolveComponentChrome(chatSlot, 'chatcn_ansi_output')
  const promptCardChrome = resolveComponentChrome(chatSlot, 'chatcn_prompt_card')
  const imageGenOpts = resolveMediaGenOptions(chatSlot, 'image')
  const richBlockOpts = useMemo(
    () => ({
      enableMath: chatSlot.chatcn_enable_math !== false,
      enableMermaid: chatSlot.chatcn_enable_mermaid !== false,
      enableJsonViewer: chatSlot.chatcn_enable_json_viewer !== false,
      enableAnsi: chatSlot.chatcn_enable_ansi !== false,
      enablePromptCards: chatSlot.chatcn_enable_prompt_cards !== false,
      mathVariant: chatSlot.chatcn_math_variant || 'clean_block',
      mermaidVariant: chatSlot.chatcn_mermaid_variant || 'card_toolbar',
      jsonVariant: chatSlot.chatcn_json_viewer_variant || 'tree_card',
      ansiVariant: chatSlot.chatcn_ansi_output_variant || 'terminal_card',
      promptCardVariant: chatSlot.chatcn_prompt_card_variant || 'chatgpt_canvas',
      mathChrome,
      mermaidChrome,
      jsonChrome,
      ansiChrome,
      promptCardChrome,
      mediaGen: {
        enabled: imageGenOpts.enabled,
        imageVariant: imageGenOpts.imageVariant,
        size: imageGenOpts.size,
        badgeVisibility: imageGenOpts.badgeVisibility,
        interactive: imageGenOpts.interactive,
        showPrompt: imageGenOpts.showPrompt,
        chromeClass: imageGenOpts.chromeClass,
      },
    }),
    [
      chatSlot.chatcn_enable_math,
      chatSlot.chatcn_enable_mermaid,
      chatSlot.chatcn_enable_json_viewer,
      chatSlot.chatcn_enable_ansi,
      chatSlot.chatcn_enable_prompt_cards,
      chatSlot.chatcn_math_variant,
      chatSlot.chatcn_mermaid_variant,
      chatSlot.chatcn_json_viewer_variant,
      chatSlot.chatcn_ansi_output_variant,
      chatSlot.chatcn_prompt_card_variant,
      imageGenOpts.enabled,
      imageGenOpts.imageVariant,
      imageGenOpts.size,
      imageGenOpts.badgeVisibility,
      imageGenOpts.interactive,
      imageGenOpts.showPrompt,
      imageGenOpts.chromeClass,
      mathChrome,
      mermaidChrome,
      jsonChrome,
      ansiChrome,
      promptCardChrome,
    ],
  )

  const runningTool = resolveRunningToolFromState(timeline, aggregatedTools)
  const calmPhase = deriveAgentLivePhase({
    isRunning,
    liveText: finalText,
    hasActiveThinking: hasActiveThinkingEntry(timeline),
    runningTool,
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

  const renderThinkingIndicatorNode = (label: string) => (
    <ThinkingAnimationRow label={label} phase={calmPhase} startedAt={startedAt} chatSlot={chatSlot} />
  )

  const renderUnmatchedApprovals = () => {
    if (dockedApprovals) return null
    const remaining = pendingApprovals.filter((a) => !matchedApprovalIds.has(a.id))
    if (remaining.length === 0) return null
    return (
      <div className="flex flex-col gap-2">
        {remaining.map((app) => {
          const desc = getToolDescriptor(app.tool_name)
          if (approvalStyle === 'aui_approval_card') {
            return (
              <AuiApprovalCard
                key={app.id}
                toolName={app.tool_name}
                summary={`Allow ${desc.verb}?`}
                command={app.args_preview || app.tool_name}
                risk={app.risk === 'dangerous' ? 'high' : 'medium'}
                onApprove={
                  onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined
                }
                onApproveAlways={
                  onResolveApproval ? () => onResolveApproval(app.id, 'always_allow') : undefined
                }
                onDeny={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
          if (approvalStyle === 'aui_permission_grant') {
            return (
              <AuiPermissionGrant
                key={app.id}
                capability={app.tool_name}
                requester="Zenko Agent"
                reach={[app.args_preview || `Execute ${app.tool_name}`]}
                scope="pending"
                onGrant={(decision) =>
                  onResolveApproval?.(
                    app.id,
                    decision === 'denied' ? 'deny' : decision === 'always' ? 'always_allow' : 'approve',
                  )
                }
                className={approvalChrome}
              />
            )
          }
          if (approvalStyle === 'easeui_tool_approval' || approvalStyle === 'easeui_approval') {
            return (
              <EaseToolApproval
                key={app.id}
                title={`Allow ${desc.verb}?`}
                description={app.args_preview || app.tool_name}
                status="pending"
                onApprove={
                  onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined
                }
                onDeny={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
          if (approvalStyle === 'kokonut_approval') {
            return (
              <KokonutAIToolApproval
                key={app.id}
                className={approvalChrome}
                calls={[
                  {
                    id: app.id,
                    tool: app.tool_name,
                    title: `Allow ${desc.verb}?`,
                    input: app.args_preview || app.tool_name,
                    reason: `Permission required for ${app.tool_name}.`,
                    destructive: app.risk === 'dangerous',
                    state: 'approval-requested',
                  },
                ]}
                onRespond={
                  onResolveApproval
                    ? (_id, approved, always) =>
                        onResolveApproval(app.id, !approved ? 'deny' : always ? 'always_allow' : 'approve')
                    : undefined
                }
              />
            )
          }
          if (approvalStyle === 'ai_elements_confirmation') {
            return (
              <AiElementsConfirmation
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
          if (approvalStyle === 'beautifului_approval_card') {
            return (
              <BeautifulUiApprovalCard
                key={app.id}
                title={`Allow ${desc.verb}?`}
                description={`Permission required for ${app.tool_name}.`}
                toolName={app.tool_name}
                command={app.args_preview || undefined}
                status="pending"
                onApprove={
                  onResolveApproval ? () => onResolveApproval(app.id, 'approve') : undefined
                }
                onAlwaysAllow={
                  onResolveApproval ? () => onResolveApproval(app.id, 'always_allow') : undefined
                }
                onReject={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
                className={approvalChrome}
              />
            )
          }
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
          if (approvalStyle === 'uistacks_approval_request') {
            return (
              <UiStacksApprovalRequest
                key={app.id}
                overline={app.tool_name}
                title={`Allow ${desc.verb}?`}
                description={app.args_preview?.slice(0, 120) || `Permission required for ${app.tool_name}.`}
                risk={app.risk === 'dangerous' ? 'high' : 'low'}
                details={
                  app.args_preview
                    ? [{ label: 'Arguments', value: app.args_preview.slice(0, 160), mono: true }]
                    : undefined
                }
                onApprove={
                  onResolveApproval
                    ? (scope) =>
                        onResolveApproval(app.id, scope === 'always' ? 'always_allow' : 'approve')
                    : undefined
                }
                onDeny={onResolveApproval ? () => onResolveApproval(app.id, 'deny') : undefined}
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

  const tableChrome = resolveComponentChrome(chatSlot, 'chatcn_table')
  const citationsChrome = resolveComponentChrome(chatSlot, 'citations')
  const inlineCodeChrome = resolveComponentChrome(chatSlot, 'chatcn_inline_code')
  const snippetChrome = resolveComponentChrome(chatSlot, 'chatcn_snippet')
  const linkHoverChrome = resolveComponentChrome(chatSlot, 'chatcn_link_hover')
  const checkboxChrome = resolveComponentChrome(chatSlot, 'chatcn_checkbox')
  const tableOpts = useMemo(
    () => ({
      variant: chatSlot.chatcn_table_variant || 'default',
      chromeClass: tableChrome,
    }),
    [chatSlot.chatcn_table_variant, tableChrome],
  )

  // Always render full structured `<Markdown>` during BOTH streaming and completed states so headings,
  // paragraphs, lists, math (KaTeX), code blocks, and tables never collapse into unaligned plain text
  // or flash/reflow when streaming finishes. Streaming styles apply smooth visual cadence/reveal CSS!
  const renderMarkdown = (text: string, streaming: boolean) => {
    if (text.trim().length === 0) return null
    const md = (
      <Markdown
        streaming={streaming}
        cadence={streaming && cadence}
        caret={caret}
        caretStyle={chatSlot.chatcn_streaming_caret_style || 'pulse_dot'}
        density={markdownDensity}
        markdownStyle={chatSlot.markdown_style || 'default'}
        headingStyle={chatSlot.heading_style}
        emphasisStyle={chatSlot.emphasis_style}
        proseDensity={chatSlot.prose_density}
        inlineCodeVariant={chatSlot.chatcn_inline_code_variant || 'pill'}
        inlineCodeChrome={inlineCodeChrome}
        snippetVariant={chatSlot.chatcn_snippet_variant || 'chatcn'}
        snippetChrome={snippetChrome}
        linkHoverStyle={chatSlot.link_hover_style}
        linkHoverChrome={linkHoverChrome}
        checkboxStyle={chatSlot.chat_checkbox_style}
        checkboxChrome={checkboxChrome}
        citationsStyle={chatSlot.citations_style || 'aicss_inline_citations'}
        citationsChrome={citationsChrome}
        table={tableOpts}
        codeBlock={codeBlockOpts}
        richBlocks={richBlockOpts}
      >
        {text}
      </Markdown>
    )
    if (streamingStyle === 'easeui_stream') {
      return (
        <EaseStreamingResponse
          status={streaming ? 'streaming' : 'complete'}
          className={streamingChrome}
        >
          {md}
        </EaseStreamingResponse>
      )
    }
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
    return (
      <div
        data-slot="streaming-markdown-host"
        data-streaming-style={streamingStyle}
        data-streaming={streaming ? 'true' : undefined}
        className={cn(
          'min-w-0',
          streaming && streamingStyle === 'breeze_blur_reveal' && 'zenko-breeze-blur-reveal',
          streamingChrome,
        )}
      >
        {md}
      </div>
    )
  }

  const phases = useMemo(() => splitIntoWorkPhases(timeline), [timeline])
  const hasWorkSteps = timeline.some(
    (e) => e.kind === 'thinking' || e.kind === 'tools' || e.kind === 'compaction' || e.kind === 'note',
  )
  const effectiveDurationMs =
    turnDurationMs && turnDurationMs > 0 ? turnDurationMs : thoughtDurationMs
  const isTurnComplete = !isRunning && (!isLive || pendingApprovals.length === 0)

  // Live Active Work Region Renderers (Declarative 3-mode dispatch — zero if/else ladders)
  // Separating the work section from the stable final-answer Markdown node guarantees ZERO
  // "eye-close" unmount/remount blink across all 3 Agent Working Modes when tools finish or complete!
  const LIVE_WORK_RENDERERS: Record<AgentResponseFlowProps['mode'], () => ReactNode> = {
    interleaved: () => (
      <LiveInterleavedWorkSection
        phases={phases}
        allEntries={timeline}
        aggregatedTools={aggregatedTools}
        finalText={finalText}
        isRunning={isRunning}
        isLive={isLive}
        startedAt={startedAt}
        chatSlot={chatSlot}
        renderMarkdown={renderMarkdown}
        findApprovalForTool={findApprovalForTool}
        onResolveApproval={onResolveApproval}
        onRetryTool={onRetryTool}
        externalHeader={externalInterleavedHeader}
        controlledOpen={interleavedOpen}
        dockedApprovals={dockedApprovals}
      />
    ),

    calm_status: () =>
      externalCalmHeader ? null : (
        <div className={cn('min-w-0', workChrome)}>
          <LiveStateStatusRow
            isRunning={isRunning}
            phase={calmPhase}
            startedAt={startedAt}
            durationMs={thoughtDurationMs}
            chatSlot={chatSlot}
          />
        </div>
      ),

    vertical_stream: () => {
      const thinkingActive = isLive && isRunning && calmPhase === 'thinking'
      const activeToolLabel = runningTool
        ? (() => {
            const { toolName } = inspectRunningToolAction(runningTool)
            const desc = getToolDescriptor(toolName)
            return LIVE_VERB_PROGRESSIVE[desc.verb] || resolvePhaseWord(calmPhase, chatSlot)
          })()
        : undefined
      const compactionEntries = timeline.filter((e) => e.kind === 'compaction')
      const toolAndCompactionEntries: ExecutionTimelineEntry[] = [
        ...(aggregatedTools.length > 0
          ? [{ id: 'vertical-tools', kind: 'tools' as const, tools: [...aggregatedTools] }]
          : []),
        ...compactionEntries,
      ]
      const flatToolItems = buildFlatRailItems({
        entries: toolAndCompactionEntries,
        startedAt,
        chatSlot,
        findApprovalForTool,
        onResolveApproval,
        onRetryTool,
        dockedApprovals,
      })
      const hasLiveFinalText = finalText.trim().length > 0
      const thinkDurLabel = thoughtDurationMs ? formatCompactDuration(thoughtDurationMs) : undefined
      const hasThoughtBody = aggregatedThinking.trim().length > 0
      const showToolsFeed =
        flatToolItems.length > 0 &&
        !(hasLiveFinalText && !runningTool && externalVerticalHeader && verticalThoughtsOpen === false)

      if (externalVerticalHeader && !hasThoughtBody && flatToolItems.length === 0) {
        return null
      }

      return (
        <div className={cn('flex min-w-0 flex-col', workChrome)}>
          {hasThoughtBody ? (
            <VerticalScrollableThinkingStream
              content={aggregatedThinking}
              thinkingActive={thinkingActive}
              phase={calmPhase}
              keepOpenWhileWorking={isLive && isRunning && !hasLiveFinalText}
              activeToolLabel={activeToolLabel}
              startedAt={startedAt}
              durationLabel={thinkDurLabel}
              chatSlot={chatSlot}
              externalHeader={externalVerticalHeader}
              controlledOpen={verticalThoughtsOpen}
            />
          ) : !externalVerticalHeader ? (
            renderThinkingIndicatorNode(
              activeToolLabel
                ? `${activeToolLabel}…`
                : hasLiveFinalText
                  ? 'Writing'
                  : 'Thinking',
            )
          ) : null}

          <SmoothDisclosure open={showToolsFeed} duration={0.26}>
            <div className={cn(hasThoughtBody && verticalThoughtsOpen !== false ? 'pt-2.5' : 'pt-0.5', 'pb-2.5')}>
              <VerticalScrollableToolsFeed
                items={flatToolItems}
                tools={aggregatedTools}
                chatSlot={chatSlot}
                activeToolLabel={activeToolLabel}
              />
            </div>
          </SmoothDisclosure>
        </div>
      )
    },
  }

  const verticalInterimNotes =
    !isTurnComplete && mode === 'vertical_stream' && finalText.trim().length === 0
      ? timeline.filter(
          (e): e is Extract<ExecutionTimelineEntry, { kind: 'note' }> =>
            e.kind === 'note' && e.text.trim().length > 0,
        )
      : []
  const latestVerticalInterimNote =
    verticalInterimNotes.length > 0
      ? verticalInterimNotes[verticalInterimNotes.length - 1]
      : undefined

  const flowSlotName = isTurnComplete
    ? `chatcn-flow-${mode}`
    : mode === 'calm_status'
      ? 'chatcn-flow-calm'
      : mode === 'vertical_stream'
        ? 'chatcn-flow-vertical'
        : 'chatcn-flow-interleaved'

  const hasFinalAnswer = finalText.trim().length > 0
  const activeMediaTools = useMemo(() => {
    if (isTurnComplete) return []
    return extractActiveMediaTools(aggregatedTools).filter((item) =>
      resolveMediaGenEnabled(chatSlot, item.descriptor.kind),
    )
  }, [chatSlot, isTurnComplete, aggregatedTools])
  const liveModelMediaKind = useMemo(() => {
    if (!isLive || !isRunning) return null
    if (activeMediaTools.length > 0) return null
    if (finalText.includes('![') || finalText.includes('data:image/')) return null
    const kind = classifyMediaGenerationModel(activeModel)
    return kind && resolveMediaGenEnabled(chatSlot, kind) ? kind : null
  }, [chatSlot, isLive, isRunning, activeMediaTools.length, finalText, activeModel])

  const surfacedZCraftOutputs = useMemo(
    () => extractSurfacedZCraftOutputs(aggregatedTools, finalText),
    [aggregatedTools, finalText],
  )
  const showSurfacedZCraftOutputs =
    surfacedZCraftOutputs.length > 0 && (isTurnComplete || hasFinalAnswer)
  const unmatchedApprovalsNode = renderUnmatchedApprovals()
  const hasVisibleLiveWorkSpacing =
    (mode === 'calm_status' && !externalCalmHeader) ||
    (mode === 'interleaved' && !externalInterleavedHeader) ||
    (mode === 'vertical_stream' && !externalVerticalHeader)

  return (
    <div
      data-slot={flowSlotName}
      data-turn-complete={isTurnComplete ? 'true' : undefined}
      className="flex w-full min-w-0 flex-col"
    >
      {isTurnComplete ? (
        hasWorkSteps ? (
          <div
            data-slot="work-completed-region"
            className={cn('min-w-0', (hasFinalAnswer || unmatchedApprovalsNode) && 'mb-3')}
          >
            <CompletedWorkedForDrawer
              mode={mode}
              phases={phases}
              allEntries={timeline}
              totalDurationMs={effectiveDurationMs}
              chatSlot={chatSlot}
              renderMarkdown={renderMarkdown}
              findApprovalForTool={findApprovalForTool}
              onResolveApproval={onResolveApproval}
              onRetryTool={onRetryTool}
              dockedApprovals={dockedApprovals}
            />
          </div>
        ) : null
      ) : (
        <div
          data-slot="work-live-region"
          className={cn(
            'flex min-w-0 flex-col',
            hasVisibleLiveWorkSpacing && (hasFinalAnswer || unmatchedApprovalsNode) && 'mb-3',
          )}
        >
          {LIVE_WORK_RENDERERS[mode]()}
        </div>
      )}

      {unmatchedApprovalsNode ? (
        <div className={cn('min-w-0', hasFinalAnswer && 'mb-3')}>{unmatchedApprovalsNode}</div>
      ) : null}

      {activeMediaTools.length > 0 ? (
        <div
          data-slot="zenko-live-media-generation"
          className="mb-3 flex min-w-0 flex-col gap-3"
        >
          {activeMediaTools.map((item) => (
            <MediaToolRenderCard
              key={item.key}
              tool={item.tool}
              args={item.args}
              descriptor={item.descriptor}
              chatSlot={chatSlot}
            />
          ))}
        </div>
      ) : null}

      {liveModelMediaKind ? (
        <div data-slot="zenko-live-model-media-generation" className="mb-3 min-w-0">
          <LiveModelMediaGenerationCard
            mediaKind={liveModelMediaKind}
            modelName={activeModel}
            chatSlot={chatSlot}
          />
        </div>
      ) : null}

      {hasFinalAnswer ? (
        <div key="zenko-final-answer" className="min-w-0">
          {renderMarkdown(finalText, !isTurnComplete && isLive && isRunning)}
        </div>
      ) : latestVerticalInterimNote ? (
        <div
          key={latestVerticalInterimNote.id}
          data-slot="vertical-live-interim-note"
          data-note-id={latestVerticalInterimNote.id}
          className="min-w-0 transition-opacity duration-200"
        >
          {renderMarkdown(
            latestVerticalInterimNote.text,
            Boolean(latestVerticalInterimNote.active && isLive && isRunning),
          )}
        </div>
      ) : null}

      {showSurfacedZCraftOutputs ? (
        <div
          data-slot="zenko-output-files"
          className={cn('flex min-w-0 flex-col gap-2.5', (hasFinalAnswer || latestVerticalInterimNote) && 'mt-3')}
        >
          {surfacedZCraftOutputs.map((item) => {
            const parsedOut = parseJsonObjectSafe(item.tool.content)
            const outExt = extFromPath(
              (typeof parsedOut.output === 'string' && parsedOut.output) ||
                (typeof parsedOut.vault_path === 'string' && parsedOut.vault_path) ||
                item.key,
            )
            const rawMediaDesc =
              classifyMediaGenerationTool(item.tool.name, item.args, parsedOut, item.tool.content) ??
              (() => {
                const inferredKind = mediaKindFromExt(outExt)
                if (!inferredKind) return null
                return {
                  kind: inferredKind,
                  action: String(item.args.action || 'zstudio'),
                  resolution: inferredKind === 'video' ? '1280 × 720' : '1200 × 750',
                  aspectRatio: inferredKind === 'video' ? '16 / 9' : '16 / 10',
                  outputPath: item.key,
                }
              })()
            const mediaDesc =
              rawMediaDesc && resolveMediaGenEnabled(chatSlot, rawMediaDesc.kind)
                ? rawMediaDesc
                : null

            if (mediaDesc) {
              return (
                <MediaToolRenderCard
                  key={item.key}
                  tool={item.tool}
                  args={item.args}
                  descriptor={mediaDesc}
                  chatSlot={chatSlot}
                />
              )
            }
            return (
              <ZCraftArtifactCard
                key={item.key}
                tool={item.tool}
                args={item.args}
                surface="output"
              />
            )
          })}
        </div>
      ) : null}
    </div>
  )
})
