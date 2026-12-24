/**
 * Live interactive Appearance Studio previews for ChatCN Rich Content,
 * Specialized Tools, Planning & Agents, and Notices & Telemetry components.
 *
 * Every preview strictly inherits Zenko's active global 60/30/10 theme, icon family,
 * and Chat Page chrome settings (borders, corners, backgrounds).
 */
import { createContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { Brain, FileText, FolderSearch, Globe, Pencil, Plug, Terminal, Wrench } from 'lucide-react'
import type { ApprovalRecord, ClarificationRecord, QueuedPrompt, SessionTask, SubagentRecord, UiCustomization } from '@/lib/types'
import { ComposerActionDrawer, type ComposerDrawerData } from '@/components/chat/composer-drawer'
import { ChatBackgroundSkin } from '@/components/chat/ChatBackgroundSkin'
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
import { Markdown } from '@/components/ui/chatcn/markdown'
import { PromptCard } from '@/components/ui/chatcn/prompt-card'
import { ZCraftDocumentCard } from '@/components/chat/ZCraftArtifactCard'
import { MediaGenerationSurface } from '@/components/chat/MediaGenerationSurface'
import { ZenkoVideoPlayer } from '@/components/ui/ZenkoVideoPlayer'
import type { ImageGenerationStatus } from '@/components/beui-kit/components/agents/image-generation'
import { resolveMediaGenOptions } from '@/lib/media-generation'
import type { ZCraftCardVariant, ZCraftIconStyle } from '@/components/chat/ZCraftFileIcon'
import {
  ClarificationTraceView,
  PlanApprovedTraceView,
  resolveClarificationTraceStyle,
  resolveTurnArtifactPlacement,
  type TurnArtifactPlacement,
} from '@/components/chat/TurnArtifactRenderers'
import { BrainstormSpecCard } from '@/components/chat/ZenkoActivityBadges'
import { StreamingText } from '@/components/ui/chatcn/streaming-text'
import { CodeBlock } from '@/components/ui/chatcn/code-block'
import { InlineCode } from '@/components/ui/chatcn/inline-code'
import { Table } from '@/components/ui/chatcn/table'
import { MathFormula } from '@/components/ui/chatcn/math'
import { Mermaid } from '@/components/ui/chatcn/mermaid'
import { FileCard } from '@/components/ui/chatcn/file-card'
import { ComposerAttachmentsStrip } from '@/components/assistant-ui/elements/composer-attachments'
import { ReactBitsCallChip } from '@/components/reactbits/ReactBitsMicroKit'
import { ToolHeaderStatusIndicator } from '@/components/chat/ToolHeaderStatus'
import { JsonViewer } from '@/components/ui/chatcn/json-viewer'
import { AskUserCard } from '@/components/chat/AskUserCard'
import { isMinimalAskUserVariant } from '@/components/chat/AskUserMinimalVariants'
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
import { Task } from '@/components/ui/chatcn/task'
import { Subagent } from '@/components/ui/chatcn/subagent'
import { Handoff } from '@/components/ui/chatcn/handoff'
import { AgentCard } from '@/components/ui/chatcn/agent-card'
import { Questionnaire } from '@/components/ui/chatcn/questionnaire'
import { CommitCard } from '@/components/ui/chatcn/commit-card'
import { RetrievedChunks } from '@/components/ui/chatcn/retrieved-chunks'
import { BackgroundRun } from '@/components/ui/chatcn/background-run'
import { MemoryChip } from '@/components/ui/chatcn/memory-chip'
import {
  AiElementsAgent,
  AiElementsChainOfThought,
  AiElementsCommit,
  AiElementsConfirmation,
  AiElementsFileTree,
  AiElementsPlan,
  AiElementsQueue,
  AiElementsSnippet,
  AiElementsSources,
  AiElementsStackTrace,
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
  UiStacksCitation,
  UiStacksCitationRow,
  UiStacksClarifyingQuestion,
  UiStacksPlanCard,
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
import { SmoothUiResponse, SmoothUiSources } from '@/components/smoothui/ai-extras'
import { CodeBlock as RareUiCodeBlock } from '@/components/rareui/code-block'
import { StreamingResponse as RareUiStreamingResponse } from '@/components/rareui/streaming-response'
import { WebSearch as RareUiWebSearch } from '@/components/rareui/web-search'
import KokonutAICitations from '@/components/kokonutui/ai-citations'
import KokonutAIDiffReview, { unifiedDiffToKokonutFiles } from '@/components/kokonutui/ai-diff-review'
import KokonutAIToolApproval from '@/components/kokonutui/ai-tool-approval'
import KokonutAIToolCalls from '@/components/kokonutui/ai-tool-calls'
import { KokonutPlan, KokonutTerminal } from '@/components/kokonutui/ai-extended'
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
} from '@/components/kobra'
import { InteriorStreamingText } from '@/components/interior/streaming-text'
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
        data-chat-skin={chatSlot.background_skin || 'none'}
        className={`zenko-chat-bg relative w-full ${maxWidth} overflow-hidden rounded-xl border border-[var(--border)]/50 bg-[var(--bg)] p-5`}
      >
        <ChatBackgroundSkin chatSlot={chatSlot} />
        <div className="relative z-10">{children}</div>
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

  if (styleKey === 'breeze_blur_reveal') {
    const words = full.slice(0, pos).split(' ')
    return (
      <ChatCnPreviewStage ui={ui}>
        <div
          key={instanceKey}
          data-streaming-style="breeze_blur_reveal"
          className={cn('text-[14px] leading-relaxed text-[var(--fg)]', chrome)}
        >
          {words.map((word, idx) => (
            <span
              key={`${idx}-${word}`}
              className="zenko-breeze-blur-reveal-token inline-block"
              style={{ animationDelay: `${Math.min(idx * 24, 360)}ms` }}
            >
              {word}&nbsp;
            </span>
          ))}
        </div>
      </ChatCnPreviewStage>
    )
  }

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
- Preserved index scan on \`created_at DESC\`

- [x] Verify theme tokens & inline links
- [ ] Run full workspace test suite`

  return (
    <ChatCnPreviewStage ui={ui} key={`md-${replayTick}`}>
      <Markdown
        density={density}
        markdownStyle={chatSlot.markdown_style || 'default'}
        headingStyle={chatSlot.heading_style || 'accent'}
        emphasisStyle={chatSlot.emphasis_style || 'accent'}
        proseDensity={chatSlot.prose_density || 'comfortable'}
        inlineCodeVariant={chatSlot.chatcn_inline_code_variant || 'pill'}
        inlineCodeChrome={resolveComponentChrome(chatSlot, 'chatcn_inline_code')}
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

const INLINE_CODE_PREVIEW_CLASS: Readonly<Record<string, string>> = {
  pill: 'rounded-[5px] border border-[var(--border)] bg-[var(--surface)]/85 px-1.5 py-[0.1rem] text-[var(--fg)] shadow-none',
  accent: 'rounded-[5px] border border-[color-mix(in_srgb,var(--accent)_30%,transparent)] bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] px-1.5 py-[0.1rem] text-[var(--accent)] shadow-none',
  accent_solid: 'rounded-[5px] border border-[var(--accent)] bg-[var(--accent)] px-1.5 py-[0.1rem] font-medium text-[var(--bg)] shadow-none',
  outline_chip: 'rounded-full border border-[var(--border)] bg-transparent px-2 py-[0.08rem] text-[var(--fg)] shadow-none',
  plain: 'rounded-none border-0 bg-transparent px-0.5 py-0 text-[var(--fg)] shadow-none',
}

const DEMO_DRAWER_TASKS: readonly SessionTask[] = [
  { id: 'd1', session_id: 'demo', title: 'Recon: map popover motion hooks & focus shell', active_label: 'Mapping popover motion hooks…', description: '', status: 'in_progress', depends_on: [], priority: 1, created_at: '', updated_at: '' },
  { id: 'd2', session_id: 'demo', title: 'Build ComposerFocusFrame cross-browser overlay', description: '', status: 'pending', depends_on: [], priority: 2, created_at: '', updated_at: '' },
  { id: 'd3', session_id: 'demo', title: 'Attach 4-line sliding Todo Drawer above composer', description: '', status: 'pending', depends_on: [], priority: 3, created_at: '', updated_at: '' },
  { id: 'd4', session_id: 'demo', title: 'Remove detached chat-page Todo block', description: '', status: 'pending', depends_on: [], priority: 4, created_at: '', updated_at: '' },
  { id: 'd5', session_id: 'demo', title: 'Run just verify & 103 SSR smoke assertions', description: '', status: 'pending', depends_on: [], priority: 5, created_at: '', updated_at: '' },
  { id: 'd6', session_id: 'demo', title: 'Bump version, update CHANGELOG, commit & push', description: '', status: 'pending', depends_on: [], priority: 6, created_at: '', updated_at: '' },
]

function DockedTodoDrawerPreview({ chatSlot }: { chatSlot: UiCustomization['components']['chat_page'] }) {
  const [completedCount, setCompletedCount] = useState(0)
  const demoTasks = DEMO_DRAWER_TASKS.map((t, idx) => ({
    ...t,
    status: (
      idx < completedCount
        ? 'done'
        : idx === completedCount
          ? 'in_progress'
          : 'pending'
    ) as SessionTask['status'],
  }))

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          Docked sticky drawer · rows:{' '}
          <strong style={{ color: 'var(--accent)' }}>{chatSlot.todo_drawer_max_rows ?? 4}</strong> ·
          auto-hide done:{' '}
          <strong style={{ color: 'var(--accent)' }}>
            {chatSlot.todo_drawer_auto_hide_done !== false ? 'on' : 'off'}
          </strong>
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setCompletedCount((c) => Math.min(DEMO_DRAWER_TASKS.length, c + 1))}
            disabled={completedCount >= DEMO_DRAWER_TASKS.length}
            className="z-btn-primary z-btn-motion cursor-pointer rounded-md border px-2 py-0.5 text-[10px] font-medium transition-colors disabled:cursor-not-allowed"
          >
            Complete Next
          </button>
          <button
            type="button"
            onClick={() => setCompletedCount(0)}
            className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            Reset
          </button>
        </div>
      </div>

      <div className="flex flex-col">
        <ComposerActionDrawer data={{ sessionTasks: demoTasks }} chatSlot={chatSlot} />
        {completedCount >= DEMO_DRAWER_TASKS.length ? (
          <div className="mb-1.5 px-1 font-mono text-[10px] text-[var(--muted)]">
            All tasks completed — drawer auto-removed from Prompt Input Shell
          </div>
        ) : null}
        <div className="rounded-[16px] border border-[var(--border)] bg-[var(--card)] px-4 py-2.5 text-[12.5px] text-[var(--muted)]">
          Ask Zenko anything…
        </div>
      </div>
    </div>
  )
}

const DEMO_DRAWER_APPROVAL: ApprovalRecord = {
  id: 'demo-app-1',
  session_id: 'demo',
  call_id: 'call-1',
  tool_name: 'shell_exec',
  args_preview: '{"command":"cargo test --workspace --locked","cwd":"/workspace/zenko"}',
  risk: 'moderate',
  status: 'pending',
  created_at: new Date().toISOString(),
}

const DEMO_DRAWER_CLARIFICATION: ClarificationRecord = {
  id: 'demo-cl-1',
  session_id: 'demo',
  kind: 'option_list',
  title: 'Deployment Target',
  question: 'Which environment should Zenko verify before tagging?',
  context: 'All local tests pass. Select the verification scope.',
  selection_mode: 'single',
  allow_custom: true,
  recommended_option_id: 'staging',
  status: 'pending',
  created_at: new Date().toISOString(),
  options: [
    { id: 'staging', label: 'Staging cluster', description: 'Run smoke tests against staging API', recommended: true },
    { id: 'local', label: 'Local binary only', description: 'Skip remote verification and tag locally', recommended: false },
  ],
}

const DEMO_DRAWER_QUEUED: readonly QueuedPrompt[] = [
  { id: 'q1', session_id: 'demo', text: 'Update CHANGELOG.md after tests pass', status: 'queued', created_at: '' },
  { id: 'q2', session_id: 'demo', text: 'Verify light theme contrast on mobile width', status: 'queued', created_at: '' },
]

const DEMO_DRAWER_WORKERS: readonly SubagentRecord[] = [
  {
    id: 'sa-1',
    parent_session_id: 'demo',
    role: 'Codebase Researcher',
    depth: 1,
    goal: 'Audit studio schema bindings across crates/zenko-core',
    status: 'running',
    workspace_mode: 'inherit',
    workspace_dir: '/workspace/zenko',
    changed_files: [],
    tokens_used: 4820,
    cost_usd: 0,
    started_at: new Date(Date.now() - 18_000).toISOString(),
  },
  {
    id: 'sa-2',
    parent_session_id: 'demo',
    role: 'UI Verifier',
    depth: 1,
    goal: 'Check WebUI bundle size and zero TS warnings',
    status: 'running',
    workspace_mode: 'inherit',
    workspace_dir: '/workspace/zenko',
    changed_files: [],
    tokens_used: 2150,
    cost_usd: 0,
    started_at: new Date(Date.now() - 9_000).toISOString(),
  },
]

function DockedComposerPreviewFrame({
  data,
  chatSlot,
  menuOpenAnimation,
}: {
  data: ComposerDrawerData
  chatSlot: UiCustomization['components']['chat_page']
  menuOpenAnimation?: string
}) {
  return (
    <div className="flex flex-col">
      <ComposerActionDrawer
        data={data}
        chatSlot={chatSlot}
        menuOpenAnimation={menuOpenAnimation}
      />
      <div className="rounded-[16px] border border-[var(--border)] bg-[var(--card)] px-4 py-2.5 text-[12.5px] text-[var(--muted)]">
        Ask Zenko anything…
      </div>
    </div>
  )
}

function ComposerActionDrawerInteractivePreview({
  chatSlot,
  menuOpenAnimation,
}: {
  chatSlot: UiCustomization['components']['chat_page']
  menuOpenAnimation?: string
}) {
  const [drawerOpen, setDrawerOpen] = useState(true)
  const [hasApproval, setHasApproval] = useState(true)
  const [hasTodos, setHasTodos] = useState(true)
  const [hasQueue, setHasQueue] = useState(true)
  const [hasPlan, setHasPlan] = useState(false)
  const activeAnim = chatSlot.composer_drawer_animation || menuOpenAnimation || 'transitions_dropdown'
  const prevAnimRef = useRef(activeAnim)

  useEffect(() => {
    if (prevAnimRef.current === activeAnim) return
    prevAnimRef.current = activeAnim
    setDrawerOpen(false)
    const timer = window.setTimeout(() => setDrawerOpen(true), 290)
    return () => window.clearTimeout(timer)
  }, [activeAnim])

  const demoData: ComposerDrawerData = drawerOpen
    ? {
        pendingApprovals: hasApproval ? [DEMO_DRAWER_APPROVAL] : [],
        onResolveApproval: () => setHasApproval(false),
        sessionTasks: hasTodos ? DEMO_DRAWER_TASKS : [],
        queuedPrompts: hasQueue ? DEMO_DRAWER_QUEUED : [],
        branchEditBanner: hasQueue,
        onCancelQueued: () => setHasQueue(false),
        onPromoteQueued: () => setHasQueue(false),
        onCancelBranchEdit: () => setHasQueue(false),
        permissionMode: hasPlan ? 'plan' : 'autonomous',
        onApprovePlan: () => setHasPlan(false),
      }
    : {}

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-1.5 font-mono text-[10px] text-[var(--muted)]">
        <span>Test open/close transition &amp; multi-slot preemption:</span>
        <div className="flex flex-wrap items-center gap-1">
          <button
            type="button"
            onClick={() => setDrawerOpen((v) => !v)}
            className="z-btn-primary z-btn-motion cursor-pointer rounded-md border px-2 py-0.5 text-[10px] font-medium transition-colors"
          >
            {drawerOpen ? 'Close Drawer' : 'Open Drawer'}
          </button>
          {[
            { label: 'Approval', active: hasApproval, toggle: () => { setDrawerOpen(true); setHasApproval((v) => !v) } },
            { label: 'Tasks', active: hasTodos, toggle: () => { setDrawerOpen(true); setHasTodos((v) => !v) } },
            { label: 'Queue', active: hasQueue, toggle: () => { setDrawerOpen(true); setHasQueue((v) => !v) } },
            { label: 'Plan Gate', active: hasPlan, toggle: () => { setDrawerOpen(true); setHasPlan((v) => !v) } },
          ].map((btn) => (
            <button
              key={btn.label}
              type="button"
              onClick={btn.toggle}
              className={cn(
                'cursor-pointer rounded-md border px-2 py-0.5 text-[10px] transition-colors',
                btn.active && drawerOpen
                  ? 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {btn.active && drawerOpen ? '✓ ' : '+ '}
              {btn.label}
            </button>
          ))}
        </div>
      </div>
      <DockedComposerPreviewFrame
        data={demoData}
        chatSlot={chatSlot}
        menuOpenAnimation={menuOpenAnimation}
      />
    </div>
  )
}

function DockedClarificationInteractivePreview({
  chatSlot,
}: {
  chatSlot: UiCustomization['components']['chat_page']
}) {
  const [kind, setKind] = useState<'option_list' | 'question_flow' | 'data_input' | 'recommendation' | 'feedback'>('option_list')

  const sampleRecord: ClarificationRecord =
    kind === 'question_flow'
      ? {
          ...DEMO_DRAWER_CLARIFICATION,
          id: 'demo-cl-flow',
          kind: 'question_flow',
          steps: [
            {
              id: 's1',
              question: 'Target verification scope?',
              selection_mode: 'single',
              options: [
                { id: 'unit', label: 'Unit tests only', description: 'Fast local feedback', recommended: true },
                { id: 'full', label: 'Full workspace + WebUI', description: 'Complete release check', recommended: false },
              ],
            },
            {
              id: 's2',
              question: 'Publish git tag after verification?',
              selection_mode: 'single',
              options: [
                { id: 'yes', label: 'Tag & push', description: 'Create release tag on origin', recommended: true },
                { id: 'no', label: 'Keep local', description: 'Review diff before pushing', recommended: false },
              ],
            },
          ],
        }
      : kind === 'data_input'
        ? {
            ...DEMO_DRAWER_CLARIFICATION,
            id: 'demo-cl-input',
            kind: 'data_input',
            question: 'Provide release target details',
            fields: [
              { id: 'tag', label: 'Release tag', placeholder: 'v0.1.207', required: true },
              { id: 'notes', label: 'Notes (optional)', placeholder: 'Short release summary', required: false },
            ],
          }
        : kind === 'recommendation'
          ? {
              ...DEMO_DRAWER_CLARIFICATION,
              id: 'demo-cl-rec',
              kind: 'recommendation',
              recommendation: {
                title: 'Use sequential Forge -j 1 verification',
                summary: 'Keeps CPU/RAM calm while verifying all crates and embedded WebUI.',
                accept_label: 'Accept',
                alternatives_label: 'Other',
              },
            }
          : kind === 'feedback'
            ? {
                ...DEMO_DRAWER_CLARIFICATION,
                id: 'demo-cl-fb',
                kind: 'feedback',
                question: 'How does this layout feel?',
                options: [
                  { id: 'great', label: 'Looks great', description: '', recommended: false },
                  { id: 'tweak', label: 'Needs tweaks', description: '', recommended: false },
                  { id: 'compact', label: 'More compact', description: '', recommended: false },
                ],
              }
            : DEMO_DRAWER_CLARIFICATION

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-1 font-mono text-[10px]">
        {(
          [
            ['option_list', 'Choice'],
            ['question_flow', 'Multi-Step'],
            ['data_input', 'Input'],
            ['recommendation', 'Recommend'],
            ['feedback', 'Feedback'],
          ] as const
        ).map(([k, label]) => (
          <button
            key={k}
            type="button"
            onClick={() => setKind(k)}
            className={cn(
              'cursor-pointer rounded-full border px-2 py-0.5 transition-colors',
              kind === k
                ? 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {label}
          </button>
        ))}
      </div>
      <DockedComposerPreviewFrame
        chatSlot={chatSlot}
        data={{
          pendingClarifications: [sampleRecord],
          onResolveClarification: () => {},
        }}
      />
    </div>
  )
}

function DockedRecoveryInteractivePreview({
  chatSlot,
}: {
  chatSlot: UiCustomization['components']['chat_page']
}) {
  const [mode, setMode] = useState<'rate_limit' | 'stopped' | 'error'>('rate_limit')

  const data: ComposerDrawerData =
    mode === 'stopped'
      ? {
          stoppedRun: {
            words: ['Refactoring', 'drawer', 'panels'],
            reason: 'Paused by user',
          },
          onContinueStopped: () => {},
          onDiscardStopped: () => {},
        }
      : mode === 'error'
        ? {
            liveTurnError: {
              title: 'Agent turn interrupted',
              detail: 'Upstream connection reset after 18s while streaming response.',
              retrying: false,
            },
            onRetryTurn: () => {},
            onDismissTurnError: () => {},
          }
        : {
            liveTurnError: {
              title: 'Agent turn interrupted',
              detail: 'Provider rate limit (429 Too Many Requests). Resets in 24s.',
              retrying: false,
            },
            activeModel: 'claude-sonnet-4-6',
            onRetryTurn: () => {},
            onDismissTurnError: () => {},
          }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-1 font-mono text-[10px]">
        {(
          [
            ['rate_limit', '429 Rate Limit'],
            ['stopped', 'Paused Run'],
            ['error', 'Provider Error'],
          ] as const
        ).map(([k, label]) => (
          <button
            key={k}
            type="button"
            onClick={() => setMode(k)}
            className={cn(
              'cursor-pointer rounded-full border px-2 py-0.5 transition-colors',
              mode === k
                ? 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {label}
          </button>
        ))}
      </div>
      <DockedComposerPreviewFrame chatSlot={chatSlot} data={data} />
    </div>
  )
}

function StudioMediaSampleArtwork({
  label,
  sub,
}: {
  label: string
  sub: string
}) {
  return (
    <div className="relative flex size-full flex-col justify-between overflow-hidden bg-transparent p-4 text-[var(--fg)]">
      <div
        className="pointer-events-none absolute inset-0 opacity-65"
        style={{
          background:
            'radial-gradient(circle at 78% 22%, color-mix(in srgb, var(--accent) 28%, transparent) 0%, transparent 56%)',
        }}
      />
      <div className="relative z-10 flex items-center gap-1.5">
        <span className="size-1.5 rounded-full bg-[var(--accent)]" />
        <span className="font-mono text-[9.5px] tracking-widest uppercase text-[var(--muted)]">
          Zenko ZStudio
        </span>
      </div>
      <div className="relative z-10 pb-6">
        <div className="text-[14px] font-semibold leading-tight text-[var(--fg)]">{label}</div>
        <div className="mt-0.5 text-[11px] text-[var(--muted)]">{sub}</div>
      </div>
    </div>
  )
}

function ImageGenerationStudioPreview({
  ui,
  chatSlot,
}: {
  ui: UiCustomization
  chatSlot: UiCustomization['components']['chat_page']
}) {
  const [stage, setStage] = useState<ImageGenerationStatus>('generating')
  const [kind, setKind] = useState<'image' | 'svg'>('image')
  const opts = resolveMediaGenOptions(chatSlot, kind)

  const stages: readonly { id: ImageGenerationStatus; label: string }[] = [
    { id: 'generating', label: 'Generating' },
    { id: 'refining', label: 'Refining' },
    { id: 'complete', label: 'Complete' },
    { id: 'error', label: 'Error' },
  ]

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-0.5">
            {(['image', 'svg'] as const).map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => setKind(m)}
                className={cn(
                  'rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                  kind === m
                    ? 'bg-[var(--accent)] text-[var(--accent-fg,white)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {m === 'image' ? 'Image (PNG/WebP)' : 'Vector (SVG)'}
              </button>
            ))}
          </div>

          <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-0.5">
            {stages.map((s) => (
              <button
                key={s.id}
                type="button"
                onClick={() => setStage(s.id)}
                className={cn(
                  'rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                  stage === s.id
                    ? 'bg-[var(--bg)] text-[var(--fg)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>

        {!opts.enabled ? (
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-3 text-[12px] text-[var(--muted)]">
            Image &amp; SVG generation animations are disabled — completed outputs appear as compact
            file cards.
          </div>
        ) : (
          <MediaGenerationSurface
            mediaKind={kind}
            status={stage}
            imageVariant={opts.imageVariant}
            size={opts.size}
            badgeVisibility={opts.badgeVisibility}
            interactive={opts.interactive}
            showPrompt={opts.showPrompt}
            prompt={
              kind === 'svg'
                ? 'sleepy-orange-tabby.svg — cozy vector illustration'
                : 'Obsidian Vermilion architecture poster'
            }
            resolution={kind === 'svg' ? 'SVG · Vector' : '1200 × 630'}
            aspectRatio="16 / 10"
            chromeClass={opts.chromeClass}
            onOpenPreview={() => {}}
            onOpenDesktop={() => {}}
            downloadUrl="#demo-download"
            downloadFilename={kind === 'svg' ? 'sleepy-orange-tabby.svg' : 'poster.png'}
            onRetry={() => setStage('generating')}
          >
            <StudioMediaSampleArtwork
              label={kind === 'svg' ? 'Cozy Vector SVG' : 'Obsidian Architecture'}
              sub={
                kind === 'svg'
                  ? 'Hover frame for badge & top-right actions'
                  : 'Pure-Rust Vello CPU · Hover for badge & actions'
              }
            />
          </MediaGenerationSurface>
        )}
      </div>
    </ChatCnPreviewStage>
  )
}

function VideoGenerationStudioPreview({
  ui,
  chatSlot,
}: {
  ui: UiCustomization
  chatSlot: UiCustomization['components']['chat_page']
}) {
  const opts = resolveMediaGenOptions(chatSlot, 'video')
  const [stage, setStage] = useState<ImageGenerationStatus>('complete')
  const prevVariantRef = useRef(opts.videoVariant)
  const prevPlayerRef = useRef(opts.videoPlayerStyle)

  // Auto-switch stage cleanly when the user picks an animation variant vs a player bar style
  useEffect(() => {
    if (prevVariantRef.current !== opts.videoVariant) {
      prevVariantRef.current = opts.videoVariant
      setStage('generating')
    }
  }, [opts.videoVariant])

  useEffect(() => {
    if (prevPlayerRef.current !== opts.videoPlayerStyle) {
      prevPlayerRef.current = opts.videoPlayerStyle
      setStage('complete')
    }
  }, [opts.videoPlayerStyle])

  const stages: readonly { id: ImageGenerationStatus; label: string }[] = [
    { id: 'generating', label: 'Generating' },
    { id: 'refining', label: 'Refining' },
    { id: 'complete', label: 'Complete (Player)' },
    { id: 'error', label: 'Error' },
  ]

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            Hover video for top-left resolution &amp; top-right actions
          </span>
          <div className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-0.5">
            {stages.map((s) => (
              <button
                key={s.id}
                type="button"
                onClick={() => setStage(s.id)}
                className={cn(
                  'rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                  stage === s.id
                    ? 'bg-[var(--bg)] text-[var(--fg)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>

        {!opts.enabled ? (
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-3 text-[12px] text-[var(--muted)]">
            Video &amp; motion generation animations are disabled — completed videos appear as
            compact output cards.
          </div>
        ) : (
          <MediaGenerationSurface
            mediaKind="video"
            status={stage}
            videoVariant={opts.videoVariant}
            videoPlayerStyle={opts.videoPlayerStyle}
            size={opts.size}
            badgeVisibility={opts.badgeVisibility}
            interactive={opts.interactive}
            showPrompt={opts.showPrompt}
            prompt="sleepingcat.mp4 — cozy purr_lullaby motion reel"
            resolution="512 × 512 · 24 FPS"
            aspectRatio="16 / 9"
            fps={24}
            chromeClass={opts.chromeClass}
            onOpenPreview={() => {}}
            onOpenDesktop={() => {}}
            downloadUrl="#demo-video"
            downloadFilename="sleepingcat.mp4"
            onRetry={() => setStage('generating')}
          >
            <ZenkoVideoPlayer
              playerStyle={opts.videoPlayerStyle}
              defaultMuted={false}
              demoDurationSec={8}
              demoSlot={
                <StudioMediaSampleArtwork
                  label="Launch Motion Reel"
                  sub="60/30/10 Zenko Video Player · Audio On"
                />
              }
            />
          </MediaGenerationSurface>
        )}
      </div>
    </ChatCnPreviewStage>
  )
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
  const codeBlockChrome = resolveComponentChrome(chatSlot, 'code_block')
  const sourcesChrome = resolveComponentChrome(chatSlot, 'sources')
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_call')
  const fileDiffChrome = resolveComponentChrome(chatSlot, 'file_diff')
  const approvalChrome = resolveComponentChrome(chatSlot, 'approval')

  const MAP: Record<string, () => ReactNode> = {
    // ── Markdown & Rich Content ──────────────────────────────────────────────
    chatcn_markdown: () => <MarkdownPreview ui={ui} replayTick={replayTick} />,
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
        INLINE_CODE_PREVIEW_CLASS[codeVar] ?? INLINE_CODE_PREVIEW_CLASS.pill,
        icChrome,
      )
      return (
        <ChatCnPreviewStage ui={ui}>
          <p className="chatcn-text-15 text-chatcn-fg leading-relaxed">
            Call <InlineCode data-inline-code-variant={codeVar} className={icClass}>just verify</InlineCode> after updating{' '}
            <InlineCode data-inline-code-variant={codeVar} className={icClass}>bgrep</InlineCode> in{' '}
            <InlineCode data-inline-code-variant={codeVar} className={icClass}>webui/dist</InlineCode> to rebuild and verify all workspace tests.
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
    chatcn_prompt_card: () => {
      const enabled = chatSlot.chatcn_enable_prompt_cards !== false
      const variant = chatSlot.chatcn_prompt_card_variant || 'chatgpt_canvas'
      const chrome = resolveComponentChrome(chatSlot, 'chatcn_prompt_card')
      const samplePrompt = [
        '## PROJECT: BASE ECOSYSTEM INTELLIGENCE AGENT',
        '',
        '### ROLE',
        '',
        'Act as a senior AI automation engineer, Zenko specialist, Rust/Python developer, and automation architect.',
        '',
        'Your task is to build a complete, continuously running Base Ecosystem Intelligence and News Alert System.',
        '',
        'The system must collect verified updates from official Base channels, ecosystem releases, and RSS feeds, deduplicate claims, and deliver concise alerts.',
      ].join('\n')
      return (
        <ChatCnPreviewStage ui={ui}>
          {enabled ? (
            <PromptCard
              title="Base Ecosystem Intelligence Automation Master Prompt"
              content={samplePrompt}
              variant={variant}
              className={cn('my-0', chrome)}
            />
          ) : (
            <blockquote className="border-l-2 border-[var(--border-strong)] pl-4 text-[13.5px] leading-relaxed text-[var(--muted)]">
              Prompt Canvas Cards are disabled — prompts render as standard Markdown blockquotes or code blocks.
            </blockquote>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_zcraft_card: () => {
      const variant = (chatSlot.chatcn_zcraft_card_variant as ZCraftCardVariant) || 'chatgpt_minimal'
      const iconStyle = (chatSlot.chatcn_zcraft_icon_style as ZCraftIconStyle) || 'colored'
      const chrome = resolveComponentChrome(chatSlot, 'chatcn_zcraft_card')
      const samples = [
        { path: 'hub:zcraft/AGI-and-RSI-Team-Briefing.pptx', filename: 'AGI-and-RSI-Team-Briefing.pptx', ext: 'pptx' },
        { path: 'hub:zcraft/Q4-Executive-Brief.pdf', filename: 'Q4-Executive-Brief.pdf', ext: 'pdf' },
        { path: 'hub:zcraft/Architecture-RFC.docx', filename: 'Architecture-RFC.docx', ext: 'docx' },
        { path: 'hub:zcraft/Revenue-Model-2026.xlsx', filename: 'Revenue-Model-2026.xlsx', ext: 'xlsx' },
      ]
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-col gap-2">
            {samples.map((sample) => (
              <ZCraftDocumentCard
                key={sample.filename}
                target={sample}
                variant={variant}
                iconStyle={iconStyle}
                chromeClass={chrome}
                interactiveDemo={true}
              />
            ))}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_image_generation: () => (
      <ImageGenerationStudioPreview ui={ui} chatSlot={chatSlot} />
    ),
    chatcn_video_generation: () => (
      <VideoGenerationStudioPreview ui={ui} chatSlot={chatSlot} />
    ),
    chatcn_media_generation: () => (
      <ImageGenerationStudioPreview ui={ui} chatSlot={chatSlot} />
    ),
    chatcn_math: () => {
      const mVar = chatSlot.chatcn_math_variant || 'clean_block'
      return (
        <ChatCnPreviewStage ui={ui}>
          <div
            data-math-variant={mVar}
            className={cn(
              'flex flex-col gap-3',
              mVar !== 'aui_math_block' && MATH_VARIANT_CLASS[mVar],
              mVar !== 'aui_math_block' &&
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
              variant={mVar}
              className={mVar === 'aui_math_block' ? resolveComponentChrome(chatSlot, 'chatcn_math') : undefined}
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
          ) : rawFileVar === 'chatcn_attachment' ? (
            <ComposerAttachmentsStrip
              variant="chatcn_attachment"
              showSize={true}
              itemChromeClass={fcChrome}
              onRemove={() => {}}
              items={[
                {
                  id: 'fc-att-1',
                  name: 'architecture-audit.md',
                  mime_type: 'text/markdown',
                  size_bytes: 18420,
                  kind: 'document',
                  source: 'picker',
                },
                {
                  id: 'fc-att-2',
                  name: 'schema-snapshot.json',
                  mime_type: 'application/json',
                  size_bytes: 4210,
                  kind: 'code',
                  source: 'workspace',
                },
              ]}
            />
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

    // ── Specialized Tools (Pure Tool Header Preview) ─────────────────────────
    chatcn_tool_call: () => (
      <ChatCnPreviewStage ui={ui}>
        {rawToolVariant === 'reactbits_call_chip' ? (
          <div className="flex flex-col gap-1.5">
            <ReactBitsCallChip
              mode="row"
              status="done"
              label="Searched"
              target="src/lib/runs.ts"
              durationMs={412}
              icon={<FolderSearch className="size-3.5" />}
              trailing={
                <ToolHeaderStatusIndicator
                  status="done"
                  durationMs={412}
                  chatSlot={chatSlot}
                  rawToolVariant={rawToolVariant}
                />
              }
              className={toolChrome}
            />
            <ReactBitsCallChip
              mode="row"
              status="running"
              label="Running"
              target="cargo test --workspace"
              durationMs={1240}
              icon={<Terminal className="size-3.5" />}
              trailing={
                <ToolHeaderStatusIndicator
                  status="running"
                  durationMs={1240}
                  chatSlot={chatSlot}
                  rawToolVariant={rawToolVariant}
                />
              }
              className={toolChrome}
            />
            <ReactBitsCallChip
              mode="row"
              status="error"
              label="Edited"
              target="src/auth/verify.ts"
              durationMs={96}
              onRetry={() => {}}
              icon={<Pencil className="size-3.5" />}
              trailing={
                <ToolHeaderStatusIndicator
                  status="error"
                  durationMs={96}
                  chatSlot={chatSlot}
                  rawToolVariant={rawToolVariant}
                />
              }
              className={toolChrome}
            />
          </div>
        ) : rawToolVariant === 'inline_run_status' ||
        rawToolVariant === 'inline_aui_merged' ||
        rawToolVariant === 'inline_aui_run_status' ||
        rawToolVariant === 'beui_aui_merged' ||
        rawToolVariant === 'beui_aui_run_status' ? (() => {
          const isBeui =
            rawToolVariant === 'beui_aui_merged' || rawToolVariant === 'beui_aui_run_status'
          const isPureInline = rawToolVariant === 'inline_run_status'
          const demoRows = [
            { id: 'm1', verb: 'Searched', target: 'src/lib/runs.ts', isFile: true, durMs: 412, state: 'done' as const, icon: FolderSearch },
            { id: 'm2', verb: 'Edited', target: 'src/lib/runs.ts', isFile: true, durMs: 180, state: 'done' as const, icon: Pencil },
            { id: 'm3', verb: 'Running', target: 'cargo test --workspace', isFile: false, durMs: 1200, state: 'running' as const, icon: Terminal },
          ]
          return (
            <div className="flex flex-col gap-1.5">
              {demoRows.map((row) => {
                const RowIcon = row.icon
                const isRun = row.state === 'running'
                return (
                  <div
                    key={row.id}
                    data-slot="agent-tool-row"
                    data-variant={rawToolVariant}
                    className={cn(
                      'min-w-0 overflow-hidden',
                      isBeui &&
                        'rounded-[var(--radius-sm)] border border-[var(--border)]/65 bg-[var(--surface)]/55',
                      toolChrome,
                    )}
                  >
                    <div
                      className={cn(
                        'flex w-full min-w-0 items-center gap-2 text-[13px] leading-5 text-[var(--muted)]',
                        isBeui ? 'px-2.5 py-1.5' : 'py-0.5',
                      )}
                    >
                      {isBeui ? (
                        <span
                          aria-hidden="true"
                          className={cn(
                            'flex size-5 shrink-0 items-center justify-center rounded-md border bg-[var(--card)]',
                            isRun
                              ? 'border-[var(--accent)]/50 text-[var(--accent)]'
                              : 'border-[var(--border)] text-[var(--muted)]',
                          )}
                        >
                          <RowIcon className="size-3" />
                        </span>
                      ) : (
                        <RowIcon
                          aria-hidden="true"
                          className={cn(
                            'size-3.5 shrink-0',
                            isRun ? 'text-[var(--accent)]' : 'text-[var(--muted)]/85',
                          )}
                        />
                      )}
                      <span className="shrink-0 font-medium text-[var(--fg)]/88">
                        {isRun ? `${row.verb}…` : row.verb}
                      </span>
                      <span
                        className={cn(
                          'inline-flex min-w-0 items-center gap-1.5 rounded-md border px-1.5 py-0.5 font-mono text-[11.5px]',
                          isBeui
                            ? 'border-[var(--border)]/75 bg-[var(--card)]/85 text-[var(--fg)]/88'
                            : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]/90',
                        )}
                      >
                        <span className="truncate">{row.target}</span>
                      </span>
                      <span className="ml-auto inline-flex shrink-0 items-center gap-1.5">
                        <ToolHeaderStatusIndicator
                          status={row.state}
                          durationMs={row.durMs}
                          chatSlot={chatSlot}
                          rawToolVariant={rawToolVariant}
                        />
                        {!isPureInline ? (
                          <span className="font-mono text-[11px] text-[var(--muted)]/60">›</span>
                        ) : null}
                      </span>
                    </div>
                  </div>
                )
              })}
            </div>
          )
        })() : rawToolVariant === 'aui_tool_call' ? (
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
    chatcn_tool_status: () => {
      const statusStyle = chatSlot.chatcn_tool_status_style || 'duration_check'
      const sampleRows = [
        {
          id: 'st-done',
          verb: 'Searched',
          target: 'src/lib/runs.ts',
          status: 'done' as const,
          durMs: 412,
          icon: FolderSearch,
        },
        {
          id: 'st-run',
          verb: 'Running',
          target: 'cargo test --workspace',
          status: 'running' as const,
          durMs: 1240,
          icon: Terminal,
        },
        {
          id: 'st-err',
          verb: 'Edited',
          target: 'src/auth/verify.ts',
          status: 'error' as const,
          durMs: 96,
          icon: Pencil,
        },
      ]
      return (
        <ChatCnPreviewStage ui={ui}>
          <div
            data-slot="tool-status-preview"
            data-status-style={statusStyle}
            className="flex flex-col gap-2"
          >
            {sampleRows.map((row) => {
              const RowIcon = row.icon
              return (
                <div
                  key={row.id}
                  className="flex w-full min-w-0 items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)]/60 bg-[var(--surface)]/40 px-2.5 py-1.5 text-[12.5px] text-[var(--muted)]"
                >
                  <RowIcon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--muted)]/85" />
                  <span className="shrink-0 font-medium text-[var(--fg)]/88">{row.verb}</span>
                  <span className="min-w-0 truncate rounded-md border border-[var(--border)] bg-[var(--card)]/70 px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg)]/85">
                    {row.target}
                  </span>
                  <span className="ml-auto inline-flex shrink-0 items-center gap-1.5">
                    <ToolHeaderStatusIndicator
                      status={row.status}
                      durationMs={row.durMs}
                      chatSlot={chatSlot}
                    />
                  </span>
                </div>
              )
            })}
            {statusStyle === 'hidden' ? (
              <div className="text-center font-mono text-[11px] text-[var(--muted)]/75">
                Trailing tool status & latency hidden
              </div>
            ) : null}
          </div>
        </ChatCnPreviewStage>
      )
    },
    composer_action_drawer: () => (
      <ChatCnPreviewStage ui={ui}>
        <ComposerActionDrawerInteractivePreview
          chatSlot={chatSlot}
          menuOpenAnimation={ui.surface.menu_open_animation || chatSlot.composer_menu_animation}
        />
      </ChatCnPreviewStage>
    ),
    composer_plan_gate: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedComposerPreviewFrame
          chatSlot={chatSlot}
          data={{
            permissionMode: 'plan',
            sessionTasks: DEMO_DRAWER_TASKS.slice(0, 4),
            onApprovePlan: () => {},
          }}
        />
      </ChatCnPreviewStage>
    ),
    composer_queue_branch: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedComposerPreviewFrame
          chatSlot={chatSlot}
          data={{
            queuedPrompts: DEMO_DRAWER_QUEUED,
            branchEditBanner: true,
            onPromoteQueued: () => {},
            onCancelQueued: () => {},
            onCancelBranchEdit: () => {},
          }}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_approval: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedComposerPreviewFrame
          chatSlot={chatSlot}
          data={{
            pendingApprovals: [
              {
                ...DEMO_DRAWER_APPROVAL,
                risk: chatSlot.approval_style === 'drawer_hold_confirm' ? 'dangerous' : 'moderate',
              },
            ],
            onResolveApproval: () => {},
          }}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_tool_web_fetch: () => {
      const wfChrome =
        resolveComponentChrome(chatSlot, 'chatcn_tool_web_fetch') ||
        resolveComponentChrome(chatSlot, 'chatcn_tool_web_search')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolWebFetch
            name="web_fetch"
            state="output-available"
            drawerOnly={true}
            className={wfChrome}
            durationMs={680}
            url="https://chatcn.dev/docs/installation"
            pageTitle="ChatCN — Component Registry"
            status={200}
            excerpt="Accessible, theme-driven chat primitives built for Radix UI and Tailwind CSS v4."
          />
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
            <ToolWebSearch
              name="zsearch"
              state="output-available"
              drawerOnly={true}
              className={wsChrome}
              durationMs={490}
              query="RFC 7519 JWT algorithm confusion prevention"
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
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_browser: () => {
      const brChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_browser')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolBrowser
            name="zbrowser"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_browser_variant}
            className={brChrome}
            durationMs={1420}
            url="https://chatcn.dev/docs/installation"
            pageTitle="ChatCN — Installation"
            steps={[
              { kind: 'navigate', url: 'https://chatcn.dev/docs/installation', status: 'done' },
              { kind: 'click', target: 'Radix UI Registry', status: 'done' },
              { kind: 'screenshot', target: 'Captured registry index', status: 'done' },
            ]}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_memory: () => {
      const memChrome =
        resolveComponentChrome(chatSlot, 'chatcn_tool_memory') ||
        resolveComponentChrome(chatSlot, 'chatcn_tool_fallback')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolMemory
            name="memory_manage"
            action="update"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_fallback_variant}
            className={memChrome}
            durationMs={34}
            previous="Use global border/background chrome across all chat components."
            memory="Keep Border, Corner Radius, and Background independent per component; share only global Theme, Fonts, and Icons."
            onUndo={() => {}}
            onManage={() => {}}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_file_read: () => {
      const frChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_file_read')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolFileRead
            name="read_file"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_file_read_variant}
            className={frChrome}
            durationMs={28}
            path="src/lib/runs.ts"
            startLine={12}
            endLine={18}
            content={SAMPLE_TS_CODE}
          />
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
            drawerOnly={true}
            className={fileDiffChrome}
            durationMs={94}
            path="src/lib/runs.ts"
            diff={SAMPLE_DIFF_PATCH}
          />
        )}
      </ChatCnPreviewStage>
    ),
    chatcn_tool_file_write: () => {
      const fwChrome =
        resolveComponentChrome(chatSlot, 'chatcn_tool_file_write') ||
        resolveComponentChrome(chatSlot, 'chatcn_tool_file_read')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolFileWrite
            name="write_file"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_file_read_variant}
            className={fwChrome}
            durationMs={44}
            path="src/lib/cache.ts"
            content="export const CACHE_TTL_MS = 60_000\nexport const MAX_ENTRIES = 256"
            overwrite
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_search_code: () => {
      const scChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_search_code')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolSearchCode
            name="search_code"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_search_code_variant}
            className={scChrome}
            durationMs={125}
            query="getRuns"
            matches={[
              { path: 'src/lib/runs.ts', line: 12, text: 'export async function getRuns() {' },
              { path: 'src/routes/runs.tsx', line: 28, text: 'const runs = await getRuns()' },
            ]}
          />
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
            <ToolBash
              name="shell_exec"
              state="output-available"
              drawerOnly={true}
              className={bashChrome}
              durationMs={660}
              command="cargo test --workspace"
              cwd="/workspace/zenko"
              exitCode={0}
              output={SAMPLE_ANSI}
            />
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
              drawerOnly={true}
              variant={ceVar === 'chatcn_card' ? 'card' : 'inline'}
              className={ceChrome}
              durationMs={310}
              language="python"
              code={'latencies = [120, 145, 138, 152]\nprint(f"p50 = {sorted(latencies)[2]}ms")'}
              stdout="p50 = 145ms"
              result="145"
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_mcp: () => {
      const mcpChrome =
        resolveComponentChrome(chatSlot, 'chatcn_tool_mcp') ||
        resolveComponentChrome(chatSlot, 'chatcn_tool_fallback')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolMcp
            name="mcp__github__list_pull_requests"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_fallback_variant}
            className={mcpChrome}
            durationMs={410}
            server="github"
            tool="list_pull_requests"
            input={{ repo: 'aswin402/zenko', state: 'open' }}
            output={{ count: 2, latest: 'v0.1.173 Tool Drawer Architecture' }}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_tool_fallback: () => {
      const fbChrome = resolveComponentChrome(chatSlot, 'chatcn_tool_fallback')
      return (
        <ChatCnPreviewStage ui={ui}>
          <ToolFallback
            name="knowledge_graph"
            title="Knowledge graph"
            state="output-available"
            drawerOnly={true}
            drawerStyle={chatSlot.chatcn_tool_fallback_variant}
            className={fbChrome}
            durationMs={52}
            input={{ action: 'query', topic: 'orchestrator' }}
            output="Matched 6 nodes and 11 edges across skills & memories."
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_changed_files: () => {
      const cfVar = chatSlot.chatcn_changed_files_variant || 'card'
      const cfChrome = resolveComponentChrome(chatSlot, 'chatcn_changed_files')
      const cfPlacement = resolveTurnArtifactPlacement(
        chatSlot.chatcn_changed_files_placement,
        chatSlot.chatcn_show_changed_files,
      )
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="mb-2 flex items-center justify-between text-[11px] font-mono text-[var(--muted)]">
            <span>{PLACEMENT_PREVIEW_LABEL[cfPlacement]}</span>
          </div>
          {cfPlacement === 'hidden' ? (
            <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-2 text-[12px] text-[var(--muted)]">
              Changed files manifest is hidden from turns.
            </div>
          ) : cfVar === 'beui_file_tree' ? (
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
      const plPlacement = resolveTurnArtifactPlacement(
        chatSlot.chatcn_plan_placement,
        chatSlot.chatcn_show_plan,
      )
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="mb-2 flex items-center justify-between text-[11px] font-mono text-[var(--muted)]">
            <span>{PLACEMENT_PREVIEW_LABEL[plPlacement]}</span>
          </div>
          {plPlacement === 'hidden' ? (
            <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-2 text-[12px] text-[var(--muted)]">
              Execution plans are hidden from turns.
            </div>
          ) : plVar === 'aui_agent_plan' ? (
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
    chatcn_clarification_trace: () => {
      const qaStyle = resolveClarificationTraceStyle(chatSlot.chatcn_clarification_trace_style)
      const bsPlacement = resolveTurnArtifactPlacement(
        chatSlot.chatcn_brainstorm_placement,
        chatSlot.chatcn_show_brainstorm_cards,
      )
      const qaChrome = resolveComponentChrome(chatSlot, 'chatcn_clarification_trace')
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="space-y-3">
            <div className="text-[11px] font-mono text-[var(--muted)]">
              Inside Agent Activity · Answered Q&amp;A &amp; Plan Approvals
            </div>
            {qaStyle === 'hidden' ? (
              <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-2 text-[12px] text-[var(--muted)]">
                Answered clarification and plan-approval trace entries are hidden.
              </div>
            ) : (
              <div className="space-y-2 border-l border-[var(--border)] pl-3">
                <ClarificationTraceView
                  style={qaStyle}
                  className={qaChrome}
                  decision={{
                    title: 'Target Runtime',
                    question: 'Which deployment target should we build for?',
                    selected_option_id: 'linux-musl',
                    options: [
                      {
                        id: 'linux-musl',
                        label: 'Static Linux binary (musl)',
                        description: 'Single zero-dependency binary',
                        recommended: true,
                      },
                      {
                        id: 'docker',
                        label: 'Minimal container image',
                        description: 'Distroless OCI image',
                        recommended: false,
                      },
                    ],
                    custom_answer: 'Keep binary size under 20 MB',
                    resolved_by: 'user',
                    auto_resolved: false,
                  }}
                />
                <PlanApprovedTraceView
                  previousMode="plan"
                  newMode="autonomous"
                  taskCount={4}
                />
              </div>
            )}
            <div className="pt-1 text-[11px] font-mono text-[var(--muted)]">
              Brainstorm Spec · {PLACEMENT_PREVIEW_LABEL[bsPlacement]}
            </div>
            {bsPlacement !== 'hidden' ? (
              <BrainstormSpecCard
                className="mt-0"
                spec={{
                  id: 'demo-bs-1',
                  problem: 'Keep chat output uncluttered by folding planning and user input artifacts into Agent Activity.',
                  stage: 'committed',
                  options: [
                    {
                      id: 'opt-1',
                      title: 'Fold into Agent Activity',
                      summary: 'Render plans, Q&A receipts, and changed files inside expandable tool trace rows.',
                      pros: ['Clean chat output', 'Zero duplication'],
                      cons: ['One click to inspect'],
                      blast_radius: 'low',
                      reversibility: 'instant',
                      safety_score: 9,
                      testability_score: 9,
                      recommended: true,
                    },
                  ],
                  selected_option_id: 'opt-1',
                  selection_rationale: 'Matches tool call ergonomics while keeping placement customizable.',
                  invariants: ['Zero hardcoded colors', 'Placement toggleable'],
                  open_questions: [],
                  verification_plan: ['Verify in chat stream and Appearance Studio'],
                  created_at: '',
                }}
              />
            ) : null}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_todo_list: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedTodoDrawerPreview chatSlot={chatSlot} />
      </ChatCnPreviewStage>
    ),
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
    chatcn_subagent: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedComposerPreviewFrame
          chatSlot={chatSlot}
          data={{
            subagents: DEMO_DRAWER_WORKERS,
            onOpenSubagent: () => {},
            onKillSubagent: () => {},
          }}
        />
      </ChatCnPreviewStage>
    ),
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
    chatcn_questionnaire: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedClarificationInteractivePreview chatSlot={chatSlot} />
      </ChatCnPreviewStage>
    ),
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
      const showOrch = chatSlot.chatcn_show_orchestrator_strip === true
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
    chatcn_error_state: () => (
      <ChatCnPreviewStage ui={ui}>
        <DockedRecoveryInteractivePreview chatSlot={chatSlot} />
      </ChatCnPreviewStage>
    ),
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
    'chatcn_prompt_card',
    'chatcn_zcraft_card',
    'chatcn_image_generation',
    'chatcn_video_generation',
    'chatcn_media_generation',
    'chatcn_file_card',
    'chatcn_snippet',
    'chatcn_sources',
    'chatcn_citations',
    'chatcn_tool_call',
    'chatcn_tool_status',
    'composer_action_drawer',
    'composer_plan_gate',
    'composer_queue_branch',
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
    'chatcn_clarification_trace',
    'chatcn_todo_list',
    'chatcn_subagent',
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

const PLACEMENT_PREVIEW_LABEL: Readonly<Record<TurnArtifactPlacement, string>> = {
  agent_activity: 'Placement · Inside Agent Activity (Default)',
  below_markdown: 'Placement · Below Markdown',
  hidden: 'Placement · Hidden',
}

const PREVIEW_CHOICE_ITEM: ClarificationRecord = {
  id: 'preview-choice',
  session_id: 'preview',
  kind: 'option_list',
  title: 'Deployment Scope',
  question: 'Which target should be updated?',
  context: 'Choose how Zenko applies the migration.',
  selection_mode: 'single',
  allow_custom: true,
  recommended_option_id: 'workspace_and_ci',
  options: [
    { id: 'local', label: 'Local workspace only', description: 'Fastest iteration without CI changes.', recommended: false },
    {
      id: 'workspace_and_ci',
      label: 'Workspace + CI checks',
      description: 'Update workspace and verify CI pipeline.',
      recommended: true,
    },
    { id: 'dry_run', label: 'Dry run preview', description: 'Show planned diff before writing.', recommended: false },
  ],
  status: 'pending',
  created_at: '',
}

const PREVIEW_FORM_ITEM: ClarificationRecord = {
  id: 'preview-form',
  session_id: 'preview',
  kind: 'data_input',
  title: 'Project Details',
  question: 'Enter details for the new workspace.',
  context: '',
  recommended_option_id: '',
  fields: [
    { id: 'name', label: 'Project name', placeholder: 'e.g. Weekend Planner', required: true },
    { id: 'notes', label: 'Notes (optional)', placeholder: 'Short context…', required: false, multiline: true },
  ],
  options: [],
  status: 'pending',
  created_at: '',
}

function QuestionnaireLivePreview({
  ui,
  qVar,
  qChrome,
}: {
  ui: UiCustomization
  qVar: string
  qChrome: string
}) {
  const [sampleKind, setSampleKind] = useState<'choices' | 'form'>('choices')
  const isMinimal = isMinimalAskUserVariant(qVar)

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex w-full flex-col gap-2.5">
        <div className="flex items-center justify-end gap-1">
          {(['choices', 'form'] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              onClick={() => setSampleKind(tab)}
              className={cn(
                'cursor-pointer rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                sampleKind === tab
                  ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_11%,var(--surface))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-transparent text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {tab === 'choices' ? 'Choices' : 'Text Form'}
            </button>
          ))}
        </div>

        <div className={cn('w-full', qChrome)}>
          {isMinimal ? (
            <AskUserCard
              item={sampleKind === 'form' ? PREVIEW_FORM_ITEM : PREVIEW_CHOICE_ITEM}
              questionStyle={qVar}
              onResolve={() => {}}
            />
          ) : sampleKind === 'form' ? (
            <AskUserCard
              item={PREVIEW_FORM_ITEM}
              questionStyle="aui_question_flow"
              onResolve={() => {}}
            />
          ) : qVar === 'beui_approval_card' ? (
            <BeuiApprovalCard
              title="Deployment Scope"
              description="Choose how the agent should apply workspace migrations."
              submitLabel="Confirm choice"
              className="max-w-none"
              questions={[
                {
                  id: 'scope',
                  title: 'Which target should be updated?',
                  description: 'BeUI Approval Card interactive questionnaire mode.',
                  autoAdvance: false,
                  allowCustom: true,
                  options: [
                    { value: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                    { value: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
                  ],
                },
              ]}
              onSubmit={() => {}}
            />
          ) : qVar === 'aui_option_list' ? (
            <AuiOptionList
              selectionMode="single"
              defaultValue={['workspace_and_ci']}
              confirmLabel="Apply choice"
              onConfirm={() => {}}
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended', recommended: true },
              ]}
            />
          ) : qVar === 'aui_question_flow' ? (
            <AuiQuestionFlow
              completeLabel="Continue"
              onComplete={() => {}}
              steps={[
                {
                  id: 's1',
                  question: 'Which target should be updated?',
                  description: 'Step 1 of 2 · choose deployment scope',
                  options: [
                    { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                    { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended', recommended: true },
                  ],
                },
              ]}
            />
          ) : qVar === 'beui_pro_questionnaire' ? (
            <BeuiProQuestionnaire
              title="Deployment Scope"
              question="Which target should be updated?"
              context="Select where migrations should run."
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
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ]}
            />
          ) : qVar === 'uistacks_clarifying_question' ? (
            <UiStacksClarifyingQuestion
              question="Which target should be updated?"
              context="Choose deployment scope before running database migrations."
              options={[
                { id: 'local', label: 'Local workspace only', description: 'Fastest iteration' },
                { id: 'workspace_and_ci', label: 'Workspace + CI checks', description: 'Recommended' },
              ]}
              onSubmit={() => {}}
            />
          ) : (
            <Questionnaire
              title="Before applying the migration"
              className={cn(qVar === 'compact' && 'p-2.5 text-xs')}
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
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}
