import { useMemo, useState, type ReactNode } from 'react'
import {
  BrainIcon,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  GitBranch,
  Layers,
  MessageSquare,
  Minus,
  Terminal,
  Wrench,
  X,
} from 'lucide-react'
import type { ComponentSlots, UiCustomization } from '@/lib/types'
import { deriveAgentFlowPillar, resolveComponentChrome } from '@/lib/chrome'
import { extractJsonField } from '@/lib/elements'
import { cn } from '@/lib/utils'
import type { AgentActivityItem } from '@/components/agents/agent-activity'
import { Stretchtext } from '@/components/aimran/stretchtext'
import { AgentDisclosure } from '@/components/beui/AgentDisclosure'
import type { LoaderVariant } from '@/components/motion/loader'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { KobraReasoningSteps } from '@/components/kobra'
import {
  ChatCnHandoff,
  ChatCnReasoning,
  ChatCnToolCall,
  ChatCnTrace,
  ChatCnTraceGroup,
} from '@/components/chatcn'
import { TransitionsReasoningStream } from '@/components/transitions/TransitionsPack'
import {
  ActivityDisplay,
  LoadingStatusBar,
  SmartToolElement,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'

export type ExecutionTimelineEntry =
  | {
      id: string
      kind: 'thinking'
      text: string
      durationMs?: number
      active?: boolean
    }
  | {
      id: string
      kind: 'tools'
      tools: NormalizedToolStep[]
    }
  | {
      id: string
      kind: 'note'
      text: string
      active?: boolean
    }
  | {
      id: string
      kind: 'compaction'
      compactedEventsCount: number
      estimatedTokensBefore: number
      estimatedTokensAfter: number
      model?: string
      summary?: string
    }

type ExecutionFlowMode = NonNullable<ComponentSlots['chat_page']['execution_flow_mode']>
type ChainCardStyle = NonNullable<ComponentSlots['chat_page']['chain_card_style']>
type ChainBorderStyle = NonNullable<ComponentSlots['chat_page']['chain_border_style']>
type ChainBgFill = NonNullable<ComponentSlots['chat_page']['chain_bg_fill']>
type ChainConnectorStyle = NonNullable<ComponentSlots['chat_page']['chain_connector_style']>
type ChainRadiusStyle = NonNullable<ComponentSlots['chat_page']['chain_radius_style']>
type ChainPaddingStyle = NonNullable<ComponentSlots['chat_page']['chain_padding_style']>

const CHAIN_CARD_CLASS: Record<ChainCardStyle, string> = {
  subtle_surface: 'rounded-[var(--radius)]',
  elevated_card: 'rounded-[var(--radius)] shadow-[0_10px_28px_rgba(0,0,0,0.22)]',
  flat_panel: 'rounded-[var(--radius-sm)]',
  glass_surface: 'rounded-[var(--radius)] backdrop-blur-md',
  transparent: '',
}

const CHAIN_RADIUS_CLASS: Record<ChainRadiusStyle, string> = {
  inherit: '',
  sharp: '!rounded-[2px]',
  rounded: '!rounded-[10px]',
  soft: '!rounded-[16px]',
}

const CHAIN_PADDING_CLASS: Record<ChainPaddingStyle, string> = {
  compact: 'px-2.5 py-1.5',
  balanced: 'p-2.5 sm:p-3',
  comfortable: 'p-2.5 sm:p-3',
  spacious: 'p-3.5 sm:p-4',
}

const CHAIN_BORDER_CLASS: Record<ChainBorderStyle, string> = {
  hairline: 'border border-[var(--border)]',
  accent_rail: 'border-y-0 border-r-0 border-l-2 border-l-[var(--accent)] pl-3 rounded-none',
  dashed: 'border border-dashed border-[var(--border-strong)]',
  double_edge: 'border-x-0 border-y border-[var(--border)] rounded-none px-1 py-2.5',
  none: 'border-0',
}

const CHAIN_BG_CLASS: Record<ChainBgFill, string> = {
  surface_tint: 'bg-[color-mix(in_srgb,var(--surface)_68%,transparent)]',
  card_solid: 'bg-[var(--card)]',
  canvas_match: 'bg-[var(--bg)]',
  accent_wash: 'bg-[color-mix(in_srgb,var(--accent)_4.5%,var(--surface))]',
  transparent: 'bg-transparent',
}

const CHAIN_CONNECTOR_WRAPPER_CLASS: Record<ChainConnectorStyle, string> = {
  solid_rail: 'border-l border-[var(--border)] pl-3.5',
  tree_ascii: 'pl-1',
  dotted_rail: 'border-l border-dotted border-[var(--border-strong)] pl-3.5',
  step_nodes: 'pl-0',
  none: 'pl-1',
}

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

function formatShortMs(ms?: number): string {
  if (!ms || ms <= 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  const secs = ms / 1000
  return secs >= 10 ? `${Math.round(secs)}s` : `${secs.toFixed(1)}s`
}

function summarizeToolArgs(tool: NormalizedToolStep): string {
  const picked =
    extractJsonField(tool.args_preview, ['command', 'cmd', 'path', 'file', 'query', 'url', 'action', 'tool', 'name']) ||
    (tool.args_preview ? tool.args_preview.trim() : '')
  if (!picked) return ''
  return picked.length > 96 ? `${picked.slice(0, 96)}…` : picked
}

function buildStepGroups(entries: readonly ExecutionTimelineEntry[]): ExecutionTimelineEntry[][] {
  const groups: ExecutionTimelineEntry[][] = []
  let current: ExecutionTimelineEntry[] = []

  for (const entry of entries) {
    const startsNewRound =
      current.length > 0 &&
      entry.kind === 'thinking' &&
      current.some((e) => e.kind === 'tools' || e.kind === 'note' || e.kind === 'thinking')
    if (startsNewRound) {
      groups.push(current)
      current = [entry]
    } else {
      current.push(entry)
    }
  }
  if (current.length > 0) groups.push(current)
  return groups
}

function ChainThoughtNode({
  entry,
  chatSlot,
  defaultExpanded,
  compact = false,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'thinking' }>
  chatSlot: ComponentSlots['chat_page']
  defaultExpanded: boolean
  compact?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const durationStr = formatShortMs(entry.durationMs)
  const firstLine = useMemo(() => {
    const line = entry.text
      .split('\n')
      .map((s) => s.trim())
      .find(Boolean)
    if (!line) return 'Reasoning step'
    return line.length > 92 ? `${line.slice(0, 92)}…` : line
  }, [entry.text])

  const reasoningChrome = resolveComponentChrome(chatSlot, 'reasoning_blocks', {
    padIfStyled: 'px-3 py-2',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const wrapReasoning = (node: ReactNode) =>
    reasoningChrome ? <div className={cn('min-w-0', reasoningChrome)}>{node}</div> : node

  if (chatSlot.thinking_style === 'chatcn_reasoning' && !compact) {
    return wrapReasoning(
      <ChatCnReasoning
        text={entry.text}
        durationLabel={durationStr || undefined}
        active={Boolean(entry.active)}
        defaultOpen={defaultExpanded}
      />,
    )
  }

  if (chatSlot.thinking_style === 'kobra_reasoning' && !compact) {
    return wrapReasoning(
      <KobraReasoningSteps
        thinking={entry.text}
        durationLabel={durationStr || undefined}
        defaultOpen={defaultExpanded}
      />,
    )
  }

  if (chatSlot.thinking_style === 'transitions_reasoning' && !compact) {
    return wrapReasoning(<TransitionsReasoningStream text={entry.text} height={88} />)
  }

  if (chatSlot.thinking_style === 'inline_quote' && !compact) {
    return (
      <div
        className={cn(
          'border-l-2 border-[var(--accent)]/45 pl-3 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap break-words text-[var(--muted)]',
          reasoningChrome,
        )}
      >
        {entry.text}
      </div>
    )
  }

  return (
    <div className={cn('min-w-0 flex flex-col gap-1', reasoningChrome)}>
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        aria-expanded={expanded}
        className="group/th flex min-w-0 w-full cursor-pointer items-center gap-1.5 text-left font-mono text-[11px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        <BrainIcon
          size={12}
          className={cn('shrink-0', entry.active && 'animate-pulse')}
          style={{ color: 'var(--accent)' }}
        />
        <span className="shrink-0 uppercase tracking-wider text-[10.5px]">
          {entry.active ? 'Thinking' : durationStr ? `Thought · ${durationStr}` : 'Thought'}
        </span>
        {!expanded && (
          <span className="min-w-0 flex-1 truncate font-sans text-[11.5px] text-[var(--muted)]/80">
            — {firstLine}
          </span>
        )}
        <ChevronDown
          size={12}
          className={cn(
            'ml-auto shrink-0 opacity-60 transition-transform duration-150 group-hover/th:opacity-100',
            expanded && 'rotate-180',
          )}
        />
      </button>
      {expanded && (
        <CompactScrollArea autoHeight stickToBottom={Boolean(entry.active)} viewportClassName="max-h-44 pr-3">
          <div className="font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere] text-[var(--muted)]">
            {entry.text}
            {entry.active && (
              <span
                aria-hidden="true"
                className="ml-0.5 inline-block h-3 w-1.5 animate-pulse rounded-[1px] align-middle"
                style={{ backgroundColor: 'var(--accent)' }}
              />
            )}
          </div>
        </CompactScrollArea>
      )}
    </div>
  )
}

function ChainNoteNode({
  entry,
  compact = false,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'note' }>
  compact?: boolean
}) {
  return (
    <div
      className={cn(
        'min-w-0 rounded-[var(--radius-sm)] border border-[var(--border)]/70 bg-[color-mix(in_srgb,var(--card)_70%,transparent)]',
        compact ? 'px-2.5 py-1.5' : 'px-3 py-2',
      )}
    >
      <div className="mb-1 flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
        <MessageSquare size={11} style={{ color: 'var(--accent)' }} />
        <span>Agent update</span>
      </div>
      <div className="text-[12.5px] leading-relaxed whitespace-pre-wrap [overflow-wrap:anywhere] text-[var(--fg)]/90">
        {entry.text}
      </div>
    </div>
  )
}

function ChainToolsNode({
  tools,
  chatSlot,
  isLive,
  onRetryTool,
}: {
  tools: NormalizedToolStep[]
  chatSlot: ComponentSlots['chat_page']
  isLive: boolean
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  if (chatSlot.activity_style === 'hidden' || tools.length === 0) return null

  const toolChrome = resolveComponentChrome(chatSlot, 'tool_cards', {
    padIfStyled: 'p-2',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })

  const useDirectCards = TOOL_CARD_ACTIVITY_STYLES.has(chatSlot.activity_style)
  if (useDirectCards) {
    return (
      <div className={cn('min-w-0 flex flex-col gap-1.5', toolChrome)}>
        {tools.map((tool) => (
          <SmartToolElement
            key={tool.id}
            tool={tool}
            toolCardStyle={chatSlot.activity_style as ComponentSlots['chat_page']['tool_card_style']}
            diffStyle={chatSlot.diff_style}
            shellStyle={chatSlot.shell_style}
            fileTreeStyle={chatSlot.file_tree_style}
            webSearchStyle={chatSlot.web_search_style}
            onRetryTool={onRetryTool}
          />
        ))}
      </div>
    )
  }

  const batchItems: AgentActivityItem[] = tools.map((t) => ({
    id: t.id,
    type: 'tool',
    action: t.name.includes('shell') || t.name.includes('exec') ? 'run' : 'tool',
    target: `${t.name}${t.args_preview ? ` (${t.args_preview.slice(0, 56)})` : ''}`,
  }))

  return (
    <div className={cn('min-w-0', toolChrome)}>
      <ActivityDisplay
        style={chatSlot.activity_style}
        items={batchItems}
        tools={tools}
        status={isLive && tools.some((t) => t.status === 'running') ? 'working' : 'complete'}
        statusLabel={`${tools.length} ${tools.length === 1 ? 'tool' : 'tools'}`}
        defaultOpen={true}
        diffStyle={chatSlot.diff_style}
        shellStyle={chatSlot.shell_style}
        fileTreeStyle={chatSlot.file_tree_style}
        webSearchStyle={chatSlot.web_search_style}
        onRetryTool={onRetryTool}
      />
    </div>
  )
}

function TuiToolBranchRow({
  tool,
  branchGlyph,
  pipeGlyph,
}: {
  tool: NormalizedToolStep
  branchGlyph: string
  pipeGlyph: string
}) {
  const [open, setOpen] = useState(false)
  const summary = summarizeToolArgs(tool)
  const durationStr = formatShortMs(tool.duration_ms)
  const statusIcon =
    tool.status === 'running' ? (
      <span className="inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
    ) : tool.status === 'error' ? (
      <X size={11.5} className="shrink-0 text-[var(--destructive)]" />
    ) : (
      <Check size={11.5} className="shrink-0 text-[var(--accent)]" />
    )

  const bodyText = (tool.diff || tool.content || tool.args_preview || '').trim()

  return (
    <div className="min-w-0 font-mono text-[11.5px] leading-snug">
      <button
        type="button"
        onClick={() => bodyText && setOpen((v) => !v)}
        className={cn(
          'flex min-w-0 w-full items-start gap-1.5 rounded px-1 py-0.5 text-left transition-colors',
          bodyText ? 'cursor-pointer hover:bg-[var(--card)]/70' : 'cursor-default',
        )}
      >
        <span className="shrink-0 select-none text-[var(--muted)]/55">{branchGlyph}</span>
        <span className="mt-0.5 inline-flex shrink-0 items-center">{statusIcon}</span>
        <span className="shrink-0 font-semibold text-[var(--fg)]/92">{tool.name}</span>
        {summary && (
          <span className="min-w-0 flex-1 truncate text-[var(--muted)]">{summary}</span>
        )}
        {durationStr && (
          <span className="ml-auto shrink-0 tabular-nums text-[10.5px] text-[var(--muted)]/75">
            {durationStr}
          </span>
        )}
        {bodyText && (
          <ChevronRight
            size={11}
            className={cn(
              'mt-0.5 shrink-0 text-[var(--muted)]/60 transition-transform duration-150',
              open && 'rotate-90 text-[var(--accent)]',
            )}
          />
        )}
      </button>
      {open && bodyText && (
        <div className="flex min-w-0 gap-1.5 pl-1 pt-1 pb-1.5">
          <span className="shrink-0 select-none text-[var(--muted)]/40">{pipeGlyph}</span>
          <CompactScrollArea
            autoHeight
            className="min-w-0 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)]/75 bg-[var(--bg)]/80"
            viewportClassName="max-h-44 p-2 pr-3"
          >
            {tool.args_preview && (
              <div className="mb-1.5 border-b border-[var(--border)]/60 pb-1 text-[10.5px] [overflow-wrap:anywhere] text-[var(--muted)]">
                args: {tool.args_preview}
              </div>
            )}
            <pre className="whitespace-pre-wrap [overflow-wrap:anywhere] text-[11px] leading-relaxed text-[var(--fg)]/82">
              {bodyText.slice(0, 2200)}
            </pre>
          </CompactScrollArea>
        </div>
      )}
    </div>
  )
}

function TuiThoughtBranchRow({
  entry,
  branchGlyph,
  pipeGlyph,
  defaultOpen,
}: {
  entry: Extract<ExecutionTimelineEntry, { kind: 'thinking' }>
  branchGlyph: string
  pipeGlyph: string
  defaultOpen: boolean
}) {
  const [open, setOpen] = useState(defaultOpen)
  const durationStr = formatShortMs(entry.durationMs)
  const preview = useMemo(() => {
    const first = entry.text
      .split('\n')
      .map((s) => s.trim())
      .find(Boolean)
    return first ? (first.length > 88 ? `${first.slice(0, 88)}…` : first) : 'reasoning'
  }, [entry.text])

  return (
    <div className="min-w-0 font-mono text-[11.5px] leading-snug">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex min-w-0 w-full cursor-pointer items-start gap-1.5 rounded px-1 py-0.5 text-left transition-colors hover:bg-[var(--card)]/70"
      >
        <span className="shrink-0 select-none text-[var(--muted)]/55">{branchGlyph}</span>
        <span className="shrink-0" style={{ color: 'var(--accent)' }}>
          {entry.active ? '◎' : '◈'}
        </span>
        <span className="shrink-0 text-[var(--muted)]">
          {entry.active ? 'thinking' : 'thought'}
        </span>
        {durationStr && (
          <span className="shrink-0 tabular-nums text-[10.5px] text-[var(--muted)]/75">
            ({durationStr})
          </span>
        )}
        {!open && (
          <span className="min-w-0 flex-1 truncate text-[var(--muted)]/75">{preview}</span>
        )}
        <ChevronRight
          size={11}
          className={cn(
            'ml-auto mt-0.5 shrink-0 text-[var(--muted)]/60 transition-transform duration-150',
            open && 'rotate-90 text-[var(--accent)]',
          )}
        />
      </button>
      {open && (
        <div className="flex min-w-0 gap-1.5 pl-1 pt-0.5 pb-1">
          <span className="shrink-0 select-none text-[var(--muted)]/40">{pipeGlyph}</span>
          <CompactScrollArea autoHeight stickToBottom={Boolean(entry.active)} className="min-w-0 flex-1" viewportClassName="max-h-40 pr-2.5">
            <div className="whitespace-pre-wrap [overflow-wrap:anywhere] text-[11px] leading-relaxed text-[var(--muted)]">
              {entry.text}
              {entry.active && (
                <span
                  aria-hidden="true"
                  className="ml-0.5 inline-block h-3 w-1.5 animate-pulse align-middle"
                  style={{ backgroundColor: 'var(--accent)' }}
                />
              )}
            </div>
          </CompactScrollArea>
        </div>
      )}
    </div>
  )
}

function TuiStreamBody({
  entries,
  showThinking,
  showNotes,
  isLive,
  isRunning,
  liveStatusText,
  extraSections,
}: {
  entries: readonly ExecutionTimelineEntry[]
  showThinking: boolean
  showNotes: boolean
  isLive: boolean
  isRunning: boolean
  liveStatusText?: string
  extraSections?: ReactNode
}) {
  // Flatten into individual TUI tree rows in exact chronological sequence
  const flatRows = useMemo(() => {
    const out: Array<
      | { key: string; kind: 'thinking'; entry: Extract<ExecutionTimelineEntry, { kind: 'thinking' }> }
      | { key: string; kind: 'tool'; tool: NormalizedToolStep }
      | { key: string; kind: 'note'; entry: Extract<ExecutionTimelineEntry, { kind: 'note' }> }
    > = []

    for (const item of entries) {
      if (item.kind === 'thinking') {
        if (showThinking && item.text.trim()) {
          out.push({ key: item.id, kind: 'thinking', entry: item })
        }
      } else if (item.kind === 'note') {
        if (showNotes && item.text.trim()) {
          out.push({ key: item.id, kind: 'note', entry: item })
        }
      } else if (item.kind === 'tools') {
        for (const tool of item.tools) {
          out.push({ key: `${item.id}-${tool.id}`, kind: 'tool', tool })
        }
      }
    }
    return out
  }, [entries, showThinking, showNotes])

  const hasFrontier = isLive && isRunning
  const totalCount = flatRows.length + (hasFrontier ? 1 : 0)

  return (
    <div className="min-w-0 flex flex-col gap-0.5 pt-1">
      {flatRows.map((row, idx) => {
        const isLast = idx === totalCount - 1
        const branchGlyph = isLast ? '└─' : '├─'
        const pipeGlyph = isLast ? '  ' : '│ '
        if (row.kind === 'thinking') {
          return (
            <TuiThoughtBranchRow
              key={row.key}
              entry={row.entry}
              branchGlyph={branchGlyph}
              pipeGlyph={pipeGlyph}
              defaultOpen={Boolean(row.entry.active || (isLive && idx === flatRows.length - 1))}
            />
          )
        }
        if (row.kind === 'note') {
          return (
            <div key={row.key} className="flex min-w-0 items-start gap-1.5 px-1 py-0.5 font-mono text-[11.5px]">
              <span className="shrink-0 select-none text-[var(--muted)]/55">{branchGlyph}</span>
              <span className="shrink-0" style={{ color: 'var(--accent)' }}>
                ›
              </span>
              <span className="min-w-0 flex-1 whitespace-pre-wrap [overflow-wrap:anywhere] font-sans text-[12.5px] leading-relaxed text-[var(--fg)]/92">
                {row.entry.text}
              </span>
            </div>
          )
        }
        return (
          <TuiToolBranchRow
            key={row.key}
            tool={row.tool}
            branchGlyph={branchGlyph}
            pipeGlyph={pipeGlyph}
          />
        )
      })}
      {extraSections && <div className="mt-2 pl-4">{extraSections}</div>}
      {hasFrontier && (
        <div className="flex min-w-0 items-center gap-2 px-1 pt-1 font-mono text-[11.5px] text-[var(--muted)]">
          <span className="shrink-0 select-none text-[var(--muted)]/55">└─</span>
          <span
            className="inline-block h-1.5 w-1.5 shrink-0 animate-pulse rounded-full"
            style={{ backgroundColor: 'var(--accent)' }}
          />
          <span className="min-w-0 truncate text-[var(--fg)]/85">
            {liveStatusText || 'Thinking...'}
          </span>
          <span
            aria-hidden="true"
            className="inline-block h-3 w-1.5 shrink-0 animate-pulse"
            style={{ backgroundColor: 'var(--accent)' }}
          />
        </div>
      )}
    </div>
  )
}

function CompactRailRow({
  entry,
  index,
  isLast,
  connectorStyle,
  chatSlot,
  isLive,
  onRetryTool,
}: {
  entry: ExecutionTimelineEntry
  index: number
  isLast: boolean
  connectorStyle: ChainConnectorStyle
  chatSlot: ComponentSlots['chat_page']
  isLive: boolean
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const [expanded, setExpanded] = useState(
    Boolean(isLive && isLast) || (entry.kind === 'note'),
  )
  const prefixGlyph =
    connectorStyle === 'tree_ascii'
      ? isLast
        ? '└─'
        : '├─'
      : connectorStyle === 'step_nodes'
        ? String(index + 1).padStart(2, '0')
        : null

  const label = useMemo(() => {
    if (entry.kind === 'thinking') {
      const dur = formatShortMs(entry.durationMs)
      const snippet = entry.text.split('\n').map((s) => s.trim()).find(Boolean) || ''
      return {
        tag: entry.active ? 'Thinking' : dur ? `Thought · ${dur}` : 'Thought',
        detail: snippet.slice(0, 74),
      }
    }
    if (entry.kind === 'note') {
      return {
        tag: 'Agent update',
        detail: entry.text.trim().slice(0, 96),
      }
    }
    if (entry.kind === 'compaction') {
      const saved = Math.max(0, entry.estimatedTokensBefore - entry.estimatedTokensAfter)
      return {
        tag: 'Context compacted',
        detail:
          saved > 0
            ? `${Math.round(saved / 100) / 10}k tokens summarized · ${entry.compactedEventsCount} events`
            : `${entry.compactedEventsCount} earlier events summarized`,
      }
    }
    const names = entry.tools.map((t) => t.name)
    const unique = Array.from(new Set(names))
    const errCount = entry.tools.filter((t) => t.status === 'error').length
    const runCount = entry.tools.filter((t) => t.status === 'running').length
    return {
      tag: `${entry.tools.length} ${entry.tools.length === 1 ? 'tool' : 'tools'}`,
      detail: `${unique.slice(0, 3).join(', ')}${unique.length > 3 ? ` +${unique.length - 3}` : ''}${
        runCount > 0 ? ' · running' : errCount > 0 ? ` · ${errCount} err` : ''
      }`,
    }
  }, [entry])

  return (
    <div className="min-w-0 flex flex-col gap-1">
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        className="flex min-w-0 w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] px-1.5 py-1 text-left transition-colors hover:bg-[var(--card)]/70"
      >
        {prefixGlyph && (
          <span
            className={cn(
              'shrink-0 font-mono text-[10px]',
              connectorStyle === 'step_nodes'
                ? 'inline-flex h-4.5 min-w-4.5 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--card)] px-1 text-[var(--accent)]'
                : 'text-[var(--muted)]/55',
            )}
          >
            {prefixGlyph}
          </span>
        )}
        {entry.kind === 'thinking' ? (
          <BrainIcon size={11.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
        ) : entry.kind === 'note' ? (
          <MessageSquare size={11.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
        ) : entry.kind === 'compaction' ? (
          <Layers size={11.5} className="shrink-0 text-[var(--muted)]" />
        ) : (
          <Wrench size={11.5} className="shrink-0 text-[var(--muted)]" />
        )}
        <span className="shrink-0 font-mono text-[11px] font-medium text-[var(--fg)]/90">
          {label.tag}
        </span>
        {label.detail && (
          <span className="min-w-0 flex-1 truncate text-[11.5px] text-[var(--muted)]">
            {label.detail}
          </span>
        )}
        <ChevronDown
          size={12}
          className={cn('ml-auto shrink-0 text-[var(--muted)]/70 transition-transform', expanded && 'rotate-180')}
        />
      </button>
      {expanded && (
        <div className="min-w-0 pl-5 pb-1">
          {entry.kind === 'thinking' ? (
            <ChainThoughtNode entry={entry} chatSlot={chatSlot} defaultExpanded={true} compact />
          ) : entry.kind === 'note' ? (
            <ChainNoteNode entry={entry} compact />
          ) : entry.kind === 'compaction' ? (
            <div className="font-mono text-[11px] text-[var(--muted)]">
              Compacted {entry.compactedEventsCount} earlier events into session summary.
            </div>
          ) : (
            <ChainToolsNode
              tools={entry.tools}
              chatSlot={chatSlot}
              isLive={isLive}
              onRetryTool={onRetryTool}
            />
          )}
        </div>
      )}
    </div>
  )
}

function SplitTwoCardsBody({
  entries,
  chatSlot,
  isLive,
  isRunning,
  liveStatusText,
  elapsedLabel,
  thoughtDurationLabel,
  showThinking,
  showNotes,
  cardSurfaceClass,
  extraSections,
  onRetryTool,
}: {
  entries: readonly ExecutionTimelineEntry[]
  chatSlot: ComponentSlots['chat_page']
  isLive: boolean
  isRunning: boolean
  liveStatusText: string
  elapsedLabel?: string
  thoughtDurationLabel?: string
  showThinking: boolean
  showNotes: boolean
  cardSurfaceClass: string
  extraSections?: ReactNode
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const [thoughtOpen, setThoughtOpen] = useState(true)
  const [toolsOpen, setToolsOpen] = useState(true)
  const [notesOpen, setNotesOpen] = useState(true)

  const thoughts = useMemo(
    () => entries.filter((e): e is Extract<ExecutionTimelineEntry, { kind: 'thinking' }> => e.kind === 'thinking'),
    [entries],
  )
  const tools = useMemo(
    () => entries.flatMap((e) => (e.kind === 'tools' ? e.tools : [])),
    [entries],
  )
  const notes = useMemo(
    () => entries.filter((e): e is Extract<ExecutionTimelineEntry, { kind: 'note' }> => e.kind === 'note'),
    [entries],
  )

  const hasThoughts = showThinking && thoughts.length > 0
  const hasTools = chatSlot.activity_style !== 'hidden' && tools.length > 0
  const hasNotes = showNotes && notes.length > 0

  const combinedThinking = thoughts.map((t) => t.text).join('\n\n')
  const anyThinkingActive = thoughts.some((t) => t.active)
  const runningToolCount = tools.filter((t) => t.status === 'running').length
  const errorToolCount = tools.filter((t) => t.status === 'error').length

  return (
    <div className="mt-1 min-w-0 flex flex-col gap-2.5">
      <div className="min-w-0 flex flex-col gap-2.5">
        {hasThoughts && (
          <section className={cn('min-w-0 flex flex-col gap-2 transition-colors', cardSurfaceClass)}>
            <button
              type="button"
              onClick={() => setThoughtOpen((v) => !v)}
              aria-expanded={thoughtOpen}
              className="flex min-w-0 w-full cursor-pointer items-center justify-between gap-2 text-left"
            >
              <span className="inline-flex min-w-0 items-center gap-1.5 font-mono text-[11px] font-semibold uppercase tracking-wider text-[var(--fg)]/90">
                <BrainIcon
                  size={12.5}
                  className={cn('shrink-0', anyThinkingActive && 'animate-pulse')}
                  style={{ color: 'var(--accent)' }}
                />
                <span className="truncate">Thinking</span>
                {thoughts.length > 1 && (
                  <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-normal tabular-nums text-[var(--muted)]">
                    {thoughts.length}
                  </span>
                )}
              </span>
              <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                {thoughtDurationLabel && <span className="tabular-nums">{thoughtDurationLabel}</span>}
                <ChevronDown
                  size={12}
                  className={cn('transition-transform duration-150', thoughtOpen && 'rotate-180')}
                />
              </span>
            </button>
            {thoughtOpen && (
              <CompactScrollArea autoHeight stickToBottom={anyThinkingActive} viewportClassName="max-h-56 pr-2">
                {thoughts.length === 1 ? (
                  <ChainThoughtNode
                    entry={thoughts[0]}
                    chatSlot={chatSlot}
                    defaultExpanded={true}
                    compact={chatSlot.thinking_style === 'collapsible_steps'}
                  />
                ) : (
                  <div className="flex flex-col gap-2">
                    {thoughts.map((t, idx) => (
                      <div
                        key={t.id}
                        className={cn(idx > 0 && 'border-t border-[var(--border)]/60 pt-2')}
                      >
                        <ChainThoughtNode
                          entry={t}
                          chatSlot={chatSlot}
                          defaultExpanded={Boolean(t.active || idx === thoughts.length - 1)}
                          compact
                        />
                      </div>
                    ))}
                  </div>
                )}
                {thoughts.length === 0 && combinedThinking && (
                  <div className="font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap text-[var(--muted)]">
                    {combinedThinking}
                  </div>
                )}
              </CompactScrollArea>
            )}
          </section>
        )}

        {hasTools && (
          <section className={cn('min-w-0 flex flex-col gap-2 transition-colors', cardSurfaceClass)}>
            <button
              type="button"
              onClick={() => setToolsOpen((v) => !v)}
              aria-expanded={toolsOpen}
              className="flex min-w-0 w-full cursor-pointer items-center justify-between gap-2 text-left"
            >
              <span className="inline-flex min-w-0 items-center gap-1.5 font-mono text-[11px] font-semibold uppercase tracking-wider text-[var(--fg)]/90">
                <Wrench size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
                <span className="truncate">Tool Calls</span>
                <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-normal tabular-nums text-[var(--muted)]">
                  {tools.length}
                </span>
              </span>
              <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                {runningToolCount > 0 ? (
                  <span style={{ color: 'var(--accent)' }}>{runningToolCount} running</span>
                ) : errorToolCount > 0 ? (
                  <span className="text-[var(--destructive)]">{errorToolCount} err</span>
                ) : (
                  <span>done</span>
                )}
                <ChevronDown
                  size={12}
                  className={cn('transition-transform duration-150', toolsOpen && 'rotate-180')}
                />
              </span>
            </button>
            {toolsOpen && (
              <CompactScrollArea autoHeight viewportClassName="max-h-56 pr-1">
                <ChainToolsNode
                  tools={tools}
                  chatSlot={chatSlot}
                  isLive={isLive}
                  onRetryTool={onRetryTool}
                />
              </CompactScrollArea>
            )}
          </section>
        )}
        {hasNotes && (
          <section className={cn('min-w-0 flex flex-col gap-2 transition-colors', cardSurfaceClass)}>
            <button
              type="button"
              onClick={() => setNotesOpen((v) => !v)}
              aria-expanded={notesOpen}
              className="flex min-w-0 w-full cursor-pointer items-center justify-between gap-2 text-left"
            >
              <span className="inline-flex min-w-0 items-center gap-1.5 font-mono text-[11px] font-semibold uppercase tracking-wider text-[var(--fg)]/90">
                <MessageSquare size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
                <span className="truncate">Updates</span>
                <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-normal tabular-nums text-[var(--muted)]">
                  {notes.length}
                </span>
              </span>
              <ChevronDown
                size={12}
                className={cn('shrink-0 text-[var(--muted)] transition-transform duration-150', notesOpen && 'rotate-180')}
              />
            </button>
            {notesOpen && (
              <div className="flex min-w-0 flex-col gap-1.5">
                {notes.map((n) => (
                  <ChainNoteNode key={n.id} entry={n} compact />
                ))}
              </div>
            )}
          </section>
        )}
      </div>

      {extraSections}

      {isLive && isRunning && (
        <div className="pt-0.5">
          <LoadingStatusBar
            loadingStyle={chatSlot.loading_style}
            loaderVariant={(chatSlot.loader_variant || 'dot-matrix') as LoaderVariant}
            label={liveStatusText}
            elapsedLabel={elapsedLabel}
            active={true}
          />
        </div>
      )}
    </div>
  )
}

/**
 * Unified Hierarchical Agent Execution Chain Component.
 * Combines live thinking animation, chronological reasoning blocks, tool call batches,
 * interim agent commentary, plans/brainstorms/decisions, and TUI Agent Stream mode
 * inside one customizable, 60/30/10-compliant surface.
 */
export function AgentExecutionChain({
  timeline,
  isLive = false,
  isRunning = false,
  liveStatusText = 'Thinking...',
  elapsedLabel,
  summaryText,
  thoughtDurationLabel,
  thoughtDurationSeconds,
  aggregatedThinking = '',
  aggregatedTools = [],
  activityItems = [],
  chatSlot,
  showThinking,
  open,
  onOpenChange,
  headerBadges,
  extraSections,
  onRetryTool,
}: {
  timeline: readonly ExecutionTimelineEntry[]
  isLive?: boolean
  isRunning?: boolean
  liveStatusText?: string
  elapsedLabel?: string
  summaryText: string
  thoughtDurationLabel?: string
  thoughtDurationSeconds?: number
  aggregatedThinking?: string
  aggregatedTools?: readonly NormalizedToolStep[]
  activityItems?: AgentActivityItem[]
  chatSlot: ComponentSlots['chat_page']
  showThinking: boolean
  open: boolean
  onOpenChange: (next: boolean) => void
  headerBadges?: ReactNode
  extraSections?: ReactNode
  onRetryTool?: (toolName: string, argsPreview?: string) => void
}) {
  const pillar = deriveAgentFlowPillar(chatSlot)
  const rawFlowMode: ExecutionFlowMode = chatSlot.execution_flow_mode || 'interleaved_chain'
  const flowMode: ExecutionFlowMode = pillar === 'unified_thinking' ? 'unified_thinking' : rawFlowMode
  const cardStyle: ChainCardStyle = chatSlot.chain_card_style || 'subtle_surface'
  const borderStyle: ChainBorderStyle = chatSlot.chain_border_style || 'hairline'
  const bgFill: ChainBgFill = chatSlot.chain_bg_fill || 'surface_tint'
  const connectorStyle: ChainConnectorStyle = chatSlot.chain_connector_style || 'solid_rail'
  const radiusStyle: ChainRadiusStyle = chatSlot.chain_radius_style || 'inherit'
  const paddingStyle: ChainPaddingStyle = chatSlot.chain_padding_style || 'balanced'
  const showNotes = chatSlot.show_intermediate_notes !== false
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as LoaderVariant
  const loadingStatusChrome = resolveComponentChrome(chatSlot, 'loading_status', {
    padIfStyled: 'px-2.5 py-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const loaderGlyphChrome = resolveComponentChrome(chatSlot, 'loader_glyph', {
    padIfStyled: 'p-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })

  const visibleTimeline = useMemo(
    () =>
      timeline.filter((entry) => {
        if (entry.kind === 'thinking') return showThinking && Boolean(entry.text.trim())
        if (entry.kind === 'note') return showNotes && Boolean(entry.text.trim())
        if (entry.kind === 'tools') return chatSlot.activity_style !== 'hidden' && entry.tools.length > 0
        return false
      }),
    [timeline, showThinking, showNotes, chatSlot.activity_style],
  )

  const breakdownLabel = useMemo(() => {
    let thoughts = 0
    let tools = 0
    let notes = 0
    for (const item of visibleTimeline) {
      if (item.kind === 'thinking') thoughts += 1
      else if (item.kind === 'tools') tools += item.tools.length
      else if (item.kind === 'note') notes += 1
    }
    const parts: string[] = []
    if (thoughts > 0) parts.push(`${thoughts} ${thoughts === 1 ? 'thought' : 'thoughts'}`)
    if (tools > 0) parts.push(`${tools} ${tools === 1 ? 'tool' : 'tools'}`)
    if (notes > 0) parts.push(`${notes} ${notes === 1 ? 'update' : 'updates'}`)
    if (thoughtDurationLabel) parts.push(thoughtDurationLabel)
    return parts.join(' · ')
  }, [visibleTimeline, thoughtDurationLabel])

  const hasBody =
    visibleTimeline.length > 0 ||
    Boolean(extraSections) ||
    Boolean(showThinking && aggregatedThinking.trim()) ||
    aggregatedTools.length > 0

  if (chatSlot.thinking_style === 'hidden') return null
  if (!isLive && !hasBody) return null

  // Pillar 3: Unified Calm Thinking (ChatGPT-style) — single Thinking/Working animation + optional interim words, ZERO tool call clutter
  if (flowMode === 'unified_thinking') {
    const latestNote = showNotes
      ? [...timeline].reverse().find((e) => e.kind === 'note' && e.text.trim())
      : undefined
    const hasUnifiedReasoning = showThinking && Boolean(aggregatedThinking.trim())
    const thoughtHeading = thoughtDurationLabel
      ? `Thought for ${thoughtDurationLabel}`
      : 'Thought'

    if (isLive && isRunning) {
      return (
        <div className="mb-3 flex min-w-0 flex-col gap-2" data-execution-flow="unified_thinking">
          <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
            <LoadingStatusBar
              loadingStyle={chatSlot.loading_style}
              loaderVariant={loaderVariant}
              label={liveStatusText}
              elapsedLabel={elapsedLabel}
              active={true}
              chromeClass={loadingStatusChrome}
              loaderChromeClass={loaderGlyphChrome}
            />
            {headerBadges}
          </div>
          {latestNote && latestNote.kind === 'note' && (
            <p className="text-[12.5px] leading-relaxed text-[var(--muted)]">
              {latestNote.text}
            </p>
          )}
          {extraSections}
        </div>
      )
    }

    if (!hasUnifiedReasoning && !extraSections && !headerBadges) return null

    return (
      <div className="mb-2.5 flex min-w-0 flex-col gap-2" data-execution-flow="unified_thinking">
        {(hasUnifiedReasoning || headerBadges) && (
          <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
            {hasUnifiedReasoning ? (
              <button
                type="button"
                aria-expanded={open}
                onClick={() => onOpenChange(!open)}
                className={cn(
                  'group/unified inline-flex cursor-pointer items-center gap-1.5 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
                  loadingStatusChrome,
                )}
              >
                <BrainIcon size={12.5} className="shrink-0 opacity-75" style={{ color: 'var(--accent)' }} />
                <span className="font-medium text-[var(--fg)]/80">{thoughtHeading}</span>
                <ChevronDown
                  size={12.5}
                  className={cn('opacity-60 transition-transform duration-200', open && 'rotate-180')}
                />
              </button>
            ) : (
              <span />
            )}
            {headerBadges}
          </div>
        )}
        {hasUnifiedReasoning && (
          <AgentDisclosure open={open}>
            <div className="pt-1">
              <ChainThoughtNode
                entry={{
                  id: 'unified-thought',
                  kind: 'thinking',
                  text: aggregatedThinking,
                  durationMs: thoughtDurationSeconds ? thoughtDurationSeconds * 1000 : undefined,
                  active: false,
                }}
                chatSlot={chatSlot}
                defaultExpanded={true}
              />
            </div>
          </AgentDisclosure>
        )}
        {extraSections}
      </div>
    )
  }

  // Dedicated Stretchtext compact presentation (preserved cleanly for completed single-summary turns)
  if (!isLive && chatSlot.thinking_style === 'aimran_stretchtext' && flowMode === 'grouped_legacy') {
    return (
      <div className="mb-3 rounded-[var(--radius)] border border-[var(--border)]/75 bg-[var(--surface)]/65 px-3.5 py-2.5">
        <Stretchtext
          size={13}
          kicker={summaryText}
          mainColor="var(--accent)"
          secondaryColor="color-mix(in srgb, var(--accent) 30%, var(--surface))"
          toggleLabel="Expand all"
          collapseLabel="Collapse"
          segments={[
            { kind: 'text', text: 'Zenko completed ' },
            ...(showThinking && aggregatedThinking.trim()
              ? [
                  {
                    kind: 'expand' as const,
                    id: 'reasoning',
                    trigger: thoughtDurationLabel ? `reasoning (${thoughtDurationLabel})` : 'reasoning',
                    detail: ` — ${aggregatedThinking.slice(0, 360)}`,
                  },
                  ...(aggregatedTools.length > 0 ? [{ kind: 'text' as const, text: ' and ' }] : []),
                ]
              : []),
            ...(aggregatedTools.length > 0
              ? [
                  {
                    kind: 'expand' as const,
                    id: 'tools',
                    trigger: `${aggregatedTools.length} ${aggregatedTools.length === 1 ? 'tool call' : 'tool calls'}`,
                    detail: ` (${aggregatedTools.map((t) => `${t.name}${t.duration_ms ? ` ${t.duration_ms}ms` : ''}`).join(', ')})`,
                  },
                ]
              : []),
            { kind: 'text', text: '.' },
          ]}
        />
      </div>
    )
  }

  const surfaceClasses = cn(
    CHAIN_CARD_CLASS[cardStyle] || CHAIN_CARD_CLASS.subtle_surface,
    CHAIN_RADIUS_CLASS[radiusStyle] || '',
    cardStyle === 'transparent' ? 'p-0' : CHAIN_PADDING_CLASS[paddingStyle] || CHAIN_PADDING_CLASS.comfortable,
    CHAIN_BORDER_CLASS[borderStyle] || CHAIN_BORDER_CLASS.hairline,
    CHAIN_BG_CLASS[bgFill] || CHAIN_BG_CLASS.surface_tint,
  )

  const containerClass = cn(
    'mb-3 min-w-0 flex flex-col gap-2 transition-colors',
    flowMode === 'split_two_cards' && open
      ? 'border-0 bg-transparent p-0'
      : flowMode === 'live_summary_bar'
        ? cn(
            'rounded-[var(--radius)] border border-[var(--border)]/75 bg-[color-mix(in_srgb,var(--surface)_52%,transparent)] px-3 py-1.5',
            CHAIN_RADIUS_CLASS[radiusStyle] || '',
          )
        : surfaceClasses,
  )

  const HEADER_ICONS: Partial<Record<ExecutionFlowMode, ReactNode>> = {
    tui_stream: <Terminal size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />,
    step_cards: <GitBranch size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />,
    split_two_cards: <Layers size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />,
    live_summary_bar: <Minus size={12.5} className="shrink-0" style={{ color: 'var(--accent)' }} />,
  }

  const renderHeaderIcon = () =>
    HEADER_ICONS[flowMode] ?? <Clock size={12.5} className="shrink-0 opacity-75" />

  const renderChronologicalNode = (
    entry: ExecutionTimelineEntry,
    idx: number,
    total: number,
    compact = false,
  ) => {
    const isLast = idx === total - 1
    const isLiveLatest = isLive && isLast
    const nodeBody =
      entry.kind === 'thinking' ? (
        <ChainThoughtNode
          entry={entry}
          chatSlot={chatSlot}
          defaultExpanded={Boolean(entry.active || isLiveLatest || total <= 3)}
          compact={compact}
        />
      ) : entry.kind === 'note' ? (
        <ChainNoteNode entry={entry} compact={compact} />
      ) : entry.kind === 'compaction' ? (
        <div className="font-mono text-[11px] text-[var(--muted)]">
          Context compacted · {entry.compactedEventsCount} earlier events summarized
        </div>
      ) : (
        <ChainToolsNode
          tools={entry.tools}
          chatSlot={chatSlot}
          isLive={isLive}
          onRetryTool={onRetryTool}
        />
      )

    if (connectorStyle === 'tree_ascii') {
      return (
        <div key={entry.id} className="flex min-w-0 items-start gap-2">
          <span className="mt-0.5 shrink-0 select-none font-mono text-[11px] text-[var(--muted)]/55">
            {isLast && !(isLive && isRunning) ? '└─' : '├─'}
          </span>
          <div className="min-w-0 flex-1">{nodeBody}</div>
        </div>
      )
    }

    if (connectorStyle === 'step_nodes') {
      return (
        <div key={entry.id} className="relative flex min-w-0 items-start gap-2.5">
          <div className="flex shrink-0 flex-col items-center self-stretch">
            <span className="mt-0.5 inline-flex h-5 min-w-5 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--card)] px-1 font-mono text-[9.5px] font-semibold tabular-nums text-[var(--accent)]">
              {String(idx + 1).padStart(2, '0')}
            </span>
            {(!isLast || (isLive && isRunning)) && (
              <span className="my-1 w-px flex-1 bg-[var(--border)]" />
            )}
          </div>
          <div className="min-w-0 flex-1 pb-1.5">{nodeBody}</div>
        </div>
      )
    }

    return (
      <div key={entry.id} className="min-w-0">
        {nodeBody}
      </div>
    )
  }

  const FLOW_BODY_RENDERERS: Record<ExecutionFlowMode, () => ReactNode> = {
    unified_thinking: () => null,

    split_two_cards: () => (
      <SplitTwoCardsBody
        entries={visibleTimeline}
        chatSlot={chatSlot}
        isLive={isLive}
        isRunning={isRunning}
        liveStatusText={liveStatusText}
        elapsedLabel={elapsedLabel}
        thoughtDurationLabel={thoughtDurationLabel || elapsedLabel}
        showThinking={showThinking}
        showNotes={showNotes}
        cardSurfaceClass={surfaceClasses}
        extraSections={extraSections}
        onRetryTool={onRetryTool}
      />
    ),

    live_summary_bar: () => (
      <div
        className={cn(
          'mt-1.5 min-w-0 flex flex-col gap-2 border-t border-[var(--border)]/60 pt-2',
          CHAIN_CONNECTOR_WRAPPER_CLASS[connectorStyle] || CHAIN_CONNECTOR_WRAPPER_CLASS.solid_rail,
        )}
      >
        {visibleTimeline.map((entry, idx) =>
          renderChronologicalNode(entry, idx, visibleTimeline.length, true),
        )}
        {extraSections}
      </div>
    ),

    interleaved_chain: () => (
      <div
        className={cn(
          'mt-1 min-w-0 flex flex-col gap-2.5',
          CHAIN_CONNECTOR_WRAPPER_CLASS[connectorStyle] || CHAIN_CONNECTOR_WRAPPER_CLASS.solid_rail,
        )}
      >
        {visibleTimeline.map((entry, idx) =>
          renderChronologicalNode(entry, idx, visibleTimeline.length),
        )}
        {extraSections}
        {isLive && isRunning && visibleTimeline.length > 0 && (
          <div className="flex min-w-0 items-center gap-2 pt-0.5">
            {connectorStyle === 'tree_ascii' && (
              <span className="shrink-0 select-none font-mono text-[11px] text-[var(--muted)]/55">
                └─
              </span>
            )}
            <LoadingStatusBar
              loadingStyle={chatSlot.loading_style}
              loaderVariant={loaderVariant}
              label={liveStatusText}
              elapsedLabel={elapsedLabel}
              active={true}
            />
          </div>
        )}
      </div>
    ),

    uistacks_agent_thread: () => (
      <div className="mt-1.5 flex min-w-0 flex-col">
        {visibleTimeline.map((entry, idx) => {
          const isLast = idx === visibleTimeline.length - 1
          const hasNext = !isLast || (isLive && isRunning)
          const badgeIcon =
            entry.kind === 'thinking' ? (
              <BrainIcon size={11.5} className="text-[var(--accent)]" />
            ) : entry.kind === 'note' ? (
              <MessageSquare size={11.5} className="text-[var(--fg)]" />
            ) : entry.kind === 'compaction' ? (
              <Layers size={11.5} className="text-[var(--muted)]" />
            ) : (
              <Wrench size={11.5} className="text-[var(--accent)]" />
            )
          const heading =
            entry.kind === 'thinking'
              ? `Thought${entry.durationMs ? ` · ${formatShortMs(entry.durationMs)}` : ''}`
              : entry.kind === 'note'
                ? 'Agent Update'
                : entry.kind === 'compaction'
                  ? 'Context Compacted'
                  : `${entry.tools.length} ${entry.tools.length === 1 ? 'Tool Call' : 'Tool Calls'}`
          return (
            <div key={entry.id} className="flex min-w-0 items-stretch gap-3">
              <div className="flex shrink-0 flex-col items-center">
                <span className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-full border border-[var(--border)] bg-[var(--surface)] shadow-xs">
                  {badgeIcon}
                </span>
                {hasNext && <span className="my-1 w-[1.5px] flex-1 rounded-full bg-[var(--border)]" />}
              </div>
              <div className="min-w-0 flex-1 pb-3">
                <div className="mb-1 flex items-center gap-2 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                  <span className="font-semibold text-[var(--fg)]/85">{heading}</span>
                  <span>#{idx + 1}</span>
                </div>
                {entry.kind === 'thinking' ? (
                  <ChainThoughtNode
                    entry={entry}
                    chatSlot={chatSlot}
                    defaultExpanded={Boolean(entry.active || (isLive && isLast))}
                  />
                ) : entry.kind === 'note' ? (
                  <ChainNoteNode entry={entry} />
                ) : entry.kind === 'compaction' ? (
                  <div className="font-mono text-[11px] text-[var(--muted)]">
                    Compacted {entry.compactedEventsCount} earlier events into session summary.
                  </div>
                ) : (
                  <ChainToolsNode
                    tools={entry.tools}
                    chatSlot={chatSlot}
                    isLive={isLive}
                    onRetryTool={onRetryTool}
                  />
                )}
              </div>
            </div>
          )
        })}
        {extraSections && <div className="pl-9 pt-1">{extraSections}</div>}
        {isLive && isRunning && visibleTimeline.length > 0 && (
          <div className="flex min-w-0 items-center gap-3 pt-0.5">
            <span className="grid size-6 shrink-0 place-items-center rounded-full border border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_12%,var(--surface))]">
              <span className="size-2 animate-pulse rounded-full bg-[var(--accent)]" />
            </span>
            <LoadingStatusBar
              loadingStyle={chatSlot.loading_style}
              loaderVariant={loaderVariant}
              label={liveStatusText}
              elapsedLabel={elapsedLabel}
              active={true}
            />
          </div>
        )}
      </div>
    ),

    tui_stream: () => (
      <TuiStreamBody
        entries={visibleTimeline}
        showThinking={showThinking}
        showNotes={showNotes}
        isLive={isLive}
        isRunning={isRunning}
        liveStatusText={liveStatusText}
        extraSections={extraSections}
      />
    ),

    step_cards: () => {
      const rounds = buildStepGroups(visibleTimeline)
      return (
        <div className="mt-1 min-w-0 flex flex-col gap-2">
          {rounds.map((round, roundIdx) => {
            const toolCount = round.reduce(
              (acc, item) => acc + (item.kind === 'tools' ? item.tools.length : 0),
              0,
            )
            const hasThink = round.some((i) => i.kind === 'thinking')
            const hasNote = round.some((i) => i.kind === 'note')
            const tags = [
              hasThink ? 'thought' : null,
              toolCount > 0 ? `${toolCount} ${toolCount === 1 ? 'tool' : 'tools'}` : null,
              hasNote ? 'update' : null,
            ]
              .filter(Boolean)
              .join(' · ')

            return (
              <div
                key={`step-round-${roundIdx}`}
                className="min-w-0 rounded-[var(--radius-sm)] border border-[var(--border)]/85 bg-[color-mix(in_srgb,var(--card)_72%,transparent)] p-2.5"
              >
                <div className="mb-2 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]/60 pb-1.5 font-mono text-[10.5px]">
                  <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--fg)]/90">
                    <span className="rounded bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-1.5 py-0.5 text-[10px] tabular-nums text-[var(--accent)]">
                      STEP {String(roundIdx + 1).padStart(2, '0')}
                    </span>
                    {tags && <span className="text-[var(--muted)]">{tags}</span>}
                  </span>
                </div>
                <div className="min-w-0 flex flex-col gap-2">
                  {round.map((entry, idx) => renderChronologicalNode(entry, idx, round.length))}
                </div>
              </div>
            )
          })}
          {extraSections}
          {isLive && isRunning && visibleTimeline.length > 0 && (
            <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_4%,transparent)] px-3 py-2">
              <LoadingStatusBar
                loadingStyle={chatSlot.loading_style}
                loaderVariant={loaderVariant}
                label={liveStatusText}
                elapsedLabel={elapsedLabel}
                active={true}
              />
            </div>
          )}
        </div>
      )
    },

    compact_rail: () => (
      <div
        className={cn(
          'mt-1 min-w-0 flex flex-col gap-1',
          connectorStyle === 'solid_rail' && 'border-l border-[var(--border)] pl-2.5',
          connectorStyle === 'dotted_rail' && 'border-l border-dotted border-[var(--border-strong)] pl-2.5',
        )}
      >
        {visibleTimeline.map((entry, idx) => (
          <CompactRailRow
            key={entry.id}
            entry={entry}
            index={idx}
            isLast={idx === visibleTimeline.length - 1}
            connectorStyle={connectorStyle}
            chatSlot={chatSlot}
            isLive={isLive}
            onRetryTool={onRetryTool}
          />
        ))}
        {extraSections && <div className="pt-1.5">{extraSections}</div>}
        {isLive && isRunning && visibleTimeline.length > 0 && (
          <div className="pt-1 pl-1">
            <LoadingStatusBar
              loadingStyle={chatSlot.loading_style}
              loaderVariant={loaderVariant}
              label={liveStatusText}
              elapsedLabel={elapsedLabel}
              active={true}
            />
          </div>
        )}
      </div>
    ),

    grouped_legacy: () => (
      <div className="mt-1 min-w-0 flex flex-col gap-3 border-l border-[var(--border)] pl-3.5">
        {showThinking && aggregatedThinking.trim() && (
          <ChainThoughtNode
            entry={{
              id: 'legacy-thought',
              kind: 'thinking',
              text: aggregatedThinking,
              durationMs: thoughtDurationSeconds ? thoughtDurationSeconds * 1000 : undefined,
              active: isLive && isRunning,
            }}
            chatSlot={chatSlot}
            defaultExpanded={true}
          />
        )}
        {extraSections}
        {chatSlot.activity_style !== 'hidden' &&
          (activityItems.length > 0 || aggregatedTools.length > 0) && (
            <div className="min-w-0 flex flex-col gap-1.5">
              <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                Agent Activity
                {aggregatedTools.length > 0 ? ` (${aggregatedTools.length})` : ''}
              </span>
              <ActivityDisplay
                style={chatSlot.activity_style}
                items={activityItems}
                tools={aggregatedTools}
                status={isLive && isRunning ? 'working' : 'complete'}
                statusLabel={isLive ? liveStatusText : summaryText}
                durationSeconds={thoughtDurationSeconds}
                durationLabel={thoughtDurationLabel || elapsedLabel}
                defaultOpen={true}
                diffStyle={chatSlot.diff_style}
                shellStyle={chatSlot.shell_style}
                fileTreeStyle={chatSlot.file_tree_style}
                webSearchStyle={chatSlot.web_search_style}
                onRetryTool={onRetryTool}
              />
            </div>
          )}
      </div>
    ),
    chatcn_trace_group: () => (
      <div className="mt-2 flex flex-col gap-2">
        <ChatCnTraceGroup
          title={summaryText}
          stepCount={visibleTimeline.length}
          status={isLive && isRunning ? 'running' : 'ok'}
          durationLabel={thoughtDurationLabel || elapsedLabel}
          defaultOpen
        >
          {visibleTimeline.map((entry) => {
            if (entry.kind === 'thinking') {
              return (
                <ChatCnReasoning
                  key={entry.id}
                  text={entry.text}
                  durationLabel={formatShortMs(entry.durationMs) || undefined}
                  active={Boolean(entry.active)}
                  defaultOpen={Boolean(entry.active)}
                />
              )
            }
            if (entry.kind === 'note') {
              return (
                <ChatCnTrace
                  key={entry.id}
                  title="Agent commentary"
                  subtitle={entry.text.slice(0, 68)}
                  defaultOpen
                >
                  <p className="whitespace-pre-wrap text-[12px] text-[var(--fg)]/90">{entry.text}</p>
                </ChatCnTrace>
              )
            }
            if (entry.kind === 'compaction') {
              return (
                <ChatCnTrace
                  key={entry.id}
                  title="Context compacted"
                  subtitle={`${entry.compactedEventsCount} earlier events summarized`}
                >
                  <p className="font-mono text-[11px] text-[var(--muted)]">
                    Compacted {entry.compactedEventsCount} earlier events into session summary.
                  </p>
                </ChatCnTrace>
              )
            }
            return (
              <div key={entry.id} className="flex flex-col gap-1.5">
                {entry.tools.map((t) => {
                  const isDelegate = t.name.toLowerCase().includes('subagent') || t.name.toLowerCase().includes('delegate')
                  return (
                    <div key={t.id} className="flex flex-col gap-1">
                      {isDelegate && (
                        <ChatCnHandoff
                          fromAgent="Zenko Lead"
                          toAgent={extractJsonField(t.args_preview, ['role', 'agent']) || 'Subagent'}
                          reason={extractJsonField(t.args_preview, ['goal', 'task']) || undefined}
                        />
                      )}
                      <ChatCnToolCall
                        tool={{
                          id: t.id,
                          name: t.name,
                          args_preview: t.args_preview,
                          status: t.status,
                          duration_ms: t.duration_ms,
                          content: t.diff || t.content,
                        }}
                      />
                    </div>
                  )
                })}
              </div>
            )
          })}
        </ChatCnTraceGroup>
        {extraSections}
      </div>
    ),
  }

  return (
    <div className={containerClass} data-execution-flow={flowMode}>
      {/* Unified Header Row */}
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => hasBody && onOpenChange(!open)}
          className={cn(
            'group/steps inline-flex min-w-0 flex-wrap items-center gap-2 text-left text-[12.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
            hasBody && 'cursor-pointer',
            chatSlot.thinking_style === 'minimal_bar' &&
              'rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 font-mono text-[11px]',
          )}
        >
          {isLive && isRunning ? (
            <LoadingStatusBar
              loadingStyle={chatSlot.loading_style}
              loaderVariant={loaderVariant}
              label={liveStatusText}
              elapsedLabel={elapsedLabel}
              active={true}
              chromeClass={loadingStatusChrome}
              loaderChromeClass={loaderGlyphChrome}
            />
          ) : (
            <>
              {renderHeaderIcon()}
              <span className="font-medium tabular-nums text-[var(--fg)]/90">{summaryText}</span>
              {breakdownLabel && (
                <span className="font-mono text-[10.5px] text-[var(--muted)]/80">
                  {breakdownLabel}
                </span>
              )}
            </>
          )}
          {hasBody && (
            <span className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--muted)]/70 transition-colors group-hover/steps:text-[var(--accent)]">
              <span>{open ? 'Hide' : 'Show'}</span>
              <ChevronDown
                size={13}
                className={cn('transition-transform duration-200', open && 'rotate-180')}
              />
            </span>
          )}
        </button>
        {headerBadges}
      </div>

      {/* Collapsible Unified Chronological Execution Hierarchy */}
      {hasBody && (
        <AgentDisclosure open={open}>
          {(FLOW_BODY_RENDERERS[flowMode] || FLOW_BODY_RENDERERS.interleaved_chain)()}
        </AgentDisclosure>
      )}
    </div>
  )
}
