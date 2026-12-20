/**
 * Official ChatCN Studio Previews (Modes, Surface Chrome, Messages, Composer,
 * Live Activity, plus delegation to `ChatCnRichPreviews` for all Rich Content,
 * Specialized Tools, Planning, Agents, and Notices).
 */
import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  AtSign,
  Brain,
  Check,
  FilePlus,
  Flame,
  FolderPlus,
  FolderSearch,
  Gauge,
  ListChecks,
  Paperclip,
  Pencil,
  Plus,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  Upload,
  Zap,
  type LucideIcon,
} from 'lucide-react'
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
  buildEmptyStateStarters,
  resolveEmptyGreeting,
} from '@/components/chat/ChatStream'
import {
  WorkedForActivityDrawer,
  WorkedForSubgroup,
  WorkedForThoughtsStreamBody,
  resolveAgentActivityLabel,
  type WorkedForGroupStyle,
} from '@/components/chat/AgentResponseFlow'
import {
  formatTokenCount,
  normalizeReasoningStreamStyle,
  normalizeReasoningVariant,
  resolveGlobalMenuOpenAnimation,
} from '@/lib/api'
import {
  ContextMeterControl,
  ContextMeterMenuContent,
  type ContextMeterMenuStyleKey,
} from '@/components/chat/ContextMeterControl'
import { PromptComposer } from '@/components/chat/PromptComposer'
import { FabricKitMoreMenu } from '@/components/chat/FabricKitMoreMenu'
import {
  ComposerFocusFrame,
  resolveComposerShellRadiusPx,
} from '@/components/chat/ComposerFocusFrame'
import { LiveOrchestratorPill } from '@/components/chat/ZenkoActivityBadges'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import {
  AssistantUiComposerVoiceBar,
  BeuiVoiceNoteBar,
  ComposerDeckRecorderBar,
  TweenlyAiRecorderBar,
  VoiceMicButton,
  deterministicWaveArray,
  isComposerDeckVoiceVariant,
} from '@/components/chat/VoiceMicButton'
import {
  VoiceFlowStrip,
  VoiceModeQuickSwitch,
} from '@/components/chat/voice/VoiceFlowStrip'
import { ComposerRimLoader } from '@/components/chat/ComposerRimLoader'
import { SmoothCaretTextarea } from '@/components/chat/SmoothCaretTextarea'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { HeroScrollShadow } from '@/components/ui/HeroScrollShadow'
import { ScrollEffectsOverlay } from '@/components/skiperui/scroll-effects'
import { FALLBACK_ZMODES, ZModeControl, formatZModeSpecChips } from '@/components/chat/ZModeControl'
import { AssistantMessageFooter } from '@/components/chat/ChatElements'
import { ThinkingDepthInlineSection } from '@/components/chat/ThinkingControl'
import {
  EDITABLE_AGENT_PHASES,
  LiveStateStatusRow,
  ThinkingAnimationRow,
  ThinkingLoaderGlyph,
  resolvePhaseWord,
  type AgentLivePhase,
} from '@/components/chat/ThinkingActivityKit'
import {
  PromptAttachMenuContent,
  resolveAttachMenuStyle,
  resolveAttachMenuWidthClass,
  type WorkspaceAttachHit,
  type WorkspaceAttachKind,
} from '@/components/chat/PromptAttachMenu'
import { PromptInputButton } from '@/components/ui/chatcn/prompt-input'
import { PermissionMode } from '@/components/ui/chatcn/permission-mode'
import { Markdown } from '@/components/ui/chatcn/markdown'
import {
  AiElementsChainOfThought,
  AiElementsCheckpoint,
  AiElementsSuggestions,
} from '@/components/ai-elements'
import { BoardUiChip } from '@/components/boardui/BoardUiKit'
import { LibrariesMetalFx } from '@/components/libraries/LibrariesDevKit'
import { KokonutReasoning } from '@/components/kokonutui/ai-extended'
import KokonutAIToolCalls from '@/components/kokonutui/ai-tool-calls'
import { AiCssThinkingReasoning } from '@/components/aicss/AiCssKit'
import {
  ComposerAttachmentsStrip,
  type ComposerAttachmentItem,
} from '@/components/assistant-ui/elements/composer-attachments'
import { RunActivity as AuiRunActivity } from '@/components/assistant-ui/elements/run-activity'
import { ToolTimeline as AuiToolTimeline } from '@/components/assistant-ui/elements/tool-timeline'
import { TransitionsReasoningStream } from '@/components/transitions/TransitionsPack'
import { AgentActivity as BeuiAgentActivity } from '@/components/beui-kit/components/agents/agent-activity'
import { ShadcnTrace } from '@/components/ui/shadcn-variants'
import { UiStacksConnectorsStrip } from '@/components/uistacks'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  PROMPT_ATTACH_VARIANT_CLASS,
  PROMPT_PERMISSION_VARIANT_CLASS,
} from '@/lib/variant-styles'
import { cn } from '@/lib/utils'
import { Message as BeuiMessage, MessageContent as BeuiMessageContent } from '@/components/beui-kit/components/agents/message'
import { MessageBubble as BeuiMessageBubble, MessageBubbleContent as BeuiMessageBubbleContent } from '@/components/beui-kit/components/agents/message-bubble'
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
import { ReadAloud, ReadAloudPlayer } from '@/components/ui/chatcn/read-aloud'
import {
  ScrollToBottomButton,
  type ScrollToBottomIconKey,
  type ScrollToBottomPosition,
  type ScrollToBottomStyle,
} from '@/components/ui/chatcn/scroll-to-bottom'
import { Checkpoint } from '@/components/ui/chatcn/checkpoint'
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { SendButton, type SendButtonIconKey } from '@/components/ui/chatcn/send-button'
import { InlineChip } from '@/components/ui/chatcn/inline-chip'
import { Reasoning } from '@/components/ui/chatcn/reasoning'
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
  const railStyle = chatSlot.agent_tree_rail_style || 'curved'
  const railAnim = chatSlot.agent_tree_rail_animation || 'none'
  const traceVariant = chatSlot.chatcn_trace_variant || 'chatcn'
  const traceDensity = (chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'
  const railChrome = resolveComponentChrome(chatSlot, 'agent_tree_rail', { padIfStyled: 'px-3 py-2' })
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
    { id: 'tr-th3', kind: 'thinking', text: 'Verifying regression suite passes cleanly.', active: true, durationMs: 1400 },
  ]
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
          <span>
            rail: <strong style={{ color: 'var(--accent)' }}>{railStyle}</strong> · anim:{' '}
            <strong className="text-[var(--fg)]">{railAnim}</strong> · trace:{' '}
            <strong className="text-[var(--fg)]">{traceVariant}</strong>
          </span>
          <span>density: {traceDensity}</span>
        </div>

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

        {traceVariant !== 'chatcn' ? (
          <div className="border-t border-[var(--border)]/60 pt-3">
            <div className="mb-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              Multi-Step Trace Style · {traceVariant}
            </div>
            {traceVariant === 'chatcn_trace_group' ? (
              <TraceGroup status="done" title="3 tool spans" durationMs={1240} defaultOpen className={railChrome}>
                <Trace density={traceDensity}>
                  <TraceStep status="done" label="Search code" detail="src/middleware/auth.ts" durationMs={410} />
                  <TraceStep status="done" label="Edit file" detail="src/middleware/auth.ts" durationMs={220} />
                  <TraceStep status="done" label="Run tests" detail="28 passed" durationMs={610} />
                </Trace>
              </TraceGroup>
            ) : traceVariant === 'shadcn_trace' ? (
              <ShadcnTrace
                title="Execution Trace"
                compact={traceDensity === 'compact'}
                className={railChrome}
                spans={[
                  { id: 'ts1', label: 'Search code', detail: 'src/middleware/auth.ts', status: 'done', durationMs: 410, output: 'Matched jwt.verify at line 42' },
                  { id: 'ts2', label: 'Edit file', detail: 'src/middleware/auth.ts', status: 'done', durationMs: 220, output: 'Pinned algorithms: ["HS256"]' },
                  { id: 'ts3', label: 'Run tests', detail: 'cargo test --workspace', status: 'running' },
                ]}
              />
            ) : traceVariant === 'aui_tool_timeline' ? (
              <AuiToolTimeline
                open={true}
                onOpenChange={() => {}}
                visibleSteps={3}
                streaming={false}
                restingLabel="Ran 3 tools"
                activeLabel="Running tools…"
                stats={[{ file: 'src/middleware/auth.ts', added: 4, removed: 1 }]}
                className={railChrome}
                steps={[
                  { id: '1', verb: 'Read', chip: 'src/middleware/auth.ts', icon: Brain },
                  { id: '2', verb: 'Edit', chip: 'src/middleware/auth.ts', icon: Pencil },
                  { id: '3', verb: 'Run', chip: 'cargo test --workspace', icon: Terminal },
                ]}
              />
            ) : traceVariant === 'aui_run_activity' ? (
              <AuiRunActivity
                status="complete"
                statusLabel="Completed 3 steps"
                durationLabel="1.2s"
                open={true}
                onOpenChange={() => {}}
                className={railChrome}
                entries={[
                  { id: 'ra1', kind: 'tool', label: 'Search code · src/middleware/auth.ts', content: 'Found unpinned verify call.' },
                  { id: 'ra2', kind: 'tool', label: 'Edit file · src/middleware/auth.ts', content: 'Pinned HS256 algorithm allowlist.' },
                  { id: 'ra3', kind: 'tool', label: 'Run tests · cargo test', content: '28 tests passed.' },
                ]}
              />
            ) : traceVariant === 'kokonut_tool_calls' ? (
              <KokonutAIToolCalls
                defaultOpen
                className={railChrome}
                calls={[
                  { id: 'kt1', tool: 'read_file', done: 'Read file', detail: 'src/middleware/auth.ts', durationMs: 210, state: 'output-available' },
                  { id: 'kt2', tool: 'edit_file', done: 'Edited file', detail: 'src/middleware/auth.ts (+4 -1)', durationMs: 380, state: 'output-available' },
                  { id: 'kt3', tool: 'shell_exec', done: 'Ran tests', detail: 'cargo test --workspace', durationMs: 1420, state: 'output-available' },
                ]}
              />
            ) : traceVariant === 'beui_agent_activity' ? (
              <BeuiAgentActivity
                status="complete"
                duration={2}
                defaultOpen
                className={railChrome}
                items={[
                  { id: 'ba1', type: 'tool', action: 'read', target: 'src/middleware/auth.ts' },
                  { id: 'ba2', type: 'tool', action: 'edit', target: 'src/middleware/auth.ts', additions: 4, deletions: 1 },
                  { id: 'ba3', type: 'tool', action: 'run', target: 'cargo test --workspace' },
                ]}
              />
            ) : (
              <AiElementsChainOfThought
                title="Chain of Thought"
                durationLabel="1.2s"
                defaultOpen
                className={railChrome}
                steps={[
                  { id: 'c1', label: 'Inspect JWT verification middleware', status: 'complete', kind: 'thought' },
                  { id: 'c2', label: 'Pin algorithms: ["HS256"] in auth.ts', status: 'complete', kind: 'thought' },
                  { id: 'c3', label: 'Run regression suite (28 passed)', status: 'complete', kind: 'thought' },
                ]}
              />
            )}
          </div>
        ) : null}
      </div>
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
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
          <span>
            texture: <strong style={{ color: 'var(--accent)' }}>{chatSlot.background || 'clean'}</strong>
          </span>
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

function ChatCnBackgroundSkinsPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const rawLayout = chatSlot.chatcn_message_layout || 'auto'
  const layout: MessageLayout = rawLayout === 'flat' || rawLayout === 'compact' ? rawLayout : 'auto'
  const activeSkin = chatSlot.background_skin || 'none'
  const opacity = chatSlot.background_opacity ?? 55
  const scrim = chatSlot.background_scrim ?? 45
  const speed = chatSlot.background_motion_speed || 'slow'
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-full" paintCanvas={true}>
      <div
        data-slot="chat-background-skins-preview"
        data-skin={activeSkin}
        className="flex min-h-[210px] w-full flex-col justify-between gap-4 py-1"
      >
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
          <span>
            skin: <strong style={{ color: 'var(--accent)' }}>{activeSkin}</strong>
          </span>
          <span>
            intensity {opacity}% · scrim {scrim}% · pace {speed}
          </span>
        </div>
        <div className="mx-auto flex w-full max-w-[540px] flex-col gap-3">
          <Message from="user" layout={layout}>
            <MessageContent>How does this background skin feel behind live conversation text?</MessageContent>
          </Message>
          <Message from="assistant" layout={layout} latest>
            <MessageContent>
              Every React Bits and Breeze skin inherits your active global 60/30/10 theme tokens and
              stays softly veiled by the readability scrim so prose remains crisp.
            </MessageContent>
          </Message>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptFabricKitMoreTriggerPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const triggerStyle = chatSlot.fabrickit_more_trigger_style || 'corner_dots'
  const triggerChrome = resolveComponentChrome(chatSlot, 'prompt_fabrickit_more_trigger')
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[460px]">
      <div className="flex flex-col items-center gap-3">
        <div className="flex w-full items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
          <span>
            trigger: <strong style={{ color: 'var(--accent)' }}>{triggerStyle}</strong>
          </span>
          <span>bottom-right FabricKit control</span>
        </div>
        <FabricKitMoreMenu
          open={false}
          onOpenChange={() => {}}
          permissionMode="autonomous"
          onChangePermission={() => {}}
          showPermission={true}
          zmodes={FALLBACK_ZMODES}
          zmode="ultra"
          onSelectZMode={() => {}}
          showZMode={true}
          triggerStyle={triggerStyle}
          menuStyle={chatSlot.fabrickit_more_menu_style || 'clean_stack'}
          triggerChrome={triggerChrome}
          inlinePreview={true}
          previewMode="trigger"
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptFabricKitMoreMenuPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [perm, setPerm] = useState<'autonomous' | 'balanced' | 'strict' | 'plan'>('autonomous')
  const [zm, setZm] = useState<'lite' | 'balanced' | 'high' | 'ultra'>('ultra')
  const [streaming, setStreaming] = useState(true)
  const menuStyle = chatSlot.fabrickit_more_menu_style || 'clean_stack'
  const menuChrome = resolveComponentChrome(chatSlot, 'prompt_fabrickit_more_menu')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[500px]">
      <div className="flex flex-col items-center gap-3">
        <div className="flex w-full items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
          <span>
            layout: <strong style={{ color: 'var(--accent)' }}>{menuStyle}</strong>
          </span>
          <span>Permission · ZMode · Streaming</span>
        </div>
        <FabricKitMoreMenu
          open={true}
          onOpenChange={() => {}}
          permissionMode={perm}
          onChangePermission={setPerm}
          showPermission={true}
          zmodes={FALLBACK_ZMODES}
          zmode={zm}
          onSelectZMode={setZm}
          showZMode={true}
          streamingEnabled={streaming}
          onToggleStreaming={() => setStreaming((s) => !s)}
          triggerStyle={chatSlot.fabrickit_more_trigger_style || 'corner_dots'}
          menuStyle={menuStyle}
          menuChrome={menuChrome}
          menuAnimation={menuAnim}
          inlinePreview={true}
          previewMode="menu"
        />
      </div>
    </ChatCnPreviewStage>
  )
}

const ATTACH_PREVIEW_ICONS: Readonly<Record<string, LucideIcon>> = {
  paperclip: Paperclip,
  plus: Plus,
  folder_plus: FolderPlus,
  upload: Upload,
  at_sign: AtSign,
  file_plus: FilePlus,
}

function PromptAttachPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'prompt_attach')
  const visible = chatSlot.chatcn_show_attach_button !== false
  const variant = chatSlot.prompt_attach_variant || 'ghost_icon'
  const iconKey = chatSlot.prompt_attach_icon || 'paperclip'
  const AttachIcon = ATTACH_PREVIEW_ICONS[iconKey] || Paperclip
  const variantCls = PROMPT_ATTACH_VARIANT_CLASS[variant] || ''
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible
            ? `Attach trigger · style: ${variant} · icon: ${iconKey}`
            : 'Attach button hidden in prompt toolbar'}
        </span>
        {visible ? (
          <PromptInputButton
            aria-label="Attach files or insert context"
            data-attach-variant={variant}
            data-attach-icon={iconKey}
            className={cn(variantCls, chrome)}
          >
            <AttachIcon className="size-4" />
          </PromptInputButton>
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

const SAMPLE_ATTACH_WORKSPACE_HITS: readonly WorkspaceAttachHit[] = [
  { path: 'docs', name: 'docs', is_dir: true, size_bytes: 0, ext: null },
  { path: 'webui', name: 'webui', is_dir: true, size_bytes: 0, ext: null },
  { path: 'crates/zenko-runtime/src/runtime/turn.rs', name: 'turn.rs', is_dir: false, size_bytes: 142_800, ext: 'rs' },
  { path: 'Cargo.toml', name: 'Cargo.toml', is_dir: false, size_bytes: 2_840, ext: 'toml' },
  { path: 'README.md', name: 'README.md', is_dir: false, size_bytes: 18_420, ext: 'md' },
]

function PromptAttachMenuPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const menuStyle = resolveAttachMenuStyle(chatSlot.prompt_attach_menu_style)
  const menuChrome =
    resolveComponentChrome(chatSlot, 'prompt_attach_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const [wsQuery, setWsQuery] = useState('')
  const [wsKind, setWsKind] = useState<WorkspaceAttachKind>('all')
  const [lastPicked, setLastPicked] = useState<string>('')

  const filtered = SAMPLE_ATTACH_WORKSPACE_HITS.filter((hit) => {
    if (wsKind === 'files' && hit.is_dir) return false
    if (wsKind === 'dirs' && !hit.is_dir) return false
    if (wsQuery.trim() && !hit.path.toLowerCase().includes(wsQuery.trim().toLowerCase())) {
      return false
    }
    return true
  })

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col items-center gap-3">
        <div className="flex w-full items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>
            style: <strong style={{ color: 'var(--accent)' }}>{menuStyle}</strong>
          </span>
          {lastPicked ? <span className="truncate">selected: {lastPicked}</span> : null}
        </div>
        <div
          data-slot="popover-content"
          data-attach-menu-style={menuStyle}
          className={cn(
            'rounded-chatcn-lg border border-chatcn-border bg-chatcn-popover text-chatcn-popover-fg shadow-chatcn-md',
            resolveAttachMenuWidthClass(menuStyle),
            menuChrome,
          )}
        >
          <PromptAttachMenuContent
            menuStyle={menuStyle}
            menuDensity={menuDensity}
            showUploads={chatSlot.prompt_attach_menu_show_uploads !== false}
            showWorkspace={chatSlot.prompt_attach_menu_show_workspace !== false}
            showContext={chatSlot.prompt_attach_menu_show_context !== false}
            wsQuery={wsQuery}
            onWsQueryChange={setWsQuery}
            wsKind={wsKind}
            onWsKindChange={setWsKind}
            wsResults={filtered}
            wsLoading={false}
            stagedPaths={new Set()}
            onPickFiles={() => setLastPicked('Upload files')}
            onPickFolder={() => setLastPicked('Upload folder')}
            onSelectWorkspaceHit={(hit) => setLastPicked(hit.path)}
            onInsertContextMention={(item) => setLastPicked(item.label)}
          />
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptModelPickerPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const chrome = resolveComponentChrome(chatSlot, 'prompt_model_picker')
  const effortDisplay = ui.components.composer.model_picker_effort_display || 'hidden'
  const visible = chatSlot.chatcn_show_model_picker !== false
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="chatcn-text-12 text-chatcn-fg-subtle font-mono">
            {visible
              ? `trigger chrome: ${ui.components.composer.model_trigger_chrome || 'bordered_filled'} · effort badge: ${effortDisplay}`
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
            open={false}
            onOpenChange={() => {}}
            inlinePreview
            previewScope="trigger"
            pickerStyle={ui.components.composer.model_picker_style || 'chatcn_model_picker'}
            triggerChrome={ui.components.composer.model_trigger_chrome || 'bordered_filled'}
            triggerDisplay={ui.components.composer.model_trigger_display || 'full'}
            showProvider={ui.components.composer.model_picker_show_provider !== false}
            showIcon={ui.components.composer.model_picker_show_icon !== false}
            effortDisplay={effortDisplay}
            thinkingEffort="low"
            pillClass={chrome}
          />
        ) : null}
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptModelMenuPreview({ ctx, replayTick = 0 }: { ctx: ChatCnPreviewCtx; replayTick?: number }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const modelMenuChrome =
    resolveComponentChrome(chatSlot, 'prompt_model_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const reasoningEffortChrome = resolveComponentChrome(chatSlot, 'chatcn_reasoning_effort')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const pickerStyle = ui.components.composer.model_picker_style || 'chatcn_model_picker'
  return (
    <ChatCnPreviewStage ui={ui} key={`pmm-${pickerStyle}-${menuAnim}-${replayTick}`}>
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="chatcn-text-12 text-chatcn-fg-subtle font-mono">
            menu style: <strong style={{ color: 'var(--accent)' }}>{pickerStyle}</strong> · motion:{' '}
            {menuAnim} · density: {menuDensity}
          </span>
        </div>
        <ModelPicker
          activeProvider={ctx.providers[0]?.id || 'anthropic'}
          activeModel={ctx.activeModel || 'claude-sonnet-4-6'}
          providers={ctx.providers}
          configuredProviders={ctx.configuredProviders}
          activeModels={ctx.models}
          onSelectProviderModel={() => {}}
          open={true}
          onOpenChange={() => {}}
          inlinePreview
          previewScope="menu"
          pickerStyle={pickerStyle}
          pillClass=""
          menuPanelClassName={modelMenuChrome}
          menuAnimation={menuAnim}
          menuDensity={menuDensity}
          reasoningEffortChrome={reasoningEffortChrome}
          showThinkingControl={true}
          thinkingEffort="medium"
          thinkingSelectorStyle={ui.components.composer.thinking_selector_style || 'chatcn_reasoning_effort'}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

const PREVIEW_PERMISSION_MODES: ReadonlyArray<{
  id: ZenkoPermissionMode
  label: string
  description: string
  icon: ReactNode
}> = [
  {
    id: 'autonomous',
    label: 'Autonomous',
    description: 'Reads, edits, and runs verified tools end-to-end.',
    icon: <ShieldCheck className="size-3.5" />,
  },
  {
    id: 'balanced',
    label: 'Balanced',
    description: 'Edits freely; asks before destructive or network commands.',
    icon: <SlidersHorizontal className="size-3.5" />,
  },
  {
    id: 'strict',
    label: 'Strict',
    description: 'Requires approval before modifying files or running shell tools.',
    icon: <ShieldAlert className="size-3.5" />,
  },
  {
    id: 'plan',
    label: 'Plan',
    description: 'Read-only analysis and step-by-step plan drafting.',
    icon: <ListChecks className="size-3.5" />,
  },
]

function PromptPermissionPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [perm, setPerm] = useState<ZenkoPermissionMode>('autonomous')
  const chrome = resolveComponentChrome(chatSlot, 'prompt_permission')
  const menuPanelChrome =
    resolveComponentChrome(chatSlot, 'prompt_permission_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const visible = chatSlot.chatcn_show_permission_mode !== false
  const permVar = chatSlot.prompt_permission_variant || 'chatcn_dropdown'
  const permVarCls = PROMPT_PERMISSION_VARIANT_CLASS[permVar] || ''
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible ? `Permission trigger (${permVar})` : 'Permission mode hidden in toolbar'}
        </span>
        {visible ? (
          <PermissionMode
            modes={PREVIEW_PERMISSION_MODES.map((m) => ({
              id: m.id,
              label: m.label,
              description: m.description,
              icon: m.icon,
            }))}
            value={perm}
            onValueChange={(v) => setPerm(v as ZenkoPermissionMode)}
            side="bottom"
            triggerDisplay={ui.components.composer.permission_trigger_display || 'full'}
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

function PromptPermissionMenuPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const [perm, setPerm] = useState<ZenkoPermissionMode>('autonomous')
  const menuChrome =
    resolveComponentChrome(chatSlot, 'prompt_permission_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const rowPad = menuDensity === 'comfortable' ? 'py-2' : 'py-1.5'

  return (
    <ChatCnPreviewStage ui={ui} key={`ppm-${menuAnim}-${menuDensity}-${replayTick}`}>
      <div className="flex flex-col items-center gap-2.5">
        <div className="flex w-full items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>
            motion: <strong style={{ color: 'var(--accent)' }}>{menuAnim}</strong> · density:{' '}
            {menuDensity}
          </span>
          <span>independent permission menu chrome</span>
        </div>
        <div
          data-slot="permission-menu-preview"
          data-composer-menu-anim={menuAnim}
          className={cn(
            'w-full max-w-[300px] rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-xl',
            menuChrome,
          )}
        >
          <div className="px-2.5 py-1 text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            Permission mode
          </div>
          {PREVIEW_PERMISSION_MODES.map((m) => {
            const active = perm === m.id
            return (
              <button
                key={m.id}
                type="button"
                onClick={() => setPerm(m.id)}
                className={cn(
                  'flex w-full cursor-pointer items-start gap-2.5 rounded-lg px-2.5 text-left transition-colors',
                  rowPad,
                  active
                    ? 'bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))] text-[var(--fg)]'
                    : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/75',
                )}
              >
                <span className="mt-0.5 shrink-0 text-[var(--accent)]">{m.icon}</span>
                <span className="min-w-0 flex-1">
                  <span className="block text-[12.5px] font-medium">{m.label}</span>
                  <span className="block text-[11px] leading-snug text-[var(--muted)]">
                    {m.description}
                  </span>
                </span>
                {active ? <Check className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" /> : null}
              </button>
            )
          })}
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

const PREVIEW_ZMODE_ICONS: Readonly<Record<ZMode, LucideIcon>> = {
  lite: Sparkles,
  balanced: Gauge,
  high: Flame,
  ultra: Zap,
}

function PromptZModePreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const [mode, setMode] = useState<ZMode>('balanced')
  const [open, setOpen] = useState(false)
  const chrome = resolveComponentChrome(chatSlot, 'prompt_zmode')
  const menuPanelChrome =
    resolveComponentChrome(chatSlot, 'prompt_zmode_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const styleKey = ui.components.composer.concise_button_style || 'minimal_ghost'
  const visible = chatSlot.chatcn_show_zmode !== false
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex items-center justify-between gap-4">
        <span className="chatcn-text-13 text-chatcn-fg-muted">
          {visible ? `ZMode trigger (${styleKey})` : 'ZMode switcher hidden in toolbar'}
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
            triggerDisplay={ui.components.composer.zmode_trigger_display || 'full'}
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

function PromptZModeMenuPreview({ ctx, replayTick = 0 }: { ctx: ChatCnPreviewCtx; replayTick?: number }) {
  const { ui } = ctx
  const chatSlot = ui.components.chat_page
  const [mode, setMode] = useState<ZMode>('balanced')
  const menuChrome =
    resolveComponentChrome(chatSlot, 'prompt_zmode_menu') ||
    resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
  const menuDensity = (chatSlot.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const modes = ctx.zmodes && ctx.zmodes.length > 0 ? ctx.zmodes : FALLBACK_ZMODES
  const rowPad = menuDensity === 'comfortable' ? 'py-2.5' : 'py-1.5'

  return (
    <ChatCnPreviewStage ui={ui} key={`pzm-${menuAnim}-${menuDensity}-${replayTick}`}>
      <div className="flex flex-col items-center gap-2.5">
        <div className="flex w-full items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>
            motion: <strong style={{ color: 'var(--accent)' }}>{menuAnim}</strong> · density:{' '}
            {menuDensity}
          </span>
          <span>independent ZMode menu chrome</span>
        </div>
        <div
          data-slot="zmode-menu-preview"
          data-composer-menu-anim={menuAnim}
          className={cn(
            'w-full max-w-[330px] rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-2 shadow-xl',
            menuChrome,
          )}
        >
          <div className="mb-1.5 flex items-center justify-between px-2 py-0.5 text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            <span>ZMode Token Economy</span>
            <span className="font-mono normal-case text-[var(--accent)]">{mode}</span>
          </div>
          <div className="flex flex-col gap-1">
            {modes.map((item) => {
              const Icon = PREVIEW_ZMODE_ICONS[item.mode] || Gauge
              const active = mode === item.mode
              const chips = formatZModeSpecChips(item).slice(0, 2)
              return (
                <button
                  key={item.mode}
                  type="button"
                  onClick={() => setMode(item.mode)}
                  className={cn(
                    'flex w-full cursor-pointer flex-col gap-1 rounded-lg px-2.5 text-left transition-colors',
                    rowPad,
                    active
                      ? 'bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))] text-[var(--fg)]'
                      : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/75',
                  )}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium">
                      <Icon className="size-3.5 text-[var(--accent)]" />
                      {item.label}
                    </span>
                    <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                      {item.tagline}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {chips.map((c) => (
                      <span
                        key={c}
                        className="rounded border border-[var(--border)]/75 bg-[var(--bg)]/70 px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]"
                      >
                        {c}
                      </span>
                    ))}
                  </div>
                </button>
              )
            })}
          </div>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

const SAMPLE_ATTACHMENT_SVG_DATA_URL =
  'data:image/svg+xml;utf8,' +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="240" height="160" viewBox="0 0 240 160"><rect width="240" height="160" rx="14" fill="#141417"/><rect x="16" y="16" width="208" height="24" rx="6" fill="#232329"/><circle cx="30" cy="28" r="4" fill="#ea5829"/><rect x="44" y="24" width="88" height="8" rx="4" fill="#3a3a44"/><rect x="16" y="52" width="130" height="90" rx="8" fill="#1d1d22"/><rect x="156" y="52" width="68" height="40" rx="8" fill="#ea5829" fill-opacity="0.22"/><rect x="156" y="102" width="68" height="40" rx="8" fill="#232329"/></svg>',
  )

const SAMPLE_COMPOSER_ATTACHMENTS: readonly ComposerAttachmentItem[] = [
  {
    id: 'att-img-1',
    name: 'pasted-screenshot.png',
    mime_type: 'image/png',
    size_bytes: 284_120,
    kind: 'image',
    preview_url: SAMPLE_ATTACHMENT_SVG_DATA_URL,
  },
  {
    id: 'att-doc-2',
    name: 'architecture-spec.pdf',
    mime_type: 'application/pdf',
    size_bytes: 1_420_000,
    kind: 'document',
  },
  {
    id: 'att-code-3',
    name: 'turn.rs',
    mime_type: 'text/rust',
    size_bytes: 14_820,
    kind: 'workspace_file',
    workspace_path: 'crates/zenko-runtime/src/runtime/turn.rs',
  },
  {
    id: 'att-dir-4',
    name: 'zenko-webui',
    mime_type: 'inode/directory',
    size_bytes: 0,
    kind: 'workspace_folder',
    workspace_path: 'crates/zenko-webui',
  },
]

function ComposerAttachmentsPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [items, setItems] = useState<ComposerAttachmentItem[]>([...SAMPLE_COMPOSER_ATTACHMENTS])
  const variant = chatSlot.composer_attachments_variant || 'aui_composer_attachments'
  const showSize = chatSlot.composer_attachments_show_size !== false
  const chrome = resolveComponentChrome(chatSlot, 'composer_attachments')

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
          <span>
            style: <strong style={{ color: 'var(--accent)' }}>{variant}</strong> · Ctrl+V paste ·
            file/folder picker · workspace search
          </span>
          {items.length < SAMPLE_COMPOSER_ATTACHMENTS.length ? (
            <button
              type="button"
              onClick={() => setItems([...SAMPLE_COMPOSER_ATTACHMENTS])}
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] text-[var(--fg)] hover:border-[var(--accent)]"
            >
              <RotateCcw className="size-3" /> Reset samples
            </button>
          ) : null}
        </div>
        <ComposerAttachmentsStrip
          items={items}
          variant={variant}
          showSize={showSize}
          itemChromeClass={chrome}
          onRemove={(id) => setItems((prev) => prev.filter((item) => item.id !== id))}
          onAdd={() => setItems([...SAMPLE_COMPOSER_ATTACHMENTS])}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ComposerAutocompletePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [text, setText] = useState('fix the ui bug in ')
  const sampleGhost = 'webui/src/components/chat/PromptComposer.tsx and run just verify'
  const enabled = chatSlot.composer_autocomplete_enabled !== false
  const ghostStyle = (chatSlot.composer_autocomplete_style || 'muted_ghost') as
    | 'muted_ghost'
    | 'italic_whisper'
    | 'accent_tint'
    | 'shimmer_hint'
    | 'underline_draft'
  const ghostOpacity = Number(chatSlot.composer_autocomplete_opacity ?? 48)
  const ghostHint = (chatSlot.composer_autocomplete_hint || 'tab_pill') as
    | 'tab_pill'
    | 'arrow_pill'
    | 'source_pill'
    | 'hidden'
  const badgeChrome = resolveComponentChrome(chatSlot, 'composer_autocomplete')
  const activeGhost = enabled
    ? text === 'fix the ui bug in '
      ? sampleGhost
      : sampleGhost.toLowerCase().startsWith(text.replace(/^fix the ui bug in /i, '').toLowerCase())
        ? sampleGhost.slice(text.replace(/^fix the ui bug in /i, '').length)
        : ''
    : ''

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
          <span>
            style: <strong style={{ color: 'var(--accent)' }}>{ghostStyle}</strong> · opacity:{' '}
            {ghostOpacity}% · Tab = full · → = word
          </span>
          {text !== 'fix the ui bug in ' ? (
            <button
              type="button"
              onClick={() => setText('fix the ui bug in ')}
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] text-[var(--fg)] hover:border-[var(--accent)]"
            >
              <RotateCcw className="size-3" /> Reset
            </button>
          ) : null}
        </div>
        <div className="rounded-xl border border-[var(--border)] bg-[var(--card)]">
          <SmoothCaretTextarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            rows={2}
            cursorStyle={chatSlot.composer_cursor_style || 'skiper106_smooth'}
            cursorSpeed={chatSlot.composer_cursor_speed || 'smooth'}
            ghostText={activeGhost}
            ghostSource="workspace_slot"
            ghostStyle={ghostStyle}
            ghostOpacity={ghostOpacity}
            ghostHintBadge={ghostHint}
            ghostBadgeChrome={badgeChrome}
            ghostPreviewForce={enabled}
            onAcceptGhostFull={() => {
              if (activeGhost) setText(`${text}${activeGhost}`)
            }}
            onAcceptGhostWord={() => {
              if (!activeGhost) return
              const m = activeGhost.match(/^(\s*\S+)/)
              const chunk = m ? m[1] : activeGhost
              setText(`${text}${chunk}`)
            }}
            className="block min-h-[68px] w-full resize-none bg-transparent px-4 py-3 text-[14px] leading-relaxed text-[var(--fg)] outline-none"
          />
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function PromptMenuPanelPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const [animSeq, setAnimSeq] = useState(0)
  const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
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
  const showOrchestratorBadge = chatSlot.chatcn_show_orchestrator_strip === true
  return (
    <ChatCnPreviewStage ui={ui}>
      <Message from="assistant" layout="auto" latest>
        {chatSlot.show_agent_avatar !== false ? <ZenkoChatGutterAvatar role="assistant" ui={ui} /> : null}
        <MessageContent>
          <div className="mb-1.5 flex flex-wrap items-center gap-2">
            <ZenkoAssistantHeader
              model="MiniMax-M3.1-Flash"
              timestamp={new Date(Date.now() - 180_000).toISOString()}
              chatSlot={chatSlot}
              className="mb-0"
            />
            {showOrchestratorBadge ? (
              <LiveOrchestratorPill
                status={{
                  tier: 'standard',
                  stage: 'prefix_cache',
                  detail: 'Standard tier · Prefix cache hit',
                  model: 'MiniMax-M3.1-Flash',
                }}
                live={false}
                chatSlot={chatSlot}
              />
            ) : null}
          </div>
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
  const shadowDensityPct = Math.max(
    0,
    Math.min(200, Math.round(Number(chatSlot.composer_backdrop_shadow_density ?? 100))),
  )
  const shadowOn = chatSlot.composer_backdrop_shadow !== false && shadowDensityPct > 0

  return (
    <ChatCnPreviewStage ui={ctx.ui} maxWidth="max-w-full">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          shell: <strong style={{ color: 'var(--accent)' }}>{variantLabel}</strong>
        </span>
        <span>
          backdrop: {backdropLabel} · blur: {blurPx}px · shadow: {shadowOn ? `${shadowDensityPct}%` : 'off'}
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
                v0.1.178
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
            menuOpenAnimation={resolveGlobalMenuOpenAnimation(ctx.ui.surface, chatSlot)}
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

function ComposerFocusEffectPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const [draft, setDraft] = useState('Click here or toggle preview to inspect live focus border')
  const [previewFocused, setPreviewFocused] = useState(true)
  const [replaySeq, setReplaySeq] = useState(0)
  const chatSlot = ctx.ui.components.chat_page
  const rawVariant = chatSlot.chatcn_composer_variant || 'default'
  const focusStyle = chatSlot.composer_focus_style || 'accent_border'
  const focusWidthPx = Number(chatSlot.composer_focus_width_px ?? 1.5)
  const focusIntensity = chatSlot.composer_focus_intensity || 'balanced'
  const focusSpeed = chatSlot.composer_focus_speed || 'normal'
  const radiusPx = resolveComposerShellRadiusPx(rawVariant, chatSlot.component_chrome?.prompt_input)
  const promptInputChrome = resolveComponentChrome(chatSlot, 'prompt_input')

  useEffect(() => {
    setReplaySeq((n) => n + 1)
  }, [
    focusStyle,
    chatSlot.composer_focus_color,
    chatSlot.composer_focus_custom_color,
    chatSlot.composer_focus_secondary_color,
    focusSpeed,
    chatSlot.composer_focus_gradient,
    chatSlot.composer_focus_glow,
    focusWidthPx,
    focusIntensity,
  ])

  return (
    <ChatCnPreviewStage ui={ctx.ui} maxWidth="max-w-full">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          style: <strong style={{ color: 'var(--accent)' }}>{focusStyle}</strong> ·{' '}
          {focusWidthPx}px · {focusIntensity} · {focusSpeed}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              setPreviewFocused(true)
              setReplaySeq((n) => n + 1)
            }}
            className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]"
          >
            Replay
          </button>
          <button
            type="button"
            onClick={() => {
              setPreviewFocused((f) => !f)
              setReplaySeq((n) => n + 1)
            }}
            className={cn(
              'cursor-pointer rounded-md border px-2 py-0.5 text-[10px] transition-colors',
              previewFocused
                ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {previewFocused ? 'Focus preview: ON' : 'Focus preview: OFF'}
          </button>
        </div>
      </div>

      <div className="mx-auto w-full max-w-[600px] py-3">
        <div key={`focus-frame-preview-${replaySeq}`}>
          <ComposerFocusFrame
            chatSlot={chatSlot}
            rawComposerVariant={rawVariant}
            themeMode={ctx.ui.mode === 'light' ? 'light' : 'dark'}
            previewFocused={previewFocused}
          >
            <div
              className={cn(
                'flex flex-col border border-[var(--border)] bg-[var(--card)] px-4 py-3',
                promptInputChrome,
              )}
              style={{ borderRadius: `${radiusPx}px` }}
            >
              <input
                type="text"
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                aria-label="Composer focus preview input"
                className="w-full bg-transparent text-[13.5px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none"
                placeholder="Ask Zenko anything…"
              />
              <div className="mt-3 flex items-center justify-between text-[11px] text-[var(--muted)]">
                <span className="font-mono">MiniMax-M3.1-Flash · Autonomous</span>
                <span className="rounded-md bg-[var(--surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--fg)]/80">
                  {previewFocused ? 'Focused' : 'Click input to focus'}
                </span>
              </div>
            </div>
          </ComposerFocusFrame>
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
  const sendIcon = (chatSlot.chatcn_send_button_icon || 'arrow_up') as SendButtonIconKey
  const effect = chatSlot.send_button_effect || 'default'
  const chrome = resolveComponentChrome(chatSlot, 'send_button')
  const wrapFx = (node: ReactNode) =>
    effect === 'libraries_metal_fx' ? (
      <LibrariesMetalFx preset="chromatic" variant="circle" strength={0.9}>
        {node}
      </LibrariesMetalFx>
    ) : (
      node
    )

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-3">
        <div className="font-mono text-[11px] text-[var(--muted)]">
          icon: <strong style={{ color: 'var(--accent)' }}>{sendIcon}</strong> · shape controlled
          via Corner Radius below
        </div>
        <div className="flex flex-wrap items-center gap-6">
          <div className="flex items-center gap-2">
            {wrapFx(<SendButton status="idle" empty sendIcon={sendIcon} className={chrome} />)}
            <span className="chatcn-text-12 text-chatcn-fg-subtle">Empty</span>
          </div>
          <div className="flex items-center gap-2">
            {wrapFx(<SendButton status="idle" empty={false} sendIcon={sendIcon} className={chrome} />)}
            <span className="chatcn-text-12 text-chatcn-fg-subtle">Ready</span>
          </div>
          <div className="flex items-center gap-2">
            {wrapFx(<SendButton status="submitting" sendIcon={sendIcon} className={chrome} />)}
            <span className="chatcn-text-12 text-chatcn-fg-subtle">Submitting</span>
          </div>
          <div className="flex items-center gap-2">
            {wrapFx(<SendButton status="streaming" sendIcon={sendIcon} className={chrome} />)}
            <span className="chatcn-text-12 text-chatcn-fg-subtle">Streaming / Stop</span>
          </div>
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
  const [phase, setPhase] = useState<AgentLivePhase>('thinking')
  const enabled = chatSlot.chatcn_thinking_show_loader !== false
  const style = chatSlot.chatcn_thinking_loader_style || 'matrix_adaptive'
  const speed = chatSlot.chatcn_thinking_loader_speed || 'normal'
  const tone = chatSlot.chatcn_thinking_loader_dot_tone || 'theme_accent'
  const isHidden = !enabled || style === 'none'
  const isPhaseAdaptiveLoader =
    style === 'matrix_adaptive' ||
    style === 'beui_progress' ||
    style === 'zenko_themed_icon' ||
    style === 'rareui_animated_icon' ||
    style === 'knowns_agent_loader' ||
    style === 'dissolve_thinking_orb' ||
    style === 'phase_icon_pulse'
  const previewPhases: readonly AgentLivePhase[] = ['thinking', 'planning', 'searching', 'editing', 'running', 'writing']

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
        {isPhaseAdaptiveLoader ? (
          <div className="flex flex-wrap items-center gap-1.5">
            {previewPhases.map((p) => (
              <button
                key={p}
                type="button"
                onClick={() => setPhase(p)}
                className={cn(
                  'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                  phase === p
                    ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--fg)]'
                    : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {resolvePhaseWord(p, chatSlot)}
              </button>
            ))}
          </div>
        ) : null}
        <div className="flex items-center gap-3 py-2">
          {isHidden ? (
            <span className="chatcn-text-13 text-chatcn-fg-subtle">
              Loader animation disabled — thinking rows show text only.
            </span>
          ) : (
            <>
              <ThinkingLoaderGlyph chatSlot={chatSlot} phase={phase} />
              <span className="chatcn-text-14 text-chatcn-fg-muted">
                Paired with {resolvePhaseWord(phase, chatSlot)} / Live State
              </span>
            </>
          )}
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnScrollbarPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const scrollRef = useRef<HTMLDivElement | null>(null)
  const sbStyle = chatSlot.chat_scrollbar_style || 'accent_thin'
  const sbSide: 'right' | 'left' = chatSlot.chat_scrollbar_side === 'left' ? 'left' : 'right'
  const sbWidth = Math.max(2, Math.min(12, Math.round(Number(chatSlot.chat_scrollbar_width_px ?? 4))))
  const sbInd = chatSlot.chat_scroll_indicator || 'none'
  const sbChrome = resolveComponentChrome(chatSlot, 'chatcn_scrollbar')
  const padClass = sbSide === 'left' ? 'pl-6 pr-4' : 'pl-4 pr-6'

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>
            scrollbar: <strong className="text-[var(--fg)]">{sbStyle}</strong> ·{' '}
            <strong style={{ color: 'var(--accent)' }}>{sbSide}</strong> ·{' '}
            <strong style={{ color: 'var(--accent)' }}>{sbWidth}px</strong>
          </span>
          <span>effect: {sbInd}</span>
        </div>
        <div
          data-slot="chatcn-scrollbar-preview"
          data-chat-scrollbar={sbStyle}
          data-scrollbar-side={sbSide}
          className={cn(
            'relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/75',
            sbChrome,
          )}
          style={{ ['--chat-scrollbar-size' as string]: `${sbWidth}px` }}
        >
          {sbInd === 'heroui_scroll_shadow' ? (
            <HeroScrollShadow
              ref={scrollRef}
              size={40}
              className={cn(
                'scrollbar-hide max-h-36 overflow-y-auto py-4 text-[12.5px] leading-relaxed text-[var(--fg)]/88',
                padClass,
              )}
            >
              <p className="mb-2.5">
                <strong>HeroUI v3 ScrollShadow</strong> — dynamic top &amp; bottom CSS linear-gradient masks auto-toggle via <code>data-top-scroll</code>, <code>data-bottom-scroll</code>, and <code>data-top-bottom-scroll</code>.
              </p>
              <p className="mb-2.5 text-[var(--muted)]">
                Positioned cleanly on the <strong>{sbSide}</strong> edge with {sbStyle} visual rail and {sbWidth}px handle.
              </p>
              <p className="mb-2.5 text-[var(--muted)]">
                Works over any transparent or textured chat canvas without hardcoded fade overlays.
              </p>
              <p className="font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
                heroui ScrollShadow active · {sbSide} · {sbWidth}px thumb
              </p>
            </HeroScrollShadow>
          ) : (
            <div
              ref={scrollRef}
              className={cn(
                'scrollbar-hide max-h-36 overflow-y-auto py-4 text-[12.5px] leading-relaxed text-[var(--fg)]/88',
                padClass,
              )}
            >
              <p className="mb-2.5">
                Independent <strong>Chat Page vertical scrollbar</strong> ({sbStyle}, placed on the{' '}
                <strong>{sbSide}</strong> edge, {sbWidth}px wide).
              </p>
              <p className="mb-2.5 text-[var(--muted)]">
                Supports BeUI Message Scroller capsule rail, Accent Thin, Muted Thin, and Minimal styles on either Left or Right edge.
              </p>
              <p className="mb-2.5 text-[var(--muted)]">
                Drag the thumb or scroll inside this pane to preview live rail response and placement.
              </p>
              <p className="font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
                {sbStyle} · {sbSide} side · {sbWidth}px
              </p>
            </div>
          )}
          <CompactScrollOverlay
            targetRef={scrollRef}
            minThumbPx={16}
            maxThumbPx={32}
            insetPx={6}
            chatScoped={true}
            side={sbSide}
            scrollerStyle={sbStyle}
          />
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
}

function ChatCnRunStatusPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const [phase, setPhase] = useState<AgentLivePhase>('thinking')
  const startedAt = Date.now() - 3000

  return (
    <ChatCnPreviewStage ui={ui} key={`rs-${replayTick}`}>
      <div className="flex flex-col gap-4">
        <div className="flex flex-wrap items-center gap-1.5">
          {EDITABLE_AGENT_PHASES.map((ph) => (
            <button
              key={ph.key}
              type="button"
              onClick={() => setPhase(ph.key)}
              className={cn(
                'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[11px] transition-colors',
                phase === ph.key
                  ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--fg)]'
                  : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {resolvePhaseWord(ph.key, chatSlot)}
            </button>
          ))}
        </div>
        <LiveStateStatusRow
          isRunning={true}
          phase={phase}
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
      const activityHeading = resolveAgentActivityLabel(chatSlot)
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[620px]">
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>
                heading: <strong style={{ color: 'var(--accent)' }}>{activityHeading}</strong> · box:{' '}
                <strong className="text-[var(--fg)]">{groupStyle}</strong>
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
    chatcn_background_skins: () => <ChatCnBackgroundSkinsPreview ui={ui} />,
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
    chatcn_read_aloud: () => {
      const raVar = chatSlot.chatcn_read_aloud_variant || 'icon_button'
      const raChrome = resolveComponentChrome(chatSlot, 'chatcn_read_aloud')
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
          <div className="flex flex-col gap-3">
            <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
              <span>
                style: <strong style={{ color: 'var(--accent)' }}>{raVar}</strong> · full output markdown TTS
              </span>
              <span>Animated soundwave</span>
            </div>
            <div className="flex flex-wrap items-center gap-4">
              <div className="flex items-center gap-2">
                <span className="font-mono text-[10.5px] text-[var(--muted)]">Idle:</span>
                <ReadAloud
                  text="Zenko speaks your full cleaned output markdown seamlessly in one continuous playback."
                  variant={raVar}
                  className={raChrome}
                />
              </div>
              <div className="flex items-center gap-2">
                <span className="font-mono text-[10.5px] text-[var(--muted)]">Speaking:</span>
                <ReadAloudPlayer
                  status="playing"
                  elapsed={6}
                  duration={24}
                  rate={1}
                  className={raChrome}
                  onToggle={() => {}}
                  onStop={() => {}}
                  onRateChange={() => {}}
                />
              </div>
              <div className="flex items-center gap-2">
                <span className="font-mono text-[10.5px] text-[var(--muted)]">Preparing:</span>
                <ReadAloudPlayer
                  status="loading"
                  rate={1}
                  className={raChrome}
                  onToggle={() => {}}
                  onStop={() => {}}
                  onRateChange={() => {}}
                />
              </div>
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_scroll_to_bottom: () => {
      const scrollerChrome = resolveComponentChrome(chatSlot, 'scroller')
      const btnStyle = (chatSlot.scroll_to_bottom_style || 'floating_circle') as ScrollToBottomStyle
      const btnIcon = (chatSlot.scroll_to_bottom_icon || 'arrow_down') as ScrollToBottomIconKey
      const btnPos = (chatSlot.scroll_to_bottom_position || 'center') as ScrollToBottomPosition
      const posAlign =
        btnPos === 'left'
          ? 'justify-start pl-4'
          : btnPos === 'right'
            ? 'justify-end pr-4'
            : 'justify-center'
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
          <div className="flex flex-col gap-2.5">
            <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
              <span>
                style: <strong style={{ color: 'var(--accent)' }}>{btnStyle}</strong> · icon:{' '}
                {btnIcon}
              </span>
              <span>position: {btnPos}</span>
            </div>
            <div
              data-slot="scroll-to-bottom-preview"
              data-position={btnPos}
              className="relative flex h-28 flex-col justify-between rounded-[var(--radius)] border border-[var(--border)]/70 bg-[var(--surface)]/50 p-3"
            >
              <div className="text-center font-mono text-[11.5px] text-[var(--muted)]">
                Scrolled up in conversation — click to jump to latest
              </div>
              <div className={cn('flex w-full items-center pb-0.5', posAlign)}>
                <ScrollToBottomButton
                  staticPreview
                  unreadCount={2}
                  buttonStyle={btnStyle}
                  iconKey={btnIcon}
                  className={scrollerChrome}
                />
              </div>
            </div>
          </div>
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
      const samplePersona = {
        agent_name: 'Zenko',
        persona_tagline: 'Autonomous local-first engineering partner.',
        user_name: chatSlot.empty_greeting_name || 'Aswin',
        recent_project: 'zenko-core',
        recent_session_title: 'Ship v0.1.187 skins & graph polish',
        suggested_title: `Ready when you are, ${chatSlot.empty_greeting_name || 'Aswin'}`,
        suggested_subtitle: 'Zenko is ready — pick up zenko-core or start something new.',
        mode: chatSlot.empty_greeting_mode || 'time_of_day',
        subtitle_variant: chatSlot.empty_subtitle_variant || 'classic',
        allow_agent: chatSlot.empty_greeting_allow_agent !== false,
      }
      const resolved = resolveEmptyGreeting(chatSlot, true, new Date(), samplePersona)
      const greetingAnim = chatSlot.empty_greeting_animation || 'none'
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
          <EmptyState
            key={`${greetingAnim}-${replayTick}`}
            title={resolved.title}
            description={resolved.description}
            subtitleVariant={chatSlot.empty_subtitle_variant || 'classic'}
            greetingAnimation={greetingAnim}
            personaBadge={resolved.personaBadge}
            align={(chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'}
            className={cn('min-h-0 py-8', esChrome)}
          />
        </ChatCnPreviewStage>
      )
    },
    chatcn_suggestions: () => {
      const sugVar = chatSlot.chatcn_suggestions_variant || 'chips'
      const sugChrome = resolveComponentChrome(chatSlot, 'chatcn_suggestions', { padIfStyled: 'p-2.5' })
      const previewStarters = buildEmptyStateStarters({
        chatSlot,
        recentSessions: [
          {
            id: 'preview-chat-1',
            title: 'Audit JWT auth middleware',
            channel: 'webui',
            permission_mode: 'autonomous',
            status: 'idle',
            total_tokens: 18400,
            total_cost_usd: 0.012,
            updated_at: new Date(Date.now() - 600_000).toISOString(),
            created_at: new Date(Date.now() - 3_600_000).toISOString(),
          },
          {
            id: 'preview-research-2',
            title: 'Research local Whisper & Kokoro voice latency',
            channel: 'webui',
            permission_mode: 'autonomous',
            status: 'idle',
            total_tokens: 9200,
            total_cost_usd: 0.006,
            updated_at: new Date(Date.now() - 1_800_000).toISOString(),
            created_at: new Date(Date.now() - 7_200_000).toISOString(),
          },
        ],
        projects: [
          {
            id: 'preview-proj-1',
            name: 'Zenko Core',
            icon: 'folder',
            description: 'Rust runtime & embedded WebUI',
            sort_order: 0,
            created_at: new Date(Date.now() - 86_400_000).toISOString(),
            updated_at: new Date(Date.now() - 1_200_000).toISOString(),
          },
        ],
      })
      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
          <div className={sugChrome}>
            {sugVar === 'ai_elements_suggestions' ? (
              <AiElementsSuggestions
                className="justify-center"
                items={previewStarters.map((s) => s.label)}
              />
            ) : (
              <Suggestions
                variant={sugVar === 'rows' || sugVar === 'cards' ? sugVar : 'chips'}
              >
                {previewStarters.map((s) => (
                  <Suggestion key={s.id} icon={s.icon} value={s.prompt}>
                    {s.label}
                  </Suggestion>
                ))}
              </Suggestions>
            )}
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_scrollbar: () => <ChatCnScrollbarPreview ui={ui} />,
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
    composer_focus_effect: () => <ComposerFocusEffectPreview ctx={ctx} />,
    chatcn_composer_cursor: () => <ChatCnComposerCursorPreview ui={ui} />,
    composer_autocomplete: () => <ComposerAutocompletePreview ui={ui} />,
    prompt_attach_btn: () => <PromptAttachPreview ui={ui} />,
    prompt_attach_menu: () => <PromptAttachMenuPreview ui={ui} />,
    composer_attachments: () => <ComposerAttachmentsPreview ui={ui} />,
    prompt_model_picker: () => <PromptModelPickerPreview ctx={ctx} />,
    prompt_model_menu: () => <PromptModelMenuPreview ctx={ctx} replayTick={replayTick} />,
    prompt_permission_mode: () => <PromptPermissionPreview ui={ui} />,
    prompt_permission_menu: () => <PromptPermissionMenuPreview ui={ui} replayTick={replayTick} />,
    prompt_zmode: () => <PromptZModePreview ctx={ctx} />,
    prompt_zmode_menu: () => <PromptZModeMenuPreview ctx={ctx} replayTick={replayTick} />,
    prompt_fabrickit_more_trigger: () => <PromptFabricKitMoreTriggerPreview ui={ui} />,
    prompt_fabrickit_more_menu: () => <PromptFabricKitMoreMenuPreview ui={ui} />,
    prompt_fabrickit_more: () => <PromptFabricKitMoreMenuPreview ui={ui} />,
    prompt_menu_panel: () => <PromptMenuPanelPreview ui={ui} replayTick={replayTick} />,
    chatcn_send_button: () => <ChatCnSendButtonPreview ui={ui} />,
    prompt_voice_mic: () => {
      const micVariant = chatSlot.prompt_voice_mic_variant || 'ghost_icon'
      const flowStyle = chatSlot.prompt_voice_flow_style || 'minimal_strip'
      const showModeSwitch = chatSlot.prompt_voice_mode_toggle !== false
      const micChrome = resolveComponentChrome(chatSlot, 'prompt_voice_mic')
      const micVisible = chatSlot.chatcn_show_voice_mic !== false
      const isDeck = isComposerDeckVoiceVariant(micVariant)
      const sampleBins = deterministicWaveArray(32, 1.9)
      const sampleHistory = deterministicWaveArray(44, 2.3)
      const samplePeaks = deterministicWaveArray(28, 2.7)
      const sampleFlow = {
        phase: 'listening' as const,
        speaking: true,
        elapsedMs: 6000,
        bins: sampleBins.slice(0, 16),
        committedWordCount: 8,
        latencyMs: 178,
        transport: 'native_rust_pcm',
        providerLabel: 'Local Rust Whisper',
        stop: () => {},
      }

      const deckPreviewMap: Record<string, () => React.ReactNode> = {
        beui_voice_note: () => (
          <div className="flex flex-col gap-1.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              Composer Voice Bar (Live Recording)
            </span>
            <BeuiVoiceNoteBar
              phase="recording"
              elapsedMs={8000}
              history={sampleHistory}
              providerLabel="Local Rust Whisper"
              chromeClassName={micChrome}
              className="mx-0 my-0"
            />
          </div>
        ),
        composer_deck_recorder: () => (
          <div className="flex flex-col gap-1.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
              Full-Composer Voice Deck (32-bar Visualizer)
            </span>
            <ComposerDeckRecorderBar
              phase="recording"
              elapsedMs={14000}
              bins={sampleBins}
              interimText="Summarize the latest cargo workspace benchmarks…"
              providerLabel="Local Rust Whisper"
              chromeClassName={micChrome}
              className="mx-0 my-0"
            />
          </div>
        ),
        assistant_ui_composer_voice: () => (
          <div className="flex flex-col gap-2">
            <div className="flex flex-col gap-1">
              <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Recording State
              </span>
              <AssistantUiComposerVoiceBar
                phase="recording"
                elapsedMs={6000}
                bins={sampleBins}
                interimText="Refactor the SQLite memory pool…"
                chromeClassName={micChrome}
                className="mx-0 my-0"
              />
            </div>
            <div className="flex flex-col gap-1">
              <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Transcribing State
              </span>
              <AssistantUiComposerVoiceBar
                phase="transcribing"
                elapsedMs={6000}
                bins={sampleBins}
                chromeClassName={micChrome}
                className="mx-0 my-0"
              />
            </div>
          </div>
        ),
        tweenly_ai_recorder: () => (
          <div className="flex flex-col gap-2">
            <div className="flex flex-col gap-1">
              <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Live Capture (Pause / Resume)
              </span>
              <TweenlyAiRecorderBar
                phase="recording"
                elapsedMs={11000}
                history={sampleHistory}
                canPause
                chromeClassName={micChrome}
                className="mx-0 my-0"
                previewMode
              />
            </div>
            <div className="flex flex-col gap-1">
              <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                Playback Review (Scrubbable Waveform)
              </span>
              <TweenlyAiRecorderBar
                phase="review"
                elapsedMs={11000}
                history={sampleHistory}
                reviewPeaks={samplePeaks}
                reviewDurationMs={11000}
                chromeClassName={micChrome}
                className="mx-0 my-0"
                previewMode
              />
            </div>
          </div>
        ),
      }
      const renderDeckPreview = deckPreviewMap[micVariant]

      return (
        <ChatCnPreviewStage ui={ui} maxWidth="max-w-[580px]">
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
              <span>
                flow: <strong style={{ color: 'var(--accent)' }}>{flowStyle}</strong> · recorder:{' '}
                <strong style={{ color: 'var(--accent)' }}>{micVariant}</strong>
              </span>
              <span>{micVisible ? 'visible in composer' : 'hidden'}</span>
            </div>

            <div className={cn('flex flex-col gap-3', !micVisible && 'opacity-40')}>
              <div className="flex flex-col gap-1.5 rounded-[var(--radius)] border border-[var(--border)]/80 bg-[var(--bg)]/60 pt-2.5 pb-1">
                <div className="px-3 text-[13px] leading-relaxed text-[var(--fg)]">
                  <span>Refactor the SQLite memory pool</span>
                  <span className="text-[var(--muted)]/65"> and run the workspace tests</span>
                </div>
                <VoiceFlowStrip
                  flow={sampleFlow}
                  styleVariant={flowStyle}
                  chromeClassName={micChrome}
                  onSwitchToRecorder={() => {}}
                />
              </div>

              <div className="flex flex-wrap items-center gap-4">
                {showModeSwitch ? (
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-[10.5px] text-[var(--muted)]">Switch:</span>
                    <VoiceModeQuickSwitch mode="live_flow" onChangeMode={() => {}} />
                  </div>
                ) : null}
                <div className="flex items-center gap-2">
                  <span className="font-mono text-[10.5px] text-[var(--muted)]">Idle:</span>
                  <VoiceMicButton
                    variant={micVariant}
                    className={micChrome}
                    onTranscript={() => {}}
                  />
                </div>
                <div className="flex items-center gap-2">
                  <span className="font-mono text-[10.5px] text-[var(--muted)]">
                    {isDeck ? 'Active Trigger:' : 'Recording:'}
                  </span>
                  <VoiceMicButton
                    variant={micVariant}
                    className={micChrome}
                    previewRecording
                    onTranscript={() => {}}
                  />
                </div>
              </div>

              {renderDeckPreview ? renderDeckPreview() : null}
            </div>
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_reasoning_effort: () => <ChatCnReasoningEffortPreview ui={ui} />,
    chatcn_context_meter: () => {
      const meterChrome = resolveComponentChrome(chatSlot, 'context_meter')
      const menuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
      const menuStyle = (chatSlot.context_meter_menu_style ||
        'detailed_breakdown') as ContextMeterMenuStyleKey
      const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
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
              Trigger gauge only — click to open your independently styled Context Meter Menu
            </span>
            <ContextMeterControl
              used={68_400}
              limit={200_000}
              segments={sampleSegments}
              model={ctx.activeModel || 'claude-sonnet-4-6'}
              triggerVariant={variant}
              menuStyle={menuStyle}
              menuAnimation={menuAnim}
              side="bottom"
              triggerClassName={meterChrome}
              menuClassName={menuChrome}
            />
          </div>
        </ChatCnPreviewStage>
      )
    },
    chatcn_context_meter_menu: () => {
      const menuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
      const menuStyle = (chatSlot.context_meter_menu_style ||
        'detailed_breakdown') as ContextMeterMenuStyleKey
      const menuAnim = resolveGlobalMenuOpenAnimation(ui.surface, chatSlot)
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
              <ContextMeterMenuContent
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

    // ── Live Activity & Reasoning ────────────────────────────────────────────
    chatcn_thinking_indicator: () => (
      <ChatCnPreviewStage ui={ui} key={`ti-${replayTick}`}>
        <ThinkingAnimationRow
          phase="thinking"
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
      const streamStyle = normalizeReasoningStreamStyle(chatSlot.chatcn_reasoning_stream_style)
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
                  <Brain aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)] animate-pulse" />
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
      const rawVar = normalizeReasoningVariant(chatSlot.chatcn_reasoning_variant)
      const liveVis = chatSlot.chatcn_reasoning_live_visibility || 'auto_collapse'
      const previewOpen = liveVis !== 'always_hide'
      const chrome = resolveComponentChrome(chatSlot, 'reasoning', { padIfStyled: 'px-3 py-2' })
      const liveVisLabel =
        liveVis === 'always_hide'
          ? 'Always Hide (Collapsed while thinking)'
          : liveVis === 'always_show'
            ? 'Always Show (Stays expanded)'
            : 'Show while thinking → Auto-hide'
      return (
        <ChatCnPreviewStage ui={ui} key={`r-${rawVar}-${liveVis}-${replayTick}`}>
          <div className="mb-2 flex items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
            <span>
              style: <strong style={{ color: 'var(--accent)' }}>{rawVar}</strong>
            </span>
            <span data-slot="reasoning-visibility-badge">{liveVisLabel}</span>
          </div>
          {rawVar === 'terminal_monologue' ? (
            <div
              data-reasoning-variant="terminal_monologue"
              data-live-visibility={liveVis}
              className={cn(
                'rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/85 px-3 py-2 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]',
                chrome,
              )}
            >
              <div className="flex items-center justify-between text-[10px] uppercase tracking-wider">
                <span className="text-[var(--accent)]">$ thought</span>
                <span>2.0s</span>
              </div>
              {previewOpen ? <div className="mt-1 whitespace-pre-wrap">{SAMPLE_THOUGHT}</div> : null}
            </div>
          ) : rawVar === 'kokonut_reasoning' ? (
            <KokonutReasoning
              title="Thought process"
              content={SAMPLE_THOUGHT}
              durationLabel="2.0s"
              defaultOpen={previewOpen}
              autoOpenOnStream={liveVis !== 'always_hide'}
              className={chrome}
            />
          ) : (
            <Reasoning
              text={SAMPLE_THOUGHT}
              state={liveVis === 'auto_collapse' ? 'streaming' : 'done'}
              durationMs={2000}
              variant={rawVar === 'inline' || rawVar === 'card' ? rawVar : 'minimal'}
              defaultOpen={previewOpen}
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
    'chatcn_background_skins',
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
    'chatcn_empty_state',
    'chatcn_suggestions',
    'composer_rim_loader',
    'chatcn_link_hover',
    'chatcn_checkbox',
    'uistacks_connectors_strip',
    'uistacks_prompt_attachments',
    'uistacks_mention_prompt',
    'chatcn_trace',
    'chatcn_scroll_to_bottom',
    'chatcn_scrollbar',
    'chatcn_prompt_input',
    'composer_focus_effect',
    'chatcn_composer_cursor',
    'composer_autocomplete',
    'prompt_attach_btn',
    'prompt_attach_menu',
    'composer_attachments',
    'prompt_model_picker',
    'prompt_model_menu',
    'prompt_permission_mode',
    'prompt_permission_menu',
    'prompt_zmode',
    'prompt_zmode_menu',
    'prompt_fabrickit_more_trigger',
    'prompt_fabrickit_more_menu',
    'prompt_fabrickit_more',
    'prompt_menu_panel',
    'chatcn_mention_menu',
    'chatcn_slash_menu',
    'chatcn_mode_switcher',
    'chatcn_send_button',
    'prompt_voice_mic',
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
