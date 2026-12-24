/**
 * Declarative ChatCN Specialized Tool & Chrome Bridge for Zenko.
 *
 * Dispatches Zenko tool calls cleanly via a data table (zero if/else ladders) to
 * official ChatCN specialized tool renderers (`ToolFileRead`, `ToolFileEdit`,
 * `ToolFileWrite`, `ToolSearchCode`, `ToolBash`, `ToolWebFetch`, `ToolCodeExec`,
 * `ToolMcp`, `CommitCard`, `Subagent`, `ToolFallback`), and centralizes Chat Page
 * border/corner/surface attribute computation so ChatStream, PromptComposer, and
 * AppearanceStudio share one single source of truth.
 */
import { memo, type ReactNode } from 'react'
import type {
  ApprovalRecord,
  BrainstormSpec,
  ClarificationDecisionNote,
  ComponentSlots,
  ExecutionPlan,
} from '@/lib/types'
import {
  ClarificationTraceView,
  PlanApprovedTraceView,
  resolveClarificationTraceStyle,
  TurnPlanView,
  type ChangedFileEntry,
} from '@/components/chat/TurnArtifactRenderers'
import {
  BrainstormSpecCard,
  ChangedFilesManifestBody,
} from '@/components/chat/ZenkoActivityBadges'
import { ZCraftArtifactCard } from '@/components/chat/ZCraftArtifactCard'
import { MediaToolRenderCard } from '@/components/chat/MediaGenerationSurface'
import {
  classifyMediaGenerationTool,
  resolveMediaGenEnabled,
} from '@/lib/media-generation'
import { resolveComponentChrome } from '@/lib/chrome'
import { HANDOFF_VARIANT_CLASS } from '@/lib/variant-styles'
import { cn } from '@/lib/utils'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import type { ToolDisplayState } from '@/lib/chatcn-types'
import { ToolCall, type ToolCallProps } from '@/components/ui/chatcn/tool-call'
import { ToolWebFetch } from '@/components/ui/chatcn/tool-web-fetch'
import { ToolWebSearch, webSearchResultsFrom } from '@/components/ui/chatcn/tool-web-search'
import { ToolBrowser, type BrowserActionKind, type BrowserStep } from '@/components/ui/chatcn/tool-browser'
import { ToolMemory, type MemoryAction } from '@/components/ui/chatcn/tool-memory'
import { ToolFileRead } from '@/components/ui/chatcn/tool-file-read'
import { ToolFileEdit } from '@/components/ui/chatcn/tool-file-edit'
import { ToolFileWrite } from '@/components/ui/chatcn/tool-file-write'
import { ToolSearchCode, codeMatchesFrom } from '@/components/ui/chatcn/tool-search-code'
import { ToolBash } from '@/components/ui/chatcn/tool-bash'
import { ToolCodeExec } from '@/components/ui/chatcn/tool-code-exec'
import { ToolMcp, isMcpToolName, parseMcpToolName } from '@/components/ui/chatcn/tool-mcp'
import { ToolFallback, type ToolBaseProps } from '@/components/ui/chatcn/tool-fallback'
import { CommitCard } from '@/components/ui/chatcn/commit-card'
import { Subagent } from '@/components/ui/chatcn/subagent'
import { AgentCard, type AgentStatus } from '@/components/ui/chatcn/agent-card'
import { FileCard } from '@/components/ui/chatcn/file-card'
import { DiffViewer } from '@/components/ui/chatcn/diff-viewer'
import { TestResults, type TestCase } from '@/components/ui/chatcn/test-results'
import { StackTrace } from '@/components/ui/chatcn/stack-trace'
import { RetrievedChunks, type RetrievedChunk } from '@/components/ui/chatcn/retrieved-chunks'
import { BackgroundRun } from '@/components/ui/chatcn/background-run'
import { Handoff } from '@/components/ui/chatcn/handoff'
import {
  ToolResult as BeuiToolResult,
  ToolResultOutput as BeuiToolResultOutput,
} from '@/components/beui-kit/components/agents/tool-result'
import {
  FileDiff as BeuiFileDiff,
  type FileDiffLine,
} from '@/components/beui-kit/components/agents/file-diff'
import {
  FileTree as BeuiFileTree,
  FileTreeFile as BeuiFileTreeFile,
  FileTreeFolder as BeuiFileTreeFolder,
} from '@/components/beui-kit/components/motion/file-tree'
import {
  AiElementsAgent,
  AiElementsCommit,
  AiElementsQueue,
  AiElementsStackTrace,
  AiElementsTestResults,
  AiElementsTool,
} from '@/components/ai-elements'
import KokonutAIDiffReview, { unifiedDiffToKokonutFiles } from '@/components/kokonutui/ai-diff-review'
import { KokonutTerminal } from '@/components/kokonutui/ai-extended'
import { WebSearch as RareUiWebSearch } from '@/components/rareui/web-search'
import { TerminalBlock as AuiTerminalBlock } from '@/components/assistant-ui/elements/terminal-block'
import { CodeRunner as AuiCodeRunner } from '@/components/assistant-ui/elements/code-runner'
import { WebSearch as AuiWebSearch } from '@/components/assistant-ui/elements/web-search'
import { CodeDiff as AuiCodeDiff, type DiffLine as AuiDiffLine } from '@/components/assistant-ui/elements/code-diff'
import { ReviewableDiff as AuiReviewableDiff } from '@/components/assistant-ui/elements/reviewable-diff'
import { AuiRetrievalChunks } from '@/components/assistant-ui/elements/extended-elements'
import { BeuiProDiffReviewFiles } from '@/components/beui-pro'
import { UiStacksAttachment, UiStacksWebSearchProgress } from '@/components/uistacks'
import { CopyCommand } from '@/components/aimran/copy-command'
import type { Source } from '@/components/ui/chatcn/sources'
import {
  FileCodeIcon,
  FilePlus2Icon,
  FileTextIcon,
  GlobeIcon,
  PencilIcon,
  PlugIcon,
  SearchIcon,
  SquareTerminalIcon,
  ToolIcon,
} from '@/lib/chatcn-icons'

export interface ChatCnChromeDataAttrs {
  'data-chatcn-border'?: string
  'data-chatcn-corners'?: string
  'data-chatcn-surface'?: string
}

/**
 * Shared declarative chrome attribute builder bound strictly to Zenko CSS tokens.
 */
export function buildChatCnChromeAttrs(
  chatSlot?: ComponentSlots['chat_page'],
  overrides?: { border?: string; corners?: string; surface?: string },
): ChatCnChromeDataAttrs {
  const border =
    overrides?.border && overrides.border !== 'inherit'
      ? overrides.border
      : chatSlot?.chatcn_border_style
  const corners =
    overrides?.corners && overrides.corners !== 'inherit'
      ? overrides.corners
      : chatSlot?.chatcn_corner_style
  const surface =
    overrides?.surface && overrides.surface !== 'inherit'
      ? overrides.surface
      : chatSlot?.chatcn_surface_bg

  const attrs: ChatCnChromeDataAttrs = {}
  if (border && border !== 'default' && border !== 'inherit') attrs['data-chatcn-border'] = border
  if (corners && corners !== 'inherit') attrs['data-chatcn-corners'] = corners
  if (surface && surface !== 'default' && surface !== 'inherit') attrs['data-chatcn-surface'] = surface
  return attrs
}

function asObj(val: unknown): Record<string, unknown> {
  if (val && typeof val === 'object' && !Array.isArray(val)) return val as Record<string, unknown>
  if (typeof val === 'string') {
    const trimmed = val.trim()
    if (trimmed.startsWith('{')) {
      try {
        const parsed = JSON.parse(trimmed)
        if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
          return parsed as Record<string, unknown>
        }
      } catch {
        // Not valid JSON
      }
    }
  }
  return {}
}

function pickStr(obj: Record<string, unknown>, keys: readonly string[]): string | undefined {
  for (const k of keys) {
    const v = obj[k]
    if (typeof v === 'string' && v.trim().length > 0) return v.trim()
  }
  return undefined
}

function pickNum(obj: Record<string, unknown>, keys: readonly string[]): number | undefined {
  for (const k of keys) {
    const v = obj[k]
    if (typeof v === 'number' && Number.isFinite(v)) return v
  }
  return undefined
}

/**
 * Deterministic zero-regex scanner for extracting a JSON string property even from
 * truncated SSE `args_preview` snippets where `JSON.parse` fails.
 */
export function extractJsonStringField(
  src: string | undefined,
  keys: readonly string[],
): string | undefined {
  if (!src) return undefined
  for (const key of keys) {
    const token = `"${key}"`
    let idx = src.indexOf(token)
    while (idx !== -1) {
      let pos = idx + token.length
      while (pos < src.length && (src[pos] === ' ' || src[pos] === '\t' || src[pos] === '\n')) {
        pos++
      }
      if (src[pos] === ':') {
        pos++
        while (pos < src.length && (src[pos] === ' ' || src[pos] === '\t' || src[pos] === '\n')) {
          pos++
        }
        if (src[pos] === '"') {
          pos++
          let out = ''
          while (pos < src.length) {
            const ch = src[pos]
            if (ch === '\\' && pos + 1 < src.length) {
              out += src[pos + 1]
              pos += 2
              continue
            }
            if (ch === '"') break
            out += ch
            pos++
          }
          if (out.trim()) return out.trim()
        }
      }
      idx = src.indexOf(token, idx + token.length)
    }
  }
  return undefined
}

export function unwrapNormalizedTool(tool: NormalizedToolStep): NormalizedToolStep {
  const lower = (tool.name || '').trim().toLowerCase()
  if (lower !== 'invoke_tool') return tool
  const outer = asObj(tool.raw_args ?? tool.args_preview)
  const innerName =
    pickStr(outer, ['tool', 'tool_name', 'name']) ??
    extractJsonStringField(tool.args_preview, ['tool', 'tool_name', 'name'])
  if (!innerName) return tool
  const innerRaw = outer.args ?? outer.arguments ?? outer.input
  let innerPreview = ''
  if (typeof innerRaw === 'string') {
    innerPreview = innerRaw
  } else if (innerRaw && typeof innerRaw === 'object') {
    try {
      const s = JSON.stringify(innerRaw)
      innerPreview = s.length > 260 ? `${s.slice(0, 260)}…` : s
    } catch {
      innerPreview = ''
    }
  } else if (tool.args_preview) {
    const argsMarker = tool.args_preview.indexOf('"args"')
    if (argsMarker !== -1) {
      const braceIdx = tool.args_preview.indexOf('{', argsMarker)
      if (braceIdx !== -1) innerPreview = tool.args_preview.slice(braceIdx)
    }
  }
  return {
    ...tool,
    name: innerName,
    raw_args: innerRaw ?? tool.raw_args,
    args_preview: innerPreview || tool.args_preview,
  }
}

export function extractBatchToolSummary(args: Record<string, unknown>): string | undefined {
  const calls = Array.isArray(args.calls) ? args.calls : null
  if (!calls || calls.length === 0) return undefined
  const names: string[] = []
  for (const c of calls) {
    if (c && typeof c === 'object') {
      const n = pickStr(c as Record<string, unknown>, ['tool', 'name', 'tool_name'])
      if (n && !names.includes(n)) names.push(n)
    }
  }
  const preview = names.slice(0, 3).join(', ')
  return preview ? `${calls.length} calls · ${preview}` : `${calls.length} calls`
}

export function mapToolDisplayState(
  tool: NormalizedToolStep,
  approval?: ApprovalRecord,
): ToolDisplayState {
  if (approval) return 'approval-requested'
  const STATE_MAP: Record<NormalizedToolStep['status'], ToolDisplayState> = {
    running: 'input-available',
    error: 'output-error',
    ok: 'output-available',
  }
  return STATE_MAP[tool.status] ?? 'output-available'
}

const TOOL_TITLE_TABLE: Readonly<Record<string, string>> = {
  read_file: 'Read file',
  file_read: 'Read file',
  view_file: 'Read file',
  write_file: 'Write file',
  file_write: 'Write file',
  create_file: 'Write file',
  edit_file: 'Edit file',
  file_edit: 'Edit file',
  patch_file: 'Edit file',
  apply_patch: 'Edit file',
  search_files: 'Search code',
  search_code: 'Search code',
  grep: 'Search code',
  ripgrep: 'Search code',
  find_files: 'Search code',
  shell_exec: 'Run command',
  bash: 'Run command',
  run_command: 'Run command',
  pty_exec: 'Run command',
  web_fetch: 'Fetch page',
  fetch_url: 'Fetch page',
  zsearch: 'Search web',
  web_search: 'Search web',
  zbrowser: 'Browse web',
  zcrawl: 'Crawl web',
  code_exec: 'Run code',
  python_exec: 'Run code',
  git_tool: 'Git',
  git: 'Git',
  subagent: 'Subagent',
  spawn_subagent: 'Subagent',
  invoke_subagent: 'Subagent',
  knowledge_graph: 'Knowledge graph',
  research_vault: 'Research vault',
  skill_manage: 'Skill manager',
  ask_user: 'Asked user',
  zcraft: 'ZCraft document',
  execution_plan: 'Execution plan',
  brainstorm_spec: 'Design spec',
  plan_approved: 'Plan approved',
  changed_files: 'Changed files',
}

export function humanChatCnToolTitle(name: string): string {
  const lower = name.toLowerCase()
  const known = TOOL_TITLE_TABLE[lower]
  if (known) return known
  const cleaned = name.replace(/[_-]+/g, ' ').trim()
  return cleaned ? cleaned.charAt(0).toUpperCase() + cleaned.slice(1) : 'Tool'
}

const TOOL_ICON_TABLE: Readonly<Record<string, ReactNode>> = {
  read_file: <FileTextIcon className="size-3.5" />,
  file_read: <FileTextIcon className="size-3.5" />,
  view_file: <FileTextIcon className="size-3.5" />,
  write_file: <FilePlus2Icon className="size-3.5" />,
  file_write: <FilePlus2Icon className="size-3.5" />,
  edit_file: <PencilIcon className="size-3.5" />,
  file_edit: <PencilIcon className="size-3.5" />,
  patch_file: <PencilIcon className="size-3.5" />,
  search_files: <SearchIcon className="size-3.5" />,
  search_code: <SearchIcon className="size-3.5" />,
  grep: <SearchIcon className="size-3.5" />,
  find_files: <SearchIcon className="size-3.5" />,
  shell_exec: <SquareTerminalIcon className="size-3.5" />,
  bash: <SquareTerminalIcon className="size-3.5" />,
  run_command: <SquareTerminalIcon className="size-3.5" />,
  pty_exec: <SquareTerminalIcon className="size-3.5" />,
  web_fetch: <GlobeIcon className="size-3.5" />,
  zsearch: <SearchIcon className="size-3.5" />,
  web_search: <SearchIcon className="size-3.5" />,
  zbrowser: <GlobeIcon className="size-3.5" />,
  code_exec: <FileCodeIcon className="size-3.5" />,
  python_exec: <FileCodeIcon className="size-3.5" />,
  zcraft: <FileTextIcon className="size-3.5" />,
}

export function extractChatCnToolDetail(tool: NormalizedToolStep): string | undefined {
  const args = asObj(tool.raw_args ?? tool.args_preview)
  const picked = pickStr(args, [
    'path',
    'file_path',
    'file',
    'command',
    'cmd',
    'query',
    'q',
    'pattern',
    'url',
    'action',
    'task',
    'role',
    'message',
  ])
  if (picked) return picked.length > 96 ? `${picked.slice(0, 95)}…` : picked
  if (tool.args_preview && !tool.args_preview.trim().startsWith('{')) {
    const line = tool.args_preview.trim().split('\n')[0] || ''
    return line.length > 96 ? `${line.slice(0, 95)}…` : line
  }
  return undefined
}

/**
 * Deterministic line-scanner parsing Rust `cargo test` / JS `vitest`/`jest` / Python `pytest`
 * output lines into `TestCase[]` (zero regex backtracking).
 */
function parseTestCasesFromOutput(command: string | undefined, content: string | undefined): TestCase[] {
  if (!content) return []
  const cmdLower = (command || '').toLowerCase()
  const looksLikeTestCmd =
    cmdLower.includes('test') || cmdLower.includes('vitest') || cmdLower.includes('pytest') || cmdLower.includes('jest')
  if (!looksLikeTestCmd && !content.includes('test result:')) return []

  const cases: TestCase[] = []
  let idx = 0
  for (const rawLine of content.split('\n')) {
    const line = rawLine.trim()
    if (!line) continue
    // Rust `cargo test`: `test module::case_name ... ok` / `FAILED` / `ignored`
    if (line.startsWith('test ') && line.includes(' ... ')) {
      const splitIdx = line.lastIndexOf(' ... ')
      const fullName = line.slice(5, splitIdx).trim()
      const statusRaw = line.slice(splitIdx + 5).trim().toLowerCase()
      if (fullName && (statusRaw === 'ok' || statusRaw === 'failed' || statusRaw === 'ignored')) {
        const parts = fullName.split('::')
        const name = parts.pop() || fullName
        const file = parts.length > 0 ? `${parts.join('/')}.rs` : 'tests'
        cases.push({
          id: `t-${idx++}`,
          name,
          file,
          status: statusRaw === 'ok' ? 'passed' : statusRaw === 'failed' ? 'failed' : 'skipped',
        })
      }
      continue
    }
    // Vitest / Jest: `✓ test name` / `× test name` / `✗ test name`
    if (line.startsWith('✓ ') || line.startsWith('✔ ') || line.startsWith('× ') || line.startsWith('✗ ')) {
      const passed = line.startsWith('✓ ') || line.startsWith('✔ ')
      const name = line.slice(2).trim()
      if (name.length > 0 && name.length < 180) {
        cases.push({
          id: `t-${idx++}`,
          name,
          file: 'suite',
          status: passed ? 'passed' : 'failed',
        })
      }
    }
    if (cases.length >= 60) break
  }
  return cases
}

/** Deterministic check for stack traces in failed command/code outputs. */
function looksLikeStackTrace(content: string | undefined): boolean {
  if (!content || content.length < 24) return false
  return (
    (content.includes('\n    at ') || content.includes('\n  at ')) ||
    content.includes('panicked at ') ||
    content.includes('Traceback (most recent call last):')
  )
}

/** Deterministic extraction of retrieved knowledge/recall chunks from JSON or line output. */
function parseRetrievedChunks(content: string | undefined): RetrievedChunk[] {
  if (!content) return []
  const obj = asObj(content)
  const rawList = Array.isArray(obj.chunks)
    ? obj.chunks
    : Array.isArray(obj.results)
      ? obj.results
      : Array.isArray(obj.items)
        ? obj.items
        : Array.isArray(obj.hits)
          ? obj.hits
          : Array.isArray(obj.pages)
            ? obj.pages
            : null
  const out: RetrievedChunk[] = []
  if (rawList) {
    rawList.slice(0, 12).forEach((entry, i) => {
      if (!entry || typeof entry !== 'object') return
      const rec = entry as Record<string, unknown>
      const text = pickStr(rec, ['text', 'snippet', 'excerpt', 'content', 'summary', 'body'])
      const source = pickStr(rec, ['source', 'path', 'uri', 'title', 'url', 'slug', 'id'])
      if (!text && !source) return
      const rawScore = pickNum(rec, ['score', 'relevance', 'similarity', 'rank_score'])
      out.push({
        id: pickStr(rec, ['id']) || `chunk-${i}`,
        text: (text || source || '').slice(0, 420),
        source: source || `Match #${i + 1}`,
        href: pickStr(rec, ['url', 'href']),
        location: pickStr(rec, ['location', 'section', 'heading', 'scope']),
        score: rawScore !== undefined ? Math.max(0, Math.min(1, rawScore > 1 ? rawScore / 100 : rawScore)) : Math.max(0.45, 0.95 - i * 0.08),
        rank: i + 1,
      })
    })
  }
  return out
}

/** Deterministic stack trace header + frames parser for AI Elements Stack Trace. */
function parseStackTraceSummary(trace: string, fallbackName: string): {
  errorType: string
  message: string
  frames: Array<{ fn: string; file: string; internal?: boolean }>
} {
  const lines = trace
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
  const firstLine = lines[0] || fallbackName
  const colonIdx = firstLine.indexOf(':')
  const errorType =
    colonIdx > 0 && colonIdx < 36 ? firstLine.slice(0, colonIdx).trim() : fallbackName
  const message =
    colonIdx > 0 && colonIdx < 36 ? firstLine.slice(colonIdx + 1).trim() || firstLine : firstLine
  const frames: Array<{ fn: string; file: string; internal?: boolean }> = []
  for (const line of lines.slice(1)) {
    if (frames.length >= 16) break
    if (line.startsWith('at ')) {
      const rest = line.slice(3).trim()
      const openP = rest.indexOf('(')
      const closeP = rest.lastIndexOf(')')
      const fn = openP > 0 ? rest.slice(0, openP).trim() : 'anonymous'
      const file = openP > 0 && closeP > openP ? rest.slice(openP + 1, closeP).trim() : rest
      const internal =
        file.includes('node:internal') || file.includes('node_modules') || file.startsWith('internal/')
      frames.push({ fn, file, internal })
    } else if (line.includes('.rs:') || line.includes('.ts:') || line.includes('.py:')) {
      frames.push({ fn: 'frame', file: line })
    }
  }
  return { errorType, message, frames }
}

const DELIVERABLE_EXTENSIONS = new Set([
  'pdf',
  'png',
  'jpg',
  'jpeg',
  'webp',
  'gif',
  'svg',
  'csv',
  'tsv',
  'xlsx',
  'xls',
  'zip',
  'tar',
  'gz',
  'docx',
  'pptx',
  'mp3',
  'mp4',
  'wav',
  'html',
])

function pathExtension(filePath: string | undefined): string {
  if (!filePath) return ''
  const slash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'))
  const base = slash >= 0 ? filePath.slice(slash + 1) : filePath
  const dot = base.lastIndexOf('.')
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : ''
}

function fileBasename(filePath: string): string {
  const slash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'))
  return slash >= 0 ? filePath.slice(slash + 1) || filePath : filePath
}

function isDeliverableArtifactPath(filePath: string | undefined): boolean {
  return DELIVERABLE_EXTENSIONS.has(pathExtension(filePath))
}

interface ParsedAgentCardItem {
  id: string
  name: string
  description?: string
  model?: string
  tools?: string[]
  status: AgentStatus
}

const AGENT_STATUS_TABLE: Readonly<Record<string, AgentStatus>> = {
  running: 'running',
  active: 'running',
  working: 'running',
  in_progress: 'running',
  waiting: 'waiting',
  pending: 'waiting',
  done: 'done',
  completed: 'done',
  ok: 'done',
  finished: 'done',
  failed: 'failed',
  error: 'failed',
  killed: 'offline',
  stopped: 'offline',
  offline: 'offline',
  idle: 'idle',
}

/** Deterministic extraction of one or more agent profiles from multi-agent orchestration tools. */
function parseAgentCardItems(
  tool: NormalizedToolStep,
  args: Record<string, unknown>,
): ParsedAgentCardItem[] {
  const outObj = asObj(tool.content)
  const rawList = Array.isArray(outObj.agents)
    ? outObj.agents
    : Array.isArray(outObj.workers)
      ? outObj.workers
      : Array.isArray(outObj.subagents)
        ? outObj.subagents
        : Array.isArray(outObj.items)
          ? outObj.items
          : null

  const fallbackStatus: AgentStatus =
    tool.status === 'running' ? 'running' : tool.status === 'error' ? 'failed' : 'done'

  if (rawList && rawList.length > 0) {
    const items: ParsedAgentCardItem[] = []
    rawList.slice(0, 8).forEach((entry, idx) => {
      if (!entry || typeof entry !== 'object') return
      const rec = entry as Record<string, unknown>
      const name =
        pickStr(rec, ['role', 'name', 'agent', 'type', 'id', 'conversation_id']) || `Agent #${idx + 1}`
      const rawStatus = (pickStr(rec, ['status', 'state']) || '').toLowerCase()
      const rawTools = Array.isArray(rec.tools)
        ? rec.tools.filter((t): t is string => typeof t === 'string' && t.trim().length > 0)
        : undefined
      items.push({
        id: pickStr(rec, ['id', 'conversation_id']) || `${tool.id}-ag-${idx}`,
        name,
        description: pickStr(rec, ['task', 'description', 'summary', 'goal', 'prompt'])?.slice(0, 160),
        model: pickStr(rec, ['model', 'model_id']),
        tools: rawTools,
        status: AGENT_STATUS_TABLE[rawStatus] ?? fallbackStatus,
      })
    })
    if (items.length > 0) return items
  }

  const singleName =
    pickStr(args, ['role', 'name', 'agent', 'agent_id', 'worker', 'target']) ??
    pickStr(outObj, ['role', 'name', 'agent_id']) ??
    humanChatCnToolTitle(tool.name)
  const rawStatus = (pickStr(outObj, ['status', 'state']) || pickStr(args, ['action']) || '').toLowerCase()
  const rawTools = Array.isArray(args.tools)
    ? args.tools.filter((t): t is string => typeof t === 'string' && t.trim().length > 0)
    : undefined
  return [
    {
      id: tool.id,
      name: singleName,
      description:
        pickStr(args, ['task', 'prompt', 'goal', 'action']) ??
        (tool.status !== 'running' ? tool.content?.slice(0, 160) : undefined),
      model: pickStr(args, ['model']) ?? pickStr(outObj, ['model']),
      tools: rawTools,
      status:
        tool.name.toLowerCase() === 'agent_kill' && tool.status === 'ok'
          ? 'offline'
          : (AGENT_STATUS_TABLE[rawStatus] ?? fallbackStatus),
    },
  ]
}

const CHROME_KEY_FALLBACK: Readonly<Record<string, string>> = {
  chatcn_tool_file_write: 'chatcn_tool_file_read',
  chatcn_tool_web_fetch: 'chatcn_tool_web_search',
  chatcn_tool_memory: 'chatcn_tool_fallback',
  chatcn_tool_mcp: 'chatcn_tool_fallback',
}

function chromeFor(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: string,
  fallback?: string,
): string | undefined {
  if (!chatSlot) return fallback
  const specific = resolveComponentChrome(chatSlot, key)
  if (specific) return specific
  const mergedKey = CHROME_KEY_FALLBACK[key]
  if (mergedKey) {
    const merged = resolveComponentChrome(chatSlot, mergedKey)
    if (merged) return merged
  }
  return fallback
}

type SpecializedKind =
  | 'file_read'
  | 'file_edit'
  | 'file_write'
  | 'file_card'
  | 'search_code'
  | 'bash'
  | 'web_fetch'
  | 'web_search'
  | 'browser'
  | 'memory'
  | 'code_exec'
  | 'commit'
  | 'subagent'
  | 'agent_card'
  | 'retrieved_chunks'
  | 'background_run'
  | 'handoff'
  | 'clarification_qa'
  | 'execution_plan'
  | 'brainstorm_spec'
  | 'plan_approved'
  | 'changed_files'
  | 'zcraft_artifact'

const SPECIALIZED_KIND_MAP: Readonly<Record<string, SpecializedKind>> = {
  read_file: 'file_read',
  file_read: 'file_read',
  view_file: 'file_read',
  edit_file: 'file_edit',
  file_edit: 'file_edit',
  hash_edit: 'file_edit',
  patch_file: 'file_edit',
  apply_patch: 'file_edit',
  write_file: 'file_write',
  file_write: 'file_write',
  create_file: 'file_write',
  desktop_open: 'file_card',
  open_file: 'file_card',
  export_file: 'file_card',
  search_code: 'search_code',
  code_search: 'search_code',
  search_files: 'search_code',
  grep: 'search_code',
  ripgrep: 'search_code',
  find_files: 'search_code',
  shell_exec: 'bash',
  bash: 'bash',
  run_command: 'bash',
  pty_exec: 'bash',
  web_fetch: 'web_fetch',
  fetch_url: 'web_fetch',
  zsearch: 'web_search',
  web_search: 'web_search',
  zbrowser: 'browser',
  zcrawl: 'browser',
  browser_use: 'browser',
  browser_action: 'browser',
  memory_tool: 'memory',
  memory_manage: 'memory',
  save_memory: 'memory',
  update_memory: 'memory',
  forget_memory: 'memory',
  code_exec: 'code_exec',
  python_exec: 'code_exec',
  script_block: 'code_exec',
  git_commit: 'commit',
  subagent: 'subagent',
  spawn_agent: 'subagent',
  spawn_subagent: 'subagent',
  invoke_subagent: 'subagent',
  agent_list: 'agent_card',
  agent_wait: 'agent_card',
  agent_kill: 'agent_card',
  agent_worktree: 'agent_card',
  orchestrate_control: 'agent_card',
  zsearch_recall: 'retrieved_chunks',
  knowledge_catalog: 'retrieved_chunks',
  project_brain: 'retrieved_chunks',
  research_vault: 'retrieved_chunks',
  session_search: 'retrieved_chunks',
  job_list: 'background_run',
  job_read: 'background_run',
  job_wait: 'background_run',
  job_input: 'background_run',
  job_stop: 'background_run',
  goal_loop: 'background_run',
  agent_message: 'handoff',
  ask_user: 'clarification_qa',
  execution_plan: 'execution_plan',
  brainstorm_spec: 'brainstorm_spec',
  plan_approved: 'plan_approved',
  changed_files: 'changed_files',
  zcraft: 'zcraft_artifact',
  zstudio: 'zcraft_artifact',
  zdata: 'zcraft_artifact',
}

const BROWSER_ACTION_MAP: Readonly<Record<string, BrowserActionKind>> = {
  navigate: 'navigate',
  goto: 'navigate',
  open: 'navigate',
  back: 'back',
  click: 'click',
  hover: 'hover',
  type: 'type',
  fill: 'type',
  select: 'select',
  key: 'key',
  press: 'key',
  scroll: 'scroll',
  wait: 'wait',
  screenshot: 'screenshot',
}

const MEMORY_ACTION_MAP: Readonly<Record<string, MemoryAction>> = {
  save: 'save',
  add: 'save',
  store: 'save',
  create: 'save',
  remember: 'save',
  update: 'update',
  edit: 'update',
  patch: 'update',
  forget: 'forget',
  delete: 'forget',
  remove: 'forget',
}

interface ToolRenderCtx {
  tool: NormalizedToolStep
  args: Record<string, unknown>
  base: ToolBaseProps
  fallbackBase: Omit<ToolCallProps, 'children'>
  chatSlot?: ComponentSlots['chat_page']
  showCommitCards: boolean
  showSubagents: boolean
}

function renderDeliverableFileCard(
  filePath: string,
  tool: NormalizedToolStep,
  args: Record<string, unknown>,
  chatSlot: ComponentSlots['chat_page'] | undefined,
  fallbackClass?: string,
): ReactNode {
  const fcVar = chatSlot?.chatcn_file_card_variant || 'default'
  const fcChrome = chromeFor(chatSlot, 'chatcn_file_card', fallbackClass)
  const displayName = fileBasename(filePath)
  const contentText = pickStr(args, ['content', 'text']) ?? tool.content
  const sizeBytes =
    pickNum(args, ['size', 'bytes']) ?? (contentText ? contentText.length : undefined)
  const ext = pathExtension(filePath).toUpperCase() || 'FILE'

  if (fcVar === 'uistacks_attachment') {
    const kind =
      ext === 'PNG' || ext === 'JPG' || ext === 'JPEG' || ext === 'WEBP' || ext === 'SVG'
        ? 'image'
        : ext === 'JSON' || ext === 'TS' || ext === 'RS' || ext === 'PY'
          ? 'code'
          : 'document'
    return (
      <UiStacksAttachment
        item={{
          id: tool.id,
          name: displayName,
          kind,
          size: sizeBytes ? `${Math.max(1, Math.round(sizeBytes / 1024))} KB` : undefined,
          meta: filePath !== displayName ? filePath : ext,
        }}
        className={fcChrome}
      />
    )
  }

  if (fcVar === 'beui_file_tree') {
    const slash = filePath.lastIndexOf('/')
    const folder = slash > 0 ? filePath.slice(0, slash) : 'workspace'
    return (
      <BeuiFileTree
        defaultExpandedIds={[folder]}
        defaultValue={filePath}
        className={fcChrome}
      >
        <BeuiFileTreeFolder value={folder} name={folder}>
          <BeuiFileTreeFile value={filePath} name={displayName} />
        </BeuiFileTreeFolder>
      </BeuiFileTree>
    )
  }

  return (
    <FileCard
      name={displayName}
      size={sizeBytes}
      detail={filePath !== displayName ? filePath : tool.name === 'desktop_open' ? 'Opened artifact' : 'Generated file'}
      state={tool.status === 'running' ? 'generating' : tool.status === 'error' ? 'error' : 'ready'}
      errorText={tool.status === 'error' ? tool.content?.slice(0, 160) : undefined}
      variant={fcVar === 'compact' ? 'compact' : 'default'}
      renderPreview={
        contentText && tool.status === 'ok'
          ? () => (
              <pre className="max-h-96 overflow-auto whitespace-pre-wrap font-mono text-xs text-[var(--fg)]">
                {contentText.slice(0, 6000)}
              </pre>
            )
          : undefined
      }
      className={fcChrome}
    />
  )
}

const SPECIALIZED_RENDERERS: Record<SpecializedKind, (ctx: ToolRenderCtx) => ReactNode> = {
  file_read: ({ tool, args, base, chatSlot }) => (
    <ToolFileRead
      {...base}
      drawerStyle={chatSlot?.chatcn_tool_file_read_variant}
      className={chromeFor(chatSlot, 'chatcn_tool_file_read', base.className)}
      path={pickStr(args, ['path', 'file_path', 'file'])}
      content={tool.content}
      startLine={pickNum(args, ['start_line', 'startLine', 'offset'])}
      endLine={pickNum(args, ['end_line', 'endLine'])}
    />
  ),
  file_edit: ({ tool, args, base, chatSlot }) => (
    <ToolFileEdit
      {...base}
      className={chromeFor(chatSlot, 'file_diff', base.className)}
      path={pickStr(args, ['path', 'file_path', 'file'])}
      oldText={pickStr(args, ['old_text', 'old_string', 'target', 'oldText'])}
      newText={pickStr(args, ['new_text', 'new_string', 'replacement', 'newText'])}
      diff={tool.diff || undefined}
    />
  ),
  file_write: ({ tool, args, base, chatSlot }) => {
    const filePath = pickStr(args, ['path', 'file_path', 'file'])
    if (filePath && isDeliverableArtifactPath(filePath)) {
      return renderDeliverableFileCard(filePath, tool, args, chatSlot, base.className)
    }
    return (
      <ToolFileWrite
        {...base}
        drawerStyle={chatSlot?.chatcn_tool_file_read_variant}
        className={chromeFor(chatSlot, 'chatcn_tool_file_write', base.className)}
        path={filePath}
        content={pickStr(args, ['content', 'text']) ?? tool.content}
        overwrite={Boolean(args.overwrite)}
      />
    )
  },
  file_card: ({ tool, args, base, chatSlot }) => {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target', 'url']) ??
      extractChatCnToolDetail(tool) ??
      'artifact'
    return renderDeliverableFileCard(filePath, tool, args, chatSlot, base.className)
  },
  search_code: ({ tool, args, base, chatSlot }) => {
    const outObj = asObj(tool.content)
    const parsedMatches = codeMatchesFrom(
      Array.isArray(outObj.matches) ? outObj.matches : tool.content,
    )
    return (
      <ToolSearchCode
        {...base}
        drawerStyle={chatSlot?.chatcn_tool_search_code_variant}
        className={chromeFor(chatSlot, 'chatcn_tool_search_code', base.className)}
        query={pickStr(args, ['query', 'pattern', 'q', 'text'])}
        regex={Boolean(args.regex || args.is_regex)}
        matches={parsedMatches}
      />
    )
  },
  bash: ({ tool, args, base, chatSlot }) => {
    const command = pickStr(args, ['command', 'cmd']) ?? tool.args_preview
    if (tool.status !== 'running') {
      const testCases = parseTestCasesFromOutput(command, tool.content)
      if (testCases.length >= 2) {
        const trVar = chatSlot?.chatcn_test_results_variant || 'chatcn'
        const trChrome = chromeFor(chatSlot, 'chatcn_test_results', base.className)
        const passed = testCases.filter((c) => c.status === 'passed').length
        const failed = testCases.filter((c) => c.status === 'failed').length
        const skipped = testCases.filter((c) => c.status === 'skipped').length
        const title = command ? `Tests · ${command.slice(0, 48)}` : 'Test Results'
        if (trVar === 'ai_elements_tests') {
          return (
            <AiElementsTestResults
              title={title}
              passed={passed}
              failed={failed}
              skipped={skipped}
              durationMs={tool.duration_ms}
              cases={testCases.map((c) => ({
                id: c.id,
                name: c.name,
                status: c.status === 'passed' ? 'passed' : c.status === 'failed' ? 'failed' : 'skipped',
                durationMs: c.durationMs,
              }))}
              className={trChrome}
            />
          )
        }
        if (trVar === 'compact') {
          return (
            <div
              data-slot="test-results-compact"
              className={cn(
                'flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 px-3.5 py-2 text-xs',
                trChrome,
              )}
            >
              <span className="min-w-0 truncate font-mono font-medium text-[var(--fg)]">{title}</span>
              <span className="flex shrink-0 items-center gap-2 font-mono text-[11px] tabular-nums">
                <span className="text-[var(--success)]">{passed} passed</span>
                {failed > 0 ? <span className="text-[var(--destructive)]">{failed} failed</span> : null}
                {skipped > 0 ? <span className="text-[var(--muted)]">{skipped} skipped</span> : null}
              </span>
            </div>
          )
        }
        return (
          <TestResults
            tests={testCases}
            durationMs={tool.duration_ms}
            title={title}
            className={trChrome}
          />
        )
      }
      if (tool.status === 'error' && looksLikeStackTrace(tool.content)) {
        const stVar = chatSlot?.chatcn_stack_trace_variant || 'card'
        const stChrome = chromeFor(chatSlot, 'chatcn_stack_trace', base.className)
        const rawTrace = tool.content || ''
        if (stVar === 'ai_elements_stack') {
          const parsed = parseStackTraceSummary(rawTrace, command ? command.slice(0, 48) : 'Command failed')
          return (
            <AiElementsStackTrace
              errorType={parsed.errorType}
              message={parsed.message}
              frames={parsed.frames}
              className={stChrome}
            />
          )
        }
        return (
          <StackTrace
            trace={rawTrace}
            name={command ? command.slice(0, 48) : 'Command failed'}
            variant={stVar === 'compact' ? 'compact' : 'card'}
            className={stChrome}
          />
        )
      }
    }
    return (
      <ToolBash
        {...base}
        className={chromeFor(chatSlot, 'chatcn_tool_bash', base.className)}
        command={command}
        output={tool.status === 'error' ? undefined : tool.content}
        stderr={tool.status === 'error' ? tool.content : undefined}
        exitCode={tool.status === 'error' ? 1 : tool.status === 'ok' ? 0 : undefined}
        cwd={pickStr(args, ['cwd', 'workdir', 'dir'])}
      />
    )
  },
  web_fetch: ({ tool, args, base, chatSlot }) => {
    const outObj = asObj(tool.content)
    return (
      <ToolWebFetch
        {...base}
        className={chromeFor(chatSlot, 'chatcn_tool_web_fetch', base.className)}
        url={pickStr(args, ['url', 'href']) ?? pickStr(outObj, ['url'])}
        pageTitle={pickStr(outObj, ['title', 'pageTitle']) ?? pickStr(args, ['query', 'q'])}
        excerpt={pickStr(outObj, ['excerpt', 'summary', 'content']) ?? tool.content?.slice(0, 600)}
        status={pickNum(outObj, ['status', 'http_status']) ?? (tool.status === 'ok' ? 200 : undefined)}
      />
    )
  },
  web_search: ({ tool, args, base, chatSlot }) => {
    const outObj = asObj(tool.content)
    const parsed = webSearchResultsFrom(
      Array.isArray(outObj.results) ? outObj.results : outObj,
    )
    const fallbackSources =
      parsed.length > 0 ? parsed : extractSourcesFromTurn([tool], '')
    return (
      <ToolWebSearch
        {...base}
        className={chromeFor(chatSlot, 'chatcn_tool_web_search', base.className)}
        query={pickStr(args, ['query', 'q', 'topic', 'pattern'])}
        results={fallbackSources}
      />
    )
  },
  browser: ({ tool, args, base, chatSlot }) => {
    const outObj = asObj(tool.content)
    const rawAction = (pickStr(args, ['action', 'kind', 'command']) || 'navigate').toLowerCase()
    const kind: BrowserActionKind = BROWSER_ACTION_MAP[rawAction] ?? 'navigate'
    const url = pickStr(outObj, ['url']) ?? pickStr(args, ['url', 'href'])
    const step: BrowserStep = {
      kind,
      url,
      target: pickStr(args, ['target', 'selector', 'element', 'label']),
      text: pickStr(args, ['text', 'value', 'query']),
      status:
        tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'done',
    }
    return (
      <ToolBrowser
        {...base}
        drawerStyle={chatSlot?.chatcn_tool_browser_variant}
        className={chromeFor(chatSlot, 'chatcn_tool_browser', base.className)}
        url={url}
        pageTitle={pickStr(outObj, ['title', 'pageTitle'])}
        screenshot={pickStr(outObj, ['screenshot', 'screenshotUrl', 'image'])}
        steps={[step]}
      />
    )
  },
  memory: ({ tool, args, base, chatSlot }) => {
    const outObj = asObj(tool.content)
    const rawAction = (pickStr(args, ['action', 'op', 'mode']) || 'save').toLowerCase()
    const action: MemoryAction =
      tool.name.toLowerCase().includes('forget')
        ? 'forget'
        : tool.name.toLowerCase().includes('update')
          ? 'update'
          : (MEMORY_ACTION_MAP[rawAction] ?? 'save')
    return (
      <ToolMemory
        {...base}
        drawerStyle={chatSlot?.chatcn_tool_fallback_variant}
        className={chromeFor(chatSlot, 'chatcn_tool_memory', base.className)}
        action={action}
        memory={
          pickStr(args, ['memory', 'content', 'fact', 'value', 'note', 'text']) ??
          pickStr(outObj, ['memory', 'content', 'summary']) ??
          tool.content?.slice(0, 320)
        }
        previous={pickStr(args, ['previous', 'old_value', 'before'])}
      />
    )
  },
  code_exec: ({ tool, args, base, chatSlot }) => (
    <ToolCodeExec
      {...base}
      className={chromeFor(chatSlot, 'chatcn_tool_code_exec', base.className)}
      language={pickStr(args, ['language', 'lang']) ?? 'python'}
      code={pickStr(args, ['code', 'script', 'source'])}
      stdout={tool.status === 'error' ? undefined : tool.content}
      stderr={tool.status === 'error' ? tool.content : undefined}
    />
  ),
  commit: ({ tool, args, base, fallbackBase, chatSlot, showCommitCards }) => {
    if (!showCommitCards) {
      return <ToolFallback {...fallbackBase} input={tool.raw_args ?? tool.args_preview} output={tool.content} />
    }
    const outObj = asObj(tool.content)
    const cmVar = chatSlot?.chatcn_commit_variant || 'chatcn'
    const cmChrome = chromeFor(chatSlot, 'chatcn_commit_card', base.className)
    const message = pickStr(args, ['message', 'title']) ?? pickStr(outObj, ['message']) ?? 'Git commit'
    const sha = pickStr(outObj, ['sha', 'commit', 'hash'])
    if (cmVar === 'ai_elements_commit') {
      return (
        <AiElementsCommit
          sha={sha || 'HEAD'}
          message={message}
          author={pickStr(outObj, ['author']) || 'Zenko'}
          className={cmChrome}
        />
      )
    }
    return (
      <CommitCard
        state={tool.status === 'running' ? 'drafting' : tool.status === 'error' ? 'failed' : 'created'}
        message={message}
        sha={sha}
        branch={pickStr(args, ['branch']) ?? pickStr(outObj, ['branch'])}
        errorText={tool.status === 'error' ? tool.content : undefined}
        className={cmChrome}
      />
    )
  },
  subagent: ({ tool, args, base, fallbackBase, chatSlot, showSubagents }) => {
    if (!showSubagents) {
      return <ToolFallback {...fallbackBase} input={tool.raw_args ?? tool.args_preview} output={tool.content} />
    }
    return (
      <Subagent
        name={pickStr(args, ['role', 'name', 'agent']) ?? 'Subagent'}
        status={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'failed' : 'done'}
        task={pickStr(args, ['task', 'prompt', 'goal'])}
        summary={tool.status !== 'running' ? tool.content?.slice(0, 240) : undefined}
        durationMs={tool.duration_ms}
        className={chromeFor(chatSlot, 'chatcn_subagent', base.className)}
      />
    )
  },
  agent_card: ({ tool, args, base, fallbackBase, chatSlot, showSubagents }) => {
    if (!showSubagents) {
      return <ToolFallback {...fallbackBase} input={tool.raw_args ?? tool.args_preview} output={tool.content} />
    }
    const agVar = chatSlot?.chatcn_agent_card_variant || 'card'
    const agChrome = chromeFor(chatSlot, 'chatcn_agent_card', base.className)
    const items = parseAgentCardItems(tool, args)
    return (
      <div data-slot="agent-card-list" className="flex flex-col gap-1.5">
        {items.map((item) =>
          agVar === 'ai_elements_agent' ? (
            <AiElementsAgent
              key={item.id}
              name={item.name}
              model={item.model}
              instructions={item.description}
              tools={item.tools}
              className={agChrome}
            />
          ) : (
            <AgentCard
              key={item.id}
              name={item.name}
              description={item.description}
              model={item.model}
              tools={item.tools}
              status={item.status}
              variant={agVar === 'row' ? 'row' : 'card'}
              className={agChrome}
            />
          ),
        )}
      </div>
    )
  },
  retrieved_chunks: ({ tool, args, base, fallbackBase, chatSlot }) => {
    const query = pickStr(args, ['query', 'q', 'topic', 'pattern', 'slug', 'action'])
    const chunks = parseRetrievedChunks(tool.content)
    if (chunks.length > 0 || tool.status === 'running') {
      const rcVar = chatSlot?.chatcn_retrieved_chunks_variant || 'score'
      const rcChrome = chromeFor(chatSlot, 'chatcn_retrieved_chunks', base.className)
      if (rcVar === 'aui_retrieval_chunks' && chunks.length > 0) {
        return (
          <AuiRetrievalChunks
            title={humanChatCnToolTitle(tool.name)}
            className={rcChrome}
            chunks={chunks.map((c, idx) => ({
              id: c.id || `rc-${idx}`,
              source: c.source,
              section: c.location || (query ? `query: ${query}` : 'match'),
              score: c.score ?? 0.8,
              excerpt: c.text,
            }))}
          />
        )
      }
      return (
        <RetrievedChunks
          chunks={chunks}
          query={query}
          loading={tool.status === 'running'}
          title={humanChatCnToolTitle(tool.name)}
          sort={rcVar === 'rank' ? 'rank' : 'score'}
          lineClamp={rcVar === 'compact' ? 2 : 3}
          maxHeight={240}
          className={rcChrome}
        />
      )
    }
    return <ToolFallback {...fallbackBase} input={tool.raw_args ?? tool.args_preview} output={tool.content} />
  },
  background_run: ({ tool, args, base, chatSlot }) => {
    const brVar = chatSlot?.chatcn_background_run_variant || 'card'
    const brChrome = chromeFor(chatSlot, 'chatcn_background_run', base.className)
    const title = pickStr(args, ['goal', 'command', 'name', 'action']) ?? humanChatCnToolTitle(tool.name)
    const context = pickStr(args, ['job_id', 'id', 'cwd'])
    if (brVar === 'ai_elements_queue') {
      return (
        <AiElementsQueue
          title="Background Run"
          className={brChrome}
          items={[
            {
              id: tool.id,
              title,
              description: context || tool.content?.slice(0, 120) || undefined,
              completed: tool.status === 'ok',
            },
          ]}
        />
      )
    }
    if (brVar === 'row') {
      return (
        <div
          data-slot="background-run-row"
          className={cn(
            'flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 px-3 py-2 text-xs',
            brChrome,
          )}
        >
          <span className="min-w-0 truncate font-medium text-[var(--fg)]">{title}</span>
          <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--accent)]">
            {tool.status === 'running' ? 'running' : tool.status === 'error' ? 'failed' : 'done'}
          </span>
        </div>
      )
    }
    return (
      <BackgroundRun
        id={tool.id}
        title={title}
        status={
          tool.status === 'running'
            ? 'running'
            : tool.status === 'error'
              ? 'failed'
              : 'done'
        }
        context={context}
        step={tool.status === 'running' ? tool.args_preview?.slice(0, 120) : undefined}
        summary={tool.status === 'ok' ? tool.content?.slice(0, 160) : undefined}
        error={tool.status === 'error' ? tool.content?.slice(0, 200) : undefined}
        durationMs={tool.duration_ms}
        className={brChrome}
      />
    )
  },
  handoff: ({ tool, args, base, chatSlot }) => {
    const hoVar = chatSlot?.chatcn_handoff_variant || 'card_banner'
    const hoChrome = chromeFor(chatSlot, 'chatcn_handoff', base.className)
    return (
      <div data-handoff-variant={hoVar}>
        <Handoff
          from="Coordinator"
          to={pickStr(args, ['to', 'agent_id', 'recipient', 'role']) ?? 'Subagent'}
          reason={pickStr(args, ['message', 'reason', 'task'])?.slice(0, 140)}
          status={tool.status === 'running' ? 'pending' : 'done'}
          className={cn(HANDOFF_VARIANT_CLASS[hoVar], hoChrome)}
        />
      </div>
    )
  },
  clarification_qa: ({ tool, args, base, chatSlot }) => {
    const traceStyle = resolveClarificationTraceStyle(chatSlot?.chatcn_clarification_trace_style)
    const effectiveStyle = traceStyle === 'hidden' ? 'qa_compact' : traceStyle
    const decision =
      args.decision && typeof args.decision === 'object'
        ? (args.decision as ClarificationDecisionNote)
        : undefined
    const question =
      pickStr(args, ['question', 'title']) ??
      (tool.args_preview && !tool.args_preview.trim().startsWith('{')
        ? tool.args_preview
        : undefined)
    const qaChrome = chromeFor(chatSlot, 'chatcn_clarification_trace', base.className)
    return (
      <ClarificationTraceView
        decision={decision}
        question={question}
        content={tool.content}
        style={effectiveStyle}
        className={qaChrome}
      />
    )
  },
  execution_plan: ({ args, chatSlot }) => {
    const plan =
      args.plan && typeof args.plan === 'object'
        ? (args.plan as ExecutionPlan)
        : undefined
    if (!plan || !Array.isArray(plan.steps) || plan.steps.length === 0) {
      return null
    }
    return <TurnPlanView plan={plan} chatSlot={chatSlot} />
  },
  brainstorm_spec: ({ args }) => {
    const spec =
      args.spec && typeof args.spec === 'object'
        ? (args.spec as BrainstormSpec)
        : undefined
    if (!spec) return null
    return <BrainstormSpecCard spec={spec} className="mt-0" />
  },
  plan_approved: ({ tool, args, base, chatSlot }) => {
    const qaChrome = chromeFor(chatSlot, 'chatcn_clarification_trace', base.className)
    return (
      <PlanApprovedTraceView
        previousMode={pickStr(args, ['previous_mode'])}
        newMode={pickStr(args, ['new_mode'])}
        taskCount={pickNum(args, ['task_count'])}
        text={pickStr(args, ['text']) ?? tool.content}
        className={qaChrome}
      />
    )
  },
  changed_files: ({ args, chatSlot }) => {
    const files = Array.isArray(args.files) ? (args.files as ChangedFileEntry[]) : []
    if (files.length === 0) return null
    return <ChangedFilesManifestBody files={files} chatSlot={chatSlot} className="mt-0" />
  },
  zcraft_artifact: ({ tool, args, base, chatSlot }) => {
    const rawDesc = classifyMediaGenerationTool(tool.name, args, undefined, tool.content)
    const mediaDesc =
      rawDesc && resolveMediaGenEnabled(chatSlot, rawDesc.kind) ? rawDesc : null
    if (mediaDesc) {
      return (
        <MediaToolRenderCard
          tool={tool}
          args={args}
          descriptor={mediaDesc}
          chatSlot={chatSlot}
          sizeOverride="compact"
          className={base.className}
        />
      )
    }
    return <ZCraftArtifactCard tool={tool} args={args} className={base.className} />
  },
}

/**
 * Deterministic unified-diff parser converting patch text into BeUI `FileDiffLine[]`
 * (zero regex backtracking).
 */
export function parseUnifiedDiffToBeuiLines(patch: string): FileDiffLine[] {
  const out: FileDiffLine[] = []
  let oldLine = 1
  let newLine = 1
  for (const raw of patch.split('\n')) {
    if (raw.startsWith('--- ') || raw.startsWith('+++ ') || raw.startsWith('diff --git ')) {
      continue
    }
    if (raw.startsWith('@@')) {
      const minusIdx = raw.indexOf('-')
      const plusIdx = raw.indexOf('+', Math.max(0, minusIdx))
      if (minusIdx >= 0) {
        const parsedOld = Number.parseInt(raw.slice(minusIdx + 1), 10)
        if (!Number.isNaN(parsedOld)) oldLine = parsedOld
      }
      if (plusIdx >= 0) {
        const parsedNew = Number.parseInt(raw.slice(plusIdx + 1), 10)
        if (!Number.isNaN(parsedNew)) newLine = parsedNew
      }
      continue
    }
    if (raw.startsWith('+')) {
      out.push({ id: `d-${out.length}`, type: 'added', content: raw.slice(1), newLine: newLine++ })
    } else if (raw.startsWith('-')) {
      out.push({ id: `d-${out.length}`, type: 'removed', content: raw.slice(1), oldLine: oldLine++ })
    } else {
      const text = raw.startsWith(' ') ? raw.slice(1) : raw
      out.push({ id: `d-${out.length}`, type: 'context', content: text, oldLine: oldLine++, newLine: newLine++ })
    }
  }
  return out
}

/**
 * Unified official ChatCN + BeUI Tool Call view supporting all specialized tool renderers,
 * inline diffs, BeUI ToolResult, BeUI FileDiff, MCP servers, CommitCard, Subagent, and ToolFallback.
 */
export const ChatCnToolRenderer = memo(function ChatCnToolRenderer({
  tool: rawTool,
  chatSlot,
  variant = 'inline',
  drawerOnly = false,
  diffStyle,
  bashVariant,
  codeExecVariant,
  webSearchVariant,
  chromeClass,
  fileDiffChromeClass,
  specialized = true,
  showCommitCards = true,
  showSubagents = true,
  approval,
  onApprove,
  onDeny,
  onRetryTool,
}: {
  tool: NormalizedToolStep
  chatSlot?: ComponentSlots['chat_page']
  variant?:
    | 'inline'
    | 'inline_run_status'
    | 'inline_aui_merged'
    | 'inline_aui_run_status'
    | 'beui_aui_merged'
    | 'beui_aui_run_status'
    | 'card'
    | 'aui_tool_call'
    | 'aui_tool_timeline'
    | 'aui_run_activity'
    | 'easeui_tool_chip'
    | 'kokonut_tool_calls'
    | 'ai_elements_tool'
    | 'beui_activity'
    | 'beui_tool_result'
    | 'beautifului_tool_chips'
    | 'chatcn_trace'
    | 'chatcn_trace_group'
    | 'shadcn_trace'
    | 'reactbits_call_chip'
  drawerOnly?: boolean
  diffStyle?: string
  bashVariant?: string
  codeExecVariant?: string
  webSearchVariant?: string
  chromeClass?: string
  fileDiffChromeClass?: string
  specialized?: boolean
  showCommitCards?: boolean
  showSubagents?: boolean
  approval?: ApprovalRecord
  onApprove?: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
  onDeny?: (id: string) => void
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const tool = unwrapNormalizedTool(rawTool)
  const state = mapToolDisplayState(tool, approval)
  const args = asObj(tool.raw_args ?? tool.args_preview)
  const lower = tool.name.toLowerCase()
  const chatcnVariant: 'inline' | 'card' = variant === 'card' ? 'card' : 'inline'
  const bashDrawerChrome = chromeFor(chatSlot, 'chatcn_tool_bash', chromeClass)
  const codeExecDrawerChrome = chromeFor(chatSlot, 'chatcn_tool_code_exec', chromeClass)
  const webSearchDrawerChrome = chromeFor(chatSlot, 'chatcn_tool_web_search', chromeClass)
  const diffDrawerChrome = chromeFor(chatSlot, 'file_diff', fileDiffChromeClass || chromeClass)

  if (codeExecVariant === 'aui_code_runner' && SPECIALIZED_KIND_MAP[lower] === 'code_exec' && !approval) {
    const outLines = (tool.content || '').split('\n').filter(Boolean)
    return (
      <AuiCodeRunner
        language={pickStr(args, ['language', 'lang']) || 'python'}
        code={pickStr(args, ['code', 'script', 'source']) ?? tool.args_preview ?? ''}
        state={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'ok'}
        durationMs={tool.duration_ms}
        output={outLines}
        className={codeExecDrawerChrome}
      />
    )
  }

  if (bashVariant === 'aui_terminal_block' && SPECIALIZED_KIND_MAP[lower] === 'bash' && !approval) {
    const outLines = (tool.content || '').split('\n').filter(Boolean)
    return (
      <AuiTerminalBlock
        command={pickStr(args, ['command', 'cmd']) ?? tool.args_preview ?? tool.name}
        cwd={pickStr(args, ['cwd', 'workdir', 'dir']) || '~/workspace'}
        exitCode={tool.status === 'error' ? 1 : tool.status === 'ok' ? 0 : undefined}
        durationMs={tool.duration_ms}
        done={tool.status !== 'running'}
        visibleCount={Math.max(outLines.length, 1)}
        lines={outLines}
        className={bashDrawerChrome}
      />
    )
  }

  if (bashVariant === 'aui_code_runner' && SPECIALIZED_KIND_MAP[lower] === 'bash' && !approval) {
    const outLines = (tool.content || '').split('\n').filter(Boolean)
    return (
      <AuiCodeRunner
        language="bash"
        code={pickStr(args, ['command', 'cmd']) ?? tool.args_preview ?? tool.name}
        state={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'ok'}
        durationMs={tool.duration_ms}
        output={outLines}
        className={bashDrawerChrome}
      />
    )
  }

  if (bashVariant === 'aimran_copy_command' && SPECIALIZED_KIND_MAP[lower] === 'bash' && !approval) {
    return (
      <CopyCommand
        command={pickStr(args, ['command', 'cmd']) ?? tool.args_preview ?? tool.name}
        className={bashDrawerChrome}
      />
    )
  }

  if (bashVariant === 'kokonut_terminal' && SPECIALIZED_KIND_MAP[lower] === 'bash' && !approval) {
    return (
      <KokonutTerminal
        command={pickStr(args, ['command', 'cmd']) ?? tool.args_preview ?? tool.name}
        cwd={pickStr(args, ['cwd', 'workdir', 'dir']) || '~/workspace'}
        output={tool.content || ''}
        exitCode={tool.status === 'error' ? 1 : 0}
        durationLabel={tool.duration_ms ? `${Math.round(tool.duration_ms)}ms` : undefined}
        className={bashDrawerChrome}
      />
    )
  }

  if (
    webSearchVariant === 'aui_web_search' &&
    SPECIALIZED_KIND_MAP[lower] === 'web_search' &&
    !approval
  ) {
    const outObj = asObj(tool.content)
    const parsed = webSearchResultsFrom(Array.isArray(outObj.results) ? outObj.results : outObj)
    const fallbackSources = parsed.length > 0 ? parsed : extractSourcesFromTurn([tool], '')
    return (
      <AuiWebSearch
        query={pickStr(args, ['query', 'q', 'topic', 'pattern']) || 'Web search'}
        searching={tool.status === 'running'}
        visibleResults={fallbackSources.length}
        cycle={0}
        results={fallbackSources.map((s) => ({
          title: s.title || s.domain || s.url,
          domain: s.domain || s.url,
          url: s.url,
        }))}
        className={webSearchDrawerChrome}
      />
    )
  }

  if (
    webSearchVariant === 'uistacks_web_search' &&
    SPECIALIZED_KIND_MAP[lower] === 'web_search' &&
    !approval
  ) {
    const outObj = asObj(tool.content)
    const parsed = webSearchResultsFrom(Array.isArray(outObj.results) ? outObj.results : outObj)
    const fallbackSources = parsed.length > 0 ? parsed : extractSourcesFromTurn([tool], '')
    return (
      <UiStacksWebSearchProgress
        query={pickStr(args, ['query', 'q', 'topic', 'pattern']) || 'Web search'}
        isSearching={tool.status === 'running'}
        results={fallbackSources.map((s) => ({
          title: s.title || s.domain || s.url,
          domain: s.domain || s.url,
          url: s.url,
        }))}
        className={webSearchDrawerChrome}
      />
    )
  }

  if (
    webSearchVariant === 'rareui_web_search' &&
    SPECIALIZED_KIND_MAP[lower] === 'web_search' &&
    !approval
  ) {
    const outObj = asObj(tool.content)
    const parsed = webSearchResultsFrom(Array.isArray(outObj.results) ? outObj.results : outObj)
    const fallbackSources = parsed.length > 0 ? parsed : extractSourcesFromTurn([tool], '')
    return (
      <RareUiWebSearch
        query={pickStr(args, ['query', 'q', 'topic', 'pattern'])}
        status={tool.status === 'running' ? 'searching' : 'done'}
        sources={fallbackSources.map((s, idx) => ({
          id: s.id || `rws-${idx}`,
          title: s.title || s.domain || s.url,
          url: s.url,
          snippet: s.snippet,
        }))}
        className={webSearchDrawerChrome}
      />
    )
  }

  if (diffStyle === 'aui_code_diff' && tool.diff) {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target']) ||
      extractChatCnToolDetail(tool) ||
      tool.name
    const parsed = parseUnifiedDiffToBeuiLines(tool.diff)
    const auiLines: AuiDiffLine[] = parsed.map((l) => ({
      kind: l.type ?? 'context',
      text: l.content,
    }))
    const additions = parsed.filter((l) => l.type === 'added').length
    const deletions = parsed.filter((l) => l.type === 'removed').length
    return (
      <AuiCodeDiff
        filename={filePath}
        additions={additions}
        deletions={deletions}
        cycle={0}
        lines={auiLines}
        className={diffDrawerChrome}
      />
    )
  }

  if (diffStyle === 'aui_reviewable_diff' && tool.diff) {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target']) ||
      extractChatCnToolDetail(tool) ||
      tool.name
    const parsed = parseUnifiedDiffToBeuiLines(tool.diff)
    const auiLines: AuiDiffLine[] = parsed.map((l) => ({
      kind: l.type ?? 'context',
      text: l.content,
    }))
    return (
      <AuiReviewableDiff
        filename={filePath}
        hunks={[{ id: 'h1', range: '@@ diff @@', decision: 'pending', lines: auiLines }]}
        className={diffDrawerChrome}
      />
    )
  }

  if (diffStyle === 'beui_pro_diff' && tool.diff) {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target']) ||
      extractChatCnToolDetail(tool) ||
      tool.name
    return (
      <BeuiProDiffReviewFiles
        diff={tool.diff}
        fallbackName={filePath}
        className={diffDrawerChrome}
      />
    )
  }

  if (diffStyle === 'kokonut_diff' && tool.diff) {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target']) ||
      extractChatCnToolDetail(tool) ||
      tool.name
    return (
      <KokonutAIDiffReview
        files={unifiedDiffToKokonutFiles(tool.diff, filePath)}
        className={diffDrawerChrome}
      />
    )
  }

  if (diffStyle === 'beui_file_diff' && tool.diff) {
    const filePath =
      pickStr(args, ['path', 'file_path', 'file', 'target']) ||
      extractChatCnToolDetail(tool) ||
      tool.name
    const lines = parseUnifiedDiffToBeuiLines(tool.diff)
    if (lines.length > 0) {
      return (
        <BeuiFileDiff
          file={filePath}
          lines={lines}
          status={tool.status === 'running' ? 'streaming' : 'complete'}
          className={diffDrawerChrome}
        />
      )
    }
  }

  if (variant === 'ai_elements_tool' && !approval) {
    const detail = extractChatCnToolDetail(tool)
    return (
      <AiElementsTool
        name={detail ? `${humanChatCnToolTitle(tool.name)} · ${detail}` : humanChatCnToolTitle(tool.name)}
        state={
          tool.status === 'running'
            ? 'running'
            : tool.status === 'error'
              ? 'error'
              : 'completed'
        }
        input={Object.keys(args).length > 0 ? args : tool.args_preview || undefined}
        output={tool.status === 'error' ? undefined : tool.diff || tool.content}
        errorText={tool.status === 'error' ? tool.content || 'Tool execution failed' : undefined}
        className={chromeClass}
      />
    )
  }

  if (variant === 'beui_tool_result' && !approval) {
    const detail = extractChatCnToolDetail(tool)
    const status: 'running' | 'success' | 'error' =
      tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'success'
    const body =
      tool.diff || tool.content || (tool.args_preview ? `Args: ${tool.args_preview}` : 'Completed')
    const kind: 'terminal' | 'request' | 'custom' =
      lower.includes('shell') || lower.includes('bash') || lower.includes('command')
        ? 'terminal'
        : lower.includes('web') || lower.includes('fetch') || lower.includes('search')
          ? 'request'
          : 'custom'
    return (
      <BeuiToolResult
        tool={tool.name}
        title={detail ? `${humanChatCnToolTitle(tool.name)} · ${detail}` : humanChatCnToolTitle(tool.name)}
        kind={kind}
        status={status}
        meta={tool.duration_ms != null ? `${Math.max(0.1, Number((tool.duration_ms / 1000).toFixed(1)))}s` : undefined}
        className={chromeClass}
      >
        <BeuiToolResultOutput language={tool.diff ? 'diff' : 'bash'}>
          {body.slice(0, 4000)}
        </BeuiToolResultOutput>
      </BeuiToolResult>
    )
  }

  const specializedBase: ToolBaseProps = {
    name: tool.name,
    state,
    variant: chatcnVariant,
    drawerOnly,
    className: chromeClass,
    durationMs: tool.duration_ms,
    errorText: tool.status === 'error' ? tool.content || 'Tool execution failed' : undefined,
    approval: approval ? { id: approval.id, reason: `Permission required for ${tool.name}.` } : undefined,
    onApprove:
      onApprove && approval
        ? (id, scope) => onApprove(id, scope === 'always' ? 'always_allow' : 'approve')
        : undefined,
    onDeny: onDeny && approval ? (id) => onDeny(id) : undefined,
    onRetry: onRetryTool ? () => onRetryTool(tool.name, tool.args_preview) : undefined,
  }

  const base: Omit<ToolCallProps, 'children'> = {
    ...specializedBase,
    name: tool.name,
    title: humanChatCnToolTitle(tool.name),
    detail: extractChatCnToolDetail(tool),
    icon: TOOL_ICON_TABLE[lower] ?? (isMcpToolName(tool.name) ? <PlugIcon className="size-3.5" /> : <ToolIcon className="size-3.5" />),
  }

  if (specialized) {
    // Check git commit sub-action on generic git tool
    if (showCommitCards && (lower === 'git' || lower === 'git_tool') && pickStr(args, ['action']) === 'commit') {
      return <>{SPECIALIZED_RENDERERS.commit({ tool, args, base: specializedBase, fallbackBase: base, chatSlot, showCommitCards, showSubagents })}</>
    }
    const kind = SPECIALIZED_KIND_MAP[lower]
    if (kind) {
      return <>{SPECIALIZED_RENDERERS[kind]({ tool, args, base: specializedBase, fallbackBase: base, chatSlot, showCommitCards, showSubagents })}</>
    }
    if (isMcpToolName(tool.name)) {
      const parsed = parseMcpToolName(tool.name)
      if (parsed) {
        return (
          <ToolMcp
            {...specializedBase}
            drawerStyle={chatSlot?.chatcn_tool_fallback_variant}
            className={chromeFor(chatSlot, 'chatcn_tool_mcp', specializedBase.className)}
            server={parsed.server}
            tool={parsed.tool}
            input={tool.raw_args ?? args}
            inputText={tool.args_preview}
            output={tool.content}
          />
        )
      }
    }
  }

  if (tool.diff) {
    return (
      <ToolCall
        {...base}
        input={Object.keys(args).length > 0 ? args : undefined}
        output={<DiffViewer patch={tool.diff} className="my-0.5" />}
      />
    )
  }

  return (
    <ToolFallback
      {...base}
      drawerStyle={chatSlot?.chatcn_tool_fallback_variant}
      className={chromeFor(chatSlot, 'chatcn_tool_fallback', base.className)}
      input={Object.keys(args).length > 0 ? args : undefined}
      inputText={tool.args_preview}
      output={tool.content}
    />
  )
})

/**
 * Deterministic extractor for `Sources` citations from web research tools or assistant text.
 * Uses simple URL scanning (zero ad-hoc backtracking regex) to collect deduplicated HTTPS links.
 */
export function extractSourcesFromTurn(
  tools: ReadonlyArray<{ name: string; args_preview?: string; content?: string }>,
  text: string,
): Source[] {
  const seen = new Set<string>()
  const out: Source[] = []
  const scanText = (raw: string, fallbackTitle?: string) => {
    let idx = 0
    while (idx < raw.length && out.length < 12) {
      const hit = raw.indexOf('https://', idx)
      if (hit < 0) break
      let end = hit + 8
      while (end < raw.length) {
        const ch = raw.charCodeAt(end)
        // Stop at whitespace or common delimiters: " ' ) ] > , ; `
        if (
          ch <= 32 ||
          ch === 34 ||
          ch === 39 ||
          ch === 41 ||
          ch === 93 ||
          ch === 62 ||
          ch === 44 ||
          ch === 59 ||
          ch === 96
        ) {
          break
        }
        end++
      }
      const url = raw.slice(hit, end).replace(/[.!?]+$/, '')
      idx = end
      if (url.length > 12 && !seen.has(url)) {
        seen.add(url)
        try {
          const parsed = new URL(url)
          const label = parsed.hostname.replace(/^www\./, '')
          out.push({
            id: url,
            url,
            title: fallbackTitle || `${label}${parsed.pathname !== '/' ? parsed.pathname.slice(0, 40) : ''}`,
            domain: label,
          })
        } catch {
          // Ignore malformed URLs
        }
      }
    }
  }

  for (const t of tools) {
    const low = t.name.toLowerCase()
    if (low.includes('web') || low.includes('search') || low.includes('browser') || low.includes('crawl')) {
      if (t.args_preview) scanText(t.args_preview)
      if (t.content) scanText(t.content)
    }
  }
  if (out.length === 0 && text.includes('https://')) {
    scanText(text)
  }
  return out
}
