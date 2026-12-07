import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { FolderSearch, Pencil, RotateCcw, Terminal } from 'lucide-react'
import type { ModelInfo, ProviderDescriptor, UiCustomization, ZModeDescriptor } from '@/lib/types'
import { ChatCnAgentFlow } from '@/components/chat/ChatStream'
import { PromptComposer } from '@/components/chat/PromptComposer'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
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
import { BranchNavigator } from '@/components/ui/chatcn/branch-navigator'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { Reasoning, type ReasoningVariant } from '@/components/ui/chatcn/reasoning'
import { ToolCall } from '@/components/ui/chatcn/tool-call'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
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

const MARKDOWN_SAMPLE = `### Query Optimization Summary

Removed the eager \`logs\` join from \`getRuns()\` and capped the page query to the latest **20** rows.

\`\`\`ts
export async function getRuns() {
  return db.runs.findMany({
    take: 20,
    orderBy: { createdAt: "desc" },
  })
}
\`\`\`

| Metric | Before | After |
| :--- | ---: | ---: |
| Rows scanned | 18,000 | 20 |
| Load latency | 4.1 s | 42 ms |`

function ChatCnModeOverviewPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const mode = (chatSlot.chatcn_mode || 'interleaved') as
    | 'interleaved'
    | 'calm_status'
    | 'vertical_stream'
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  const showAvatars = Boolean(chatSlot.chatcn_show_avatars)

  const [step, setStep] = useState(0)
  const [startedAt, setStartedAt] = useState(() => Date.now())

  useEffect(() => {
    setStep(0)
    setStartedAt(Date.now())
    const timers = [
      window.setTimeout(() => setStep(1), 650),
      window.setTimeout(() => setStep(2), 1450),
      window.setTimeout(() => setStep(3), 2350),
      window.setTimeout(() => setStep(4), 3300),
    ]
    return () => timers.forEach(window.clearTimeout)
  }, [mode, replayTick])

  const isRunning = step < 4
  const calmWords = useMemo(() => CALM_STREAM_TEXT.split(' '), [])
  const visibleCalmText =
    step === 0
      ? ''
      : step === 1
        ? calmWords.slice(0, 12).join(' ')
        : step === 2
          ? calmWords.slice(0, 22).join(' ')
          : step === 3
            ? calmWords.slice(0, 30).join(' ')
            : CALM_STREAM_TEXT

  const visibleTimeline =
    step === 0
      ? [{ id: 's-think', kind: 'thinking' as const, text: SAMPLE_THOUGHT, active: true }]
      : step === 1
        ? SAMPLE_TIMELINE.slice(0, 2)
        : step === 2
          ? SAMPLE_TIMELINE.slice(0, 3)
          : SAMPLE_TIMELINE

  const visibleTools =
    step === 0 ? [] : step < 3 ? SAMPLE_TOOLS_1 : [...SAMPLE_TOOLS_1, ...SAMPLE_TOOLS_2]

  const finalText =
    mode === 'calm_status'
      ? visibleCalmText
      : step >= 4
        ? 'Fixed `getRuns()` to fetch only the latest 20 runs without eager logs. Load time dropped from **4.1 s** to **42 ms** and all tests pass.'
        : ''

  const userPrompt =
    mode === 'calm_status'
      ? 'Why do springs feel better than easing curves?'
      : 'The runs page still takes about 4 seconds to load in production. Can you find out why and fix it?'

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-5 rounded-chatcn-xl bg-chatcn-bg p-5 shadow-chatcn-border">
      <Message from="user" layout={layout}>
        {showAvatars ? <MessageAvatar name="You" /> : null}
        <MessageContent>{userPrompt}</MessageContent>
      </Message>

      <Message from="assistant" layout={layout} state={isRunning ? 'streaming' : 'done'} latest>
        {showAvatars ? <MessageAvatar name="Zenko" variant="motif" /> : null}
        <MessageContent>
          <ChatCnAgentFlow
            mode={mode}
            timeline={visibleTimeline}
            aggregatedThinking={SAMPLE_THOUGHT}
            aggregatedTools={visibleTools}
            finalText={finalText}
            isLive={true}
            isRunning={isRunning}
            startedAt={startedAt}
            thoughtDurationMs={2000}
            chatSlot={chatSlot}
          />
        </MessageContent>
      </Message>
    </div>
  )
}

function ChatCnThinkingIndicatorPreview({
  ui,
  replayTick = 0,
}: {
  ui: UiCustomization
  replayTick?: number
}) {
  const variant = (ui.components.chat_page.chatcn_thinking_variant || 'label') as ThinkingIndicatorVariant
  const [startedAt, setStartedAt] = useState(() => Date.now() - 2000)

  useEffect(() => {
    setStartedAt(Date.now() - 2000)
  }, [variant, replayTick])

  return (
    <div className="flex w-full max-w-[520px] flex-col gap-4 rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border">
      <ThinkingIndicator
        key={`${variant}-${replayTick}`}
        active={true}
        variant={variant}
        label="Thinking"
        startedAt={startedAt}
        delay={0}
      />
      <ThinkingIndicator
        key={`search-${variant}-${replayTick}`}
        active={true}
        variant={variant}
        label="Searching codebase"
        startedAt={startedAt}
        delay={0}
      />
    </div>
  )
}

function ChatCnReasoningPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const variant = (ui.components.chat_page.chatcn_reasoning_variant || 'minimal') as ReasoningVariant
  return (
    <div
      key={`${variant}-${replayTick}`}
      className="flex w-full max-w-[580px] flex-col gap-4 rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border"
    >
      <Reasoning
        text={SAMPLE_THOUGHT}
        state="done"
        durationMs={2000}
        variant={variant}
        defaultOpen={variant !== 'minimal'}
      />
      <Reasoning
        text={SAMPLE_THOUGHT}
        state="streaming"
        startedAt={Date.now() - 3000}
        variant={variant}
        defaultOpen={false}
      />
    </div>
  )
}

function ChatCnToolCallPreview({ ui }: { ui: UiCustomization }) {
  const variant = (ui.components.chat_page.chatcn_tool_variant || 'inline') as 'inline' | 'card'
  const [approvalDecision, setApprovalDecision] = useState<
    { approved: boolean; scope?: 'once' | 'always'; reason?: string } | undefined
  >(undefined)

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-1.5 rounded-chatcn-xl bg-chatcn-bg p-5 shadow-chatcn-border">
      <ToolCall
        name="search_files"
        title="Search code"
        detail="src"
        state="output-available"
        variant={variant}
        durationMs={632}
        input={{ path: 'src', query: 'getRuns' }}
        output="src/lib/runs.ts:14  export async function getRuns()"
      />
      <ToolCall
        name="read_file"
        title="Read file"
        detail="src/lib/runs.ts"
        state="output-available"
        variant={variant}
        durationMs={551}
        input={{ path: 'src/lib/runs.ts' }}
        output={'export async function getRuns() {\n  return db.runs.findMany({ include: { logs: true } })\n}'}
      />
      <ToolCall
        name="edit_file"
        title="Edit file"
        detail="src/lib/runs.ts"
        state={approvalDecision ? (approvalDecision.approved ? 'output-available' : 'output-denied') : 'approval-requested'}
        variant={variant}
        durationMs={approvalDecision?.approved ? 808 : undefined}
        input={{ path: 'src/lib/runs.ts', limit: 20 }}
        decision={approvalDecision}
        approval={
          approvalDecision
            ? undefined
            : { id: 'preview-app', reason: 'Limit the runs query to the latest 20 rows.' }
        }
        onApprove={(_id, scope) => setApprovalDecision({ approved: true, scope })}
        onDeny={(_id, reason) => setApprovalDecision({ approved: false, reason })}
      />
    </div>
  )
}

function ChatCnRunStatusPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const variant = (ui.components.chat_page.chatcn_run_status_variant || 'plain') as 'plain' | 'badge'
  const [startedAt, setStartedAt] = useState(() => Date.now() - 3000)

  useEffect(() => {
    setStartedAt(Date.now() - 3000)
  }, [variant, replayTick])

  return (
    <div className="flex w-full max-w-[580px] flex-col gap-3 rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border">
      {variant === 'badge' ? (
        <div className="flex flex-wrap items-center gap-2">
          <RunStatus status="running" label="Writing" startedAt={startedAt} variant="badge" />
          <RunStatus status="done" label="Done" durationMs={3200} variant="badge" />
        </div>
      ) : (
        <div className="chatcn-text-14 flex h-6 items-center gap-2 select-none">
          <Pencil aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
          <ShimmerText active={true}>Writing</ShimmerText>
          <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">3s</span>
        </div>
      )}
      <Markdown
        streaming={true}
        cadence={ui.components.chat_page.chatcn_streaming_cadence !== false}
        caret={ui.components.chat_page.chatcn_streaming_caret !== false}
        density={(ui.components.chat_page.chatcn_markdown_density || 'default') as 'default' | 'comfortable'}
      >
        {'Springs feel natural because they **carry velocity**. Interrupt one mid-flight and it picks up right where it was.\n\n1. Use'}
      </Markdown>
    </div>
  )
}

function ChatCnMessagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const layout = (chatSlot.chatcn_message_layout || 'auto') as MessageLayout
  const showAvatars = Boolean(chatSlot.chatcn_show_avatars)
  const showMeta = Boolean(chatSlot.chatcn_show_meta)
  const [branchIdx, setBranchIdx] = useState(1)

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-5 rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border">
      <Message from="user" layout={layout}>
        {showAvatars ? <MessageAvatar name="You" /> : null}
        <MessageContent>Can we inspect the SQLite WAL cache settings?</MessageContent>
        {showMeta ? <MessageMeta time={Date.now() - 60_000} /> : null}
      </Message>
      <Message from="assistant" layout={layout} latest>
        {showAvatars ? <MessageAvatar name="Zenko" variant="motif" /> : null}
        <MessageContent>
          <Markdown density={(chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'}>
            {'SQLite runs in **WAL mode** with a bounded 8 MB page cache and automatic busy timeouts.'}
          </Markdown>
        </MessageContent>
        {showMeta ? (
          <MessageMeta time={Date.now()} model="claude-sonnet-4" tokens={412} durationMs={1180} />
        ) : null}
        <MessageActions>
          <BranchNavigator count={2} index={branchIdx} onIndexChange={setBranchIdx} />
          <MessageActionCopy value="SQLite runs in WAL mode." label="Copy" />
          <MessageAction label="Regenerate" onClick={() => {}}>
            <RotateCcw className="size-3.5" />
          </MessageAction>
        </MessageActions>
      </Message>
    </div>
  )
}

function ChatCnMarkdownPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const density = (chatSlot.chatcn_markdown_density || 'default') as 'default' | 'comfortable'
  const [streaming, setStreaming] = useState(true)

  useEffect(() => {
    setStreaming(true)
    const id = window.setTimeout(() => setStreaming(false), 2600)
    return () => window.clearTimeout(id)
  }, [replayTick, density, chatSlot.chatcn_streaming_cadence, chatSlot.chatcn_streaming_caret])

  return (
    <div className="w-full max-w-[620px] rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border">
      <Markdown
        streaming={streaming}
        cadence={chatSlot.chatcn_streaming_cadence !== false}
        caret={chatSlot.chatcn_streaming_caret !== false}
        density={density}
        codeBlock={{
          showLineNumbers: Boolean(chatSlot.chatcn_code_line_numbers),
          defaultWrap: Boolean(chatSlot.chatcn_code_wrap),
        }}
      >
        {MARKDOWN_SAMPLE}
      </Markdown>
    </div>
  )
}

function ChatCnEmptyStatePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const align = (chatSlot.chatcn_empty_state_align || 'center') as 'center' | 'top'
  const variant = (chatSlot.chatcn_suggestions_variant || 'chips') as 'chips' | 'rows' | 'cards'

  return (
    <div className="flex w-full max-w-[640px] flex-col rounded-chatcn-xl bg-chatcn-bg p-4 shadow-chatcn-border">
      <EmptyState
        title="What are we building?"
        description="Ask Zenko anything — code, debug, research, or orchestrate tasks."
        align={align}
        className={align === 'center' ? 'py-10' : 'pt-6 pb-8'}
      >
        <Suggestions
          variant={variant}
          className={align === 'center' && variant === 'chips' ? 'mt-5 items-center [&>[role=group]]:justify-center' : 'mt-5 w-full'}
        >
          <Suggestion icon={<FolderSearch className="size-3.5" />}>Inspect this workspace</Suggestion>
          <Suggestion icon={<Terminal className="size-3.5" />}>Check git status & diff</Suggestion>
        </Suggestions>
      </EmptyState>
    </div>
  )
}

function ChatCnPromptInputPreview({ ctx }: { ctx: ChatCnPreviewCtx }) {
  const [draft, setDraft] = useState('')
  const [perm, setPerm] = useState<'autonomous' | 'balanced' | 'strict' | 'plan'>('autonomous')

  return (
    <div className="w-full max-w-[660px] rounded-chatcn-xl bg-chatcn-bg p-6 shadow-chatcn-border">
      <PromptComposer
        compactWrapper
        value={draft}
        onChange={setDraft}
        onSend={() => setDraft('')}
        onStop={() => {}}
        isRunning={false}
        activeProvider={ctx.providers[0]?.id || 'anthropic'}
        activeModel={ctx.activeModel || 'claude-sonnet-4'}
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
      />
    </div>
  )
}

/**
 * Clean declarative map of all official ChatCN Studio previews.
 */
export function renderChatCnStudioPreview(
  previewKey: string,
  ctx: ChatCnPreviewCtx,
): ReactNode | null {
  const MAP: Record<string, () => ReactNode> = {
    chatcn_mode_overview: () => (
      <ChatCnModeOverviewPreview ui={ctx.ui} replayTick={ctx.replayTick} />
    ),
    chatcn_thinking_indicator: () => (
      <ChatCnThinkingIndicatorPreview ui={ctx.ui} replayTick={ctx.replayTick} />
    ),
    chatcn_reasoning: () => (
      <ChatCnReasoningPreview ui={ctx.ui} replayTick={ctx.replayTick} />
    ),
    chatcn_tool_call: () => <ChatCnToolCallPreview ui={ctx.ui} />,
    chatcn_run_status: () => (
      <ChatCnRunStatusPreview ui={ctx.ui} replayTick={ctx.replayTick} />
    ),
    chatcn_message: () => <ChatCnMessagePreview ui={ctx.ui} />,
    chatcn_markdown: () => <ChatCnMarkdownPreview ui={ctx.ui} replayTick={ctx.replayTick} />,
    chatcn_empty_state: () => <ChatCnEmptyStatePreview ui={ctx.ui} />,
    chatcn_prompt_input: () => <ChatCnPromptInputPreview ctx={ctx} />,
  }
  const fn = MAP[previewKey]
  return fn ? fn() : null
}
