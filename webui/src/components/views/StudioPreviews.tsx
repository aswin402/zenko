import { useState, type ReactNode } from 'react'
import {
  Activity,
  ArrowUp,
  ArrowUpRight,
  BrainIcon,
  ChevronDown,
  Clock,
  CornerDownLeft,
  FolderSearch,
  Layers,
  Pause,
  Play,
  RotateCcw,
  Search,
  Send,
  Settings,
  Sparkles,
} from 'lucide-react'
import { formatTokenCount } from '@/lib/api'
import { splitIntoStreamingSegments, type ZenkoVaultBadge } from '@/lib/elements'
import { ICON_PACK_META_MAP } from '@/lib/icon-packs'
import type {
  ActiveView,
  CronJob,
  McpServerStatus,
  ModelInfo,
  ProviderDescriptor,
  RewindMode,
  Session,
  SessionTask,
  SubagentRecord,
  UiCustomization,
  WorkspaceCheckpoint,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { StreamingResponse } from '@/components/agents/streaming-response'
import { Stretchtext } from '@/components/aimran/stretchtext'
import { FloatingDock } from '@/components/beui/FloatingDock'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { ZenkoFoxLogo } from '@/components/beui/ZenkoFoxLogo'
import { ICON_GALLERY_SLOTS, ZenkoIcon } from '@/components/beui/ZenkoIcon'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import {
  CommandEmpty as EaseCommandEmpty,
  CommandGroup as EaseCommandGroup,
  CommandInput as EaseCommandInput,
  CommandItem as EaseCommandItem,
  CommandList as EaseCommandList,
  CommandPalette as EaseCommandPalette,
} from '@/components/easeui/command-palette'
import { MessageBubble as EaseMessageBubble } from '@/components/easeui/message-bubble'
import { StreamingResponse as EaseStreamingResponse } from '@/components/easeui/streaming-response'
import { Faq as RareFaq } from '@/components/rareui/faq'
import { StreamingResponse as RareStreamingResponse } from '@/components/rareui/streaming-response'
import { ExpandableTabs } from '@/components/skiperui/expandable-tabs'
import { SmoothCaretInput, SmoothCaretTextarea } from '@/components/skiperui/smooth-caret'
import { AnimatedButton } from '@/components/vengeanceui/animated-button'
import {
  LineHoverLink,
  type LineHoverVariant,
} from '@/components/vengeanceui/line-hover-link'
import { LiquidButton } from '@/components/vengeanceui/liquid-button'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ChatHeader } from '@/components/chat/ChatHeader'
import { ZModeControl } from '@/components/chat/ZModeControl'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { PromptComposer } from '@/components/chat/PromptComposer'
import { Sidebar } from '@/components/chat/Sidebar'
import { ZenkoBrowserLivePreview } from '@/components/views/BrowserOverlayStudio'
import { resolveDomainHex } from '@/components/graph/GraphCanvas'
import {
  useSimulatedAgentRun,
  useSimulatedTicker,
  useSimulatedTokenStream,
} from '@/components/views/StudioAnimatedPreviews'
import { MODEL_BADGE_CLASS, MarkdownProse, USER_BUBBLE_CLASS } from '@/components/chat/ChatStream'
import {
  AgentExecutionChain,
  type ExecutionTimelineEntry,
} from '@/components/chat/AgentExecutionChain'
import {
  ActivityDisplay,
  ApprovalElement,
  AssistantMessageFooter,
  CitationsDisplay,
  ErrorStateDisplay,
  FileTreeDisplay,
  LoadingStatusBar,
  MarkdownCodeBlock,
  SkillAndMemoryBadges,
  SmartToolElement,
  StoppedRunDisplay,
  WebSearchDisplay,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'
import {
  Alert,
  AlertClose,
  AlertContent,
  AlertDescription,
  AlertIcon,
  AlertTitle,
} from '@/components/motion/alert'
import { BouncyAccordion } from '@/components/motion/bouncy-accordion'
import {
  CenterMorphModal,
  CenterMorphModalClose,
  CenterMorphModalContent,
  CenterMorphModalTrigger,
} from '@/components/motion/center-morph-modal'
import type { LoaderVariant } from '@/components/motion/loader'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/motion/popover'
import { Tabs, TabsList, TabsTrigger } from '@/components/motion/tabs'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { DataTable } from '@/components/assistant-ui/elements/data-table'
import { DayDivider } from '@/components/assistant-ui/elements/day-separator'
import { OptionList } from '@/components/assistant-ui/elements/option-list'
import { StreamingText } from '@/components/assistant-ui/elements/streaming-text'
import { TodoList } from '@/components/assistant-ui/elements/todo-list'
import { InteriorStreamingText } from '@/components/interior/streaming-text'
import { InteriorTaskSteps } from '@/components/interior/task-steps'
import { DissolveTaskList } from '@/components/dissolve/task-check'
import { BeuiProQuestionnaire } from '@/components/beui-pro'
import {
  KobraPlanCard,
  KobraQuestionCard,
  KobraReasoningSteps,
  KobraStreamingText,
  KobraTaskList,
} from '@/components/kobra'
import {
  TransitionsReasoningStream,
  TransitionsStreamingText,
} from '@/components/transitions/TransitionsPack'
import { FALLBACK_THINKING_LEVELS } from '@/components/chat/ThinkingControl'
import { ZenkoTooltip, ZenkoTooltipBadge } from '@/components/ui/Tooltip'
import { DashboardMiniPreview } from '@/components/views/DashboardView'
import {
  ChatCnAgentNotification,
  ChatCnAnsiOutput,
  ChatCnCheckpoint,
  ChatCnCommitCard,
  ChatCnConversationDivider,
  ChatCnDeployStatus,
  ChatCnDocumentViewer,
  ChatCnGenUi,
  ChatCnHandoff,
  ChatCnInlineCode,
  ChatCnJsonViewer,
  ChatCnMath,
  ChatCnMermaid,
  ChatCnMessage,
  ChatCnPackageInfo,
  ChatCnPlan,
  ChatCnQuestionnaire,
  ChatCnRateLimitBanner,
  ChatCnReasoning,
  ChatCnSafetyNotice,
  ChatCnSchemaDisplay,
  ChatCnSelectionToolbar,
  ChatCnStreamingText,
  ChatCnSubagent,
  ChatCnSystemNotice,
  ChatCnTable,
  ChatCnTask,
  ChatCnTestResults,
  ChatCnTodoList,
} from '@/components/chatcn'
import {
  UiStacksAgentBuilder,
  UiStacksAgentRoster,
  UiStacksChatModeToggle,
  UiStacksChecksList,
  UiStacksClarifyingQuestion,
  UiStacksConnectorsStrip,
  UiStacksMcpServers,
  UiStacksMemoryToast,
  UiStacksModelFallback,
  UiStacksPlanCard,
  UiStacksRestorePoints,
  UiStacksRunSchedule,
  UiStacksScheduledTask,
  UiStacksStreamingTable,
  type UiStacksConnectorItem,
} from '@/components/uistacks'

export interface StudioPreviewContext {
  ui: UiCustomization
  providers: ProviderDescriptor[]
  zmodes?: ZModeDescriptor[]
  configuredProviders: Record<string, boolean>
  models: ModelInfo[]
  activeProvider: string
  activeModel: string
  activeMode: 'dark' | 'light'
  toggleMode: () => void
  previewPrompt: string
  setPreviewPrompt: (v: string) => void
  previewDockView: ActiveView
  setPreviewDockView: (v: ActiveView) => void
  previewTab: string
  setPreviewTab: (v: string) => void
  previewAlertOpen: boolean
  setPreviewAlertOpen: (v: boolean) => void
  onTestToast?: (msg: string, kind?: 'info' | 'success' | 'error') => void
}

const PREVIEW_PROJECTS = [
  {
    id: 'proj-core',
    name: 'Rust Core',
    icon: 'code',
    description: 'Workspace crates & runtime',
    sort_order: 0,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
  },
  {
    id: 'proj-research',
    name: 'Research',
    icon: 'flask',
    description: 'Benchmarks & notes',
    sort_order: 1,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
  },
]

const PREVIEW_SESSIONS: Session[] = [
  {
    id: 'preview-1',
    title: 'Refactor auth middleware',
    channel: 'webui',
    permission_mode: 'balanced',
    status: 'idle',
    pinned: true,
    total_tokens: 4200,
    total_cost_usd: 0.002,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
  },
  {
    id: 'preview-2',
    title: 'Telegram bot setup',
    channel: 'telegram',
    permission_mode: 'balanced',
    status: 'idle',
    project_id: 'proj-core',
    total_tokens: 1800,
    total_cost_usd: 0,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
  },
  {
    id: 'preview-3',
    title: 'Inspect workspace memory',
    channel: 'webui',
    permission_mode: 'balanced',
    status: 'idle',
    total_tokens: 900,
    total_cost_usd: 0,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
  },
]

const PREVIEW_CITATIONS = [
  { id: 'c1', title: 'Zenko Native Runtime Architecture', domain: 'docs.zenko.local', url: 'https://rust-lang.org' },
  { id: 'c2', title: 'SQLite WAL Memory Tuning Guide', domain: 'sqlite.org', url: 'https://sqlite.org/wal.html' },
]

const PREVIEW_SHELL_TOOL: NormalizedToolStep = {
  id: 'pt-shell',
  name: 'shell_exec',
  args_preview: '{"command":"cargo test --workspace --offline","cwd":"zenko"}',
  status: 'ok',
  duration_ms: 412,
  content: 'running 101 tests\ntest result: ok. 101 passed; 0 failed',
}

const PREVIEW_READ_TOOL: NormalizedToolStep = {
  id: 'pt-read',
  name: 'read_file',
  args_preview: '{"path":"crates/zenko-core/src/studio_schema.rs"}',
  status: 'ok',
  duration_ms: 8,
  content: '//! Declarative Appearance & Component Studio schema served dynamically to the WebUI.',
}

const PREVIEW_DIFF_TOOL: NormalizedToolStep = {
  id: 'pt-diff',
  name: 'edit_file',
  args_preview: '{"path":"crates/zenko-core/src/ui.rs"}',
  status: 'ok',
  duration_ms: 14,
  diff: '+++ b/crates/zenko-core/src/ui.rs\n@@ -281,4 +281,6 @@\n pub struct SurfaceCustomization {\n+    pub element_chrome: String,\n+    pub table_style: String,\n }',
  content: 'Updated ui.rs',
}

const PREVIEW_TABLE_COLUMNS = [
  { key: 'crate', label: 'Crate', priority: 'primary' as const },
  { key: 'rss', label: 'RSS MB', format: { kind: 'number' as const, decimals: 1 } },
  { key: 'status', label: 'Status', format: { kind: 'badge' as const, tones: { Healthy: 'success' as const } } },
]

const PREVIEW_TABLE_ROWS = [
  { crate: 'zenko-runtime', rss: 18.4, status: 'Healthy' },
  { crate: 'zenko-memory', rss: 6.2, status: 'Healthy' },
  { crate: 'zenko-webui', rss: 3.8, status: 'Healthy' },
]

const PREVIEW_APPROVAL = {
  id: 'preview-apr',
  session_id: 'preview',
  call_id: 'call-1',
  tool_name: 'shell_exec',
  args_preview: '{"command":"cargo test --workspace --offline"}',
  risk: 'moderate' as const,
  status: 'pending',
  created_at: new Date().toISOString(),
}

const PREVIEW_EXECUTION_TIMELINE: ExecutionTimelineEntry[] = [
  {
    id: 'pv-think-1',
    kind: 'thinking',
    durationMs: 2400,
    text: 'The user wants to verify the workspace build and play their playlist pattern. First I will read the saved host pattern and inspect crate tests.',
  },
  {
    id: 'pv-tools-1',
    kind: 'tools',
    tools: [PREVIEW_READ_TOOL],
  },
  {
    id: 'pv-note-1',
    kind: 'note',
    text: 'Found the saved configuration — running the workspace test suite and applying the schema update next.',
  },
  {
    id: 'pv-think-2',
    kind: 'thinking',
    durationMs: 1600,
    text: 'Read succeeded cleanly. Now running cargo test and patching ui.rs with zero hardcoding.',
  },
  {
    id: 'pv-tools-2',
    kind: 'tools',
    tools: [PREVIEW_SHELL_TOOL, PREVIEW_DIFF_TOOL],
  },
]

function ExecutionChainPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [playing, setPlaying] = useState<boolean>(true)
  const [replayTick, setReplayTick] = useState(0)
  const [manualOpen, setManualOpen] = useState<boolean | null>(null)
  const sim = useSimulatedAgentRun(playing, replayTick)
  const mode = chatSlot.execution_flow_mode || 'interleaved_chain'
  const card = chatSlot.chain_card_style || 'subtle_surface'
  const border = chatSlot.chain_border_style || 'hairline'
  const bg = chatSlot.chain_bg_fill || 'surface_tint'
  const connector = chatSlot.chain_connector_style || 'solid_rail'

  const autoOpen = sim.isLive
    ? chatSlot.chain_auto_expand_live !== false
    : chatSlot.chain_collapse_on_complete === false || mode === 'split_two_cards'
  const effectiveOpen = manualOpen !== null ? manualOpen : autoOpen

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5 truncate">
          <span
            className={cn(
              'h-1.5 w-1.5 shrink-0 rounded-full',
              sim.isLive ? 'bg-[var(--accent)] animate-pulse' : 'bg-[var(--muted)]/60',
            )}
          />
          <span>
            {mode} · {card} · {border} · {bg} · {connector}
          </span>
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              setManualOpen((v) => !(v ?? effectiveOpen))
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[10.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            {effectiveOpen ? 'Collapse' : 'Expand'}
          </button>
          <button
            type="button"
            onClick={() => {
              setManualOpen(null)
              setPlaying((p) => !p)
            }}
            className={cn(
              'inline-flex cursor-pointer items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium transition-colors',
              playing
                ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {playing ? <Pause size={10} /> : <Play size={10} />}
            {playing ? 'Live Loop' : 'Paused'}
          </button>
          <button
            type="button"
            onClick={() => {
              setManualOpen(null)
              setPlaying(true)
              setReplayTick((t) => t + 1)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
            title="Replay live sequence"
          >
            <RotateCcw size={10} />
          </button>
        </div>
      </div>
      <AgentExecutionChain
        timeline={sim.timeline}
        isLive={sim.isLive}
        isRunning={sim.isRunning}
        liveStatusText={sim.liveStatusText}
        elapsedLabel={`${sim.elapsedSeconds}s`}
        summaryText={sim.summaryText}
        thoughtDurationLabel="3s"
        thoughtDurationSeconds={3}
        aggregatedThinking={sim.aggregatedThinking}
        aggregatedTools={sim.tools}
        activityItems={sim.activityItems}
        chatSlot={chatSlot}
        showThinking={ui.widgets.show_thinking}
        open={effectiveOpen}
        onOpenChange={(next) => setManualOpen(next)}
      />
      {!sim.isLive && (
        <div className="rounded-[var(--radius-sm)] border border-[var(--border)]/50 bg-[var(--surface)]/40 px-3 py-2 text-[12.5px] text-[var(--fg)]/88">
          All 101 workspace tests passed. Updated schema and verified legacy serialization.
        </div>
      )}
    </div>
  )
}

function ChatStylePresetPreview({ ctx }: { ctx: StudioPreviewContext }) {
  const { ui, activeModel } = ctx
  const chatSlot = ui.components.chat_page
  const [simLive, setSimLive] = useState(false)
  const [chainOpen, setChainOpen] = useState(() => chatSlot.chain_collapse_on_complete === false)
  const effectiveOpen = simLive ? true : chainOpen

  const assistantBorderMap: Record<string, string> = {
    inherit: '',
    hairline: 'rounded-[var(--radius)] border border-[var(--border)] p-3.5',
    accent_left: 'border-l-2 border-l-[var(--accent)] pl-3.5 py-0.5',
    dashed: 'rounded-[var(--radius)] border border-dashed border-[var(--border-strong)] p-3.5',
    none: '!border-0',
  }
  const assistantBgMap: Record<string, string> = {
    inherit: '',
    transparent: '!bg-transparent',
    surface_tint: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_72%,transparent)] p-3.5',
    card_solid: 'rounded-[var(--radius)] !bg-[var(--card)] p-3.5',
    glass: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_68%,transparent)] backdrop-blur-md p-3.5',
  }

  return (
    <div
      data-chat-bg={chatSlot.background}
      className={cn(
        'zenko-chat-bg flex w-full max-w-[680px] flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]',
        ui.layout.chat_layout === 'terminal_stream' && 'font-mono',
      )}
    >
      <ChatHeader
        session={{
          id: 'preview',
          title: 'Refactor WebUI Appearance Studio',
          channel: 'webui',
          permission_mode: 'balanced',
          status: simLive ? 'running' : 'idle',
          total_tokens: 18400,
          total_cost_usd: 0.012,
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
        }}
        project={{
          id: 'p1',
          name: 'zenko-core',
          icon: 'folder',
          description: '',
          sort_order: 0,
          created_at: '',
          updated_at: '',
        }}
        hasMessages={true}
        isTemporary={false}
        isSubagent={false}
        permissionMode="balanced"
        isRunning={simLive}
        chatSlot={chatSlot}
      />

      <div className="flex flex-col gap-4 p-4">
        <div className="flex items-center justify-between font-mono text-[10px] text-[var(--muted)]">
          <span>
            preset: {chatSlot.chat_style_preset || 'custom'} · flow: {chatSlot.execution_flow_mode || 'interleaved_chain'}
          </span>
          <button
            type="button"
            onClick={() => {
              const next = !simLive
              setSimLive(next)
              if (!next && chatSlot.chain_collapse_on_complete !== false) setChainOpen(false)
            }}
            className={cn(
              'cursor-pointer rounded-full border px-2 py-0.5 text-[10px] transition-colors',
              simLive
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {simLive ? 'Live Turn' : 'Completed Turn'}
          </button>
        </div>

        {/* User Message */}
        <div className={cn('flex flex-col', ui.layout.chat_layout === 'uistacks_ai_column' ? 'items-start' : 'items-end')}>
          {chatSlot.show_user_label && (
            <span className="mb-1 text-[10.5px] font-medium text-[var(--muted)]">You</span>
          )}
          {renderUserBubblePreview(chatSlot.user_bubble, 'Audit WebUI customization and verify tests', 'text-[12.5px]')}
        </div>

        {/* Assistant Message + Agent Execution Chain */}
        <div
          className={cn(
            'min-w-0 flex flex-col',
            ui.layout.chat_layout === 'bubble_split' && 'rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 p-3.5',
            ui.layout.chat_layout === 'uistacks_ai_column' && 'rounded-xl border border-[var(--border)]/80 bg-[var(--surface)]/65 p-3.5',
            assistantBorderMap[chatSlot.assistant_surface_border || 'inherit'],
            assistantBgMap[chatSlot.assistant_surface_bg || 'inherit'],
          )}
        >
          <div className="mb-2 flex items-center gap-2 text-[11.5px]">
            {chatSlot.show_avatars && ui.motion.orb_style !== 'hidden' && (
              <AgentAvatar
                variant={ui.motion.orb_style}
                frame={chatSlot.agent_avatar_frame || 'squircle'}
                icons={ui.icons}
                size={20}
              />
            )}
            <span className="font-medium text-[var(--fg)]">Zenko</span>
            {chatSlot.model_badge_style !== 'hidden' && (
              <span className={MODEL_BADGE_CLASS[chatSlot.model_badge_style || 'bordered_chip'] || MODEL_BADGE_CLASS.bordered_chip}>
                {activeModel.split('/').pop()}
              </span>
            )}
          </div>

          <AgentExecutionChain
            timeline={PREVIEW_EXECUTION_TIMELINE}
            isLive={simLive}
            isRunning={simLive}
            liveStatusText="Running cargo test --workspace..."
            elapsedLabel="3s"
            summaryText="Completed 6 steps"
            thoughtDurationLabel="3s"
            thoughtDurationSeconds={3}
            aggregatedThinking={PREVIEW_EXECUTION_TIMELINE.filter((e) => e.kind === 'thinking').map((e) => e.text).join('\n')}
            aggregatedTools={[PREVIEW_READ_TOOL, PREVIEW_SHELL_TOOL, PREVIEW_DIFF_TOOL]}
            chatSlot={chatSlot}
            showThinking={ui.widgets.show_thinking}
            open={effectiveOpen}
            onOpenChange={setChainOpen}
          />

          <p className="text-[12.5px] leading-relaxed text-[var(--fg)]/90">
            Upgraded the Chat Page and Appearance Studio with live visual previews, full structural controls, and strict global theme inheritance.
          </p>
        </div>
      </div>
    </div>
  )
}

function WelcomeScreenPreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const layout = chatSlot.welcome_layout || 'centered_composer'
  const starterStyle = chatSlot.welcome_starter_style || 'minimal_chips'
  const showGlow = Boolean(chatSlot.welcome_show_glow)
  const items = [
    { id: 'map', title: 'Map Workspace', icon: FolderSearch },
    { id: 'mem', title: 'Memory & Skills', icon: BrainIcon },
    { id: 'todo', title: 'Scan TODOs', icon: Search },
  ]
  return (
    <div
      data-chat-bg={chatSlot.background}
      className="zenko-chat-bg flex w-full max-w-[640px] flex-col items-center rounded-xl border border-[var(--border)] bg-[var(--bg)] px-6 py-7 text-center"
    >
      {layout !== 'minimal_blank' && (
        <div className="relative mb-3 flex items-center justify-center">
          {showGlow && (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute h-20 w-20 rounded-full blur-2xl"
              style={{ background: 'radial-gradient(circle, color-mix(in srgb, var(--accent) 28%, transparent), transparent 72%)' }}
            />
          )}
          <AgentAvatar
            variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={layout === 'compact_greeting' ? 36 : 46}
          />
        </div>
      )}
      <div
        className={cn('font-semibold tracking-tight text-[var(--fg)]', layout === 'compact_greeting' ? 'text-[16px]' : 'text-[19px]')}
        style={{ fontFamily: 'var(--font-display)' }}
      >
        {layout === 'minimal_blank' ? 'Ready — ask anything.' : 'What should Zenko work on?'}
      </div>
      {layout === 'centered_composer' && (
        <div className="mt-4 flex w-full max-w-[440px] items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 text-left text-[12px] text-[var(--muted)] shadow-md">
          <span>Ask Zenko anything...</span>
          <span className="grid size-6 place-items-center rounded-lg bg-[var(--accent)] text-[var(--primary-fg)]">
            <ArrowUp size={12} />
          </span>
        </div>
      )}
      {starterStyle === 'minimal_chips' && (
        <div className="mt-4 flex flex-wrap justify-center gap-1.5">
          {items.map((it) => {
            const Ic = it.icon
            return (
              <span key={it.id} className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11px] text-[var(--fg)]/85">
                <Ic size={11.5} className="text-[var(--muted)]" />
                {it.title}
              </span>
            )
          })}
        </div>
      )}
      {starterStyle === 'hairline_cards' && (
        <div className="mt-4 grid w-full max-w-[480px] grid-cols-3 gap-2 text-left">
          {items.map((it) => {
            const Ic = it.icon
            return (
              <div key={it.id} className="flex flex-col gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)]/70 p-2.5">
                <div className="flex items-center justify-between">
                  <Ic size={12} className="text-[var(--accent)]" />
                  <ArrowUpRight size={11} className="text-[var(--muted)]/50" />
                </div>
                <span className="text-[11.5px] font-medium text-[var(--fg)]">{it.title}</span>
              </div>
            )
          })}
        </div>
      )}
      {starterStyle === 'prompt_list' && (
        <div className="mt-4 flex w-full max-w-[420px] flex-col divide-y divide-[var(--border)]/60 rounded-lg border border-[var(--border)] bg-[var(--surface)]/60 text-left">
          {items.map((it) => (
            <div key={it.id} className="flex items-center justify-between px-3 py-1.5 text-[11.5px] text-[var(--fg)]/85">
              <span>{it.title}</span>
              <ArrowUpRight size={11} className="text-[var(--muted)]" />
            </div>
          ))}
        </div>
      )}
    </div>
  )
}

function ChatHeaderPreview({ ui }: { ui: UiCustomization }) {
  const [simTemp, setSimTemp] = useState(false)
  const [simPlan, setSimPlan] = useState(true)
  return (
    <div className="flex w-full max-w-[660px] flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          style: {ui.components.chat_page.chat_header_style || 'auto_minimal'} · border:{' '}
          {ui.components.chat_page.chat_header_border || 'hairline'} · bg:{' '}
          {ui.components.chat_page.chat_header_bg || 'surface_blur'}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setSimTemp((v) => !v)}
            className={cn(
              'cursor-pointer rounded-full border px-2 py-0.5 text-[10px]',
              simTemp ? 'border-[var(--accent)] text-[var(--accent)]' : 'border-[var(--border)] text-[var(--muted)]',
            )}
          >
            Temp chip
          </button>
          <button
            type="button"
            onClick={() => setSimPlan((v) => !v)}
            className={cn(
              'cursor-pointer rounded-full border px-2 py-0.5 text-[10px]',
              simPlan ? 'border-[var(--accent)] text-[var(--accent)]' : 'border-[var(--border)] text-[var(--muted)]',
            )}
          >
            Plan chip
          </button>
        </div>
      </div>
      <div className="min-h-[120px] overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]">
        <ChatHeader
          session={{
            id: 'preview-hdr',
            title: 'Build Appearance Studio Previews',
            channel: 'webui',
            pinned: true,
            permission_mode: simPlan ? 'plan' : 'balanced',
            status: 'idle',
            total_tokens: 9200,
            total_cost_usd: 0.005,
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          }}
          project={{
            id: 'p1',
            name: 'zenko',
            icon: 'folder',
            description: '',
            sort_order: 0,
            created_at: '',
            updated_at: '',
          }}
          hasMessages={true}
          isTemporary={simTemp}
          isSubagent={false}
          permissionMode={simPlan ? 'plan' : 'balanced'}
          isRunning={false}
          chatSlot={ui.components.chat_page}
          onRenameSession={() => {}}
          onTogglePin={() => {}}
          onExportMarkdown={() => {}}
          onOpenCustomize={() => {}}
          onPromoteTemporary={() => setSimTemp(false)}
          onExitTemporary={() => setSimTemp(false)}
          onApprovePlan={() => setSimPlan(false)}
        />
        <div className="px-5 py-4 text-[12px] text-[var(--muted)]">
          Conversation canvas sits cleanly below with zero stacked warning banners.
        </div>
      </div>
    </div>
  )
}

function KnowledgeGraphPreview({ ui }: { ui: UiCustomization }) {
  const isLight = ui.mode === 'light'
  const g = {
    default_layout: ui.components.knowledge_graph?.default_layout || 'force',
    size_metric: ui.components.knowledge_graph?.size_metric || 'degree',
    hud_style: ui.components.knowledge_graph?.hud_style || 'floating_minimal',
    show_community_hulls: ui.components.knowledge_graph?.show_community_hulls ?? true,
    show_arrows: ui.components.knowledge_graph?.show_arrows ?? true,
    show_labels: ui.components.knowledge_graph?.show_labels ?? true,
    show_glow: ui.components.knowledge_graph?.show_glow ?? true,
    show_particles: ui.components.knowledge_graph?.show_particles ?? true,
    curved_links: ui.components.knowledge_graph?.curved_links ?? false,
    show_space_field: ui.components.knowledge_graph?.show_space_field ?? true,
  }

  const nodes =
    g.default_layout === 'radial'
      ? [
          { id: 'core', x: 210, y: 102, r: 12, label: 'zenko-core', domain: 'code_subsystem' as const, hub: true },
          { id: 'mem', x: 112, y: 54, r: 8, label: 'memory', domain: 'memory' as const, hub: false },
          { id: 'ui', x: 308, y: 54, r: 9, label: 'webui', domain: 'skill' as const, hub: false },
          { id: 'tools', x: 112, y: 148, r: 7.5, label: 'concepts', domain: 'concept' as const, hub: false },
          { id: 'graph', x: 308, y: 148, r: 8.5, label: 'research', domain: 'research' as const, hub: false },
        ]
      : g.default_layout === 'cluster'
        ? [
            { id: 'core', x: 122, y: 88, r: 11.5, label: 'zenko-core', domain: 'code_subsystem' as const, hub: true },
            { id: 'mem', x: 82, y: 138, r: 8, label: 'memory', domain: 'memory' as const, hub: false },
            { id: 'tools', x: 162, y: 140, r: 7.5, label: 'concepts', domain: 'concept' as const, hub: false },
            { id: 'ui', x: 300, y: 82, r: 10, label: 'webui', domain: 'skill' as const, hub: true },
            { id: 'graph', x: 326, y: 138, r: 8.5, label: 'research', domain: 'research' as const, hub: false },
          ]
        : [
            { id: 'core', x: 202, y: 96, r: 11.5, label: 'zenko-core', domain: 'code_subsystem' as const, hub: true },
            { id: 'mem', x: 96, y: 68, r: 8, label: 'memory', domain: 'memory' as const, hub: false },
            { id: 'ui', x: 316, y: 74, r: 9.5, label: 'webui', domain: 'skill' as const, hub: false },
            { id: 'tools', x: 138, y: 152, r: 7.5, label: 'concepts', domain: 'concept' as const, hub: false },
            { id: 'graph', x: 284, y: 148, r: 8.5, label: 'research', domain: 'research' as const, hub: false },
          ]

  const edges: Array<[number, number]> = [
    [0, 1],
    [0, 2],
    [0, 3],
    [0, 4],
    [2, 4],
  ]

  const stars = [
    [28, 34, 0.9], [66, 120, 1.1], [148, 30, 0.8], [244, 28, 1.2],
    [364, 42, 0.9], [392, 114, 1.1], [352, 174, 0.8], [52, 174, 1.0],
    [186, 176, 0.7], [262, 178, 0.9], [386, 166, 0.7], [16, 86, 0.8],
  ]

  return (
    <div className="relative flex h-[244px] w-full max-w-[640px] flex-col overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--bg)]">
      {/* Minimal Floating Glass HUD Preview */}
      <div
        className={cn(
          'z-10 flex items-center justify-between gap-2 px-3 py-1.5 font-mono text-[10px] text-[var(--muted)]',
          g.hud_style === 'docked_toolbar'
            ? 'border-b border-[var(--border)] bg-[var(--surface)]'
            : g.hud_style === 'compact_strip'
              ? 'mx-auto mt-2.5 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/85 px-3.5 py-1 backdrop-blur-md'
              : 'mx-3 mt-2.5 rounded-full border border-[var(--border)]/75 bg-[color-mix(in_srgb,var(--surface)_78%,transparent)] backdrop-blur-md',
        )}
      >
        <span className="text-[var(--fg)]">Knowledge Graph · {g.default_layout}</span>
        <span>
          {g.show_glow ? 'glow' : 'flat'} · {g.show_particles ? 'pulses' : 'static'} ·{' '}
          {g.curved_links ? 'curved' : 'straight'}
        </span>
      </div>

      <svg viewBox="0 0 420 194" className="h-full w-full flex-1">
        <defs>
          <marker id="kg-arrow" viewBox="0 0 10 10" refX="14" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse">
            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--muted)" opacity="0.6" />
          </marker>
          <radialGradient id="kg-nebula-1" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor={resolveDomainHex('code_subsystem', isLight)} stopOpacity={isLight ? 0.14 : 0.16} />
            <stop offset="100%" stopColor={resolveDomainHex('code_subsystem', isLight)} stopOpacity="0" />
          </radialGradient>
          <radialGradient id="kg-nebula-2" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor={resolveDomainHex('skill', isLight)} stopOpacity={isLight ? 0.12 : 0.15} />
            <stop offset="100%" stopColor={resolveDomainHex('skill', isLight)} stopOpacity="0" />
          </radialGradient>
          {edges.map(([a, b], idx) => (
            <linearGradient
              key={`grad-${idx}`}
              id={`kg-edge-${idx}`}
              gradientUnits="userSpaceOnUse"
              x1={nodes[a].x}
              y1={nodes[a].y}
              x2={nodes[b].x}
              y2={nodes[b].y}
            >
              <stop offset="0%" stopColor={resolveDomainHex(nodes[a].domain, isLight)} stopOpacity="0.65" />
              <stop offset="100%" stopColor={resolveDomainHex(nodes[b].domain, isLight)} stopOpacity="0.65" />
            </linearGradient>
          ))}
        </defs>

        {/* Subtle Cosmic Starfield */}
        {g.show_space_field &&
          stars.map(([sx, sy, sr], idx) => (
            <circle
              key={idx}
              cx={sx}
              cy={sy}
              r={sr}
              fill="var(--fg)"
              opacity={isLight ? 0.16 : 0.28}
            />
          ))}

        {/* Radial Constellation Nebula Washes */}
        {g.show_community_hulls && (
          <>
            <ellipse cx="145" cy="108" rx="92" ry="66" fill="url(#kg-nebula-1)" />
            <ellipse cx="304" cy="108" rx="82" ry="62" fill="url(#kg-nebula-2)" />
          </>
        )}

        {/* Source-to-Target Gradient Connections + Flowing Pulse Particles */}
        {edges.map(([a, b], idx) => {
          const na = nodes[a]
          const nb = nodes[b]
          const mx = (na.x + nb.x) / 2
          const my = (na.y + nb.y) / 2
          const dx = nb.x - na.x
          const dy = nb.y - na.y
          const len = Math.hypot(dx, dy) || 1
          const cx = mx - (dy / len) * 20
          const cy = my + (dx / len) * 20
          const pathD = g.curved_links
            ? `M ${na.x} ${na.y} Q ${cx} ${cy} ${nb.x} ${nb.y}`
            : `M ${na.x} ${na.y} L ${nb.x} ${nb.y}`
          const pulseColor = resolveDomainHex(na.domain, isLight)
          return (
            <g key={idx}>
              <path
                d={pathD}
                fill="none"
                stroke={`url(#kg-edge-${idx})`}
                strokeWidth="1.4"
                markerEnd={g.show_arrows ? 'url(#kg-arrow)' : undefined}
              />
              {g.show_particles && (
                <circle r="2.2" fill={pulseColor} opacity="0.9">
                  <animateMotion
                    dur={`${2.4 + idx * 0.35}s`}
                    repeatCount="indefinite"
                    path={pathD}
                  />
                </circle>
              )}
            </g>
          )
        })}

        {/* Luminous Domain-Colored Nodes + Stellar Cores */}
        {nodes.map((n) => {
          const r = g.size_metric === 'uniform' ? 7.5 : g.size_metric === 'pagerank' ? (n.hub ? 13 : 7.5) : n.r
          const color = resolveDomainHex(n.domain, isLight)
          return (
            <g key={n.id}>
              {g.show_glow && (
                <circle cx={n.x} cy={n.y} r={r * 2.15} fill={color} opacity={n.hub ? 0.18 : 0.11} />
              )}
              <circle
                cx={n.x}
                cy={n.y}
                r={r}
                fill={color}
                fillOpacity={n.hub ? 0.92 : 0.8}
                stroke={isLight ? 'rgba(255,255,255,0.85)' : 'rgba(255,255,255,0.22)'}
                strokeWidth="1.2"
              />
              {n.hub && <circle cx={n.x} cy={n.y} r={r * 0.34} fill="#ffffff" opacity="0.92" />}
              {g.show_labels && (
                <text
                  x={n.x}
                  y={n.y + r + 13}
                  textAnchor="middle"
                  fill="var(--fg)"
                  opacity="0.86"
                  fontSize="9.5"
                  fontFamily="var(--font-mono)"
                >
                  {n.label}
                </text>
              )}
            </g>
          )
        })}
      </svg>
    </div>
  )
}

function renderUserBubblePreview(
  style: UiCustomization['components']['chat_page']['user_bubble'],
  text: string,
  extraClass?: string,
): ReactNode {
  if (style === 'chatcn_message') {
    return (
      <ChatCnMessage role="user" authorLabel="You" timestamp="16:04" className={extraClass}>
        {text}
      </ChatCnMessage>
    )
  }
  if (style === 'easeui_bubble') {
    return (
      <EaseMessageBubble align="end" tone="neutral" className={extraClass}>
        {text}
      </EaseMessageBubble>
    )
  }
  return (
    <div className={cn(extraClass, USER_BUBBLE_CLASS[style] || USER_BUBBLE_CLASS.soft_card)}>
      {text}
    </div>
  )
}

const TOAST_POSITION_CELLS: ReadonlyArray<{
  value: NonNullable<UiCustomization['surface']['toast_position']>
  label: string
}> = [
  { value: 'top_left', label: 'Top Left' },
  { value: 'top_center', label: 'Top Center' },
  { value: 'top_right', label: 'Top Right' },
  { value: 'bottom_left', label: 'Bottom Left' },
  { value: 'bottom_center', label: 'Bottom Center' },
  { value: 'bottom_right', label: 'Bottom Right' },
]

const TOAST_STYLE_PREVIEW_CLASS: Record<
  NonNullable<UiCustomization['surface']['toast_style']>,
  string
> = {
  default:
    'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 shadow-lg',
  chatcn_agent_notification:
    'rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3 shadow-lg',
  uistacks_memory_toast:
    'rounded-full border border-[var(--border)] bg-[var(--surface)] px-3.5 py-1.5 shadow-lg',
  easeui_toast:
    'rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 shadow-[0_12px_30px_rgba(0,0,0,0.28)]',
  minimal_pill:
    'rounded-full border border-[var(--border)] bg-[var(--surface)] px-4 py-1.5 shadow-md',
  accent_bar:
    'rounded-[var(--radius)] border border-[var(--border)] border-l-[3px] border-l-[var(--accent)] bg-[var(--surface)] px-3.5 py-2.5 shadow-lg',
  glass_toast:
    'rounded-xl border border-[var(--border)]/80 bg-[color-mix(in_srgb,var(--surface)_74%,transparent)] px-3.5 py-2.5 shadow-xl backdrop-blur-md',
}

function ToastPreview({ ctx }: { ctx: StudioPreviewContext }) {
  const { ui, onTestToast } = ctx
  const toastStyle = ui.surface.toast_style || 'default'
  const toastPosition = ui.surface.toast_position || 'top_center'

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-4">
      <div className="flex flex-wrap items-center justify-center gap-2">
        <button
          type="button"
          onClick={() =>
            onTestToast?.('Theme synchronized across Zenko WebUI.', 'info')
          }
          className="z-btn z-btn-secondary z-btn-sm"
        >
          Test Info Toast
        </button>
        <button
          type="button"
          onClick={() =>
            onTestToast?.('Saved to ~/.zenko/config.toml cleanly.', 'success')
          }
          className="z-btn z-btn-primary z-btn-sm"
        >
          Test Success Toast
        </button>
        <button
          type="button"
          onClick={() =>
            onTestToast?.('Upstream provider timed out — retrying.', 'error')
          }
          className="z-btn z-btn-danger z-btn-sm"
        >
          Test Error Toast
        </button>
      </div>

      {/* Static live-style toast sample */}
      <div className="flex justify-center">
        {toastStyle === 'chatcn_agent_notification' ? (
          <ChatCnAgentNotification
            title="Self-improvement skill synced cleanly"
            description="Saved workspace build verification pattern to skills/"
            tone="success"
            agentName="Zenko"
            timestamp="now"
          />
        ) : toastStyle === 'uistacks_memory_toast' ? (
          <UiStacksMemoryToast
            message="Remembered workspace build preference"
            meta="MEMORY.md · synced"
            tone="success"
          />
        ) : (
          <div
            className={cn(
              'flex max-w-[380px] items-center gap-2.5 text-[12.5px] text-[var(--fg)] transition-all',
              TOAST_STYLE_PREVIEW_CLASS[toastStyle] || TOAST_STYLE_PREVIEW_CLASS.default,
            )}
          >
            <span
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: 'var(--accent)' }}
              aria-hidden="true"
            />
            <span className="truncate font-medium">
              Theme preferences synced · {toastStyle}
            </span>
          </div>
        )}
      </div>

      {/* 6-slot viewport anchor diagram */}
      <div className="rounded-xl border border-[var(--border)]/80 bg-[var(--bg)]/80 p-3">
        <div className="mb-2 flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
          <span>Viewport Anchor</span>
          <span style={{ color: 'var(--accent)' }}>{toastPosition}</span>
        </div>
        <div className="grid grid-cols-3 gap-2">
          {TOAST_POSITION_CELLS.map((cell) => {
            const active = toastPosition === cell.value
            return (
              <div
                key={cell.value}
                className={cn(
                  'flex h-10 items-center justify-center rounded-lg border font-mono text-[10.5px] transition-colors',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] font-semibold text-[var(--accent)]'
                    : 'border-[var(--border)]/60 bg-[var(--surface)]/50 text-[var(--muted)]',
                )}
              >
                {cell.label}
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}

function IconFamiliesPreview({ ui }: { ui: UiCustomization }) {
  const packMeta = ICON_PACK_META_MAP[ui.icons.pack] || ICON_PACK_META_MAP.lucide
  const [pulseAll, setPulseAll] = useState(false)

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="text-[13.5px] font-semibold text-[var(--fg)]">{packMeta.label}</span>
          {packMeta.animated && (
            <span className="rounded-full bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-2 py-0.5 font-mono text-[10px] font-medium text-[var(--accent)]">
              Hover Animated
            </span>
          )}
          <span className="font-mono text-[11px] text-[var(--muted)]">
            {ui.icons.style} · {ui.icons.stroke_width}px · {ui.icons.size_px}px
          </span>
        </div>
        <button
          type="button"
          onClick={() => {
            setPulseAll(true)
            window.setTimeout(() => setPulseAll(false), 500)
          }}
          className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
        >
          <RotateCcw size={11} />
          <span>{packMeta.animated ? 'Play Hover Motion' : packMeta.source}</span>
        </button>
      </div>

      <div className="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-6">
        {ICON_GALLERY_SLOTS.map(({ slot, label }) => (
          <div
            key={`${ui.icons.pack}-${slot}`}
            className="group flex flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/75 px-2 py-3.5 transition-colors hover:border-[var(--accent)]/45 hover:bg-[var(--card)]"
          >
            <ZenkoIcon
              slot={slot}
              icons={ui.icons}
              size={Math.max(18, ui.icons.size_px + 2)}
              animateAlways={pulseAll}
              className="text-[var(--fg)] transition-colors group-hover:text-[var(--accent)]"
            />
            <span className="font-mono text-[10px] text-[var(--muted)]">{label}</span>
          </div>
        ))}
      </div>
    </div>
  )
}

function StreamingPreview({ ui }: { ui: UiCustomization }) {
  const [playing, setPlaying] = useState<boolean>(true)
  const [replayCount, setReplayCount] = useState(0)
  const style = ui.components.chat_page.streaming_style
  const emphasisStyle = ui.components.chat_page.emphasis_style || 'accent'
  const headingStyle = ui.components.chat_page.heading_style || 'accent'
  const sample =
    '### Runtime Health\nDaemon is healthy at **28.4 MB VmRSS** with **SQLite WAL mode** and `zero warnings` across all crates.'
  const flatSample =
    'Runtime Health — Daemon is healthy at 28.4 MB VmRSS with SQLite WAL mode and zero warnings across all 8 native Rust crates.'

  const mdStream = useSimulatedTokenStream(sample, playing, replayCount, 70, 24)
  const plainStream = useSimulatedTokenStream(flatSample, playing, replayCount, 68, 24)
  const parsedSegments = splitIntoStreamingSegments(flatSample)

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-3">
      <div className="flex items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5 truncate">
          <span
            className={cn(
              'h-1.5 w-1.5 rounded-full',
              mdStream.isStreaming ? 'bg-[var(--accent)] animate-pulse' : 'bg-[var(--muted)]/60',
            )}
          />
          <span>
            stream: {style} · heading: {headingStyle} · emphasis: {emphasisStyle}
          </span>
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            className={cn(
              'inline-flex cursor-pointer items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10.5px] transition-colors',
              playing
                ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {playing ? <Pause size={10} /> : <Play size={10} />}
            {playing ? 'Live' : 'Paused'}
          </button>
          <button
            type="button"
            onClick={() => {
              setPlaying(true)
              setReplayCount((c) => c + 1)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[10.5px] hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
          >
            <RotateCcw size={10.5} /> Replay
          </button>
        </div>
      </div>
      <div className="rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/55 p-4">
        {style === 'chatcn_streaming_text' ? (
          <ChatCnStreamingText streaming={mdStream.isStreaming}>
            <MarkdownProse text={mdStream.visibleText} markdownStyle={ui.components.chat_page.markdown_style} />
          </ChatCnStreamingText>
        ) : style === 'interior_stream' ? (
          <div key={`${replayCount}-${plainStream.cycle}`}>
            <InteriorStreamingText
              text={flatSample}
              tokensPerSecond={24}
              showSkip={true}
              label="Interior streamed response"
            />
          </div>
        ) : style === 'kobra_stream' ? (
          <KobraStreamingText text={plainStream.visibleText} streaming={plainStream.isStreaming} />
        ) : style === 'transitions_stream' ? (
          <TransitionsStreamingText text={plainStream.visibleText} streaming={plainStream.isStreaming} />
        ) : style === 'aui_streaming_text' ? (
          <StreamingText
            segments={parsedSegments.segments}
            count={Math.min(parsedSegments.wordCount, plainStream.wordCount)}
            streaming={plainStream.isStreaming}
          />
        ) : style === 'easeui_stream' ? (
          <EaseStreamingResponse
            status={mdStream.isStreaming ? 'streaming' : 'complete'}
            copyText={sample}
            onRetry={() => setReplayCount((c) => c + 1)}
            showFeedback
          >
            <div>
              <MarkdownProse text={mdStream.visibleText} />
              {mdStream.isStreaming && (
                <span className="ml-1 inline-block h-3.5 w-1.5 animate-pulse rounded-xs bg-[var(--accent)] align-middle" />
              )}
            </div>
          </EaseStreamingResponse>
        ) : style === 'rareui_stream' ? (
          <div key={`${replayCount}-${mdStream.cycle}`}>
            <RareStreamingResponse
              text={sample}
              status={playing ? 'streaming' : 'done'}
              ink="var(--accent)"
              actions={true}
              onRetry={() => setReplayCount((c) => c + 1)}
            />
          </div>
        ) : style === 'beui_stream' ? (
          <StreamingResponse
            status={mdStream.isStreaming ? 'streaming' : 'complete'}
            copyText={sample}
            showActions={!mdStream.isStreaming}
            announce={false}
          >
            <div>
              <MarkdownProse text={mdStream.visibleText} />
              {mdStream.isStreaming && (
                <span className="ml-1 inline-block h-3.5 w-[2px] animate-pulse bg-[var(--accent)] align-middle" />
              )}
            </div>
          </StreamingResponse>
        ) : (
          <div>
            <MarkdownProse text={mdStream.visibleText} />
            {mdStream.isStreaming && (
              <span className="mt-1 inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
            )}
          </div>
        )}
      </div>
    </div>
  )
}

function LiveLoadingStagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as LoaderVariant
  const [playing, setPlaying] = useState<boolean>(true)
  const phrases = [
    'Thinking & planning next step...',
    'Inspecting crates/zenko-core...',
    'Running workspace tests...',
    'Synthesizing final response...',
  ]
  const tick = useSimulatedTicker(1500, phrases.length, playing, 0)
  return (
    <div className="flex w-full max-w-[520px] flex-col items-center gap-3">
      <div className="flex w-full items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          {chatSlot.loading_style || 'beui_loader'}
          {(chatSlot.loading_style || 'beui_loader') === 'beui_loader' ? ` · ${loaderVariant}` : ''}
        </span>
        <button
          type="button"
          onClick={() => setPlaying((p) => !p)}
          className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[10px] hover:text-[var(--fg)]"
        >
          {playing ? <Pause size={9.5} /> : <Play size={9.5} />}
          {playing ? 'Live' : 'Paused'}
        </button>
      </div>
      <div className="flex w-full items-center justify-center rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/70 px-5 py-6">
        <LoadingStatusBar
          loadingStyle={chatSlot.loading_style}
          loaderVariant={loaderVariant}
          label={phrases[tick]}
          elapsedLabel={`${tick + 1}s`}
          active={playing}
        />
      </div>
    </div>
  )
}

function LiveAgentActivityStagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [playing, setPlaying] = useState<boolean>(true)
  const [replayTick, setReplayTick] = useState(0)
  const sim = useSimulatedAgentRun(playing, replayTick)
  return (
    <div className="flex w-full max-w-[600px] flex-col gap-2.5">
      <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
        <span>
          {sim.isLive ? `Live · ${sim.liveStatusText}` : 'Completed · 3 tool calls'}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[10px] hover:text-[var(--fg)]"
          >
            {playing ? <Pause size={9.5} /> : <Play size={9.5} />}
            {playing ? 'Live' : 'Paused'}
          </button>
          <button
            type="button"
            onClick={() => {
              setPlaying(true)
              setReplayTick((t) => t + 1)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10px] hover:text-[var(--fg)]"
          >
            <RotateCcw size={9.5} />
          </button>
        </div>
      </div>
      <ActivityDisplay
        style={chatSlot.activity_style}
        diffStyle={chatSlot.diff_style}
        shellStyle={chatSlot.shell_style}
        fileTreeStyle={chatSlot.file_tree_style}
        webSearchStyle={chatSlot.web_search_style}
        status={sim.isLive ? 'working' : 'complete'}
        statusLabel={sim.isLive ? sim.liveStatusText : 'Completed 3 steps'}
        durationSeconds={sim.elapsedSeconds}
        durationLabel={`${sim.elapsedSeconds}s`}
        defaultOpen={true}
        tools={sim.tools.length > 0 ? sim.tools : [PREVIEW_READ_TOOL]}
        items={sim.activityItems}
      />
    </div>
  )
}

function LiveThinkingStagePreview({ ui }: { ui: UiCustomization }) {
  const chatSlot = ui.components.chat_page
  const [playing, setPlaying] = useState<boolean>(true)
  const [replayTick, setReplayTick] = useState(0)
  const fullThought =
    'Inspecting SQLite WAL page cache and verifying mimalloc allocator footprint. Cross-checking all 8 workspace crates for zero unwrap calls before applying patch.'
  const stream = useSimulatedTokenStream(fullThought, playing, replayTick, 68, 22)

  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
        <span>{stream.isStreaming ? 'Streaming thought...' : 'Thought for 3s'}</span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setPlaying((p) => !p)}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[10px] hover:text-[var(--fg)]"
          >
            {playing ? <Pause size={9.5} /> : <Play size={9.5} />}
            {playing ? 'Live' : 'Paused'}
          </button>
          <button
            type="button"
            onClick={() => {
              setPlaying(true)
              setReplayTick((t) => t + 1)
            }}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10px] hover:text-[var(--fg)]"
          >
            <RotateCcw size={9.5} />
          </button>
        </div>
      </div>
      {!ui.widgets.show_thinking || chatSlot.thinking_style === 'hidden' ? (
        <div className="rounded-xl border border-dashed border-[var(--border)] px-4 py-5 text-center font-mono text-[11.5px] text-[var(--muted)]">
          Reasoning traces hidden in chat.
        </div>
      ) : chatSlot.thinking_style === 'aimran_stretchtext' ? (
        <div className="rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/55 p-4">
          <Stretchtext
            kicker="Click underlined phrases to expand inline"
            size={14}
            mainColor="var(--accent)"
            secondaryColor="color-mix(in srgb, var(--accent) 26%, var(--surface))"
            segments={[
              { kind: 'text', text: 'Verified ' },
              { kind: 'expand', id: 'wal', trigger: 'SQLite WAL memory', detail: ' (28.4 MB VmRSS, zero page leaks)' },
              { kind: 'text', text: ' and ' },
              { kind: 'expand', id: 'tests', trigger: '101 workspace tests', detail: ' across all 8 Rust crates' },
              { kind: 'text', text: ' before emitting the patch.' },
            ]}
          />
        </div>
      ) : chatSlot.thinking_style === 'chatcn_reasoning' ? (
        <ChatCnReasoning durationLabel={stream.isStreaming ? 'live' : '3s'} defaultOpen={true} text={stream.visibleText} />
      ) : chatSlot.thinking_style === 'kobra_reasoning' ? (
        <KobraReasoningSteps durationLabel={stream.isStreaming ? 'live' : '3s'} defaultOpen={true} thinking={stream.visibleText} />
      ) : chatSlot.thinking_style === 'transitions_reasoning' ? (
        <TransitionsReasoningStream height={96} text={stream.visibleText} />
      ) : chatSlot.thinking_style === 'inline_quote' ? (
        <div className="border-l-2 border-[var(--accent)]/50 pl-3.5 font-mono text-[12px] leading-relaxed text-[var(--muted)]">
          {stream.visibleText}
          {stream.isStreaming && (
            <span className="ml-1 inline-block h-3 w-1 animate-pulse bg-[var(--accent)] align-middle" />
          )}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          <div
            className={cn(
              'inline-flex w-fit items-center gap-2 text-[12.5px] text-[var(--muted)]',
              chatSlot.thinking_style === 'minimal_bar' &&
                'rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 font-mono text-[11px]',
            )}
          >
            <Clock size={12.5} className={stream.isStreaming ? 'text-[var(--accent)] animate-pulse' : ''} />
            <span className="font-medium">{stream.isStreaming ? 'Thinking...' : 'Completed 2 steps'}</span>
            <ChevronDown size={13} className="rotate-180" />
          </div>
          <div className="border-l border-[var(--border)] pl-3.5 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
            <div className="mb-1 flex items-center gap-1.5 text-[10.5px] uppercase tracking-wider">
              <BrainIcon size={12} style={{ color: 'var(--accent)' }} /> Thought for 3s
            </div>
            {stream.visibleText}
          </div>
        </div>
      )}
    </div>
  )
}

function ComposerAnimationPreview({ ctx }: { ctx: StudioPreviewContext }) {
  const { ui, activeModel, activeMode } = ctx
  const [simWorking, setSimWorking] = useState(true)
  const anim = ui.components.composer.border_animation || 'border_beam_md'
  const trigger = ui.components.composer.animation_trigger || 'while_working'

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-3.5">
      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
        <span>
          {anim} · {trigger} · global theme accent
        </span>
        <button
          type="button"
          onClick={() => setSimWorking((v) => !v)}
          className={cn(
            'inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium transition-colors',
            simWorking
              ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
              : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
          )}
        >
          <span
            className="h-1.5 w-1.5 rounded-full"
            style={{ backgroundColor: simWorking ? 'var(--accent)' : 'var(--muted)' }}
          />
          {simWorking ? 'Simulating Agent Working' : 'Idle (Click to Simulate Task)'}
        </button>
      </div>
      <PromptComposer
        compactWrapper
        value={ctx.previewPrompt}
        onChange={ctx.setPreviewPrompt}
        onSend={() => {}}
        onStop={() => setSimWorking(false)}
        isRunning={simWorking}
        themeMode={activeMode}
        activeProvider={ctx.activeProvider}
        activeModel={activeModel}
        providers={ctx.providers}
        zmodes={ctx.zmodes}
        zmode="balanced"
        onSelectZMode={() => {}}
        thinkingLevels={FALLBACK_THINKING_LEVELS}
        thinkingEffort="medium"
        onSelectThinkingEffort={() => {}}
        configuredProviders={ctx.configuredProviders}
        models={ctx.models}
        onSelectProviderModel={() => {}}
        permissionMode="autonomous"
        onChangePermission={() => {}}
        streamingEnabled={true}
        onToggleStreaming={() => {}}
        totalTokens={10300}
        branchEditBanner={false}
        onCancelBranchEdit={() => {}}
        composerStyle={ui.components.composer}
        popoverStyle={ui.surface.popover_style || 'gooey'}
      />
    </div>
  )
}

function ZModeButtonPreview({ ctx }: { ctx: StudioPreviewContext }) {
  const { ui, activeModel, activeMode } = ctx
  const [simZMode, setSimZMode] = useState<ZMode>('balanced')
  const [popoverOpen, setPopoverOpen] = useState(false)

  const c = ui.components.composer
  const styleLabel = c.concise_button_style || 'split_pill'
  const shapeLabel = c.concise_button_shape || 'pill'
  const chromeLabel = c.concise_button_chrome || 'bordered_filled'

  return (
    <div className="flex w-full max-w-[660px] flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 px-4 py-3">
        <div className="flex flex-col gap-0.5">
          <span className="text-[12px] font-medium text-[var(--fg)]">
            Interactive ZMode Button Preview
          </span>
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            {styleLabel} · {shapeLabel} · {chromeLabel} · global theme accent
          </span>
        </div>
        {c.show_concise_toggle === false ? (
          <span className="font-mono text-[11px] text-[var(--muted)]">
            Hidden in Chat Input (enable toggle below)
          </span>
        ) : (
          <ZModeControl
            zmodes={ctx.zmodes || []}
            zmode={simZMode}
            onSelectZMode={setSimZMode}
            composerStyle={c}
            popoverStyle={ui.surface.popover_style || 'gooey'}
            open={popoverOpen}
            onOpenChange={setPopoverOpen}
          />
        )}
      </div>

      <PromptComposer
        compactWrapper
        value={ctx.previewPrompt}
        onChange={ctx.setPreviewPrompt}
        onSend={() => {}}
        onStop={() => {}}
        isRunning={false}
        themeMode={activeMode}
        activeProvider={ctx.activeProvider}
        activeModel={activeModel}
        providers={ctx.providers}
        zmodes={ctx.zmodes}
        zmode={simZMode}
        onSelectZMode={setSimZMode}
        configuredProviders={ctx.configuredProviders}
        models={ctx.models}
        onSelectProviderModel={() => {}}
        permissionMode="autonomous"
        onChangePermission={() => {}}
        streamingEnabled={true}
        onToggleStreaming={() => {}}
        totalTokens={10300}
        branchEditBanner={false}
        onCancelBranchEdit={() => {}}
        composerStyle={c}
        popoverStyle={ui.surface.popover_style || 'gooey'}
      />
    </div>
  )
}

const PREVIEW_FILE_TREE_NODES = [
  { path: 'crates/zenko-core/src', name: 'src', depth: 0, kind: 'folder' as const },
  { path: 'crates/zenko-core/src/ui.rs', name: 'ui.rs', depth: 1, kind: 'file' as const, additions: 32, deletions: 4 },
  { path: 'crates/zenko-core/src/studio_schema.rs', name: 'studio_schema.rs', depth: 1, kind: 'file' as const, additions: 16, deletions: 2 },
]

const PREVIEW_WEB_SEARCH_RESULTS = [
  { title: 'Zenko Native Rust Runtime', domain: 'rust-lang.org', url: 'https://rust-lang.org' },
  { title: 'SQLite WAL Concurrency Guide', domain: 'sqlite.org', url: 'https://sqlite.org/wal.html' },
]

function ElementChromePreview({ ui }: { ui: UiCustomization }) {
  const chrome = ui.surface.element_chrome || 'minimal'
  return (
    <div className="flex w-full max-w-[600px] flex-col gap-3.5">
      <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
        <span>Active element chrome</span>
        <span style={{ color: 'var(--accent)' }}>{chrome}</span>
      </div>
      <div className="grid gap-3 sm:grid-cols-2">
        <div className="zenko-aui-paper rounded-2xl border border-[var(--border)] bg-[var(--card)] p-3.5 text-[12.5px]">
          <div className="flex items-center justify-between">
            <span className="font-mono text-[11.5px] font-semibold text-[var(--fg)]">shell_exec</span>
            <span className="font-mono text-[10.5px] text-[var(--success)]">exit 0</span>
          </div>
          <div className="mt-2 font-mono text-[11px] text-[var(--muted)]">
            $ cargo test --workspace --offline
          </div>
        </div>
        <div className="zenko-aui-paper rounded-2xl border border-[var(--border)] bg-[var(--card)] p-3.5 text-[12.5px]">
          <div className="flex items-center justify-between">
            <span className="font-medium text-[var(--fg)]">crates/zenko-core</span>
            <span className="font-mono text-[11px] tabular-nums">
              <span className="text-[var(--success)]">+48</span>{' '}
              <span className="text-[var(--destructive)]">−6</span>
            </span>
          </div>
          <div className="mt-2 font-mono text-[11px] text-[var(--muted)]">
            ui.rs · studio_schema.rs
          </div>
        </div>
      </div>
    </div>
  )
}

function ErrorStatePreview({ ui }: { ui: UiCustomization }) {
  const [retrying, setRetrying] = useState(false)
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <ErrorStateDisplay
        style={ui.components.chat_page.error_state_style}
        title="Provider request timed out"
        detail="Upstream stream closed after 30s — click retry to resume."
        retrying={retrying}
        onRetry={() => {
          setRetrying(true)
          window.setTimeout(() => setRetrying(false), 1100)
        }}
      />
      <span className="font-mono text-[10.5px] text-[var(--muted)]">
        style: {ui.components.chat_page.error_state_style || 'aui_error_card'}
      </span>
    </div>
  )
}

function StoppedRunPreview({ ui }: { ui: UiCustomization }) {
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <StoppedRunDisplay
        style={ui.components.chat_page.stopped_run_style}
        words={['Analyzing', 'workspace', 'crates', 'and', 'compiling', 'the', 'release...']}
        reason="Stopped by user"
        onContinue={() => {}}
        onDiscard={() => {}}
      />
      <span className="font-mono text-[10.5px] text-[var(--muted)]">
        style: {ui.components.chat_page.stopped_run_style || 'aui_stopped_run'}
      </span>
    </div>
  )
}

function FileTreePreview({ ui }: { ui: UiCustomization }) {
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <FileTreeDisplay
        style={ui.components.chat_page.file_tree_style}
        title="crates/zenko-core · 2 files"
        visibleCount={PREVIEW_FILE_TREE_NODES.length}
        totalAdditions={48}
        totalDeletions={6}
        nodes={PREVIEW_FILE_TREE_NODES}
      />
      <span className="font-mono text-[10.5px] text-[var(--muted)]">
        style: {ui.components.chat_page.file_tree_style || 'aui_file_tree'}
      </span>
    </div>
  )
}

function WebSearchPreview({ ui }: { ui: UiCustomization }) {
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <WebSearchDisplay
        style={ui.components.chat_page.web_search_style}
        query="zenko rust agent architecture"
        searching={false}
        results={PREVIEW_WEB_SEARCH_RESULTS}
        idPrefix="studio-ws"
      />
      <span className="font-mono text-[10.5px] text-[var(--muted)]">
        style: {ui.components.chat_page.web_search_style || 'aui_web_search'}
      </span>
    </div>
  )
}

const ACTION_PILL_PREVIEW_CLASS: Record<
  UiCustomization['components']['composer']['action_pills'],
  string
> = {
  soft_tint: 'border border-transparent bg-[var(--card)] hover:border-[var(--border)]',
  outline: 'border border-[var(--border)] bg-transparent hover:bg-[var(--card)]',
  ghost: 'border border-transparent bg-transparent hover:bg-[var(--card)]',
  solid_chip: 'border border-[var(--border)] bg-[var(--bg)] shadow-xs',
}

function OverlaysPreview({
  ctx,
  section = 'all',
}: {
  ctx: StudioPreviewContext
  section?: 'all' | 'alerts' | 'palette' | 'modals'
}) {
  const { ui } = ctx
  const [paletteOpen, setPaletteOpen] = useState(false)
  const paletteStyle = ui.surface.command_palette_style || 'default'
  const showAlerts = section === 'all' || section === 'alerts'
  const showPalette = section === 'all' || section === 'palette'
  const showModals = section === 'all' || section === 'modals'

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-4">
      {(showModals || showPalette) && (
        <div className="flex flex-wrap items-center justify-center gap-2.5">
          {showModals && (
            <>
              <Popover
                side="bottom"
                align="center"
                gooStrength={ui.surface.popover_style === 'gooey' ? 7 : 0}
              >
                <PopoverTrigger>
                  <button type="button" className="z-btn z-btn-secondary z-btn-sm">
                    Popover ({ui.surface.popover_style || 'gooey'})
                  </button>
                </PopoverTrigger>
                <PopoverContent className="w-56 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px] shadow-xl">
                  <div className="font-medium text-[var(--fg)]">BeUI Popover</div>
                  <p className="mt-1 text-[11.5px] text-[var(--muted)]">
                    Mode: <span className="font-mono text-[var(--accent)]">{ui.surface.popover_style || 'gooey'}</span>
                  </p>
                </PopoverContent>
              </Popover>

              <CenterMorphModal>
                <CenterMorphModalTrigger>
                  <button type="button" className="z-btn z-btn-primary z-btn-sm">
                    Modal ({ui.surface.modal_style || 'center_morph'})
                  </button>
                </CenterMorphModalTrigger>
                <CenterMorphModalContent ariaLabel="Center Morph Preview" className="p-6">
                  <h3 className="text-[16px] font-semibold text-[var(--fg)]">Center Morph Modal</h3>
                  <p className="mt-2 text-[13px] text-[var(--muted)]">
                    Unfolds smoothly outward from the center using Zenko&apos;s active global theme.
                  </p>
                  <div className="mt-5 flex justify-end">
                    <CenterMorphModalClose>
                      <button type="button" className="z-btn z-btn-primary z-btn-sm">
                        Done
                      </button>
                    </CenterMorphModalClose>
                  </div>
                </CenterMorphModalContent>
              </CenterMorphModal>
            </>
          )}

          {showPalette && (
            <button
              type="button"
              onClick={() => setPaletteOpen(true)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              Open ⌘K Palette ({paletteStyle === 'easeui_palette' ? 'EaseUI' : 'CenterMorph'})
            </button>
          )}
        </div>
      )}

      {showPalette &&
        (paletteStyle === 'easeui_palette' ? (
          <EaseCommandPalette
            open={paletteOpen}
            onOpenChange={setPaletteOpen}
            label="Studio Preview Command Palette"
          >
            <EaseCommandInput placeholder="Search Zenko views..." />
            <EaseCommandList>
              <EaseCommandEmpty>No matching view.</EaseCommandEmpty>
              <EaseCommandGroup heading="Navigation">
                <EaseCommandItem value="Chat Workbench" onSelect={() => {}}>
                  Chat Workbench
                </EaseCommandItem>
                <EaseCommandItem value="Dashboard Telemetry" onSelect={() => {}}>
                  Dashboard Telemetry
                </EaseCommandItem>
                <EaseCommandItem value="Appearance Studio" onSelect={() => {}}>
                  Appearance Studio
                </EaseCommandItem>
              </EaseCommandGroup>
            </EaseCommandList>
          </EaseCommandPalette>
        ) : (
          <CenterMorphModal open={paletteOpen} onOpenChange={setPaletteOpen}>
            <CenterMorphModalContent
              ariaLabel="Zenko Center Morph Command Palette Preview"
              showCloseButton={false}
              className="max-w-[460px] rounded-[var(--radius-lg)] bg-[var(--surface)] p-4"
            >
              <div className="mb-2 border-b border-[var(--border)] pb-2 text-[13px] font-medium text-[var(--fg)]">
                Zenko Center Morph Command Palette
              </div>
              <div className="flex flex-col gap-1 text-[12.5px] text-[var(--muted)]">
                {['Chat Workbench', 'Dashboard Telemetry', 'Appearance Studio'].map((item) => (
                  <button
                    key={item}
                    type="button"
                    onClick={() => setPaletteOpen(false)}
                    className="flex cursor-pointer items-center justify-between rounded-[var(--radius-sm)] px-2.5 py-2 text-left text-[var(--fg)] hover:bg-[var(--card)]"
                  >
                    <span>{item}</span>
                    <span className="font-mono text-[10.5px] text-[var(--muted)]">jump</span>
                  </button>
                ))}
              </div>
            </CenterMorphModalContent>
          </CenterMorphModal>
        ))}

      {showAlerts &&
        (ui.surface.alert_style === 'chatcn_system_notice' ? (
          <ChatCnSystemNotice
            title="Workspace Synced"
            message="Active profile tokens and SQLite WAL cache updated cleanly."
            tone="accent"
            actionLabel="Inspect"
            onAction={() => ctx.onTestToast?.('ChatCN SystemNotice action', 'info')}
          />
        ) : ui.surface.alert_style === 'easeui_alert' ? (
          <EaseAlert variant="success">
            <div>
              <EaseAlertTitle>EaseUI Accent Stripe Alert</EaseAlertTitle>
              <EaseAlertDescription>
                Neutral body contrast paired with a crisp theme-aware left stripe.
              </EaseAlertDescription>
            </div>
          </EaseAlert>
        ) : ui.surface.alert_style === 'compact' ? (
          <div
            className="rounded-[var(--radius)] border bg-[var(--surface)] px-3.5 py-2 text-[12.5px] text-[var(--fg)]"
            style={{ borderColor: 'color-mix(in srgb, var(--accent) 45%, var(--border))' }}
          >
            Compact Strip Alert · inherits active 60/30/10 theme tokens.
          </div>
        ) : (
          <>
            <Alert
              variant="info"
              open={ctx.previewAlertOpen}
              onOpenChange={ctx.setPreviewAlertOpen}
            >
              <AlertIcon />
              <AlertContent>
                <AlertTitle>Theme synchronized</AlertTitle>
                <AlertDescription>
                  Alerts, modals, and popovers strictly inherit your active 60/30/10 palette.
                </AlertDescription>
              </AlertContent>
              <AlertClose />
            </Alert>
            {!ctx.previewAlertOpen && (
              <button
                type="button"
                onClick={() => ctx.setPreviewAlertOpen(true)}
                className="w-fit cursor-pointer font-mono text-[11px] text-[var(--accent)] hover:underline"
              >
                Show preview alert again
              </button>
            )}
          </>
        ))}
    </div>
  )
}

function InputCursorPreview({ ui }: { ui: UiCustomization }) {
  const [singleVal, setSingleVal] = useState('Click and type to feel the live cursor...')
  const [multiVal, setMultiVal] = useState(
    'Ask Zenko anything...\nArrow keys & typing glide smoothly across lines.',
  )
  const caretMode = ui.surface.input_caret_style || 'skiper106_smooth'
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-3">
      <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
        <span>Active cursor style</span>
        <span style={{ color: 'var(--accent)' }}>{caretMode}</span>
      </div>
      <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/85 p-3.5">
        <div className="mb-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
          Chat Composer (Multiline)
        </div>
        <SmoothCaretTextarea
          caretMode={caretMode}
          value={multiVal}
          onChange={(e) => setMultiVal(e.target.value)}
          rows={2}
          aria-label="Multiline cursor sandbox"
          className="w-full resize-none rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-[13.5px] leading-relaxed text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
      <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/85 p-3.5">
        <div className="mb-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
          Search &amp; Input Fields (Single-line)
        </div>
        <SmoothCaretInput
          caretMode={caretMode}
          value={singleVal}
          onChange={(e) => setSingleVal(e.target.value)}
          aria-label="Single-line cursor sandbox"
          className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-[13px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
    </div>
  )
}

function MotionSpeedPreview({ ui }: { ui: UiCustomization }) {
  const [pulseCount, setPulseCount] = useState(0)
  return (
    <div className="flex w-full max-w-[560px] flex-col items-center gap-4 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5">
      <div className="flex w-full items-center justify-between font-mono text-[11px] text-[var(--muted)]">
        <span>Motion preset</span>
        <span style={{ color: 'var(--accent)' }}>{ui.motion.preset}</span>
      </div>
      <div className="flex flex-wrap items-center justify-center gap-3">
        <button
          type="button"
          onClick={() => setPulseCount((c) => c + 1)}
          className="z-btn z-btn-primary"
        >
          Test Spring Press ({pulseCount})
        </button>
        <button
          type="button"
          onClick={() => setPulseCount((c) => c + 1)}
          className="z-btn z-btn-secondary"
        >
          Hover &amp; Press Feel
        </button>
      </div>
      <p className="text-center text-[11.5px] text-[var(--muted)]">
        Controls global transition velocity across sidebars, popovers, panels, and buttons.
      </p>
    </div>
  )
}

const PREVIEW_CONNECTORS: readonly UiStacksConnectorItem[] = [
  { id: 'mcp', label: 'MCP (2)', detail: 'github, postgres', kind: 'mcp', active: true },
  { id: 'search', label: 'ZSearch', detail: 'Web', kind: 'search', active: true },
  { id: 'browser', label: 'ZBrowser', detail: 'native', kind: 'browser', active: true },
  { id: 'telegram', label: 'Telegram', detail: 'live', kind: 'telegram', active: true },
  { id: 'lsp', label: 'LSP (1)', detail: 'rust-analyzer', kind: 'lsp', active: true },
]

const PREVIEW_SUBAGENTS: readonly SubagentRecord[] = [
  {
    id: 'sa-1',
    parent_session_id: 'preview-1',
    role: 'research',
    depth: 1,
    goal: 'Audit workspace crates and summarize UI customization slot coverage',
    status: 'running',
    workspace_mode: 'inherit',
    workspace_dir: '.',
    model: 'claude-sonnet-4.5',
    changed_files: [],
    tokens_used: 14200,
    cost_usd: 0.0124,
    started_at: new Date().toISOString(),
  },
  {
    id: 'sa-2',
    parent_session_id: 'preview-1',
    role: 'test-engineer',
    depth: 1,
    goal: 'Verify ephemeral session isolation and SQLite promotion tests',
    status: 'completed',
    workspace_mode: 'worktree',
    workspace_dir: '.',
    model: 'gemini-2.5-flash',
    changed_files: ['crates/zenko-memory/src/sqlite/sessions.rs'],
    tokens_used: 6850,
    cost_usd: 0.0021,
    started_at: new Date().toISOString(),
  },
]

const PREVIEW_CHECKPOINTS: readonly WorkspaceCheckpoint[] = [
  {
    id: 'cp-1',
    session_id: 'preview-1',
    turn_id: 't-2',
    workspace_dir: '.',
    backend: 'shadow_git',
    pre_ref: 'HEAD~1',
    trigger_tool: 'edit_file',
    label: 'Before: Refactor composer toolbar & temporary chat toggle',
    changed_files: ['webui/src/components/chat/PromptComposer.tsx', 'webui/src/App.tsx'],
    is_safety_backup: false,
    created_at: new Date().toISOString(),
  },
  {
    id: 'cp-2',
    session_id: 'preview-1',
    turn_id: 't-1',
    workspace_dir: '.',
    backend: 'shadow_git',
    pre_ref: 'HEAD~2',
    trigger_tool: 'write_file',
    label: 'Before: Add UIStacks component primitives pack',
    changed_files: ['webui/src/components/uistacks/index.ts'],
    is_safety_backup: false,
    created_at: new Date().toISOString(),
  },
]

const PREVIEW_CRON_JOBS: readonly CronJob[] = [
  {
    id: 'cron-1',
    name: 'Morning Repo Health & Clippy Sweep',
    cron_expr: '0 9 * * 1-5',
    kind: 'cron',
    prompt: 'Run cargo check --workspace and summarize any new warnings or dependency drifts.',
    target_channel: 'webui',
    enabled: true,
    next_run_at: new Date(Date.now() + 3600_000 * 6).toISOString(),
    last_status: 'ok · 2.1s',
  },
  {
    id: 'cron-2',
    name: 'Nightly SQLite Backup Script',
    cron_expr: '30 2 * * *',
    kind: 'script',
    prompt: '',
    script_path: 'backup.sh',
    target_channel: 'webui',
    enabled: true,
    next_run_at: new Date(Date.now() + 3600_000 * 14).toISOString(),
    last_status: 'exit 0 · 0 tok',
  },
]

const PREVIEW_MCP_SERVERS: readonly McpServerStatus[] = [
  {
    name: 'github',
    transport: 'stdio',
    enabled: true,
    connected: true,
    tool_count: 14,
    tools: ['list_issues', 'create_pr', 'get_file_contents'],
  },
  {
    name: 'postgres-readonly',
    transport: 'http',
    enabled: true,
    connected: true,
    tool_count: 5,
    tools: ['query_sql', 'describe_table'],
  },
]

function ChatModeTogglePreview({ ui }: { ui: UiCustomization }) {
  const [temp, setTemp] = useState(true)
  const style = ui.components.composer.chat_mode_toggle_style || 'uistacks_toggle'
  return (
    <div className="flex w-full max-w-[540px] flex-col gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="text-[13px] font-semibold text-[var(--fg)]">
            {temp ? 'Temporary Chat Active' : 'Saved Session Active'}
          </div>
          <div className="font-mono text-[10.5px] text-[var(--muted)]">
            {temp
              ? 'Ephemeral turn — stays out of sidebar until you click Keep in History'
              : 'Persisted normally in your left session sidebar'}
          </div>
        </div>
        {ui.components.composer.show_chat_mode_toggle === false || style === 'hidden' ? (
          <span className="font-mono text-[11px] text-[var(--muted)]">Hidden</span>
        ) : (
          <UiStacksChatModeToggle isTemporary={temp} onToggle={setTemp} style={style} />
        )}
      </div>
    </div>
  )
}

function RestorePointsPreview({ ui }: { ui: UiCustomization }) {
  const [mode, setMode] = useState<RewindMode>('code_and_conversation')
  const [force, setForce] = useState(false)
  const [sel, setSel] = useState<string | null>('cp-1')
  const style = ui.components.chat_page.restore_points_style || 'uistacks_restore_points'
  return (
    <div className="w-full max-w-[520px] rounded-xl border border-[var(--border)] bg-[var(--surface)] p-4">
      <div className="mb-2.5 flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
        <span>Workspace Checkpoints</span>
        <span style={{ color: 'var(--accent)' }}>{style}</span>
      </div>
      {style === 'chatcn_checkpoint' ? (
        <ChatCnCheckpoint checkpoints={PREVIEW_CHECKPOINTS} onRestore={() => {}} />
      ) : style === 'compact_list' ? (
        <div className="flex flex-col divide-y divide-[var(--border)]/60 font-mono text-[11.5px]">
          {PREVIEW_CHECKPOINTS.map((cp) => (
            <div key={cp.id} className="flex items-center justify-between gap-2 py-2">
              <span className="truncate text-[var(--fg)]">{cp.label.replace(/^Before:\s*/, '')}</span>
              <span className="shrink-0 text-[var(--accent)]">{cp.changed_files.length}f</span>
            </div>
          ))}
        </div>
      ) : (
        <UiStacksRestorePoints
          checkpoints={PREVIEW_CHECKPOINTS}
          turnCheckpointId="cp-1"
          rewindMode={mode}
          onRewindModeChange={setMode}
          overwriteManual={force}
          onOverwriteManualChange={setForce}
          selectedCpId={sel}
          onInspect={(id) => setSel((prev) => (prev === id ? null : id))}
          onRewind={() => {}}
        />
      )}
    </div>
  )
}

function CronCardsPreview({
  ui,
  onToast,
}: {
  ui: UiCustomization
  onToast?: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [jobs, setJobs] = useState<CronJob[]>([...PREVIEW_CRON_JOBS])
  const style = ui.components.workspace_views?.cron_card_style || 'uistacks_scheduled_task'
  const toggleJob = (target: CronJob) =>
    setJobs((prev) => prev.map((j) => (j.id === target.id ? { ...j, enabled: !j.enabled } : j)))
  return (
    <div className="flex w-full max-w-[640px] flex-col gap-2.5">
      {style === 'uistacks_run_schedule' ? (
        jobs.map((j) => (
          <UiStacksRunSchedule
            key={j.id}
            job={j}
            onToggle={toggleJob}
            onRunNow={() => onToast?.(`Dispatched ${j.name}`, 'success')}
            onDelete={() => {}}
          />
        ))
      ) : style === 'compact_list' ? (
        jobs.map((j) => (
          <div
            key={j.id}
            className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 text-[12.5px]"
          >
            <div className="min-w-0 flex-1">
              <span className="font-medium text-[var(--fg)]">{j.name}</span>
              <span className="ml-2 font-mono text-[10.5px] text-[var(--accent)]">{j.cron_expr}</span>
            </div>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              {j.enabled ? 'active' : 'paused'}
            </span>
          </div>
        ))
      ) : (
        jobs.map((j) => (
          <UiStacksScheduledTask
            key={j.id}
            job={j}
            onToggle={toggleJob}
            onRunNow={() => onToast?.(`Dispatched ${j.name}`, 'success')}
            onDelete={() => {}}
          />
        ))
      )}
    </div>
  )
}

function ModelFallbackPreview({
  ui,
  activeModel,
}: {
  ui: UiCustomization
  activeModel: string
}) {
  const [chain, setChain] = useState<string[]>([
    'anthropic/claude-sonnet-4.5',
    'google/gemini-2.5-flash',
  ])
  const style = ui.components.workspace_views?.model_fallback_style || 'uistacks_model_fallback'
  return (
    <div className="w-full max-w-[560px]">
      {style === 'classic_input' ? (
        <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="mb-1.5 font-mono text-[10.5px] text-[var(--muted)]">
            Fallback Models (comma-separated)
          </div>
          <input
            value={chain.join(', ')}
            onChange={(e) =>
              setChain(
                e.target.value
                  .split(',')
                  .map((s) => s.trim())
                  .filter(Boolean),
              )
            }
            className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-2 font-mono text-[12px] text-[var(--fg)]"
          />
        </div>
      ) : (
        <UiStacksModelFallback
          primaryModel={activeModel || 'openai/gpt-5'}
          fallbacks={chain}
          onChange={setChain}
        />
      )}
    </div>
  )
}

function McpServersPreview({ ui }: { ui: UiCustomization }) {
  const [servers, setServers] = useState<McpServerStatus[]>([...PREVIEW_MCP_SERVERS])
  const style = ui.components.workspace_views?.mcp_servers_style || 'uistacks_mcp_servers'
  return (
    <div className="w-full max-w-[620px]">
      {style === 'compact_rows' ? (
        <div className="flex flex-col gap-2">
          {servers.map((srv) => (
            <div
              key={srv.name}
              className="flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2 font-mono text-[12px]"
            >
              <span className="font-semibold text-[var(--fg)]">{srv.name}</span>
              <span className="text-[var(--muted)]">
                {srv.transport} · {srv.tool_count} tools
              </span>
            </div>
          ))}
        </div>
      ) : (
        <UiStacksMcpServers
          servers={servers}
          onToggle={(target) =>
            setServers((prev) =>
              prev.map((s) => (s.name === target.name ? { ...s, enabled: !s.enabled } : s)),
            )
          }
          onSync={() => {}}
          onDelete={() => {}}
        />
      )}
    </div>
  )
}

function AgentBuilderPreview({
  ui,
  onToast,
}: {
  ui: UiCustomization
  onToast?: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [name, setName] = useState('Nightly Clippy & Test Guard')
  const [goal, setGoal] = useState('Fix compiler warnings and ensure cargo test --workspace passes.')
  const [maxIter, setMaxIter] = useState('6')
  const [maxBudget, setMaxBudget] = useState('1.50')
  const [verifyCmd, setVerifyCmd] = useState('cargo test --workspace')
  const style = ui.components.workspace_views?.agent_builder_style || 'uistacks_agent_builder'
  return (
    <div className="w-full max-w-[660px]">
      {style === 'compact_form' ? (
        <div className="flex flex-col gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="grid grid-cols-2 gap-2">
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px]"
            />
            <input
              value={verifyCmd}
              onChange={(e) => setVerifyCmd(e.target.value)}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[12px]"
            />
          </div>
          <textarea
            rows={2}
            value={goal}
            onChange={(e) => setGoal(e.target.value)}
            className="rounded-lg border border-[var(--border)] bg-[var(--bg)] p-2 text-[12px]"
          />
        </div>
      ) : (
        <UiStacksAgentBuilder
          name={name}
          onNameChange={setName}
          goal={goal}
          onGoalChange={setGoal}
          maxIterations={maxIter}
          onMaxIterationsChange={setMaxIter}
          maxBudgetUsd={maxBudget}
          onMaxBudgetUsdChange={setMaxBudget}
          verifyCmd={verifyCmd}
          onVerifyCmdChange={setVerifyCmd}
          onCreate={() => onToast?.('Preview Goal Loop blueprint ready', 'success')}
        />
      )}
    </div>
  )
}

/**
 * Declarative focused preview dispatcher — each inside component page gets its own clean,
 * focused live preview with zero clutter.
 */
export function renderStudioPreview(previewKey: string, ctx: StudioPreviewContext): ReactNode {
  const { ui, activeModel, activeMode, toggleMode } = ctx
  const chatSlot = ui.components.chat_page
  const themeTransition = ui.motion.theme_transition || 'circle-blur'
  const tabsVariant = ui.surface.tabs_variant || 'pill'

  const MAP: Record<string, () => ReactNode> = {
    chat_style_presets: () => <ChatStylePresetPreview ctx={ctx} />,
    welcome_screen: () => <WelcomeScreenPreview ui={ui} />,
    chat_header: () => <ChatHeaderPreview ui={ui} />,
    assistant_surface: () => <ChatStylePresetPreview ctx={ctx} />,
    knowledge_graph: () => <KnowledgeGraphPreview ui={ui} />,
    send_button_focus: () => {
      const shape = ui.components.composer.send_button_shape || 'rounded_square'
      const iconKey = ui.components.composer.send_button_icon || 'arrow_up'
      const Icon =
        iconKey === 'send'
          ? Send
          : iconKey === 'sparkles'
            ? Sparkles
            : iconKey === 'corner_up'
              ? CornerDownLeft
              : ArrowUp
      const shapeCls =
        shape === 'circle'
          ? 'h-10 w-10 rounded-full'
          : shape === 'pill_label'
            ? 'h-10 rounded-full px-4 gap-1.5 text-[13px] font-medium'
            : shape === 'chatcn_send'
              ? 'h-10 rounded-[10px] px-3.5 gap-1.5 text-[12.5px] font-medium'
              : 'h-10 w-10 rounded-[11px]'
      return (
        <div className="flex flex-col items-center gap-4">
          <div className="flex items-center gap-4">
            <button type="button" className={cn('z-btn z-btn-primary inline-flex items-center justify-center', shapeCls)}>
              <Icon size={16} />
              {(shape === 'pill_label' || shape === 'chatcn_send') && <span>Send</span>}
            </button>
            <button type="button" className={cn('z-btn z-btn-danger inline-flex items-center justify-center', shapeCls)}>
              <ZenkoIcon slot="stop" icons={ui.icons} size={14} />
              {(shape === 'pill_label' || shape === 'chatcn_send') && <span>Stop</span>}
            </button>
          </div>
          <span className="font-mono text-[11px] text-[var(--muted)]">
            shape: {shape} · glyph: {iconKey} · inherits global accent
          </span>
        </div>
      )
    },
    context_meter_focus: () => (
      <div className="w-full max-w-[660px]">
        <PromptComposer
          compactWrapper
          value={ctx.previewPrompt}
          onChange={ctx.setPreviewPrompt}
          onSend={() => {}}
          onStop={() => {}}
          isRunning={false}
          themeMode={activeMode}
          activeProvider={ctx.activeProvider}
          activeModel={activeModel}
          providers={ctx.providers}
          zmodes={ctx.zmodes}
          zmode="balanced"
          onSelectZMode={() => {}}
          thinkingLevels={FALLBACK_THINKING_LEVELS}
          thinkingEffort="medium"
          onSelectThinkingEffort={() => {}}
          configuredProviders={ctx.configuredProviders}
          models={ctx.models}
          onSelectProviderModel={() => {}}
          permissionMode="autonomous"
          onChangePermission={() => {}}
          streamingEnabled={true}
          onToggleStreaming={() => {}}
          totalTokens={42800}
          branchEditBanner={false}
          onCancelBranchEdit={() => {}}
          composerStyle={ui.components.composer}
          popoverStyle={ui.surface.popover_style || 'gooey'}
        />
      </div>
    ),
    action_pills_focus: () => (
      <div className="w-full max-w-[660px]">
        <PromptComposer
          compactWrapper
          value={ctx.previewPrompt}
          onChange={ctx.setPreviewPrompt}
          onSend={() => {}}
          onStop={() => {}}
          isRunning={false}
          themeMode={activeMode}
          activeProvider={ctx.activeProvider}
          activeModel={activeModel}
          providers={ctx.providers}
          zmodes={ctx.zmodes}
          zmode="balanced"
          onSelectZMode={() => {}}
          thinkingLevels={FALLBACK_THINKING_LEVELS}
          thinkingEffort="medium"
          onSelectThinkingEffort={() => {}}
          configuredProviders={ctx.configuredProviders}
          models={ctx.models}
          onSelectProviderModel={() => {}}
          permissionMode="balanced"
          onChangePermission={() => {}}
          streamingEnabled={true}
          onToggleStreaming={() => {}}
          totalTokens={12400}
          branchEditBanner={false}
          onCancelBranchEdit={() => {}}
          isTemporaryChat={false}
          onToggleTemporaryChat={() => {}}
          composerStyle={ui.components.composer}
          popoverStyle={ui.surface.popover_style || 'gooey'}
        />
      </div>
    ),

    icon_families: () => <IconFamiliesPreview ui={ui} />,

    chat_background: () => (
      <div
        data-chat-bg={chatSlot.background}
        className="zenko-chat-bg flex h-[220px] w-full max-w-[640px] flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-6 text-center"
      >
        <AgentAvatar
          variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
          frame={chatSlot.agent_avatar_frame || 'squircle'}
          icons={ui.icons}
          size={40}
        />
        <div className="text-[14px] font-semibold text-[var(--fg)]">Chat Canvas Backdrop</div>
        <div className="font-mono text-[11px] text-[var(--muted)]">
          pattern: {chatSlot.background} · inherits global 60/30/10 palette
        </div>
      </div>
    ),

    chat_layout: () => {
      const badgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      const isAiCol = ui.layout.chat_layout === 'uistacks_ai_column'
      return (
        <div
          data-chat-bg={chatSlot.background}
          className={cn(
            'zenko-chat-bg flex w-full max-w-[640px] flex-col gap-3.5 rounded-xl border border-[var(--border)] bg-[var(--bg)] px-5 py-5 sm:px-12',
            ui.layout.chat_layout === 'terminal_stream' && 'font-mono',
          )}
        >
          {chatSlot.show_day_separators !== false && <DayDivider label="Today" />}
          <div className={cn('relative flex flex-col', isAiCol ? 'items-start' : 'items-end')}>
            <div className={cn('relative flex items-start gap-2.5 sm:block', isAiCol ? 'w-full' : 'justify-end')}>
              {renderUserBubblePreview(
                chatSlot.user_bubble,
                'Audit runtime memory and check tests',
                'text-[13px]',
              )}
              {chatSlot.show_avatars && chatSlot.user_avatar !== 'hidden' && (
                <div
                  className={cn(
                    'mt-0.5 shrink-0 sm:absolute sm:top-0.5 sm:mt-0',
                    isAiCol ? 'sm:right-full sm:mr-2.5' : 'sm:left-full sm:ml-2.5',
                  )}
                >
                  <UserAvatar
                    variant={chatSlot.user_avatar || 'icon_user'}
                    frame={chatSlot.user_avatar_frame || 'circle'}
                    icons={ui.icons}
                    size={26}
                  />
                </div>
              )}
            </div>
          </div>
          <div className="relative flex items-start gap-3 sm:block">
            {chatSlot.show_avatars && ui.motion.orb_style !== 'hidden' && (
              <div className="mt-0.5 shrink-0 sm:absolute sm:right-full sm:top-0.5 sm:mr-2.5 sm:mt-0">
                <AgentAvatar
                  variant={ui.motion.orb_style}
                  frame={chatSlot.agent_avatar_frame || 'squircle'}
                  icons={ui.icons}
                  size={26}
                />
              </div>
            )}
            <div
              className={cn(
                'min-w-0 w-full flex-1',
                ui.layout.chat_layout === 'bubble_split' &&
                  'rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-3.5',
                isAiCol &&
                  'rounded-[15px] border border-[var(--border)]/80 bg-[var(--surface)]/70 p-3.5',
              )}
            >
              <div className="mb-1 flex items-center gap-2 text-[11.5px]">
                <span className="font-medium text-[var(--fg)]">Zenko</span>
                {badgeStyle !== 'hidden' && (
                  <span
                    className={
                      MODEL_BADGE_CLASS[badgeStyle] || MODEL_BADGE_CLASS.bordered_chip
                    }
                  >
                    {activeModel || 'live-model'}
                  </span>
                )}
                {ui.widgets.show_timestamps && (
                  <span className="text-[10.5px] text-[var(--muted)]">16:04</span>
                )}
              </div>
              <p className="text-[13px] leading-relaxed text-[var(--fg)]/90">
                All 101 Rust tests pass at 28.4 MB VmRSS.
              </p>
              {ui.widgets.show_cost_badges && (
                <div className="mt-1.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                  {formatTokenCount(417340, chatSlot.token_format || 'compact_whole')} tok ·{' '}
                  {formatTokenCount(363520, chatSlot.token_format || 'compact_whole')} cached · $0.0192
                </div>
              )}
            </div>
          </div>
        </div>
      )
    },

    user_bubble: () => (
      <div className="flex w-full max-w-[540px] flex-col items-end gap-1.5 sm:pr-10">
        <span className="mr-10 font-mono text-[10.5px] text-[var(--muted)] sm:mr-0">You · 16:04</span>
        <div className="relative flex items-start gap-2.5 sm:block">
          {renderUserBubblePreview(
            chatSlot.user_bubble,
            'Refactor the streaming parser to zero-regex deterministic byte scanning.',
            'text-[14px] leading-relaxed',
          )}
          {chatSlot.show_avatars && chatSlot.user_avatar !== 'hidden' && (
            <div className="mt-0.5 shrink-0 sm:absolute sm:left-full sm:top-0.5 sm:ml-3 sm:mt-0">
              <UserAvatar
                variant={chatSlot.user_avatar || 'icon_user'}
                frame={chatSlot.user_avatar_frame || 'circle'}
                icons={ui.icons}
                size={28}
              />
            </div>
          )}
        </div>
      </div>
    ),

    avatars: () => (
      <div className="flex w-full max-w-[620px] flex-col gap-5">
        {/* Welcome Hero Emblem + User Profile Readout */}
        <div className="z-card-item flex flex-wrap items-center justify-between gap-4 px-5 py-4">
          <div className="flex items-center gap-4">
            <AgentAvatar
              variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
              frame={chatSlot.agent_avatar_frame || 'squircle'}
              icons={ui.icons}
              size={52}
            />
            <div>
              <div className="text-[14px] font-semibold text-[var(--fg)]">Zenko Fox Avatar</div>
              <div className="mt-0.5 font-mono text-[11px] text-[var(--muted)]">
                {ui.motion.orb_style} · frame:{chatSlot.agent_avatar_frame === 'bare' ? 'hidden' : chatSlot.agent_avatar_frame || 'squircle'}
                {" · theme"}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-3">
            <div className="text-right">
              <div className="text-[13px] font-semibold text-[var(--fg)]">User Profile</div>
              <div className="font-mono text-[10.5px] text-[var(--muted)]">
                {chatSlot.user_avatar || 'icon_user'} · {chatSlot.user_avatar_frame === 'bare' ? 'hidden' : chatSlot.user_avatar_frame || 'circle'}
              </div>
            </div>
            <UserAvatar
              variant={chatSlot.user_avatar === 'hidden' ? 'icon_user' : chatSlot.user_avatar || 'icon_user'}
              frame={chatSlot.user_avatar_frame || 'circle'}
              icons={ui.icons}
              size={40}
            />
          </div>
        </div>

        {/* Live Chat Pair */}
        <div className="flex flex-col gap-3.5 px-1">
          <div className="flex items-start justify-end gap-2.5">
            {renderUserBubblePreview(
              chatSlot.user_bubble,
              'Run the workspace build in zenko_task and check RSS.',
              'text-[13px]',
            )}
            {chatSlot.show_avatars && chatSlot.user_avatar !== 'hidden' && (
              <UserAvatar
                variant={chatSlot.user_avatar || 'icon_user'}
                frame={chatSlot.user_avatar_frame || 'circle'}
                icons={ui.icons}
                size={28}
                className="mt-0.5"
              />
            )}
          </div>
          <div className="flex items-start gap-3">
            {chatSlot.show_avatars && ui.motion.orb_style !== 'hidden' && (
              <AgentAvatar
                variant={ui.motion.orb_style}
                frame={chatSlot.agent_avatar_frame || 'squircle'}
                icons={ui.icons}
                size={28}
                className="mt-0.5"
              />
            )}
            <div className="flex flex-col gap-0.5">
              <span className="text-[12px] font-medium text-[var(--fg)]">Zenko</span>
              <span className="text-[13px] text-[var(--muted)]">
                {chatSlot.show_avatars
                  ? 'Fox emblems, human profile icons, frames, and custom colors update live.'
                  : 'Chat avatars are currently hidden (toggle Show Chat Avatars above).'}
              </span>
            </div>
          </div>
        </div>
      </div>
    ),

    execution_chain: () => <ExecutionChainPreview ui={ui} />,

    loading_state: () => <LiveLoadingStagePreview ui={ui} />,

    agent_activity: () => <LiveAgentActivityStagePreview ui={ui} />,

    thinking_trace: () => <LiveThinkingStagePreview ui={ui} />,

    streaming_response: () => <StreamingPreview ui={ui} />,

    message_actions: () => {
      const citationsStyle = chatSlot.citations_style || 'beui_citations'
      const useBeuiSources = chatSlot.show_citations && citationsStyle === 'beui_citations'
      return (
        <div className="flex w-full max-w-[600px] flex-col gap-2 rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/55 p-4">
          <p className="text-[13.5px] leading-relaxed text-[var(--fg)]/90">
            Daemon is healthy at 28.4 MB VmRSS with WAL mode enabled and zero active warnings.
          </p>
          {chatSlot.message_actions_style === 'beui_inline' ? (
            <>
              <StreamingResponse
                status="complete"
                copyText="Daemon is healthy at 28.4 MB VmRSS."
                onRetry={() => {}}
                sources={useBeuiSources ? PREVIEW_CITATIONS : []}
                announce={false}
                footerMeta={
                  <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
                    {formatTokenCount(417340, chatSlot.token_format || 'compact_whole')} tok ·{' '}
                    {formatTokenCount(363520, chatSlot.token_format || 'compact_whole')} cached · $0.0192
                  </span>
                }
              >
                {null}
              </StreamingResponse>
              {chatSlot.show_citations && !useBeuiSources && (
                <CitationsDisplay
                  citations={PREVIEW_CITATIONS}
                  style={citationsStyle}
                />
              )}
            </>
          ) : (
            <AssistantMessageFooter
              style={chatSlot.message_actions_style}
              text="Daemon is healthy at 28.4 MB VmRSS."
              citations={chatSlot.show_citations ? PREVIEW_CITATIONS : []}
              citationsStyle={citationsStyle}
              onRegenerate={() => {}}
              tokenMeta={
                <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
                  {formatTokenCount(417340, chatSlot.token_format || 'compact_whole')} tok ·{' '}
                  {formatTokenCount(363520, chatSlot.token_format || 'compact_whole')} cached · $0.0192
                </span>
              }
            />
          )}
        </div>
      )
    },

    tool_execution: () => {
      const showMultiCollapsible =
        chatSlot.tool_card_style === 'aui_tool_call' ||
        chatSlot.tool_card_style === 'aui_tool_call_icon' ||
        chatSlot.tool_card_style === 'beui_tool_result'
      const sampleTools = showMultiCollapsible
        ? [PREVIEW_SHELL_TOOL, PREVIEW_READ_TOOL, PREVIEW_DIFF_TOOL]
        : [PREVIEW_SHELL_TOOL]
      return (
        <div className="flex w-full max-w-[600px] flex-col gap-2">
          {sampleTools.map((tool) => (
            <SmartToolElement
              key={tool.id}
              tool={tool}
              toolCardStyle={chatSlot.tool_card_style}
              diffStyle={chatSlot.diff_style}
              shellStyle={chatSlot.shell_style}
            />
          ))}
        </div>
      )
    },

    terminal_block: () => (
      <div className="w-full max-w-[600px]">
        <SmartToolElement
          tool={PREVIEW_SHELL_TOOL}
          toolCardStyle="aui_smart"
          shellStyle={chatSlot.shell_style}
        />
      </div>
    ),

    code_blocks: () => (
      <div className="w-full max-w-[600px]">
        {chatSlot.code_block_style === 'aimran_copy_cmd' ? (
          <MarkdownCodeBlock className="language-bash" style="aimran_copy_cmd">
            {'cargo test --workspace --offline'}
          </MarkdownCodeBlock>
        ) : (
          <MarkdownCodeBlock
            className="language-rust"
            style={chatSlot.code_block_style || 'aui_code_runner'}
          >
            {'pub fn resolve_auto_send_mode(bg_active: bool) -> SendMode {\n    if bg_active { SendMode::Steer } else { SendMode::Queue }\n}'}
          </MarkdownCodeBlock>
        )}
      </div>
    ),

    code_diffs: () => (
      <div className="w-full max-w-[600px]">
        <SmartToolElement
          tool={PREVIEW_DIFF_TOOL}
          toolCardStyle="aui_smart"
          diffStyle={chatSlot.diff_style}
        />
      </div>
    ),

    permission_approvals: () => (
      <div className="w-full max-w-[540px]">
        <ApprovalElement
          approval={PREVIEW_APPROVAL}
          style={chatSlot.approval_style}
          onResolve={() => {}}
        />
      </div>
    ),

    memory_badges: () => {
      const badgeStyle = chatSlot.skill_badge_style || 'aui_memory_chips'
      const placement = chatSlot.skill_badge_placement || 'header_inline'
      const previewBadges: ZenkoVaultBadge[] = [
        { id: 'p-skill', kind: 'skill', prefix: 'skill', label: 'rust-review', change: 'updated', actionLabel: 'patched' },
        { id: 'p-wf', kind: 'workflow', prefix: 'workflow', label: 'ci-verify', change: 'updated', actionLabel: 'ran' },
        { id: 'p-host', kind: 'host', prefix: 'host', label: 'zuno', change: 'updated', actionLabel: 'launched' },
        { id: 'p-graph', kind: 'graph', prefix: 'graph', label: 'host', change: 'existing', actionLabel: 'read' },
        { id: 'p-mem', kind: 'memory', prefix: 'memory', label: 'MEMORY.md', change: 'added', actionLabel: 'saved' },
      ]
      const previewChips = previewBadges.map((b) => ({
        id: b.id,
        text: b.change !== 'existing' && b.actionLabel ? `${b.prefix}: ${b.label} · ${b.actionLabel}` : `${b.prefix}: ${b.label}`,
        change: b.change,
      }))
      const previewSkills = ['rust-review']
      const modelBadgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      const shortModel = activeModel.includes('/')
        ? activeModel.split('/').pop()
        : activeModel || 'MiniMax-M3.1-Flash'
      return (
        <div className="flex w-full max-w-[600px] items-start gap-3 rounded-xl border border-[var(--border)]/70 bg-[var(--bg)] p-4">
          <div className="mt-0.5 shrink-0">
            <AgentAvatar
              variant={ui.motion.orb_style === 'hidden' ? 'zenko_fox' : ui.motion.orb_style}
              frame={chatSlot.agent_avatar_frame || 'squircle'}
              icons={ui.icons}
              size={28}
            />
          </div>
          <div className="min-w-0 flex-1">
            <div className="mb-2 flex flex-wrap items-center gap-2 text-[12.5px]">
              <span className="font-medium text-[var(--fg)]/85">Zenko</span>
              {modelBadgeStyle !== 'hidden' && (
                <span className={MODEL_BADGE_CLASS[modelBadgeStyle] || MODEL_BADGE_CLASS.bordered_chip}>
                  {shortModel}
                </span>
              )}
              {placement === 'header_inline' && badgeStyle !== 'hidden' && (
                <SkillAndMemoryBadges
                  inline
                  style={badgeStyle}
                  skills={previewSkills}
                  chips={previewChips}
                  badges={previewBadges}
                />
              )}
              <span className="text-[11.5px] text-[var(--muted)]/75">04:39 PM</span>
            </div>
            {placement === 'below_header' && badgeStyle !== 'hidden' && (
              <SkillAndMemoryBadges
                style={badgeStyle}
                skills={previewSkills}
                chips={previewChips}
                badges={previewBadges}
              />
            )}
            <div className="flex flex-wrap items-center gap-2 text-[12.5px] text-[var(--muted)]">
              <span className="inline-flex items-center gap-1.5">
                <Clock size={12.5} className="opacity-75" />
                <span className="font-medium tabular-nums">Completed 19 steps</span>
                <span className="font-mono text-[10.5px] text-[var(--muted)]/65">Show</span>
                <ChevronDown size={13} />
              </span>
              {placement === 'steps_row' && badgeStyle !== 'hidden' && (
                <SkillAndMemoryBadges
                  inline
                  style={badgeStyle}
                  skills={previewSkills}
                  chips={previewChips}
                  badges={previewBadges}
                />
              )}
            </div>
            {badgeStyle === 'hidden' && (
              <span className="mt-2 block font-mono text-[11px] text-[var(--muted)]">
                Zenko internal skills &amp; vault badges hidden
              </span>
            )}
          </div>
        </div>
      )
    },

    data_tables: () => (
      <div className="w-full max-w-[620px]">
        {ui.surface.table_style === 'chatcn_table' ? (
          <ChatCnTable
            title="Workspace Crate Metrics"
            headers={PREVIEW_TABLE_COLUMNS.map((c) => c.label)}
            rows={PREVIEW_TABLE_ROWS.map((r) =>
              PREVIEW_TABLE_COLUMNS.map((c) => String((r as Record<string, unknown>)[c.key] ?? '')),
            )}
          />
        ) : ui.surface.table_style === 'uistacks_streaming_table' ? (
          <UiStacksStreamingTable
            title="Workspace Crate Metrics"
            columns={PREVIEW_TABLE_COLUMNS.map((c) => c.label)}
            rows={PREVIEW_TABLE_ROWS.map((r) =>
              PREVIEW_TABLE_COLUMNS.map((c) => String((r as Record<string, unknown>)[c.key] ?? '')),
            )}
          />
        ) : (
          <DataTable
            columns={PREVIEW_TABLE_COLUMNS}
            rows={PREVIEW_TABLE_ROWS}
            tableStyle={ui.surface.table_style}
          />
        )}
      </div>
    ),

    element_chrome: () => <ElementChromePreview ui={ui} />,
    error_state: () => <ErrorStatePreview ui={ui} />,
    stopped_run: () => <StoppedRunPreview ui={ui} />,
    file_tree: () => <FileTreePreview ui={ui} />,
    web_search: () => <WebSearchPreview ui={ui} />,
    element_states: () => <ElementChromePreview ui={ui} />,

    chat_input: () => (
      <div className="w-full max-w-[660px]">
        <PromptComposer
          compactWrapper
          value={ctx.previewPrompt}
          onChange={ctx.setPreviewPrompt}
          onSend={() => {}}
          onStop={() => {}}
          isRunning={false}
          themeMode={activeMode}
          activeProvider={ctx.activeProvider}
          activeModel={activeModel}
          providers={ctx.providers}
          zmodes={ctx.zmodes}
          zmode="balanced"
          onSelectZMode={() => {}}
          thinkingLevels={FALLBACK_THINKING_LEVELS}
          thinkingEffort="medium"
          onSelectThinkingEffort={() => {}}
          configuredProviders={ctx.configuredProviders}
          models={ctx.models}
          onSelectProviderModel={() => {}}
          permissionMode="autonomous"
          onChangePermission={() => {}}
          streamingEnabled={true}
          onToggleStreaming={() => {}}
          totalTokens={10300}
          branchEditBanner={false}
          onCancelBranchEdit={() => {}}
          connectors={PREVIEW_CONNECTORS}
          isTemporaryChat={false}
          onToggleTemporaryChat={() => {}}
          composerStyle={ui.components.composer}
          popoverStyle={ui.surface.popover_style || 'gooey'}
        />
      </div>
    ),

    connectors_strip: () => (
      <div className="flex w-full max-w-[600px] flex-col gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>Active Workspace Connectors</span>
          <span style={{ color: 'var(--accent)' }}>
            {ui.components.composer.connectors_strip_style || 'uistacks_strip'}
          </span>
        </div>
        {ui.components.composer.connectors_strip_style === 'hidden' ? (
          <span className="font-mono text-[11.5px] text-[var(--muted)]">
            Connectors strip hidden above the composer.
          </span>
        ) : (
          <UiStacksConnectorsStrip
            connectors={PREVIEW_CONNECTORS}
            variant={ui.components.composer.connectors_strip_style || 'uistacks_strip'}
            onSelectConnector={(item) =>
              ctx.onTestToast?.(`Connector: ${item.label}`, 'info')
            }
          />
        )}
      </div>
    ),

    chat_mode_toggle: () => <ChatModeTogglePreview ui={ui} />,

    restore_points: () => <RestorePointsPreview ui={ui} />,

    cron_cards: () => <CronCardsPreview ui={ui} onToast={ctx.onTestToast} />,

    agent_roster: () => {
      const rosterStyle = ui.components.workspace_views?.agent_roster_style || 'uistacks_agent_roster'
      return (
        <div className="w-full max-w-[620px]">
          {rosterStyle === 'chatcn_subagent' ? (
            <div className="flex flex-col gap-2">
              <ChatCnHandoff
                fromAgent="Zenko Lead"
                toAgent={PREVIEW_SUBAGENTS[0].role}
                reason="Delegated workspace architecture verification"
              />
              <div className="grid gap-2 sm:grid-cols-2">
                {PREVIEW_SUBAGENTS.map((sa) => (
                  <ChatCnSubagent key={sa.id} agent={sa} />
                ))}
              </div>
            </div>
          ) : (
            <UiStacksAgentRoster subagents={PREVIEW_SUBAGENTS} style={rosterStyle} />
          )}
        </div>
      )
    },

    model_fallback: () => <ModelFallbackPreview ui={ui} activeModel={activeModel} />,

    mcp_servers: () => <McpServersPreview ui={ui} />,

    agent_builder: () => <AgentBuilderPreview ui={ui} onToast={ctx.onTestToast} />,

    concise_button: () => <ZModeButtonPreview ctx={ctx} />,

    composer_animation: () => <ComposerAnimationPreview ctx={ctx} />,

    input_cursor: () => <InputCursorPreview ui={ui} />,

    chat_metadata: () => {
      const badgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      return (
        <div className="flex w-full max-w-[600px] flex-col gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-5">
          {chatSlot.show_day_separators !== false && <DayDivider label="Today" />}
          <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
            <span className="font-semibold text-[var(--fg)]">Zenko</span>
            {badgeStyle !== 'hidden' && (
              <span
                className={cn(
                  'rounded-md px-1.5 py-0.5 font-mono text-[10.5px]',
                  MODEL_BADGE_CLASS[badgeStyle] || MODEL_BADGE_CLASS.bordered_chip,
                )}
              >
                {activeModel.includes('/') ? activeModel.split('/').pop() : activeModel || 'MiniMax-M3.1-Flash'}
              </span>
            )}
            {ui.widgets.show_timestamps && (
              <span className="font-mono text-[11px] text-[var(--muted)]/80">11:52 PM</span>
            )}
          </div>
          <p className="text-[13.5px] leading-relaxed text-[var(--fg)]/88">
            All 8 workspace crates compiled cleanly with zero warnings and 257 passing tests.
          </p>
          {ui.widgets.show_cost_badges && (
            <span
              title={`${formatTokenCount(417340, 'grouped')} tokens · ${formatTokenCount(363520, 'grouped')} cached · $0.0192`}
              className="font-mono text-[11px] tabular-nums text-[var(--muted)]"
            >
              {formatTokenCount(417340, chatSlot.token_format || 'compact_whole')} tok ·{' '}
              {formatTokenCount(363520, chatSlot.token_format || 'compact_whole')} cached · $0.0192
            </span>
          )}
        </div>
      )
    },

    model_picker: () => (
      <ModelPicker
        inlinePreview
        activeProvider={ctx.activeProvider}
        activeModel={activeModel}
        providers={ctx.providers}
        configuredProviders={ctx.configuredProviders}
        activeModels={ctx.models}
        pickerStyle={ui.components.composer.model_picker_style}
        triggerChrome={ui.components.composer.model_trigger_chrome}
        pillClass={
          ACTION_PILL_PREVIEW_CLASS[ui.components.composer.action_pills] ||
          ACTION_PILL_PREVIEW_CLASS.soft_tint
        }
        thinkingLevels={FALLBACK_THINKING_LEVELS}
        thinkingEffort="medium"
        onSelectThinkingEffort={() => {}}
        showThinkingControl={ui.components.composer.show_thinking_control !== false}
        thinkingSelectorStyle={ui.components.composer.thinking_selector_style || 'grid_pills'}
        open={true}
        onOpenChange={() => {}}
        onSelectProviderModel={() => {}}
      />
    ),

    left_menubar: () => (
      <Sidebar
        inlinePreview
        open={true}
        onToggle={() => {}}
        sessions={PREVIEW_SESSIONS}
        projects={PREVIEW_PROJECTS}
        activeSessionId="preview-1"
        activeView="chat"
        ui={ui}
        onSelectSession={() => {}}
        onNewSession={() => {}}
        onClearActiveSession={() => {}}
        onDeleteSession={() => {}}
        onOpenSettings={() => {}}
      />
    ),

    right_menubar: () => (
      <div className="flex items-center gap-8">
        <FloatingDock
          inlinePreview
          activeView={ctx.previewDockView}
          onSelectView={ctx.setPreviewDockView}
          ui={ui}
          onToggleMode={toggleMode}
          onOpenQuickCustomizer={() => {}}
          onOpenQuickSearch={() => ctx.onTestToast?.('Opens Global Fuzzy Search (⌘K)', 'info')}
          permissionMode="autonomous"
          onChangePermission={(p) => ctx.onTestToast?.(`Policy preview: ${p}`, 'info')}
          zmodes={ctx.zmodes}
          zmode="balanced"
          onSelectZMode={(m) => ctx.onTestToast?.(`ZMode preview: ${m}`, 'info')}
          collapsed={false}
          onToggleCollapse={() => {}}
        />
        <div className="flex max-w-[270px] flex-col gap-2 text-left">
          <span className="text-[12.5px] font-semibold text-[var(--fg)]">
            Interactive Dock Preview
          </span>
          <span className="text-[11.5px] leading-relaxed text-[var(--muted)]">
            Click Quick Search (⌘K), switch views, test Dark/Light toggle, or enable optional Policy and ZMode controls below.
          </span>
        </div>
      </div>
    ),

    canvas_texture: () => (
      <div className="zenko-canvas flex h-[210px] w-full max-w-[600px] flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-6 text-center">
        <div className="text-[14.5px] font-semibold text-[var(--fg)]">Workspace Canvas Backdrop</div>
        <div className="font-mono text-[11px] text-[var(--muted)]">
          pattern: <span style={{ color: 'var(--accent)' }}>{ui.surface.bg_pattern}</span>
        </div>
      </div>
    ),

    spacing_density: () => (
      <div className="flex w-full max-w-[580px] flex-col gap-2.5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>Active spacing density</span>
          <span style={{ color: 'var(--accent)' }}>{ui.layout.density}</span>
        </div>
        <div className="z-surface-card flex flex-col gap-2">
          <div className="flex items-center justify-between">
            <span className="text-[13px] font-semibold text-[var(--fg)]">Workspace Card Rhythm</span>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">live padding</span>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <div className="z-card-item px-3 py-2 text-[12px] text-[var(--fg)]/85">Compact metric row</div>
            <div className="z-card-item px-3 py-2 text-[12px] text-[var(--fg)]/85">Action panel row</div>
          </div>
        </div>
      </div>
    ),

    scrollbars_progress: () => (
      <div className="flex w-full max-w-[580px] flex-col gap-2.5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>
            scrollbar: {ui.surface.scrollbar_style || 'accent_thin'} · indicator:{' '}
            {ui.surface.scroll_indicator || 'none'}
          </span>
          <span>smooth: {ui.motion.smooth_scroll !== false ? 'on' : 'off'}</span>
        </div>
        <CompactScrollArea
          autoHeight
          smooth={ui.motion.smooth_scroll !== false}
          className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/75"
          viewportClassName="max-h-36 p-4 pr-5 text-[12.5px] leading-relaxed text-[var(--fg)]/88"
        >
          <p className="mb-2.5">
            Scroll inside this box to preview <strong>scrollbar styling</strong>,{' '}
            <strong>Skiper87 Edge Fade</strong>, <strong>Skiper89 Progress Bar</strong>, or{' '}
            <strong>Skiper94 Progress Ring</strong> live.
          </p>
          <p className="mb-2.5 text-[var(--muted)]">
            Native Rust 24/7 daemon with SQLite WAL storage, mimalloc, rustls, and bounded Tokio workers.
          </p>
          <p className="mb-2.5 text-[var(--muted)]">
            Zero Node.js at runtime — the entire React + Tailwind WebUI is compiled and embedded directly via rust-embed.
          </p>
          <p className="font-mono text-[11.5px]" style={{ color: 'var(--accent)' }}>
            --&gt; AGENT ok 1.1s · 28.4 MB VmRSS
          </p>
        </CompactScrollArea>
      </div>
    ),

    ui_typeface: () => (
      <div className="flex w-full max-w-[600px] flex-col gap-3 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/70 p-5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>UI font: {ui.typography.custom_ui_font || ui.typography.ui_font}</span>
          <span style={{ color: 'var(--accent)' }}>{ui.typography.base_size_px}px base</span>
        </div>
        <h3
          className="text-[21px] font-semibold tracking-[-0.02em] text-[var(--fg)]"
          style={{ fontFamily: 'var(--font-display)' }}
        >
          Local-first autonomous engineering, zero friction.
        </h3>
        <p className="text-[14px] leading-relaxed text-[var(--fg)]/85">
          Interface typography updates instantaneously across chat streams, navigation menus, settings, and dialogs using self-hosted SIL OFL variable fonts.
        </p>
      </div>
    ),

    mono_typeface: () => (
      <div className="flex w-full max-w-[600px] flex-col gap-3 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/70 p-5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>Mono font</span>
          <span style={{ color: 'var(--accent)' }}>
            {ui.typography.custom_mono_font || ui.typography.mono_font}
          </span>
        </div>
        <div className="rounded-lg border border-[var(--border)]/70 bg-[var(--bg)] p-3.5 font-mono text-[12.5px] leading-relaxed text-[var(--fg)]">
          <div>
            <span style={{ color: 'var(--accent)' }}>pub fn</span> resolve_effort(lvl: &amp;str) -&gt; ReasoningEffort {'{'}
          </div>
          <div className="pl-4 text-[var(--muted)]">
            // 0123456789 != == =&gt; &lt;= &gt;= -&gt; ::
          </div>
          <div className="pl-4">ReasoningEffort::parse(lvl).unwrap_or_default()</div>
          <div>{'}'}</div>
        </div>
        <div className="font-mono text-[11.5px] text-[var(--muted)]">
          <span style={{ color: 'var(--accent)' }}>--&gt;</span> GET /api/bootstrap 200 1.4ms · 28.4 MB VmRSS
        </div>
      </div>
    ),

    motion_speed: () => <MotionSpeedPreview ui={ui} />,

    theme_transition: () => (
      <div className="flex w-full max-w-[540px] flex-col items-center gap-3.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5 text-center">
        <div className="font-mono text-[11px] text-[var(--muted)]">
          Skiper26 reveal: <span style={{ color: 'var(--accent)' }}>{themeTransition}</span>
        </div>
        <ThemeToggle
          mode={activeMode}
          variant={themeTransition}
          iconVariant={ui.motion.theme_toggle_icon || 'default'}
          start="center"
          onToggle={toggleMode}
          className="h-11 rounded-full border border-[var(--border)] bg-[var(--card)] px-5 text-[12.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/55"
          iconClassName="size-4"
        />
        <span className="text-[11.5px] text-[var(--muted)]">
          Click the switch above to preview the live Dark / Light viewport transition.
        </span>
      </div>
    ),

    theme_toggle_icon: () => (
      <div className="flex w-full max-w-[540px] flex-col items-center gap-3.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5 text-center">
        <div className="font-mono text-[11px] text-[var(--muted)]">
          Skiper4 icon: <span style={{ color: 'var(--accent)' }}>{ui.motion.theme_toggle_icon || 'default'}</span>
        </div>
        <ThemeToggle
          mode={activeMode}
          variant={themeTransition}
          iconVariant={ui.motion.theme_toggle_icon || 'default'}
          start="center"
          onToggle={toggleMode}
          className="h-14 w-14 rounded-2xl border border-[var(--border)] bg-[var(--card)] text-[var(--fg)] hover:border-[var(--accent)]/55"
          iconClassName="size-7"
        />
        <span className="text-[11.5px] text-[var(--muted)]">
          Click to preview the SVG morph animation between Dark and Light mode.
        </span>
      </div>
    ),

    typography: () => (
      <div className="flex w-full max-w-[620px] flex-col gap-3 rounded-xl border border-[var(--border)]/75 bg-[var(--surface)]/65 p-5">
        <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
          <span>UI: {ui.typography.custom_ui_font || ui.typography.ui_font}</span>
          <span>Code: {ui.typography.custom_mono_font || ui.typography.mono_font}</span>
          <span>{ui.typography.base_size_px}px</span>
        </div>
        <h3
          className="text-[20px] font-semibold tracking-[-0.02em] text-[var(--fg)]"
          style={{ fontFamily: 'var(--font-display)' }}
        >
          Local-first autonomous engineering, zero friction.
        </h3>
        <p className="text-[13.5px] leading-relaxed text-[var(--fg)]/85">
          Typography updates instantly across every chat message, sidebar session, and Studio panel using self-hosted SIL OFL variable fonts.
        </p>
        <div className="rounded-lg border border-[var(--border)]/65 bg-[var(--bg)] px-3.5 py-2.5 font-mono text-[12px] text-[var(--fg)]">
          <span style={{ color: 'var(--accent)' }}>--&gt;</span> GET /api/bootstrap 200 1.4ms · 0123456789 !== ==&gt;
        </div>
      </div>
    ),

    layout: () => (
      <div className="zenko-canvas flex w-full max-w-[600px] flex-col gap-3.5 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <AgentAvatar
              variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
              frame={chatSlot.agent_avatar_frame || 'squircle'}
              icons={ui.icons}
              size={30}
              status="running"
            />
            <div>
              <div className="text-[14px] font-semibold text-[var(--fg)]">Zenko Canvas &amp; Motion</div>
              <div className="font-mono text-[10.5px] text-[var(--muted)]">
                {ui.surface.bg_pattern} · {ui.layout.density} · {ui.surface.scroll_indicator || 'none'}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <ThemeToggle
              mode={activeMode}
              variant={themeTransition}
              iconVariant={ui.motion.theme_toggle_icon || 'default'}
              start="center"
              onToggle={toggleMode}
              className="h-8 w-8 rounded-lg border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]"
              iconClassName="size-4"
            />
            <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
              {themeTransition} · {ui.motion.theme_toggle_icon || 'default'}
            </span>
          </div>
        </div>
        <SmoothCaretInput
          defaultValue="Type here to test Skiper106 smooth caret..."
          aria-label="Skiper106 smooth caret sandbox"
          className="w-full rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5 text-[12.5px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
        />
        <CompactScrollArea
          autoHeight
          className="rounded-lg border border-[var(--border)]/75 bg-[var(--surface)]/70"
          viewportClassName="max-h-24 p-3 pr-5 text-[12px] leading-relaxed text-[var(--fg)]/85"
        >
          <p className="mb-2">
            Scroll inside this box to preview <strong>Skiper87 Edge Fade</strong>,{' '}
            <strong>Skiper89 Progress Bar</strong>, or <strong>Skiper94 Progress Ring</strong> live.
          </p>
          <p className="mb-2 text-[var(--muted)]">
            Native Rust 24/7 daemon with SQLite WAL storage, mimalloc, rustls, and bounded Tokio workers.
          </p>
          <p className="font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
            --&gt; AGENT ok 1.1s · 28.4 MB VmRSS
          </p>
        </CompactScrollArea>
      </div>
    ),

    buttons: () => (
      <div className="flex flex-col items-center gap-3.5">
        <div className="flex flex-wrap items-center justify-center gap-2.5">
          {ui.buttons.style === 'vengeance_liquid' ? (
            <LiquidButton>
              <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary Liquid
            </LiquidButton>
          ) : ui.buttons.style === 'vengeance_animated' ? (
            <AnimatedButton>
              <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary Animated
            </AnimatedButton>
          ) : (
            <button type="button" className="z-btn z-btn-primary">
              <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary
            </button>
          )}
          <button type="button" className="z-btn z-btn-vermilion-soft">
            <ZenkoIcon slot="plus" icons={ui.icons} size={14} /> Accent Soft
          </button>
          <button type="button" className="z-btn z-btn-secondary">
            <ZenkoIcon slot="terminal" icons={ui.icons} size={14} /> Secondary
          </button>
          <button type="button" className="z-btn z-btn-ghost">
            Ghost
          </button>
          <button type="button" className="z-btn z-btn-danger">
            Danger
          </button>
        </div>
        <span className="font-mono text-[10.5px] text-[var(--muted)]">
          style:{ui.buttons.style} · shape:{ui.buttons.shape} · size:{ui.buttons.size} · motion:{ui.buttons.motion}
        </span>
      </div>
    ),

    card_surfaces: () => (
      <div className="flex w-full max-w-[600px] flex-col gap-3.5">
        <div className="z-surface-card flex flex-wrap items-center justify-between gap-2 text-[13px]">
          <div className="min-w-0">
            <div className="font-medium text-[var(--fg)]">Primary Surface Container</div>
            <div className="mt-0.5 text-[11.5px] text-[var(--muted)]">
              Applied across Dashboard charts, Memory, Settings Studio, and Workspace panels.
            </div>
          </div>
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            {ui.surface.card_style} · border:{ui.surface.card_border_style || 'inherit'} · bg:
            {ui.surface.card_bg_style || 'inherit'}
          </span>
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="z-card-item p-3 text-[12px]">
            <div className="font-semibold text-[var(--fg)]">Option Card Item</div>
            <div className="mt-0.5 text-[11px] text-[var(--muted)]">
              Border contrast:{' '}
              <span className="font-mono text-[var(--accent)]">
                {ui.surface.border_contrast || 'normal'}
              </span>
            </div>
          </div>
          <div className="z-card-item p-3 text-[12px]">
            <div className="font-semibold text-[var(--fg)]">Corner Radius</div>
            <div className="mt-0.5 font-mono text-[11px]" style={{ color: 'var(--accent)' }}>
              {ui.surface.radius_px}px global rounding
            </div>
          </div>
        </div>
      </div>
    ),

    link_hover: () => {
      const linkHoverStyle = ui.surface.link_hover_style || 'zenko_underline'
      const previewLink = (label: string) =>
        linkHoverStyle === 'zenko_underline' ? (
          <a
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            className="zenko-prose-link font-medium"
          >
            {label}
          </a>
        ) : linkHoverStyle.startsWith('skiper40_') ? (
          <a
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            className={cn('skiper40-link', `skiper40-link--${linkHoverStyle.slice('skiper40_'.length)}`)}
          >
            {label}
          </a>
        ) : (
          <LineHoverLink
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            variant={linkHoverStyle as LineHoverVariant}
            className="font-medium text-[var(--accent)]"
          >
            {label}
          </LineHoverLink>
        )

      return (
        <div className="flex w-full max-w-[560px] flex-col gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5">
          <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
            <span>Hover any link below</span>
            <span style={{ color: 'var(--accent)' }}>{linkHoverStyle}</span>
          </div>
          <p className="text-[14px] leading-relaxed text-[var(--fg)]/88">
            Explore {previewLink('Zenko Architecture')}, inspect {previewLink('SQLite WAL Storage')}, or jump to{' '}
            {previewLink('Rust Release Notes')} directly inside responses.
          </p>
        </div>
      )
    },

    surfaces: () => {
      const linkHoverStyle = ui.surface.link_hover_style || 'zenko_underline'
      const previewLink = (label: string) =>
        linkHoverStyle === 'zenko_underline' ? (
          <a
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            className="zenko-prose-link font-medium"
          >
            {label}
          </a>
        ) : linkHoverStyle.startsWith('skiper40_') ? (
          <a
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            className={cn('skiper40-link', `skiper40-link--${linkHoverStyle.slice('skiper40_'.length)}`)}
          >
            {label}
          </a>
        ) : (
          <LineHoverLink
            href="#preview-link"
            onClick={(e) => e.preventDefault()}
            variant={linkHoverStyle as LineHoverVariant}
            className="font-medium text-[var(--accent)]"
          >
            {label}
          </LineHoverLink>
        )

      return (
        <div className="flex w-full max-w-[580px] flex-col gap-3.5">
          <div className="z-surface-card flex items-center justify-between text-[13px]">
            <div>
              <div className="font-medium text-[var(--fg)]">Primary Surface Container</div>
              <div className="mt-0.5 text-[11.5px] text-[var(--muted)]">
                Applied across Dashboard charts, Memory, Settings, and Telemetry panels.
              </div>
            </div>
            <span className="font-mono text-[11px] text-[var(--muted)]">
              {ui.surface.card_style} · {ui.surface.radius_px}px
            </span>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div className="z-card-item p-3 text-[12px]">
              <div className="font-semibold text-[var(--fg)]">Option Card Item</div>
              <div className="mt-0.5 text-[11px] text-[var(--muted)]">
                Studio tiles, KPI cells &amp; vault stats
              </div>
            </div>
            <div className="z-card-item p-3 text-[12px]">
              <div className="font-semibold text-[var(--fg)]">Link Hover ({linkHoverStyle})</div>
              <div className="mt-1.5 flex flex-wrap items-center gap-3 text-[12px]">
                {previewLink('Zenko Docs')}
                {previewLink('SQLite WAL')}
              </div>
            </div>
          </div>
        </div>
      )
    },

    hover_hints: () => (
      <div className="flex w-full max-w-[580px] flex-col items-center gap-5">
        {ui.surface.show_hover_hints === false ? (
          <div className="rounded-xl border border-dashed border-[var(--border)] px-5 py-4 font-mono text-[11.5px] text-[var(--muted)]">
            Hover hints are currently disabled across the WebUI.
          </div>
        ) : (
          <div className="flex flex-wrap items-center justify-center gap-3">
            <ZenkoTooltipBadge label="Dashboard" />
            <ZenkoTooltipBadge label="Chat Workbench" />
            <ZenkoTooltipBadge label="Customization" shortcut="⌘." />
          </div>
        )}

        <div className="flex flex-wrap items-center justify-center gap-3">
          <ZenkoTooltip label="Dashboard" side="left">
            <button type="button" className="z-btn z-btn-secondary z-btn-sm">
              <ZenkoIcon slot="grid" icons={ui.icons} size={14} /> Hover: Dock Item
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Context used: 18% · 36.2k / 200k tokens" side="top">
            <button type="button" className="z-btn z-btn-secondary z-btn-sm font-mono text-[11.5px]">
              Hover: Context Meter
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Quick Theme Customizer" shortcut="⌘." side="right">
            <button type="button" className="z-btn z-btn-secondary z-btn-sm">
              <ZenkoIcon slot="palette" icons={ui.icons} size={14} /> Hover: Shortcut
            </button>
          </ZenkoTooltip>
        </div>

        <span className="font-mono text-[10.5px] text-[var(--muted)]">
          style:{ui.surface.tooltip_style || 'accent_edge'} · shape:{ui.surface.tooltip_shape || 'pill'} · motion:{ui.surface.tooltip_motion || 'spring'}
        </span>
      </div>
    ),

    dashboard_preview: () => <DashboardMiniPreview ui={ui} section="all" />,
    dashboard_layout: () => <DashboardMiniPreview ui={ui} section="layout" />,
    dashboard_charts: () => <DashboardMiniPreview ui={ui} section="charts" />,
    dashboard_heatmap: () => <DashboardMiniPreview ui={ui} section="heatmap" />,
    dashboard_modules: () => <DashboardMiniPreview ui={ui} section="modules" />,

    tasks_plans: () => {
      const taskStyle = chatSlot.task_list_style || 'aui_todo_list'
      const sampleTasks = [
        { id: 't1', text: 'Audit provider dialect thinking effort mapping', status: 'done' as const, description: 'verify: cargo test -p zenko-providers' },
        { id: 't2', text: 'Wire collapsed sidebar icon capsule rail', status: 'active' as const, description: 'in progress · all 5 sidebar frames' },
        { id: 't3', text: 'Run full workspace build and release tag', status: 'pending' as const, description: 'after: t2 · verify: just verify' },
      ]
      const previewSessionTasks: SessionTask[] = sampleTasks.map((t, idx) => ({
        id: t.id,
        session_id: 'preview',
        title: t.text,
        description: t.description,
        active_label: t.status === 'active' ? t.description : null,
        status: t.status === 'done' ? 'done' : t.status === 'active' ? 'in_progress' : 'pending',
        depends_on: [],
        priority: idx,
        created_at: '',
        updated_at: '',
      }))
      return (
        <div className="w-full max-w-[560px]">
          {taskStyle === 'chatcn_plan' ? (
            <ChatCnPlan
              title="Release Plan"
              summary="Live synchronized SQLite Task DAG"
              steps={sampleTasks.map((t) => ({
                id: t.id,
                label: t.text,
                status: t.status,
                detail: t.description,
              }))}
            />
          ) : taskStyle === 'chatcn_todo_list' ? (
            <ChatCnTodoList
              title="Release Checklist"
              steps={sampleTasks.map((t) => ({
                id: t.id,
                label: t.text,
                status: t.status,
                detail: t.description,
              }))}
            />
          ) : taskStyle === 'chatcn_task' ? (
            <div className="flex flex-col gap-1.5">
              {sampleTasks.map((t, idx) => (
                <ChatCnTask
                  key={t.id}
                  index={idx}
                  step={{ id: t.id, label: t.text, status: t.status, detail: t.description }}
                />
              ))}
            </div>
          ) : taskStyle === 'uistacks_plan_card' ? (
            <UiStacksPlanCard title="Release Plan" tasks={previewSessionTasks} />
          ) : taskStyle === 'uistacks_checks_list' ? (
            <UiStacksChecksList title="Verification Checks" tasks={previewSessionTasks} />
          ) : taskStyle === 'interior_task_steps' ? (
            <InteriorTaskSteps
              title="Release v0.0.61 Plan"
              current={1}
              steps={sampleTasks.map((t) => ({
                id: t.id,
                label: t.text,
                meta: t.description,
                status: t.status === 'done' ? 'done' : t.status === 'active' ? 'active' : 'pending',
              }))}
            />
          ) : taskStyle === 'dissolve_task_check' ? (
            <DissolveTaskList
              title="Release v0.0.61 Plan (Click any row)"
              items={sampleTasks}
              interactive={true}
            />
          ) : taskStyle === 'kobra_task_list' ? (
            <KobraTaskList title="Release v0.0.61 Plan" items={sampleTasks} />
          ) : taskStyle === 'kobra_plan_card' ? (
            <KobraPlanCard goal="Release v0.0.61 Plan" items={sampleTasks} />
          ) : (
            <TodoList title="Release v0.0.61 Plan" items={sampleTasks} className="max-w-none" />
          )}
        </div>
      )
    },

    questionnaires: () => {
      const qStyle = chatSlot.question_style || 'aui_question_flow'
      const sampleOpts = [
        { id: 'balanced', label: 'Balanced Reasoning', description: 'Adaptive reasoning depth with fast turn latency.', recommended: true },
        { id: 'deep', label: 'Deep Reasoning', description: 'Extended multi-step thinking for hard architecture edits.' },
        { id: 'max', label: 'Max Reasoning', description: 'Full reasoning budget for complex debugging.' },
      ]
      return (
        <div className="w-full max-w-[560px]">
          {qStyle === 'chatcn_questionnaire' ? (
            <ChatCnQuestionnaire
              item={{
                id: 'preview-q',
                session_id: 'preview',
                kind: 'option_list',
                title: 'Workspace Preference',
                question: 'Which default thinking depth should this workspace use?',
                context: 'You can override thinking depth per turn from the composer.',
                options: sampleOpts.map((o) => ({
                  id: o.id,
                  label: o.label,
                  description: o.description,
                  recommended: Boolean(o.recommended),
                })),
                recommended_option_id: 'balanced',
                status: 'pending',
                created_at: new Date().toISOString(),
              }}
              onResolve={() => ctx.onTestToast?.('Submitted ChatCN Questionnaire preview', 'success')}
            />
          ) : qStyle === 'uistacks_clarifying_question' ? (
            <UiStacksClarifyingQuestion
              overline="Clarification needed"
              question="Which default thinking depth should this workspace use?"
              context="You can override thinking depth per turn from the composer."
              options={sampleOpts}
              allowCustom={true}
              onSubmit={() => ctx.onTestToast?.('Submitted UIStacks clarification preview', 'success')}
            />
          ) : qStyle === 'beui_pro_questionnaire' ? (
            <BeuiProQuestionnaire
              title="Agent Clarification"
              stepLabel="Step 1/2"
              question="Which default thinking depth should this workspace use?"
              context="You can override thinking depth per turn from the composer."
              options={sampleOpts}
              allowCustom={true}
              onSubmit={() => ctx.onTestToast?.('Submitted questionnaire preview', 'success')}
            />
          ) : qStyle === 'kobra_question_card' ? (
            <KobraQuestionCard
              title="Decision Required"
              question="Which default thinking depth should this workspace use?"
              context="You can override thinking depth per turn from the composer."
              options={sampleOpts}
              allowCustom={true}
              onSubmit={() => ctx.onTestToast?.('Submitted Kobra card preview', 'success')}
            />
          ) : (
            <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 p-4">
              <p className="mb-2 text-[13.5px] font-medium text-[var(--fg)]">
                Which default thinking depth should this workspace use?
              </p>
              <OptionList
                options={sampleOpts}
                confirmLabel="Confirm selection"
                className="max-w-none border-0 bg-transparent p-0"
                onConfirm={() => ctx.onTestToast?.('Confirmed option preview', 'success')}
              />
            </div>
          )}
        </div>
      )
    },

    tabs_accordions: () => (
      <div className="flex w-full max-w-[560px] flex-col items-center gap-4">
        {tabsVariant === 'skiper96' ? (
          <ExpandableTabs
            value={ctx.previewTab}
            onValueChange={ctx.setPreviewTab}
            items={[
              { id: 'overview', label: 'Overview', icon: <Layers size={14} /> },
              { id: 'activity', label: 'Activity', icon: <Activity size={14} /> },
              { id: 'settings', label: 'Settings', icon: <Settings size={14} /> },
            ]}
          />
        ) : (
          <Tabs value={ctx.previewTab} onValueChange={ctx.setPreviewTab} variant={tabsVariant}>
            <TabsList>
              <TabsTrigger value="overview">Overview</TabsTrigger>
              <TabsTrigger value="activity">Activity</TabsTrigger>
              <TabsTrigger value="settings">Settings</TabsTrigger>
            </TabsList>
          </Tabs>
        )}
        <div className="w-full">
          {ui.surface.accordion_style === 'rareui_faq' ? (
            <RareFaq
              defaultValue="faq-1"
              accent="var(--accent)"
              avatar={<ZenkoFoxLogo size={16} variant="fox" />}
              items={[
                {
                  id: 'faq-1',
                  question: 'How does RareUI FAQ animate?',
                  answer: 'Questions pop out as conversational message bubbles with spring replies matching your 60/30/10 theme.',
                },
                {
                  id: 'faq-2',
                  question: 'Where does it appear in Zenko?',
                  answer: 'Enable Dashboard → Show Interactive FAQ or use it across collapsible studio sections.',
                },
              ]}
            />
          ) : ui.surface.accordion_style === 'compact' ? (
            <div className="flex flex-col gap-1.5 border-l border-[var(--border)] pl-3 text-[12.5px]">
              <div className="flex items-center gap-1.5 font-medium text-[var(--fg)]">
                <ChevronDown size={13} className="text-[var(--accent)]" />
                <span>Accordion style: compact</span>
              </div>
              <p className="pl-5 text-[12px] text-[var(--muted)]">
                Tight indented disclosure tree with zero outer card chrome.
              </p>
            </div>
          ) : (
            <BouncyAccordion
              collapsible
              defaultValue="acc-1"
              items={[
                {
                  id: 'acc-1',
                  title: <span className="text-[13px] font-medium">Accordion style: {ui.surface.accordion_style || 'bouncy'}</span>,
                  description: 'Click to test smooth spring disclosure transitions.',
                },
              ]}
            />
          )}
        </div>
      </div>
    ),

    tabs_only: () => (
      <div className="flex w-full max-w-[540px] flex-col items-center gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/70 p-5">
        <div className="font-mono text-[11px] text-[var(--muted)]">
          Tabs style: <span style={{ color: 'var(--accent)' }}>{tabsVariant}</span>
        </div>
        {tabsVariant === 'skiper96' ? (
          <ExpandableTabs
            value={ctx.previewTab}
            onValueChange={ctx.setPreviewTab}
            items={[
              { id: 'overview', label: 'Overview', icon: <Layers size={14} /> },
              { id: 'activity', label: 'Activity', icon: <Activity size={14} /> },
              { id: 'settings', label: 'Settings', icon: <Settings size={14} /> },
            ]}
          />
        ) : (
          <Tabs value={ctx.previewTab} onValueChange={ctx.setPreviewTab} variant={tabsVariant}>
            <TabsList>
              <TabsTrigger value="overview">Overview</TabsTrigger>
              <TabsTrigger value="activity">Activity</TabsTrigger>
              <TabsTrigger value="settings">Settings</TabsTrigger>
            </TabsList>
          </Tabs>
        )}
      </div>
    ),

    accordion_only: () => (
      <div className="w-full max-w-[560px]">
        {ui.surface.accordion_style === 'rareui_faq' ? (
          <RareFaq
            defaultValue="faq-1"
            accent="var(--accent)"
            avatar={<ZenkoFoxLogo size={16} variant="fox" />}
            items={[
              {
                id: 'faq-1',
                question: 'How does RareUI FAQ animate?',
                answer: 'Questions pop out as conversational message bubbles with spring replies matching your 60/30/10 theme.',
              },
              {
                id: 'faq-2',
                question: 'Where does it appear in Zenko?',
                answer: 'Enable Dashboard -> RareUI Interactive FAQ or use it across collapsible sections.',
              },
            ]}
          />
        ) : ui.surface.accordion_style === 'compact' ? (
          <div className="flex flex-col gap-1.5 border-l border-[var(--border)] pl-3 text-[12.5px]">
            <div className="flex items-center gap-1.5 font-medium text-[var(--fg)]">
              <ChevronDown size={13} className="text-[var(--accent)]" />
              <span>Accordion style: compact</span>
            </div>
            <p className="pl-5 text-[12px] text-[var(--muted)]">
              Tight indented disclosure tree with zero outer card chrome.
            </p>
          </div>
        ) : (
          <BouncyAccordion
            collapsible
            defaultValue="acc-1"
            items={[
              {
                id: 'acc-1',
                title: <span className="text-[13px] font-medium">Accordion style: {ui.surface.accordion_style || 'bouncy'}</span>,
                description: 'Click to test smooth spring disclosure transitions.',
              },
            ]}
          />
        )}
      </div>
    ),

    alerts_only: () => <OverlaysPreview ctx={ctx} section="alerts" />,
    command_palette_only: () => <OverlaysPreview ctx={ctx} section="palette" />,
    modals_popovers_only: () => <OverlaysPreview ctx={ctx} section="modals" />,

    overlays: () => <OverlaysPreview ctx={ctx} />,

    toasts: () => <ToastPreview ctx={ctx} />,

    notices_banners: () => {
      const noticeStyle = chatSlot.notice_banner_style || 'chatcn_banners'
      const dividerStyle = chatSlot.divider_style || 'classic_line'
      return (
        <div className="flex w-full max-w-[620px] flex-col gap-3">
          <ChatCnRateLimitBanner
            title="Provider rate limit (HTTP 429)"
            detail="OpenRouter burst ceiling hit — automatic backoff active or switch to your fallback model."
            retryAfterSeconds={18}
            variant={noticeStyle}
            onRetry={() => ctx.onTestToast?.('Retrying turn...', 'info')}
            onSwitchModel={() => ctx.onTestToast?.('Opening model switcher...', 'info')}
          />
          <ChatCnSafetyNotice
            title="Workspace safety policy active"
            description="Destructive shell commands require explicit confirmation in Balanced mode."
            category="Balanced Policy"
            variant={noticeStyle}
            actionLabel="Review Policy"
            onAction={() => ctx.onTestToast?.('Policy settings preview', 'info')}
          />
          <ChatCnSystemNotice
            title="Temporary Chat"
            message="This conversation stays out of sidebar history until saved."
            tone="accent"
          />
          {dividerStyle === 'classic_line' ? (
            <DayDivider label="Today · 14 messages compacted" />
          ) : (
            <ChatCnConversationDivider
              label="Today"
              meta="14 messages compacted"
              styleVariant={dividerStyle}
            />
          )}
        </div>
      )
    },

    rich_blocks: () => (
      <div className="flex w-full max-w-[640px] flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-[12px]">
          <span className="text-[var(--muted)]">
            Inline code:{' '}
            <ChatCnInlineCode copyable={chatSlot.markdown_style === 'chatcn_markdown'}>
              just verify
            </ChatCnInlineCode>
          </span>
          <ChatCnSelectionToolbar
            variant={chatSlot.selection_toolbar_style || 'chatcn_floating'}
            previewText="SQLite WAL mode keeps Zenko under 28 MB RSS"
            onQuote={() => ctx.onTestToast?.('Quoted selection into composer', 'info')}
            onExplain={() => ctx.onTestToast?.('Explaining selected text', 'info')}
            onFollowUp={() => ctx.onTestToast?.('Started follow-up prompt', 'info')}
          />
        </div>

        <ChatCnCommitCard
          commit={{
            sha: '4c99bce8a1',
            message: 'feat(webui): chat projects, fuzzy quick search & ChatCN pack',
            author: 'zenko-bot',
            branch: 'main',
            timestamp: 'just now',
            filesChanged: 14,
            additions: 642,
            deletions: 88,
          }}
        />

        <div className="grid gap-3 md:grid-cols-2">
          <ChatCnPackageInfo
            pkg={{
              name: 'zenko-core',
              previousVersion: '0.1.127',
              version: '0.1.128',
              registry: 'cargo',
              license: 'MIT',
              description: 'Declarative Studio schema & zero-hardcoding runtime core.',
            }}
          />
          <ChatCnDeployStatus
            deploy={{
              target: 'zenko-webui (embedded)',
              status: 'ready',
              branch: 'main',
              durationLabel: '3.2s',
              url: 'http://127.0.0.1:4190',
            }}
          />
        </div>

        <ChatCnTestResults
          report={{
            suite: 'cargo test --workspace',
            passed: 184,
            failed: 0,
            durationLabel: '2.1s',
            cases: [
              { name: 'ui::legacy_ui_customization_deserializes_with_beui_defaults', status: 'passed', durationMs: 4 },
              { name: 'sqlite::projects_and_session_organization_roundtrip', status: 'passed', durationMs: 11 },
            ],
          }}
        />

        <ChatCnSchemaDisplay
          schema={{
            method: 'PATCH',
            path: '/api/sessions/{id}',
            summary: 'Update chat title, pin state, or project folder assignment.',
            fields: [
              { name: 'title', type: 'string', description: 'Optional renamed chat title' },
              { name: 'pinned', type: 'boolean', description: 'Pin conversation to top of list' },
              { name: 'project_id', type: 'string | null', description: 'Target project folder ID' },
            ],
          }}
        />

        <div className="grid gap-3 md:grid-cols-2">
          <ChatCnMath expression="E[T] = \frac{\sum_{i=1}^{n} t_i}{n} \pm \sigma" />
          <ChatCnJsonViewer
            title="Runtime Snapshot"
            data={{ rss_mb: 28.4, wal_mode: true, crates: 8, streaming: 'sse' }}
          />
        </div>

        <ChatCnMermaid code={'flowchart LR\n  User[Prompt] --> Plan[Reasoning]\n  Plan --> Tools[Tool Batch]\n  Tools --> Out[Response]'} />

        <div className="rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3">
          <div className="mb-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
            ANSI Terminal Output
          </div>
          <ChatCnAnsiOutput text={'\x1b[1;32m✓ Finished\x1b[0m release profile in \x1b[33m4.8s\x1b[0m · 0 warnings'} />
        </div>

        <ChatCnGenUi
          spec={{
            title: 'Zenko Performance Summary',
            subtitle: 'Live GenUI metrics widget rendered from structured JSON',
            metrics: [
              { label: 'Idle RAM', value: '28 MB', delta: '-12%' },
              { label: 'Cold Boot', value: '140ms', delta: 'fast' },
              { label: 'Pass Rate', value: '100%', delta: '184/184' },
            ],
          }}
        />

        <ChatCnDocumentViewer
          doc={{
            id: 'arch-doc',
            title: 'Zenko Architecture Spec',
            page: 'Section 4.2',
            excerpt:
              'All UI component catalogs, theme palettes, and Studio options are served declaratively from zenko-core with zero frontend hardcoding.',
          }}
        />
      </div>
    ),

    browser_chrome: () => {
      const b = ui.components.browser || {
        chrome_style: 'minimal',
        window_controls: 'minimal_glyphs',
        beam_enabled: true,
        beam_style: 'md',
        beam_color_variant: 'theme_accent',
        beam_strength: 0.75,
        cursor_enabled: true,
        cursor_style: 'bibata_modern_classic',
        cursor_size_px: 26,
        floating_menu_enabled: true,
        floating_menu_position: 'bottom-center',
        page_agent_hud: true,
      }
      return (
        <div className="w-full max-w-[660px]">
          <ZenkoBrowserLivePreview overlay={b} themeMode={activeMode} tall />
        </div>
      )
    },

    browser_beam: () => {
      const b = ui.components.browser || {
        chrome_style: 'minimal',
        window_controls: 'minimal_glyphs',
        beam_enabled: true,
        beam_style: 'md',
        beam_color_variant: 'theme_accent',
        beam_strength: 0.75,
        cursor_enabled: true,
        cursor_style: 'bibata_modern_classic',
        cursor_size_px: 26,
        floating_menu_enabled: true,
        floating_menu_position: 'bottom-center',
        page_agent_hud: true,
      }
      return (
        <div className="w-full max-w-[660px]">
          <ZenkoBrowserLivePreview overlay={b} themeMode={activeMode} tall />
        </div>
      )
    },

    browser_cursor: () => {
      const b = ui.components.browser || {
        chrome_style: 'minimal',
        window_controls: 'minimal_glyphs',
        beam_enabled: true,
        beam_style: 'md',
        beam_color_variant: 'theme_accent',
        beam_strength: 0.75,
        cursor_enabled: true,
        cursor_style: 'bibata_modern_classic',
        cursor_size_px: 26,
        floating_menu_enabled: true,
        floating_menu_position: 'bottom-center',
        page_agent_hud: true,
      }
      return (
        <div className="w-full max-w-[660px]">
          <ZenkoBrowserLivePreview overlay={b} themeMode={activeMode} tall />
        </div>
      )
    },
  }

  return (MAP[previewKey] || MAP.surfaces)()
}
