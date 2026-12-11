/**
 * Live interactive Appearance Studio previews for ChatCN Rich Content,
 * Specialized Tools, Planning & Agents, and Notices & Telemetry components.
 *
 * Every preview strictly inherits Zenko's active global 60/30/10 theme, icon family,
 * and Chat Page chrome settings (borders, corners, backgrounds).
 */
import { createContext, useEffect, useState, type ReactNode } from 'react'
import { Brain, FileText, FolderSearch, Globe, Pencil, Plug, Terminal, Wrench } from 'lucide-react'
import type { UiCustomization } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  ANSI_OUTPUT_VARIANT_CLASS,
  HANDOFF_VARIANT_CLASS,
  JSON_VIEWER_VARIANT_CLASS,
  MATH_VARIANT_CLASS,
  MERMAID_VARIANT_CLASS,
} from '@/lib/variant-styles'
import { splitIntoStreamingSegments } from '@/lib/elements'
import { cn } from '@/lib/utils'
import {
  parseUnifiedDiffToBeuiLines,
} from '@/components/chat/ChatCnToolRenderer'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import { ApprovalCard as BeuiApprovalCard } from '@/components/beui-kit/components/agents/approval-card'
import { ToolApproval as BeuiToolApproval, ToolApprovalCode as BeuiToolApprovalCode } from '@/components/beui-kit/components/agents/tool-approval'
import { ToolResult as BeuiToolResult, ToolResultOutput as BeuiToolResultOutput } from '@/components/beui-kit/components/agents/tool-result'
import { Citations as BeuiCitations } from '@/components/beui-kit/components/agents/citations'
import { CodeBlock as BeuiCodeBlock } from '@/components/beui-kit/components/agents/code-block'
import { FileDiff as BeuiFileDiff } from '@/components/beui-kit/components/agents/file-diff'
import { StreamingResponse as BeuiStreamingResponse } from '@/components/beui-kit/components/agents/streaming-response'
import { TodoList as BeuiTodoList } from '@/components/beui-kit/components/agents/todo-list'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { StreamingText } from '@/components/ui/chatcn/streaming-text'
import { CodeBlock } from '@/components/ui/chatcn/code-block'
import { InlineCode } from '@/components/ui/chatcn/inline-code'
import { Table } from '@/components/ui/chatcn/table'
import { MathFormula } from '@/components/ui/chatcn/math'
import { Mermaid } from '@/components/ui/chatcn/mermaid'
import { FileCard } from '@/components/ui/chatcn/file-card'
import { JsonViewer } from '@/components/ui/chatcn/json-viewer'
import { AnsiOutput } from '@/components/ui/chatcn/ansi-output'
import { Snippet } from '@/components/ui/chatcn/snippet'
import { Sources } from '@/components/ui/chatcn/sources'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import { Trace, TraceStep } from '@/components/ui/chatcn/trace'
import { TraceGroup } from '@/components/ui/chatcn/trace-group'
import { ToolWebFetch } from '@/components/ui/chatcn/tool-web-fetch'
import { ToolWebSearch } from '@/components/ui/chatcn/tool-web-search'
import { ToolBrowser } from '@/components/ui/chatcn/tool-browser'
import { ToolMemory } from '@/components/ui/chatcn/tool-memory'
import { ToolFileRead } from '@/components/ui/chatcn/tool-file-read'
import { ToolFileEdit } from '@/components/ui/chatcn/tool-file-edit'
import { ToolFileWrite } from '@/components/ui/chatcn/tool-file-write'
import { ToolSearchCode } from '@/components/ui/chatcn/tool-search-code'
import { ToolBash } from '@/components/ui/chatcn/tool-bash'
import { ToolCodeExec } from '@/components/ui/chatcn/tool-code-exec'
import { ToolMcp } from '@/components/ui/chatcn/tool-mcp'
import { ToolFallback } from '@/components/ui/chatcn/tool-fallback'
import { ChangedFiles } from '@/components/ui/chatcn/changed-files'
import { TestResults } from '@/components/ui/chatcn/test-results'
import { StackTrace } from '@/components/ui/chatcn/stack-trace'
import { Plan } from '@/components/ui/chatcn/plan'
import { TodoList } from '@/components/ui/chatcn/todo-list'
import { Task } from '@/components/ui/chatcn/task'
import { Subagent } from '@/components/ui/chatcn/subagent'
import { Handoff } from '@/components/ui/chatcn/handoff'
import { AgentCard } from '@/components/ui/chatcn/agent-card'
import { Questionnaire } from '@/components/ui/chatcn/questionnaire'
import { CommitCard } from '@/components/ui/chatcn/commit-card'
import { ResearchProgress } from '@/components/ui/chatcn/research-progress'
import { RetrievedChunks } from '@/components/ui/chatcn/retrieved-chunks'
import { FollowUps } from '@/components/ui/chatcn/follow-ups'
import { ConfirmationCard } from '@/components/ui/chatcn/confirmation-card'
import { BackgroundRun } from '@/components/ui/chatcn/background-run'
import { GenerationStats } from '@/components/ui/chatcn/generation-stats'
import { MemoryChip } from '@/components/ui/chatcn/memory-chip'
import {
  AiElementsAgent,
  AiElementsArtifact,
  AiElementsChainOfThought,
  AiElementsCommit,
  AiElementsConfirmation,
  AiElementsEnvironmentVariables,
  AiElementsFileTree,
  AiElementsPackageInfo,
  AiElementsPlan,
  AiElementsQueue,
  AiElementsSchemaDisplay,
  AiElementsSnippet,
  AiElementsSources,
  AiElementsStackTrace,
  AiElementsSuggestions,
  AiElementsTask,
  AiElementsTestResults,
  AiElementsTool,
} from '@/components/ai-elements'
import { CostDisplay } from '@/components/ui/chatcn/cost-display'
import { BeuiProAgentChatCredits } from '@/components/beui-pro'
import { BeautifulUiApprovalCard, BeautifulUiToolChips } from '@/components/beautifului/BeautifulUiKit'
import { SiteFavicon } from '@/components/ui/SiteFavicon'
import { SystemNotice } from '@/components/ui/chatcn/system-notice'
import { RateLimitBanner } from '@/components/ui/chatcn/rate-limit-banner'
import { SafetyNotice } from '@/components/ui/chatcn/safety-notice'
import { AgentNotification } from '@/components/ui/chatcn/agent-notification'
import { ShadcnCodeBlock, ShadcnQuestionnaire, ShadcnTrace } from '@/components/ui/shadcn-variants'
import {
  UiStacksApprovalRequest,
  UiStacksAttachment,
  UiStacksChecksList,
  UiStacksCitation,
  UiStacksCitationRow,
  UiStacksClarifyingQuestion,
  UiStacksPlanCard,
  UiStacksRedactedText,
  UiStacksReviewStack,
  UiStacksStreamingTable,
  UiStacksWebSearchProgress,
} from '@/components/uistacks'
import {
  HalaskaAvatar,
  HalaskaBadge,
  HalaskaCopyInput,
  HalaskaStack,
  HalaskaStreamingText,
  HalaskaTable,
  HalaskaText,
} from '@/components/halaska/halaska-kit'
import { TransitionsStreamingText } from '@/components/transitions/TransitionsPack'
import { CopyCommand } from '@/components/aimran/copy-command'
import { SmoothUiResponse, SmoothUiSources, SmoothUiTaskList } from '@/components/smoothui/ai-extras'
import { CodeBlock as RareUiCodeBlock } from '@/components/rareui/code-block'
import { StreamingResponse as RareUiStreamingResponse } from '@/components/rareui/streaming-response'
import { WebSearch as RareUiWebSearch } from '@/components/rareui/web-search'
import { RareUiTaskList } from '@/components/rareui/task-list-and-toast'
import KokonutAICitations from '@/components/kokonutui/ai-citations'
import KokonutAIDiffReview, { unifiedDiffToKokonutFiles } from '@/components/kokonutui/ai-diff-review'
import KokonutAIToolApproval from '@/components/kokonutui/ai-tool-approval'
import KokonutAIToolCalls from '@/components/kokonutui/ai-tool-calls'
import { KokonutPlan, KokonutTerminal, KokonutTodo } from '@/components/kokonutui/ai-extended'
import { AiCssInlineCitations, AiCssStreamingText } from '@/components/aicss/AiCssKit'
import {
  LiveOrchestratorPill,
  ZenkoActivityBadgesBar,
  type ZenkoActivityBadgeItem,
} from '@/components/chat/ZenkoActivityBadges'
import {
  AuiAgentPlan,
  AuiApprovalCard,
  AuiRetrievalChunks,
} from '@/components/assistant-ui/elements/extended-elements'
import { StreamingText as AuiStreamingText } from '@/components/assistant-ui/elements/streaming-text'
import { DataTable as AuiDataTable } from '@/components/assistant-ui/elements/data-table'
import { ToolCall as AuiToolCall } from '@/components/assistant-ui/elements/tool-call'
import { ToolTimeline as AuiToolTimeline } from '@/components/assistant-ui/elements/tool-timeline'
import { RunActivity as AuiRunActivity } from '@/components/assistant-ui/elements/run-activity'
import { PermissionGrant as AuiPermissionGrant } from '@/components/assistant-ui/elements/permission-grant'
import { WebSearch as AuiWebSearch } from '@/components/assistant-ui/elements/web-search'
import { CodeDiff as AuiCodeDiff } from '@/components/assistant-ui/elements/code-diff'
import { ReviewableDiff as AuiReviewableDiff } from '@/components/assistant-ui/elements/reviewable-diff'
import { TerminalBlock as AuiTerminalBlock } from '@/components/assistant-ui/elements/terminal-block'
import { CodeRunner as AuiCodeRunner } from '@/components/assistant-ui/elements/code-runner'
import { FileTree as AuiFileTree } from '@/components/assistant-ui/elements/file-tree'
import { TodoList as AuiTodoList } from '@/components/assistant-ui/elements/todo-list'
import { OptionList as AuiOptionList } from '@/components/assistant-ui/elements/option-list'
import { QuestionFlow as AuiQuestionFlow } from '@/components/assistant-ui/elements/question-flow'
import { MemoryChips as AuiMemoryChips } from '@/components/assistant-ui/elements/memory-chips'
import { ErrorState as AuiErrorState } from '@/components/assistant-ui/elements/error-state'
import { StoppedRun as AuiStoppedRun } from '@/components/assistant-ui/elements/stopped-run'
import {
  KobraCodeBlock,
  KobraPlanCard,
  KobraQuestionCard,
  KobraStreamingText,
  KobraTaskList,
} from '@/components/kobra'
import { InteriorStreamingText } from '@/components/interior/streaming-text'
import { InteriorTaskSteps } from '@/components/interior/task-steps'
import { DissolveTaskList } from '@/components/dissolve/task-check'
import { BeuiProDiffReviewFiles, BeuiProQuestionnaire } from '@/components/beui-pro'
import { CodeBlock as EaseCodeBlock } from '@/components/easeui/code-block'
import {
  Table as EaseTable,
  TableBody as EaseTableBody,
  TableCell as EaseTableCell,
  TableHead as EaseTableHead,
  TableHeader as EaseTableHeader,
  TableRow as EaseTableRow,
} from '@/components/easeui/table'
import { StreamingResponse as EaseStreamingResponse } from '@/components/easeui/streaming-response'
import { ToolChip as EaseToolChip } from '@/components/easeui/tool-chip'
import { ToolApproval as EaseToolApproval } from '@/components/easeui/tool-approval'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import {
  Alert as BeuiMotionAlert,
  AlertContent as BeuiMotionAlertContent,
  AlertDescription as BeuiMotionAlertDescription,
  AlertIcon as BeuiMotionAlertIcon,
  AlertTitle as BeuiMotionAlertTitle,
} from '@/components/beui-kit/components/motion/alert'
import { AnimatedToastStack as BeuiAnimatedToastStack } from '@/components/beui-kit/components/motion/animated-toast-stack'
import {
  FileTree as BeuiFileTree,
  FileTreeFile as BeuiFileTreeFile,
  FileTreeFolder as BeuiFileTreeFolder,
} from '@/components/beui-kit/components/motion/file-tree'
import { ZenkoAssistantHeader } from '@/components/chat/ChatStream'

export const PreviewChromeKeyContext = createContext<string | null>(null)

export function ChatCnPreviewStage({
  ui,
  children,
  maxWidth = 'max-w-[640px]',
  paintCanvas = false,
}: {
  ui: UiCustomization
  children: ReactNode
  maxWidth?: string
  /** Only true for Canvas Layout preview so single-component cards never get nested borders. */
  paintCanvas?: boolean
}) {
  const chatSlot = ui.components.chat_page
  if (paintCanvas) {
    return (
      <div
        data-chat-bg={chatSlot.background || 'clean'}
        className={`zenko-chat-bg w-full ${maxWidth} rounded-xl border border-[var(--border)]/50 bg-[var(--bg)] p-5`}
      >
        {children}
      </div>
    )
  }
  return <div className={`w-full ${maxWidth}`}>{children}</div>
}

function HalaskaTablePreview({ chrome }: { chrome?: string }) {
  const [tab, setTab] = useState<'default' | 'rich' | 'numbers'>('default')
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-1.5">
        {(
          [
            { id: 'default', label: 'Default' },
            { id: 'rich', label: 'Rich Cells' },
            { id: 'numbers', label: 'Numbers' },
          ] as const
        ).map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setTab(item.id)}
            className={cn(
              'cursor-pointer rounded-md border px-2.5 py-1 font-mono text-[11px] transition-colors',
              tab === item.id
                ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--fg)]'
                : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {item.label}
          </button>
        ))}
      </div>
      {tab === 'rich' ? (
        <HalaskaTable
          className={chrome}
          columns={['Ticket', 'Owner', 'Status']}
          rows={[
            [
              '#4821',
              <HalaskaStack key="s1" direction="row" gap={8} align="center">
                <HalaskaAvatar name="Sam Keller" size={20} />
                <HalaskaText size="sm">Sam Keller</HalaskaText>
              </HalaskaStack>,
              <HalaskaBadge key="b1" variant="warning">
                Needs approval
              </HalaskaBadge>,
            ],
            [
              '#4822',
              <HalaskaStack key="s2" direction="row" gap={8} align="center">
                <HalaskaAvatar name="Dana Ruiz" size={20} />
                <HalaskaText size="sm">Dana Ruiz</HalaskaText>
              </HalaskaStack>,
              <HalaskaBadge key="b2" variant="success">
                Resolved
              </HalaskaBadge>,
            ],
            [
              '#4823',
              <HalaskaStack key="s3" direction="row" gap={8} align="center">
                <HalaskaAvatar name="Priya Nair" size={20} />
                <HalaskaText size="sm">Priya Nair</HalaskaText>
              </HalaskaStack>,
              <HalaskaBadge key="b3">Open</HalaskaBadge>,
            ],
          ]}
        />
      ) : tab === 'numbers' ? (
        <HalaskaTable
          className={chrome}
          columns={['Customer', 'Plan', 'Refunded']}
          numericColumns={[2]}
          rows={[
            ['Acme', 'Team', <HalaskaText key="n1" size="sm" mono>$120.00</HalaskaText>],
            ['Cobalt Dental', 'Starter', <HalaskaText key="n2" size="sm" mono>$0.00</HalaskaText>],
            ['Brightline', 'Team', <HalaskaText key="n3" size="sm" mono>$48.50</HalaskaText>],
          ]}
        />
      ) : (
        <HalaskaTable
          className={chrome}
          columns={['Ticket', 'Customer', 'Subject']}
          rows={[
            ['#4821', 'Acme', 'Refund request'],
            ['#4822', 'Lumen Labs', 'Login loop on mobile'],
            ['#4823', 'Fjord Health', 'Invoice question'],
          ]}
        />
      )}
    </div>
  )
}

const SAMPLE_TS_CODE = `export async function getRuns(limit = 20) {
  return db.runs.findMany({
    take: limit,
    orderBy: { createdAt: "desc" },
  })
}`

const SAMPLE_DIFF_PATCH = `--- a/src/lib/runs.ts
+++ b/src/lib/runs.ts
@@ -12,5 +12,5 @@
 export async function getRuns() {
-  return db.runs.findMany({ include: { logs: true } })
+  return db.runs.findMany({ take: 20, orderBy: { createdAt: "desc" } })
 }`

const SAMPLE_MERMAID = `flowchart LR
  User["User Prompt"] --> Router["Zenko Orchestrator"]
  Router --> Graph["Knowledge Graph"]
  Router --> Tools["Tool Engine"]
  Tools --> Output["Streamed Answer"]`

const SAMPLE_JSON = {
  agent: 'zenko',
  mode: 'interleaved',
  latency_ms: 142,
  context: {
    tier1_frozen: 4200,
    memory_skills: 1840,
    tools: 2150,
  },
  ready: true,
}

const SAMPLE_ANSI = `\x1b[32m✓\x1b[0m \x1b[1mcrates/zenko-core\x1b[0m  108 passed  \x1b[90m(0.12s)\x1b[0m
\x1b[32m✓\x1b[0m \x1b[1mcrates/zenko-tools\x1b[0m 129 passed  \x1b[90m(0.54s)\x1b[0m
\x1b[36m→\x1b[0m All workspace checks passed with 0 warnings.`

function StreamingTextPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const full =
    'Streaming cadence smooths irregular network bursts into a steady, readable flow while keeping the cursor alive until completion.'
  // Initialize pos < full.length so streaming renderers (including RareUI StreamingResponse)
  // mount in 'streaming' state and visibly animate from word 1 on load and on Replay.
  const [pos, setPos] = useState(12)
  const chatSlot = ui.components.chat_page
  const styleKey = chatSlot.streaming_style || 'chatcn_streaming_text'
  const chrome = resolveComponentChrome(chatSlot, 'streaming', { padIfStyled: 'px-3 py-2' })

  useEffect(() => {
    setPos(12)
    const id = window.setInterval(() => {
      setPos((n) => (n >= full.length ? full.length : n + 14))
    }, 85)
    return () => window.clearInterval(id)
  }, [replayTick, styleKey])

  const instanceKey = `${styleKey}-${replayTick}`

  if (styleKey === 'aicss_streaming_text') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <AiCssStreamingText
          key={instanceKey}
          text={full}
          streaming={true}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'aui_streaming_text') {
    const { segments, wordCount } = splitIntoStreamingSegments(full)
    const vis = Math.max(2, Math.round((pos / full.length) * Math.max(1, wordCount)))
    return (
      <ChatCnPreviewStage ui={ui}>
        <AuiStreamingText
          key={instanceKey}
          segments={segments}
          count={vis}
          streaming={pos < full.length}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'interior_stream') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <InteriorStreamingText
          key={instanceKey}
          text={full}
          autoStart={true}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'kobra_stream') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <KobraStreamingText
          key={instanceKey}
          text={full.slice(0, pos)}
          streaming={pos < full.length}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'easeui_stream') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <EaseStreamingResponse
          key={instanceKey}
          status={pos < full.length ? 'streaming' : 'complete'}
          className={chrome}
        >
          <p className="text-[14px] leading-relaxed text-[var(--fg)]">{full.slice(0, pos)}</p>
        </EaseStreamingResponse>
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'transitions_stream') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <div className={chrome}>
          <TransitionsStreamingText
            key={instanceKey}
            text={full}
            streaming={true}
          />
        </div>
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'smoothui_response') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <SmoothUiResponse
          key={instanceKey}
          text={full}
          streaming={true}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'rareui_streaming') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <RareUiStreamingResponse
          key={instanceKey}
          text={full}
          status={pos < full.length ? 'streaming' : 'done'}
          speed={14}
          actions={true}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'halaska_streaming_text') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <HalaskaStreamingText
          key={instanceKey}
          text="Acme was charged twice for the September invoice. I can refund the duplicate $49 through Stripe."
          streaming={true}
          className={chrome}
        />
      </ChatCnPreviewStage>
    )
  }

  if (styleKey === 'beui_streaming') {
    return (
      <ChatCnPreviewStage ui={ui}>
        <BeuiStreamingResponse
          key={instanceKey}
          status={pos < full.length ? 'streaming' : 'complete'}
          copyText={full}
          className={chrome}
        >
          <p className="text-sm leading-relaxed text-[var(--fg)]">{full.slice(0, pos)}</p>
        </BeuiStreamingResponse>
      </ChatCnPreviewStage>
    )
  }

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className={chrome}>
        <StreamingText
          key={instanceKey}
          text={full.slice(0, pos)}
          streaming={pos < full.length}
          cadence={chatSlot.chatcn_streaming_cadence !== false}
          caret={chatSlot.chatcn_streaming_caret !== false}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function MarkdownPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const density = (chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'
  const mdChrome = resolveComponentChrome(chatSlot, 'chatcn_markdown', { padIfStyled: 'p-3' })
  const sample = `### Query Optimization Summary

Removed the eager \`logs\` join from \`getRuns()\` and capped the listing query to **20 rows** in [runs.ts](https://github.com/aswin402/zenko).

> Strict 60/30/10 theme tokens preserve contrast across headings, bold emphasis, inline code, and links.

- Reduced P95 latency from **4.1 s** down to **140 ms**
- Preserved index scan on \`created_at DESC\``

  return (
    <ChatCnPreviewStage ui={ui} key={`md-${replayTick}`}>
      <Markdown
        density={density}
        markdownStyle={chatSlot.markdown_style || 'default'}
        headingStyle={chatSlot.heading_style || 'accent'}
        emphasisStyle={chatSlot.emphasis_style || 'accent'}
        proseDensity={chatSlot.prose_density || 'comfortable'}
        caret={chatSlot.chatcn_streaming_caret !== false}
        className={mdChrome}
        linkHoverStyle={chatSlot.link_hover_style}
        checkboxStyle={chatSlot.chat_checkbox_style}
        table={{
          variant: chatSlot.chatcn_table_variant || 'default',
          chromeClass: resolveComponentChrome(chatSlot, 'chatcn_table'),
        }}
        codeBlock={{
          style: chatSlot.code_block_style,
          showLineNumbers: Boolean(chatSlot.chatcn_code_line_numbers),
          defaultWrap: Boolean(chatSlot.chatcn_code_wrap),
        }}
      >
        {sample}
      </Markdown>
    </ChatCnPreviewStage>
  )
}

interface SpecializedToolSample {
  tool: string
  verb: string
  detail: string
  durationMs: number
  inputObj: Record<string, unknown>
  output: string
  language?: string
  chipKind?: 'think' | 'read' | 'write' | 'run'
  action?: string
  icon?: typeof FolderSearch
}

function renderSpecializedToolPreview(
  rawToolVariant: string,
  sample: SpecializedToolSample,
  fallbackNode: ReactNode,
  chromeClass: string,
  density: 'default' | 'compact',
): ReactNode {
  const inputJson = JSON.stringify(sample.inputObj)
  const durationSec = Math.max(1, Math.round(sample.durationMs / 1000))
  const durLabel = sample.durationMs < 1000 ? `${sample.durationMs}ms` : `${(sample.durationMs / 1000).toFixed(1)}s`
  const StepIcon = sample.icon || Wrench

  const DISPATCH: Readonly<Record<string, () => ReactNode>> = {
    chatcn_trace: () => (
      <Trace density={density} className={chromeClass}>
        <TraceStep status="done" label={sample.verb} detail={sample.detail} durationMs={sample.durationMs} />
      </Trace>
    ),
    chatcn_trace_group: () => (
      <TraceGroup
        status="done"
        title={`1 · ${sample.verb}`}
        durationMs={sample.durationMs}
        defaultOpen
        className={chromeClass}
      >
        <Trace density={density}>
          <TraceStep status="done" label={sample.verb} detail={sample.detail} durationMs={sample.durationMs} />
        </Trace>
      </TraceGroup>
    ),
    shadcn_trace: () => (
      <ShadcnTrace
        title={sample.verb}
        compact={density === 'compact'}
        className={chromeClass}
        spans={[
          {
            id: `sp-${sample.tool}`,
            label: sample.verb,
            detail: sample.detail,
            status: 'done',
            durationMs: sample.durationMs,
            output: sample.output,
          },
        ]}
      />
    ),
    aui_tool_call: () => (
      <AuiToolCall
        label={sample.verb}
        activeLabel={`${sample.verb}…`}
        query={sample.detail}
        request={inputJson}
        result={sample.output}
        running={false}
        open={true}
        onOpenChange={() => {}}
        className={chromeClass}
      />
    ),
    aui_tool_timeline: () => (
      <AuiToolTimeline
        open={true}
        onOpenChange={() => {}}
        visibleSteps={1}
        streaming={false}
        restingLabel={`${sample.verb} · ${sample.detail}`}
        activeLabel={`${sample.verb}…`}
        stats={[]}
        className={chromeClass}
        steps={[{ id: `st-${sample.tool}`, verb: sample.verb, chip: sample.detail, icon: StepIcon }]}
      />
    ),
    aui_run_activity: () => (
      <AuiRunActivity
        status="complete"
        statusLabel={sample.verb}
        durationLabel={durLabel}
        open={true}
        onOpenChange={() => {}}
        className={chromeClass}
        entries={[
          {
            id: `ra-${sample.tool}`,
            kind: 'tool',
            label: `${sample.verb} · ${sample.detail}`,
            content: sample.output,
          },
        ]}
      />
    ),
    kokonut_tool_calls: () => (
      <KokonutAIToolCalls
        defaultOpen
        className={chromeClass}
        calls={[
          {
            id: `kt-${sample.tool}`,
            tool: sample.tool,
            done: sample.verb,
            detail: sample.detail,
            durationMs: sample.durationMs,
            state: 'output-available',
          },
        ]}
      />
    ),
    ai_elements_tool: () => (
      <AiElementsTool
        name={`${sample.verb} · ${sample.detail}`}
        state="completed"
        defaultOpen
        className={chromeClass}
        input={sample.inputObj}
        output={sample.output}
      />
    ),
    beui_activity: () => (
      <BeuiAgentActivity
        status="complete"
        duration={durationSec}
        defaultOpen
        className={chromeClass}
        items={[
          {
            id: `ba-${sample.tool}`,
            type: 'tool',
            action: sample.action || 'run',
            target: sample.detail,
          },
        ]}
      />
    ),
    beui_tool_result: () => (
      <BeuiToolResult
        tool={sample.tool}
        title={`${sample.verb} · ${sample.detail}`}
        kind={sample.chipKind === 'run' ? 'terminal' : 'request'}
        status="success"
        meta={durLabel}
        defaultOpen
        className={chromeClass}
      >
        <BeuiToolResultOutput language={sample.language || 'text'}>
          {sample.output}
        </BeuiToolResultOutput>
      </BeuiToolResult>
    ),
    beautifului_tool_chips: () => (
      <BeautifulUiToolChips
        header={`${sample.verb} · 1 step`}
        className={chromeClass}
        steps={[
          {
            id: `bt-${sample.tool}`,
            kind: sample.chipKind || 'read',
            label: sample.verb,
            chip: sample.detail,
            detail: sample.output,
            status: 'done',
          },
        ]}
      />
    ),
    easeui_tool_chip: () => (
      <div className="flex flex-wrap items-center gap-2">
        <EaseToolChip label={`${sample.verb} · ${sample.detail}`} status="done" className={chromeClass} />
      </div>
    ),
  }

  const renderer = DISPATCH[rawToolVariant]
  return renderer ? renderer() : fallbackNode
}

export function renderChatCnRichStudioPreview(
  previewKey: string,
  ui: UiCustomization,
  replayTick = 0,
): ReactNode | null {
  const chatSlot = ui.components.chat_page
  const rawToolVariant = chatSlot.chatcn_tool_variant || 'inline'
  const toolVariant: 'inline' | 'card' = rawToolVariant === 'card' ? 'card' : 'inline'
  const traceDensity: 'default' | 'compact' =
    chatSlot.chatcn_trace_density === 'compact' ? 'compact' : 'default'
  const fileVariant: 'default' | 'compact' =
    chatSlot.chatcn_file_card_variant === 'compact' ? 'compact' : 'default'
  const costVariant = (chatSlot.chatcn_cost_variant || 'message') as 'message' | 'run'
  const rateLimitVariant: 'inline' | 'docked' =
    chatSlot.chatcn_rate_limit_variant === 'docked' ? 'docked' : 'inline'
  const codeBlockChrome = resolveComponentChrome(chatSlot, 'code_block')
  const sourcesChrome = resolveComponentChrome(chatSlot, 'sources')
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call')
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const approvalChrome = resolveComponentChrome(chatSlot, 'approval')
  const todoChrome = resolveComponentChrome(chatSlot, 'todo_list')

  const MAP: Record<string, () => ReactNode> = {
    // ── Markdown & Rich Content ──────────────────────────────────────────────
    chatcn_markdown: () => <MarkdownPreview ui={ui} replayTick={replayTick} />,
    uistacks_redacted_text: () => (
      <ChatCnPreviewStage ui={ui}>
        <p className="chatcn-text-14 leading-relaxed text-[var(--fg)]">
          Loaded provider secret{' '}
          <UiStacksRedactedText
            value="sk-or-v1-84c92a7f901e4b3c"
            label="OPENROUTER_API_KEY"
            mode={(chatSlot.uistacks_redacted_mode || 'blur') as 'blur' | 'blocks' | 'pill'}
            className={resolveComponentChrome(chatSlot, 'uistacks_redacted_text')}
          />{' '}
          from encrypted ChaCha20-Poly1305 vault.
        </p>
      </ChatCnPreviewStage>
    ),
    chatcn_streaming_text: () => <StreamingTextPreview ui={ui} replayTick={replayTick} />,
    chatcn_code_block: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.code_block_style === 'rareui_code_block' ? (
          <RareUiCodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            filename="src/lib/runs.ts"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            className={codeBlockChrome}
          />
        ) : chatSlot.code_block_style === 'aimran_copy_command' ? (
          <div className="flex justify-center">
            <CopyCommand
              command="npm i @aimran/ui"
              accent="var(--accent)"
              className={codeBlockChrome}
            />
          </div>
        ) : chatSlot.code_block_style === 'halaska_copy_input' ? (
          <HalaskaCopyInput
            label="Webhook URL"
            value="https://api.northwind.app/hooks/intercom"
            className={codeBlockChrome}
          />
        ) : chatSlot.code_block_style === 'shadcn_code_block' ? (
          <ShadcnCodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            filename="src/lib/runs.ts"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            defaultWrap={Boolean(chatSlot.chatcn_code_wrap)}
            className={codeBlockChrome}
          />
        ) : chatSlot.code_block_style === 'kobra_code_block' ? (
          <KobraCodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            className={codeBlockChrome}
          />
        ) : chatSlot.code_block_style === 'easeui_code_block' ? (
          <EaseCodeBlock
            code={SAMPLE_TS_CODE}
            label="src/lib/runs.ts"
            className={codeBlockChrome}
          />
        ) : chatSlot.code_block_style === 'beui_code_block' ? (
          <BeuiCodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            filename="src/lib/runs.ts"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            className={codeBlockChrome}
          />
        ) : (
          <CodeBlock
            code={SAMPLE_TS_CODE}
            language="typescript"
            showLineNumbers={Boolean(chatSlot.chatcn_code_line_numbers)}
            defaultWrap={Boolean(chatSlot.chatcn_code_wrap)}
            className={codeBlockChrome}
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_inline_code: () => {
      const codeVar = chatSlot.chatcn_inline_code_variant || 'pill'
      const icChrome = resolveComponentChrome(chatSlot, 'chatcn_inline_code')
      const icClass = cn(
        codeVar === 'accent' &&
          'border border-[var(--accent)]/40 bg-[var(--accent)]/12 text-[var(--accent)]',
        codeVar === 'plain' && 'border-transparent bg-transparent shadow-none px-0.5',
        icChrome,
      )
      return (
        <ChatCnPreviewStage ui={ui}>
          <p className="chatcn-text-15 text-chatcn-fg leading-relaxed">
            Call <InlineCode className={icClass}>just verify</InlineCode> after updating{' '}
            <InlineCode className={icClass}>crates/zenko-core/src/ui.rs</InlineCode> to rebuild{' '}
            <InlineCode className={icClass}>webui/dist</InlineCode> and verify all workspace tests.
          </p>
        </ChatCnPreviewStage>
      )
    },
    chatcn_table: () => {
      const tblVar = chatSlot.chatcn_table_variant || 'default'
      const tblChrome = resolveComponentChrome(chatSlot, 'chatcn_table')
      if (tblVar === 'aui_data_table') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <AuiDataTable
              className={tblChrome}
              caption="Query Latency Comparison"
              columns={[
                { key: 'metric', label: 'Metric', sortable: true },
                { key: 'before', label: 'Before', align: 'end' },
                { key: 'after', label: 'After', align: 'end' },
              ]}
              rows={[
                { metric: 'P95 Query Latency', before: '4,120 ms', after: '140 ms' },
                { metric: 'Rows Scanned', before: '18,400', after: '20' },
                { metric: 'Memory RSS', before: '94 MB', after: '38 MB' },
              ]}
            />
          </ChatCnPreviewStage>
        )
      }
      if (tblVar === 'easeui_table') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <EaseTable className={tblChrome}>
              <EaseTableHeader>
                <EaseTableRow>
                  <EaseTableHead>Metric</EaseTableHead>
                  <EaseTableHead>Before</EaseTableHead>
                  <EaseTableHead>After</EaseTableHead>
                </EaseTableRow>
              </EaseTableHeader>
              <EaseTableBody>
                <EaseTableRow>
                  <EaseTableCell>P95 Query Latency</EaseTableCell>
                  <EaseTableCell>4,120 ms</EaseTableCell>
                  <EaseTableCell>140 ms</EaseTableCell>
                </EaseTableRow>
                <EaseTableRow>
                  <EaseTableCell>Rows Scanned</EaseTableCell>
                  <EaseTableCell>18,400</EaseTableCell>
                  <EaseTableCell>20</EaseTableCell>
                </EaseTableRow>
                <EaseTableRow>
                  <EaseTableCell>Memory RSS</EaseTableCell>
                  <EaseTableCell>94 MB</EaseTableCell>
                  <EaseTableCell>38 MB</EaseTableCell>
                </EaseTableRow>
              </EaseTableBody>
            </EaseTable>
          </ChatCnPreviewStage>
        )
      }
      if (tblVar === 'halaska_table') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <HalaskaTablePreview chrome={tblChrome} />
          </ChatCnPreviewStage>
        )
      }
      if (tblVar === 'uistacks_streaming_table') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <UiStacksStreamingTable
              title="Query Latency Comparison"
              columns={['Metric', 'Before', 'After']}
              rows={[
                ['P95 Query Latency', '4,120 ms', '140 ms'],
                ['Rows Scanned', '18,400', '20'],
                ['Memory RSS', '94 MB', '38 MB'],
              ]}
              className={tblChrome}
            />
          </ChatCnPreviewStage>
        )
      }
      return (
        <ChatCnPreviewStage ui={ui}>
          <Table
            variant={tblVar === 'striped' || tblVar === 'bordered' ? tblVar : 'default'}
            className={tblChrome}
          >
            <thead>
              <tr>
                <th>Metric</th>
                <th>Before</th>
                <th>After</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>P95 Query Latency</td>
                <td>4,120 ms</td>
                <td>140 ms</td>
              </tr>
              <tr>
                <td>Rows Scanned</td>
                <td>18,400</td>
                <td>20</td>
              </tr>
              <tr>
                <td>Memory RSS</td>
                <td>94 MB</td>
                <td>38 MB</td>
              </tr>
            </tbody>
          </Table>
        </ChatCnPreviewStage>
      )
    },
    chatcn_math: () => {
      const mVar = chatSlot.chatcn_math_variant || 'clean_block'
      return (
        <ChatCnPreviewStage ui={ui}>
          <div
            data-math-variant={mVar}
            className={cn(
              'flex flex-col gap-3',
              MATH_VARIANT_CLASS[mVar],
              resolveComponentChrome(chatSlot, 'chatcn_math', { padIfStyled: 'p-3' }),
            )}
          >
            {mVar === 'card_framed' ? (
              <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
                <span>LaTeX Display Formula</span>
                <span className="rounded border border-[var(--border)] px-1.5 py-0.5 text-[var(--accent)]">
                  KaTeX
                </span>
              </div>
            ) : null}
            <MathFormula
              tex={String.raw`\text{Attention}(Q, K, V) = \text{softmax}\!\left(\frac{QK^\top}{\sqrt{d_k}}\right)V`}
              display
            />
            <p className="chatcn-text-13 text-chatcn-fg-muted">
              Inline complexity <MathFormula tex={String.raw`\mathcal{O}(n \log n)`} /> scales cleanly.
            </p>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_mermaid: () => {
      const mmVar = chatSlot.chatcn_mermaid_variant || 'card_toolbar'
      return (
        <ChatCnPreviewStage ui={ui}>
          <Mermaid
            chart={SAMPLE_MERMAID}
            title="Zenko Turn Pipeline"
            data-mermaid-variant={mmVar}
            className={cn(
              MERMAID_VARIANT_CLASS[mmVar],
              resolveComponentChrome(chatSlot, 'chatcn_mermaid'),
            )}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_file_card: () => {
      const rawFileVar = chatSlot.chatcn_file_card_variant || 'default'
      const fcChrome = resolveComponentChrome(chatSlot, 'chatcn_file_card')
      return (
        <ChatCnPreviewStage ui={ui}>
          {rawFileVar === 'beui_file_tree' ? (
            <BeuiFileTree
              defaultExpandedIds={['artifacts']}
              defaultValue="artifacts/architecture-audit.md"
              className={fcChrome}
            >
              <BeuiFileTreeFolder value="artifacts" name="artifacts">
                <BeuiFileTreeFile value="artifacts/architecture-audit.md" name="architecture-audit.md (18.4 KB)" />
                <BeuiFileTreeFile value="artifacts/schema-snapshot.json" name="schema-snapshot.json (4.2 KB)" />
              </BeuiFileTreeFolder>
            </BeuiFileTree>
          ) : rawFileVar === 'uistacks_attachment' ? (
            <div className="flex flex-wrap gap-2">
              <UiStacksAttachment
                item={{ id: 'f1', name: 'architecture-audit.md', kind: 'document', size: '18.4 KB', meta: 'Markdown' }}
                onRemove={() => {}}
                className={fcChrome}
              />
              <UiStacksAttachment
                item={{ id: 'f2', name: 'schema-snapshot.json', kind: 'code', size: '4.2 KB', meta: 'JSON' }}
                onRemove={() => {}}
                className={fcChrome}
              />
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              <FileCard
                name="architecture-audit.md"
                size={18420}
                type="text/markdown"
                detail="Generated report"
                variant={fileVariant}
                className={fcChrome}
              />
              <FileCard
                name="schema-snapshot.json"
                size={4210}
                type="application/json"
                detail="Workspace export"
                variant={fileVariant}
                className={fcChrome}
              />
            </div>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_json_viewer: () => {
      const jVar = chatSlot.chatcn_json_viewer_variant || 'tree_card'
      return (
        <ChatCnPreviewStage ui={ui}>
          <JsonViewer
            data={SAMPLE_JSON}
            label="telemetry.json"
            defaultExpandDepth={2}
            data-json-variant={jVar}
            className={cn(
              JSON_VIEWER_VARIANT_CLASS[jVar],
              resolveComponentChrome(chatSlot, 'chatcn_json_viewer'),
            )}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_ansi_output: () => {
      const aVar = chatSlot.chatcn_ansi_output_variant || 'terminal_card'
      return (
        <ChatCnPreviewStage ui={ui}>
          <AnsiOutput
            text={SAMPLE_ANSI}
            command="cargo test --workspace"
            exitCode={0}
            durationMs={660}
            data-ansi-variant={aVar}
            className={cn(
              ANSI_OUTPUT_VARIANT_CLASS[aVar],
              resolveComponentChrome(chatSlot, 'chatcn_ansi_output'),
            )}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_snippet: () => {
      const snVar = chatSlot.chatcn_snippet_variant || 'chatcn'
      const snChrome = resolveComponentChrome(chatSlot, 'chatcn_snippet')
      return (
        <ChatCnPreviewStage ui={ui}>
          {snVar === 'aimran_copy_command' ? (
            <div className="flex justify-center">
              <CopyCommand
                command="npm i @aimran/ui"
                accent="var(--accent)"
                className={snChrome}
              />
            </div>
          ) : snVar === 'halaska_copy_input' ? (
            <HalaskaCopyInput
              label="Webhook URL"
              value="https://api.northwind.app/hooks/intercom"
              className={snChrome}
            />
          ) : snVar === 'ai_elements_snippet' ? (
            <AiElementsSnippet code="just verify && cargo run -- serve" prefix="$" className={snChrome} />
          ) : (
            <Snippet code="just verify && cargo run -- serve" prefix="$" className={snChrome} />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_sources: () => {
      const drawerVar = chatSlot.chatcn_sources_variant || 'chatcn_source_document'
      const sampleSources = [
        {
          id: '1',
          url: 'https://chatcn.dev/docs/installation',
          title: 'ChatCN Documentation — Installation & Primitives',
          domain: 'chatcn.dev',
        },
        {
          id: '2',
          url: 'https://github.com/aswin402/zenko',
          title: 'Zenko — Native Rust Autonomous Agent',
          domain: 'github.com',
        },
        {
          id: '3',
          url: 'https://heroui.com/en/docs/react/components/scroll-shadow',
          title: 'HeroUI v3 — ScrollShadow Component',
          domain: 'heroui.com',
        },
      ]
      return (
        <ChatCnPreviewStage ui={ui}>
          {drawerVar === 'smoothui_sources' ? (
            <SmoothUiSources defaultOpen className={sourcesChrome} sources={sampleSources} />
          ) : drawerVar === 'kokonut_citations' ? (
            <KokonutAICitations
              className={sourcesChrome}
              sources={sampleSources.map((s) => ({
                id: s.id,
                url: s.url,
                title: s.title,
                site: s.domain,
              }))}
            />
          ) : drawerVar === 'uistacks_citation_row' ? (
            <UiStacksCitationRow
              className={sourcesChrome}
              sources={sampleSources.map((s) => ({
                id: s.id,
                href: s.url,
                title: s.title,
                domain: s.domain,
              }))}
            />
          ) : drawerVar === 'ai_elements_sources' ? (
            <AiElementsSources defaultOpen className={sourcesChrome} sources={sampleSources} />
          ) : drawerVar === 'beui_kit_citations' ? (
            <BeuiCitations defaultOpen className={sourcesChrome} citations={sampleSources} />
          ) : (
            <Sources className={sourcesChrome} sources={sampleSources} />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_citations: () => {
      const citStyle = chatSlot.citations_style || 'aicss_inline_citations'
      const citationsChrome = resolveComponentChrome(chatSlot, 'citations')
      const sampleCited = [
        {
          id: '1',
          url: 'https://sqlite.org/wal.html',
          title: 'SQLite Write-Ahead Logging Guide',
          domain: 'sqlite.org',
          excerpt: 'WAL provides non-blocking concurrent reads under bounded cache sizes.',
        },
        {
          id: '2',
          url: 'https://github.com/aswin402/zenko',
          title: 'Zenko — Native Rust Autonomous Agent',
          domain: 'github.com',
          excerpt: 'Zero-OpenSSL rustls + mimalloc keep resident memory compact.',
        },
      ]
      return (
        <ChatCnPreviewStage ui={ui}>
          {citStyle === 'uistacks_citation' ? (
            <p className="chatcn-text-14 leading-relaxed text-[var(--fg)]">
              SQLite WAL mode keeps concurrent reads non-blocking{' '}
              <UiStacksCitation
                index={1}
                title={sampleCited[0].title}
                domain={sampleCited[0].domain}
                excerpt={sampleCited[0].excerpt}
                href={sampleCited[0].url}
                className={citationsChrome}
              />{' '}
              while mimalloc minimizes RSS fragmentation{' '}
              <UiStacksCitation
                index={2}
                title={sampleCited[1].title}
                domain={sampleCited[1].domain}
                excerpt={sampleCited[1].excerpt}
                href={sampleCited[1].url}
                className={citationsChrome}
              />.
            </p>
          ) : citStyle === 'kokonut_citations' ? (
            <KokonutAICitations
              className={citationsChrome}
              parts={[
                { text: 'SQLite WAL keeps concurrent reads non-blocking', cite: ['1'] },
                { text: ' while mimalloc keeps Zenko resident memory compact.', cite: ['2'] },
              ]}
              sources={sampleCited.map((s) => ({
                id: s.id,
                url: s.url,
                title: s.title,
                site: s.domain,
                snippet: s.excerpt,
              }))}
            />
          ) : citStyle === 'beui_inline_badge' ? (
            <p className="chatcn-text-14 leading-relaxed text-[var(--fg)]">
              SQLite WAL keeps concurrent reads non-blocking{' '}
              {sampleCited.map((s, idx) => (
                <a
                  key={s.id}
                  href={s.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className={cn(
                    'mx-0.5 inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--fg)]/85 no-underline transition-colors hover:border-[var(--accent)]/60',
                    citationsChrome,
                  )}
                >
                  <SiteFavicon url={s.url} domain={s.domain} size={11} />
                  <span className="text-[var(--accent)]">{idx + 1}</span>
                </a>
              ))}
              .
            </p>
          ) : citStyle === 'minimal_pills' ? (
            <div className="flex flex-wrap items-center gap-1.5">
              {sampleCited.map((s) => (
                <a
                  key={s.id}
                  href={s.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  className={cn(
                    'inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-transparent px-2.5 py-0.5 font-mono text-[11px] text-[var(--muted)] no-underline transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]',
                    citationsChrome,
                  )}
                >
                  <SiteFavicon url={s.url} domain={s.domain} size={13} />
                  <span>{s.domain}</span>
                </a>
              ))}
            </div>
          ) : (
            <AiCssInlineCitations
              leadText="Grounded from verified sources:"
              className={citationsChrome}
              sources={sampleCited}
            />
          )}
        </ChatCnPreviewStage>
      )
    },

    // ── Specialized Tools ────────────────────────────────────────────────────
    chatcn_tool_call: () => (
      <ChatCnPreviewStage ui={ui}>
        {rawToolVariant === 'chatcn_trace' ? (
          <Trace density={traceDensity} className={toolChrome}>
            <TraceStep status="done" label="Search code" detail="src/lib/runs.ts" durationMs={420} />
            <TraceStep status="done" label="Edit file" detail="src/lib/runs.ts" durationMs={118} />
            <TraceStep status="running" label="Run tests" detail="cargo test --workspace" />
          </Trace>
        ) : rawToolVariant === 'chatcn_trace_group' ? (
          <TraceGroup
            status="done"
            title="3 tool calls"
            durationMs={1240}
            defaultOpen
            className={toolChrome}
          >
            <Trace density={traceDensity}>
              <TraceStep status="done" label="Search code" detail="getRuns" durationMs={410} />
              <TraceStep status="done" label="Edit file" detail="src/lib/runs.ts" durationMs={220} />
              <TraceStep status="done" label="Run tests" detail="4 passed" durationMs={610} />
            </Trace>
          </TraceGroup>
        ) : rawToolVariant === 'shadcn_trace' ? (
          <ShadcnTrace
            title="Execution Trace"
            compact={traceDensity === 'compact'}
            className={toolChrome}
            spans={[
              { id: 's1', label: 'Search code', detail: 'src/lib/runs.ts', status: 'done', durationMs: 420, output: 'Matched 3 references in src/lib/runs.ts' },
              { id: 's2', label: 'Edit file', detail: 'src/lib/runs.ts', status: 'done', durationMs: 118, output: 'Added limit=20 pagination guard' },
              { id: 's3', label: 'Run tests', detail: 'cargo test --workspace', status: 'running' },
            ]}
          />
        ) : rawToolVariant === 'aui_run_activity' ? (
          <AuiRunActivity
            status="complete"
            statusLabel="Completed 3 steps"
            durationLabel="1.2s"
            open={true}
            onOpenChange={() => {}}
            className={toolChrome}
            entries={[
              { id: 'ra1', kind: 'tool', label: 'Search code · src/lib/runs.ts', content: 'Found 3 query references.' },
              { id: 'ra2', kind: 'tool', label: 'Edit file · src/lib/runs.ts', content: 'Removed eager logs join and added limit=20.' },
              { id: 'ra3', kind: 'tool', label: 'Run tests · cargo test --workspace', content: 'All workspace tests passed.' },
            ]}
          />
        ) : rawToolVariant === 'aui_tool_call' ? (
          <AuiToolCall
            label="Search code"
            activeLabel="Searching code…"
            query="src/lib/runs.ts"
            request='{"path":"src","query":"getRuns"}'
            result="src/lib/runs.ts:14  export async function getRuns() { return db.runs.findMany({ take: 20 }) }"
            running={false}
            open={true}
            onOpenChange={() => {}}
            className={toolChrome}
          />
        ) : rawToolVariant === 'aui_tool_timeline' ? (
          <AuiToolTimeline
            open={true}
            onOpenChange={() => {}}
            visibleSteps={3}
            streaming={false}
            restingLabel="Ran 3 tools"
            activeLabel="Running tools…"
            stats={[{ file: 'src/lib/runs.ts', added: 4, removed: 2 }]}
            className={toolChrome}
            steps={[
              { id: '1', verb: 'Read', chip: 'src/lib/runs.ts', icon: FolderSearch },
              { id: '2', verb: 'Edit', chip: 'src/lib/runs.ts', icon: Pencil },
              { id: '3', verb: 'Run', chip: 'cargo test --workspace', icon: Terminal },
            ]}
          />
        ) : rawToolVariant === 'beautifului_tool_chips' ? (
          <BeautifulUiToolChips
            header="3 steps completed"
            className={toolChrome}
            steps={[
              { id: 'bt-1', kind: 'read', label: 'Read', chip: 'src/lib/runs.ts', detail: 'export async function getRuns() { return db.runs.findMany({ take: 20 }) }', status: 'done' },
              { id: 'bt-2', kind: 'write', label: 'Edited', chip: 'src/lib/runs.ts', additions: 4, deletions: 2, status: 'done' },
              { id: 'bt-3', kind: 'run', label: 'Ran', chip: 'cargo test --workspace', detail: '243 passed · 0 failed', status: 'done' },
            ]}
          />
        ) : rawToolVariant === 'easeui_tool_chip' ? (
          <div className="flex flex-wrap items-center gap-2">
            <EaseToolChip label="Read · src/lib/runs.ts" status="done" className={toolChrome} />
            <EaseToolChip label="Search · getRuns" status="running" className={toolChrome} />
          </div>
        ) : rawToolVariant === 'kokonut_tool_calls' ? (
          <KokonutAIToolCalls
            defaultOpen
            className={toolChrome}
            calls={[
              {
                id: 'kt-1',
                tool: 'read_file',
                done: 'Read file',
                detail: 'src/lib/runs.ts',
                durationMs: 210,
                state: 'output-available',
              },
              {
                id: 'kt-2',
                tool: 'edit_file',
                done: 'Edited file',
                detail: 'src/lib/runs.ts (+4 -2)',
                durationMs: 380,
                state: 'output-available',
              },
              {
                id: 'kt-3',
                tool: 'shell_exec',
                done: 'Ran tests',
                detail: 'cargo test --workspace',
                durationMs: 1420,
                state: 'output-available',
              },
            ]}
          />
        ) : rawToolVariant === 'ai_elements_tool' ? (
          <AiElementsTool
            name="search_files · src/lib/runs.ts"
            state="completed"
            defaultOpen
            className={toolChrome}
            input={{ path: 'src', query: 'getRuns' }}
            output={'src/lib/runs.ts:14  export async function getRuns() {\n  return db.runs.findMany({ take: 20 })\n}'}
          />
        ) : rawToolVariant === 'beui_activity' ? (
          <BeuiAgentActivity
            status="complete"
            duration={2}
            defaultOpen
            className={toolChrome}
            items={[
              { id: '1', type: 'tool', action: 'read', target: 'src/lib/runs.ts' },
              { id: '2', type: 'tool', action: 'edit', target: 'src/lib/runs.ts', additions: 4, deletions: 2 },
              { id: '3', type: 'tool', action: 'run', target: 'cargo test --workspace' },
            ]}
          />
        ) : rawToolVariant === 'beui_tool_result' ? (
          <BeuiToolResult
            tool="search_files"
            title="Search code · src/lib/runs.ts"
            kind="custom"
            status="success"
            meta="0.4s"
            defaultOpen
            className={toolChrome}
          >
            <BeuiToolResultOutput language="typescript">
              {'src/lib/runs.ts:14  export async function getRuns() {\n  return db.runs.findMany({ take: 20 })\n}'}
            </BeuiToolResultOutput>
          </BeuiToolResult>
        ) : (
          <div className="flex flex-col gap-1.5">
            <ToolCall
              name="search_files"
              title="Search code"
              detail="src/lib/runs.ts"
              state="output-available"
              variant={toolVariant}
              className={toolChrome}
              durationMs={412}
              input={{ path: 'src', query: 'getRuns' }}
              output="src/lib/runs.ts:14  export async function getRuns()"
            />
            <ToolCall
              name="shell_exec"
              title="Run command"
              detail="cargo test --workspace"
              state="approval-requested"
              variant={toolVariant}
              className={toolChrome}
              input={{ command: 'cargo test --workspace' }}
              approval={{ id: 'demo-app', reason: 'Run workspace test suite' }}
            />
          </div>
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_approval: () => {
      const style = chatSlot.approval_style || 'chatcn_approval'
      return (
        <ChatCnPreviewStage ui={ui}>
          {style === 'aui_approval_card' ? (
            <AuiApprovalCard
              toolName="shell_exec"
              summary="Run workspace verification tests inside /workspace/zenko"
              command="cargo test --workspace --locked"
              risk="low"
              onApprove={() => {}}
              onApproveAlways={() => {}}
              onDeny={() => {}}
              className={approvalChrome}
            />
          ) : style === 'aui_permission_grant' ? (
            <AuiPermissionGrant
              capability="shell_exec"
              requester="Zenko Agent"
              reach={['Run cargo test --workspace inside /workspace/zenko']}
              scope="pending"
              onGrant={() => {}}
              className={approvalChrome}
            />
          ) : style === 'easeui_tool_approval' || style === 'easeui_approval' ? (
            <EaseToolApproval
              title="Allow shell_exec?"
              description="cargo test --workspace --locked"
              status="pending"
              onApprove={() => {}}
              onDeny={() => {}}
              className={approvalChrome}
            />
          ) : style === 'kokonut_approval' ? (
            <KokonutAIToolApproval
              className={approvalChrome}
              calls={[
                {
                  id: 'ka-1',
                  tool: 'shell_exec',
                  title: 'Allow Run command?',
                  input: 'cargo test --workspace --locked',
                  reason: 'Run workspace verification tests inside /workspace/zenko.',
                  destructive: false,
                  state: 'approval-requested',
                },
              ]}
              onRespond={() => {}}
            />
          ) : style === 'uistacks_approval_request' ? (
            <UiStacksApprovalRequest
              overline="shell_exec"
              title="Approve shell_exec?"
              description="Run cargo test --workspace inside /workspace/zenko"
              risk="low"
              details={[
                { label: 'Command', value: 'cargo test --workspace', mono: true },
                { label: 'Scope', value: 'workspace-local', mono: true },
              ]}
              onApprove={() => {}}
              onDeny={() => {}}
              className={approvalChrome}
            />
          ) : style === 'ai_elements_confirmation' ? (
            <AiElementsConfirmation
              title="Approve shell_exec?"
              description="Run cargo test --workspace inside /workspace/zenko"
              status="pending"
              onApprove={() => {}}
              onReject={() => {}}
              className={approvalChrome}
            />
          ) : style === 'beautifului_approval_card' ? (
            <BeautifulUiApprovalCard
              title="Allow shell_exec?"
              description="Run workspace verification tests before shipping."
              toolName="shell_exec"
              command="cargo test --workspace --locked"
              status="pending"
              onApprove={() => {}}
              onAlwaysAllow={() => {}}
              onReject={() => {}}
              className={approvalChrome}
            />
          ) : style === 'beui_approval_card' ? (
            <BeuiApprovalCard
              title="Approve shell_exec?"
              description="Run cargo test --workspace inside /workspace/zenko"
              status="pending"
              onApprove={() => {}}
              onReject={() => {}}
              className={approvalChrome}
            />
          ) : style === 'beui_tool_approval' ? (
            <BeuiToolApproval
              tool="shell_exec"
              title="Allow Run command?"
              description="Execute workspace test suite before tagging v0.1.144."
              status="pending"
              defaultOpen
              parameters={[
                {
                  id: 'cmd',
                  label: 'Command',
                  value: <BeuiToolApprovalCode code="cargo test --workspace --locked" language="bash" />,
                },
              ]}
              onApprove={() => {}}
              onAlwaysAllow={() => {}}
              onDeny={() => {}}
              className={approvalChrome}
            />
          ) : (
            <ToolCall
              name="shell_exec"
              title="Run command"
              detail="cargo test --workspace"
              state="approval-requested"
              variant={toolVariant}
              className={approvalChrome}
              input={{ command: 'cargo test --workspace' }}
              approval={{ id: 'demo-approval', reason: 'Permission required for shell_exec.' }}
              onApprove={() => {}}
              onDeny={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_web_fetch: () => {
      const wfChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_web_fetch')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'web_fetch',
              verb: 'Fetch page',
              detail: 'chatcn.dev/docs/installation',
              durationMs: 680,
              inputObj: { url: 'https://chatcn.dev/docs/installation' },
              output: '200 OK — ChatCN — Component Registry\nAccessible, theme-driven chat primitives built for Radix UI and Tailwind CSS v4.',
              chipKind: 'read',
              action: 'fetch',
              icon: Globe,
            },
            <ToolWebFetch
              name="web_fetch"
              state="output-available"
              variant={toolVariant}
              className={wfChrome}
              durationMs={680}
              url="https://chatcn.dev/docs/installation"
              pageTitle="ChatCN — Component Registry"
              status={200}
              excerpt="Accessible, theme-driven chat primitives built for Radix UI and Tailwind CSS v4."
              defaultOpen
            />,
            wfChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_web_search: () => {
      const wsChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_web_search')
      return (
        <ChatCnPreviewStage ui={ui}>
          {chatSlot.chatcn_tool_web_search_variant === 'aui_web_search' ? (
            <AuiWebSearch
              query="RFC 7519 JWT algorithm confusion prevention"
              visibleResults={3}
              searching={false}
              cycle={0}
              className={wsChrome}
              results={[
                { title: 'RFC 7519 — JSON Web Token (JWT)', domain: 'datatracker.ietf.org', url: 'https://datatracker.ietf.org/doc/html/rfc7519' },
                { title: 'OWASP WSTG — Testing JSON Web Tokens', domain: 'owasp.org', url: 'https://owasp.org/www-project-web-security-testing-guide/' },
                { title: 'Zenko — Native Rust Autonomous Agent', domain: 'github.com', url: 'https://github.com/aswin402/zenko' },
              ]}
            />
          ) : chatSlot.chatcn_tool_web_search_variant === 'uistacks_web_search' ? (
            <UiStacksWebSearchProgress
              query="RFC 7519 JWT algorithm confusion prevention"
              isSearching={false}
              className={wsChrome}
              results={[
                { title: 'RFC 7519 — JSON Web Token (JWT)', domain: 'datatracker.ietf.org', url: 'https://datatracker.ietf.org/doc/html/rfc7519' },
                { title: 'OWASP WSTG — Testing JSON Web Tokens', domain: 'owasp.org', url: 'https://owasp.org/www-project-web-security-testing-guide/' },
              ]}
            />
          ) : chatSlot.chatcn_tool_web_search_variant === 'rareui_web_search' ? (
            <RareUiWebSearch
              query="RFC 7519 JWT algorithm confusion prevention"
              status="done"
              defaultOpen
              className={wsChrome}
              sources={[
                {
                  id: 'ws1',
                  url: 'https://datatracker.ietf.org/doc/html/rfc7519',
                  title: 'RFC 7519 — JSON Web Token (JWT)',
                  snippet: 'Applications MUST validate the alg header parameter against an explicit allowlist.',
                },
                {
                  id: 'ws2',
                  url: 'https://owasp.org/www-project-web-security-testing-guide/',
                  title: 'OWASP WSTG — Testing JSON Web Tokens',
                  snippet: 'Reject alg=none tokens and never mix asymmetric public keys with HMAC verification.',
                },
                {
                  id: 'ws3',
                  url: 'https://github.com/aswin402/zenko',
                  title: 'Zenko — Native Rust Autonomous Agent',
                  snippet: 'Zero-key search cascade and local web fetch engine.',
                },
              ]}
            />
          ) : (
            renderSpecializedToolPreview(
              rawToolVariant,
              {
                tool: 'zsearch',
                verb: 'Web search',
                detail: 'RFC 7519 JWT algorithm confusion',
                durationMs: 490,
                inputObj: { query: 'RFC 7519 JWT algorithm confusion prevention' },
                output: '1. RFC 7519 — JSON Web Token (JWT) (datatracker.ietf.org)\n2. OWASP WSTG — Testing JSON Web Tokens (owasp.org)',
                chipKind: 'read',
                action: 'search',
                icon: Globe,
              },
              <ToolWebSearch
                name="zsearch"
                state="output-available"
                variant={toolVariant}
                className={wsChrome}
                durationMs={490}
                query="RFC 7519 JWT algorithm confusion prevention"
                defaultOpen
                results={[
                  {
                    id: 'ws1',
                    url: 'https://datatracker.ietf.org/doc/html/rfc7519',
                    title: 'RFC 7519 — JSON Web Token (JWT)',
                    domain: 'datatracker.ietf.org',
                    snippet: 'Applications MUST validate the alg header parameter against an explicit allowlist.',
                  },
                  {
                    id: 'ws2',
                    url: 'https://owasp.org/www-project-web-security-testing-guide/',
                    title: 'OWASP WSTG — Testing JSON Web Tokens',
                    domain: 'owasp.org',
                    snippet: 'Reject alg=none tokens and never mix asymmetric public keys with HMAC verification.',
                  },
                ]}
              />,
              wsChrome,
              traceDensity,
            )
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_browser: () => {
      const brChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_browser')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'zbrowser',
              verb: 'Browse web',
              detail: 'chatcn.dev/docs/installation',
              durationMs: 1420,
              inputObj: { action: 'navigate', url: 'https://chatcn.dev/docs/installation' },
              output: '1. Navigated to https://chatcn.dev/docs/installation\n2. Clicked "Radix UI Registry"\n3. Captured registry index screenshot',
              chipKind: 'run',
              action: 'browse',
              icon: Globe,
            },
            <ToolBrowser
              name="zbrowser"
              state="output-available"
              variant={toolVariant}
              className={brChrome}
              durationMs={1420}
              url="https://chatcn.dev/docs/installation"
              pageTitle="ChatCN — Installation"
              defaultOpen
              steps={[
                { kind: 'navigate', url: 'https://chatcn.dev/docs/installation', status: 'done' },
                { kind: 'click', target: 'Radix UI Registry', status: 'done' },
                { kind: 'screenshot', target: 'Captured registry index', status: 'done' },
              ]}
            />,
            brChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_memory: () => {
      const memChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_memory')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'memory_manage',
              verb: 'Update memory',
              detail: 'Independent component chrome rule',
              durationMs: 34,
              inputObj: {
                action: 'update',
                memory: 'Keep Border, Corner Radius, and Background independent per component.',
              },
              output:
                '- Previous: Use global border/background chrome across all chat components.\n+ Updated: Keep Border, Corner Radius, and Background independent per component; share only global Theme, Fonts, and Icons.',
              language: 'diff',
              chipKind: 'write',
              action: 'edit',
              icon: Brain,
            },
            <div className="flex flex-col gap-2">
              <ToolMemory
                name="memory_manage"
                action="update"
                state="output-available"
                variant={toolVariant}
                className={memChrome}
                durationMs={34}
                previous="Use global border/background chrome across all chat components."
                memory="Keep Border, Corner Radius, and Background independent per component; share only global Theme, Fonts, and Icons."
                onUndo={() => {}}
                onManage={() => {}}
                defaultOpen
              />
            </div>,
            memChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_file_read: () => {
      const frChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_file_read')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'read_file',
              verb: 'Read file',
              detail: 'src/lib/runs.ts (L12–18)',
              durationMs: 28,
              inputObj: { path: 'src/lib/runs.ts', start_line: 12, end_line: 18 },
              output: SAMPLE_TS_CODE,
              language: 'typescript',
              chipKind: 'read',
              action: 'read',
              icon: FileText,
            },
            <ToolFileRead
              name="read_file"
              state="output-available"
              variant={toolVariant}
              className={frChrome}
              durationMs={28}
              path="src/lib/runs.ts"
              startLine={12}
              endLine={18}
              content={SAMPLE_TS_CODE}
              defaultOpen
            />,
            frChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_file_edit: () => (
      <ChatCnPreviewStage ui={ui}>
        {chatSlot.diff_style === 'aui_code_diff' ? (
          <AuiCodeDiff
            filename="src/lib/runs.ts"
            additions={1}
            deletions={1}
            cycle={0}
            className={fileDiffChrome}
            lines={[
              { kind: 'context', text: 'export async function getRuns() {' },
              { kind: 'removed', text: '  return db.runs.findMany({ include: { logs: true } })' },
              { kind: 'added', text: '  return db.runs.findMany({ take: 20, orderBy: { createdAt: "desc" } })' },
              { kind: 'context', text: '}' },
            ]}
          />
        ) : chatSlot.diff_style === 'aui_reviewable_diff' ? (
          <AuiReviewableDiff
            filename="src/lib/runs.ts"
            className={fileDiffChrome}
            onKeep={() => {}}
            onDiscard={() => {}}
            onApply={() => {}}
            hunks={[
              {
                id: 'h1',
                range: '@@ -12,5 +12,5 @@',
                decision: 'pending',
                lines: [
                  { kind: 'context', text: 'export async function getRuns() {' },
                  { kind: 'removed', text: '  return db.runs.findMany({ include: { logs: true } })' },
                  { kind: 'added', text: '  return db.runs.findMany({ take: 20, orderBy: { createdAt: "desc" } })' },
                  { kind: 'context', text: '}' },
                ],
              },
            ]}
          />
        ) : chatSlot.diff_style === 'beui_pro_diff' ? (
          <BeuiProDiffReviewFiles
            diff={SAMPLE_DIFF_PATCH}
            fallbackName="src/lib/runs.ts"
            className={fileDiffChrome}
          />
        ) : chatSlot.diff_style === 'kokonut_diff' ? (
          <KokonutAIDiffReview
            files={unifiedDiffToKokonutFiles(SAMPLE_DIFF_PATCH, 'src/lib/runs.ts')}
            className={fileDiffChrome}
          />
        ) : chatSlot.diff_style === 'beui_file_diff' ? (
          <BeuiFileDiff
            file="src/lib/runs.ts"
            lines={parseUnifiedDiffToBeuiLines(SAMPLE_DIFF_PATCH)}
            status="complete"
            defaultOpen
            className={fileDiffChrome}
          />
        ) : (
          <ToolFileEdit
            name="edit_file"
            state="output-available"
            variant={toolVariant}
            className={fileDiffChrome}
            durationMs={94}
            path="src/lib/runs.ts"
            diff={SAMPLE_DIFF_PATCH}
            defaultOpen
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_tool_file_write: () => {
      const fwChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_file_write')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'write_file',
              verb: 'Write file',
              detail: 'src/lib/cache.ts',
              durationMs: 44,
              inputObj: { path: 'src/lib/cache.ts', overwrite: true },
              output: 'export const CACHE_TTL_MS = 60_000\nexport const MAX_ENTRIES = 256',
              language: 'typescript',
              chipKind: 'write',
              action: 'edit',
              icon: Pencil,
            },
            <ToolFileWrite
              name="write_file"
              state="output-available"
              variant={toolVariant}
              className={fwChrome}
              durationMs={44}
              path="src/lib/cache.ts"
              content="export const CACHE_TTL_MS = 60_000\nexport const MAX_ENTRIES = 256"
              overwrite
              defaultOpen
            />,
            fwChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_search_code: () => {
      const scChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_search_code')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'search_code',
              verb: 'Search code',
              detail: 'getRuns (2 matches)',
              durationMs: 125,
              inputObj: { query: 'getRuns', path: 'src/' },
              output:
                'src/lib/runs.ts:12  export async function getRuns() {\nsrc/routes/runs.tsx:28  const runs = await getRuns()',
              language: 'typescript',
              chipKind: 'read',
              action: 'search',
              icon: FolderSearch,
            },
            <ToolSearchCode
              name="search_code"
              state="output-available"
              variant={toolVariant}
              className={scChrome}
              durationMs={125}
              query="getRuns"
              matches={[
                { path: 'src/lib/runs.ts', line: 12, text: 'export async function getRuns() {' },
                { path: 'src/routes/runs.tsx', line: 28, text: 'const runs = await getRuns()' },
              ]}
              defaultOpen
            />,
            scChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_bash: () => {
      const bashChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_bash')
      return (
        <ChatCnPreviewStage ui={ui}>
          {chatSlot.chatcn_tool_bash_variant === 'aui_terminal_block' ? (
            <AuiTerminalBlock
              command="cargo test --workspace"
              cwd="/workspace/zenko"
              exitCode={0}
              durationMs={660}
              done={true}
              visibleCount={3}
              className={bashChrome}
              lines={[
                '✓ crates/zenko-core  108 passed  (0.12s)',
                '✓ crates/zenko-tools 129 passed  (0.54s)',
                '→ All workspace checks passed with 0 warnings.',
              ]}
            />
          ) : chatSlot.chatcn_tool_bash_variant === 'aui_code_runner' ? (
            <AuiCodeRunner
              language="bash"
              code="cargo test --workspace"
              state="ok"
              durationMs={660}
              output={[
                '✓ crates/zenko-core  108 passed  (0.12s)',
                '✓ crates/zenko-tools 129 passed  (0.54s)',
              ]}
              className={bashChrome}
            />
          ) : chatSlot.chatcn_tool_bash_variant === 'aimran_copy_command' ? (
            <div className="flex justify-center">
              <CopyCommand
                command="cargo test --workspace"
                accent="var(--accent)"
                className={bashChrome}
              />
            </div>
          ) : chatSlot.chatcn_tool_bash_variant === 'kokonut_terminal' ? (
            <KokonutTerminal
              command="cargo test --workspace"
              cwd="/workspace/zenko"
              exitCode={0}
              durationLabel="660ms"
              output={'✓ crates/zenko-core  108 passed  (0.12s)\n✓ crates/zenko-tools 129 passed  (0.54s)\n→ All workspace checks passed with 0 warnings.'}
              className={bashChrome}
            />
          ) : (
            renderSpecializedToolPreview(
              rawToolVariant,
              {
                tool: 'shell_exec',
                verb: 'Run command',
                detail: 'cargo test --workspace',
                durationMs: 660,
                inputObj: { command: 'cargo test --workspace', cwd: '/workspace/zenko' },
                output: '✓ crates/zenko-core 108 passed (0.12s)\n✓ crates/zenko-tools 129 passed (0.54s)',
                language: 'bash',
                chipKind: 'run',
                action: 'run',
                icon: Terminal,
              },
              <ToolBash
                name="shell_exec"
                state="output-available"
                variant={toolVariant}
                className={bashChrome}
                durationMs={660}
                command="cargo test --workspace"
                cwd="/workspace/zenko"
                exitCode={0}
                output={SAMPLE_ANSI}
                defaultOpen
              />,
              bashChrome,
              traceDensity,
            )
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_code_exec: () => {
      const ceVar = chatSlot.chatcn_tool_code_exec_variant || 'chatcn'
      const ceChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_code_exec')
      return (
        <ChatCnPreviewStage ui={ui}>
          {ceVar === 'aui_code_runner' ? (
            <AuiCodeRunner
              language="python"
              code={'latencies = [120, 145, 138, 152]\nprint(f"p50 = {sorted(latencies)[2]}ms")'}
              state="ok"
              durationMs={310}
              output={['p50 = 145ms', '→ return value: 145']}
              className={ceChrome}
            />
          ) : (
            <ToolCodeExec
              name="code_exec"
              state="output-available"
              variant={ceVar === 'chatcn_card' ? 'card' : 'inline'}
              className={ceChrome}
              durationMs={310}
              language="python"
              code={'latencies = [120, 145, 138, 152]\nprint(f"p50 = {sorted(latencies)[2]}ms")'}
              stdout="p50 = 145ms"
              result="145"
              defaultOpen
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_mcp: () => {
      const mcpChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_mcp')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'mcp__github__list_pull_requests',
              verb: 'MCP · github',
              detail: 'list_pull_requests',
              durationMs: 410,
              inputObj: { repo: 'aswin402/zenko', state: 'open' },
              output: '{"count": 2, "latest": "v0.1.160 ChatCN suite"}',
              language: 'json',
              chipKind: 'run',
              action: 'run',
              icon: Plug,
            },
            <ToolMcp
              name="mcp__github__list_pull_requests"
              state="output-available"
              variant={toolVariant}
              className={mcpChrome}
              durationMs={410}
              server="github"
              tool="list_pull_requests"
              input={{ repo: 'aswin402/zenko', state: 'open' }}
              output={{ count: 2, latest: 'v0.1.160 ChatCN suite' }}
              defaultOpen
            />,
            mcpChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_fallback: () => {
      const fbChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_fallback')
      return (
        <ChatCnPreviewStage ui={ui}>
          {renderSpecializedToolPreview(
            rawToolVariant,
            {
              tool: 'knowledge_graph',
              verb: 'Knowledge graph',
              detail: 'query · orchestrator',
              durationMs: 52,
              inputObj: { action: 'query', topic: 'orchestrator' },
              output: 'Matched 6 nodes and 11 edges across skills & memories.',
              chipKind: 'read',
              action: 'search',
              icon: Wrench,
            },
            <ToolFallback
              name="knowledge_graph"
              title="Knowledge graph"
              state="output-available"
              variant={toolVariant}
              className={fbChrome}
              durationMs={52}
              input={{ action: 'query', topic: 'orchestrator' }}
              output="Matched 6 nodes and 11 edges across skills & memories."
              defaultOpen
            />,
            fbChrome,
            traceDensity,
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_changed_files: () => {
      const cfVar = chatSlot.chatcn_changed_files_variant || 'card'
      const cfChrome = resolveComponentChrome(chatSlot, 'chatcn_changed_files')
      return (
        <ChatCnPreviewStage ui={ui}>
          {cfVar === 'beui_file_tree' ? (
            <BeuiFileTree
              defaultExpandedIds={['webui', 'crates']}
              defaultValue="webui/ThinkingActivityKit.tsx"
              className={cfChrome}
            >
              <BeuiFileTreeFolder value="webui" name="webui/src/components/chat">
                <BeuiFileTreeFile value="webui/ThinkingActivityKit.tsx" name="ThinkingActivityKit.tsx (+437)" />
                <BeuiFileTreeFile value="webui/AgentResponseFlow.tsx" name="AgentResponseFlow.tsx (+14/-139)" />
              </BeuiFileTreeFolder>
              <BeuiFileTreeFolder value="crates" name="crates/zenko-core/src">
                <BeuiFileTreeFile value="crates/ui.rs" name="ui.rs (+42/-4)" />
              </BeuiFileTreeFolder>
            </BeuiFileTree>
          ) : cfVar === 'aui_file_tree' ? (
            <AuiFileTree
              title="Changed Workspace Files"
              visibleCount={5}
              totalAdditions={493}
              totalDeletions={143}
              className={cfChrome}
              nodes={[
                { path: 'webui/src/components/chat', name: 'webui/src/components/chat', depth: 0, kind: 'folder' },
                { path: 'webui/src/components/chat/ThinkingActivityKit.tsx', name: 'ThinkingActivityKit.tsx', depth: 1, kind: 'file', additions: 437, deletions: 0 },
                { path: 'webui/src/components/chat/AgentResponseFlow.tsx', name: 'AgentResponseFlow.tsx', depth: 1, kind: 'file', additions: 14, deletions: 139 },
                { path: 'crates/zenko-core/src', name: 'crates/zenko-core/src', depth: 0, kind: 'folder' },
                { path: 'crates/zenko-core/src/ui.rs', name: 'ui.rs', depth: 1, kind: 'file', additions: 42, deletions: 4 },
              ]}
            />
          ) : cfVar === 'ai_elements_file_tree' ? (
            <AiElementsFileTree
              className={cfChrome}
              defaultSelected="webui/src/components/chat/ThinkingActivityKit.tsx"
              nodes={[
                {
                  path: 'webui',
                  name: 'webui/src/components',
                  kind: 'folder',
                  children: [
                    { path: 'webui/src/components/chat/ThinkingActivityKit.tsx', name: 'ThinkingActivityKit.tsx', kind: 'file', badge: '+437' },
                    { path: 'webui/src/components/chat/AgentResponseFlow.tsx', name: 'AgentResponseFlow.tsx', kind: 'file', badge: '+14 -139' },
                  ],
                },
                {
                  path: 'crates',
                  name: 'crates/zenko-core/src',
                  kind: 'folder',
                  children: [
                    { path: 'crates/zenko-core/src/ui.rs', name: 'ui.rs', kind: 'file', badge: '+95' },
                  ],
                },
              ]}
            />
          ) : (
            <ChangedFiles
              variant={cfVar === 'plain' ? 'plain' : 'card'}
              className={cfChrome}
              defaultValue="webui/src/components/chat/ThinkingActivityKit.tsx"
              reviewed={['crates/zenko-core/src/ui.rs']}
              files={[
                { path: 'webui/src/components/chat/ThinkingActivityKit.tsx', status: 'added', additions: 437, deletions: 0 },
                { path: 'webui/src/components/chat/AgentResponseFlow.tsx', status: 'modified', additions: 14, deletions: 139 },
                { path: 'crates/zenko-core/src/ui.rs', status: 'modified', additions: 42, deletions: 4 },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_test_results: () => {
      const trVar = chatSlot.chatcn_test_results_variant || 'chatcn'
      const trChrome = resolveComponentChrome(chatSlot, 'chatcn_test_results')
      return (
        <ChatCnPreviewStage ui={ui}>
          {trVar === 'ai_elements_tests' ? (
            <AiElementsTestResults
              title="cargo test --workspace"
              passed={2}
              failed={1}
              durationMs={1420}
              className={trChrome}
              cases={[
                { id: 't-1', name: 'studio_schema_enforces_global_theme_colors', status: 'passed', durationMs: 12 },
                { id: 't-2', name: 'every_component_has_independent_surface_chrome', status: 'passed', durationMs: 18 },
                { id: 't-3', name: 'rejects_unpinned_jwt_none_algorithm', status: 'failed', durationMs: 44 },
              ]}
            />
          ) : trVar === 'compact' ? (
            <div
              className={cn(
                'flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 px-3.5 py-2.5 text-xs',
                trChrome,
              )}
            >
              <span className="font-mono font-medium text-[var(--fg)]">cargo test --workspace</span>
              <span className="flex items-center gap-2 font-mono text-[11px]">
                <span className="text-[var(--success)]">2 passed</span>
                <span className="text-[var(--destructive)]">1 failed</span>
                <span className="text-[var(--muted)]">1.4s</span>
              </span>
            </div>
          ) : (
            <TestResults
              title="cargo test --workspace"
              durationMs={1420}
              onRerunFailed={() => {}}
              className={trChrome}
              tests={[
                {
                  id: 't-1',
                  name: 'studio_schema_enforces_global_theme_colors_and_fonts_only',
                  file: 'crates/zenko-core/src/studio_schema/tree.rs',
                  status: 'passed',
                  durationMs: 12,
                },
                {
                  id: 't-2',
                  name: 'every_component_has_independent_surface_chrome',
                  file: 'crates/zenko-core/src/studio_schema/tree.rs',
                  status: 'passed',
                  durationMs: 18,
                },
                {
                  id: 't-3',
                  name: 'rejects_unpinned_jwt_none_algorithm',
                  file: 'src/middleware/auth.test.ts',
                  status: 'failed',
                  durationMs: 44,
                  error: {
                    message: 'Expected HTTP 401 Unauthorized, received 200 OK',
                    expected: '401',
                    actual: '200',
                  },
                },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_stack_trace: () => {
      const stVar = chatSlot.chatcn_stack_trace_variant || 'card'
      const stChrome = resolveComponentChrome(chatSlot, 'chatcn_stack_trace')
      return (
        <ChatCnPreviewStage ui={ui}>
          {stVar === 'ai_elements_stack' ? (
            <AiElementsStackTrace
              errorType="TypeError"
              message="Cannot read properties of undefined (reading 'algorithms')"
              className={stChrome}
              frames={[
                { fn: 'verifyToken', file: 'src/middleware/auth.ts:42:18' },
                { fn: 'authenticateRequest', file: 'src/server/router.ts:118:24' },
                { fn: 'processTicksAndRejections', file: 'node:internal/process/task_queues:95:5', internal: true },
              ]}
            />
          ) : (
            <StackTrace
              variant={stVar === 'compact' ? 'compact' : 'card'}
              appRoot="/workspace/zenko/"
              className={stChrome}
              trace={`TypeError: Cannot read properties of undefined (reading 'algorithms')
    at verifyToken (/workspace/zenko/src/middleware/auth.ts:42:18)
    at authenticateRequest (/workspace/zenko/src/server/router.ts:118:24)
    at processTicksAndRejections (node:internal/process/task_queues:95:5)`}
            />
          )}
        </ChatCnPreviewStage>
      )
    },

    // ── Planning, Agents & Git ───────────────────────────────────────────────
    chatcn_plan: () => {
      const plVar = chatSlot.chatcn_plan_variant || 'chatcn'
      const plChrome = resolveComponentChrome(chatSlot, 'chatcn_plan')
      return (
        <ChatCnPreviewStage ui={ui}>
          {plVar === 'aui_agent_plan' ? (
            <AuiAgentPlan
              title="Optimize runs endpoint latency"
              subtitle="Trim eager log joins and cap pagination to 20 rows."
              className={plChrome}
              steps={[
                { id: '1', title: 'Inspect getRuns query in src/lib/runs.ts', status: 'done' },
                { id: '2', title: 'Remove eager logs join and add limit=20', status: 'in_progress' },
                { id: '3', title: 'Run integration tests and verify P95 < 200ms', status: 'pending' },
              ]}
            />
          ) : plVar === 'kobra_plan_card' ? (
            <KobraPlanCard
              goal="Optimize runs endpoint latency"
              className={plChrome}
              items={[
                { id: '1', text: 'Inspect getRuns query in src/lib/runs.ts', status: 'done' },
                { id: '2', text: 'Remove eager logs join and add limit=20', status: 'active' },
                { id: '3', text: 'Run integration tests and verify P95 < 200ms', status: 'pending' },
              ]}
            />
          ) : plVar === 'kokonut_plan' ? (
            <KokonutPlan
              title="Optimize runs endpoint latency"
              subtitle="Trim eager log joins and cap pagination to 20 rows."
              className={plChrome}
              steps={[
                { id: '1', title: 'Inspect getRuns query in src/lib/runs.ts', status: 'done' },
                { id: '2', title: 'Remove eager logs join and add limit=20', status: 'running' },
                { id: '3', title: 'Run integration tests and verify P95 < 200ms', status: 'pending' },
              ]}
            />
          ) : plVar === 'uistacks_plan_card' ? (
            <UiStacksPlanCard
              title="Optimize runs query latency"
              className={plChrome}
              tasks={[
                { id: '1', session_id: 'demo', title: 'Inspect getRuns query in src/lib/runs.ts', description: '', status: 'done', depends_on: [], priority: 1, created_at: '', updated_at: '' },
                { id: '2', session_id: 'demo', title: 'Remove eager logs join and add limit=20', description: '', status: 'in_progress', depends_on: [], priority: 2, created_at: '', updated_at: '' },
                { id: '3', session_id: 'demo', title: 'Run integration tests and verify P95 < 200ms', description: '', status: 'pending', depends_on: [], priority: 3, created_at: '', updated_at: '' },
              ]}
            />
          ) : plVar === 'ai_elements_plan' ? (
            <AiElementsPlan
              title="Optimize runs endpoint latency"
              description="Trim eager log joins and cap pagination to 20 rows."
              isStreaming
              className={plChrome}
              steps={[
                { id: '1', title: 'Inspect getRuns query in src/lib/runs.ts', done: true },
                { id: '2', title: 'Remove eager logs join and add limit=20', done: false },
                { id: '3', title: 'Run integration tests and verify P95 < 200ms', done: false },
              ]}
            />
          ) : (
            <Plan
              title="Optimize runs endpoint latency"
              description="Trim eager log joins and cap pagination to 20 rows."
              state="running"
              className={plChrome}
              steps={[
                { id: '1', title: 'Inspect getRuns query in src/lib/runs.ts', status: 'done' },
                { id: '2', title: 'Remove eager logs join and add limit=20', status: 'in-progress' },
                { id: '3', title: 'Run integration tests and verify P95 < 200ms', status: 'pending' },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_todo_list: () => {
      const cbStyle = chatSlot.chat_checkbox_style || 'beui_checkbox'
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-col gap-3">
            {chatSlot.task_list_style === 'chatcn_task' ? (
              <div className={cn('flex flex-col gap-2', todoChrome)}>
                <Task status="done" title="Index workspace symbols" durationMs={840} detail="184 files" />
                <Task
                  status="in-progress"
                  title="Verify Rust & WebUI build"
                  activeTitle="Verifying Rust & WebUI build"
                  detail="Running cargo test --workspace"
                />
              </div>
            ) : chatSlot.task_list_style === 'ai_elements_task' ? (
              <AiElementsTask
                title="Found 3 matching workspace files"
                className={todoChrome}
                items={[
                  { id: '1', text: 'Read thinking animation kit', file: 'ThinkingActivityKit.tsx' },
                  { id: '2', text: 'Updated studio schema options', file: 'studio_schema/tree.rs' },
                  { id: '3', text: 'Verified live preview registry', file: 'ChatCnRichPreviews.tsx' },
                ]}
              />
            ) : chatSlot.task_list_style === 'aui_todo_list' ? (
              <AuiTodoList
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', text: 'Audit per-component chrome keys', status: 'done' },
                  { id: '2', text: 'Wire AICSS & Assistant-UI elements', status: 'active' },
                  { id: '3', text: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'interior_task_steps' ? (
              <InteriorTaskSteps
                title="Session Tasks"
                current={1}
                className={todoChrome}
                steps={[
                  { id: '1', label: 'Audit per-component chrome keys' },
                  { id: '2', label: 'Wire AICSS & Assistant-UI elements' },
                  { id: '3', label: 'Run full workspace verification' },
                ]}
              />
            ) : chatSlot.task_list_style === 'dissolve_task_check' ? (
              <DissolveTaskList
                title="Session Tasks"
                interactive
                className={todoChrome}
                items={[
                  { id: '1', text: 'Audit per-component chrome keys', status: 'done' },
                  { id: '2', text: 'Wire AICSS & Assistant-UI elements', status: 'active' },
                  { id: '3', text: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'kobra_task_list' ? (
              <KobraTaskList
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', text: 'Audit per-component chrome keys', status: 'done' },
                  { id: '2', text: 'Wire AICSS & Assistant-UI elements', status: 'active' },
                  { id: '3', text: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'smoothui_task_list' ? (
              <SmoothUiTaskList
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', title: 'Audit agent execution rail tokens', status: 'done' },
                  { id: '2', title: 'Wire SmoothUI & KokonutUI options', status: 'in_progress' },
                  { id: '3', title: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'rareui_task_list' ? (
              <RareUiTaskList
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', title: 'Audit agent execution rail tokens', status: 'done', meta: '0.4s' },
                  { id: '2', title: 'Wire RareUI & KokonutUI components', status: 'in_progress', meta: 'live' },
                  { id: '3', title: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'kokonut_todo' ? (
              <KokonutTodo
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', label: 'Audit agent execution rail tokens', status: 'done' },
                  { id: '2', label: 'Wire KokonutUI primitives', status: 'running' },
                  { id: '3', label: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : chatSlot.task_list_style === 'uistacks_checks_list' ? (
              <UiStacksChecksList
                title="Verification Checks"
                className={todoChrome}
                tasks={[
                  { id: '1', session_id: 'demo', title: 'cargo test -p zenko-core', description: '108 tests passed', status: 'done', depends_on: [], priority: 1, created_at: '', updated_at: '' },
                  { id: '2', session_id: 'demo', title: 'npm --prefix webui run build', description: 'Bundling dist/', status: 'in_progress', depends_on: [], priority: 2, created_at: '', updated_at: '' },
                  { id: '3', session_id: 'demo', title: 'just verify', description: 'Full workspace verification', status: 'pending', depends_on: [], priority: 3, created_at: '', updated_at: '' },
                ]}
              />
            ) : chatSlot.task_list_style === 'ai_elements_queue' ? (
              <AiElementsQueue
                title="Session Queue"
                className={todoChrome}
                items={[
                  { id: '1', title: 'Fix duplicate loading dots animation', completed: true },
                  { id: '2', title: 'Wire shadcn/ui AI Elements options', description: 'Live in Studio & Chat', completed: false },
                  { id: '3', title: 'Run full workspace verification', completed: false },
                ]}
              />
            ) : chatSlot.task_list_style === 'beui_todo' ? (
              <BeuiTodoList
                title="Session Tasks"
                defaultOpen
                className={todoChrome}
                items={[
                  { id: '1', title: 'Fix duplicate thinking animation', status: 'completed' },
                  { id: '2', title: 'Wire BeUI & ChatCN components', status: 'in-progress' },
                  { id: '3', title: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            ) : (
              <TodoList
                title="Session Tasks"
                className={todoChrome}
                items={[
                  { id: '1', title: 'Fix duplicate thinking animation', status: 'done' },
                  {
                    id: '2',
                    title: 'Wire specialized ChatCN tool renderers',
                    activeTitle: 'Wiring specialized ChatCN tool renderers',
                    status: 'in-progress',
                  },
                  { id: '3', title: 'Run full workspace verification', status: 'pending' },
                ]}
              />
            )}
            <div
              data-slot="todo-markdown-checkboxes"
              data-checkbox-style={cbStyle}
              className="rounded-lg border border-[var(--border)]/60 bg-[var(--surface)]/45 px-3 py-2"
            >
              <div className="mb-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Markdown checkboxes ({cbStyle})
              </div>
              <Markdown checkboxStyle={cbStyle}>
                {`- [x] Stream thinking & latest tool calls vertically\n- [ ] Verify workspace build & tests`}
              </Markdown>
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_task: () => {
      const tkVar = chatSlot.chatcn_task_variant || 'chatcn'
      const tkChrome = resolveComponentChrome(chatSlot, 'chatcn_task')
      return (
        <ChatCnPreviewStage ui={ui}>
          {tkVar === 'ai_elements_task' ? (
            <AiElementsTask
              title="Found 3 matching workspace files"
              className={tkChrome}
              items={[
                { id: '1', text: 'Read thinking animation kit', file: 'ThinkingActivityKit.tsx' },
                { id: '2', text: 'Updated studio schema options', file: 'studio_schema/tree.rs' },
                { id: '3', text: 'Verified live preview registry', file: 'ChatCnRichPreviews.tsx' },
              ]}
            />
          ) : (
            <div className={cn('flex flex-col gap-2', tkChrome)}>
              <Task status="done" title="Index workspace symbols" durationMs={840} detail="184 files" />
              <Task
                status="in-progress"
                title="Verify Rust & WebUI build"
                activeTitle="Verifying Rust & WebUI build"
                detail="Running cargo test --workspace"
              />
            </div>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_subagent: () => {
      const saChrome = resolveComponentChrome(chatSlot, 'chatcn_subagent')
      return (
        <ChatCnPreviewStage ui={ui}>
          <div data-subagent-variant="card">
            <Subagent
              name="Codebase Researcher"
              status="done"
              task="Audit ChatStream and studio_schema bindings"
              summary="Verified all ChatCN components and zero duplicate thinking loops."
              toolCount={6}
              durationMs={3400}
              defaultOpen={true}
              className={saChrome}
              steps={[
                { id: '1', label: 'Scan webui/src/components/ui/chatcn', status: 'done' },
                { id: '2', label: 'Verify Radix TooltipProvider root', status: 'done' },
              ]}
            />
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_handoff: () => {
      const hoVar = chatSlot.chatcn_handoff_variant || 'card_banner'
      const hoChrome = resolveComponentChrome(chatSlot, 'chatcn_handoff')
      return (
        <ChatCnPreviewStage ui={ui}>
          <div data-handoff-variant={hoVar}>
            <Handoff
              from="Orchestrator"
              to="Security Auditor"
              reason="Verify tool approval policies before executing shell deployment"
              context="Target: crates/zenko-tools/src/shell.rs"
              status="done"
              className={cn(HANDOFF_VARIANT_CLASS[hoVar], hoChrome)}
            />
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_agent_card: () => {
      const agChrome = resolveComponentChrome(chatSlot, 'chatcn_agent_card')
      const rawAgentVar = chatSlot.chatcn_agent_card_variant || 'card'
      return (
        <ChatCnPreviewStage ui={ui}>
          {rawAgentVar === 'ai_elements_agent' ? (
            <AiElementsAgent
              name="Zenko Lead Engineer"
              model="claude-sonnet-4-6"
              instructions="Autonomous Rust & TypeScript systems engineer maintaining strict 60/30/10 theme fidelity and zero-warning builds."
              tools={['read_file', 'edit_file', 'shell_exec', 'knowledge_graph', 'zsearch']}
              className={agChrome}
            />
          ) : (
            <AgentCard
              name="Zenko Lead Engineer"
              description="Autonomous Rust & TypeScript systems engineer with workspace and browser tools."
              model="claude-sonnet-4-6"
              tools={['read_file', 'edit_file', 'shell_exec', 'knowledge_graph', 'zsearch']}
              status="running"
              variant={rawAgentVar === 'row' ? 'row' : 'card'}
              className={agChrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_questionnaire: () => {
      const qVar = chatSlot.chatcn_questionnaire_variant || 'card'
      const qChrome = resolveComponentChrome(chatSlot, 'chatcn_questionnaire')
      return (
        <ChatCnPreviewStage ui={ui}>
          {qVar === 'aui_option_list' ? (
            <AuiOptionList
              selectionMode="single"
              defaultValue={['workspace_and_ci']}
              confirmLabel="Apply choice"
              onConfirm={() => {}}
              className={qChrome}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended', recommended: true },
              ]}
            />
          ) : qVar === 'aui_question_flow' ? (
            <AuiQuestionFlow
              completeLabel="Continue"
              onComplete={() => {}}
              className={qChrome}
              steps={[
                {
                  id: 's1',
                  question: 'Which target should be updated?',
                  description: 'Step 1 of 2 — choose deployment scope',
                  options: [
                    { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                    { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended', recommended: true },
                  ],
                },
                {
                  id: 's2',
                  question: 'Run full verification before tagging?',
                  options: [
                    { id: 'yes', label: 'Yes — run just verify', recommended: true },
                    { id: 'quick', label: 'Quick typecheck only' },
                  ],
                },
              ]}
            />
          ) : qVar === 'beui_pro_questionnaire' ? (
            <BeuiProQuestionnaire
              title="Deployment Scope"
              question="Which target should be updated?"
              context="Select where migrations should run."
              className={qChrome}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ]}
              onSubmit={() => {}}
            />
          ) : qVar === 'kobra_question_card' ? (
            <KobraQuestionCard
              title="Deployment Scope"
              question="Which target should be updated?"
              context="Select where migrations should run."
              className={qChrome}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended', recommended: true },
              ]}
              onSubmit={() => {}}
            />
          ) : qVar === 'shadcn_questionnaire' ? (
            <ShadcnQuestionnaire
              title="Before applying the migration"
              prompt="Which target should be updated?"
              className={qChrome}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ]}
            />
          ) : qVar === 'uistacks_clarifying_question' ? (
            <UiStacksClarifyingQuestion
              question="Which target should be updated?"
              context="Choose deployment scope before running database migrations."
              className={qChrome}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ]}
              onSubmit={() => {}}
            />
          ) : (
            <Questionnaire
              title="Before applying the migration"
              className={cn(qVar === 'compact' && 'p-2.5 text-xs', qChrome)}
              questions={[
                {
                  id: 'scope',
                  type: 'single',
                  title: 'Which target should be updated?',
                  options: [
                    {
                      id: 'local',
                      label: 'Local workspace only',
                      description: qVar === 'compact' ? undefined : 'Fastest iteration',
                    },
                    {
                      id: 'workspace_and_ci',
                      label: 'Workspace + CI checks',
                      description: qVar === 'compact' ? undefined : 'Recommended',
                    },
                  ],
                },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_commit_card: () => {
      const cmVar = chatSlot.chatcn_commit_variant || 'chatcn'
      const cmChrome = resolveComponentChrome(chatSlot, 'chatcn_commit_card')
      return (
        <ChatCnPreviewStage ui={ui}>
          {cmVar === 'ai_elements_commit' ? (
            <AiElementsCommit
              sha="624a7dc"
              message="feat(webui): separated thinking/loader/state kit & AI elements"
              author="Zenko"
              className={cmChrome}
              files={[
                { path: 'webui/src/components/chat/ThinkingActivityKit.tsx', status: 'A', additions: 437, deletions: 0 },
                { path: 'webui/src/components/chat/PromptComposer.tsx', status: 'M', additions: 34, deletions: 12 },
              ]}
            />
          ) : (
            <CommitCard
              state="created"
              className={cmChrome}
              message="fix(chat): eliminate duplicate thinking shimmer and wire full ChatCN suite"
              sha="9394809"
              branch="main"
              files={[
                { path: 'webui/src/components/chat/ChatStream.tsx', status: 'modified', additions: 142, deletions: 48 },
                { path: 'webui/src/components/chat/PromptComposer.tsx', status: 'modified', additions: 34, deletions: 12 },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_research_progress: () => {
      const rpVar = chatSlot.chatcn_research_variant || 'card'
      const rpChrome = resolveComponentChrome(chatSlot, 'chatcn_research_progress')
      return (
        <ChatCnPreviewStage ui={ui}>
          {rpVar === 'ai_elements_cot' ? (
            <AiElementsChainOfThought
              title="Researching local Rust embedding indexes"
              durationLabel="14s"
              className={rpChrome}
              steps={[
                {
                  id: 'rp-cot-1',
                  label: 'Searching SQLite vec0 & FTS5 hybrid benchmarks',
                  kind: 'search',
                  status: 'complete',
                  badges: ['sqlite.org/wal.html', '18 sources found'],
                },
                {
                  id: 'rp-cot-2',
                  label: 'Comparing memory footprints across 10k–100k nodes',
                  kind: 'thought',
                  status: 'active',
                  badges: ['9 read'],
                },
              ]}
            />
          ) : (
            <ResearchProgress
              title="Benchmark local Rust embedding indexes under 64 MB RAM"
              status="running"
              phase="reading"
              variant={rpVar === 'plain' ? 'plain' : 'card'}
              sourcesFound={18}
              sourcesRead={9}
              startedAt={Date.now() - 14_000}
              className={rpChrome}
              plan={[
                { id: 'rp-1', title: 'Collect SQLite vec0 & FTS5 hybrid benchmarks', status: 'done' },
                { id: 'rp-2', title: 'Compare memory footprints across 10k–100k nodes', status: 'active' },
                { id: 'rp-3', title: 'Synthesize implementation recommendations', status: 'pending' },
              ]}
              current={{
                kind: 'read',
                text: 'SQLite WAL page cache tuning under bounded RSS',
                url: 'https://sqlite.org/wal.html',
              }}
              onCancel={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_retrieved_chunks: () => {
      const rcVar = chatSlot.chatcn_retrieved_chunks_variant || 'score'
      const rcChrome = resolveComponentChrome(chatSlot, 'chatcn_retrieved_chunks')
      if (rcVar === 'aui_retrieval_chunks') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <AuiRetrievalChunks
              title="Knowledge Graph & Vault Retrieval"
              className={rcChrome}
              chunks={[
                {
                  id: 'rc-1',
                  source: 'AGENTS.md',
                  section: 'Section 4 · Low-RAM Discipline',
                  score: 0.94,
                  excerpt: 'Use mimalloc, rustls (zero OpenSSL), bounded Tokio workers, SQLite WAL with bounded cache, and event-driven async tasks.',
                },
                {
                  id: 'rc-2',
                  source: 'crates/zenko-memory/src/db.rs',
                  section: 'L48-L62',
                  score: 0.86,
                  excerpt: 'PRAGMA journal_mode = WAL; PRAGMA cache_size = -8000; PRAGMA busy_timeout = 5000;',
                },
              ]}
            />
          </ChatCnPreviewStage>
        )
      }
      return (
        <ChatCnPreviewStage ui={ui}>
          <RetrievedChunks
            title="Knowledge Graph & Vault Retrieval"
            query="SQLite WAL bounded cache mimalloc"
            threshold={0.72}
            sort={rcVar === 'rank' ? 'rank' : 'score'}
            lineClamp={rcVar === 'compact' ? 2 : 3}
            className={rcChrome}
            chunks={[
              {
                id: 'rc-1',
                source: 'AGENTS.md',
                location: 'Section 4 · Low-RAM Discipline',
                score: 0.94,
                tokens: 128,
                used: true,
                text: 'Use mimalloc, rustls (zero OpenSSL), bounded Tokio workers, SQLite WAL with bounded cache, and event-driven async tasks.',
              },
              {
                id: 'rc-2',
                source: 'crates/zenko-memory/src/db.rs',
                location: 'L48-L62',
                score: 0.86,
                tokens: 94,
                used: true,
                text: 'PRAGMA journal_mode = WAL; PRAGMA cache_size = -8000; PRAGMA busy_timeout = 5000;',
              },
            ]}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_follow_ups: () => {
      const fuVar = chatSlot.chatcn_follow_ups_variant || 'list'
      const fuChrome = resolveComponentChrome(chatSlot, 'chatcn_follow_ups')
      return (
        <ChatCnPreviewStage ui={ui}>
          {fuVar === 'ai_elements_suggestions' ? (
            <AiElementsSuggestions
              className={fuChrome}
              items={[
                'Run cargo test across zenko-core and zenko-runtime',
                'Profile VmRSS before and after WAL checkpointing',
                'Inspect Knowledge Graph links for memory_manage',
              ]}
              onSelect={() => {}}
            />
          ) : (
            <FollowUps
              label="Suggested next steps"
              variant={fuVar === 'chips' ? 'chips' : 'list'}
              className={fuChrome}
              items={[
                'Run cargo test across zenko-core and zenko-runtime',
                'Profile VmRSS before and after WAL checkpointing',
                'Inspect Knowledge Graph links for memory_manage',
              ]}
              onSelect={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_confirmation_card: () => {
      const cfVar = chatSlot.chatcn_confirmation_variant || 'chatcn'
      const cfChrome = resolveComponentChrome(chatSlot, 'chatcn_confirmation_card')
      return (
        <ChatCnPreviewStage ui={ui}>
          {cfVar === 'ai_elements_confirmation' ? (
            <AiElementsConfirmation
              title="Tag and push release v0.1.148?"
              description="Creates annotated git tag v0.1.148 on main and pushes commits + tag to origin."
              className={cfChrome}
              onApprove={() => {}}
              onReject={() => {}}
            />
          ) : (
            <ConfirmationCard
              title="Tag and push release v0.1.148"
              source="Requested by Release Orchestrator"
              description="Creates annotated git tag v0.1.148 on main and pushes commits + tag to origin."
              confirmLabel="Push release"
              armDelayMs={0}
              className={cfChrome}
              details={[
                { label: 'Branch', value: 'main', detail: 'fast-forward clean' },
                { label: 'Checks', value: 'just verify passed', detail: '0 warnings · all tests green' },
              ]}
              onConfirm={() => ({ reference: 'v0.1.148' })}
              onCancel={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_background_run: () => {
      const brVar = chatSlot.chatcn_background_run_variant || 'card'
      const brChrome = resolveComponentChrome(chatSlot, 'chatcn_background_run')
      return (
        <ChatCnPreviewStage ui={ui}>
          {brVar === 'ai_elements_queue' ? (
            <AiElementsQueue
              title="Background Runs"
              className={brChrome}
              items={[
                { id: 'r1', title: 'Index workspace Knowledge Graph & skills', description: '5 of 8 steps · zenko/main', completed: false },
                { id: 'r2', title: 'Sweep stale Cargo artifacts', description: 'Reclaimed 620 MB', completed: true },
              ]}
            />
          ) : brVar === 'row' ? (
            <div
              className={cn(
                'flex items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 px-3 py-2 text-xs',
                brChrome,
              )}
            >
              <span className="truncate font-medium text-[var(--fg)]">
                Index workspace Knowledge Graph &amp; skills
              </span>
              <span className="shrink-0 font-mono text-[11px] text-[var(--accent)]">5/8 · 18s</span>
            </div>
          ) : (
            <BackgroundRun
              title="Index workspace Knowledge Graph & skills"
              status="running"
              context="zenko · main"
              step="Linking 42 skill nodes to entity clusters"
              steps={{ done: 5, total: 8 }}
              startedAt={Date.now() - 18_000}
              className={brChrome}
              onOpen={() => {}}
              onCancel={() => {}}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_generation_stats: () => {
      const gsVar = (chatSlot.chatcn_generation_stats_variant || 'panel') as 'panel' | 'inline' | 'popover'
      return (
        <ChatCnPreviewStage ui={ui}>
          <GenerationStats
            variant={gsVar}
            model="MiniMax-M3.1-Flash"
            ttftMs={240}
            tokensPerSecond={92.4}
            inputTokens={18_420}
            cachedInputTokens={12_800}
            outputTokens={1_140}
            reasoningTokens={420}
            durationMs={12_340}
            cost={0.0084}
            finishReason="stop"
            className={resolveComponentChrome(chatSlot, 'chatcn_generation_stats')}
          />
        </ChatCnPreviewStage>
      )
    },
    ai_elements_artifact: () => {
      const artVar = chatSlot.ai_elements_artifact_variant || 'card'
      return (
        <ChatCnPreviewStage ui={ui}>
          <AiElementsArtifact
            title="Architecture Audit Report"
            description={artVar === 'compact' ? undefined : 'Generated from workspace crates · 28.4 MB VmRSS'}
            className={resolveComponentChrome(chatSlot, 'ai_elements_artifact')}
          >
            <p className="leading-relaxed text-[var(--muted)]">
              All 10 workspace crates compile cleanly with zero warnings, bounded Tokio workers,
              SQLite WAL, and embedded React 19 WebUI assets via rust-embed.
            </p>
          </AiElementsArtifact>
        </ChatCnPreviewStage>
      )
    },
    ai_elements_file_tree: () => {
      const ftVar = chatSlot.ai_elements_file_tree_variant || 'expanded'
      const ftChrome = resolveComponentChrome(chatSlot, 'ai_elements_file_tree')
      return (
        <ChatCnPreviewStage ui={ui}>
          {ftVar === 'beui_file_tree' ? (
            <BeuiFileTree
              defaultExpandedIds={['ai-elements']}
              defaultValue="ai-elements/index.ts"
              className={ftChrome}
            >
              <BeuiFileTreeFolder value="ai-elements" name="webui/src/components/ai-elements">
                <BeuiFileTreeFile value="ai-elements/shimmer-and-cot.tsx" name="shimmer-and-cot.tsx" />
                <BeuiFileTreeFile value="ai-elements/tools-and-planning.tsx" name="tools-and-planning.tsx" />
                <BeuiFileTreeFile value="ai-elements/code-and-inspectors.tsx" name="code-and-inspectors.tsx" />
                <BeuiFileTreeFile value="ai-elements/index.ts" name="index.ts" />
              </BeuiFileTreeFolder>
            </BeuiFileTree>
          ) : (
            <AiElementsFileTree
              className={ftChrome}
              defaultSelected="webui/src/components/ai-elements/index.ts"
              nodes={
                ftVar === 'compact'
                  ? [
                      { path: 'Cargo.toml', name: 'Cargo.toml', kind: 'file', badge: 'v0.1.156' },
                      { path: 'webui/src/components/ai-elements/index.ts', name: 'ai-elements/index.ts', kind: 'file', badge: '21 exports' },
                      { path: 'crates/zenko-core/src/ui.rs', name: 'zenko-core/src/ui.rs', kind: 'file', badge: 'schema' },
                    ]
                  : [
                      {
                        path: 'webui/src/components/ai-elements',
                        name: 'ai-elements',
                        kind: 'folder',
                        children: [
                          { path: 'webui/src/components/ai-elements/shimmer-and-cot.tsx', name: 'shimmer-and-cot.tsx', kind: 'file' },
                          { path: 'webui/src/components/ai-elements/tools-and-planning.tsx', name: 'tools-and-planning.tsx', kind: 'file' },
                          { path: 'webui/src/components/ai-elements/code-and-inspectors.tsx', name: 'code-and-inspectors.tsx', kind: 'file' },
                          { path: 'webui/src/components/ai-elements/index.ts', name: 'index.ts', kind: 'file', badge: 'barrel' },
                        ],
                      },
                    ]
              }
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    uistacks_review_stack: () => (
      <ChatCnPreviewStage ui={ui}>
        <UiStacksReviewStack
          variant={(chatSlot.uistacks_review_stack_variant || 'stacked') as 'stacked' | 'compact_list'}
          className={resolveComponentChrome(chatSlot, 'uistacks_review_stack')}
          items={[
            {
              id: 'rev-1',
              title: 'Pin JWT HS256 verification algorithm',
              path: 'src/middleware/auth.ts',
              summary: 'Explicitly allowlist HS256 in jwt.verify() to eliminate alg=none confusion.',
              additions: 14,
              deletions: 3,
            },
            {
              id: 'rev-2',
              title: 'Restore top assistant header & model badge',
              path: 'webui/src/components/chat/ChatStream.tsx',
              summary: 'Display Zenko + MiniMax-M3.1-Flash directly above Worked for with granular bottom telemetry.',
              additions: 64,
              deletions: 18,
            },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    ai_elements_schema: () => (
      <ChatCnPreviewStage ui={ui}>
        <AiElementsSchemaDisplay
          method="POST"
          path="/api/ui/customization"
          className={resolveComponentChrome(chatSlot, 'ai_elements_schema')}
          fields={[
            { name: 'turn_meta_model_position', type: 'enum', required: true, description: 'top | bottom | both | hidden' },
            { name: 'markdown_style', type: 'enum', description: 'default | chatcn_markdown | compact_docs | editorial_warm | terminal_mono' },
            { name: 'component_chrome', type: 'Record<string, SurfaceChrome>', description: 'Independent Border, Corner Radius & Background per component' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    ai_elements_env: () => (
      <ChatCnPreviewStage ui={ui}>
        <AiElementsEnvironmentVariables
          className={resolveComponentChrome(chatSlot, 'ai_elements_env')}
          variables={[
            { key: 'ZENKO_PORT', value: '7878' },
            { key: 'OPENROUTER_API_KEY', value: 'sk-or-v1-redacted-token', secret: true },
            { key: 'ZENKO_LOG_LEVEL', value: 'info' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    ai_elements_package: () => (
      <ChatCnPreviewStage ui={ui}>
        <AiElementsPackageInfo
          name="zenko-webui"
          currentVersion="0.1.148"
          newVersion="0.1.149"
          description="Embedded React 19 + Tailwind v4 WebUI with ChatCN, BeUI, Transitions.dev, UIStacks, and shadcn/ui AI Elements."
          className={resolveComponentChrome(chatSlot, 'ai_elements_package')}
        />
      </ChatCnPreviewStage>
    ),
    ai_elements_schema_env: () => (
      <ChatCnPreviewStage ui={ui}>
        <AiElementsSchemaDisplay
          method="POST"
          path="/api/ui/customization"
          className={resolveComponentChrome(chatSlot, 'ai_elements_schema')}
          fields={[
            { name: 'turn_meta_model_position', type: 'enum', required: true, description: 'top | bottom | both | hidden' },
          ]}
        />
      </ChatCnPreviewStage>
    ),

    // ── Notices, Memory & Telemetry ──────────────────────────────────────────
    chatcn_memory_chip: () => {
      const badgePos = chatSlot.activity_badges_position || 'under_header'
      const sampleItems: ZenkoActivityBadgeItem[] =
        badgePos === 'hidden'
          ? []
          : [
              ...(chatSlot.show_skill_badges !== false
                ? [
                    {
                      id: 's1',
                      category: 'skill' as const,
                      prefix: 'skill',
                      label: 'rust-pro',
                      action: 'used',
                      mutated: false,
                      change: 'existing' as const,
                    },
                  ]
                : []),
              ...(chatSlot.show_workflow_badges !== false
                ? [
                    {
                      id: 'w1',
                      category: 'workflow' as const,
                      prefix: 'workflow',
                      label: 'release-check',
                      action: 'ran',
                      mutated: true,
                      change: 'updated' as const,
                    },
                  ]
                : []),
              ...(chatSlot.chatcn_show_memory_chips !== false
                ? [
                    {
                      id: 'm1',
                      category: 'memory' as const,
                      prefix: 'memory',
                      label: '60/30/10 Obsidian Vermilion',
                      action: 'saved',
                      mutated: true,
                      change: 'added' as const,
                    },
                  ]
                : []),
              ...(chatSlot.show_graph_badges !== false
                ? [
                    {
                      id: 'g1',
                      category: 'graph' as const,
                      prefix: 'graph',
                      label: 'zenko-core',
                      action: 'linked',
                      mutated: true,
                      change: 'updated' as const,
                    },
                  ]
                : []),
              ...(chatSlot.show_vault_badges !== false
                ? [
                    {
                      id: 'v1',
                      category: 'vault' as const,
                      prefix: 'vault',
                      label: 'beui-research',
                      action: 'used',
                      mutated: false,
                      change: 'existing' as const,
                    },
                  ]
                : []),
            ]
      const showOrch = chatSlot.chatcn_show_orchestrator_strip !== false
      const badgesNode =
        sampleItems.length > 0 ? (
          <ZenkoActivityBadgesBar items={sampleItems} chatSlot={chatSlot} className="mt-0" />
        ) : null
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex w-full flex-col gap-2" data-badge-position={badgePos}>
            <div className="flex flex-wrap items-center gap-2">
              <ZenkoAssistantHeader
                model="MiniMax-M3.1-Flash"
                chatSlot={chatSlot}
                className="mb-0"
              />
              {showOrch ? (
                <LiveOrchestratorPill
                  status={{
                    tier: 'standard',
                    stage: 'prefix_cache',
                    detail: 'Standard tier · Prefix cache reused 92%',
                    model: 'MiniMax-M3.1-Flash',
                  }}
                  live={false}
                  chatSlot={chatSlot}
                />
              ) : null}
              {badgePos === 'in_header' && sampleItems.length > 0 ? (
                <ZenkoActivityBadgesBar
                  items={sampleItems}
                  chatSlot={chatSlot}
                  compact={true}
                  className="mt-0"
                />
              ) : null}
            </div>
            {badgePos === 'under_header' ? badgesNode : null}
            <p className="text-[12.5px] leading-relaxed text-[var(--fg)]/85">
              Verified workspace crates, updated badges placement, and synced release artifacts cleanly.
            </p>
            {badgePos === 'above_footer' ? badgesNode : null}
            <div className="flex items-center justify-between border-t border-[var(--border)]/50 pt-1.5 font-mono text-[10.5px] text-[var(--muted)]">
              <span>Copy · Regenerate · Read aloud</span>
              <span>42k tok · 3.1s</span>
            </div>
            {badgePos === 'below_footer' ? badgesNode : null}
            {badgePos === 'hidden' && !showOrch ? (
              <span className="font-mono text-[11px] text-[var(--muted)]">
                All Skills, Workflow, Memory &amp; Activity badges hidden.
              </span>
            ) : null}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_error_state: () => {
      const errVar = chatSlot.chatcn_error_state_variant || 'aui_error_state'
      const errChrome = resolveComponentChrome(chatSlot, 'chatcn_error_state', { padIfStyled: 'px-3 py-2' })
      return (
        <ChatCnPreviewStage ui={ui}>
          {errVar === 'aui_stopped_run' ? (
            <AuiStoppedRun
              words={['Optimizing', 'SQLite', 'WAL', 'checkpoint', 'threshold']}
              reason="Generation paused by user"
              onContinue={() => {}}
              onDiscard={() => {}}
              className={errChrome}
            />
          ) : errVar === 'easeui_alert' ? (
            <EaseAlert variant="destructive" className={errChrome}>
              <EaseAlertTitle>Provider stream interrupted</EaseAlertTitle>
              <EaseAlertDescription>
                Upstream connection reset after 18s. Click Retry to resume cleanly from the last checkpoint.
              </EaseAlertDescription>
            </EaseAlert>
          ) : errVar === 'beui_alert' ? (
            <BeuiMotionAlert variant="destructive" className={errChrome}>
              <BeuiMotionAlertIcon />
              <BeuiMotionAlertContent>
                <BeuiMotionAlertTitle>Provider stream interrupted</BeuiMotionAlertTitle>
                <BeuiMotionAlertDescription>
                  Upstream connection reset after 18s. Retry cleanly without losing partial context.
                </BeuiMotionAlertDescription>
              </BeuiMotionAlertContent>
            </BeuiMotionAlert>
          ) : errVar === 'compact_bar' ? (
            <div
              className={cn(
                'flex items-center justify-between gap-3 rounded-[var(--radius)] border border-[var(--destructive)]/40 bg-[color-mix(in_srgb,var(--destructive)_8%,var(--surface))] px-3 py-2 text-[12px]',
                errChrome,
              )}
            >
              <span className="truncate text-[var(--fg)]">
                Provider stream interrupted — upstream reset after 18s.
              </span>
              <button
                type="button"
                className="shrink-0 cursor-pointer rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)] hover:border-[var(--accent)]"
              >
                Retry
              </button>
            </div>
          ) : (
            <AuiErrorState
              title="Provider stream interrupted"
              detail="Upstream connection reset after 18s. Retry cleanly without losing partial context."
              retrying={false}
              onRetry={() => {}}
              className={errChrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_cost_display: () => {
      const costChrome = resolveComponentChrome(chatSlot, 'chatcn_cost_display')
      return (
        <ChatCnPreviewStage ui={ui}>
          {chatSlot.chatcn_cost_variant === 'beui_pro_credits' ? (
            <BeuiProAgentChatCredits
              totalCostUsd={0.0142}
              budgetUsd={0.5}
              model="claude-sonnet-4-6"
              className={costChrome}
              segments={[
                { id: 'input', label: 'Input tokens', tokens: 6420, costUsd: 0.0064 },
                { id: 'cache', label: 'Cache read', tokens: 12800, costUsd: 0.0012 },
                { id: 'output', label: 'Output tokens', tokens: 1120, costUsd: 0.0066 },
              ]}
            />
          ) : (
            <CostDisplay
              cost={0.0142}
              variant={costVariant}
              model="claude-sonnet-4-6"
              className={costChrome}
              breakdown={[
                { key: 'input', label: 'Input tokens', tokens: 6420, cost: 0.0064 },
                { key: 'cache', label: 'Cache read', tokens: 12800, cost: 0.0012 },
                { key: 'output', label: 'Output tokens', tokens: 1120, cost: 0.0066 },
              ]}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_system_notice: () => {
      const snVar = chatSlot.chatcn_system_notice_variant || 'chatcn'
      const snChrome = resolveComponentChrome(chatSlot, 'chatcn_system_notice')
      return (
        <ChatCnPreviewStage ui={ui}>
          {snVar === 'beui_alert' ? (
            <BeuiMotionAlert variant="info" className={snChrome}>
              <BeuiMotionAlertIcon />
              <BeuiMotionAlertContent>
                <BeuiMotionAlertTitle>Context compacted</BeuiMotionAlertTitle>
                <BeuiMotionAlertDescription>
                  Compacted 18 older messages into a summary — freed 42,600 context tokens.
                </BeuiMotionAlertDescription>
              </BeuiMotionAlertContent>
            </BeuiMotionAlert>
          ) : (
            <SystemNotice time="Just now" className={snChrome}>
              Compacted 18 older messages into a summary — freed 42,600 context tokens.
            </SystemNotice>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_rate_limit_banner: () => {
      const rlChrome = resolveComponentChrome(chatSlot, 'chatcn_rate_limit_banner')
      return (
        <ChatCnPreviewStage ui={ui}>
          {chatSlot.chatcn_rate_limit_variant === 'beui_alert' ? (
            <BeuiMotionAlert variant="warning" className={rlChrome}>
              <BeuiMotionAlertIcon />
              <BeuiMotionAlertContent>
                <BeuiMotionAlertTitle>Rate limit reached · claude-sonnet-4-6</BeuiMotionAlertTitle>
                <BeuiMotionAlertDescription>
                  Resets in 45s — switch cleanly to MiniMax-M3.1-Flash to continue uninterrupted.
                </BeuiMotionAlertDescription>
              </BeuiMotionAlertContent>
            </BeuiMotionAlert>
          ) : (
            <RateLimitBanner
              state="reached"
              variant={rateLimitVariant}
              model="claude-sonnet-4-6"
              fallbackModel="MiniMax-M3.1-Flash"
              resetsAt={Date.now() + 45_000}
              onSwitchModel={() => {}}
              className={rlChrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_safety_notice: () => {
      const safVar = chatSlot.chatcn_safety_notice_variant || 'chatcn'
      const safChrome = resolveComponentChrome(chatSlot, 'chatcn_safety_notice')
      return (
        <ChatCnPreviewStage ui={ui}>
          {safVar === 'beui_alert' ? (
            <BeuiMotionAlert variant="warning" className={safChrome}>
              <BeuiMotionAlertIcon />
              <BeuiMotionAlertContent>
                <BeuiMotionAlertTitle>Zenko Shield paused a destructive command</BeuiMotionAlertTitle>
                <BeuiMotionAlertDescription>
                  Recursive deletion outside the workspace root requires explicit manual approval.
                </BeuiMotionAlertDescription>
              </BeuiMotionAlertContent>
            </BeuiMotionAlert>
          ) : (
            <SafetyNotice
              kind="warning"
              title="Zenko Shield paused a destructive command"
              className={safChrome}
              alternatives={[
                { label: 'Preview affected files first', prompt: 'List files that would be removed' },
                { label: 'Use targeted cleanup', prompt: 'Clean only stale target artifacts' },
              ]}
            >
              Recursive deletion outside the workspace root requires explicit manual approval.
            </SafetyNotice>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_agent_notification: () => {
      const anVar = chatSlot.chatcn_agent_notification_variant || 'chatcn'
      const anChrome = resolveComponentChrome(chatSlot, 'chatcn_agent_notification')
      return (
        <ChatCnPreviewStage ui={ui}>
          {anVar === 'beui_animated_toast_stack' ? (
            <div className={cn('relative min-h-[104px] w-full', anChrome)}>
              <BeuiAnimatedToastStack
                position="bottom-right"
                toasts={[
                  {
                    id: 'n1',
                    status: 'success',
                    title: 'Background test suite passed',
                    description: 'All 243 Rust workspace tests and WebUI build checks succeeded.',
                  },
                  {
                    id: 'n2',
                    status: 'info',
                    title: 'Subagent finished audit',
                    description: 'Codebase Researcher summarized 14 files in 4.2s.',
                  },
                ]}
                onDismiss={() => {}}
              />
            </div>
          ) : (
            <AgentNotification
              kind="done"
              title="Background test suite passed"
              description="All 243 Rust workspace tests and WebUI build checks succeeded."
              run="just verify"
              action={{ label: 'View logs', onClick: () => {} }}
              className={anChrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
  }

  const EXPLICIT_RICH_CHROME_KEYS = new Set([
    'chatcn_markdown',
    'uistacks_redacted_text',
    'chatcn_streaming_text',
    'chatcn_code_block',
    'chatcn_inline_code',
    'chatcn_table',
    'chatcn_file_card',
    'chatcn_snippet',
    'chatcn_sources',
    'chatcn_citations',
    'chatcn_tool_call',
    'chatcn_approval',
    'chatcn_tool_web_fetch',
    'chatcn_tool_web_search',
    'chatcn_tool_browser',
    'chatcn_tool_memory',
    'chatcn_tool_file_edit',
    'chatcn_tool_fallback',
    'chatcn_changed_files',
    'chatcn_test_results',
    'chatcn_stack_trace',
    'chatcn_plan',
    'chatcn_todo_list',
    'chatcn_task',
    'chatcn_agent_card',
    'chatcn_questionnaire',
    'chatcn_commit_card',
    'chatcn_research_progress',
    'chatcn_retrieved_chunks',
    'chatcn_follow_ups',
    'chatcn_confirmation_card',
    'chatcn_background_run',
    'chatcn_generation_stats',
    'uistacks_review_stack',
    'ai_elements_artifact',
    'ai_elements_file_tree',
    'ai_elements_schema',
    'ai_elements_env',
    'ai_elements_package',
    'ai_elements_schema_env',
    'chatcn_memory_chip',
    'chatcn_error_state',
    'chatcn_cost_display',
    'chatcn_system_notice',
    'chatcn_rate_limit_banner',
    'chatcn_safety_notice',
    'chatcn_agent_notification',
  ])

  const fn = MAP[previewKey]
  if (!fn) return null
  if (EXPLICIT_RICH_CHROME_KEYS.has(previewKey)) return fn()
  return (
    <PreviewChromeKeyContext.Provider value={previewKey}>
      {fn()}
    </PreviewChromeKeyContext.Provider>
  )
}
