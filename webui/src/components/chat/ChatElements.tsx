import { useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  ArrowRight,
  ArrowUpRight,
  BookOpen,
  Bot,
  Braces,
  BrainIcon,
  Check,
  ChevronDown,
  CircleAlert,
  Copy,
  Cpu,
  FileCode2,
  FileIcon,
  FileText,
  FolderIcon,
  FolderSearch,
  Gauge,
  GitBranch,
  Globe,
  History,
  Layers,
  Network,
  Play,
  RefreshCw,
  RotateCcw,
  Search,
  Share2,
  ShieldAlert,
  Sparkles,
  Square,
  SquareTerminal,
  Terminal,
  Workflow,
  Wrench,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { resolveArtifactDisplayStyle, resolveComponentChrome } from '@/lib/chrome'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import {
  classifySmartTool,
  extractJsonField,
  extractMarkdownTableData,
  parseFileTreeFromTool,
  parsePermissionGrantProps,
  parseShellOrCodeTool,
  parseUnifiedDiff,
  parseWebSearchFromTool,
  type ZenkoVaultBadge,
  type ZenkoVaultBadgeKind,
} from '@/lib/elements'
import type { ApprovalRecord, ComponentSlots, UiCustomization } from '@/lib/types'
import { AgentActivity, type AgentActivityItem } from '@/components/agents/agent-activity'
import { Citations, type CitationItem } from '@/components/agents/citations'
import { ThinkingShimmer } from '@/components/agents/loading-states/thinking-shimmer'
import { ToolApproval, ToolApprovalCode } from '@/components/agents/tool-approval'
import {
  ToolResult,
  ToolResultOutput,
  type ToolResultKind,
} from '@/components/agents/tool-result'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import { CodeBlock as EaseCodeBlock } from '@/components/easeui/code-block'
import { PixelLoader as EasePixelLoader } from '@/components/easeui/pixel-loader'
import { ToolApproval as EaseToolApproval } from '@/components/easeui/tool-approval'
import { ToolChip as EaseToolChip } from '@/components/easeui/tool-chip'
import { CopyCommand as AimranCopyCommand } from '@/components/aimran/copy-command'
import { KokonutAICitations } from '@/components/kokonutui/ai-citations'
import { BeautifulUiApprovalCard } from '@/components/beautifului/BeautifulUiKit'
import { SiteFavicon } from '@/components/ui/SiteFavicon'
import {
  KokonutAIDiffReview,
  unifiedDiffToKokonutFiles,
} from '@/components/kokonutui/ai-diff-review'
import { KokonutAILoading } from '@/components/kokonutui/ai-loading'
import { KokonutAIToolApproval } from '@/components/kokonutui/ai-tool-approval'
import { KokonutAIToolCalls } from '@/components/kokonutui/ai-tool-calls'
import { AiStatus as RareAiStatus, type AiStatusState } from '@/components/rareui/ai-status'
import { CodeBlock as RareCodeBlock } from '@/components/rareui/code-block'
import { WebSearch as RareWebSearch } from '@/components/rareui/web-search'
import { BeuiProDiffReviewFiles, BeuiProThinkingLoader } from '@/components/beui-pro'
import { KobraCodeBlock } from '@/components/kobra'
import {
  UiStacksApprovalRequest,
  UiStacksCitationRow,
  UiStacksGenerationProgress,
  UiStacksStreamingTable,
  UiStacksThinkingState,
  UiStacksTypingIndicator,
  UiStacksWebSearchProgress,
} from '@/components/uistacks'
import {
  ChatCnCodeBlock,
  ChatCnGenUi,
  ChatCnJsonViewer,
  ChatCnMath,
  ChatCnMemoryChip,
  ChatCnMermaid,
  ChatCnRateLimitBanner,
  ChatCnRunStatus,
  ChatCnSafetyNotice,
  ChatCnSnippet,
  ChatCnSourceDocument,
  ChatCnSystemNotice,
  ChatCnTable,
  ChatCnTerminal,
  ChatCnThinkingIndicator,
  ChatCnToolCall,
  ChatCnToolWebFetch,
} from '@/components/chatcn'
import {
  TransitionsMatrixLoader,
  TransitionsThinkingStates,
} from '@/components/transitions/TransitionsPack'
import {
  Alert,
  AlertAction,
  AlertContent,
  AlertDescription,
  AlertIcon,
  AlertTitle,
} from '@/components/motion/alert'
import { Loader, type LoaderVariant } from '@/components/motion/loader'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CodeDiff } from '@/components/assistant-ui/elements/code-diff'
import { CodeRunner } from '@/components/assistant-ui/elements/code-runner'
import { DataTable } from '@/components/assistant-ui/elements/data-table'
import { ErrorState } from '@/components/assistant-ui/elements/error-state'
import { FileTree, type FileTreeNode } from '@/components/assistant-ui/elements/file-tree'
import {
  GenerationLoader,
  type GenerationLoaderVariant,
} from '@/components/assistant-ui/elements/loading-state'
import { MemoryChips, type MemoryChip } from '@/components/assistant-ui/elements/memory-chips'
import { MessageActions } from '@/components/assistant-ui/elements/message-actions'
import {
  PermissionGrant,
  type GrantScope,
} from '@/components/assistant-ui/elements/permission-grant'
import {
  ReviewableDiff,
  type DiffHunk,
} from '@/components/assistant-ui/elements/reviewable-diff'
import {
  RunActivity,
  type RunActivityEntry,
  type RunActivityStatus,
} from '@/components/assistant-ui/elements/run-activity'
import { StoppedRun } from '@/components/assistant-ui/elements/stopped-run'
import { TerminalBlock } from '@/components/assistant-ui/elements/terminal-block'
import { ThinkingIndicator } from '@/components/assistant-ui/elements/thinking-indicator'
import { ToolCall } from '@/components/assistant-ui/elements/tool-call'
import { ToolError } from '@/components/assistant-ui/elements/tool-error'
import {
  ToolTimeline,
  type TimelineStat,
  type TimelineStep,
} from '@/components/assistant-ui/elements/tool-timeline'
import { WebSearch, type WebSearchResult } from '@/components/assistant-ui/elements/web-search'
import { safeHref } from '@/components/assistant-ui/utils/href'

export interface NormalizedToolStep {
  id: string
  name: string
  args_preview?: string
  raw_args?: unknown
  status: 'running' | 'ok' | 'error'
  duration_ms?: number
  diff?: string | null
  content: string
}

type LoadingStyle = NonNullable<ComponentSlots['chat_page']['loading_style']>
type SkillBadgeStyle = NonNullable<ComponentSlots['chat_page']['skill_badge_style']>
type DiffStyle = NonNullable<ComponentSlots['chat_page']['diff_style']>
type ShellStyle = NonNullable<ComponentSlots['chat_page']['shell_style']>
type CodeBlockStyle = NonNullable<ComponentSlots['chat_page']['code_block_style']>
type ErrorStateStyle = NonNullable<ComponentSlots['chat_page']['error_state_style']>
type StoppedRunStyle = NonNullable<ComponentSlots['chat_page']['stopped_run_style']>
type FileTreeStyle = NonNullable<ComponentSlots['chat_page']['file_tree_style']>
type WebSearchStyle = NonNullable<ComponentSlots['chat_page']['web_search_style']>
type MessageActionsStyle = NonNullable<ComponentSlots['chat_page']['message_actions_style']>
type CitationsStyle = NonNullable<ComponentSlots['chat_page']['citations_style']>

function resolveRareAiStatusState(label: string, active: boolean): AiStatusState {
  if (!active) return 'done'
  const lower = label.toLowerCase()
  if (lower.includes('search') || lower.includes('web') || lower.includes('research')) {
    return 'researching'
  }
  if (lower.includes('writ') || lower.includes('response')) return 'writing'
  if (lower.includes('run') || lower.includes('tool') || lower.includes('analyz')) {
    return 'analyzing'
  }
  return 'thinking'
}

function parseElapsedSeconds(label?: string): number | undefined {
  if (!label) return undefined
  let secs = 0
  for (const part of label.trim().split(' ')) {
    if (part.endsWith('m')) {
      const n = Number.parseFloat(part.slice(0, -1))
      if (Number.isFinite(n)) secs += n * 60
    } else if (part.endsWith('s')) {
      const n = Number.parseFloat(part.slice(0, -1))
      if (Number.isFinite(n)) secs += n
    }
  }
  return secs > 0 ? secs : undefined
}

function readThemeAccentHex(): string {
  if (typeof window === 'undefined') return '#ea5829'
  const raw = window.getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()
  return raw.startsWith('#') && (raw.length === 4 || raw.length === 7) ? raw : '#ea5829'
}

const GENERATION_VARIANT_MAP: Partial<Record<LoadingStyle, GenerationLoaderVariant>> = {
  aui_loading_dots: 'dots',
  aui_loading_squares: 'squares',
  aui_loading_rounded: 'rounded',
}

/** 1. Loading & Thinking Indicator (BeUI Loader | ThinkingIndicator | GenerationLoader | EaseUI PixelLoader | RareUI AiStatus) */
export function LoadingStatusBar({
  loadingStyle = 'beui_loader',
  loaderVariant = 'dot-matrix',
  label,
  elapsedLabel,
  active = true,
  chromeClass,
  loaderChromeClass,
}: {
  loadingStyle?: LoadingStyle
  loaderVariant?: LoaderVariant
  label: string
  elapsedLabel?: string
  active?: boolean
  chromeClass?: string
  loaderChromeClass?: string
}) {
  const [tick, setTick] = useState(0)
  const genVariant = GENERATION_VARIANT_MAP[loadingStyle]

  useEffect(() => {
    if (!active || !genVariant) return
    const id = window.setInterval(() => setTick((t) => t + 1), 110)
    return () => window.clearInterval(id)
  }, [active, genVariant])

  const wrap = (node: ReactNode) =>
    chromeClass ? (
      <span className={cn('inline-flex items-center', chromeClass)}>{node}</span>
    ) : (
      node
    )

  if (loadingStyle === 'chatcn_thinking_indicator') {
    return wrap(
      <ChatCnThinkingIndicator
        label={label}
        elapsedLabel={elapsedLabel}
        active={active}
      />,
    )
  }

  if (loadingStyle === 'uistacks_thinking_state') {
    return wrap(
      <UiStacksThinkingState
        label={label}
        elapsedLabel={elapsedLabel}
        active={active}
      />,
    )
  }

  if (loadingStyle === 'uistacks_typing_indicator') {
    return wrap(
      <UiStacksTypingIndicator
        label={label}
        elapsedLabel={elapsedLabel}
      />,
    )
  }

  if (loadingStyle === 'uistacks_generation_progress') {
    const lower = label.toLowerCase()
    const stageIdx = lower.includes('final') || lower.includes('writ')
      ? 3
      : lower.includes('draft') || lower.includes('synth')
        ? 2
        : lower.includes('tool') || lower.includes('run') || lower.includes('search')
          ? 1
          : 0
    return wrap(
      <UiStacksGenerationProgress
        title={label}
        status={active ? 'generating' : 'done'}
        stage={stageIdx}
        progress={active ? Math.min(0.92, 0.25 + stageIdx * 0.22) : 1}
        elapsedLabel={elapsedLabel}
      />,
    )
  }

  if (loadingStyle === 'beui_pro_thinking') {
    return wrap(
      <BeuiProThinkingLoader
        label={label}
        elapsedLabel={elapsedLabel}
        active={active}
      />,
    )
  }

  if (loadingStyle === 'transitions_thinking') {
    return wrap(
      <TransitionsThinkingStates
        label={label}
        elapsedLabel={elapsedLabel}
        showBuiltInLoader={true}
      />,
    )
  }

  if (loadingStyle === 'transitions_matrix') {
    return wrap(
      <div className="inline-flex items-center gap-2.5">
        <TransitionsMatrixLoader variant="scan" rounded />
        <ThinkingShimmer>{label}</ThinkingShimmer>
        {elapsedLabel && (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
            {elapsedLabel}
          </span>
        )}
      </div>,
    )
  }

  if (loadingStyle === 'kokonut_loading') {
    return wrap(
      <KokonutAILoading
        label={label}
        elapsedLabel={elapsedLabel}
        active={active}
      />,
    )
  }

  if (loadingStyle === 'easeui_pixel_loader') {
    return wrap(
      <div className="inline-flex items-center gap-2.5">
        <EasePixelLoader label={label} showElapsed={false} className="text-[13px]" />
        {elapsedLabel && (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
            {elapsedLabel}
          </span>
        )}
      </div>,
    )
  }

  if (loadingStyle === 'rareui_ai_status') {
    const elapsedSecs = parseElapsedSeconds(elapsedLabel)
    return wrap(
      <RareAiStatus
        state={resolveRareAiStatusState(label, active)}
        label={label}
        elapsed={elapsedSecs}
        timer={elapsedSecs !== undefined}
        shimmer={active}
        className="text-[13px]"
      />,
    )
  }

  if (loadingStyle === 'aui_thinking_indicator') {
    return wrap(<ThinkingIndicator label={label} elapsed={elapsedLabel} className="text-[13px]" />)
  }

  if (genVariant) {
    return wrap(
      <div className="inline-flex items-center gap-2.5">
        <GenerationLoader inline label={label} tick={tick} variant={genVariant} />
        {elapsedLabel && (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
            {elapsedLabel}
          </span>
        )}
      </div>,
    )
  }

  return wrap(
    <div className="inline-flex items-center gap-2.5">
      <span className={cn('inline-flex shrink-0 items-center justify-center', loaderChromeClass)}>
        <Loader
          variant={loaderVariant}
          size={16}
          className="shrink-0 text-[var(--accent)]"
          label={label}
        />
      </span>
      <ThinkingShimmer>{label}</ThinkingShimmer>
      {elapsedLabel && (
        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
          {elapsedLabel}
        </span>
      )}
    </div>,
  )
}

const TIMELINE_ICON_BY_ACTION: Record<string, LucideIcon> = {
  read: FolderSearch,
  edit: FileCode2,
  run: Terminal,
  web: Globe,
}

function resolveStepIcon(toolName: string): LucideIcon {
  const lower = toolName.toLowerCase()
  if (lower.includes('web') || lower.includes('http') || lower.includes('search')) return TIMELINE_ICON_BY_ACTION.web
  if (lower.includes('shell') || lower.includes('exec') || lower.includes('run')) return TIMELINE_ICON_BY_ACTION.run
  if (lower.includes('edit') || lower.includes('write') || lower.includes('patch')) return TIMELINE_ICON_BY_ACTION.edit
  if (lower.includes('read') || lower.includes('list') || lower.includes('find') || lower.includes('grep')) {
    return TIMELINE_ICON_BY_ACTION.read
  }
  return Wrench
}

function nodeToPlainLabel(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node)
  return ''
}

function describeActivityItem(item: AgentActivityItem): {
  label: string
  labelNode: ReactNode
  detailNode?: ReactNode
} {
  switch (item.type) {
    case 'tool': {
      const targetText = nodeToPlainLabel(item.target)
      return {
        label: `${item.action}${targetText ? ` ${targetText}` : ''}`,
        labelNode: item.target,
      }
    }
    case 'text':
      return { label: nodeToPlainLabel(item.content) || 'note', labelNode: item.content }
    case 'search':
      return { label: nodeToPlainLabel(item.query) || 'search', labelNode: item.query }
    case 'trace':
      return {
        label: nodeToPlainLabel(item.label) || item.kind,
        labelNode: item.label,
        detailNode: item.detail,
      }
    case 'step':
      return {
        label: nodeToPlainLabel(item.label) || 'step',
        labelNode: item.label,
        detailNode: item.meta,
      }
  }
}

/**
 * 2. Unified Agent Activity & Tool Execution Display.
 *    Handles all activity AND tool execution variants in one clean surface (zero duplicate lists!):
 *    Collapsible+ (`aui_tool_call_icon`) | Collapsible (`aui_tool_call`) | Smart Elements (`aui_smart`)
 *    | BeUI ToolResult | BeUI Activity | RunActivity | ToolTimeline | TerminalBlock | CodeRunner
 *    | Detailed Cards | Hono Log Line | Minimal Pills | Hidden.
 */
const TOOL_CARD_ACTIVITY_STYLES: ReadonlySet<string> = new Set([
  'aui_tool_call_icon',
  'aui_tool_call',
  'aui_smart',
  'beui_tool_result',
  'aui_terminal_block',
  'aui_code_runner',
  'detailed_card',
  'terminal_line',
])

export function ActivityDisplay({
  style,
  items,
  tools,
  status,
  statusLabel,
  durationSeconds,
  durationLabel,
  defaultOpen = true,
  diffStyle = 'aui_code_diff',
  shellStyle = 'aui_terminal_block',
  fileTreeStyle = 'aui_file_tree',
  webSearchStyle = 'aui_web_search',
  onRetryTool,
}: {
  style: ComponentSlots['chat_page']['activity_style']
  items: AgentActivityItem[]
  tools: readonly NormalizedToolStep[]
  status: 'working' | 'complete'
  statusLabel: string
  durationSeconds?: number
  durationLabel?: string
  defaultOpen?: boolean
  diffStyle?: DiffStyle
  shellStyle?: ShellStyle
  fileTreeStyle?: FileTreeStyle
  webSearchStyle?: WebSearchStyle
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const [open, setOpen] = useState(defaultOpen)

  const runEntries = useMemo<RunActivityEntry[]>(
    () =>
      items.map((item) => {
        const desc = describeActivityItem(item)
        return {
          id: item.id,
          kind: item.type === 'tool' ? 'tool' : 'commentary',
          label: desc.label,
          content:
            item.type === 'tool' ? (
              <span className="inline-flex flex-wrap items-center gap-1.5 text-[12.5px] text-[var(--muted)]">
                <span className="font-medium text-[var(--fg)]/85">{item.action}</span>
                <span className="rounded bg-[var(--card)] px-1.5 py-0.5 font-mono text-[11px]">
                  {item.target}
                </span>
              </span>
            ) : (
              <span className="text-[12.5px] text-[var(--muted)]">
                {desc.labelNode}
                {desc.detailNode ? <> — {desc.detailNode}</> : null}
              </span>
            ),
        }
      }),
    [items],
  )

  const timelineSteps = useMemo<TimelineStep[]>(
    () =>
      tools.map((t) => ({
        id: t.id,
        verb: t.status === 'running' ? `Running ${t.name}` : t.name,
        chip:
          extractJsonField(t.args_preview, ['path', 'command', 'cmd', 'query', 'name', 'url']) ||
          (t.duration_ms !== undefined ? `${t.duration_ms}ms` : t.status),
        icon: resolveStepIcon(t.name),
      })),
    [tools],
  )

  const timelineStats = useMemo<TimelineStat[]>(() => {
    const out: TimelineStat[] = []
    for (const t of tools) {
      if (!t.diff) continue
      const parsed = parseUnifiedDiff(t.diff, t.name)
      out.push({
        file: parsed.filename,
        added: parsed.additions || undefined,
        removed: parsed.deletions || undefined,
      })
    }
    return out
  }, [tools])

  if (style === 'hidden' || (items.length === 0 && tools.length === 0)) return null

  const activityViewportClass =
    status === 'working' ? 'max-h-48 p-2.5 pr-4' : 'max-h-56 p-2.5 pr-4'

  const wrapActivityBox = (content: ReactNode) => (
    <CompactScrollArea
      autoHeight
      stickToBottom={status === 'working'}
      className="zenko-aui-paper rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)]"
      viewportClassName={activityViewportClass}
    >
      {content}
    </CompactScrollArea>
  )

  if (TOOL_CARD_ACTIVITY_STYLES.has(style)) {
    if (tools.length === 0) return null
    return wrapActivityBox(
      <div className="flex flex-col gap-1.5">
        {tools.map((tool) => (
          <SmartToolElement
            key={tool.id}
            tool={tool}
            toolCardStyle={style as ComponentSlots['chat_page']['tool_card_style']}
            diffStyle={diffStyle}
            shellStyle={shellStyle}
            fileTreeStyle={fileTreeStyle}
            webSearchStyle={webSearchStyle}
            onRetryTool={onRetryTool}
          />
        ))}
      </div>,
    )
  }

  const ACTIVITY_RENDERERS: Partial<Record<typeof style, () => ReactNode>> = {
    chatcn_tool_call: () =>
      tools.length === 0
        ? null
        : wrapActivityBox(
            <div className="flex flex-col gap-1.5">
              {tools.map((tool) => (
                <ChatCnToolCall
                  key={tool.id}
                  tool={{
                    id: tool.id,
                    name: tool.name,
                    args_preview: tool.args_preview,
                    status: tool.status,
                    duration_ms: tool.duration_ms,
                    content: tool.diff || tool.content,
                  }}
                />
              ))}
            </div>,
          ),
    chatcn_run_status: () => {
      const doneTools = tools.filter((t) => t.status !== 'running').length
      const hasError = tools.some((t) => t.status === 'error')
      return (
        <div className="flex flex-col gap-2">
          <ChatCnRunStatus
            status={status === 'working' ? 'running' : hasError ? 'error' : 'completed'}
            label={statusLabel}
            completedSteps={doneTools}
            totalSteps={tools.length}
            durationLabel={durationLabel}
          />
          {tools.length > 0 &&
            wrapActivityBox(
              <div className="flex flex-col gap-1.5">
                {tools.map((tool) => (
                  <ChatCnToolCall
                    key={tool.id}
                    tool={{
                      id: tool.id,
                      name: tool.name,
                      args_preview: tool.args_preview,
                      status: tool.status,
                      duration_ms: tool.duration_ms,
                      content: tool.diff || tool.content,
                    }}
                  />
                ))}
              </div>,
            )}
        </div>
      )
    },
    kokonut_tool_calls: () =>
      tools.length === 0
        ? null
        : wrapActivityBox(
            <KokonutAIToolCalls
              defaultOpen={defaultOpen}
              calls={tools.map((t) => {
                const detail =
                  extractJsonField(t.args_preview, ['path', 'command', 'cmd', 'query', 'url']) ||
                  (t.args_preview ? t.args_preview.slice(0, 48) : undefined)
                return {
                  id: t.id,
                  tool: t.name,
                  detail,
                  state:
                    t.status === 'running'
                      ? 'input-available'
                      : t.status === 'error'
                        ? 'output-error'
                        : 'output-available',
                  durationMs: t.duration_ms,
                }
              })}
            />,
          ),
    aui_run_activity: () => {
      const runStatus: RunActivityStatus = status === 'working' ? 'running' : 'complete'
      return wrapActivityBox(
        <RunActivity
          status={runStatus}
          statusLabel={statusLabel}
          durationLabel={durationLabel}
          entries={runEntries}
          open={open}
          onOpenChange={setOpen}
        />,
      )
    },
    aui_tool_timeline: () =>
      timelineSteps.length === 0
        ? null
        : wrapActivityBox(
            <ToolTimeline
              steps={timelineSteps}
              visibleSteps={timelineSteps.length}
              streaming={status === 'working'}
              open={open}
              onOpenChange={setOpen}
              restingLabel={`${timelineSteps.length} ${timelineSteps.length === 1 ? 'tool step' : 'tool steps'}${durationLabel ? ` · ${durationLabel}` : ''}`}
              activeLabel={statusLabel}
              stats={timelineStats}
            />,
          ),
    easeui_tool_chip: () =>
      tools.length === 0
        ? null
        : wrapActivityBox(
            <div className="flex flex-wrap gap-1.5">
              {tools.map((t) => {
                const IconComp = resolveToolLeadingIcon(t.name)
                const detail =
                  extractJsonField(t.args_preview, ['path', 'command', 'cmd', 'query', 'url']) || ''
                const chipLabel = detail
                  ? `${t.name} · ${detail.length > 26 ? `${detail.slice(0, 26)}…` : detail}`
                  : t.duration_ms !== undefined
                    ? `${t.name} · ${t.duration_ms}ms`
                    : t.name
                return (
                  <EaseToolChip
                    key={t.id}
                    icon={<IconComp className="h-3.5 w-3.5" />}
                    label={chipLabel}
                    status={t.status === 'ok' ? 'done' : t.status}
                  />
                )
              })}
            </div>,
          ),
    minimal_pills: () =>
      tools.length === 0
        ? null
        : wrapActivityBox(
            <div className="flex flex-wrap gap-1.5">
              {tools.map((t) => (
                <span
                  key={t.id}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-0.5 font-mono text-[11px] text-[var(--muted)]"
                >
                  <Terminal
                    size={10.5}
                    style={{
                      color:
                        t.status === 'running'
                          ? 'var(--accent)'
                          : t.status === 'error'
                            ? 'var(--destructive)'
                            : 'var(--muted)',
                    }}
                  />
                  <span>{t.name}</span>
                  {t.duration_ms !== undefined && <span>{t.duration_ms}ms</span>}
                </span>
              ))}
            </div>,
          ),
  }

  const customActivity = ACTIVITY_RENDERERS[style]
  if (customActivity) return <>{customActivity()}</>

  return (
    <div className="zenko-aui-paper rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3 py-1.5">
      <AgentActivity
        items={items}
        status={status}
        activeLabel={statusLabel}
        duration={durationSeconds}
        defaultOpen={defaultOpen}
        collapseOnComplete={false}
        maxHeight={180}
        summary={
          <span className="font-mono text-[11px] tabular-nums">
            {items.length} {items.length === 1 ? 'activity event' : 'activity events'}
            {durationLabel ? ` · ${durationLabel}` : ''}
          </span>
        }
        className="text-[12px]"
      />
    </div>
  )
}

function InteractiveReviewableDiff({
  diff,
  fallbackName,
}: {
  diff: string
  fallbackName: string
}) {
  const parsed = useMemo(() => parseUnifiedDiff(diff, fallbackName), [diff, fallbackName])
  const [hunks, setHunks] = useState<DiffHunk[]>(() => parsed.hunks)

  useEffect(() => {
    setHunks(parsed.hunks)
  }, [parsed.hunks])

  return (
    <ReviewableDiff
      filename={parsed.filename}
      hunks={hunks}
      onKeep={(id) =>
        setHunks((prev) => prev.map((h) => (h.id === id ? { ...h, decision: 'kept' } : h)))
      }
      onDiscard={(id) =>
        setHunks((prev) => prev.map((h) => (h.id === id ? { ...h, decision: 'discarded' } : h)))
      }
    />
  )
}

const TOOL_KIND_RULES: ReadonlyArray<{ keywords: readonly string[]; icon: LucideIcon }> = [
  { keywords: ['shell', 'exec', 'bash', 'cmd', 'run', 'terminal'], icon: SquareTerminal },
  { keywords: ['web', 'http', 'search', 'fetch', 'url'], icon: Globe },
  { keywords: ['mcp', 'json', 'api', 'rpc'], icon: Braces },
  { keywords: ['edit', 'write', 'patch', 'create', 'diff'], icon: FileCode2 },
  { keywords: ['read', 'list', 'find', 'grep', 'glob', 'file', 'dir'], icon: FolderSearch },
]

function resolveToolLeadingIcon(toolName: string): LucideIcon {
  const lower = toolName.toLowerCase()
  const hit = TOOL_KIND_RULES.find((rule) => rule.keywords.some((kw) => lower.includes(kw)))
  return hit ? hit.icon : Wrench
}

function CollapsibleAuiToolCall({
  tool,
  showIcon = false,
  renderRichBody,
}: {
  tool: NormalizedToolStep
  showIcon?: boolean
  renderRichBody?: () => ReactNode
}) {
  // Never auto-open tool cards — only expand when explicitly clicked by the user.
  const [open, setOpen] = useState(false)
  const query =
    extractJsonField(tool.args_preview, ['path', 'command', 'cmd', 'query', 'url', 'name']) ||
    (tool.args_preview ? tool.args_preview.slice(0, 48) : '')
  const IconComp = showIcon ? resolveToolLeadingIcon(tool.name) : null

  return (
    <ToolCall
      label={tool.name}
      activeLabel={`Running ${tool.name}`}
      query={query}
      request={tool.args_preview || ''}
      result={(tool.diff || tool.content || (tool.status === 'running' ? 'Running...' : '(empty)')).slice(
        0,
        2400,
      )}
      richBody={open && renderRichBody ? renderRichBody() : undefined}
      running={tool.status === 'running'}
      failed={tool.status === 'error'}
      open={open}
      onOpenChange={setOpen}
      leadingIcon={IconComp ? <IconComp className="size-4" /> : undefined}
    />
  )
}

function classifyBeuiToolKind(toolName: string): ToolResultKind {
  const lower = toolName.toLowerCase()
  if (lower.includes('shell') || lower.includes('exec') || lower.includes('bash') || lower.includes('cmd')) {
    return 'terminal'
  }
  if (lower.includes('web') || lower.includes('http') || lower.includes('mcp') || lower.includes('fetch')) {
    return 'request'
  }
  return 'custom'
}

/**
 * 3. Smart Tool Element Renderer — dispatches cleanly to:
 *    ToolError | WebSearch | FileTree | CodeDiff | ReviewableDiff | TerminalBlock | CodeRunner | ToolCall | BeUI ToolResult
 */
export function SmartToolElement({
  tool,
  toolCardStyle = 'aui_smart',
  diffStyle = 'aui_code_diff',
  shellStyle = 'aui_terminal_block',
  fileTreeStyle = 'aui_file_tree',
  webSearchStyle = 'aui_web_search',
  onRetryTool,
}: {
  tool: NormalizedToolStep
  toolCardStyle?: ComponentSlots['chat_page']['tool_card_style']
  diffStyle?: DiffStyle
  shellStyle?: ShellStyle
  fileTreeStyle?: FileTreeStyle
  webSearchStyle?: WebSearchStyle
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const [retrying, setRetrying] = useState(false)

  const renderDetailedCard = () => (
    <div className="zenko-aui-paper rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px]">
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 font-mono font-medium text-[var(--fg)]">
          <Terminal size={12.5} style={{ color: 'var(--accent)' }} />
          {tool.name}
        </span>
        <span
          className="font-mono text-[11px]"
          style={{ color: tool.status === 'error' ? 'var(--destructive)' : 'var(--muted)' }}
        >
          {tool.status}
          {tool.duration_ms !== undefined ? ` · ${tool.duration_ms}ms` : ''}
        </span>
      </div>
      <CompactScrollArea autoHeight className="mt-2" viewportClassName="max-h-48 pr-2.5">
        <pre className="whitespace-pre-wrap font-mono text-[11.5px] text-[var(--muted)]">
          {(tool.diff || tool.content).slice(0, 1400)}
        </pre>
      </CompactScrollArea>
    </div>
  )

  const smartKind = classifySmartTool(tool.name, Boolean(tool.diff), tool.status === 'error')

  const renderSpecializedBody = (): ReactNode => {
    switch (smartKind) {
      case 'error': {
        const target =
          extractJsonField(tool.args_preview, ['path', 'command', 'cmd', 'query', 'url']) ||
          tool.args_preview?.slice(0, 64) ||
          'execution failed'
        return (
          <ToolError
            name={tool.name}
            target={target}
            message={(tool.content || 'Tool returned an error').slice(0, 800)}
            attempt={1}
            maxAttempts={3}
            retrying={retrying}
            onRetry={
              onRetryTool
                ? () => {
                    setRetrying(true)
                    onRetryTool(tool.name, tool.args_preview)
                    window.setTimeout(() => setRetrying(false), 1200)
                  }
                : undefined
            }
          />
        )
      }
      case 'web_search': {
        const ws = parseWebSearchFromTool(tool.args_preview, tool.content)
        return (
          <WebSearchDisplay
            style={webSearchStyle}
            query={ws.query}
            results={ws.results}
            searching={tool.status === 'running'}
            idPrefix={tool.id}
          />
        )
      }
      case 'file_tree': {
        const tree = parseFileTreeFromTool(tool.name, tool.args_preview, tool.content)
        if (tree.nodes.length === 0) return null
        return (
          <FileTreeDisplay
            style={fileTreeStyle}
            title={tree.title}
            nodes={tree.nodes}
            visibleCount={tree.nodes.length}
            totalAdditions={tree.totalAdditions}
            totalDeletions={tree.totalDeletions}
          />
        )
      }
      case 'diff': {
        const diffText = tool.diff || ''
        const fallbackName =
          extractJsonField(tool.args_preview, ['path', 'file', 'target']) || tool.name
        if (diffStyle === 'beui_pro_diff') {
          return <BeuiProDiffReviewFiles diff={diffText} fallbackName={fallbackName} />
        }
        if (diffStyle === 'kokonut_diff') {
          return <KokonutAIDiffReview files={unifiedDiffToKokonutFiles(diffText, fallbackName)} />
        }
        if (diffStyle === 'aui_reviewable_diff') {
          return <InteractiveReviewableDiff diff={diffText} fallbackName={fallbackName} />
        }
        if (diffStyle === 'minimal_inline') {
          return (
            <pre className="overflow-x-auto border-l-2 border-[var(--border)] pl-3 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
              {diffText.slice(0, 2000)}
            </pre>
          )
        }
        const parsed = parseUnifiedDiff(diffText, fallbackName)
        return (
          <CodeDiff
            filename={parsed.filename}
            additions={parsed.additions}
            deletions={parsed.deletions}
            lines={parsed.lines}
            cycle={1}
          />
        )
      }
      case 'code_runner': {
        const sh = parseShellOrCodeTool(tool.name, tool.args_preview, tool.content, false)
        const out = [...sh.stdoutLines, ...sh.stderrLines]
        return (
          <CodeRunner
            language={sh.language}
            code={sh.command}
            state={tool.status === 'running' ? 'running' : 'ok'}
            output={out.length > 0 ? out : [tool.status === 'running' ? 'Running...' : '(ok)']}
            durationMs={tool.duration_ms}
            onRun={onRetryTool ? () => onRetryTool(tool.name, tool.args_preview) : undefined}
          />
        )
      }
      case 'shell': {
        const sh = parseShellOrCodeTool(tool.name, tool.args_preview, tool.content, false)
        if (shellStyle === 'chatcn_terminal') {
          const combined = [...sh.stdoutLines, ...sh.stderrLines].join('\n')
          return (
            <ChatCnTerminal
              command={sh.command}
              cwd={sh.cwd}
              output={combined}
              exitCode={tool.status === 'error' ? 1 : 0}
              durationLabel={tool.duration_ms ? `${tool.duration_ms}ms` : undefined}
            />
          )
        }
        if (shellStyle === 'aimran_copy_cmd') {
          return (
            <div className="flex flex-col gap-2">
              <AimranCopyCommand command={sh.command} accent="var(--accent)" fullWidth />
              {sh.stdoutLines.length > 0 && (
                <pre className="zenko-thin-scroll max-h-40 overflow-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
                  {sh.stdoutLines.slice(0, 20).join('\n')}
                </pre>
              )}
            </div>
          )
        }
        if (shellStyle === 'aui_code_runner') {
          const out = [...sh.stdoutLines, ...sh.stderrLines]
          return (
            <CodeRunner
              language={sh.language}
              code={sh.command}
              state={tool.status === 'running' ? 'running' : 'ok'}
              output={out.length > 0 ? out : [tool.status === 'running' ? 'Running...' : '(ok)']}
              durationMs={tool.duration_ms}
              onRun={onRetryTool ? () => onRetryTool(tool.name, tool.args_preview) : undefined}
            />
          )
        }
        if (shellStyle === 'minimal_mono') {
          return (
            <div className="border-l-2 border-[var(--border)] pl-3 font-mono text-[11.5px]">
              <div className="text-[var(--fg)]/85">$ {sh.command}</div>
              {sh.stdoutLines.length > 0 && (
                <pre className="mt-1 whitespace-pre-wrap text-[var(--muted)]">
                  {sh.stdoutLines.slice(0, 20).join('\n')}
                </pre>
              )}
            </div>
          )
        }
        return (
          <TerminalBlock
            command={sh.command}
            cwd={sh.cwd}
            lines={sh.stdoutLines}
            stderr={sh.stderrLines}
            visibleCount={sh.stdoutLines.length + sh.stderrLines.length}
            done={tool.status !== 'running'}
            exitCode={sh.exitCode}
            durationMs={tool.duration_ms}
            maxCollapsedLines={12}
          />
        )
      }
      default:
        return null
    }
  }

  const richBodyFactory = smartKind !== 'generic' ? renderSpecializedBody : undefined

  const STYLE_RENDERERS: Partial<
    Record<ComponentSlots['chat_page']['tool_card_style'], () => ReactNode>
  > = {
    terminal_line: () => (
      <div className="flex items-center gap-2 font-mono text-[11.5px] text-[var(--muted)]">
        <span style={{ color: 'var(--accent)' }}>--&gt;</span>
        <span className="font-semibold text-[var(--fg)]">{tool.name}</span>
        <span style={{ color: tool.status === 'error' ? 'var(--destructive)' : 'var(--muted)' }}>
          {tool.status}
        </span>
        {tool.duration_ms !== undefined && <span>{tool.duration_ms}ms</span>}
      </div>
    ),
    beui_tool_result: () => (
      <ToolResult
        tool={tool.name}
        title={tool.args_preview ? tool.args_preview.slice(0, 72) : tool.name}
        kind={classifyBeuiToolKind(tool.name)}
        status={tool.status === 'ok' ? 'success' : tool.status}
        meta={tool.duration_ms !== undefined ? `${tool.duration_ms}ms` : undefined}
        defaultOpen={false}
        autoOpenOnRun={false}
        collapseOnComplete={false}
        copyText={tool.diff || tool.content}
      >
        <ToolResultOutput language={tool.diff ? 'diff' : 'bash'}>
          {(tool.diff || tool.content || (tool.status === 'running' ? 'Running...' : '(empty output)')).slice(
            0,
            2400,
          )}
        </ToolResultOutput>
      </ToolResult>
    ),
    aui_tool_call: () => <CollapsibleAuiToolCall tool={tool} renderRichBody={richBodyFactory} />,
    aui_tool_call_icon: () => (
      <CollapsibleAuiToolCall tool={tool} showIcon renderRichBody={richBodyFactory} />
    ),
    aui_terminal_block: () => {
      const sh = parseShellOrCodeTool(tool.name, tool.args_preview, tool.content, tool.status === 'error')
      return (
        <TerminalBlock
          command={sh.command}
          cwd={sh.cwd}
          lines={sh.stdoutLines}
          stderr={sh.stderrLines}
          visibleCount={sh.stdoutLines.length + sh.stderrLines.length}
          done={tool.status !== 'running'}
          exitCode={sh.exitCode}
          durationMs={tool.duration_ms}
          maxCollapsedLines={12}
        />
      )
    },
    aui_code_runner: () => {
      const sh = parseShellOrCodeTool(tool.name, tool.args_preview, tool.content, tool.status === 'error')
      const outLines = [...sh.stdoutLines, ...sh.stderrLines]
      return (
        <CodeRunner
          language={sh.language}
          code={sh.command}
          state={tool.status === 'running' ? 'running' : tool.status === 'error' ? 'error' : 'ok'}
          output={outLines.length > 0 ? outLines : [tool.status === 'running' ? 'Running...' : '(no output)']}
          durationMs={tool.duration_ms}
          onRun={onRetryTool ? () => onRetryTool(tool.name, tool.args_preview) : undefined}
        />
      )
    },
    detailed_card: renderDetailedCard,
    pill_chips: renderDetailedCard,
  }

  const styledRenderer = STYLE_RENDERERS[toolCardStyle]
  if (styledRenderer) return <>{styledRenderer()}</>

  // Default: `aui_smart` — declarative dispatch across specialized Assistant-UI / KokonutUI / AIMRAN / RareUI Elements
  const specialized = renderSpecializedBody()
  return <>{specialized ?? <CollapsibleAuiToolCall tool={tool} />}</>
}

const VAULT_BADGE_ICONS: Record<ZenkoVaultBadgeKind, LucideIcon> = {
  skill: Sparkles,
  workflow: Workflow,
  graph: Network,
  loop: RefreshCw,
  host: Cpu,
  research_vault: Globe,
  memory: BrainIcon,
  brain: Layers,
  okf: FileText,
  sessions: History,
  context: Gauge,
  subagent: Bot,
}

function resolveVaultBadgeIcon(badge: ZenkoVaultBadge): LucideIcon {
  if (badge.prefix === 'wiki') return BookOpen
  if (badge.kind === 'workflow' && badge.actionLabel === 'ran') return Play
  return VAULT_BADGE_ICONS[badge.kind]
}

const MAX_VISIBLE_VAULT_BADGES = 8

const PREFIX_TO_BADGE_KIND: Readonly<Record<string, ZenkoVaultBadgeKind>> = {
  skill: 'skill',
  workflow: 'workflow',
  graph: 'graph',
  loop: 'loop',
  zpowers: 'loop',
  host: 'host',
  vault: 'research_vault',
  brain: 'brain',
  agent: 'subagent',
  wiki: 'brain',
  okf: 'okf',
  sessions: 'sessions',
  context: 'context',
  memory: 'memory',
}

function formatBadgeTooltip(badge: ZenkoVaultBadge): string {
  const verb =
    badge.actionLabel ??
    (badge.change === 'added' ? 'saved' : badge.change === 'updated' ? 'updated' : 'used')
  const mode = badge.change === 'existing' ? 'Used' : 'Updated'
  return `${mode} Zenko ${badge.prefix} (${verb}): ${badge.label}`
}

function formatBadgeActionCue(badge: ZenkoVaultBadge): string {
  if (badge.change === 'existing') return ''
  const cue = badge.actionLabel ?? (badge.change === 'added' ? 'saved' : 'updated')
  if (badge.label.split('_').join('-').toLowerCase() === cue.split('_').join('-').toLowerCase()) {
    return ''
  }
  return cue
}

const SKILL_PILL_CLASS: Record<
  Exclude<SkillBadgeStyle, 'hidden' | 'aui_memory_chips' | 'chatcn_memory_chip' | 'segmented_tag'>,
  string
> = {
  pill_glow:
    'inline-flex w-fit cursor-pointer items-center gap-1.5 rounded-full border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] px-2.5 py-0.5 text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60',
  minimal_outline:
    'inline-flex w-fit cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-transparent px-2.5 py-0.5 text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/45 hover:text-[var(--fg)]',
  accent_solid:
    'inline-flex w-fit cursor-pointer items-center gap-1.5 rounded-full bg-[var(--accent)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90',
  compact_chip:
    'inline-flex w-fit cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/45 hover:text-[var(--fg)]',
}

function resolveBadgesList(
  badges: readonly ZenkoVaultBadge[] | undefined,
  skills: readonly string[],
  chips: readonly MemoryChip[],
): readonly ZenkoVaultBadge[] {
  if (badges && badges.length > 0) return badges
  if (chips.length > 0) {
    return chips.map((c, idx) => {
      const colonIdx = c.text.indexOf(':')
      const rawPrefix = colonIdx > 0 ? c.text.slice(0, colonIdx).trim().toLowerCase() : 'memory'
      const label = colonIdx > 0 ? c.text.slice(colonIdx + 1).trim() : c.text
      const kind: ZenkoVaultBadgeKind = PREFIX_TO_BADGE_KIND[rawPrefix] ?? 'memory'
      return { id: c.id || `chip-${idx}`, kind, prefix: rawPrefix, label: label || c.text, change: c.change }
    })
  }
  return skills.map((s, idx) => ({
    id: `skill-${idx}`,
    kind: 'skill' as const,
    prefix: 'skill',
    label: s,
    change: 'existing' as const,
    actionLabel: 'used',
  }))
}

function buildVaultChipsHeading(badges: readonly ZenkoVaultBadge[]): string {
  const updatedCount = badges.filter((b) => b.change !== 'existing').length
  const usedCount = badges.length - updatedCount
  if (updatedCount > 0 && usedCount > 0) return `${updatedCount} updated · ${usedCount} used`
  if (updatedCount > 0) return updatedCount === 1 ? '1 updated' : `${updatedCount} updated`
  return usedCount === 1 ? '1 used' : `${usedCount} used`
}

/** 4. Zenko Cognitive Pillar Badges (skills, workflows, graph, loops, host, memory & vault — used vs updated) */
export function SkillAndMemoryBadges({
  style = 'aui_memory_chips',
  chips,
  skills,
  badges,
  inline = false,
  kindFilter = 'all',
  chromeClass,
  onToggleSteps,
}: {
  style?: SkillBadgeStyle | 'compact_pills' | 'minimal_text' | 'inherit'
  chips: readonly MemoryChip[]
  skills: readonly string[]
  badges?: readonly ZenkoVaultBadge[]
  inline?: boolean
  kindFilter?: 'all' | 'skills' | 'memory'
  chromeClass?: string
  onToggleSteps?: () => void
}) {
  if (style === 'hidden') return null

  const allResolved = resolveBadgesList(badges, skills, chips)
  const resolved =
    kindFilter === 'skills'
      ? allResolved.filter((b) => b.kind === 'skill')
      : kindFilter === 'memory'
        ? allResolved.filter((b) => b.kind !== 'skill')
        : allResolved
  if (resolved.length === 0) return null

  const normalizedStyle: SkillBadgeStyle =
    style === 'compact_pills'
      ? 'compact_chip'
      : style === 'minimal_text'
        ? 'minimal_outline'
        : style === 'inherit'
          ? 'aui_memory_chips'
          : style

  const visible = resolved.slice(0, MAX_VISIBLE_VAULT_BADGES)
  const hiddenBadges = resolved.slice(MAX_VISIBLE_VAULT_BADGES)
  const overflowCount = hiddenBadges.length
  const overflowTooltip =
    overflowCount > 0
      ? hiddenBadges.map((b) => `${b.prefix}: ${b.label}`).join(' · ')
      : ''

  if (style === 'minimal_text') {
    return (
      <div
        className={cn(
          inline ? 'inline-flex flex-wrap items-center gap-2' : 'mb-2 flex flex-wrap items-center gap-2',
          chromeClass,
        )}
      >
        {visible.map((badge) => (
          <ZenkoTooltip key={badge.id} label={formatBadgeTooltip(badge)} side="top">
            <button
              type="button"
              onClick={onToggleSteps}
              className="inline-flex cursor-pointer items-center gap-1 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <span className="opacity-70">{badge.prefix}:</span>
              <span className="max-w-[150px] truncate text-[var(--fg)]/85">{badge.label}</span>
            </button>
          </ZenkoTooltip>
        ))}
      </div>
    )
  }

  if (normalizedStyle === 'chatcn_memory_chip') {
    return (
      <div className={cn(inline ? 'inline-flex flex-wrap items-center' : 'mb-2', chromeClass)}>
        <ChatCnMemoryChip
          compact={inline}
          entries={resolved.map((b) => ({
            id: b.id,
            label: b.label,
            kind: b.kind,
            detail: formatBadgeTooltip(b),
          }))}
          onInspect={onToggleSteps ? () => onToggleSteps() : undefined}
        />
      </div>
    )
  }

  if (normalizedStyle === 'aui_memory_chips') {
    const visibleChips: MemoryChip[] = visible.map((b, idx) => {
      const base = chips[idx]
      const cue = formatBadgeActionCue(b)
      return {
        id: b.id,
        text: cue ? `${b.prefix}: ${b.label} · ${cue}` : `${b.prefix}: ${b.label}`,
        change: b.change,
        tooltip: base?.tooltip ?? formatBadgeTooltip(b),
      }
    })
    return (
      <div
        className={cn(inline ? 'inline-flex flex-wrap items-center gap-1.5' : 'mb-2', chromeClass)}
        onClick={onToggleSteps}
      >
        <MemoryChips
          compact
          label={inline ? (kindFilter === 'skills' ? 'skills' : 'zenko') : buildVaultChipsHeading(resolved)}
          chips={visibleChips}
          className={cn(onToggleSteps && 'cursor-pointer')}
        />
        {overflowCount > 0 && (
          <ZenkoTooltip label={overflowTooltip} side="top">
            <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              +{overflowCount}
            </span>
          </ZenkoTooltip>
        )}
      </div>
    )
  }

  const containerClass = inline
    ? 'inline-flex flex-wrap items-center gap-1.5'
    : 'mb-2 flex flex-wrap items-center gap-1.5'

  if (normalizedStyle === 'segmented_tag') {
    return (
      <div className={containerClass}>
        {visible.map((badge) => {
          const Icon = resolveVaultBadgeIcon(badge)
          const hint = formatBadgeTooltip(badge)
          const cue = formatBadgeActionCue(badge)
          const isUpdated = badge.change !== 'existing'
          return (
            <ZenkoTooltip key={badge.id} label={hint} side="top">
              <button
                type="button"
                onClick={onToggleSteps}
                aria-label={hint}
                className={cn(
                  'inline-flex w-fit cursor-pointer items-center overflow-hidden rounded-md border bg-[var(--surface)]/80 font-mono text-[10.5px] transition-colors hover:border-[var(--accent)]/55',
                  isUpdated ? 'border-[var(--accent)]/45' : 'border-[var(--border)]',
                  chromeClass,
                )}
              >
                <span
                  className={cn(
                    'inline-flex items-center gap-1 border-r px-1.5 py-0.5 text-[9.5px] font-semibold tracking-wider uppercase',
                    isUpdated
                      ? 'border-[var(--accent)]/30 bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]',
                  )}
                >
                  <Icon size={10.5} />
                  <span>{badge.prefix}</span>
                </span>
                <span className="max-w-[160px] truncate px-2 py-0.5 text-[var(--fg)]/90">
                  {badge.label}
                </span>
                {cue && (
                  <span className="border-l border-[var(--border)]/70 px-1.5 py-0.5 text-[9.5px] text-[var(--accent)]">
                    {cue}
                  </span>
                )}
              </button>
            </ZenkoTooltip>
          )
        })}
        {overflowCount > 0 && (
          <ZenkoTooltip label={overflowTooltip} side="top">
            <button
              type="button"
              onClick={onToggleSteps}
              aria-label={`Show ${overflowCount} more Zenko pillars`}
              className="inline-flex cursor-pointer items-center rounded-md border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
            >
              +{overflowCount}
            </button>
          </ZenkoTooltip>
        )}
      </div>
    )
  }

  const pillClass = SKILL_PILL_CLASS[normalizedStyle] || SKILL_PILL_CLASS.pill_glow

  return (
    <div className={containerClass}>
      {visible.map((badge) => {
        const Icon = badge.prefix === 'wiki' ? BookOpen : VAULT_BADGE_ICONS[badge.kind]
        const hint = formatBadgeTooltip(badge)
        const cue = formatBadgeActionCue(badge)
        const isUpdated = badge.change !== 'existing'
        const iconColor =
          normalizedStyle === 'accent_solid'
            ? 'var(--primary-fg)'
            : isUpdated
              ? 'var(--accent)'
              : 'var(--muted)'
        return (
          <ZenkoTooltip key={badge.id} label={hint} side="top">
            <button
              type="button"
              onClick={onToggleSteps}
              aria-label={hint}
              className={cn(
                pillClass,
                isUpdated &&
                  normalizedStyle !== 'accent_solid' &&
                  'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_11%,var(--surface))] text-[var(--fg)]',
                chromeClass,
              )}
            >
              <Icon size={11.5} style={{ color: iconColor }} />
              <span className="font-medium opacity-80">{badge.prefix}</span>
              <span className="opacity-50">·</span>
              <span className="max-w-[160px] truncate font-mono text-[10.5px]">{badge.label}</span>
              {cue && (
                <span
                  className={cn(
                    'font-mono text-[9.5px]',
                    style === 'accent_solid' ? 'opacity-90' : 'text-[var(--accent)]',
                  )}
                >
                  ({cue})
                </span>
              )}
              {style !== 'compact_chip' && <ArrowUpRight size={11} className="opacity-60" />}
            </button>
          </ZenkoTooltip>
        )
      })}
      {overflowCount > 0 && (
        <ZenkoTooltip label={overflowTooltip} side="top">
          <button
            type="button"
            onClick={onToggleSteps}
            aria-label={`Show ${overflowCount} more Zenko pillars`}
            className={pillClass}
          >
            <span className="font-mono text-[10.5px]">+{overflowCount}</span>
          </button>
        </ZenkoTooltip>
      )}
    </div>
  )
}

/** 5. Source Citations Renderer (BeUI Sources | KokonutUI Monogram Citations | Minimal Pills) */
export function CitationsDisplay({
  citations,
  style = 'beui_citations',
  chromeClass,
}: {
  citations: CitationItem[]
  style?: CitationsStyle
  chromeClass?: string
}) {
  if (citations.length === 0) return null

  const wrap = (node: ReactNode) =>
    chromeClass ? (
      <div className={cn('inline-flex max-w-full', chromeClass)}>{node}</div>
    ) : (
      node
    )

  if (style === 'chatcn_source_document') {
    return wrap(
      <ChatCnSourceDocument
        sources={citations.map((c) => ({
          id: c.id,
          title: typeof c.title === 'string' ? c.title : c.url || c.id,
          url: c.url,
          domain: typeof c.domain === 'string' ? c.domain : undefined,
          excerpt: typeof (c as { excerpt?: unknown }).excerpt === 'string' ? (c as { excerpt?: string }).excerpt : undefined,
        }))}
      />,
    )
  }

  if (style === 'uistacks_citation_row') {
    return wrap(
      <UiStacksCitationRow
        sources={citations.map((c) => {
          const domainStr = typeof c.domain === 'string' ? c.domain : ''
          const titleStr = typeof c.title === 'string' ? c.title : domainStr || c.url || c.id
          return {
            id: c.id,
            title: titleStr,
            domain: domainStr || c.url || 'source',
            href: safeHref(c.url),
          }
        })}
      />,
    )
  }

  if (style === 'kokonut_citations') {
    return wrap(
      <KokonutAICitations
        sources={citations.map((c) => {
          const domainStr = typeof c.domain === 'string' ? c.domain : undefined
          const titleStr = typeof c.title === 'string' ? c.title : domainStr || c.url || c.id
          return {
            id: c.id,
            title: titleStr,
            url: c.url || (domainStr ? `https://${domainStr}` : '#'),
            site: domainStr,
          }
        })}
      />,
    )
  }

  if (style === 'minimal_pills') {
    return (
      <div className={cn('inline-flex flex-wrap items-center gap-1.5', chromeClass)}>
        {citations.map((c) => (
          <a
            key={c.id}
            href={c.url || '#'}
            target="_blank"
            rel="noopener noreferrer"
            className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/70 px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
          >
            <SiteFavicon url={c.url} domain={typeof c.domain === 'string' ? c.domain : undefined} size={13} />
            <span className="max-w-[140px] truncate">{c.domain || c.title}</span>
          </a>
        ))}
      </div>
    )
  }

  return wrap(<Citations citations={citations} className="w-auto" />)
}

/** 5b. Assistant Message Actions Bar (Copy + Retry + inline Citations + tok · cached) */
export function AssistantMessageFooter({
  style = 'aui_message_actions',
  citationsStyle = 'beui_citations',
  chromeClass,
  citationsChromeClass,
  text,
  citations,
  extraActions,
  tokenMeta,
  onRegenerate,
  onToggleSteps,
}: {
  style?: MessageActionsStyle
  citationsStyle?: CitationsStyle
  chromeClass?: string
  citationsChromeClass?: string
  text: string
  citations: CitationItem[]
  extraActions?: ReactNode
  tokenMeta?: ReactNode
  onRegenerate?: () => void
  onToggleSteps?: () => void
}) {
  const [copied, setCopied] = useState(false)
  const [regenerating, setRegenerating] = useState(false)

  const handleCopy = () => {
    navigator.clipboard?.writeText(text).catch(() => {})
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }

  const handleRegenerate = () => {
    if (!onRegenerate) return
    setRegenerating(true)
    onRegenerate()
    window.setTimeout(() => setRegenerating(false), 900)
  }

  if (style === 'minimal') {
    return (
      <div
        className={cn(
          'mt-2.5 flex flex-wrap items-center gap-3 text-[11.5px] text-[var(--muted)]/80',
          chromeClass,
        )}
      >
        <button
          type="button"
          onClick={handleCopy}
          className="inline-flex cursor-pointer items-center gap-1 hover:text-[var(--fg)]"
        >
          {copied ? <Check size={13} style={{ color: 'var(--accent)' }} /> : <Copy size={13} />}
          {copied ? 'Copied' : 'Copy'}
        </button>
        {onRegenerate && (
          <button
            type="button"
            onClick={handleRegenerate}
            className="inline-flex cursor-pointer items-center gap-1 hover:text-[var(--fg)]"
          >
            <RotateCcw size={12.5} className={cn(regenerating && 'animate-spin')} />
            Retry
          </button>
        )}
        {extraActions}
        <CitationsDisplay
          citations={citations}
          style={citationsStyle}
          chromeClass={citationsChromeClass}
        />
        {tokenMeta}
      </div>
    )
  }

  return (
    <div className={cn('mt-2 flex flex-wrap items-center gap-2.5', chromeClass)}>
      <MessageActions
        copied={copied}
        regenerating={regenerating}
        onCopy={handleCopy}
        onRegenerate={onRegenerate ? handleRegenerate : undefined}
        onMore={onToggleSteps}
      />
      {extraActions}
      <CitationsDisplay
        citations={citations}
        style={citationsStyle}
        chromeClass={citationsChromeClass}
      />
      {tokenMeta}
    </div>
  )
}

/** 6. HITL Permission Grant Card (PermissionGrant default | BeUI ToolApproval | EaseUI ToolApproval | Compact Card) */
export function ApprovalElement({
  approval,
  style = 'aui_permission_grant',
  onResolve,
}: {
  approval: ApprovalRecord
  style?: ComponentSlots['chat_page']['approval_style']
  onResolve: (id: string, decision: 'approve' | 'deny' | 'always_allow') => void
}) {
  const [scope, setScope] = useState<GrantScope | 'pending'>('pending')
  const [easeStatus, setEaseStatus] = useState<'pending' | 'approved' | 'denied'>('pending')
  const [kokoState, setKokoState] = useState<
    'approval-requested' | 'approval-responded' | 'output-denied'
  >('approval-requested')

  if (style === 'beautifului_approval_card') {
    const cmdOrArgs =
      extractJsonField(approval.args_preview, ['command', 'cmd', 'path', 'url']) ||
      approval.args_preview ||
      '{}'
    return (
      <BeautifulUiApprovalCard
        title={`Allow ${approval.tool_name}?`}
        description="Review the requested tool action before execution."
        toolName={approval.tool_name}
        command={cmdOrArgs}
        status="pending"
        onApprove={() => onResolve(approval.id, 'approve')}
        onAlwaysAllow={() => onResolve(approval.id, 'always_allow')}
        onReject={() => onResolve(approval.id, 'deny')}
      />
    )
  }

  if (style === 'uistacks_approval_request') {
    const cmdOrArgs =
      extractJsonField(approval.args_preview, ['command', 'cmd', 'path', 'url']) ||
      approval.args_preview ||
      '{}'
    return (
      <UiStacksApprovalRequest
        overline="Zenko policy guard"
        title={`Allow ${approval.tool_name}?`}
        description="Review the requested tool action before execution. Decision syncs live with Telegram."
        warning={
          approval.risk === 'dangerous'
            ? 'This action may modify workspace state or run an elevated shell command.'
            : undefined
        }
        risk={approval.risk === 'dangerous' ? 'high' : 'low'}
        details={[
          { label: 'Tool', value: approval.tool_name, mono: true },
          { label: 'Arguments', value: cmdOrArgs, mono: true },
        ]}
        onApprove={(chosenScope) =>
          onResolve(approval.id, chosenScope === 'always' ? 'always_allow' : 'approve')
        }
        onDeny={() => onResolve(approval.id, 'deny')}
      />
    )
  }

  if (style === 'kokonut_approval') {
    const cmdOrArgs =
      extractJsonField(approval.args_preview, ['command', 'cmd']) || approval.args_preview || '{}'
    return (
      <KokonutAIToolApproval
        calls={[
          {
            id: approval.id,
            tool: approval.tool_name,
            title: `Allow ${approval.tool_name}`,
            input: cmdOrArgs,
            reason: `Risk: ${approval.risk} · Synced live with Zenko policy guard`,
            destructive: approval.risk === 'dangerous',
            state: kokoState,
          },
        ]}
        onRespond={(_id, approved, always) => {
          setKokoState(approved ? 'approval-responded' : 'output-denied')
          onResolve(approval.id, !approved ? 'deny' : always ? 'always_allow' : 'approve')
        }}
      />
    )
  }

  if (style === 'easeui_approval') {
    return (
      <div className="flex flex-col gap-1.5">
        <EaseToolApproval
          title={`Allow ${approval.tool_name} (${approval.risk} risk)`}
          description={approval.args_preview || '{}'}
          status={easeStatus}
          onApprove={() => {
            setEaseStatus('approved')
            onResolve(approval.id, 'approve')
          }}
          onDeny={() => {
            setEaseStatus('denied')
            onResolve(approval.id, 'deny')
          }}
        />
        {easeStatus === 'pending' && (
          <div className="flex justify-end">
            <button
              type="button"
              onClick={() => {
                setEaseStatus('approved')
                onResolve(approval.id, 'always_allow')
              }}
              className="cursor-pointer font-mono text-[11px] text-[var(--muted)] transition-colors hover:text-[var(--accent)]"
            >
              Always allow {approval.tool_name} in this session
            </button>
          </div>
        )}
      </div>
    )
  }

  if (style === 'aui_permission_grant') {
    const parsed = parsePermissionGrantProps(approval)
    return (
      <PermissionGrant
        capability={parsed.capability}
        requester={parsed.requester}
        reach={parsed.reach}
        scope={scope}
        onGrant={(chosen) => {
          setScope(chosen)
          const DECISION_MAP: Record<GrantScope, 'approve' | 'always_allow' | 'deny'> = {
            session: 'approve',
            always: 'always_allow',
            denied: 'deny',
          }
          onResolve(approval.id, DECISION_MAP[chosen])
        }}
      />
    )
  }

  if (style === 'beui_approval') {
    return (
      <ToolApproval
        tool={approval.tool_name}
        title={`Allow ${approval.tool_name} to run?`}
        description={`Risk: ${approval.risk} · Approval synced live with Telegram`}
        status="pending"
        defaultOpen={true}
        parameters={[
          { id: 'risk', label: 'Risk Level', value: approval.risk },
          {
            id: 'args',
            label: 'Arguments',
            value: <ToolApprovalCode code={approval.args_preview || '{}'} language="json" />,
          },
        ]}
        onApprove={() => onResolve(approval.id, 'approve')}
        onAlwaysAllow={() => onResolve(approval.id, 'always_allow')}
        onDeny={() => onResolve(approval.id, 'deny')}
      />
    )
  }

  return (
    <div
      className="zenko-aui-paper rounded-[var(--radius)] border p-4"
      style={{
        borderColor: 'color-mix(in srgb, var(--accent) 48%, var(--border))',
        backgroundColor: 'color-mix(in srgb, var(--accent) 7%, var(--card))',
      }}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-[13.5px] font-semibold">
          <ShieldAlert size={15} style={{ color: 'var(--accent)' }} />
          <span>Approval Required</span>
          <code className="rounded bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[12px]">
            {approval.tool_name}
          </code>
        </div>
        <span className="rounded-full border border-[var(--border)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]">
          {approval.risk}
        </span>
      </div>
      <pre className="mb-3 overflow-x-auto rounded-lg bg-[var(--bg)] p-2.5 font-mono text-[12px] text-[var(--muted)]">
        {approval.args_preview}
      </pre>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => onResolve(approval.id, 'approve')}
          className="z-btn z-btn-primary z-btn-sm"
        >
          Approve
        </button>
        <button
          type="button"
          onClick={() => onResolve(approval.id, 'always_allow')}
          className="z-btn z-btn-secondary z-btn-sm"
        >
          Always Allow
        </button>
        <button
          type="button"
          onClick={() => onResolve(approval.id, 'deny')}
          className="z-btn z-btn-danger z-btn-sm"
        >
          Deny
        </button>
      </div>
    </div>
  )
}

/** 7. Markdown Code Block Element (CodeRunner | ChatCN Rich Artifacts/GenUI/Code/Snippet | Kobra | EaseUI | RareUI | Minimal | Bordered) */
const GENUI_FENCE_TYPE_MAP: Readonly<Record<string, string>> = {
  'chatcn-genui': '',
  genui: '',
  commit: 'commit',
  'commit-card': 'commit',
  'test-results': 'test_results',
  'package-info': 'package',
  'schema-display': 'schema',
  schema: 'schema',
  'deploy-status': 'deploy',
  deploy: 'deploy',
  'document-viewer': 'document',
}

const GENUI_ARTIFACT_KEY_MAP: Readonly<Record<string, 'commit' | 'tests' | 'package' | 'schema' | 'deploy' | 'genui'>> = {
  commit: 'commit',
  'commit-card': 'commit',
  'test-results': 'tests',
  test_results: 'tests',
  'package-info': 'package',
  package: 'package',
  'schema-display': 'schema',
  schema: 'schema',
  'deploy-status': 'deploy',
  deploy: 'deploy',
  'document-viewer': 'genui',
  document: 'genui',
  'chatcn-genui': 'genui',
  genui: 'genui',
}

export function MarkdownCodeBlock({
  children,
  className,
  style = 'aui_code_runner',
  richBlocksStyle = 'chatcn_rich',
  chatSlot,
}: {
  children: ReactNode
  className?: string
  style?: CodeBlockStyle
  richBlocksStyle?: NonNullable<ComponentSlots['chat_page']['rich_blocks_style']>
  chatSlot?: ComponentSlots['chat_page']
}) {
  const [copied, setCopied] = useState(false)
  const raw = String(children).endsWith('\n') ? String(children).slice(0, -1) : String(children)
  const lang = className?.startsWith('language-') ? className.slice('language-'.length) : 'code'
  const langLower = lang.toLowerCase()

  const effectiveSlot: ComponentSlots['chat_page'] | undefined = chatSlot
    ? chatSlot
    : ({ rich_blocks_style: richBlocksStyle } as ComponentSlots['chat_page'])

  const wrapArtifact = (artifactKey: string, mode: string, node: ReactNode) => {
    const chrome = resolveComponentChrome(effectiveSlot, `artifact_${artifactKey}`, {
      padIfStyled: mode === 'compact' ? 'p-1.5' : 'p-2',
      radiusClass: 'rounded-[var(--radius)]',
    })
    return (
      <div
        className={cn(
          'my-3 min-w-0',
          mode === 'compact' && 'scale-[0.98] origin-top-left opacity-95',
          chrome,
        )}
      >
        {node}
      </div>
    )
  }

  if (langLower === 'math' || langLower === 'latex' || langLower === 'tex') {
    const mode = resolveArtifactDisplayStyle(effectiveSlot, 'math')
    if (mode === 'hidden') return null
    if (mode !== 'raw') return wrapArtifact('math', mode, <ChatCnMath expression={raw} />)
  }
  if (langLower === 'mermaid') {
    const mode = resolveArtifactDisplayStyle(effectiveSlot, 'mermaid')
    if (mode === 'hidden') return null
    if (mode !== 'raw') return wrapArtifact('mermaid', mode, <ChatCnMermaid code={raw} />)
  }
  if (langLower === 'ansi' || langLower === 'terminal' || langLower === 'console') {
    const mode = resolveArtifactDisplayStyle(effectiveSlot, 'ansi')
    if (mode === 'hidden') return null
    if (mode !== 'raw') return wrapArtifact('ansi', mode, <ChatCnTerminal output={raw} />)
  }
  if (langLower in GENUI_FENCE_TYPE_MAP) {
    try {
      const parsed = JSON.parse(raw)
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        const inferred = GENUI_FENCE_TYPE_MAP[langLower]
        const spec = inferred && !parsed.type ? { type: inferred, ...parsed } : parsed
        const artifactKey =
          GENUI_ARTIFACT_KEY_MAP[String(spec.type || '').toLowerCase()] ||
          GENUI_ARTIFACT_KEY_MAP[langLower] ||
          'genui'
        const mode = resolveArtifactDisplayStyle(effectiveSlot, artifactKey)
        if (mode === 'hidden') return null
        if (mode !== 'raw') return wrapArtifact(artifactKey, mode, <ChatCnGenUi spec={spec} />)
      }
    } catch {
      // Fallback to standard code block while streaming incomplete JSON
    }
  }
  if (langLower === 'json' && raw.length <= 8000) {
    const mode = resolveArtifactDisplayStyle(effectiveSlot, 'json')
    if (mode === 'hidden') return null
    if (mode !== 'raw') {
      try {
        const parsed = JSON.parse(raw)
        if (parsed && typeof parsed === 'object') {
          return wrapArtifact('json', mode, <ChatCnJsonViewer data={parsed} title="JSON" />)
        }
      } catch {
        // Fallback to code block for partial JSON while streaming
      }
    }
  }

  const codeChrome = resolveComponentChrome(effectiveSlot, 'code_blocks', {
    padIfStyled: 'p-1.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  const wrapCode = (node: ReactNode) =>
    codeChrome ? <div className={cn('my-3 min-w-0', codeChrome)}>{node}</div> : node

  if (style === 'chatcn_code_block') {
    return wrapCode(<ChatCnCodeBlock code={raw} language={lang === 'code' ? 'text' : lang} />)
  }

  if (style === 'chatcn_snippet') {
    const firstLine = raw.split('\n').find((l) => l.trim().length > 0) || raw
    return wrapCode(
      <ChatCnSnippet
        command={firstLine}
        label={lang === 'bash' || lang === 'sh' || lang === 'shell' ? undefined : lang}
      />,
    )
  }

  if (style === 'aimran_copy_cmd') {
    const firstLine = raw.split('\n').find((l) => l.trim().length > 0) || raw
    const isMultiLine = raw.includes('\n')
    return wrapCode(
      <div className="my-3 flex flex-col gap-2">
        <AimranCopyCommand
          command={isMultiLine ? firstLine : raw}
          copyValue={raw}
          prefix={lang === 'bash' || lang === 'sh' || lang === 'shell' ? '$' : '>'}
          accent="var(--accent)"
          fullWidth
        />
        {isMultiLine && (
          <pre className="zenko-thin-scroll overflow-x-auto rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 font-mono text-[12.5px] leading-relaxed text-[var(--fg)]">
            <code>{raw}</code>
          </pre>
        )}
      </div>,
    )
  }

  if (style === 'kobra_code') {
    return wrapCode(<KobraCodeBlock code={raw} language={lang === 'code' ? 'text' : lang} />)
  }

  if (style === 'easeui_code') {
    return wrapCode(
      <div className="my-3">
        <EaseCodeBlock code={raw} label={lang} />
      </div>,
    )
  }

  if (style === 'rareui_code') {
    return wrapCode(
      <div className="my-3">
        <RareCodeBlock
          code={raw}
          language={lang === 'code' ? 'text' : lang}
          accent={readThemeAccentHex()}
          showLineNumbers
        />
      </div>,
    )
  }

  if (style === 'aui_code_runner') {
    return wrapCode(
      <div className="my-3">
        <CodeRunner language={lang} code={raw} state="idle" output={[]} />
      </div>,
    )
  }

  const isMinimal = style === 'minimal_code'

  return (
    <div
      className={cn(
        'my-3 overflow-hidden',
        isMinimal
          ? 'border-t border-b border-[var(--border)]/65 bg-transparent'
          : 'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
      )}
    >
      <div
        className={cn(
          'flex items-center justify-between px-3 py-1.5 text-[11px] text-[var(--muted)]',
          !isMinimal && 'border-b border-[var(--border)]',
        )}
      >
        <span className="font-mono">{lang}</span>
        <button
          type="button"
          onClick={() => {
            navigator.clipboard?.writeText(raw).catch(() => {})
            setCopied(true)
            window.setTimeout(() => setCopied(false), 1600)
          }}
          className="inline-flex cursor-pointer items-center gap-1 text-[11px] text-[var(--muted)] hover:text-[var(--fg)]"
        >
          {copied ? <Check size={12} style={{ color: 'var(--accent)' }} /> : <Copy size={12} />}
          {copied ? 'Copied' : 'Copy'}
        </button>
      </div>
      <pre className="overflow-x-auto px-3.5 py-2.5 font-mono text-[12.5px] leading-relaxed text-[var(--fg)]">
        <code>{raw}</code>
      </pre>
    </div>
  )
}

/** 8. Markdown DataTable Wrapper (uses Assistant-UI sortable DataTable or EaseUI Table with resizable columns) */
export function MarkdownDataTable({
  children,
  tableStyle,
  chromeClass,
}: {
  children?: ReactNode
  tableStyle?: UiCustomization['surface']['table_style']
  chromeClass?: string
}) {
  const extracted = useMemo(() => extractMarkdownTableData(children), [children])
  if (!extracted) {
    return (
      <div className={cn('my-3 overflow-x-auto', chromeClass)}>
        <table className="w-full border-collapse text-[13px]">{children}</table>
      </div>
    )
  }
  if (tableStyle === 'chatcn_table') {
    return (
      <div className={cn('my-3 min-w-0', chromeClass)}>
        <ChatCnTable
          headers={extracted.columns.map((c) => c.label)}
          rows={extracted.rows.map((r) => extracted.columns.map((c) => String(r[c.key] ?? '')))}
        />
      </div>
    )
  }

  if (tableStyle === 'uistacks_streaming_table') {
    return (
      <div className={cn('my-3 min-w-0', chromeClass)}>
        <UiStacksStreamingTable
          columns={extracted.columns.map((c) => c.label)}
          rows={extracted.rows.map((r) => extracted.columns.map((c) => String(r[c.key] ?? '')))}
        />
      </div>
    )
  }

  return (
    <div className={cn('my-3.5 min-w-0', chromeClass)}>
      <DataTable
        columns={extracted.columns}
        rows={extracted.rows}
        tableStyle={tableStyle}
      />
    </div>
  )
}

/** 9. Turn Error State Renderer (Assistant-UI Error Card | EaseUI Stripe Alert | BeUI Alert | Compact Strip | Minimal Inline) */
export function ErrorStateDisplay({
  style = 'aui_error_card',
  title,
  detail,
  retrying,
  onRetry,
}: {
  style?: ErrorStateStyle
  title: string
  detail: string
  retrying: boolean
  onRetry: () => void
}) {
  const retryButton = (
    <button
      type="button"
      onClick={onRetry}
      disabled={retrying}
      className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--destructive)]/35 bg-[color-mix(in_srgb,var(--destructive)_10%,transparent)] px-3 py-1 text-[11.5px] font-medium text-[var(--destructive)] transition-colors hover:bg-[color-mix(in_srgb,var(--destructive)_18%,transparent)] disabled:opacity-60"
    >
      <RefreshCw size={11.5} className={cn(retrying && 'animate-spin')} />
      <span>{retrying ? 'Retrying…' : 'Retry'}</span>
    </button>
  )

  const RENDERERS: Record<ErrorStateStyle, () => ReactNode> = {
    aui_error_card: () => (
      <ErrorState title={title} detail={detail} retrying={retrying} onRetry={onRetry} />
    ),
    chatcn_notice_cards: () => {
      const hay = `${title} ${detail}`.toLowerCase()
      if (hay.includes('429') || hay.includes('rate limit') || hay.includes('quota') || hay.includes('too many requests')) {
        return <ChatCnRateLimitBanner title={title} detail={detail} onRetry={onRetry} />
      }
      if (hay.includes('policy') || hay.includes('safety') || hay.includes('guard') || hay.includes('blocked') || hay.includes('denied')) {
        return (
          <ChatCnSafetyNotice
            title={title}
            description={detail}
            actionLabel={retrying ? 'Retrying…' : 'Retry'}
            onAction={onRetry}
          />
        )
      }
      return (
        <ChatCnSystemNotice
          title={title}
          message={detail}
          tone="warning"
          actionLabel={retrying ? 'Retrying…' : 'Retry'}
          onAction={onRetry}
        />
      )
    },
    easeui_alert: () => (
      <EaseAlert variant="destructive">
        <div className="flex flex-1 flex-wrap items-center justify-between gap-2.5">
          <div className="min-w-0 flex-1">
            <EaseAlertTitle>{title}</EaseAlertTitle>
            <EaseAlertDescription>{detail}</EaseAlertDescription>
          </div>
          {retryButton}
        </div>
      </EaseAlert>
    ),
    beui_alert: () => (
      <Alert variant="destructive">
        <AlertIcon />
        <AlertContent>
          <AlertTitle>{title}</AlertTitle>
          <AlertDescription>{detail}</AlertDescription>
          <AlertAction>{retryButton}</AlertAction>
        </AlertContent>
      </Alert>
    ),
    compact_bar: () => (
      <div
        role="alert"
        className="zenko-aui-paper flex flex-wrap items-center gap-2.5 rounded-[var(--radius-sm)] border border-[color-mix(in_srgb,var(--destructive)_32%,var(--border))] bg-[var(--surface)] px-3.5 py-2 text-[12.5px]"
      >
        <CircleAlert size={14} className="shrink-0 text-[var(--destructive)]" />
        <span className="font-medium text-[var(--fg)]">{title}</span>
        <span className="min-w-0 flex-1 truncate text-[12px] text-[var(--muted)]">{detail}</span>
        {retryButton}
      </div>
    ),
    minimal_text: () => (
      <div
        role="alert"
        className="flex flex-wrap items-baseline gap-x-2.5 gap-y-1 border-l-2 border-[var(--destructive)] pl-3 text-[12.5px]"
      >
        <span className="font-medium text-[var(--destructive)]">{title}</span>
        <span className="text-[12px] text-[var(--muted)]">{detail}</span>
        <button
          type="button"
          onClick={onRetry}
          disabled={retrying}
          className="inline-flex cursor-pointer items-center gap-1 font-mono text-[11.5px] font-medium text-[var(--accent)] hover:underline disabled:opacity-60"
        >
          <RefreshCw size={11} className={cn(retrying && 'animate-spin')} />
          {retrying ? 'Retrying…' : 'Retry'}
        </button>
      </div>
    ),
  }

  return <>{(RENDERERS[style] || RENDERERS.aui_error_card)()}</>
}

/** 10. User-Stopped Run Renderer (Assistant-UI StoppedRun | Compact Banner | Accent Left Rail | Minimal Notice) */
export function StoppedRunDisplay({
  style = 'aui_stopped_run',
  words,
  reason,
  onContinue,
  onDiscard,
}: {
  style?: StoppedRunStyle
  words: readonly string[]
  reason: string
  onContinue?: () => void
  onDiscard?: () => void
}) {
  const partialText = words.length > 0 ? words.join(' ') : ''

  const RENDERERS: Record<StoppedRunStyle, () => ReactNode> = {
    aui_stopped_run: () => (
      <StoppedRun
        words={words}
        reason={reason}
        onContinue={onContinue}
        onDiscard={onDiscard}
      />
    ),
    compact_banner: () => (
      <div className="zenko-aui-paper flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5">
        {partialText && (
          <p className="truncate text-[12.5px] text-[var(--muted)]">{partialText}</p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <span className="inline-flex items-center gap-1.5 font-mono text-[11px] text-[var(--fg)]">
            <Square size={10} className="fill-current text-[var(--accent)]" />
            {reason}
          </span>
          <div className="ms-auto flex items-center gap-1.5">
            {onContinue && (
              <button type="button" onClick={onContinue} className="z-btn z-btn-primary z-btn-sm">
                Continue <ArrowRight size={12} />
              </button>
            )}
            {onDiscard && (
              <button type="button" onClick={onDiscard} className="z-btn z-btn-ghost z-btn-sm">
                Discard
              </button>
            )}
          </div>
        </div>
      </div>
    ),
    accent_rail: () => (
      <div className="flex flex-col gap-2 border-l-2 border-[var(--accent)] pl-3.5">
        {partialText && (
          <p className="text-[13px] leading-relaxed text-[var(--fg)]/80">{partialText}</p>
        )}
        <div className="flex flex-wrap items-center gap-3 text-[11.5px]">
          <span className="inline-flex items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
            <Square size={9} className="fill-current text-[var(--accent)]" />
            {reason}
          </span>
          {onContinue && (
            <button
              type="button"
              onClick={onContinue}
              className="inline-flex cursor-pointer items-center gap-1 font-medium text-[var(--accent)] hover:underline"
            >
              Continue <ArrowRight size={11.5} />
            </button>
          )}
          {onDiscard && (
            <button
              type="button"
              onClick={onDiscard}
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              Discard
            </button>
          )}
        </div>
      </div>
    ),
    minimal_notice: () => (
      <div className="flex flex-wrap items-center gap-2.5 text-[12px] text-[var(--muted)]">
        <Square size={9} className="fill-current text-[var(--accent)]" />
        <span className="font-mono text-[11px]">{reason}</span>
        {onContinue && (
          <button
            type="button"
            onClick={onContinue}
            className="ms-auto inline-flex cursor-pointer items-center gap-1 font-medium text-[var(--fg)] hover:text-[var(--accent)]"
          >
            Continue <ArrowRight size={11.5} />
          </button>
        )}
        {onDiscard && (
          <button
            type="button"
            onClick={onDiscard}
            className={cn(
              'cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]',
              !onContinue && 'ms-auto',
            )}
          >
            Discard
          </button>
        )}
      </div>
    ),
  }

  return <>{(RENDERERS[style] || RENDERERS.aui_stopped_run)()}</>
}

/** 11. Workspace File Tree Renderer (Assistant-UI FileTree | Compact Path List | Minimal Flat | Framed Explorer) */
export function FileTreeDisplay({
  style = 'aui_file_tree',
  title,
  nodes,
  visibleCount,
  totalAdditions,
  totalDeletions,
}: {
  style?: FileTreeStyle
  title?: string
  nodes: readonly FileTreeNode[]
  visibleCount: number
  totalAdditions: number
  totalDeletions: number
}) {
  const shown = nodes.slice(0, visibleCount)
  const files = shown.filter((n) => n.kind === 'file')
  const hasStats = totalAdditions > 0 || totalDeletions > 0
  const heading =
    title ?? (hasStats ? `${files.length} files changed` : `${files.length} files`)

  const statsNode = hasStats ? (
    <span className="font-mono text-[11px] tabular-nums">
      <span className="text-[var(--success)]">+{totalAdditions}</span>{' '}
      <span className="text-[var(--destructive)]">−{totalDeletions}</span>
    </span>
  ) : (
    <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
      {shown.length} entries
    </span>
  )

  const RENDERERS: Record<FileTreeStyle, () => ReactNode> = {
    aui_file_tree: () => (
      <FileTree
        title={title}
        nodes={nodes}
        visibleCount={visibleCount}
        totalAdditions={totalAdditions}
        totalDeletions={totalDeletions}
      />
    ),
    compact_list: () => (
      <div className="zenko-aui-paper flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2.5">
        <div className="flex items-center justify-between gap-2 text-[11.5px]">
          <span className="font-medium text-[var(--fg)]">{heading}</span>
          {statsNode}
        </div>
        <div className="flex flex-col gap-0.5 font-mono text-[11.5px]">
          {(files.length > 0 ? files : shown).map((node) => (
            <div
              key={node.path}
              className="flex items-center justify-between gap-2 rounded px-1.5 py-0.5 hover:bg-[var(--card)]/70"
            >
              <span className="truncate text-[var(--fg)]/85">{node.path}</span>
              {(node.additions || node.deletions) && (
                <span className="shrink-0 tabular-nums text-[10.5px]">
                  {node.additions ? (
                    <span className="text-[var(--success)]">+{node.additions}</span>
                  ) : null}{' '}
                  {node.deletions ? (
                    <span className="text-[var(--destructive)]">−{node.deletions}</span>
                  ) : null}
                </span>
              )}
            </div>
          ))}
        </div>
      </div>
    ),
    minimal_flat: () => (
      <div className="flex flex-col gap-1 border-l-2 border-[var(--border)] pl-3 text-[12.5px]">
        <div className="flex items-center justify-between gap-2">
          <span className="font-medium text-[var(--fg)]">{heading}</span>
          {statsNode}
        </div>
        {shown.map((node) => (
          <div
            key={node.path}
            className="flex items-center gap-1.5 py-0.5 text-[12px]"
            style={{ paddingInlineStart: `${node.depth * 0.75}rem` }}
          >
            {node.kind === 'folder' ? (
              <FolderIcon size={12.5} className="shrink-0 text-[var(--muted)]" />
            ) : (
              <FileIcon size={12.5} className="shrink-0 text-[var(--accent)]" />
            )}
            <span
              className={cn(
                'min-w-0 flex-1 truncate font-mono',
                node.kind === 'folder' ? 'text-[var(--muted)]' : 'text-[var(--fg)]/90',
              )}
            >
              {node.name}
            </span>
            {(node.additions || node.deletions) && (
              <span className="shrink-0 font-mono text-[10.5px] tabular-nums">
                {node.additions ? (
                  <span className="text-[var(--success)]">+{node.additions}</span>
                ) : null}{' '}
                {node.deletions ? (
                  <span className="text-[var(--destructive)]">−{node.deletions}</span>
                ) : null}
              </span>
            )}
          </div>
        ))}
      </div>
    ),
    bordered_panel: () => (
      <div className="overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]">
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)] px-3.5 py-2 text-[12px]">
          <span className="inline-flex items-center gap-1.5 font-medium text-[var(--fg)]">
            <FolderIcon size={13} className="text-[var(--accent)]" />
            {heading}
          </span>
          {statsNode}
        </div>
        <div className="flex flex-col p-2">
          {shown.map((node) => (
            <div
              key={node.path}
              className="flex items-center gap-2 rounded-md px-2 py-1 text-[12.5px] hover:bg-[var(--surface)]"
              style={{ paddingInlineStart: `${0.5 + node.depth * 0.85}rem` }}
            >
              {node.kind === 'folder' ? (
                <>
                  <ChevronDown size={11.5} className="shrink-0 text-[var(--muted)]" />
                  <FolderIcon size={13} className="shrink-0 text-[var(--muted)]" />
                  <span className="min-w-0 flex-1 truncate text-[var(--muted)]">{node.name}</span>
                </>
              ) : (
                <>
                  <FileIcon size={13} className="ms-3 shrink-0 text-[var(--muted)]" />
                  <span className="min-w-0 flex-1 truncate font-mono text-[12px] text-[var(--fg)]">
                    {node.name}
                  </span>
                  {(node.additions || node.deletions) && (
                    <span className="shrink-0 font-mono text-[10.5px] tabular-nums">
                      {node.additions ? (
                        <span className="text-[var(--success)]">+{node.additions}</span>
                      ) : null}{' '}
                      {node.deletions ? (
                        <span className="text-[var(--destructive)]">−{node.deletions}</span>
                      ) : null}
                    </span>
                  )}
                </>
              )}
            </div>
          ))}
        </div>
      </div>
    ),
  }

  return <>{(RENDERERS[style] || RENDERERS.aui_file_tree)()}</>
}

/** 12. Web Search Renderer (Assistant-UI Search | RareUI Web Search | Compact Source Cards | Minimal Link List) */
export function WebSearchDisplay({
  style = 'aui_web_search',
  query,
  results,
  searching,
  cycle = 1,
  idPrefix = 'ws',
}: {
  style?: WebSearchStyle
  query: string
  results: readonly WebSearchResult[]
  searching: boolean
  cycle?: number
  idPrefix?: string
}) {
  const RENDERERS: Record<WebSearchStyle, () => ReactNode> = {
    aui_web_search: () => (
      <WebSearch
        query={query}
        results={results}
        visibleResults={results.length}
        searching={searching}
        cycle={cycle}
      />
    ),
    chatcn_web_fetch: () => (
      <ChatCnToolWebFetch
        defaultOpen
        tool={{
          id: idPrefix,
          name: 'web_fetch',
          args_preview: JSON.stringify({ query }),
          status: searching ? 'running' : 'ok',
          content: results.map((r) => `• ${r.title} (${r.domain})\n  ${r.url || ''}`).join('\n'),
        }}
      />
    ),
    uistacks_web_search_progress: () => (
      <UiStacksWebSearchProgress
        query={query}
        isSearching={searching}
        results={results.map((r) => ({
          title: r.title,
          url: r.url || `https://${r.domain}`,
          domain: r.domain,
        }))}
      />
    ),
    rareui_web_search: () => (
      <RareWebSearch
        query={query}
        status={searching ? 'searching' : 'done'}
        defaultOpen={true}
        sources={results.map((r, idx) => ({
          id: `${idPrefix}-${idx}`,
          title: r.title,
          url: r.url || `https://${r.domain}`,
          snippet: r.domain,
        }))}
      />
    ),
    compact_cards: () => (
      <div className="flex w-full flex-col gap-2">
        <div className="flex items-center justify-between gap-2 text-[11.5px] text-[var(--muted)]">
          <span className="inline-flex min-w-0 items-center gap-1.5">
            <Search size={12} className="shrink-0 text-[var(--accent)]" />
            <span className="truncate font-mono text-[var(--fg)]/85">{query}</span>
          </span>
          <span className="shrink-0 font-mono text-[10.5px]">
            {searching ? 'Searching…' : `${results.length} sources`}
          </span>
        </div>
        {results.length > 0 && (
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {results.map((res, idx) => {
              const href = safeHref(res.url)
              const body = (
                <>
                  <div className="flex items-center justify-between gap-2">
                    <span className="rounded bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                      {res.domain}
                    </span>
                    <ArrowUpRight size={12} className="shrink-0 text-[var(--accent)] opacity-70" />
                  </div>
                  <div className="mt-1.5 line-clamp-2 text-[12.5px] font-medium text-[var(--fg)]">
                    {res.title}
                  </div>
                </>
              )
              const cardCls =
                'zenko-aui-paper block rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-2.5 transition-colors hover:border-[var(--accent)]/45'
              return href ? (
                <a
                  key={`${idPrefix}-${idx}-${res.domain}`}
                  href={href}
                  target="_blank"
                  rel="noopener noreferrer"
                  className={cardCls}
                >
                  {body}
                </a>
              ) : (
                <div key={`${idPrefix}-${idx}-${res.domain}`} className={cardCls}>
                  {body}
                </div>
              )
            })}
          </div>
        )}
      </div>
    ),
    minimal_links: () => (
      <div className="flex w-full flex-col gap-1.5 border-l-2 border-[var(--border)] pl-3 text-[12.5px]">
        <div className="flex items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
          <Globe size={11.5} className="text-[var(--accent)]" />
          <span className="truncate">{query}</span>
          <span className="ms-auto shrink-0">
            {searching ? 'Searching…' : `${results.length} links`}
          </span>
        </div>
        {results.map((res, idx) => {
          const href = safeHref(res.url)
          return (
            <div
              key={`${idPrefix}-${idx}-${res.domain}`}
              className="flex items-baseline justify-between gap-2 text-[12.5px]"
            >
              {href ? (
                <a
                  href={href}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="zenko-prose-link truncate"
                >
                  {res.title}
                </a>
              ) : (
                <span className="truncate text-[var(--fg)]/85">{res.title}</span>
              )}
              <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">
                {res.domain}
              </span>
            </div>
          )
        })}
      </div>
    ),
  }

  return <>{(RENDERERS[style] || RENDERERS.aui_web_search)()}</>
}
