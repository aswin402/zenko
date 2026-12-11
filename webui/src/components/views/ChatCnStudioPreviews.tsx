/**
 * Official ChatCN Studio Previews (Modes, Surface Chrome, Messages, Composer,
 * Live Activity, plus delegation to `ChatCnRichPreviews` for all Rich Content,
 * Specialized Tools, Planning, Agents, and Notices).
 */
import { useEffect, useState, type ReactNode } from 'react'
import { Brain, FolderSearch, Hand, ListChecks, Paperclip, Pencil, RotateCcw, Terminal, Zap } from 'lucide-react'
import type {
  ModelInfo,
  PermissionMode as ZenkoPermissionMode,
  ProviderDescriptor,
  ReasoningEffort as ZenkoReasoningEffort,
  UiCustomization,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import {
  AGENT_SURFACE_STYLE_CLASS,
  ChatCnAgentFlow,
  USER_BUBBLE_STYLE_CLASS,
  ZenkoAssistantHeader,
  ZenkoChatGutterAvatar,
  ZenkoConversationDivider,
} from '@/components/chat/ChatStream'
import {
  WorkedForActivityDrawer,
  WorkedForSubgroup,
  WorkedForThoughtsStreamBody,
  type WorkedForGroupStyle,
} from '@/components/chat/AgentResponseFlow'
import { formatTokenCount } from '@/lib/api'
import { PromptComposer } from '@/components/chat/PromptComposer'
import { ComposerRimLoader } from '@/components/chat/ComposerRimLoader'
import { SmoothCaretTextarea } from '@/components/chat/SmoothCaretTextarea'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { HeroScrollShadow } from '@/components/ui/HeroScrollShadow'
import { BeautifulUiThinkingState } from '@/components/beautifului/BeautifulUiKit'
import { ScrollEffectsOverlay } from '@/components/skiperui/scroll-effects'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZModeControl } from '@/components/chat/ZModeControl'
import { AssistantMessageFooter } from '@/components/chat/ChatElements'
import { ThinkingDepthInlineSection } from '@/components/chat/ThinkingControl'
import {
  AGENT_PHASE_META,
  DEFAULT_AGENT_STATE_CYCLE,
  LiveStateStatusRow,
  ThinkingAnimationRow,
  ThinkingLoaderGlyph,
  type AgentLivePhase,
} from '@/components/chat/ThinkingActivityKit'
import { PromptInputButton } from '@/components/ui/chatcn/prompt-input'
import { PermissionMode } from '@/components/ui/chatcn/permission-mode'
import { MentionMenu } from '@/components/ui/chatcn/mention-menu'
import { SlashMenu } from '@/components/ui/chatcn/slash-menu'
import { ModeChips, ModeSwitcher } from '@/components/ui/chatcn/mode-switcher'
import { Markdown } from '@/components/ui/chatcn/markdown'
import {
  AiElementsChainOfThought,
  AiElementsCheckpoint,
  AiElementsContext,
  AiElementsSuggestions,
  AiElementsTool,
} from '@/components/ai-elements'
import { BoardUiChip } from '@/components/boardui/BoardUiKit'
import { LibrariesMetalFx } from '@/components/libraries/LibrariesDevKit'
import SmoothUiContextMeter from '@/components/smoothui/ai-context-meter'
import KokonutContextMeter from '@/components/kokonutui/ai-context-meter'
import { KokonutReasoning } from '@/components/kokonutui/ai-extended'
import { AiCssThinkingReasoning } from '@/components/aicss/AiCssKit'
import {
  AuiContextDisplay,
  AuiConversationMap,
} from '@/components/assistant-ui/elements/extended-elements'
import { RunActivity as AuiRunActivity } from '@/components/assistant-ui/elements/run-activity'
import { ToolTimeline as AuiToolTimeline } from '@/components/assistant-ui/elements/tool-timeline'
import { BeuiProContextMeter } from '@/components/beui-pro'
import { UiArcUsageMeter } from '@/components/uiarc/usage-meter'
import { KobraReasoningSteps } from '@/components/kobra'
import { TransitionsReasoningStream } from '@/components/transitions/TransitionsPack'
import { Stretchtext } from '@/components/aimran/stretchtext'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import {
  ToolResult as BeuiToolResult,
  ToolResultOutput as BeuiToolResultOutput,
} from '@/components/beui-kit/components/agents/tool-result'
import { ShadcnTrace } from '@/components/ui/shadcn-variants'
import {
  UiStacksChatFeedbackForm,
  UiStacksChatSearch,
  UiStacksConnectorsStrip,
  UiStacksContextMeter,
  UiStacksFeedback,
  UiStacksMentionPrompt,
  UiStacksPromptAttachments,
  UiStacksRestorePoints,
} from '@/components/uistacks'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  PROMPT_ATTACH_VARIANT_CLASS,
  PROMPT_PERMISSION_VARIANT_CLASS,
  READ_ALOUD_VARIANT_CLASS,
} from '@/lib/variant-styles'
import { cn } from '@/lib/utils'
import { Message as BeuiMessage, MessageContent as BeuiMessageContent } from '@/components/beui-kit/components/agents/message'
import { MessageBubble as BeuiMessageBubble, MessageBubbleContent as BeuiMessageBubbleContent } from '@/components/beui-kit/components/agents/message-bubble'
import { MessageScroller as BeuiMessageScroller } from '@/components/beui-kit/components/agents/message-scroller'
import { ContextMeter as BeuiContextMeter } from '@/components/beui-kit/components/agents/context-meter'
import { ReasoningText as BeuiReasoningText } from '@/components/beui-kit/components/agents/loading-states/reasoning-text'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  ChatCnPreviewStage,
  PreviewChromeKeyContext,
  renderChatCnRichStudioPreview,
} from '@/components/views/ChatCnRichPreviews'
import {
  Message,
  MessageContent,
  MessageMeta,
  type MessageLayout,
} from '@/components/ui/chatcn/message'
import {
  MessageAction,
  MessageActionCopy,
  MessageActions,
} from '@/components/ui/chatcn/message-actions'
import { MessageParts } from '@/components/ui/chatcn/message-parts'
import { MessageFeedback } from '@/components/ui/chatcn/message-feedback'
import { ReadAloud } from '@/components/ui/chatcn/read-aloud'
import { Conversation } from '@/components/ui/chatcn/conversation'
import { ScrollToBottom } from '@/components/ui/chatcn/scroll-to-bottom'
import { Checkpoint } from '@/components/ui/chatcn/checkpoint'
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { SendButton } from '@/components/ui/chatcn/send-button'
import { ContextMeter, ContextMeterMenuBody } from '@/components/ui/chatcn/context-meter'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { InlineChip } from '@/components/ui/chatcn/inline-chip'
import { Reasoning } from '@/components/ui/chatcn/reasoning'
import { StreamingCaret } from '@/components/ui/chatcn/streaming-caret'
import { Trace, TraceStep } from '@/components/ui/chatcn/trace'
import { TraceGroup } from '@/components/ui/chatcn/trace-group'
import { EmptyState } from '@/components/ui/chatcn/empty-state'
import { Suggestion, Suggestions } from '@/components/ui/chatcn/suggestions'

export interface ChatCnPreviewCtx {
  ui: UiCustomization
  activeModel: string
  providers: ProviderDescriptor[]
  configuredProviders: Record<string, boolean>
  models: ModelInfo[]
  zmodes?: ZModeDescriptor[]
  replayTick?: number
}

const SAMPLE_THOUGHT =
  'Checking `src/middleware/auth.ts` first to verify JWT algorithm pinning and token revocation coverage before patching.'

const SAMPLE_THOUGHT_VERTICAL = [
  '1. Scanning `src/middleware/auth.ts` for raw `jwt.verify(token, SECRET)` calls without an algorithm allowlist.',
  '2. Inspecting `src/middleware/auth.d.ts` to verify `JwtPayload` and signature claims.',
  '3. Checking RFC 7519 Section 6 & OWASP JWT guidance on `alg: none` and RSA-to-HS256 key confusion.',
  '4. Confirmed line 42 omits `{ algorithms: ["HS256"] }`, enabling forged unsigned or mismatched-key tokens.',
  '5. Auditing `src/routes/session.ts` and `src/routes/api.ts` for any secondary token verification helpers.',
  '6. Drafting a minimal HS256 pinning patch plus revocation lookup guard in `verifyToken`.',
  '7. Preparing 28 regression unit tests covering forged `none`, RSA-keyed, expired, and corrupt-header tokens.',
].join('\n')

const SAMPLE_DIFF = `--- a/src/middleware/auth.ts
+++ b/src/middleware/auth.ts
@@ -40,7 +40,7 @@
 export function verifyToken(token: string) {
-  return jwt.verify(token, SECRET)
+  return jwt.verify(token, SECRET, { algorithms: ['HS256'] })
 }`

const SAMPLE_TOOLS_1: NormalizedToolStep[] = [
  {
    id: 't1',
    name: 'read_file',
    args_preview: '{"path":"src/middleware/auth.ts"}',
    status: 'ok',
    duration_ms: 410,
    content: 'export function verifyToken(token: string) {\n  return jwt.verify(token, SECRET)\n}',
  },
  {
    id: 't2',
    name: 'read_file',
    args_preview: '{"path":"src/middleware/auth.d.ts"}',
    status: 'ok',
    duration_ms: 190,
    content: 'export declare function verifyToken(token: string): JwtPayload',
  },
  {
    id: 't3',
    name: 'invoke_tool',
    args_preview: '{"tool":"web_search","args":{"query":"RFC 7519 algorithm confusion"}}',
    status: 'ok',
    duration_ms: 632,
    content: 'RFC 7519 Section 6: Always pin accepted verification algorithms explicitly.',
  },
  {
    id: 't3b',
    name: 'search_files',
    args_preview: '{"query":"jwt.verify","path":"src/"}',
    status: 'ok',
    duration_ms: 145,
    content: 'src/middleware/auth.ts:42: return jwt.verify(token, SECRET)',
  },
  {
    id: 't3c',
    name: 'read_file',
    args_preview: '{"path":"src/routes/session.ts"}',
    status: 'ok',
    duration_ms: 210,
    content: 'import { verifyToken } from "../middleware/auth"',
  },
]

const SAMPLE_TOOLS_2: NormalizedToolStep[] = [
  {
    id: 't4',
    name: 'edit_file',
    args_preview: '{"path":"src/middleware/auth.ts"}',
    status: 'ok',
    duration_ms: 808,
    diff: SAMPLE_DIFF,
    content: 'Updated src/middleware/auth.ts (+1 -1)',
  },
  {
    id: 't5',
    name: 'shell_exec',
    args_preview: '{"command":"pnpm test --filter auth"}',
    status: 'ok',
    duration_ms: 1900,
    content: '✓ auth.test.ts (28 regression tests) 312ms\nAll tests passed.',
  },
]

const SAMPLE_FINAL_OUTPUT =
  'All **28 regression tests** passed — forged `\'none\'`, RSA-keyed, and corrupt-header tokens now return a clean `401`. HS256 pinning and revocation checks are live in `src/middleware/auth.ts`.'

const SAMPLE_TIMELINE_STEP_0: ExecutionTimelineEntry[] = [
  { id: 's-think-0', kind: 'thinking', text: SAMPLE_THOUGHT, durationMs: 2200, active: true },
  { id: 's-tools-0', kind: 'tools', tools: SAMPLE_TOOLS_1.slice(0, 2) },
]

const SAMPLE_TIMELINE_STEP_1: ExecutionTimelineEntry[] = [
  { id: 's-think', kind: 'thinking', text: SAMPLE_THOUGHT, durationMs: 2200 },
  { id: 's-tools-1', kind: 'tools', tools: SAMPLE_TOOLS_1 },
  {
    id: 's-note',
    kind: 'note',
    text: 'Audit complete — one high-severity finding: **unpinned verify algorithms** at `src/middleware/auth.ts:42`. Pinning HS256 and running regression tests next.',
  },
  {
    id: 's-compact',
    kind: 'compaction',
    compactedEventsCount: 14,
    estimatedTokensBefore: 18200,
    estimatedTokensAfter: 10000,
  },
  {
    id: 's-tools-2',
    kind: 'tools',
    tools: [
      SAMPLE_TOOLS_2[0],
      { ...SAMPLE_TOOLS_2[1], status: 'running', duration_ms: undefined },
    ],
  },
]

const SAMPLE_TIMELINE: ExecutionTimelineEntry[] = [
  { id: 's-think', kind: 'thinking', text: SAMPLE_THOUGHT, durationMs: 2200 },
  { id: 's-tools-1', kind: 'tools', tools: SAMPLE_TOOLS_1 },
  {
    id: 's-note',
    kind: 'note',
    text: 'Audit complete — one high-severity finding: **unpinned verify algorithms** at `src/middleware/auth.ts:42`. Pinning HS256 and running regression tests next.',
  },
  {
    id: 's-compact',
    kind: 'compaction',
    compactedEventsCount: 14,
    estimatedTokensBefore: 18200,
    estimatedTokensAfter: 10000,
  },
  { id: 's-tools-2', kind: 'tools', tools: SAMPLE_TOOLS_2 },
]

const CALM_STREAM_TEXT =
  'Springs feel natural because they **carry velocity**. Interrupt one mid-flight and it picks up right where it was.\n\n1. Use critically damped springs for UI chrome.\n2. Keep stiffness responsive so transitions finish calmly.'

function ChatCnModeOverviewPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const mode = (chatSlot.chatcn_mode || 'interleaved') as
    | 'interleaved'
    | 'calm_status'
    | 'vertical_stream'
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  const [step, setStep] = useState(0)
  const [pinnedStage, setPinnedStage] = useState<'auto' | 'working1' | 'working2' | 'done'>('auto')

  useEffect(() => {
    setPinnedStage('auto')
    setStep(0)
    const timers = [
      window.setTimeout(() => setStep(1), 1150),
      window.setTimeout(() => setStep(2), 2350),
      window.setTimeout(() => setStep(3), 3550),
    ]
    return () => timers.forEach((t) => window.clearTimeout(t))
  }, [mode, replayTick])

  const effectiveStep =
    pinnedStage === 'working1'
      ? 0
      : pinnedStage === 'working2'
        ? 1
        : pinnedStage === 'done'
          ? 3
          : step
  const isRunning = effectiveStep < 3
  const isCalm = mode === 'calm_status'
  const isVertical = mode === 'vertical_stream'

  const userPrompt = isCalm
    ? 'Why do springs feel better than easing curves?'
    : 'Audit our JWT auth middleware for algorithm confusion and patch it with regression tests.'

  const activeTimeline =
    effectiveStep === 0
      ? SAMPLE_TIMELINE_STEP_0
      : effectiveStep === 1
        ? SAMPLE_TIMELINE_STEP_1
        : SAMPLE_TIMELINE

  const activeTools =
    effectiveStep === 0
      ? SAMPLE_TOOLS_1.slice(0, 4)
      : effectiveStep === 1
        ? [
            ...SAMPLE_TOOLS_1,
            SAMPLE_TOOLS_2[0],
            { ...SAMPLE_TOOLS_2[1], status: 'running' as const, duration_ms: undefined },
          ]
        : [...SAMPLE_TOOLS_1, ...SAMPLE_TOOLS_2]

  const verticalThinking =
    effectiveStep === 0
      ? SAMPLE_THOUGHT_VERTICAL.split('\n').slice(0, 4).join('\n')
      : effectiveStep === 1
        ? SAMPLE_THOUGHT_VERTICAL.split('\n').slice(0, 6).join('\n')
        : SAMPLE_THOUGHT_VERTICAL

  const verticalNote1 = {
    id: 'v-note-1',
    kind: 'note' as const,
    text: 'Audit complete — one high-severity finding: unpinned verify algorithms at `src/middleware/auth.ts:42`. Pinning HS256 and running regression tests next.',
  }
  const verticalNote2 = {
    id: 'v-note-2',
    kind: 'note' as const,
    text: 'Pinned `HS256` allowlist in `src/middleware/auth.ts` — running the 28-case auth regression suite next.',
  }

  const verticalTimeline: ExecutionTimelineEntry[] =
    effectiveStep === 0
      ? [
          { id: 'v-th-0', kind: 'thinking', text: verticalThinking, durationMs: 1400, active: true },
          { id: 'v-tl-0', kind: 'tools', tools: SAMPLE_TOOLS_1.slice(0, 4) },
          verticalNote1,
        ]
      : [
          { id: 'v-th-1', kind: 'thinking', text: verticalThinking, durationMs: 2200, active: effectiveStep === 1 },
          { id: 'v-tl-1', kind: 'tools', tools: activeTools },
          verticalNote1,
          verticalNote2,
          {
            id: 'v-compact',
            kind: 'compaction',
            compactedEventsCount: 14,
            estimatedTokensBefore: 18200,
            estimatedTokensAfter: 10000,
          },
        ]

  const calmText =
    effectiveStep === 0
      ? 'Springs feel natural because they **carry velocity**.'
      : effectiveStep === 1
        ? 'Springs feel natural because they **carry velocity**. Interrupt one mid-flight and it picks up right where it was.'
        : CALM_STREAM_TEXT

  const finalOutput = isCalm
    ? calmText
    : effectiveStep >= 2
      ? SAMPLE_FINAL_OUTPUT
      : ''

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-end gap-1 text-[11px]">
          {isVertical ? (
            <>
              <button
                type="button"
                onClick={() => setPinnedStage('working1')}
                className={cn(
                  'cursor-pointer rounded-md border px-2 py-0.5 transition-colors',
                  isRunning && effectiveStep === 0
                    ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                    : 'border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Working (Note 1)
              </button>
              <button
                type="button"
                onClick={() => setPinnedStage('working2')}
                className={cn(
                  'cursor-pointer rounded-md border px-2 py-0.5 transition-colors',
                  isRunning && effectiveStep >= 1
                    ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                    : 'border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Working (Note 2)
              </button>
            </>
          ) : (
            <button
              type="button"
              onClick={() => setPinnedStage('working2')}
              className={cn(
                'cursor-pointer rounded-md border px-2 py-0.5 transition-colors',
                isRunning
                  ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                  : 'border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              Live working
            </button>
          )}
          <button
            type="button"
            onClick={() => setPinnedStage('done')}
            className={cn(
              'cursor-pointer rounded-md border px-2 py-0.5 transition-colors',
              !isRunning
                ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
                : 'border-transparent text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            Completed (Worked for)
          </button>
        </div>

        <Message from="user" layout={layout}>
          {chatSlot.show_user_avatar ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
          <MessageContent>{userPrompt}</MessageContent>
        </Message>

        <Message from="assistant" layout={layout} state={isRunning ? 'streaming' : 'done'} latest>
          {chatSlot.show_agent_avatar !== false ? (
            <ZenkoChatGutterAvatar role="assistant" ui={ui} status={isRunning ? 'running' : 'idle'} />
          ) : null}
          <MessageContent>
            <ZenkoAssistantHeader model="MiniMax-M3.1-Flash" chatSlot={chatSlot} />
            <ChatCnAgentFlow
              mode={mode}
              timeline={isVertical ? verticalTimeline : activeTimeline}
              aggregatedThinking={isVertical ? verticalThinking : SAMPLE_THOUGHT}
              aggregatedTools={activeTools}
              finalText={finalOutput}
              isLive={isRunning}
              isRunning={isRunning}
              startedAt={Date.now() - 4000}
              thoughtDurationMs={2200}
              turnDurationMs={6140}
              chatSlot={chatSlot}
            />
          </MessageContent>
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnTreeRailPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const treeTimeline: ExecutionTimelineEntry[] = [
    { id: 'tr-th1', kind: 'thinking', text: SAMPLE_THOUGHT, durationMs: 976 },
    { id: 'tr-tl1', kind: 'tools', tools: SAMPLE_TOOLS_1.slice(0, 2) },
    {
      id: 'tr-th2',
      kind: 'thinking',
      text: 'Found unpinned JWT verify call; checking RFC 7519 mitigation & patching.',
      durationMs: 1300,
    },
    { id: 'tr-tl2', kind: 'tools', tools: [SAMPLE_TOOLS_1[2]] },
    {
      id: 'tr-cp',
      kind: 'compaction',
      compactedEventsCount: 14,
      estimatedTokensBefore: 18200,
      estimatedTokensAfter: 10000,
    },
    { id: 'tr-th3', kind: 'thinking', text: 'Verifying regression suite passes cleanly.', durationMs: 1400 },
  ]
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <ChatCnAgentFlow
        mode="interleaved"
        timeline={treeTimeline}
        aggregatedThinking={SAMPLE_THOUGHT}
        aggregatedTools={SAMPLE_TOOLS_1}
        finalText=""
        isLive={true}
        isRunning={true}
        startedAt={Date.now() - 4200}
        thoughtDurationMs={1400}
        chatSlot={chatSlot}
      />
    </ChatCnPreviewStage>
  )
}

function ChatCnWorkedForPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <ChatCnAgentFlow
        mode="interleaved"
        timeline={SAMPLE_TIMELINE}
        aggregatedThinking={SAMPLE_THOUGHT}
        aggregatedTools={[...SAMPLE_TOOLS_1, ...SAMPLE_TOOLS_2]}
        finalText={SAMPLE_FINAL_OUTPUT}
        isLive={false}
        isRunning={false}
        thoughtDurationMs={2200}
        turnDurationMs={14000}
        chatSlot={chatSlot}
      />
    </ChatCnPreviewStage>
  )
}

function ChatCnCanvasLayoutPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  const widthLabels: Record<string, { label: string; pct: number }> = {
    narrow: { label: '680px', pct: 46 },
    balanced: { label: '780px', pct: 56 },
    wide: { label: '960px', pct: 68 },
    xl: { label: '1160px', pct: 80 },
    ultra: { label: '1360px', pct: 90 },
    full: { label: '100% full', pct: 100 },
    custom: {
      label: `${Math.max(640, Math.min(1680, Math.round(Number(chatSlot.chat_page_max_width_px ?? 960))))}px custom`,
      pct: Math.round(
        42 +
          ((Math.max(640, Math.min(1680, Number(chatSlot.chat_page_max_width_px ?? 960))) - 640) /
            (1680 - 640)) *
            58,
      ),
    },
  }
  const activeW = widthLabels[chatSlot.content_width || 'balanced'] || widthLabels.balanced
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-full" paintCanvas={true}>
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>canvas: {chatSlot.background || 'clean'}</span>
          <span>
            width: <strong style={{ color: 'var(--accent)' }}>{activeW.label}</strong>
          </span>
        </div>
        {/* Visual column measure bar */}
        <div className="w-full rounded-full bg-[var(--border)]/50 p-0.5">
          <div
            data-slot="canvas-width-measure"
            data-content-width={chatSlot.content_width || 'balanced'}
            className="mx-auto h-1.5 rounded-full bg-[var(--accent)]/80 transition-all duration-200"
            style={{ width: `${activeW.pct}%` }}
          />
        </div>
        <div
          className="mx-auto flex w-full flex-col gap-3 transition-all duration-200"
          style={{ width: `${activeW.pct}%`, minWidth: '240px' }}
        >
          <Message from="user" layout={layout}>
            <MessageContent>Preview the conversation canvas texture and reading column width.</MessageContent>
          </Message>
          <Message from="assistant" layout={layout} latest>
            <MessageContent>
              Each component inside the chat stream owns its own independent border, corner radius,
              and background — while sharing your global theme, icons, and typography.
            </MessageContent>
          </Message>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptAttachPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'prompt_attach')
  const visible = chatSlot.chatcn_show_attach_button !== false
  const variant = chatSlot.prompt_attach_variant || 'ghost_icon'
  const variantCls = PROMPT_ATTACH_VARIANT_CLASS[variant] || ''
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible
            ? `Context reference trigger (${variant})`
            : 'Attach button hidden in prompt toolbar'}
        </span>
        {visible ? (
          <PromptInputButton
            aria-label="Insert context reference"
            data-attach-variant={variant}
            className={cn(variantCls, chrome)}
          >
            <Paperclip className="size-4" />
            {variant === 'labeled_pill' || variant === 'dashed_chip' ? (
              <span className="text-[11.5px] font-medium">Context</span>
            ) : null}
          </PromptInputButton>
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptModelPickerPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const [open, setOpen] = useState(true)
  const chrome = resolveComponentChrome(chatSlot, 'prompt_model_picker')
  const menuPanelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const reasoningEffortChrome = resolveComponentChrome(chatSlot, 'chatcn_reasoning_effort')
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const pickerStyle = ui.components.composer.model_picker_style || 'chatcn_model_picker'
  const visible = chatSlot.chatcn_show_model_picker !== false
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2">
          <span className="chatcn-text-12 text-chatcn-fg-subtle font-mono">
            {visible
              ? `menu style: ${pickerStyle} · motion: ${menuAnim}`
              : 'Model picker hidden in prompt toolbar'}
          </span>
        </div>
        {visible ? (
          <ModelPicker
            activeProvider={ctx.providers[0]?.id || 'anthropic'}
            activeModel={ctx.activeModel || 'claude-sonnet-4-6'}
            providers={ctx.providers}
            configuredProviders={ctx.configuredProviders}
            activeModels={ctx.models}
            onSelectProviderModel={() => {}}
            open={open}
            onOpenChange={setOpen}
            inlinePreview
            pickerStyle={pickerStyle}
            triggerChrome={ui.components.composer.model_trigger_chrome || 'bordered_filled'}
            showProvider={ui.components.composer.model_picker_show_provider !== false}
            showIcon={ui.components.composer.model_picker_show_icon !== false}
            pillClass={chrome}
            menuPanelClassName={menuPanelChrome}
            menuAnimation={menuAnim}
            menuDensity={menuDensity}
            reasoningEffortChrome={reasoningEffortChrome}
            showThinkingControl={true}
            thinkingSelectorStyle={ui.components.composer.thinking_selector_style || 'chatcn_reasoning_effort'}
          />
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptPermissionPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [perm, setPerm] = useState<ZenkoPermissionMode>('autonomous')
  const chrome = resolveComponentChrome(chatSlot, 'prompt_permission')
  const menuPanelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const visible = chatSlot.chatcn_show_permission_mode !== false
  const permVar = chatSlot.prompt_permission_variant || 'chatcn_dropdown'
  const permVarCls = PROMPT_PERMISSION_VARIANT_CLASS[permVar] || ''
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible ? `Permission selector (${permVar})` : 'Permission mode hidden in toolbar'}
        </span>
        {visible ? (
          <PermissionMode
            modes={[
              { id: 'autonomous', label: 'Autonomous', icon: <Zap className="size-3.5" /> },
              { id: 'balanced', label: 'Balanced', icon: <Pencil className="size-3.5" /> },
              { id: 'strict', label: 'Strict', icon: <Hand className="size-3.5" /> },
              { id: 'plan', label: 'Plan', icon: <ListChecks className="size-3.5" /> },
            ]}
            value={perm}
            onValueChange={(v) => setPerm(v as ZenkoPermissionMode)}
            side="bottom"
            className={cn(permVarCls, chrome)}
            menuPanelClassName={menuPanelChrome}
            menuAnimation={menuAnim}
            menuDensity={menuDensity}
          />
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptZModePreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const [mode, setMode] = useState<ZMode>('balanced')
  const [open, setOpen] = useState(false)
  const chrome = resolveComponentChrome(chatSlot, 'prompt_zmode')
  const menuPanelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const styleKey = ui.components.composer.concise_button_style || 'minimal_ghost'
  const visible = chatSlot.chatcn_show_zmode !== false
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible ? `ZMode switcher (${styleKey})` : 'ZMode switcher hidden in toolbar'}
        </span>
        {visible ? (
          <ZModeControl
            zmodes={ctx.zmodes || []}
            zmode={mode}
            onSelectZMode={setMode}
            composerStyle={{
              ...ui.components.composer,
              concise_button_style: styleKey,
              concise_button_chrome:
                styleKey === 'minimal_ghost'
                  ? 'minimal_bare'
                  : ui.components.composer.concise_button_chrome || 'bordered_filled',
            }}
            triggerClassName={chrome}
            menuPanelClassName={menuPanelChrome}
            menuAnimation={menuAnim}
            menuDensity={menuDensity}
            open={open}
            onOpenChange={setOpen}
          />
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptMenuPanelPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const [animSeq, setAnimSeq] = useState(0)
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const panelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const rowPad = menuDensity === 'comfortable' ? 'py-2.5' : 'py-1.5'

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2">
          <span className="font-mono text-[11px] text-[var(--muted)]">
            motion: <span style={{ color: 'var(--accent)' }}>{menuAnim}</span> · density: {menuDensity}
          </span>
          <button
            type="button"
            onClick={() => setAnimSeq((n) => n + 1)}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]"
          >
            <RotateCcw className="size-3" /> Replay open
          </button>
        </div>
        <div
          key={`${menuAnim}-${menuDensity}-${animSeq}-${replayTick}`}
          data-slot="composer-menu-preview"
          data-composer-menu-anim={menuAnim}
          className={cn(
            'w-full max-w-[340px] rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-xl',
            panelChrome,
          )}
        >
          <div className="mb-1 flex items-center justify-between px-2 py-1 text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            <span>Composer Menu Preview</span>
            <span className="font-mono normal-case text-[var(--accent)]">4 items</span>
          </div>
          {[
            { title: '@workspace', hint: 'Inspect files, crates & architecture' },
            { title: '@git-diff', hint: 'Attach uncommitted changes' },
            { title: '@memories', hint: 'Recall persistent project context' },
            { title: '@graph', hint: 'Query Knowledge Graph entities' },
          ].map((item, idx) => (
            <div
              key={item.title}
              className={cn(
                'flex flex-col rounded-lg px-2.5 transition-colors',
                rowPad,
                idx === 0 ? 'bg-[var(--card)] text-[var(--fg)]' : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/70',
              )}
            >
              <span className="font-mono text-[12px] font-medium">{item.title}</span>
              <span className="text-[11px] text-[var(--muted)]">{item.hint}</span>
            </div>
          ))}
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnMentionMenuPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_mention_menu')
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  return (
    <ChatCnPreviewStage ui={ui} key={`mm-${menuAnim}-${replayTick}`}>
      <div className="flex justify-start">
        <MentionMenu
          open
          anchor={null}
          query=""
          onSelect={() => {}}
          data-composer-menu-anim={menuAnim}
          className={chrome}
          items={[
            { id: 'f1', kind: 'file', label: 'AgentResponseFlow.tsx', detail: 'webui/src/components/chat' },
            { id: 'f2', kind: 'file', label: 'studio_schema/tree.rs', detail: 'crates/zenko-core/src' },
            { id: 'd1', kind: 'folder', label: 'crates/zenko-runtime', detail: 'Autonomous agent runtime' },
            { id: 's1', kind: 'symbol', label: 'ThinkingActivityKit', detail: 'Separated thinking & loader kit' },
            { id: 'a1', kind: 'agent', label: 'Codebase Researcher', detail: 'Read-only specialist subagent' },
          ]}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnSlashMenuPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'chatcn_slash_menu')
  const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
  return (
    <ChatCnPreviewStage ui={ui} key={`sm-${menuAnim}-${replayTick}`}>
      <div className="flex justify-start">
        <SlashMenu
          open
          anchor={null}
          query=""
          onSelect={() => {}}
          data-composer-menu-anim={menuAnim}
          className={chrome}
          commands={[
            { name: 'verify', description: 'Run WebUI build + workspace check & tests', category: 'Workflow', shortcut: ['⌘', '⇧', 'V'] },
            { name: 'compact', description: 'Summarize older turns to reclaim context window', category: 'Session', immediate: true },
            { name: 'review', description: 'Audit uncommitted git diff for security & minimalism', category: 'Skills', kind: 'skill', argumentHint: '[--strict]' },
            { name: 'graph', description: 'Inspect Knowledge Graph entities and linked skills', category: 'Memory', argumentHint: '<query>' },
          ]}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnModeSwitcherPreview({ ui }: { ui: UiCustomization }) {
  const [modes, setModes] = useState<string[]>(['web-search', 'deep-research'])
  const variant = ui.components.chat_page.chatcn_mode_switcher_variant || 'menu_chips'
  const chrome = resolveComponentChrome(ui.components.chat_page, 'chatcn_mode_switcher')

  if (variant === 'pills') {
    const opts = [
      { id: 'web-search', label: 'Web Search' },
      { id: 'deep-research', label: 'Deep Research' },
      { id: 'canvas', label: 'Canvas' },
      { id: 'image', label: 'Image' },
    ]
    return (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-wrap items-center gap-1.5">
          {opts.map((m) => {
            const active = modes.includes(m.id)
            return (
              <button
                key={m.id}
                type="button"
                onClick={() =>
                  setModes((prev) =>
                    prev.includes(m.id) ? prev.filter((x) => x !== m.id) : [...prev, m.id],
                  )
                }
                className={cn(
                  'cursor-pointer rounded-full border px-3 py-1 text-[12px] transition-colors',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] font-medium text-[var(--fg)]'
                    : 'border-[var(--border)] bg-[var(--surface)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                  chrome,
                )}
              >
                {m.label}
              </button>
            )
          })}
        </div>
      </ChatCnPreviewStage>
    )
  }

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-wrap items-center gap-2.5">
        <ModeSwitcher
          exclusive={variant === 'exclusive'}
          value={variant === 'exclusive' ? modes.slice(0, 1) : modes}
          onValueChange={setModes}
          side="bottom"
          className={chrome}
        />
        <ModeChips
          value={variant === 'exclusive' ? modes.slice(0, 1) : modes}
          onValueChange={setModes}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnUserMessagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const rawLayout = chatSlot.chatcn_message_layout || 'auto'
  const isBeui = rawLayout === 'beui_message' || rawLayout === 'beui_bubble'
  const layout: MessageLayout =
    rawLayout === 'flat' || rawLayout === 'compact' ? rawLayout : 'auto'
  const userChrome = resolveComponentChrome(chatSlot, 'user_message')
  const bubbleClass =
    USER_BUBBLE_STYLE_CLASS[chatSlot.user_bubble || 'soft_card'] ||
    USER_BUBBLE_STYLE_CLASS.soft_card
  const [branchIdx, setBranchIdx] = useState(1)

  return (
    <ChatCnPreviewStage ui={ui}>
      <Message from="user" layout={layout}>
        {chatSlot.show_user_avatar ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
        {isBeui ? (
          <BeuiMessage from="user" className="w-full">
            <BeuiMessageContent>
              <BeuiMessageBubble
                variant={rawLayout === 'beui_bubble' ? 'tint' : 'soft'}
                align="end"
                className={userChrome}
              >
                <BeuiMessageBubbleContent>
                  Summarize the database index changes we just shipped.
                </BeuiMessageBubbleContent>
              </BeuiMessageBubble>
            </BeuiMessageContent>
          </BeuiMessage>
        ) : (
          <MessageContent className={cn(bubbleClass, userChrome)}>
            Summarize the database index changes we just shipped.
          </MessageContent>
        )}
        {chatSlot.chatcn_show_meta ? <MessageMeta time={new Date().toISOString()} /> : null}
        <MessageActions>
          <BranchNavigator count={2} index={branchIdx} onIndexChange={setBranchIdx} />
          <MessageActionCopy value="Summarize the database index changes we just shipped." />
          <MessageAction label="Edit">
            <Pencil className="size-3.5" />
          </MessageAction>
        </MessageActions>
      </Message>
    </ChatCnPreviewStage>
  )
}

function ChatCnAgentMessagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const rawLayout = chatSlot.chatcn_message_layout || 'auto'
  const layout: MessageLayout =
    rawLayout === 'flat' || rawLayout === 'compact' ? rawLayout : 'auto'
  const agentSurfaceStyle = chatSlot.agent_message_layout || 'flat'
  const agentSurfaceClass = AGENT_SURFACE_STYLE_CLASS[agentSurfaceStyle] || ''
  const agentChrome = resolveComponentChrome(chatSlot, 'agent_message')

  return (
    <ChatCnPreviewStage ui={ui}>
      <Message from="assistant" layout={layout} latest>
        {chatSlot.show_agent_avatar !== false ? (
          <ZenkoChatGutterAvatar role="assistant" ui={ui} />
        ) : null}
        <MessageContent className={cn(agentSurfaceClass, agentChrome)}>
          <ZenkoAssistantHeader model="MiniMax-M3.1-Flash" chatSlot={chatSlot} />
          Added a composite index on <code>(workspace_id, created_at DESC)</code> and trimmed the
          eager log join, cutting P95 latency by 96%.
        </MessageContent>
        <AssistantMessageFooter
          style={chatSlot.message_actions_style || 'aui_message_actions'}
          citationsStyle={chatSlot.citations_style || 'beui_citations'}
          text="Added a composite index..."
          citations={[]}
          tokenMeta={
            chatSlot.chatcn_show_meta ? (
              <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                56k tok · 35k cached · $0.0044 · 1.8 s · just now
              </span>
            ) : undefined
          }
          onRegenerate={() => {}}
        />
      </Message>
    </ChatCnPreviewStage>
  )
}

function ChatCnMessagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const rawLayout = chatSlot.chatcn_message_layout || 'auto'
  const isBeui = rawLayout === 'beui_message' || rawLayout === 'beui_bubble'
  const layout: MessageLayout =
    rawLayout === 'flat' || rawLayout === 'compact' ? rawLayout : 'auto'
  const messageChrome = resolveComponentChrome(chatSlot, 'message')
  const [branchIdx, setBranchIdx] = useState(1)

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-5">
        <Message from="user" layout={layout}>
          {chatSlot.show_user_avatar ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
          {isBeui ? (
            <BeuiMessage from="user" className="w-full">
              <BeuiMessageContent>
                <BeuiMessageBubble
                  variant={rawLayout === 'beui_bubble' ? 'tint' : 'soft'}
                  align="end"
                  className={messageChrome}
                >
                  <BeuiMessageBubbleContent>
                    Summarize the database index changes we just shipped.
                  </BeuiMessageBubbleContent>
                </BeuiMessageBubble>
              </BeuiMessageContent>
            </BeuiMessage>
          ) : (
            <MessageContent className={messageChrome}>
              Summarize the database index changes we just shipped.
            </MessageContent>
          )}
          {chatSlot.chatcn_show_meta ? <MessageMeta time={new Date().toISOString()} /> : null}
          <MessageActions>
            <BranchNavigator count={2} index={branchIdx} onIndexChange={setBranchIdx} />
            <MessageActionCopy value="Summarize the database index changes we just shipped." />
            <MessageAction label="Edit">
              <Pencil className="size-3.5" />
            </MessageAction>
          </MessageActions>
        </Message>

        <Message from="assistant" layout={layout} latest>
          {chatSlot.show_agent_avatar !== false ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
          {isBeui ? (
            <BeuiMessage from="assistant" className="w-full">
              <BeuiMessageContent>
                <BeuiMessageBubble
                  variant={rawLayout === 'beui_bubble' ? 'soft' : 'ghost'}
                  align="start"
                  className={messageChrome}
                >
                  <BeuiMessageBubbleContent>
                    Added a composite index on `(workspace_id, created_at DESC)` and trimmed the
                    eager log join, cutting P95 latency by 96%.
                  </BeuiMessageBubbleContent>
                </BeuiMessageBubble>
              </BeuiMessageContent>
            </BeuiMessage>
          ) : (
            <MessageContent className={messageChrome}>
              Added a composite index on `(workspace_id, created_at DESC)` and trimmed the eager log
              join, cutting P95 latency by 96%.
            </MessageContent>
          )}
          <AssistantMessageFooter
            style={chatSlot.message_actions_style || 'aui_message_actions'}
            citationsStyle={chatSlot.citations_style || 'beui_citations'}
            text="Added a composite index..."
            citations={[]}
            tokenMeta={
              chatSlot.chatcn_show_meta ? (
                <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                  MiniMax-M3.1-Flash · 1.4k tok · 820 cached · 1.8 s · $0.0042 · just now
                </span>
              ) : undefined
            }
            onRegenerate={() => {}}
          />
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnAgentAvatarPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const agentChrome = resolveComponentChrome(chatSlot, 'agent_avatar')
  const show = chatSlot.show_agent_avatar !== false

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/70 p-3">
          <AgentAvatar
            variant={ui.motion.orb_style || 'liquid_halo'}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            color={chatSlot.agent_avatar_color}
            icons={ui.icons}
            size={36}
            className={agentChrome}
          />
          <div className="min-w-0">
            <div className="text-xs font-medium text-[var(--fg)]">Agent Avatar</div>
            <div className="truncate font-mono text-[11px] text-[var(--muted)]">
              {ui.motion.orb_style || 'liquid_halo'} · {chatSlot.agent_avatar_frame || 'squircle'}
            </div>
          </div>
        </div>
        <Message from="assistant" layout="auto" latest>
          {show ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
          <MessageContent>
            <ZenkoAssistantHeader model="MiniMax-M3.1-Flash" chatSlot={chatSlot} />
            {show
              ? 'Agent Avatar renders cleanly beside every Zenko assistant reply.'
              : 'Enable "Show Agent Avatar" above to show Zenko’s avatar in the message gutter.'}
          </MessageContent>
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnUserAvatarPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const userChrome = resolveComponentChrome(chatSlot, 'user_avatar')
  const show = Boolean(chatSlot.show_user_avatar)

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/70 p-3">
          <UserAvatar
            variant={chatSlot.user_avatar || 'icon_user'}
            frame={chatSlot.user_avatar_frame || 'circle'}
            color={chatSlot.user_avatar_color}
            icons={ui.icons}
            size={36}
            className={userChrome}
          />
          <div className="min-w-0">
            <div className="text-xs font-medium text-[var(--fg)]">User Avatar</div>
            <div className="truncate font-mono text-[11px] text-[var(--muted)]">
              {chatSlot.user_avatar || 'icon_user'} · {chatSlot.user_avatar_frame || 'circle'}
            </div>
          </div>
        </div>
        <Message from="user" layout="auto">
          {show ? <ZenkoChatGutterAvatar role="user" ui={ui} /> : null}
          <MessageContent>
            {show
              ? 'Custom User Avatar renders independently beside your prompts.'
              : 'Enable "Show User Avatar" above to display your profile avatar next to user prompts.'}
          </MessageContent>
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnTurnHeaderPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  return (
    <ChatCnPreviewStage ui={ui}>
      <Message from="assistant" layout="auto" latest>
        {chatSlot.show_agent_avatar !== false ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
        <MessageContent>
          <ZenkoAssistantHeader
            model="MiniMax-M3.1-Flash"
            timestamp={new Date(Date.now() - 180_000).toISOString()}
            chatSlot={chatSlot}
          />
          <div className="mb-2 inline-flex items-center gap-1.5 text-[13px] text-[var(--muted)]">
            <span>›</span>
            <span>Worked for 13s · ran 4 commands</span>
          </div>
          <p className="chatcn-text-14 text-chatcn-fg">
            Top assistant header sits cleanly right above the collapsible Worked for summary.
          </p>
        </MessageContent>
      </Message>
    </ChatCnPreviewStage>
  )
}

function ChatCnTurnMetaPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const tokenFormat = chatSlot.token_format || 'compact_whole'
  const turnMetaChrome = resolveComponentChrome(chatSlot, 'turn_meta', { padIfStyled: 'px-2 py-0.5' })
  const modelPos = chatSlot.turn_meta_model_position || 'top'
  const parts: string[] = []
  if (modelPos === 'bottom' || modelPos === 'both') parts.push('MiniMax-M3.1-Flash')
  if (chatSlot.turn_meta_show_tokens !== false) parts.push(`${formatTokenCount(56_240, tokenFormat)} tok`)
  if (chatSlot.turn_meta_show_cached !== false) parts.push(`${formatTokenCount(35_120, tokenFormat)} cached`)
  if (chatSlot.turn_meta_show_cost !== false) parts.push('$0.0044')
  if (chatSlot.turn_meta_show_duration !== false) parts.push('12.9 s')
  if (chatSlot.turn_meta_show_timestamp !== false) parts.push('31m ago')

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-2.5">
        <p className="chatcn-text-14 text-chatcn-fg">
          Toggle any individual telemetry item below — hidden segments disappear cleanly with zero stray separators.
        </p>
        <AssistantMessageFooter
          style={chatSlot.message_actions_style || 'aui_message_actions'}
          citationsStyle={chatSlot.citations_style || 'beui_citations'}
          text="Toggle any individual telemetry item below."
          citations={[]}
          extraActions={
            chatSlot.chatcn_show_read_aloud !== false ? (
              <ReadAloud text="Toggle any individual telemetry item below." />
            ) : undefined
          }
          tokenMeta={
            parts.length > 0 ? (
              <span
                data-slot="turn-meta-footer"
                className={cn(
                  'inline-flex flex-wrap items-center gap-x-1.5 gap-y-0.5 font-mono text-[11px] tabular-nums text-[var(--muted)]/80',
                  turnMetaChrome,
                )}
              >
                {parts.map((p, idx) => (
                  <span key={idx} className="inline-flex items-center gap-1.5">
                    {idx > 0 ? <span aria-hidden="true" className="opacity-50">·</span> : null}
                    <span>{p}</span>
                  </span>
                ))}
              </span>
            ) : (
              <span className="font-mono text-[11px] italic text-[var(--muted)]/60">
                (All telemetry fields hidden)
              </span>
            )
          }
          onRegenerate={() => {}}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnPromptInputPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const [draft, setDraft] = useState('@workspace Audit startup memory usage')
  const [perm, setPerm] = useState<'autonomous' | 'balanced' | 'strict' | 'plan'>('autonomous')
  const chatSlot = ctx.ui.components.chat_page
  const variantLabel = chatSlot.chatcn_composer_variant || 'default'
  const backdropLabel = chatSlot.composer_backdrop_style || 'soft_blur_shadow'
  const blurPx = Number(chatSlot.composer_backdrop_blur_px ?? 12)
  const shadowOn = chatSlot.composer_backdrop_shadow !== false

  return (
    <ChatCnPreviewStage ui={ctx.ui} maxWidth="max-w-full">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          shell: <strong style={{ color: 'var(--accent)' }}>{variantLabel}</strong>
        </span>
        <span>
          backdrop: {backdropLabel} · blur: {blurPx}px · shadow: {shadowOn ? 'on' : 'off'}
        </span>
      </div>
      <div className="relative w-full min-w-0 overflow-hidden rounded-[var(--radius)] border border-[var(--border)]/60 bg-[var(--bg)]">
        {/* Sample background chat transcript lines behind the sticky composer so top & bottom blur + shadow is unmistakably visible */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-0 flex flex-col justify-between gap-2 px-5 py-2 text-[12.5px] leading-relaxed select-none"
        >
          <div className="flex flex-col gap-1">
            <div className="flex items-center gap-2">
              <span className="inline-block size-2 rounded-full bg-[var(--accent)]" />
              <span className="font-semibold text-[var(--fg)]/80">
                Zenko verified 8 crates · 0 warnings
              </span>
              <span className="rounded border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent)]">
                Cargo.toml
              </span>
            </div>
            <p className="truncate text-[var(--muted)]/85">
              Top edge content smoothly blurs beneath the floating composer header when Top &amp; Bottom Blur is enabled.
            </p>
          </div>
          <div className="flex flex-col gap-1">
            <p className="truncate text-[var(--muted)]/80">
              Streaming memory consolidation, SQLite WAL checkpoints, and scoped CSS tokens remain active in the background.
            </p>
            <div className="flex items-center gap-2 font-mono text-[11px] text-[var(--fg)]/70">
              <span className="rounded bg-[var(--accent)]/18 px-1.5 py-0.5 text-[var(--accent)]">
                v0.1.159
              </span>
              <span className="truncate">
                Bottom edge content feathers smoothly under the floating bottom shadow gap.
              </span>
            </div>
          </div>
        </div>
        <div className="relative z-10">
          <PromptComposer
            compactWrapper
            previewBackdrop
            value={draft}
            onChange={setDraft}
            onSend={() => setDraft('')}
            onStop={() => {}}
            isRunning={false}
            activeProvider={ctx.providers[0]?.id || 'anthropic'}
            activeModel={ctx.activeModel || 'claude-sonnet-4-6'}
            providers={ctx.providers}
            zmodes={ctx.zmodes}
            zmode="balanced"
            configuredProviders={ctx.configuredProviders}
            models={ctx.models}
            onSelectProviderModel={() => {}}
            permissionMode={perm}
            onChangePermission={setPerm}
            totalTokens={18_400}
            branchEditBanner={false}
            onCancelBranchEdit={() => {}}
            composerStyle={ctx.ui.components.composer}
            chatSlot={chatSlot}
            contentWidth={chatSlot.content_width}
            themeMode={ctx.ui.mode === 'light' ? 'light' : 'dark'}
            previewActiveLoader={
              Boolean(chatSlot.composer_loader_style) &&
              chatSlot.composer_loader_style !== 'none'
            }
          />
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnComposerCursorPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [sample, setSample] = useState('Ask Zenko to audit crates/zenko-core and verify WebUI…')
  const cursorStyle = chatSlot.composer_cursor_style || 'skiper106_smooth'
  const cursorSpeed = chatSlot.composer_cursor_speed || 'smooth'
  const inputAnim = chatSlot.composer_input_animation || 'skiper106_focus'
  const cursorChrome = resolveComponentChrome(chatSlot, 'composer_cursor')

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[600px]">
      <div className="flex flex-col gap-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
          <span>
            caret: <strong style={{ color: 'var(--accent)' }}>{cursorStyle}</strong> · speed: {cursorSpeed}
          </span>
          <span>motion: {inputAnim}</span>
        </div>
        <div
          className={cn(
            'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/85 transition-colors',
            inputAnim === 'skiper106_focus' && 'zenko-composer-skiper-focus',
            cursorChrome,
          )}
        >
          <SmoothCaretTextarea
            value={sample}
            onChange={(e) => setSample(e.target.value)}
            rows={2}
            placeholder="Click & type to test the smooth caret glide…"
            cursorStyle={cursorStyle}
            cursorSpeed={cursorSpeed}
            inputAnimation={inputAnim}
            className="block w-full resize-none bg-transparent px-4 py-3 text-[14.5px] leading-relaxed text-[var(--fg)] outline-none placeholder:text-[var(--muted)]/60"
          />
        </div>
        <span className="font-mono text-[10.5px] text-[var(--muted)]">
          Click inside and type or move arrow keys to experience the spring-gliding cursor live.
        </span>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnSendButtonPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const shape = (chatSlot.chatcn_send_button_shape || 'round') as 'round' | 'square'
  const effect = chatSlot.send_button_effect || 'default'
  const chrome = resolveComponentChrome(chatSlot, 'send_button')
  const wrapFx = (node: ReactNode) =>
    effect === 'libraries_metal_fx' ? (
      <LibrariesMetalFx
        preset="chromatic"
        variant={shape === 'round' ? 'circle' : 'button'}
        strength={0.9}
      >
        {node}
      </LibrariesMetalFx>
    ) : (
      node
    )

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-wrap items-center gap-6">
        <div className="flex items-center gap-2">
          {wrapFx(<SendButton status="idle" empty shape={shape} className={chrome} />)}
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Empty</span>
        </div>
        <div className="flex items-center gap-2">
          {wrapFx(<SendButton status="idle" empty={false} shape={shape} className={chrome} />)}
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Ready</span>
        </div>
        <div className="flex items-center gap-2">
          {wrapFx(<SendButton status="submitting" shape={shape} className={chrome} />)}
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Submitting</span>
        </div>
        <div className="flex items-center gap-2">
          {wrapFx(<SendButton status="streaming" shape={shape} className={chrome} />)}
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Streaming / Stop</span>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnReasoningEffortPreview({ ui }: { ui: UiCustomization }) {
  const [effort, setEffort] = useState<ZenkoReasoningEffort | null>('medium')
  const selectorStyle = ui.components.composer.thinking_selector_style || 'grid_pills'
  const chrome = resolveComponentChrome(ui.components.chat_page, 'chatcn_reasoning_effort')
  return (
    <ChatCnPreviewStage ui={ui}>
      <ThinkingDepthInlineSection
        value={effort}
        onChange={setEffort}
        selectorStyle={selectorStyle}
        innerClassName={chrome}
      />
    </ChatCnPreviewStage>
  )
}

function ChatCnThinkingLoaderPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const enabled = chatSlot.chatcn_thinking_show_loader !== false
  const style = chatSlot.chatcn_thinking_loader_style || 'matrix_scan'
  const speed = chatSlot.chatcn_thinking_loader_speed || 'normal'
  const tone = chatSlot.chatcn_thinking_loader_dot_tone || 'theme_accent'
  const isHidden = !enabled || style === 'none'

  return (
    <ChatCnPreviewStage ui={ui} key={`tl-${replayTick}`}>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
          <span>
            loader: <span style={{ color: 'var(--accent)' }}>{isHidden ? 'hidden' : style}</span>
          </span>
          <span>
            tone: {tone} · speed: {speed}
          </span>
        </div>
        <div className="flex items-center gap-3 py-2">
          {isHidden ? (
            <span className="chatcn-text-13 text-chatcn-fg-subtle">
              Loader animation disabled — thinking rows show text only.
            </span>
          ) : (
            <>
              <ThinkingLoaderGlyph chatSlot={chatSlot} />
              <span className="chatcn-text-14 text-chatcn-fg-muted">Paired with Thinking / Live State</span>
            </>
          )}
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnRunStatusPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const [phase, setPhase] = useState<AgentLivePhase>('writing')
  const startedAt = Date.now() - 3000
  const phases: readonly AgentLivePhase[] = ['thinking', 'searching', 'working', 'writing']

  return (
    <ChatCnPreviewStage ui={ui} key={`rs-${replayTick}`}>
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-1.5">
          {phases.map((p) => (
            <button
              key={p}
              type="button"
              onClick={() => setPhase(p)}
              className={cn(
                'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[11px] transition-colors',
                phase === p
                  ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--fg)]'
                  : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {AGENT_PHASE_META[p].label}
            </button>
          ))}
        </div>
        <LiveStateStatusRow
          isRunning={true}
          phase={phase}
          cycleStates={DEFAULT_AGENT_STATE_CYCLE}
          startedAt={startedAt}
          chatSlot={chatSlot}
        />
        <p className="chatcn-text-15 text-chatcn-fg">
          Springs feel natural because they <strong>carry velocity</strong>. Interrupt one
          mid-flight and it picks up right where it was.
        </p>
      </div>
    </ChatCnPreviewStage>
  )
}

export function renderChatCnStudioPreview(
  previewKey: string,
  ctx: ChatCnPreviewCtx,
): ReactNode | null {
  const { ui, replayTick = 0 } = ctx
  const chatSlot = ui.components.chat_page

  const MAP: Record<string, () => ReactNode> = {
    // ── Agent Work Flow & Canvas ─────────────────────────────────────────────
    chatcn_mode_overview: () => <ChatCnModeOverviewPreview ui={ui} replayTick={replayTick} />,
    chatcn_tree_rail: () => <ChatCnTreeRailPreview ui={ui} />,
    chatcn_worked_for: () => <ChatCnWorkedForPreview ui={ui} />,
    chatcn_worked_for_thoughts: () => {
      const groupStyle = (chatSlot.worked_for_thoughts_style || 'card') as WorkedForGroupStyle
      const chrome = resolveComponentChrome(chatSlot, 'worked_for_thoughts')
      const streamStyle = chatSlot.chatcn_reasoning_stream_style || 'transitions_reasoning'
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[620px]">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>
                box: <strong style={{ color: 'var(--accent)' }}>{groupStyle}</strong> · stream:{' '}
                <strong className="text-[var(--fg)]">{streamStyle}</strong>
              </span>
              <span>click header to fold/expand</span>
            </div>
            <WorkedForSubgroup
              slot="worked-for-thoughts"
              label="Thoughts"
              meta="48s"
              icon={Brain}
              groupStyle={groupStyle}
              chromeClass={chrome}
              defaultOpen={true}
            >
              <WorkedForThoughtsStreamBody
                text={SAMPLE_THOUGHT_VERTICAL}
                streamStyle={streamStyle}
                maxHeightPx={148}
              />
            </WorkedForSubgroup>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_worked_for_activity: () => {
      const groupStyle = (chatSlot.worked_for_activity_style || 'card') as WorkedForGroupStyle
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[620px]">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>
                box: <strong style={{ color: 'var(--accent)' }}>{groupStyle}</strong> · tools:{' '}
                <strong className="text-[var(--fg)]">{chatSlot.chatcn_tool_variant || 'inline'}</strong>
              </span>
              <span>scrollable up/down · click header to fold</span>
            </div>
            <WorkedForActivityDrawer
              tools={[...SAMPLE_TOOLS_1, ...SAMPLE_TOOLS_2]}
              chatSlot={chatSlot}
              defaultOpen={true}
              maxHeightPx={172}
            />
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_canvas_layout: () => <ChatCnCanvasLayoutPreview ui={ui} />,
    chatcn_surface_chrome: () => <ChatCnCanvasLayoutPreview ui={ui} />,

    // ── Messages & Conversation ──────────────────────────────────────────────
    chatcn_user_message: () => <ChatCnUserMessagePreview ui={ui} />,
    chatcn_agent_message: () => <ChatCnAgentMessagePreview ui={ui} />,
    chatcn_message: () => <ChatCnMessagePreview ui={ui} />,
    chatcn_agent_avatar: () => <ChatCnAgentAvatarPreview ui={ui} />,
    chatcn_user_avatar: () => <ChatCnUserAvatarPreview ui={ui} />,
    chatcn_avatars: () => <ChatCnAgentAvatarPreview ui={ui} />,
    chatcn_turn_header: () => <ChatCnTurnHeaderPreview ui={ui} />,
    chatcn_turn_meta: () => <ChatCnTurnMetaPreview ui={ui} />,
    chatcn_message_parts: () => {
      const partsChrome = resolveComponentChrome(chatSlot, 'chatcn_message_parts', {
        padIfStyled: 'p-3',
      })
      const rawReasonVar = chatSlot.chatcn_reasoning_variant || 'minimal'
      const rawToolVar = chatSlot.chatcn_tool_variant || 'inline'
      const toolVar: 'inline' | 'card' = rawToolVar === 'card' ? 'card' : 'inline'
      return (
        <ChatCnPreviewStage ui={ui}>
          <MessageParts
            className={partsChrome}
            toolVariant={toolVar}
            renderText={(text, { streaming }) => <Markdown streaming={streaming}>{text}</Markdown>}
            components={{
              reasoning: ({ part }) =>
                rawReasonVar === 'ai_elements_cot' ? (
                  <AiElementsChainOfThought
                    title="Chain of Thought"
                    durationLabel="2.0s"
                    steps={[
                      {
                        id: 'mp-cot-1',
                        label: 'Inspecting JWT verification path',
                        description: part.text,
                        status: 'complete',
                        kind: 'search',
                        badges: ['src/middleware/auth.ts'],
                      },
                    ]}
                  />
                ) : rawReasonVar === 'beui_reasoning' ? (
                  <div className="flex flex-col gap-1.5">
                    <BeuiReasoningText phrases={['Inspecting JWT verification…', 'Pinning HS256…']} />
                    <p className="text-xs text-[var(--muted)]">{part.text}</p>
                  </div>
                ) : (
                  <Reasoning
                    text={part.text}
                    state={part.state === 'streaming' ? 'streaming' : 'done'}
                    durationMs={2000}
                    variant={rawReasonVar === 'inline' || rawReasonVar === 'card' ? rawReasonVar : 'minimal'}
                    defaultOpen={rawReasonVar !== 'minimal'}
                  />
                ),
              ...(rawToolVar === 'ai_elements_tool' ||
              rawToolVar === 'beui_activity' ||
              rawToolVar === 'beui_tool_result'
                ? {
                    tool: ({ part }) => {
                      const name = part.toolName || part.type.replace(/^tool-/, '')
                      return rawToolVar === 'ai_elements_tool' ? (
                        <AiElementsTool
                          name={name}
                          state="completed"
                          input={(part.input as Record<string, unknown>) || {}}
                          output={String(part.output || '')}
                        />
                      ) : rawToolVar === 'beui_activity' ? (
                        <BeuiAgentActivity
                          status="complete"
                          duration={1}
                          defaultOpen
                          items={[
                            {
                              id: part.toolCallId,
                              type: 'tool',
                              action: name.includes('search') ? 'search' : 'read',
                              target:
                                String(
                                  (part.input as { path?: string; query?: string } | undefined)?.path ||
                                    (part.input as { query?: string } | undefined)?.query ||
                                    name,
                                ),
                            },
                          ]}
                        />
                      ) : (
                        <BeuiToolResult
                          tool={name}
                          title={name}
                          kind="custom"
                          status="success"
                          meta="0.2s"
                          defaultOpen
                        >
                          <BeuiToolResultOutput language="typescript">
                            {String(part.output || '')}
                          </BeuiToolResultOutput>
                        </BeuiToolResult>
                      )
                    },
                  }
                : {}),
            }}
            message={{
              id: 'demo-parts',
              role: 'assistant',
              parts: [
                { type: 'reasoning', text: SAMPLE_THOUGHT, state: 'done' },
                {
                  type: 'tool-read_file',
                  toolCallId: 'mp-1',
                  state: 'output-available',
                  input: { path: 'src/middleware/auth.ts' },
                  output: 'export function verifyToken(token: string) { return jwt.verify(token, SECRET) }',
                },
                {
                  type: 'tool-search_code',
                  toolCallId: 'mp-2',
                  state: 'output-available',
                  input: { query: 'jwt.verify' },
                  output: 'src/middleware/auth.ts:42  return jwt.verify(token, SECRET)',
                },
                {
                  type: 'file',
                  filename: 'auth-audit-report.md',
                  mediaType: 'text/markdown',
                  url: '#auth-audit-report',
                },
                {
                  type: 'source-url',
                  sourceId: 'rfc-7519',
                  url: 'https://datatracker.ietf.org/doc/html/rfc7519',
                  title: 'RFC 7519 — JSON Web Token (JWT)',
                },
                {
                  type: 'text',
                  text: 'Structured **Message Parts** sequence reasoning, tool invocations, generated files, sources, and Markdown prose cleanly in chronological order.',
                },
              ],
            }}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_message_actions: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <p className="chatcn-text-14 text-chatcn-fg">
            Added the composite index and trimmed the eager log join, cutting P95 latency to 140 ms.
          </p>
          <AssistantMessageFooter
            style={chatSlot.message_actions_style || 'aui_message_actions'}
            citationsStyle={chatSlot.citations_style || 'beui_citations'}
            chromeClass={resolveComponentChrome(chatSlot, 'chatcn_message_actions', {
              padIfStyled: 'px-2 py-1',
            })}
            text="Added the composite index and trimmed the eager log join, cutting P95 latency to 140 ms."
            citations={[]}
            extraActions={
              chatSlot.chatcn_show_read_aloud !== false ? (
                <ReadAloud text="Added the composite index and trimmed the eager log join, cutting P95 latency to 140 milliseconds." />
              ) : undefined
            }
            tokenMeta={
              <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                56k tok · 35k cached · $0.0044 · 12.9 s · 31m ago
              </span>
            }
            onRegenerate={() => {}}
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_message_feedback: () => {
      const fbMode = chatSlot.chatcn_feedback_mode || 'chips'
      const fbChrome = resolveComponentChrome(chatSlot, 'chatcn_message_feedback')
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-col gap-2.5">
            <span className="chatcn-text-13 text-chatcn-fg-muted">
              Feedback mode: <span className="font-mono text-[var(--accent)]">{fbMode}</span>
            </span>
            {fbMode === 'uistacks_feedback' ? (
              <UiStacksFeedback className={fbChrome} />
            ) : fbMode === 'uistacks_feedback_form' ? (
              <UiStacksChatFeedbackForm className={fbChrome} />
            ) : (
              <MessageFeedback
                reasonMode={(fbMode === 'popover' ? 'popover' : 'chips')}
                className={fbChrome}
              />
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_read_aloud: () => {
      const raVar = chatSlot.chatcn_read_aloud_variant || 'icon_button'
      const raVarCls = READ_ALOUD_VARIANT_CLASS[raVar] || ''
      const raChrome = resolveComponentChrome(chatSlot, 'chatcn_read_aloud')
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex items-center justify-between gap-3">
            <span className="chatcn-text-13 text-chatcn-fg-muted">
              Click to play via native Web Speech API ({raVar})
            </span>
            <span
              data-slot="read-aloud-wrap"
              data-read-aloud-variant={raVar}
              className={cn('inline-flex items-center gap-1', raVarCls)}
            >
              {raVar === 'waveform_mini' ? (
                <span aria-hidden="true" className="inline-flex h-3 items-end gap-[2px]">
                  <span className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]" />
                  <span
                    className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                    style={{ animationDelay: '180ms' }}
                  />
                  <span
                    className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                    style={{ animationDelay: '360ms' }}
                  />
                </span>
              ) : null}
              <ReadAloud
                text="Zenko is running smoothly with your active global theme."
                className={raChrome}
              />
              {raVar === 'pill_player' || raVar === 'minimal_label' ? (
                <span className="pr-0.5 text-[11px] text-[var(--muted)]">Listen</span>
              ) : null}
            </span>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_scroll_to_bottom: () => {
      const scrollerChrome = resolveComponentChrome(chatSlot, 'scroller')
      if (chatSlot.scroller_style === 'aui_conversation_map') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <AuiConversationMap
              className={scrollerChrome}
              activeId="t3"
              nodes={[
                { id: 't1', role: 'user', label: 'Audit per-component chrome keys', detail: '12:04' },
                { id: 't2', role: 'tools', label: 'Read 4 files · ran studio_schema tests', detail: '3.2s' },
                { id: 't3', role: 'assistant', label: 'Fixed table frame & sources trigger chrome', detail: 'Now' },
              ]}
            />
          </ChatCnPreviewStage>
        )
      }
      if (chatSlot.scroller_style === 'beui_scroller') {
        return (
          <ChatCnPreviewStage ui={ui}>
            <BeuiMessageScroller
              followOutput={true}
              className={cn(
                'h-36 rounded-lg border border-[var(--border)] bg-[var(--surface)]/60 p-3',
                scrollerChrome,
              )}
            >
              <div className="flex flex-col gap-3 text-xs text-[var(--muted)]">
                <p>Turn 1 · Inspect workspace crates &amp; schema bindings.</p>
                <p>Turn 2 · Verified zero duplicate thinking indicators across modes.</p>
                <p>Turn 3 · Wired BeUI MessageScroller with follow-output &amp; spring jump pill.</p>
                <p>Turn 4 · Scroll up inside this frame to preview the floating jump-to-latest control.</p>
              </div>
            </BeuiMessageScroller>
          </ChatCnPreviewStage>
        )
      }
      return (
        <ChatCnPreviewStage ui={ui}>
          <Conversation className="relative h-24 rounded-chatcn-md bg-chatcn-surface/50">
            <div className="flex h-full items-center justify-center chatcn-text-12 text-chatcn-fg-subtle">
              Scrolled up in conversation
            </div>
            <ScrollToBottom visible showUnread className={scrollerChrome} />
          </Conversation>
        </ChatCnPreviewStage>
      )
    },
    chatcn_conversation_divider: () => {
      const divStyle = chatSlot.divider_style || 'classic_line'
      const divChrome = resolveComponentChrome(chatSlot, 'chatcn_conversation_divider', {
        padIfStyled: 'px-2.5 py-1',
      })
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-col gap-5">
            <ZenkoConversationDivider label="Today" style={divStyle} chromeClass={divChrome} />
            <ZenkoConversationDivider
              label="New messages"
              style={divStyle}
              chromeClass={divChrome}
            />
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_checkpoint: () => {
      const cpVariant = chatSlot.chatcn_checkpoint_variant || 'chatcn'
      const cpChrome = resolveComponentChrome(chatSlot, 'chatcn_checkpoint', { padIfStyled: 'px-2.5 py-1.5' })
      return (
        <ChatCnPreviewStage ui={ui}>
          {cpVariant === 'compact_button' ? (
            <div className="flex items-center justify-between gap-3">
              <span className="chatcn-text-13 text-chatcn-fg-muted">
                Compact rewind trigger inside the turn action strip
              </span>
              <button
                type="button"
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]',
                  cpChrome,
                )}
              >
                <RotateCcw className="size-3.5 text-[var(--accent)]" />
                <span>Rewind · 2 files</span>
              </button>
            </div>
          ) : cpVariant === 'uistacks_restore_points' ? (
            <UiStacksRestorePoints
              checkpoints={[
                {
                  id: 'cp-1',
                  session_id: 'demo',
                  turn_id: 'turn-1',
                  event_id: 'ev-1',
                  workspace_dir: '/workspace/zenko',
                  backend: 'shadow_git',
                  pre_ref: 'a1b2c3d',
                  post_ref: 'e4f5g6h',
                  trigger_tool: 'edit_file',
                  label: 'Before refactoring ChatStream',
                  changed_files: [
                    'webui/src/components/chat/ChatStream.tsx',
                    'webui/src/components/chat/PromptComposer.tsx',
                  ],
                  is_safety_backup: false,
                  created_at: new Date(Date.now() - 120_000).toISOString(),
                },
              ]}
              rewindMode="code_and_conversation"
              onRewindModeChange={() => {}}
              overwriteManual={false}
              onOverwriteManualChange={() => {}}
              onRewind={() => {}}
              className={cpChrome}
            />
          ) : cpVariant === 'ai_elements_checkpoint' ? (
            <AiElementsCheckpoint
              label="Before refactoring ChatStream"
              time="2m ago"
              onRestore={() => {}}
              className={cpChrome}
            />
          ) : (
            <Checkpoint
              label="Before refactoring ChatStream"
              time="2m ago"
              messages={4}
              files={[
                { path: 'webui/src/components/chat/ChatStream.tsx', additions: 142, deletions: 48 },
                { path: 'webui/src/components/chat/PromptComposer.tsx', additions: 34, deletions: 12 },
              ]}
              onRestore={() => {}}
              className={cpChrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_empty_state: () => {
      const esChrome = resolveComponentChrome(chatSlot, 'chatcn_empty_state', { padIfStyled: 'p-4' })
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
          <EmptyState
            title="What are we building?"
            description="Ask Zenko anything — code, debug, research, or orchestrate tasks."
            align={(chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'}
            className={cn('min-h-0 py-8', esChrome)}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_suggestions: () => {
      const sugVar = chatSlot.chatcn_suggestions_variant || 'chips'
      const sugChrome = resolveComponentChrome(chatSlot, 'chatcn_suggestions', { padIfStyled: 'p-2.5' })
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
          <div className={sugChrome}>
            {sugVar === 'ai_elements_suggestions' ? (
              <AiElementsSuggestions
                className="justify-center"
                items={[
                  'Inspect this workspace',
                  'Check git status & diff',
                  'Audit startup RAM usage',
                ]}
              />
            ) : (
              <Suggestions
                variant={(sugVar === 'rows' || sugVar === 'cards' ? sugVar : 'chips')}
              >
                <Suggestion icon={<FolderSearch className="size-3.5" />} value="Inspect workspace">
                  Inspect this workspace
                </Suggestion>
                <Suggestion icon={<Terminal className="size-3.5" />} value="Check git diff">
                  Check git status &amp; diff
                </Suggestion>
              </Suggestions>
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    uistacks_chat_search: () => (
      <ChatCnPreviewStage ui={ui}>
        <UiStacksChatSearch
          totalMatches={5}
          variant={(chatSlot.uistacks_chat_search_variant || 'floating') as 'floating' | 'inline_bar'}
          className={resolveComponentChrome(chatSlot, 'uistacks_chat_search')}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_scrollbar: () => {
      const sbStyle = chatSlot.chat_scrollbar_style || 'accent_thin'
      const sbWidth = Math.max(2, Math.min(12, Math.round(Number(chatSlot.chat_scrollbar_width_px ?? 4))))
      const sbInd = chatSlot.chat_scroll_indicator || 'none'
      const sbChrome = resolveComponentChrome(chatSlot, 'chatcn_scrollbar')
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
              <span>
                chat scrollbar: <strong className="text-[var(--fg)]">{sbStyle}</strong> ·{' '}
                <strong style={{ color: 'var(--accent)' }}>{sbWidth}px</strong>
              </span>
              <span>effect: {sbInd}</span>
            </div>
            <div
              data-slot="chatcn-scrollbar-preview"
              data-chat-scrollbar={sbStyle}
              className={cn(
                'relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/75',
                sbChrome,
              )}
              style={{ ['--chat-scrollbar-size' as string]: `${sbWidth}px` }}
            >
              {sbInd === 'heroui_scroll_shadow' ? (
                <HeroScrollShadow
                  size={40}
                  className="zenko-chat-scroll max-h-36 p-4 pr-5 text-[12.5px] leading-relaxed text-[var(--fg)]/88"
                >
                  <p className="mb-2.5">
                    <strong>HeroUI v3 ScrollShadow</strong> — dynamic top &amp; bottom CSS linear-gradient masks auto-toggle via <code>data-top-scroll</code>, <code>data-bottom-scroll</code>, and <code>data-top-bottom-scroll</code>.
                  </p>
                  <p className="mb-2.5 text-[var(--muted)]">
                    Works over any transparent or textured chat canvas without hardcoded background-color fade overlays.
                  </p>
                  <p className="mb-2.5 text-[var(--muted)]">
                    Independent {sbWidth}px Chat Page scrollbar thumb ({sbStyle} tone).
                  </p>
                  <p className="font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
                    heroui ScrollShadow active · {sbWidth}px thumb
                  </p>
                </HeroScrollShadow>
              ) : (
                <CompactScrollArea
                  autoHeight
                  smooth={ui.motion.smooth_scroll !== false}
                  viewportClassName="zenko-chat-scroll max-h-36 p-4 pr-5 text-[12.5px] leading-relaxed text-[var(--fg)]/88"
                >
                  <p className="mb-2.5">
                    Independent <strong>Chat Page scrollbar</strong> ({sbWidth}px wide, {sbStyle} tone) — separated from workspace Foundations so your chat stream has full styling freedom.
                  </p>
                  <p className="mb-2.5 text-[var(--muted)]">
                    Applies directly to the main conversation stream plus Vertical Streaming scrollable thinking and tool call panes.
                  </p>
                  <p className="mb-2.5 text-[var(--muted)]">
                    Adjust the width slider between 2px ultra-thin and 12px tactile drag handles.
                  </p>
                  <p className="font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
                    scroll viewport ready · {sbWidth}px thumb
                  </p>
                </CompactScrollArea>
              )}
              {sbInd !== 'none' &&
              sbInd !== 'beui_smooth_scroll' &&
              sbInd !== 'beui_scroll_reveal' &&
              sbInd !== 'heroui_scroll_shadow' ? (
                <ScrollEffectsOverlay
                  metrics={{ overflow: true, progress: 0.45, atTop: false, atBottom: false }}
                  scrolling={true}
                  modeOverride={sbInd}
                />
              ) : null}
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_tooltips: () => {
      const tipStyle = chatSlot.chat_tooltip_style || 'accent_edge'
      const tipShape = chatSlot.chat_tooltip_shape || 'pill'
      const tipMotion = chatSlot.chat_tooltip_motion || 'spring'
      const hintsOn = chatSlot.chat_show_hover_hints !== false
      const tipChrome = resolveComponentChrome(chatSlot, 'chatcn_tooltips')
      const shapeCls =
        tipShape === 'sharp' ? 'rounded-[4px]' : tipShape === 'rounded' ? 'rounded-lg' : 'rounded-full'
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[540px]">
          <div
            data-slot="chatcn-tooltips-preview"
            data-chat-tooltip-style={tipStyle}
            data-chat-tooltip-shape={tipShape}
            data-chat-tooltip-motion={tipMotion}
            className="flex flex-col items-center gap-3 py-2"
          >
            <div className="flex flex-wrap items-center justify-center gap-2.5">
              <span
                className={cn(
                  'inline-flex items-center gap-1.5 border px-3 py-1 font-mono text-[11px] shadow-md',
                  shapeCls,
                  tipStyle === 'solid_ink'
                    ? 'border-transparent bg-[var(--fg)] text-[var(--bg)]'
                    : tipStyle === 'minimal_mono'
                      ? 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]'
                      : tipStyle === 'soft_card'
                        ? 'border-[var(--border)] bg-[var(--card)] text-[var(--fg)]'
                        : 'border-[var(--accent)]/45 bg-[var(--surface)] text-[var(--fg)]',
                  !hintsOn && 'opacity-40 line-through',
                  tipChrome,
                )}
              >
                <span>186,811 tokens · 130k cached · $0.012</span>
              </span>
            </div>
            <div className="flex items-center gap-2">
              <ZenkoTooltip label="Copy markdown response" side="top" disabled={!hintsOn}>
                <button
                  type="button"
                  className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--muted)] hover:text-[var(--fg)]"
                >
                  Hover for hint
                </button>
              </ZenkoTooltip>
              <span className="font-mono text-[10.5px] text-[var(--muted)]">
                {hintsOn ? `${tipStyle} · ${tipShape} · ${tipMotion}` : 'hints disabled'}
              </span>
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    composer_rim_loader: () => {
      const style = chatSlot.composer_loader_style || 'none'
      const tone = chatSlot.composer_loader_color_tone || 'theme_accent'
      const speed = chatSlot.composer_loader_speed || 'normal'
      const strength = Math.round(Number(chatSlot.composer_loader_strength ?? 0.75) * 100)
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
              <span>
                style: <strong className="text-[var(--fg)]">{style}</strong> · tone:{' '}
                <strong style={{ color: 'var(--accent)' }}>{tone}</strong>
              </span>
              <span>
                speed: {speed} · intensity: {strength}% · gradient:{' '}
                {chatSlot.composer_loader_gradient !== false ? 'on' : 'off'} · glow:{' '}
                {chatSlot.composer_loader_glow !== false ? 'on' : 'off'}
              </span>
            </div>
            <ComposerRimLoader
              chatSlot={chatSlot}
              active={true}
              themeMode={ui.mode === 'light' ? 'light' : 'dark'}
              radius={18}
            >
              <div
                className={cn(
                  'flex flex-col gap-2 rounded-[18px] border border-[var(--border)] bg-[var(--surface)] px-4 py-3',
                  style === 'boardui_composer_loader' && 'bg-transparent',
                )}
              >
                <div className="flex items-center justify-between text-[13px] text-[var(--muted)]">
                  <span>Ask Zenko anything while the active rim runs…</span>
                  <span className="inline-flex items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--primary-fg)]">
                    Working
                  </span>
                </div>
                <div className="flex items-center gap-2 font-mono text-[10.5px] text-[var(--muted)]/80">
                  <span>Claude Sonnet 4.6</span>
                  <span>·</span>
                  <span>Balanced</span>
                  <span>·</span>
                  <span>42% context</span>
                </div>
              </div>
            </ComposerRimLoader>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_link_hover: () => {
      const linkStyle = chatSlot.link_hover_style || 'zenko_underline'
      const linkChrome = resolveComponentChrome(chatSlot, 'chatcn_link_hover', {
        padIfStyled: 'px-3 py-2',
      })
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
          <div
            data-slot="chatcn-link-hover-preview"
            data-link-hover={linkStyle}
            className={cn('flex flex-col gap-2 text-[14px] leading-relaxed text-[var(--fg)]', linkChrome)}
          >
            <p>
              Inspect the{' '}
              <a
                href="#architecture"
                onClick={(e) => e.preventDefault()}
                data-link-hover={linkStyle}
                className={cn(
                  'underline decoration-1 underline-offset-[0.22em] transition-colors hover:text-[var(--accent)]',
                  `zenko-link-${linkStyle}`,
                )}
              >
                Zenko Architecture Guide
              </a>{' '}
              or read{' '}
              <a
                href="#rfc7519"
                onClick={(e) => e.preventDefault()}
                data-link-hover={linkStyle}
                className={cn(
                  'underline decoration-1 underline-offset-[0.22em] transition-colors hover:text-[var(--accent)]',
                  `zenko-link-${linkStyle}`,
                )}
              >
                RFC 7519 JWT Spec
              </a>{' '}
              inside Chat Page markdown replies.
            </p>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              chat link hover: {linkStyle}
            </span>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_checkbox: () => {
      const cbStyle = chatSlot.chat_checkbox_style || 'beui_checkbox'
      const cbChrome = resolveComponentChrome(chatSlot, 'chatcn_checkbox', {
        padIfStyled: 'p-3',
      })
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[520px]">
          <div
            data-slot="chatcn-checkbox-preview"
            data-checkbox-style={cbStyle}
            className={cn('flex flex-col gap-1', cbChrome)}
          >
            <Markdown checkboxStyle={cbStyle}>
              {`- [x] Stream thinking & latest tool calls vertically\n- [x] Render Markdown tables using selected table kit\n- [ ] Verify independent chat primitives`}
            </Markdown>
          </div>
        </ChatCnPreviewStage>
      )
    },

    // ── Composer & Controls ──────────────────────────────────────────────────
    chatcn_prompt_input: () => <ChatCnPromptInputPreview ctx={ctx} />,
    chatcn_composer_cursor: () => <ChatCnComposerCursorPreview ui={ui} />,
    prompt_attach_btn: () => <PromptAttachPreview ui={ui} />,
    prompt_model_picker: () => <PromptModelPickerPreview ctx={ctx} />,
    prompt_permission_mode: () => <PromptPermissionPreview ui={ui} />,
    prompt_zmode: () => <PromptZModePreview ctx={ctx} />,
    prompt_menu_panel: () => <PromptMenuPanelPreview ui={ui} replayTick={replayTick} />,
    chatcn_mention_menu: () => <ChatCnMentionMenuPreview ui={ui} replayTick={replayTick} />,
    chatcn_slash_menu: () => <ChatCnSlashMenuPreview ui={ui} replayTick={replayTick} />,
    chatcn_mode_switcher: () => <ChatCnModeSwitcherPreview ui={ui} />,
    chatcn_send_button: () => <ChatCnSendButtonPreview ui={ui} />,
    chatcn_reasoning_effort: () => <ChatCnReasoningEffortPreview ui={ui} />,
    chatcn_context_meter: () => {
      const meterChrome = resolveComponentChrome(chatSlot, 'context_meter')
      const menuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
      const menuStyle = (chatSlot.context_meter_menu_style || 'detailed_breakdown') as
        | 'detailed_breakdown'
        | 'compact_bars'
        | 'minimal_summary'
      const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
      const variant = chatSlot.chatcn_context_meter_variant || 'ring'
      const sampleSegments = [
        { key: 'system', label: 'System (KV frozen)', tokens: 14_200 },
        { key: 'memory', label: 'Memory & Skills', tokens: 12_800 },
        { key: 'tools', label: 'Tools', tokens: 9_400 },
        { key: 'messages', label: 'History', tokens: 32_000 },
      ]
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-wrap items-center justify-between gap-4">
            <span className="chatcn-text-13 text-chatcn-fg-muted">
              Click gauge to open the independently styled Context Meter Menu
            </span>
            {variant === 'aui_context_display' ? (
              <AuiContextDisplay
                used={68_400}
                limit={200_000}
                model={ctx.activeModel || 'claude-sonnet-4-6'}
                segments={sampleSegments}
                menuAnimation={menuAnim}
                className={meterChrome}
                panelClassName={menuChrome}
              />
            ) : variant === 'beui_pro_context_meter' ? (
              <Popover>
                <PopoverTrigger asChild>
                  <button type="button" className="inline-flex cursor-pointer border-0 bg-transparent p-0 outline-none">
                    <BeuiProContextMeter
                      used={68_400}
                      limit={200_000}
                      segments={sampleSegments.map((s) => ({
                        id: s.key,
                        label: s.label,
                        tokens: s.tokens,
                      }))}
                      className={meterChrome}
                    />
                  </button>
                </PopoverTrigger>
                <PopoverContent
                  side="bottom"
                  align="end"
                  data-composer-menu-anim={menuAnim}
                  className={cn('w-72 p-0', menuChrome)}
                >
                  <ContextMeterMenuBody
                    limit={200_000}
                    used={68_400}
                    segments={sampleSegments}
                    model={ctx.activeModel || 'claude-sonnet-4-6'}
                    menuStyle={menuStyle}
                  />
                </PopoverContent>
              </Popover>
            ) : variant === 'uiarc_usage_meter' ? (
              <Popover>
                <PopoverTrigger asChild>
                  <button
                    type="button"
                    className={cn(
                      'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55',
                      meterChrome,
                    )}
                  >
                    <span className="size-2 rounded-full bg-[var(--accent)]" />
                    <span className="tabular-nums">34%</span>
                    <span className="text-[var(--muted)]">68.4k/200k</span>
                  </button>
                </PopoverTrigger>
                <PopoverContent
                  side="bottom"
                  align="end"
                  data-composer-menu-anim={menuAnim}
                  className={cn('w-80 p-0', menuChrome)}
                >
                  <UiArcUsageMeter
                    compact
                    title="Context Window"
                    primaryValue="34%"
                    primaryCaption={ctx.activeModel || 'claude-sonnet-4-6'}
                    primaryPct={34}
                    segments={sampleSegments.map((s) => ({
                      id: s.key,
                      label: s.label,
                      valueLabel: `${(s.tokens / 1000).toFixed(1)}k`,
                      pct: Math.round((s.tokens / 200_000) * 100),
                    }))}
                  />
                </PopoverContent>
              </Popover>
            ) : variant === 'smoothui_meter' ? (
              <Popover>
                <PopoverTrigger asChild>
                  <div className="inline-flex items-center">
                    <SmoothUiContextMeter
                      used={68_400}
                      limit={200_000}
                      chrome="bordered_filled"
                      className={meterChrome}
                    />
                  </div>
                </PopoverTrigger>
                <PopoverContent
                  side="bottom"
                  align="end"
                  data-composer-menu-anim={menuAnim}
                  className={cn('w-72 p-0', menuChrome)}
                >
                  <ContextMeterMenuBody
                    limit={200_000}
                    used={68_400}
                    segments={sampleSegments}
                    model={ctx.activeModel || 'claude-sonnet-4-6'}
                    menuStyle={menuStyle}
                  />
                </PopoverContent>
              </Popover>
            ) : variant === 'kokonut_meter' ? (
              <KokonutContextMeter
                compact
                chrome="bordered_filled"
                limit={200_000}
                model={ctx.activeModel || 'claude-sonnet-4-6'}
                className={meterChrome}
                panelClassName={menuChrome}
                segments={sampleSegments.map((s) => ({
                  id: s.key,
                  label: s.label,
                  tokens: s.tokens,
                }))}
              />
            ) : variant === 'uistacks_meter' ? (
              <Popover>
                <PopoverTrigger asChild>
                  <button type="button" className="inline-flex cursor-pointer border-0 bg-transparent p-0 outline-none">
                    <UiStacksContextMeter used={68_400} limit={200_000} className={meterChrome} />
                  </button>
                </PopoverTrigger>
                <PopoverContent
                  side="bottom"
                  align="end"
                  data-composer-menu-anim={menuAnim}
                  className={cn('w-72 p-0', menuChrome)}
                >
                  <ContextMeterMenuBody
                    limit={200_000}
                    used={68_400}
                    segments={sampleSegments}
                    model={ctx.activeModel || 'claude-sonnet-4-6'}
                    menuStyle={menuStyle}
                  />
                </PopoverContent>
              </Popover>
            ) : variant === 'beui_meter' ? (
              <BeuiContextMeter
                limit={200_000}
                segments={sampleSegments}
                className={meterChrome}
                panelClassName={menuChrome}
              />
            ) : variant === 'ai_elements_context' ? (
              <AiElementsContext
                usedTokens={68_400}
                maxTokens={200_000}
                model={ctx.activeModel || 'claude-sonnet-4-6'}
                className={meterChrome}
                panelClassName={menuChrome}
                segments={sampleSegments}
              />
            ) : (
              <ContextMeter
                limit={200_000}
                used={68_400}
                variant={variant === 'bar' ? 'bar' : 'ring'}
                model={ctx.activeModel || 'claude-sonnet-4-6'}
                className={meterChrome}
                panelClassName={menuChrome}
                menuStyle={menuStyle}
                menuAnimation={menuAnim}
                breakdown={sampleSegments}
              />
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_context_meter_menu: () => {
      const menuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
      const menuStyle = (chatSlot.context_meter_menu_style || 'detailed_breakdown') as
        | 'detailed_breakdown'
        | 'compact_bars'
        | 'minimal_summary'
      const menuAnim = chatSlot.composer_menu_animation || 'transitions_dropdown'
      return (
        <ChatCnPreviewStage ui={ui} key={`cmm-${menuStyle}-${menuAnim}-${replayTick}`}>
          <div className="flex justify-center">
            <div
              data-composer-menu-anim={menuAnim}
              className={cn(
                'w-full max-w-[300px] overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] shadow-xl',
                menuChrome,
              )}
            >
              <ContextMeterMenuBody
                limit={200_000}
                used={68_400}
                model={ctx.activeModel || 'claude-sonnet-4-6'}
                menuStyle={menuStyle}
                segments={[
                  { key: 'system', label: 'System (KV frozen)', tokens: 14_200 },
                  { key: 'memory', label: 'Memory & Skills', tokens: 12_800 },
                  { key: 'tools', label: 'Tools', tokens: 9_400 },
                  { key: 'messages', label: 'History', tokens: 32_000 },
                ]}
              />
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_inline_chip: () => {
      const chipChrome = resolveComponentChrome(chatSlot, 'inline_chip')
      const chipStyle = chatSlot.inline_chip_style || 'chatcn'
      return (
        <ChatCnPreviewStage ui={ui}>
          <div className="flex flex-wrap items-center gap-2">
            {chipStyle === 'boardui_chip' ? (
              <>
                <BoardUiChip label="@workspace" icon={<FolderSearch className="size-3.5" />} selected className={chipChrome} onRemove={() => {}} />
                <BoardUiChip label="@memories" tone="accent" className={chipChrome} onRemove={() => {}} />
                <BoardUiChip label="@skills" icon={<Terminal className="size-3.5" />} className={chipChrome} onRemove={() => {}} />
                <BoardUiChip label="ChatStream.tsx" tone="subtle" className={chipChrome} onRemove={() => {}} />
              </>
            ) : (
              <>
                <InlineChip kind="folder" label="@workspace" className={chipChrome} onRemove={() => {}} />
                <InlineChip kind="symbol" label="@memories" className={chipChrome} onRemove={() => {}} />
                <InlineChip kind="command" label="@skills" className={chipChrome} onRemove={() => {}} />
                <InlineChip kind="file" label="ChatStream.tsx" className={chipChrome} onRemove={() => {}} />
              </>
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    uistacks_connectors_strip: () => (
      <ChatCnPreviewStage ui={ui}>
        <UiStacksConnectorsStrip
          variant={(chatSlot.uistacks_connectors_variant || 'uistacks_strip') as 'uistacks_strip' | 'compact_dots' | 'minimal_count' | 'hidden'}
          className={resolveComponentChrome(chatSlot, 'uistacks_connectors_strip')}
          connectors={[
            { id: 'c1', label: 'ZSearch', kind: 'search', active: true, detail: 'Zero-key web cascade' },
            { id: 'c2', label: 'ZBrowser', kind: 'browser', active: true, detail: 'Native browser engine' },
            { id: 'c3', label: 'MCP Pool', kind: 'mcp', active: true, detail: '3 active servers' },
            { id: 'c4', label: 'Telegram', kind: 'telegram', active: false, detail: 'Gateway offline' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    uistacks_prompt_attachments: () => (
      <ChatCnPreviewStage ui={ui}>
        <UiStacksPromptAttachments
          styleVariant={
            (chatSlot.uistacks_prompt_attachments_style || 'strip') as 'strip' | 'compact'
          }
          className={resolveComponentChrome(chatSlot, 'uistacks_prompt_attachments')}
          onAdd={() => {}}
          onRemove={() => {}}
          items={[
            { id: 'a1', name: 'ChatStream.tsx', kind: 'code', size: '44 KB', meta: 'TypeScript' },
            { id: 'a2', name: 'auth-diff.patch', kind: 'diff', size: '2.1 KB', meta: '+42 −11' },
            { id: 'a3', name: 'architecture.png', kind: 'image', size: '184 KB', meta: 'PNG' },
          ]}
        />
      </ChatCnPreviewStage>
    ),
    uistacks_mention_prompt: () => (
      <ChatCnPreviewStage ui={ui}>
        <UiStacksMentionPrompt
          styleVariant={
            (chatSlot.uistacks_mention_prompt_style || 'pills') as 'pills' | 'inline_menu'
          }
          className={resolveComponentChrome(chatSlot, 'uistacks_mention_prompt')}
        />
      </ChatCnPreviewStage>
    ),

    // ── Live Activity & Reasoning ────────────────────────────────────────────
    chatcn_thinking_indicator: () => (
      <ChatCnPreviewStage ui={ui} key={`ti-${replayTick}`}>
        <ThinkingAnimationRow
          label="Thinking"
          startedAt={Date.now() - 2000}
          chatSlot={chatSlot}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_thinking_loader: () => <ChatCnThinkingLoaderPreview ui={ui} replayTick={replayTick} />,
    chatcn_streaming_caret: () => {
      const enabled = chatSlot.chatcn_streaming_caret !== false
      const caretStyle = chatSlot.chatcn_streaming_caret_style || 'pulse_dot'
      return (
        <ChatCnPreviewStage ui={ui}>
          <div
            data-slot="streaming-caret-preview"
            data-caret-style={caretStyle}
            className={cn(
              'flex flex-col gap-2.5 chatcn-text-14 text-chatcn-fg',
              resolveComponentChrome(chatSlot, 'chatcn_streaming_caret', { padIfStyled: 'px-3 py-2' }),
            )}
          >
            <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
              <span>
                caret style: <strong style={{ color: 'var(--accent)' }}>{enabled ? caretStyle : 'disabled'}</strong>
              </span>
              <span>trailing live streamed prose</span>
            </div>
            <p className="leading-relaxed">
              Streaming verified patch to{' '}
              <code className="rounded bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[12px]">
                crates/zenko-core/src/ui.rs
              </code>
              {enabled ? (
                <span
                  aria-hidden="true"
                  data-slot="preview-stream-caret"
                  data-caret-style={caretStyle}
                  className="zenko-stream-caret"
                />
              ) : null}
            </p>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_reasoning_stream: () => {
      const streamStyle = chatSlot.chatcn_reasoning_stream_style || 'transitions_reasoning'
      const streamChrome = resolveComponentChrome(chatSlot, 'reasoning_stream', {
        padIfStyled: 'px-3 py-2',
      })
      return (
        <ChatCnPreviewStage ui={ui} key={`rs-stream-${streamStyle}-${replayTick}`}>
          <div
            data-slot="reasoning-stream-preview"
            data-reasoning-stream-style={streamStyle}
            className="flex flex-col gap-2"
          >
            <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>
                stream: <strong style={{ color: 'var(--accent)' }}>{streamStyle}</strong>
              </span>
              <span>5-line auto-scroll · user scrollable</span>
            </div>
            {streamStyle === 'beui_agent_activity' ? (
              <BeuiAgentActivity
                items={SAMPLE_THOUGHT_VERTICAL.split('\n').map((line, i) => ({
                  id: `rs-${i}`,
                  type: 'text' as const,
                  content: line,
                }))}
                contentType="text"
                status="working"
                duration={2}
                defaultOpen={true}
                collapseOnComplete={false}
                maxHeight={104}
                className={streamChrome}
              />
            ) : streamStyle === 'aicss_thinking_reasoning' ? (
              <AiCssThinkingReasoning
                title="Thinking"
                content={SAMPLE_THOUGHT_VERTICAL}
                durationLabel="2.2s"
                streaming={true}
                scrollable={true}
                maxHeightPx={104}
                defaultOpen={true}
                className={streamChrome}
              />
            ) : streamStyle === 'accent_rail_scroll' ? (
              <div className={cn('flex flex-col gap-1.5', streamChrome)}>
                <div className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--fg)]">
                  <span className="inline-block size-2 rounded-full bg-[var(--accent)] animate-pulse" />
                  <span>Thinking</span>
                  <span className="font-mono text-[11px] text-[var(--muted)]">2.2s</span>
                </div>
                <div
                  data-visible-lines="5"
                  className="zenko-chat-scroll max-h-[104px] overflow-y-auto border-l-2 border-[var(--accent)]/70 pl-3 text-[12px] leading-[1.6] whitespace-pre-wrap text-[var(--muted)]"
                  style={{
                    maskImage:
                      'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
                    WebkitMaskImage:
                      'linear-gradient(to bottom, transparent 0px, black 14px, black calc(100% - 10px), transparent 100%)',
                  }}
                >
                  {SAMPLE_THOUGHT_VERTICAL}
                </div>
              </div>
            ) : streamStyle === 'terminal_monologue' ? (
              <div
                className={cn(
                  'rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85 px-3 py-2 font-mono text-[11.5px] leading-[1.6] text-[var(--muted)]',
                  streamChrome,
                )}
              >
                <div className="mb-1 flex items-center justify-between text-[10px] uppercase tracking-wider">
                  <span className="text-[var(--accent)]">$ thought stream</span>
                  <span>2.2s</span>
                </div>
                <div
                  data-visible-lines="5"
                  className="zenko-chat-scroll max-h-[104px] overflow-y-auto whitespace-pre-wrap"
                >
                  {SAMPLE_THOUGHT_VERTICAL}
                </div>
              </div>
            ) : (
              <TransitionsReasoningStream
                text={SAMPLE_THOUGHT_VERTICAL}
                streaming={true}
                title="Thinking"
                durationLabel="2.2s"
                height={104}
                defaultOpen={true}
                className={streamChrome}
              />
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_reasoning: () => {
      const rawVar = chatSlot.chatcn_reasoning_variant || 'minimal'
      const chrome = resolveComponentChrome(chatSlot, 'reasoning', { padIfStyled: 'px-3 py-2' })
      return (
        <ChatCnPreviewStage ui={ui} key={`r-${replayTick}`}>
          {rawVar === 'accent_rail_scroll' ? (
            <div
              data-reasoning-variant="accent_rail_scroll"
              className={cn('flex flex-col gap-1.5', chrome)}
            >
              <div className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--fg)]">
                <span className="inline-block size-2 rounded-full bg-[var(--accent)]" />
                <span>Thought process</span>
                <span className="font-mono text-[11px] text-[var(--muted)]">2.0s</span>
              </div>
              <div className="zenko-chat-scroll max-h-32 overflow-y-auto border-l-2 border-[var(--accent)]/70 pl-3 text-[12.5px] leading-relaxed text-[var(--muted)] whitespace-pre-wrap">
                {SAMPLE_THOUGHT}
              </div>
            </div>
          ) : rawVar === 'terminal_monologue' ? (
            <div
              data-reasoning-variant="terminal_monologue"
              className={cn(
                'rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85 px-3 py-2 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]',
                chrome,
              )}
            >
              <div className="mb-1 flex items-center justify-between text-[10px] uppercase tracking-wider">
                <span className="text-[var(--accent)]">$ thought</span>
                <span>2.0s</span>
              </div>
              <div className="whitespace-pre-wrap">{SAMPLE_THOUGHT}</div>
            </div>
          ) : rawVar === 'aicss_thinking_reasoning' ? (
            <AiCssThinkingReasoning
              title="Thought process"
              content={SAMPLE_THOUGHT}
              durationLabel="2.0s"
              streaming={false}
              defaultOpen
              className={chrome}
            />
          ) : rawVar === 'kobra_reasoning' ? (
            <KobraReasoningSteps
              thinking={SAMPLE_THOUGHT}
              durationLabel="2.0s"
              defaultOpen
              className={chrome}
            />
          ) : rawVar === 'transitions_reasoning' ? (
            <TransitionsReasoningStream
              text={SAMPLE_THOUGHT}
              streaming={true}
              title="Thinking"
              durationLabel="2.0s"
              defaultOpen
              className={chrome}
            />
          ) : rawVar === 'beautifului_thinking_state' ? (
            <BeautifulUiThinkingState
              mode="reasoning"
              label="Thought process"
              durationLabel="2.0s"
              streaming={false}
              defaultOpen
              rows={[
                { primary: 'Checking src/middleware/auth.ts for JWT algorithm pinning' },
                { primary: 'Confirmed missing algorithms allowlist in jwt.verify()' },
                { primary: 'Preparing minimal HS256 patch & regression unit tests' },
              ]}
              className={chrome}
            />
          ) : rawVar === 'aimran_stretchtext' ? (
            <Stretchtext
              className={chrome}
              kicker="Tap the underlined reasoning"
              segments={[
                { kind: 'text', text: 'Checked ' },
                { kind: 'expand', id: 'jwt', trigger: 'JWT verification', detail: SAMPLE_THOUGHT },
                { kind: 'text', text: ' before pinning HS256.' },
              ]}
            />
          ) : rawVar === 'kokonut_reasoning' ? (
            <KokonutReasoning
              title="Thought process"
              content={SAMPLE_THOUGHT}
              durationLabel="2.0s"
              defaultOpen
              className={chrome}
            />
          ) : rawVar === 'ai_elements_cot' ? (
            <AiElementsChainOfThought
              title="Chain of Thought"
              durationLabel="2.0s"
              className={chrome}
              steps={[
                {
                  id: 'cot-1',
                  label: 'Inspecting JWT verification path',
                  description: SAMPLE_THOUGHT,
                  status: 'complete',
                  kind: 'search',
                  badges: ['src/middleware/auth.ts', 'RFC 7519'],
                },
                {
                  id: 'cot-2',
                  label: 'Pinning HS256 algorithm allowlist and validating regression suite',
                  status: 'active',
                  kind: 'thought',
                },
              ]}
            />
          ) : rawVar === 'beui_agent_activity' ? (
            <BeuiAgentActivity
              items={[
                { id: 'r1', type: 'text', content: 'Checking JWT verification middleware for algorithm confusion…' },
                { id: 'r2', type: 'text', content: SAMPLE_THOUGHT },
                { id: 'r3', type: 'text', content: 'Pinning HS256 allowlist and preparing regression unit tests.' },
              ]}
              contentType="text"
              status="working"
              duration={2}
              defaultOpen={true}
              collapseOnComplete={false}
              maxHeight={148}
              className={chrome}
            />
          ) : rawVar === 'beui_reasoning' ? (
            <div className={cn('flex flex-col gap-2', chrome)}>
              <BeuiReasoningText
                phrases={['Analyzing query plan…', 'Checking index selectivity…', 'Drafting optimization…']}
              />
              <p className="text-xs leading-relaxed text-[var(--muted)]">{SAMPLE_THOUGHT}</p>
            </div>
          ) : (
            <Reasoning
              text={SAMPLE_THOUGHT}
              state="done"
              durationMs={2000}
              variant={rawVar === 'inline' || rawVar === 'card' ? rawVar : 'minimal'}
              defaultOpen={rawVar !== 'minimal'}
              className={chrome}
            />
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_run_status: () => <ChatCnRunStatusPreview ui={ui} replayTick={replayTick} />,
    chatcn_trace: () => {
      const trVar = chatSlot.chatcn_trace_variant || 'chatcn'
      const trChrome = resolveComponentChrome(chatSlot, 'chatcn_trace')
      const compact = chatSlot.chatcn_trace_density === 'compact'
      return (
        <ChatCnPreviewStage ui={ui}>
          {trVar === 'beui_agent_activity' ? (
            <BeuiAgentActivity
              items={[
                { id: 'ba1', type: 'tool', action: 'read', target: 'src/lib/runs.ts' },
                { id: 'ba2', type: 'tool', action: 'edit', target: 'src/lib/runs.ts' },
                { id: 'ba3', type: 'tool', action: 'run', target: 'cargo test --workspace' },
              ]}
              contentType="tool"
              status="complete"
              duration={2}
              defaultOpen={true}
              collapseOnComplete={false}
              className={trChrome}
            />
          ) : trVar === 'aui_tool_timeline' ? (
            <AuiToolTimeline
              open={true}
              onOpenChange={() => {}}
              visibleSteps={3}
              streaming={false}
              restingLabel="Completed 3 steps"
              activeLabel="Running steps…"
              stats={[{ file: 'src/lib/runs.ts', added: 12, removed: 4 }]}
              className={trChrome}
              steps={[
                { id: 's1', verb: 'Search', chip: 'src/lib/runs.ts', icon: FolderSearch },
                { id: 's2', verb: 'Edit', chip: 'src/lib/runs.ts', icon: Pencil },
                { id: 's3', verb: 'Run', chip: 'cargo test --workspace', icon: Terminal },
              ]}
            />
          ) : trVar === 'aui_run_activity' ? (
            <AuiRunActivity
              status="complete"
              statusLabel="Completed run"
              durationLabel="1.1s"
              open={true}
              onOpenChange={() => {}}
              className={trChrome}
              entries={[
                { id: 'a1', kind: 'tool', label: 'Search code · src/lib/runs.ts', content: 'Found 3 query references.' },
                { id: 'a2', kind: 'tool', label: 'Edit file · src/lib/runs.ts', content: 'Removed eager logs join and added limit=20.' },
                { id: 'a3', kind: 'tool', label: 'Run tests · cargo test --workspace', content: 'All workspace tests passed.' },
              ]}
            />
          ) : trVar === 'shadcn_trace' ? (
            <ShadcnTrace
              title="Execution Trace"
              compact={compact}
              className={trChrome}
              spans={[
                { id: 's1', label: 'Search code', detail: 'src/lib/runs.ts', status: 'done', durationMs: 420, output: 'Matched 3 references in src/lib/runs.ts' },
                { id: 's2', label: 'Read file', detail: 'src/lib/runs.ts', status: 'done', durationMs: 118, output: 'export async function getRuns(limit = 20)' },
                { id: 's3', label: 'Run tests', detail: 'cargo test --workspace', status: 'running' },
              ]}
            />
          ) : trVar === 'ai_elements_cot' ? (
            <AiElementsChainOfThought
              title="Execution Trace"
              durationLabel="538 ms"
              className={trChrome}
              steps={[
                { id: 's1', label: 'Search code · src/lib/runs.ts', status: 'complete', kind: 'search', badges: ['420 ms'] },
                { id: 's2', label: 'Read file · src/lib/runs.ts', status: 'complete', kind: 'thought', badges: ['118 ms'] },
                { id: 's3', label: 'Run tests · cargo test --workspace', status: 'active', kind: 'thought' },
              ]}
            />
          ) : (
            <Trace
              density={(chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'}
              className={trChrome}
            >
              <TraceStep status="done" label="Search code" detail="src/lib/runs.ts" durationMs={420} />
              <TraceStep status="done" label="Read file" detail="src/lib/runs.ts" durationMs={118} />
              <TraceStep status="running" label="Run tests" detail="cargo test --workspace" />
            </Trace>
          )}
        </ChatCnPreviewStage>
      )
    },
    chatcn_trace_group: () => {
      const tgVar = chatSlot.chatcn_trace_group_variant || 'chatcn'
      const tgChrome = resolveComponentChrome(chatSlot, 'chatcn_trace_group')
      return (
        <ChatCnPreviewStage ui={ui}>
          {tgVar === 'beui_agent_activity' ? (
            <BeuiAgentActivity
              items={[
                { id: 'g1', type: 'tool', action: 'read', target: 'src/lib/runs.ts' },
                { id: 'g2', type: 'tool', action: 'edit', target: 'src/lib/runs.ts' },
                { id: 'g3', type: 'tool', action: 'run', target: 'cargo test --workspace' },
              ]}
              contentType="tool"
              status="complete"
              duration={2}
              defaultOpen={true}
              collapseOnComplete={false}
              className={tgChrome}
            />
          ) : tgVar === 'aui_run_activity' ? (
            <AuiRunActivity
              status="complete"
              statusLabel="3 tool calls"
              durationLabel="1.2s"
              open={true}
              onOpenChange={() => {}}
              className={tgChrome}
              entries={[
                { id: 'rg1', kind: 'tool', label: 'Search code · getRuns', content: 'Found 3 references.' },
                { id: 'rg2', kind: 'tool', label: 'Edit file · src/lib/runs.ts', content: 'Added pagination limit.' },
                { id: 'rg3', kind: 'tool', label: 'Run tests · 4 passed', content: 'All checks passed.' },
              ]}
            />
          ) : (
            <TraceGroup
              status="done"
              title="3 tool calls"
              durationMs={1240}
              defaultOpen
              className={tgChrome}
            >
              <Trace density={(chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'}>
                <TraceStep status="done" label="Search code" detail="getRuns" durationMs={410} />
                <TraceStep status="done" label="Edit file" detail="src/lib/runs.ts" durationMs={220} />
                <TraceStep status="done" label="Run tests" detail="4 passed" durationMs={610} />
              </Trace>
            </TraceGroup>
          )}
        </ChatCnPreviewStage>
      )
    },
  }

  const EXPLICIT_MAIN_CHROME_KEYS = new Set([
    'chatcn_mode_overview',
    'chatcn_tree_rail',
    'chatcn_worked_for',
    'chatcn_worked_for_thoughts',
    'chatcn_worked_for_activity',
    'chatcn_canvas_layout',
    'chatcn_surface_chrome',
    'chatcn_message',
    'chatcn_message_parts',
    'chatcn_checkpoint',
    'chatcn_avatars',
    'chatcn_agent_avatar',
    'chatcn_user_avatar',
    'chatcn_turn_header',
    'chatcn_turn_meta',
    'chatcn_message_actions',
    'chatcn_message_feedback',
    'chatcn_empty_state',
    'chatcn_suggestions',
    'uistacks_chat_search',
    'chatcn_scrollbar',
    'chatcn_tooltips',
    'composer_rim_loader',
    'chatcn_link_hover',
    'chatcn_checkbox',
    'uistacks_connectors_strip',
    'uistacks_prompt_attachments',
    'uistacks_mention_prompt',
    'chatcn_trace',
    'chatcn_scroll_to_bottom',
    'chatcn_prompt_input',
    'chatcn_composer_cursor',
    'prompt_attach_btn',
    'prompt_model_picker',
    'prompt_permission_mode',
    'prompt_zmode',
    'prompt_menu_panel',
    'chatcn_mention_menu',
    'chatcn_slash_menu',
    'chatcn_mode_switcher',
    'chatcn_send_button',
    'chatcn_reasoning_effort',
    'chatcn_context_meter',
    'chatcn_inline_chip',
    'chatcn_thinking_indicator',
    'chatcn_thinking_loader',
    'chatcn_reasoning_stream',
    'chatcn_reasoning',
    'chatcn_run_status',
  ])

  const fn = MAP[previewKey]
  if (fn) {
    if (EXPLICIT_MAIN_CHROME_KEYS.has(previewKey)) return fn()
    return (
      <PreviewChromeKeyContext.Provider value={previewKey}>
        {fn()}
      </PreviewChromeKeyContext.Provider>
    )
  }
  return renderChatCnRichStudioPreview(previewKey, ui, replayTick)
}
