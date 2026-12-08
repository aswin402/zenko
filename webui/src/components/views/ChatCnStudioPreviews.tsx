/**
 * Official ChatCN Studio Previews (Modes, Surface Chrome, Messages, Composer,
 * Live Activity, plus delegation to `ChatCnRichPreviews` for all Rich Content,
 * Specialized Tools, Planning, Agents, and Notices).
 */
import { useEffect, useState, type ReactNode } from 'react'
import { FolderSearch, Pencil, RotateCcw, Terminal } from 'lucide-react'
import type {
  ModelInfo,
  ProviderDescriptor,
  ReasoningEffort as ZenkoReasoningEffort,
  UiCustomization,
  ZModeDescriptor,
} from '@/lib/types'
import { ChatCnAgentFlow } from '@/components/chat/ChatStream'
import { PromptComposer } from '@/components/chat/PromptComposer'
import { AssistantMessageFooter } from '@/components/chat/ChatElements'
import { ThinkingDepthInlineSection } from '@/components/chat/ThinkingControl'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  ChatCnPreviewStage,
  renderChatCnRichStudioPreview,
} from '@/components/views/ChatCnRichPreviews'
import {
  Message,
  MessageAvatar,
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
import { ConversationDivider } from '@/components/ui/chatcn/conversation-divider'
import { Checkpoint } from '@/components/ui/chatcn/checkpoint'
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { SendButton } from '@/components/ui/chatcn/send-button'
import { ContextMeter } from '@/components/ui/chatcn/context-meter'
import { InlineChip } from '@/components/ui/chatcn/inline-chip'
import { Reasoning, type ReasoningVariant } from '@/components/ui/chatcn/reasoning'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { StreamingCaret } from '@/components/ui/chatcn/streaming-caret'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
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
  'Checking the production runs query first. If `getRuns` joins all logs eagerly, pagination alone will not fix latency until we strip the log join.'

const SAMPLE_DIFF = `--- a/src/lib/runs.ts
+++ b/src/lib/runs.ts
@@ -14,7 +14,7 @@
 export async function getRuns() {
-  return db.runs.findMany({ include: { logs: true } })
+  return db.runs.findMany({ take: 20, orderBy: { createdAt: "desc" } })
 }`

const SAMPLE_TOOLS_1: NormalizedToolStep[] = [
  {
    id: 't1',
    name: 'search_files',
    args_preview: '{"path":"src","query":"getRuns"}',
    status: 'ok',
    duration_ms: 632,
    content: 'src/lib/runs.ts:14  export async function getRuns()',
  },
  {
    id: 't2',
    name: 'read_file',
    args_preview: '{"path":"src/lib/runs.ts"}',
    status: 'ok',
    duration_ms: 551,
    content: 'export async function getRuns() {\n  return db.runs.findMany({ include: { logs: true } })\n}',
  },
]

const SAMPLE_TOOLS_2: NormalizedToolStep[] = [
  {
    id: 't3',
    name: 'edit_file',
    args_preview: '{"path":"src/lib/runs.ts"}',
    status: 'ok',
    duration_ms: 808,
    diff: SAMPLE_DIFF,
    content: 'Updated src/lib/runs.ts (+1 -1)',
  },
  {
    id: 't4',
    name: 'shell_exec',
    args_preview: '{"command":"pnpm test --filter web"}',
    status: 'ok',
    duration_ms: 1900,
    content: '✓ runs.test.ts (4 tests) 312ms\nAll tests passed.',
  },
]

const SAMPLE_TIMELINE: ExecutionTimelineEntry[] = [
  { id: 's-think', kind: 'thinking', text: SAMPLE_THOUGHT, durationMs: 2000 },
  { id: 's-tools-1', kind: 'tools', tools: SAMPLE_TOOLS_1 },
  {
    id: 's-note',
    kind: 'note',
    text: 'Found it. `getRuns` loads every run with all of its logs, about 18,000 rows in production, and the page only shows the latest 20 without any logs.',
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

  useEffect(() => {
    setStep(0)
    const timers = [
      window.setTimeout(() => setStep(1), 650),
      window.setTimeout(() => setStep(2), 1450),
      window.setTimeout(() => setStep(3), 2300),
    ]
    return () => timers.forEach((t) => window.clearTimeout(t))
  }, [mode, replayTick])

  const isCalm = mode === 'calm_status'
  const isVertical = mode === 'vertical_stream'

  const userPrompt = isCalm
    ? 'Why do springs feel better than easing curves?'
    : 'The runs page still takes about 4 seconds to load in production. Can you find out why and fix it?'

  const verticalThinking =
    step === 0
      ? SAMPLE_THOUGHT.slice(0, 64)
      : step === 1
        ? SAMPLE_THOUGHT.slice(0, 128)
        : SAMPLE_THOUGHT

  const calmText =
    step === 0
      ? 'Springs feel natural because they **carry velocity**.'
      : step === 1
        ? 'Springs feel natural because they **carry velocity**. Interrupt one mid-flight and it picks up right where it was.'
        : CALM_STREAM_TEXT

  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-5">
        <Message from="user" layout={layout}>
          {chatSlot.chatcn_show_avatars ? <MessageAvatar name="You" /> : null}
          <MessageContent>{userPrompt}</MessageContent>
        </Message>

        <Message from="assistant" layout={layout} state={step < 3 ? 'streaming' : 'done'} latest>
          {chatSlot.chatcn_show_avatars ? <MessageAvatar name="Zenko" variant="motif" /> : null}
          <MessageContent>
            <ChatCnAgentFlow
              mode={mode}
              timeline={SAMPLE_TIMELINE}
              aggregatedThinking={isVertical ? verticalThinking : SAMPLE_THOUGHT}
              aggregatedTools={[...SAMPLE_TOOLS_1, ...SAMPLE_TOOLS_2]}
              finalText={
                isCalm
                  ? calmText
                  : isVertical
                    ? step >= 2
                      ? 'Fixed `getRuns` by removing the eager `logs` join and limiting the query to 20 rows. Latency dropped from ~4 s to 140 ms.'
                      : ''
                    : ''
              }
              isLive={true}
              isRunning={step < 3}
              startedAt={Date.now() - 3000}
              thoughtDurationMs={2000}
              chatSlot={chatSlot}
            />
          </MessageContent>
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnSurfaceChromePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  return (
    <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
      <div className="flex flex-col gap-4">
        <Message from="user" layout={layout}>
          <MessageContent>Show how borders, corners, and surface backgrounds look together.</MessageContent>
        </Message>
        <div className="rounded-chatcn-lg bg-chatcn-card p-4 shadow-chatcn-sm">
          <div className="chatcn-text-14 font-medium text-chatcn-fg">ChatCN Surface Card</div>
          <p className="mt-1 chatcn-text-13 text-chatcn-fg-muted">
            Borders, corner radius, canvas backdrop, and surface fill all bind live to your global
            60/30/10 theme tokens.
          </p>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnMessagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  const [branchIdx, setBranchIdx] = useState(1)

  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-col gap-5">
        <Message from="user" layout={layout}>
          {chatSlot.chatcn_show_avatars ? <MessageAvatar name="You" /> : null}
          <MessageContent>Summarize the database index changes we just shipped.</MessageContent>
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
          {chatSlot.chatcn_show_avatars ? <MessageAvatar name="Zenko" variant="motif" /> : null}
          <MessageContent>
            Added a composite index on `(workspace_id, created_at DESC)` and trimmed the eager log
            join, cutting P95 latency by 96%.
          </MessageContent>
          {chatSlot.chatcn_show_meta ? (
            <MessageMeta
              time={new Date().toISOString()}
              model="claude-sonnet-4-6"
              tokens={412}
              durationMs={1840}
            />
          ) : null}
          <MessageActions>
            <MessageActionCopy value="Added a composite index..." />
            <MessageAction label="Regenerate">
              <RotateCcw className="size-3.5" />
            </MessageAction>
          </MessageActions>
        </Message>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnPromptInputPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const [draft, setDraft] = useState('@workspace Audit startup memory usage')
  const [perm, setPerm] = useState<'autonomous' | 'balanced' | 'strict' | 'plan'>('autonomous')

  return (
    <ChatCnPreviewStage ui={ctx.ui} maxWidth="max-w-full">
      <div className="w-full min-w-0 overflow-x-hidden">
        <PromptComposer
          compactWrapper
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
          chatSlot={ctx.ui.components.chat_page}
          contentWidth={ctx.ui.components.chat_page.content_width}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnSendButtonPreview({ ui }: { ui: UiCustomization }) {
  const shape = (ui.components.chat_page.chatcn_send_button_shape || 'round') as 'round' | 'square'
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="flex flex-wrap items-center gap-6">
        <div className="flex items-center gap-2">
          <SendButton status="idle" empty shape={shape} />
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Empty</span>
        </div>
        <div className="flex items-center gap-2">
          <SendButton status="idle" empty={false} shape={shape} />
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Ready</span>
        </div>
        <div className="flex items-center gap-2">
          <SendButton status="submitting" shape={shape} />
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Submitting</span>
        </div>
        <div className="flex items-center gap-2">
          <SendButton status="streaming" shape={shape} />
          <span className="chatcn-text-12 text-chatcn-fg-subtle">Streaming / Stop</span>
        </div>
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnReasoningEffortPreview({ ui }: { ui: UiCustomization }) {
  const [effort, setEffort] = useState<ZenkoReasoningEffort | null>('medium')
  const selectorStyle = ui.components.composer.thinking_selector_style || 'grid_pills'
  return (
    <ChatCnPreviewStage ui={ui}>
      <div className="w-full min-w-0">
        <ThinkingDepthInlineSection
          value={effort}
          onChange={setEffort}
          selectorStyle={selectorStyle}
        />
      </div>
    </ChatCnPreviewStage>
  )
}

function ChatCnRunStatusPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const variant = (ui.components.chat_page.chatcn_run_status_variant || 'plain') as 'plain' | 'badge'
  const startedAt = Date.now() - 3000

  return (
    <ChatCnPreviewStage ui={ui} key={`rs-${replayTick}`}>
      <div className="flex flex-col gap-4">
        {variant === 'badge' ? (
          <RunStatus status="running" label="Writing" startedAt={startedAt} />
        ) : (
          <div className="chatcn-text-14 flex items-center gap-2">
            <Pencil className="size-3.5 text-chatcn-fg-subtle" />
            <ShimmerText active={true}>Writing</ShimmerText>
            <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">3s</span>
          </div>
        )}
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
    // ── Modes & Surface Chrome ───────────────────────────────────────────────
    chatcn_mode_overview: () => <ChatCnModeOverviewPreview ui={ui} replayTick={replayTick} />,
    chatcn_surface_chrome: () => <ChatCnSurfaceChromePreview ui={ui} />,

    // ── Messages & Conversation ──────────────────────────────────────────────
    chatcn_message: () => <ChatCnMessagePreview ui={ui} />,
    chatcn_message_parts: () => (
      <ChatCnPreviewStage ui={ui}>
        <MessageParts
          toolVariant={(chatSlot.chatcn_tool_variant || 'inline') as 'inline' | 'card'}
          message={{
            id: 'demo-parts',
            role: 'assistant',
            parts: [
              { type: 'reasoning', text: SAMPLE_THOUGHT, state: 'done' },
              {
                type: 'text',
                text: 'Structured parts sequence reasoning, tool outputs, and prose cleanly in order.',
              },
            ],
          }}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_message_actions: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <p className="chatcn-text-14 text-chatcn-fg">
            Added the composite index and trimmed the eager log join, cutting P95 latency to 140 ms.
          </p>
          <AssistantMessageFooter
            style={chatSlot.message_actions_style || 'aui_message_actions'}
            citationsStyle={chatSlot.citations_style || 'beui_citations'}
            text="Added the composite index and trimmed the eager log join, cutting P95 latency to 140 ms."
            citations={[]}
            tokenMeta={
              <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                1.4k tok · 820 cached · $0.0042
              </span>
            }
            onRegenerate={() => {}}
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_message_feedback: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-2">
          <span className="chatcn-text-13 text-chatcn-fg-muted">
            Click thumbs down to test reason selection ({chatSlot.chatcn_feedback_mode || 'chips'})
          </span>
          <MessageFeedback
            reasonMode={(chatSlot.chatcn_feedback_mode || 'chips') as 'chips' | 'popover'}
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_read_aloud: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex items-center justify-between gap-3">
          <span className="chatcn-text-13 text-chatcn-fg-muted">
            Click to play via native Web Speech API
          </span>
          <ReadAloud text="Zenko is running smoothly with your active global theme." />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_scroll_to_bottom: () => (
      <ChatCnPreviewStage ui={ui}>
        <Conversation className="relative h-24 rounded-chatcn-md bg-chatcn-surface/50">
          <div className="flex h-full items-center justify-center chatcn-text-12 text-chatcn-fg-subtle">
            Scrolled up in conversation
          </div>
          <ScrollToBottom visible showUnread />
        </Conversation>
      </ChatCnPreviewStage>
    ),
    chatcn_conversation_divider: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-col gap-4">
          <ConversationDivider>Today</ConversationDivider>
          <ConversationDivider>New messages</ConversationDivider>
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_checkpoint: () => (
      <ChatCnPreviewStage ui={ui}>
        <Checkpoint
          label="Before refactoring ChatStream"
          time="2m ago"
          messages={4}
          files={[
            { path: 'webui/src/components/chat/ChatStream.tsx', additions: 142, deletions: 48 },
            { path: 'webui/src/components/chat/PromptComposer.tsx', additions: 34, deletions: 12 },
          ]}
          onRestore={() => {}}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_empty_state: () => (
      <ChatCnPreviewStage ui={ui} maxWidth="max-w-[660px]">
        <EmptyState
          title="What are we building?"
          description="Ask Zenko anything — code, debug, research, or orchestrate tasks."
          align={(chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'}
          className="min-h-0 py-8"
        >
          <Suggestions
            variant={(chatSlot.chatcn_suggestions_variant || 'chips') as 'chips' | 'rows' | 'cards'}
            className="mt-6"
          >
            <Suggestion icon={<FolderSearch className="size-3.5" />} value="Inspect workspace">
              Inspect this workspace
            </Suggestion>
            <Suggestion icon={<Terminal className="size-3.5" />} value="Check git diff">
              Check git status &amp; diff
            </Suggestion>
          </Suggestions>
        </EmptyState>
      </ChatCnPreviewStage>
    ),

    // ── Composer & Controls ──────────────────────────────────────────────────
    chatcn_prompt_input: () => <ChatCnPromptInputPreview ctx={ctx} />,
    chatcn_send_button: () => <ChatCnSendButtonPreview ui={ui} />,
    chatcn_reasoning_effort: () => <ChatCnReasoningEffortPreview ui={ui} />,
    chatcn_context_meter: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-wrap items-center justify-between gap-4">
          <span className="chatcn-text-13 text-chatcn-fg-muted">
            Click gauge to inspect segmented breakdown
          </span>
          <ContextMeter
            limit={200_000}
            used={68_400}
            variant={(chatSlot.chatcn_context_meter_variant || 'ring') as 'ring' | 'bar'}
            model={ctx.activeModel || 'claude-sonnet-4-6'}
            breakdown={[
              { key: 'system', label: 'System (KV frozen)', tokens: 14_200 },
              { key: 'memory', label: 'Memory & Skills', tokens: 12_800 },
              { key: 'tools', label: 'Tools', tokens: 9_400 },
              { key: 'messages', label: 'History', tokens: 32_000 },
            ]}
          />
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_inline_chip: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex flex-wrap items-center gap-2">
          <InlineChip kind="folder" label="@workspace" onRemove={() => {}} />
          <InlineChip kind="symbol" label="@memories" onRemove={() => {}} />
          <InlineChip kind="command" label="@skills" onRemove={() => {}} />
          <InlineChip kind="file" label="ChatStream.tsx" onRemove={() => {}} />
        </div>
      </ChatCnPreviewStage>
    ),

    // ── Live Activity & Reasoning ────────────────────────────────────────────
    chatcn_thinking_indicator: () => (
      <ChatCnPreviewStage ui={ui} key={`ti-${replayTick}`}>
        <ThinkingIndicator
          active={true}
          variant={(chatSlot.chatcn_thinking_variant || 'label') as ThinkingIndicatorVariant}
          label="Thinking"
          startedAt={Date.now() - 2000}
          delay={0}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_streaming_caret: () => (
      <ChatCnPreviewStage ui={ui}>
        <div className="flex items-center gap-6 chatcn-text-14 text-chatcn-fg">
          <span className="inline-flex items-center gap-1.5">
            Active streaming <StreamingCaret status="streaming" />
          </span>
          <span className="inline-flex items-center gap-1.5 text-chatcn-fg-muted">
            Waiting for token <StreamingCaret status="waiting" />
          </span>
        </div>
      </ChatCnPreviewStage>
    ),
    chatcn_reasoning: () => (
      <ChatCnPreviewStage ui={ui} key={`r-${replayTick}`}>
        <Reasoning
          text={SAMPLE_THOUGHT}
          state="done"
          durationMs={2000}
          variant={(chatSlot.chatcn_reasoning_variant || 'minimal') as ReasoningVariant}
          defaultOpen={(chatSlot.chatcn_reasoning_variant || 'minimal') !== 'minimal'}
        />
      </ChatCnPreviewStage>
    ),
    chatcn_run_status: () => <ChatCnRunStatusPreview ui={ui} replayTick={replayTick} />,
    chatcn_trace: () => (
      <ChatCnPreviewStage ui={ui}>
        <Trace density={(chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'}>
          <TraceStep status="done" label="Search code" detail="src/lib/runs.ts" durationMs={420} />
          <TraceStep status="done" label="Read file" detail="src/lib/runs.ts" durationMs={118} />
          <TraceStep status="running" label="Run tests" detail="cargo test --workspace" />
        </Trace>
      </ChatCnPreviewStage>
    ),
    chatcn_trace_group: () => (
      <ChatCnPreviewStage ui={ui}>
        <TraceGroup
          status="done"
          title="3 tool calls"
          durationMs={1240}
          defaultOpen
        >
          <Trace density={(chatSlot.chatcn_trace_density || 'default') as 'default' | 'compact'}>
            <TraceStep status="done" label="Search code" detail="getRuns" durationMs={410} />
            <TraceStep status="done" label="Edit file" detail="src/lib/runs.ts" durationMs={220} />
            <TraceStep status="done" label="Run tests" detail="4 passed" durationMs={610} />
          </Trace>
        </TraceGroup>
      </ChatCnPreviewStage>
    ),
  }

  const fn = MAP[previewKey]
  if (fn) return fn()
  return renderChatCnRichStudioPreview(previewKey, ui, replayTick)
}
