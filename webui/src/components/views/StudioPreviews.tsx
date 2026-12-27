import { useRef, useState, type ReactNode } from 'react'
import { motion } from 'motion/react'
import {
  Activity,
  ArrowDown,
  ArrowUp,
  ArrowUpRight,
  BrainIcon,
  Check,
  ChevronDown,
  Clock,
  CornerDownLeft,
  FolderSearch,
  Layers,
  Search,
  Send,
  Settings,
  Sparkles,
} from 'lucide-react'
import { formatTokenCount, resolveGlobalMenuOpenAnimation, resolveGlobalScrollbarTokens } from '@/lib/api'
import { resolveMenuOpenMotion, resolveMenuTransformOrigin } from '@/lib/menu-motion'
import {
  formatTurnTimestamp,
  resolveArtifactDisplayStyle,
  resolveBgClass,
  resolveBorderClass,
  resolveComponentChrome,
} from '@/lib/chrome'
import { EASE_OUT } from '@/lib/ease'
import { splitIntoStreamingSegments, type ZenkoVaultBadge } from '@/lib/elements'
import type {
  ActiveView,
  ArtifactKindKey,
  ComponentSlots,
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
import {
  DesktopSidebarControlsBar,
  DesktopTitlebar,
  resolveDesktopTitlebarConfig,
} from '@/components/desktop/DesktopTitlebar'
import { GlobalPreviewSidebar } from '@/components/preview/GlobalPreviewSidebar'
import { DESKTOP_ZOOM_PRESETS, clampAppZoom, clampChatZoom } from '@/lib/desktop'
import { TweenlyNotificationFeedItem } from '@/components/ui/TweenlyNotificationFeed'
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
import { LibrariesMetalFx } from '@/components/libraries/LibrariesDevKit'
import { KnownsAlert, SpectrumToastStack } from '@/components/ui/extra-registry-variants'
import { KryptoniteAlert, KryptoniteToast } from '@/components/kryptonite/KryptoniteKit'
import { RareUiToast } from '@/components/rareui/task-list-and-toast'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CompactHorizontalScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { HeroScrollShadow } from '@/components/ui/HeroScrollShadow'
import { FloatingModeMenu } from '@/components/chat/FloatingModeMenu'
import { ZModeControl } from '@/components/chat/ZModeControl'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { PromptComposer } from '@/components/chat/PromptComposer'
import { Sidebar } from '@/components/chat/Sidebar'
import { ZenkoBrowserLivePreview } from '@/components/views/BrowserOverlayStudio'
import { resolveDomainHex } from '@/components/graph/GraphCanvas'
import {
  usePlayOnceAgentRun,
  usePlayOnceBurst,
  usePlayOnceTokenStream,
} from '@/components/views/StudioAnimatedPreviews'
import { renderChatCnStudioPreview } from '@/components/views/ChatCnStudioPreviews'
import {
  BeuiAlertPreview,
  BeuiPopoverPreview,
  BeuiScrollEffectPreview,
  BeuiTabsPreview,
  BeuiToastStackPreview,
  renderBeuiFoundationPreview,
} from '@/components/views/BeuiFoundationPreviews'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { AgentExecutionChain } from '@/components/chat/AgentExecutionChain'

const MODEL_BADGE_CLASS: Record<string, string> = {
  bordered_chip: 'rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10.5px] font-mono text-[var(--muted)]',
  minimal_text: 'text-[10.5px] font-mono text-[var(--muted)]',
  accent_dot: 'inline-flex items-center gap-1.5 text-[10.5px] font-mono text-[var(--fg)]',
  hidden: 'hidden',
}

const USER_BUBBLE_CLASS: Record<string, string> = {
  soft_card: 'rounded-chatcn-xl bg-chatcn-fill px-4 py-2.5 text-chatcn-fg',
}

function MarkdownProse({ text }: { text: string; [key: string]: unknown }) {
  return <Markdown>{text}</Markdown>
}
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
import { Loader, type LoaderVariant } from '@/components/motion/loader'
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
  replayTick?: number
  onTestToast?: (msg: string, kind?: 'info' | 'success' | 'error') => void
  onPatchUi?: (mutator: (draft: UiCustomization) => void) => void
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

function ExecutionChainPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const mode = chatSlot.execution_flow_mode || 'interleaved_chain'
  const triggerKey = `${mode}-${replayTick}`
  const [manualOpen, setManualOpen] = useState<boolean | null>(null)
  const sim = usePlayOnceAgentRun(triggerKey)

  const autoOpen = sim.isLive
    ? chatSlot.chain_auto_expand_live !== false
    : chatSlot.chain_collapse_on_complete === false || mode === 'split_two_cards'
  const effectiveOpen = manualOpen !== null ? manualOpen : autoOpen

  return (
    <div className="flex w-full max-w-[600px] flex-col gap-3">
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
        <div className="rounded-[var(--radius-sm)] border border-[var(--border)]/45 bg-[var(--bg)]/55 px-3.5 py-2.5 text-[12.5px] leading-relaxed text-[var(--fg)]/88">
          All 101 workspace tests passed. Updated schema and verified legacy serialization.
        </div>
      )}
    </div>
  )
}

function ChatStylePresetPreview({ ctx }: { ctx: StudioPreviewContext }) {
  const { ui, activeModel, replayTick = 0 } = ctx
  const chatSlot = ui.components.chat_page
  const presetKey = `${chatSlot.chat_style_preset || 'custom'}-${chatSlot.execution_flow_mode || 'interleaved_chain'}-${replayTick}`
  const sim = usePlayOnceAgentRun(presetKey)
  const [manualOpen, setManualOpen] = useState<boolean | null>(null)
  const autoOpen = sim.isLive
    ? chatSlot.chain_auto_expand_live !== false
    : chatSlot.chain_collapse_on_complete === false ||
      chatSlot.execution_flow_mode === 'split_two_cards'
  const effectiveOpen = manualOpen !== null ? manualOpen : autoOpen

  const assistantBorderMap: Record<string, string> = {
    inherit: '',
    hairline: 'rounded-[var(--radius)] border border-[var(--border)] p-3.5',
    accent_left: 'border-l-2 border-l-[var(--accent)] pl-3.5 py-0.5',
    top_rule: 'border-t border-[var(--border)] pt-3.5',
    dashed: 'rounded-[var(--radius)] border border-dashed border-[var(--border-strong)] p-3.5',
    none: '!border-0',
  }
  const assistantBgMap: Record<string, string> = {
    inherit: '',
    transparent: '!bg-transparent',
    surface_tint: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_72%,transparent)] p-3.5',
    card_solid: 'rounded-[var(--radius)] !bg-[var(--card)] p-3.5',
    canvas_match: 'rounded-[var(--radius)] !bg-[var(--bg)] p-3.5',
    glass: 'rounded-[var(--radius)] !bg-[color-mix(in_srgb,var(--surface)_68%,transparent)] backdrop-blur-md p-3.5',
  }

  return (
    <div
      data-chat-bg={chatSlot.background}
      className={cn(
        'zenko-chat-bg flex w-full max-w-[640px] flex-col overflow-hidden rounded-xl border border-[var(--border)]/80 bg-[var(--bg)]',
        ui.layout.chat_layout === 'terminal_stream' && 'font-mono',
      )}
    >
      <div className="flex flex-col gap-4 p-4">
        {/* User Message */}
        <div className={cn('flex flex-col', ui.layout.chat_layout === 'uistacks_ai_column' ? 'items-start' : 'items-end')}>
          {chatSlot.show_user_label && (
            <span className="mb-1 text-[10.5px] font-medium text-[var(--muted)]">You</span>
          )}
          {renderUserBubblePreview(chatSlot, 'Audit WebUI customization and verify tests', 'text-[12.5px]')}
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
              <span
                className={cn(
                  MODEL_BADGE_CLASS[chatSlot.model_badge_style || 'bordered_chip'] ||
                    MODEL_BADGE_CLASS.bordered_chip,
                  resolveComponentChrome(chatSlot, 'model_badge', {
                    padIfStyled: 'px-2 py-0.5',
                    radiusClass: 'rounded-md',
                  }),
                )}
              >
                {activeModel.split('/').pop()}
              </span>
            )}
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
            <p className="mt-2 text-[12.5px] leading-relaxed text-[var(--fg)]/90">
              Upgraded the Chat Page and Appearance Studio with full structural controls and strict global theme inheritance.
            </p>
          )}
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

function ModeFloatMenuPreview({ ui }: { ui: UiCustomization }) {
  const [simMode, setSimMode] = useState<'temp' | 'plan' | 'subagent'>('temp')
  const chatSlot = ui.components.chat_page
  return (
    <div className="flex w-full max-w-[640px] flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--muted)]">
        <span>Preview active mode:</span>
        <div className="flex items-center gap-1.5">
          {([
            ['temp', 'Temporary / Incognito'],
            ['plan', 'Plan Mode'],
            ['subagent', 'Subagent'],
          ] as const).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setSimMode(id)}
              className={cn(
                'cursor-pointer rounded-full border px-2.5 py-0.5 text-[10.5px] transition-colors',
                simMode === id
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--bg))] text-[var(--fg)]'
                  : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {label}
            </button>
          ))}
        </div>
      </div>
      <div
        data-chat-bg={chatSlot.background}
        className="zenko-chat-bg relative flex h-[220px] w-full flex-col justify-center overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)] px-6 py-12"
      >
        <FloatingModeMenu
          inlinePreview
          isTemporary={simMode === 'temp'}
          isSubagent={simMode === 'subagent'}
          permissionMode={simMode === 'plan' ? 'plan' : 'balanced'}
          isRunning={false}
          chatSlot={chatSlot}
          onPromoteTemporary={() => {}}
          onExitTemporary={() => {}}
          onApprovePlan={() => {}}
          onReturnToParent={() => {}}
        />
        <div className="mx-auto flex w-full max-w-[420px] flex-col gap-2 opacity-75">
          <div className="ml-auto rounded-xl border border-[var(--border)] bg-[var(--card)] px-3 py-1.5 text-[12px] text-[var(--fg)]">
            {simMode === 'temp'
              ? 'Draft an architectural brainstorm privately.'
              : simMode === 'plan'
                ? 'Propose a safe migration plan before editing.'
                : 'Audit crate dependencies in isolated worker.'}
          </div>
          <div className="text-[12px] text-[var(--muted)]">
            Zero permanent top header chrome — floating controls appear only while this mode is active.
          </div>
        </div>
      </div>
    </div>
  )
}

function ArtifactPreviewStage({
  chatSlot,
  artifactKey,
  rawFallback,
  children,
}: {
  chatSlot: ComponentSlots['chat_page']
  artifactKey: ArtifactKindKey
  rawFallback: string
  children: ReactNode
}) {
  const mode = resolveArtifactDisplayStyle(chatSlot, artifactKey)
  const chrome = resolveComponentChrome(chatSlot, `artifact_${artifactKey}`, {
    padIfStyled: 'p-2.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  if (mode === 'hidden') {
    return (
      <div className="w-full max-w-[580px] rounded-xl border border-dashed border-[var(--border)] px-5 py-7 text-center font-mono text-[11.5px] text-[var(--muted)]">
        This artifact renderer is hidden inline (select Rich Interactive or Compact Card to show).
      </div>
    )
  }
  if (mode === 'raw') {
    return (
      <pre
        className={cn(
          'w-full max-w-[600px] overflow-x-auto rounded-[var(--radius)] border border-[var(--border)] bg-[var(--bg)] p-3.5 font-mono text-[11.5px] leading-relaxed text-[var(--fg)]/90',
          chrome,
        )}
      >
        <code>{rawFallback}</code>
      </pre>
    )
  }
  return (
    <div
      className={cn(
        'w-full max-w-[600px] min-w-0',
        mode === 'compact' && 'scale-[0.96] origin-top opacity-95',
        chrome,
      )}
    >
      {children}
    </div>
  )
}

function KnowledgeGraphPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const isLight = ui.mode === 'light'
  const [hoverTick, setHoverTick] = useState(0)
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null)
  const graphStyle = ui.components.knowledge_graph?.graph_style || 'universe'
  const labelMode = ui.components.knowledge_graph?.label_mode || 'hover_connected'
  const triggerKey = `${graphStyle}-${ui.components.knowledge_graph?.default_layout || 'clusters'}-${replayTick}-${hoverTick}`
  const burst = usePlayOnceBurst(triggerKey, 2800)
  const g = {
    graph_style: graphStyle,
    label_mode: labelMode,
    default_layout: ui.components.knowledge_graph?.default_layout || 'clusters',
    size_metric: ui.components.knowledge_graph?.size_metric || 'uniform',
    hud_style: ui.components.knowledge_graph?.hud_style || 'minimal_strip',
    show_community_hulls: ui.components.knowledge_graph?.show_community_hulls ?? true,
    show_arrows: ui.components.knowledge_graph?.show_arrows ?? true,
    show_labels: ui.components.knowledge_graph?.show_labels ?? true,
    show_glow: ui.components.knowledge_graph?.show_glow ?? true,
    show_particles: ui.components.knowledge_graph?.show_particles ?? true,
    curved_links: ui.components.knowledge_graph?.curved_links ?? false,
    show_space_field: ui.components.knowledge_graph?.show_space_field ?? true,
  }
  const animatePulses = g.show_particles && (burst.active || hoveredIdx !== null)
  const isUniverse = g.graph_style === 'universe'
  const isFlowchart = g.graph_style === 'flowchart'
  const isObsidian = g.graph_style === 'obsidian'
  const isCircuit = g.graph_style === 'neural_circuit'

  const nodes = isFlowchart
    ? [
        { id: 'core', x: 74, y: 98, r: 10, label: 'zenko-core', domain: 'brain' as const, hub: true },
        { id: 'mem', x: 204, y: 54, r: 8, label: 'memory', domain: 'memory' as const, hub: false },
        { id: 'ui', x: 204, y: 142, r: 9, label: 'skills', domain: 'skill' as const, hub: false },
        { id: 'tools', x: 342, y: 58, r: 7.5, label: 'concepts', domain: 'concept' as const, hub: false },
        { id: 'graph', x: 342, y: 140, r: 8.5, label: 'research', domain: 'research' as const, hub: false },
      ]
    : g.default_layout === 'radial'
      ? [
          { id: 'core', x: 210, y: 102, r: 12, label: 'zenko-core', domain: 'code_subsystem' as const, hub: true },
          { id: 'mem', x: 112, y: 54, r: 8, label: 'memory', domain: 'memory' as const, hub: false },
          { id: 'ui', x: 308, y: 54, r: 9, label: 'webui', domain: 'skill' as const, hub: false },
          { id: 'tools', x: 112, y: 148, r: 7.5, label: 'concepts', domain: 'concept' as const, hub: false },
          { id: 'graph', x: 308, y: 148, r: 8.5, label: 'research', domain: 'research' as const, hub: false },
        ]
      : g.default_layout === 'cluster' || g.default_layout === 'clusters'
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

  const edges: Array<[number, number]> = isFlowchart
    ? [
        [0, 1],
        [0, 2],
        [1, 3],
        [2, 4],
        [1, 4],
      ]
    : [
        [0, 1],
        [0, 2],
        [0, 3],
        [0, 4],
        [2, 4],
      ]

  const connectedSet = new Set<number>()
  if (hoveredIdx !== null) {
    connectedSet.add(hoveredIdx)
    for (const [a, b] of edges) {
      if (a === hoveredIdx) connectedSet.add(b)
      if (b === hoveredIdx) connectedSet.add(a)
    }
  }

  const stars = [
    [28, 34, 0.9], [66, 120, 1.1], [148, 30, 0.8], [244, 28, 1.2],
    [364, 42, 0.9], [392, 114, 1.1], [352, 174, 0.8], [52, 174, 1.0],
    [186, 176, 0.7], [262, 178, 0.9], [386, 166, 0.7], [16, 86, 0.8],
  ]

  return (
    <div
      data-slot="knowledge-graph-preview"
      data-graph-style={g.graph_style}
      data-label-mode={g.label_mode}
      onMouseEnter={() => setHoverTick((t) => t + 1)}
      onMouseLeave={() => setHoveredIdx(null)}
      className="relative flex h-[244px] w-full max-w-[640px] flex-col overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--bg)]"
    >
      {/* Minimal Floating Glass HUD Preview */}
      <div
        className={cn(
          'z-10 flex items-center justify-between gap-2 px-3 py-1.5 font-mono text-[10px] text-[var(--muted)]',
          g.hud_style === 'docked_toolbar' || g.hud_style === 'bordered_panel'
            ? 'border-b border-[var(--border)] bg-[var(--surface)]'
            : g.hud_style === 'compact_strip' || g.hud_style === 'minimal_strip'
              ? 'mx-auto mt-2.5 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/85 px-3.5 py-1 backdrop-blur-md'
              : 'mx-3 mt-2.5 rounded-full border border-[var(--border)]/75 bg-[color-mix(in_srgb,var(--surface)_78%,transparent)] backdrop-blur-md',
        )}
      >
        <span className="text-[var(--fg)]">
          Graph · {g.graph_style.replace('_', ' ')}
        </span>
        <span>
          {g.label_mode === 'hover_connected'
            ? 'hover node to reveal links'
            : g.label_mode.replace('_', ' ')}
        </span>
      </div>

      <svg viewBox="0 0 420 194" className="h-full w-full flex-1">
        <defs>
          <marker id="kg-arrow" viewBox="0 0 10 10" refX="14" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse">
            <path d="M 0 1 L 10 5 L 0 9 z" fill="var(--muted)" opacity="0.6" />
          </marker>
          <pattern id="kg-dot-grid" width="18" height="18" patternUnits="userSpaceOnUse">
            <circle cx="2" cy="2" r="0.85" fill="var(--border)" opacity="0.7" />
          </pattern>
          <pattern id="kg-circuit-grid" width="24" height="24" patternUnits="userSpaceOnUse">
            <path d="M 24 0 L 0 0 0 24" fill="none" stroke="var(--border)" strokeWidth="0.6" opacity="0.45" />
          </pattern>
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

        {isFlowchart && <rect width="420" height="194" fill="url(#kg-dot-grid)" />}
        {isCircuit && <rect width="420" height="194" fill="url(#kg-circuit-grid)" />}

        {/* Cosmic Universe Orbital Rings + Starfield */}
        {isUniverse && (
          <g opacity="0.22">
            <circle cx="210" cy="100" r="56" fill="none" stroke="var(--accent)" strokeDasharray="3 5" strokeWidth="0.8" />
            <circle cx="210" cy="100" r="102" fill="none" stroke="var(--accent)" strokeDasharray="3 6" strokeWidth="0.7" />
          </g>
        )}
        {isUniverse &&
          g.show_space_field &&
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
        {isUniverse && g.show_community_hulls && (
          <>
            <ellipse cx="145" cy="108" rx="92" ry="66" fill="url(#kg-nebula-1)" />
            <ellipse cx="304" cy="108" rx="82" ry="62" fill="url(#kg-nebula-2)" />
          </>
        )}

        {/* Style-Aware Connections + Flowing Pulse Particles */}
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
          const pathD = isFlowchart
            ? `M ${na.x + 22} ${na.y} C ${mx} ${na.y}, ${mx} ${nb.y}, ${nb.x - 22} ${nb.y}`
            : isCircuit
              ? `M ${na.x} ${na.y} L ${mx} ${na.y} L ${mx} ${nb.y} L ${nb.x} ${nb.y}`
              : g.curved_links
                ? `M ${na.x} ${na.y} Q ${cx} ${cy} ${nb.x} ${nb.y}`
                : `M ${na.x} ${na.y} L ${nb.x} ${nb.y}`
          const pulseColor = resolveDomainHex(na.domain, isLight)
          const edgeActive = hoveredIdx === null || a === hoveredIdx || b === hoveredIdx
          return (
            <g key={idx} opacity={edgeActive ? 1 : 0.14}>
              <path
                d={pathD}
                fill="none"
                stroke={`url(#kg-edge-${idx})`}
                strokeWidth={hoveredIdx !== null && edgeActive ? '1.9' : '1.3'}
                markerEnd={g.show_arrows ? 'url(#kg-arrow)' : undefined}
              />
              {animatePulses && edgeActive && (
                <circle key={`${triggerKey}-${idx}`} r="2.2" fill={pulseColor} opacity="0.95">
                  <animateMotion
                    dur={`${1.5 + idx * 0.2}s`}
                    repeatCount="indefinite"
                    path={pathD}
                  />
                </circle>
              )}
            </g>
          )
        })}

        {/* Style-Aware Nodes + Hover-Connected Labels */}
        {nodes.map((n, idx) => {
          const r = g.size_metric === 'uniform' ? 7.5 : g.size_metric === 'pagerank' ? (n.hub ? 13 : 7.5) : n.r
          const color = resolveDomainHex(n.domain, isLight)
          const isHov = hoveredIdx === idx
          const isConn = hoveredIdx !== null && connectedSet.has(idx)
          const dimmed = hoveredIdx !== null && !isConn
          const showLabel =
            g.show_labels &&
            (g.label_mode === 'always' ||
              (g.label_mode === 'hubs_only' && (n.hub || isConn)) ||
              (g.label_mode === 'hover_connected' && isConn))

          return (
            <g
              key={n.id}
              opacity={dimmed ? 0.18 : 1}
              className="cursor-pointer"
              onMouseEnter={() => setHoveredIdx(idx)}
            >
              {isFlowchart ? (
                <>
                  <rect
                    x={n.x - 24}
                    y={n.y - 12}
                    width="48"
                    height="24"
                    rx="6"
                    fill="var(--card)"
                    stroke={isConn ? color : 'var(--border-strong)'}
                    strokeWidth={isHov ? '1.8' : '1.1'}
                  />
                  <rect x={n.x - 22} y={n.y - 9} width="3" height="18" rx="1.5" fill={color} />
                  <circle cx={n.x + 2} cy={n.y} r="3.4" fill={color} />
                </>
              ) : (
                <>
                  {!isObsidian && g.show_glow && (
                    <circle cx={n.x} cy={n.y} r={r * (isConn ? 2.5 : 2.0)} fill={color} opacity={isConn ? 0.26 : n.hub ? 0.16 : 0.1} />
                  )}
                  {isConn && (
                    <circle
                      cx={n.x}
                      cy={n.y}
                      r={r + 4.5}
                      fill="none"
                      stroke={color}
                      strokeWidth="1.2"
                      opacity="0.82"
                    />
                  )}
                  <circle
                    cx={n.x}
                    cy={n.y}
                    r={isHov ? r + 1.4 : r}
                    fill={isCircuit ? 'var(--card)' : color}
                    fillOpacity={isCircuit ? 1 : n.hub ? 0.92 : 0.82}
                    stroke={isCircuit ? color : isLight ? 'rgba(255,255,255,0.85)' : 'rgba(255,255,255,0.22)'}
                    strokeWidth={isCircuit ? '1.6' : '1.2'}
                  />
                  {isUniverse && n.hub && <circle cx={n.x} cy={n.y} r={r * 0.34} fill="#ffffff" opacity="0.92" />}
                  {isCircuit && <circle cx={n.x} cy={n.y} r={r * 0.42} fill={color} />}
                </>
              )}
              {showLabel && (
                <text
                  x={n.x}
                  y={n.y + (isFlowchart ? 22 : r + 13)}
                  textAnchor="middle"
                  fill="var(--fg)"
                  opacity="0.92"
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
  chatSlot: ComponentSlots['chat_page'],
  text: string,
  extraClass?: string,
): ReactNode {
  const style = chatSlot.user_bubble
  const chromeOverride = cn(
    resolveBorderClass(chatSlot.user_bubble_border),
    resolveBgClass(chatSlot.user_bubble_bg),
  )
  if (style === 'chatcn_message') {
    return (
      <ChatCnMessage
        role="user"
        authorLabel={chatSlot.show_user_label ? 'You' : undefined}
        timestamp={formatTurnTimestamp(new Date().toISOString(), chatSlot.timestamp_format)}
        className={cn(extraClass, chromeOverride)}
      >
        {text}
      </ChatCnMessage>
    )
  }
  if (style === 'easeui_bubble') {
    return (
      <EaseMessageBubble align="end" tone="neutral" className={cn(extraClass, chromeOverride)}>
        {text}
      </EaseMessageBubble>
    )
  }
  return (
    <div
      className={cn(
        extraClass,
        USER_BUBBLE_CLASS[style] || USER_BUBBLE_CLASS.soft_card,
        chromeOverride,
      )}
    >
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
  tweenly_notification_feed:
    'rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 shadow-lg',
  kryptonite_toast:
    'rounded-2xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 shadow-xl',
  rareui_toast:
    'rounded-xl border border-[var(--border)] bg-[var(--card)] px-3.5 py-2.5 shadow-lg',
  spectrum_toast_stack:
    'rounded-xl border border-[var(--border)] bg-[var(--card)] px-3.5 py-2.5 shadow-lg',
  shadcn_toast:
    'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] px-4 py-3 shadow-lg',
  beui_toast_stack:
    'rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3 shadow-lg',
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
        {toastStyle === 'tweenly_notification_feed' ? (
          <div className="w-full max-w-sm">
            <TweenlyNotificationFeedItem
              tone="success"
              category="Agent"
              title="Workspace build & tests passed"
              description="Tweenly stacked notification feed item with accent rail."
              timestamp="just now"
              onDismiss={() => onTestToast?.('Dismissed Tweenly feed item', 'info')}
              className={resolveComponentChrome(ui.components.chat_page, 'toast')}
            />
          </div>
        ) : toastStyle === 'kryptonite_toast' ? (
          <KryptoniteToast
            tone="success"
            title="Workspace verified cleanly"
            description="Kryptonite crystalline toast with top specular edge."
            actionLabel="Inspect"
            onAction={() => onTestToast?.('Kryptonite toast action', 'info')}
            onDismiss={() => onTestToast?.('Dismissed Kryptonite toast', 'info')}
            className={resolveComponentChrome(ui.components.chat_page, 'toast')}
          />
        ) : toastStyle === 'rareui_toast' ? (
          <RareUiToast
            tone="info"
            title="RareUI spring toast"
            description="Spring-entering toast card with left accent bar & dismiss."
            onDismiss={() => onTestToast?.('Dismissed RareUI toast', 'info')}
            className={resolveComponentChrome(ui.components.chat_page, 'toast')}
          />
        ) : toastStyle === 'spectrum_toast_stack' ? (
          <SpectrumToastStack
            toasts={[
              {
                id: 'sp-1',
                title: 'Workspace verified cleanly',
                description: 'All 243 tests and WebUI build passed.',
                kind: 'success',
              },
              {
                id: 'sp-2',
                title: 'Knowledge Graph synced',
                description: 'Hover stack to fan out layered cards.',
                kind: 'info',
              },
            ]}
            className={resolveComponentChrome(ui.components.chat_page, 'toast')}
          />
        ) : toastStyle === 'chatcn_agent_notification' ? (
          <ChatCnAgentNotification
            title="Self-improvement skill synced cleanly"
            description="Saved workspace build verification pattern to skills/"
            tone="success"
            agentName="Zenko"
            timestamp="now"
          />
        ) : toastStyle === 'shadcn_toast' ? (
          <div className="flex w-full max-w-[380px] items-start justify-between gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] p-3.5 text-[var(--fg)] shadow-lg">
            <div className="min-w-0 flex-1">
              <div className="text-[12.5px] font-semibold tracking-tight text-[var(--fg)]">
                Workspace saved
              </div>
              <div className="mt-0.5 text-[12px] text-[var(--muted)]">
                Updated theme tokens in ~/.zenko/config.toml cleanly.
              </div>
            </div>
            <span className="shrink-0 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg)]">
              Undo
            </span>
          </div>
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
  return (
    <div className="grid w-full max-w-[580px] grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-6">
      {ICON_GALLERY_SLOTS.map(({ slot, label }) => (
        <div
          key={`${ui.icons.pack}-${slot}`}
          className="group flex cursor-pointer flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/60 px-2 py-3.5 transition-all duration-150 hover:-translate-y-0.5 hover:border-[var(--accent)]/45 hover:bg-[var(--card)]"
        >
          <ZenkoIcon
            slot={slot}
            icons={ui.icons}
            size={Math.max(18, ui.icons.size_px + 2)}
            className="text-[var(--fg)] transition-colors group-hover:text-[var(--accent)]"
          />
          <span className="font-mono text-[10px] text-[var(--muted)]">{label}</span>
        </div>
      ))}
    </div>
  )
}

function StreamingPreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const style = ui.components.chat_page.streaming_style
  const triggerKey = `${style}-${replayTick}`
  const sample =
    '### Runtime Health\nDaemon is healthy at **28.4 MB VmRSS** with **SQLite WAL mode** and `zero warnings` across all crates.'
  const flatSample =
    'Runtime Health — Daemon is healthy at 28.4 MB VmRSS with SQLite WAL mode and zero warnings across all 8 native Rust crates.'

  const mdStream = usePlayOnceTokenStream(sample, triggerKey, 52)
  const plainStream = usePlayOnceTokenStream(flatSample, triggerKey, 50)
  const parsedSegments = splitIntoStreamingSegments(flatSample)

  return (
    <div className="w-full max-w-[580px] rounded-xl border border-[var(--border)]/60 bg-[var(--bg)]/70 p-5">
      {style === 'chatcn_streaming_text' ? (
        <ChatCnStreamingText streaming={mdStream.isStreaming}>
          <MarkdownProse text={mdStream.visibleText} markdownStyle={ui.components.chat_page.markdown_style} />
        </ChatCnStreamingText>
      ) : style === 'interior_stream' ? (
        <div key={triggerKey}>
          <InteriorStreamingText
            text={flatSample}
            tokensPerSecond={26}
            showSkip={false}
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
        <div key={triggerKey}>
          <RareStreamingResponse
            text={sample}
            status={mdStream.isStreaming ? 'streaming' : 'done'}
            ink="var(--accent)"
            actions={!mdStream.isStreaming}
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
  )
}

function LiveLoadingStagePreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as LoaderVariant
  const [hovered, setHovered] = useState(false)
  const triggerKey = `${chatSlot.loading_style}-${loaderVariant}-${replayTick}`
  const burst = usePlayOnceBurst(triggerKey, 3000)
  const active = burst.active || hovered
  const statusChrome = resolveComponentChrome(chatSlot, 'loading_status', {
    padIfStyled: 'px-3 py-1.5',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })
  const glyphChrome = resolveComponentChrome(chatSlot, 'loader_glyph', {
    padIfStyled: 'p-1',
    radiusClass: 'rounded-[var(--radius-sm)]',
  })

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      className="flex min-h-[96px] w-full max-w-[460px] flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/70 px-6 py-7 transition-colors hover:border-[var(--accent)]/40"
    >
      {active ? (
        <LoadingStatusBar
          loadingStyle={chatSlot.loading_style}
          loaderVariant={loaderVariant}
          label="Thinking & working..."
          elapsedLabel={`${burst.elapsedSeconds}s`}
          active={true}
          chromeClass={statusChrome}
          loaderChromeClass={glyphChrome}
        />
      ) : (
        <div
          className={cn(
            'inline-flex items-center gap-2 text-[12.5px] text-[var(--muted)]',
            statusChrome,
          )}
        >
          <Check size={14} className="text-[var(--accent)]" />
          <span>Ready — hover here or click Replay to preview</span>
        </div>
      )}
    </div>
  )
}

function LoaderGlyphStagePreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const loaderVariant = (chatSlot.loader_variant || 'dot-matrix') as LoaderVariant
  const [hovered, setHovered] = useState(false)
  const burst = usePlayOnceBurst(`${loaderVariant}-${replayTick}`, 3000)
  const active = burst.active || hovered
  const glyphChrome = resolveComponentChrome(chatSlot, 'loader_glyph', {
    padIfStyled: 'p-3.5',
    radiusClass: 'rounded-xl',
  })

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      className="flex min-h-[120px] w-full max-w-[420px] flex-col items-center justify-center gap-3 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/70 px-6 py-7 transition-colors hover:border-[var(--accent)]/40"
    >
      <div
        className={cn(
          'inline-flex items-center justify-center rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/75 p-3.5 text-[var(--accent)]',
          glyphChrome,
        )}
      >
        {active ? (
          <Loader variant={loaderVariant} size={24} label={loaderVariant} />
        ) : (
          <Check size={20} />
        )}
      </div>
      <span className="font-mono text-[11px] text-[var(--muted)]">
        {active ? `glyph: ${loaderVariant}` : `${loaderVariant} · hover or Replay to animate`}
      </span>
    </div>
  )
}

function LiveAgentActivityStagePreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const triggerKey = `${chatSlot.activity_style}-${replayTick}`
  const sim = usePlayOnceAgentRun(triggerKey)
  const toolChrome = resolveComponentChrome(chatSlot, 'tool_cards', {
    padIfStyled: 'p-2.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  return (
    <div className={cn('w-full max-w-[580px]', toolChrome)}>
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

function LiveThinkingStagePreview({ ui, replayTick = 0 }: { ui: UiCustomization; replayTick?: number }) {
  const chatSlot = ui.components.chat_page
  const triggerKey = `${chatSlot.thinking_style}-${replayTick}`
  const fullThought =
    'Inspecting SQLite WAL page cache and verifying mimalloc allocator footprint. Cross-checking all 8 workspace crates for zero unwrap calls before applying patch.'
  const stream = usePlayOnceTokenStream(fullThought, triggerKey, 48)
  const reasoningChrome = resolveComponentChrome(chatSlot, 'reasoning_blocks', {
    padIfStyled: 'p-3',
    radiusClass: 'rounded-[var(--radius)]',
  })

  return (
    <div className={cn('flex w-full max-w-[560px] flex-col gap-2.5', reasoningChrome)}>
      {!ui.widgets.show_thinking || chatSlot.thinking_style === 'hidden' ? (
        <div className="rounded-xl border border-dashed border-[var(--border)] px-4 py-6 text-center font-mono text-[11.5px] text-[var(--muted)]">
          Reasoning traces hidden in chat.
        </div>
      ) : chatSlot.thinking_style === 'aimran_stretchtext' ? (
        <div className="rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/70 p-4">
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
                'rounded-full border border-[var(--border)] bg-[var(--bg)] px-3 py-1 font-mono text-[11px]',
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
  const { ui, activeModel, activeMode, replayTick = 0 } = ctx
  const [hovered, setHovered] = useState(false)
  const anim = ui.components.composer.border_animation || 'border_beam_md'
  const burst = usePlayOnceBurst(`${anim}-${replayTick}`, 3200)
  const isWorking = burst.active || hovered

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      className="w-full max-w-[620px]"
    >
      <PromptComposer
        compactWrapper
        value={ctx.previewPrompt}
        onChange={ctx.setPreviewPrompt}
        onSend={() => {}}
        onStop={() => {}}
        isRunning={isWorking}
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
        composerStyle={{ ...ui.components.composer, animation_trigger: 'while_working' }}
        popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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
            popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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
        popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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
  const errChrome = resolveComponentChrome(ui.components.chat_page, 'error_state', {
    padIfStyled: 'p-2.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  return (
    <div className={cn('flex w-full max-w-[580px] flex-col gap-3', errChrome)}>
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
      <StoppedRunDisplay
        style={ui.components.chat_page.stopped_run_style}
        words={['Analyzing', 'workspace', 'crates', 'and', 'compiling', 'the', 'release...']}
        reason="Stopped by user"
        onContinue={() => {}}
        onDiscard={() => {}}
      />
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
  const chrome = resolveComponentChrome(ui.components.chat_page, 'file_tree', {
    padIfStyled: 'p-2.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  return (
    <div className={cn('flex w-full max-w-[580px] flex-col gap-2.5', chrome)}>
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
  const chrome = resolveComponentChrome(ui.components.chat_page, 'web_search', {
    padIfStyled: 'p-2.5',
    radiusClass: 'rounded-[var(--radius)]',
  })
  return (
    <div className={cn('flex w-full max-w-[580px] flex-col gap-2.5', chrome)}>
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

function GlobalHorizontalScrollbarPreviewBox({
  thumbWidthPx,
  chromeClass,
}: {
  thumbWidthPx: number
  chromeClass?: string
}) {
  const preRef = useRef<HTMLPreElement>(null)
  return (
    <div
      data-slot="global-h-scrollbar-preview"
      className={cn(
        'relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/75',
        chromeClass,
      )}
    >
      <div className="flex items-center justify-between border-b border-[var(--border)]/60 px-3 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
        <span>Bash · Horizontal Scrollbar Preview</span>
        <span style={{ color: 'var(--accent)' }}>{thumbWidthPx}px thumb</span>
      </div>
      <pre
        ref={preRef}
        className="scrollbar-hide m-0 overflow-x-auto px-3.5 py-2.5 pb-4 font-mono text-[11.5px] leading-relaxed whitespace-pre text-[var(--fg)]/88"
      >
        <code>
          {`uv venv --python 3.12 .venv-tts && source .venv-tts/bin/activate && python -c "from kokoro import KPipeline; p=KPipeline(lang_code='a'); print([seg for seg in p('Zenko compact horizontal scrollbar preview')])"`}
        </code>
      </pre>
      <CompactHorizontalScrollOverlay
        targetRef={preRef}
        maxThumbPx={thumbWidthPx}
        insetPx={10}
      />
    </div>
  )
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
  const [menuReplayTick, setMenuReplayTick] = useState(0)
  const paletteStyle = ui.surface.command_palette_style || 'default'
  const menuOpenAnim = resolveGlobalMenuOpenAnimation(ui.surface, ui.components.chat_page)
  const menuPreviewMotion = resolveMenuOpenMotion(menuOpenAnim, 'top', false)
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

      {showModals && (
        <div className="mx-auto flex w-full max-w-[380px] flex-col gap-2">
          <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
            <span>
              Global menu animation:{' '}
              <strong style={{ color: 'var(--accent)' }}>{menuOpenAnim}</strong>
            </span>
            <button
              type="button"
              onClick={() => setMenuReplayTick((n) => n + 1)}
              className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]"
            >
              Replay
            </button>
          </div>
          <motion.div
            key={`global-menu-preview-${menuOpenAnim}-${menuReplayTick}`}
            data-slot="global-menu-anim-preview"
            data-side="top"
            data-composer-menu-anim={menuOpenAnim}
            data-motion-driven="true"
            initial={menuPreviewMotion.initial}
            animate={menuPreviewMotion.animate}
            transition={menuPreviewMotion.transition}
            style={{ transformOrigin: resolveMenuTransformOrigin('top', 'start') }}
            className="rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-xl"
          >
            {[
              { label: 'Model Selector', hint: 'MiniMax-M3.1-Flash · OpenRouter · Local' },
              { label: 'Permission Mode', hint: 'Autonomous · Balanced · Strict · Plan' },
              { label: 'ZMode Profile', hint: 'Lite · Balanced · High · Ultra' },
            ].map((row, idx) => (
              <div
                key={row.label}
                className={cn(
                  'flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-[11.5px]',
                  idx === 0 ? 'bg-[var(--card)] text-[var(--fg)]' : 'text-[var(--fg)]/85',
                )}
              >
                <span className="font-medium">{row.label}</span>
                <span className="truncate font-mono text-[10px] text-[var(--muted)]">{row.hint}</span>
              </div>
            ))}
          </motion.div>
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
        (ui.surface.alert_style === 'kryptonite_alert' ? (
          <KryptoniteAlert
            tone="info"
            title="Kryptonite Alert"
            description="Crystalline rim-lit alert with specular top edge & soft radial glow."
            actionLabel="Verify"
            onAction={() => ctx.onTestToast?.('Kryptonite alert action', 'success')}
            onDismiss={() => ctx.onTestToast?.('Dismissed Kryptonite alert preview', 'info')}
            className={resolveComponentChrome(ui.components.chat_page, 'alert')}
          />
        ) : ui.surface.alert_style === 'knowns_alert' ? (
          <KnownsAlert
            variant="success"
            title="Knowns-UI Alert"
            description="Architectural left-accented alert inheriting your active 60/30/10 theme tokens."
            onDismiss={() => ctx.onTestToast?.('Dismissed Knowns-UI alert preview', 'info')}
            className={resolveComponentChrome(ui.components.chat_page, 'alert')}
          />
        ) : ui.surface.alert_style === 'chatcn_system_notice' ? (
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

function RestorePointsPreview({ ui }: { ui: UiCustomization }) {
  const [mode, setMode] = useState<RewindMode>('code_and_conversation')
  const [force, setForce] = useState(false)
  const [sel, setSel] = useState<string | null>('cp-1')
  const style = ui.components.chat_page.restore_points_style || 'uistacks_restore_points'
  const chrome = resolveComponentChrome(ui.components.chat_page, 'restore_points', {
    radiusClass: 'rounded-xl',
  })
  return (
    <div className={cn('w-full max-w-[520px] rounded-xl border border-[var(--border)] bg-[var(--surface)] p-4', chrome)}>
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
  const chatCnPreview = renderChatCnStudioPreview(previewKey, ctx)
  if (chatCnPreview !== null) return chatCnPreview
  const beuiFoundationPreview = renderBeuiFoundationPreview(previewKey, ctx.ui)
  if (beuiFoundationPreview !== null) return beuiFoundationPreview

  const { ui, activeModel, activeMode, toggleMode } = ctx
  const chatSlot = ui.components.chat_page
  const themeTransition = ui.motion.theme_transition || 'circle-blur'
  const tabsVariant = ui.surface.tabs_variant || 'pill'

  const MAP: Record<string, () => ReactNode> = {
    chat_style_presets: () => <ChatStylePresetPreview ctx={ctx} />,
    welcome_screen: () => <WelcomeScreenPreview ui={ui} />,
    mode_float_menu: () => <ModeFloatMenuPreview ui={ui} />,
    assistant_surface: () => <ChatStylePresetPreview ctx={ctx} />,
    knowledge_graph: () => <KnowledgeGraphPreview ui={ui} replayTick={ctx.replayTick} />,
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
          popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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
          composerStyle={ui.components.composer}
          popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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
      const spacingCls =
        chatSlot.turn_spacing === 'compact'
          ? 'gap-2.5'
          : chatSlot.turn_spacing === 'airy'
            ? 'gap-6'
            : 'gap-4'
      const proseCls =
        chatSlot.prose_density === 'compact'
          ? 'leading-snug text-[12.5px]'
          : chatSlot.prose_density === 'editorial'
            ? 'leading-loose text-[13.5px]'
            : 'leading-relaxed text-[13px]'
      const animKey = `${ui.layout.chat_layout}-${chatSlot.turn_spacing || 'balanced'}-${chatSlot.content_width}-${ctx.replayTick || 0}`
      return (
        <div
          key={animKey}
          data-chat-bg={chatSlot.background}
          className={cn(
            'zenko-chat-bg flex w-full max-w-[640px] flex-col rounded-xl border border-[var(--border)] bg-[var(--bg)] px-5 py-5 sm:px-12',
            spacingCls,
            ui.layout.chat_layout === 'terminal_stream' && 'font-mono',
          )}
        >
          {chatSlot.show_day_separators !== false && <DayDivider label="Today" />}
          <motion.div
            initial={{ opacity: 0, y: 7 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.24, ease: EASE_OUT }}
            className={cn('relative flex flex-col', isAiCol ? 'items-start' : 'items-end')}
          >
            <div className={cn('relative flex items-start gap-2.5 sm:block', isAiCol ? 'w-full' : 'justify-end')}>
              {renderUserBubblePreview(
                chatSlot,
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
          </motion.div>
          <motion.div
            initial={{ opacity: 0, y: 9 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.14, ease: EASE_OUT }}
            className="relative flex items-start gap-3 sm:block"
          >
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
                    {activeModel.split('/').pop() || 'live-model'}
                  </span>
                )}
                {ui.widgets.show_timestamps && (
                  <span className="text-[10.5px] text-[var(--muted)]">
                    {formatTurnTimestamp(new Date().toISOString(), chatSlot.timestamp_format)}
                  </span>
                )}
              </div>
              <p className={cn('text-[var(--fg)]/90', proseCls)}>
                All 101 Rust tests pass at 28.4 MB VmRSS. Zero warnings across all 8 workspace crates.
              </p>
              <div className="mt-2 font-mono text-[10px] text-[var(--muted)]/75">
                width: {chatSlot.content_width} · spacing: {chatSlot.turn_spacing || 'balanced'} · prose: {chatSlot.prose_density || 'comfortable'}
              </div>
            </div>
          </motion.div>
        </div>
      )
    },

    chat_scroller: () => {
      const scroller = chatSlot.scroller_style || 'beui_rail'
      const pillChrome = resolveComponentChrome(chatSlot, 'chat_scroller', {
        radiusClass: 'rounded-full',
      })
      return (
        <div className="relative flex w-full max-w-[580px] items-stretch gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)] p-4">
          <div className="flex min-w-0 flex-1 flex-col gap-2.5">
            <div className="flex items-center justify-between font-mono text-[10.5px] text-[var(--muted)]">
              <span>Chat Scroller Preview</span>
              <span style={{ color: 'var(--accent)' }}>{scroller}</span>
            </div>
            <CompactScrollArea
              autoHeight
              smooth={scroller === 'smooth'}
              className="rounded-lg border border-[var(--border)]/65 bg-[var(--surface)]/55"
              viewportClassName="max-h-36 p-3.5 text-[12px] leading-relaxed text-[var(--fg)]/85"
            >
              <p className="mb-2">Turn 1 — Inspect SQLite WAL memory cache and workspace schema.</p>
              <p className="mb-2 text-[var(--muted)]">Turn 2 — Verified 19 core unit tests and zero clippy warnings.</p>
              <p className="mb-2">Turn 3 — Applied modular chrome resolver across chat components.</p>
              <p className="text-[var(--muted)]">Turn 4 — Ready to ship with automatic follow-output scroll locking.</p>
            </CompactScrollArea>
            <div className="flex justify-center">
              <span
                className={cn(
                  'inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 font-mono text-[10.5px] text-[var(--fg)] shadow-sm',
                  pillChrome,
                )}
              >
                <ArrowDown size={11} style={{ color: 'var(--accent)' }} />
                Jump to latest
              </span>
            </div>
          </div>
          {scroller === 'beui_rail' && (
            <div className="flex flex-col items-center justify-center gap-1.5 pl-1">
              {[10, 16, 12, 22, 14].map((w, i) => (
                <span
                  key={i}
                  className="block h-[2.5px] rounded-full transition-colors"
                  style={{
                    width: `${w}px`,
                    backgroundColor: i === 3 ? 'var(--accent)' : 'var(--border-strong)',
                  }}
                />
              ))}
            </div>
          )}
        </div>
      )
    },

    user_bubble: () => {
      const showLabel = Boolean(chatSlot.show_user_label)
      const showTime = Boolean(ui.widgets.show_timestamps)
      return (
        <div className="flex w-full max-w-[540px] flex-col items-end gap-1.5 sm:pr-10">
          {(showLabel || showTime) && (
            <div className="mr-10 flex items-center gap-2 font-mono text-[10.5px] text-[var(--muted)] sm:mr-0">
              {showLabel && <span className="font-medium text-[var(--fg)]/80">You</span>}
              {showTime && (
                <span>{formatTurnTimestamp(new Date().toISOString(), chatSlot.timestamp_format)}</span>
              )}
            </div>
          )}
          <div className="relative flex items-start gap-2.5 sm:block">
            {renderUserBubblePreview(
              chatSlot,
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
      )
    },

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
              chatSlot,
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

    execution_chain: () => <ExecutionChainPreview ui={ui} replayTick={ctx.replayTick} />,

    loading_state: () => <LiveLoadingStagePreview ui={ui} replayTick={ctx.replayTick} />,
    loading_status: () => <LiveLoadingStagePreview ui={ui} replayTick={ctx.replayTick} />,
    loader_glyph: () => <LoaderGlyphStagePreview ui={ui} replayTick={ctx.replayTick} />,

    agent_activity: () => <LiveAgentActivityStagePreview ui={ui} replayTick={ctx.replayTick} />,

    thinking_trace: () => <LiveThinkingStagePreview ui={ui} replayTick={ctx.replayTick} />,

    streaming_response: () => <StreamingPreview ui={ui} replayTick={ctx.replayTick} />,

    message_actions: () => {
      const actionsChrome = resolveComponentChrome(chatSlot, 'message_actions', {
        padIfStyled: 'px-3 py-1.5',
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      return (
        <div className="flex w-full max-w-[600px] flex-col gap-2.5 rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/55 p-4">
          <p className="text-[13.5px] leading-relaxed text-[var(--fg)]/90">
            Daemon is healthy at 28.4 MB VmRSS with WAL mode enabled and zero active warnings.
          </p>
          {chatSlot.message_actions_style === 'beui_inline' ? (
            <div className={cn(actionsChrome)}>
              <StreamingResponse
                status="complete"
                copyText="Daemon is healthy at 28.4 MB VmRSS."
                onRetry={() => {}}
                sources={[]}
                announce={false}
              >
                {null}
              </StreamingResponse>
            </div>
          ) : (
            <AssistantMessageFooter
              style={chatSlot.message_actions_style}
              chromeClass={actionsChrome}
              text="Daemon is healthy at 28.4 MB VmRSS."
              citations={[]}
              onRegenerate={() => {}}
            />
          )}
        </div>
      )
    },

    citations: () => {
      const citationsStyle = chatSlot.citations_style || 'beui_citations'
      const citationsChrome = resolveComponentChrome(chatSlot, 'citations', {
        padIfStyled: 'p-2.5',
        radiusClass: 'rounded-[var(--radius)]',
      })
      return (
        <div className="flex w-full max-w-[580px] flex-col gap-3 rounded-xl border border-[var(--border)]/70 bg-[var(--bg)]/75 p-4">
          <p className="text-[13px] leading-relaxed text-[var(--fg)]/88">
            Grounded citations expand cleanly inline without crowding the response text.
          </p>
          {chatSlot.show_citations === false ? (
            <span className="font-mono text-[11px] text-[var(--muted)]">
              Source citations are hidden (toggle Show Source Citations below).
            </span>
          ) : (
            <CitationsDisplay
              citations={PREVIEW_CITATIONS}
              style={citationsStyle}
              chromeClass={citationsChrome}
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
      <div
        className={cn(
          'w-full max-w-[600px]',
          resolveComponentChrome(chatSlot, 'terminal_shell', {
            padIfStyled: 'p-2',
            radiusClass: 'rounded-[var(--radius)]',
          }),
        )}
      >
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
          <MarkdownCodeBlock className="language-bash" style="aimran_copy_cmd" chatSlot={chatSlot}>
            {'cargo test --workspace --offline'}
          </MarkdownCodeBlock>
        ) : (
          <MarkdownCodeBlock
            className="language-rust"
            style={chatSlot.code_block_style || 'aui_code_runner'}
            chatSlot={chatSlot}
          >
            {'pub fn resolve_auto_send_mode(bg_active: bool) -> SendMode {\n    if bg_active { SendMode::Steer } else { SendMode::Queue }\n}'}
          </MarkdownCodeBlock>
        )}
      </div>
    ),

    code_diffs: () => (
      <div
        className={cn(
          'w-full max-w-[600px]',
          resolveComponentChrome(chatSlot, 'code_diffs', {
            padIfStyled: 'p-2',
            radiusClass: 'rounded-[var(--radius)]',
          }),
        )}
      >
        <SmartToolElement
          tool={PREVIEW_DIFF_TOOL}
          toolCardStyle="aui_smart"
          diffStyle={chatSlot.diff_style}
        />
      </div>
    ),

    permission_approvals: () => (
      <div
        className={cn(
          'w-full max-w-[540px]',
          resolveComponentChrome(chatSlot, 'permission_approvals', {
            padIfStyled: 'p-2',
            radiusClass: 'rounded-[var(--radius)]',
          }),
        )}
      >
        <ApprovalElement
          approval={PREVIEW_APPROVAL}
          style={chatSlot.approval_style}
          onResolve={() => {}}
        />
      </div>
    ),

    skill_badges: () => {
      const badgeStyle = chatSlot.skill_badge_style || 'aui_memory_chips'
      const placement = chatSlot.skill_badge_placement || 'header_inline'
      const skillChrome = resolveComponentChrome(chatSlot, 'skill_badges', {
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      const skillOnlyBadges: ZenkoVaultBadge[] = [
        { id: 'p-skill-1', kind: 'skill', prefix: 'skill', label: 'rust-review', change: 'updated', actionLabel: 'patched' },
        { id: 'p-skill-2', kind: 'skill', prefix: 'skill', label: 'tdd-workflow', change: 'existing', actionLabel: 'loaded' },
      ]
      const skillChips = skillOnlyBadges.map((b) => ({
        id: b.id,
        text: `${b.prefix}: ${b.label}`,
        change: b.change,
      }))
      const shortModel = activeModel.includes('/') ? activeModel.split('/').pop() : activeModel || 'MiniMax-M3.1-Flash'
      const modelBadgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      return (
        <div className="flex w-full max-w-[580px] items-start gap-3 rounded-xl border border-[var(--border)]/70 bg-[var(--bg)] p-4">
          <AgentAvatar
            variant={ui.motion.orb_style === 'hidden' ? 'zenko_fox' : ui.motion.orb_style}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={28}
          />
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
                  kindFilter="skills"
                  style={badgeStyle}
                  chromeClass={skillChrome}
                  skills={['rust-review', 'tdd-workflow']}
                  chips={skillChips}
                  badges={skillOnlyBadges}
                />
              )}
            </div>
            {placement === 'below_header' && badgeStyle !== 'hidden' && (
              <SkillAndMemoryBadges
                kindFilter="skills"
                style={badgeStyle}
                chromeClass={skillChrome}
                skills={['rust-review', 'tdd-workflow']}
                chips={skillChips}
                badges={skillOnlyBadges}
              />
            )}
            <div className="flex flex-wrap items-center gap-2 text-[12px] text-[var(--muted)]">
              <span>Completed 6 steps</span>
              {placement === 'steps_row' && badgeStyle !== 'hidden' && (
                <SkillAndMemoryBadges
                  inline
                  kindFilter="skills"
                  style={badgeStyle}
                  chromeClass={skillChrome}
                  skills={['rust-review', 'tdd-workflow']}
                  chips={skillChips}
                  badges={skillOnlyBadges}
                />
              )}
            </div>
            {badgeStyle === 'hidden' && (
              <span className="mt-2 block font-mono text-[11px] text-[var(--muted)]">
                Skill badges hidden in chat.
              </span>
            )}
          </div>
        </div>
      )
    },

    memory_badges: () => {
      const badgeStyle =
        !chatSlot.memory_badge_style || chatSlot.memory_badge_style === 'inherit'
          ? chatSlot.skill_badge_style || 'aui_memory_chips'
          : chatSlot.memory_badge_style
      const placement =
        !chatSlot.memory_badge_placement || chatSlot.memory_badge_placement === 'inherit'
          ? chatSlot.skill_badge_placement || 'header_inline'
          : chatSlot.memory_badge_placement
      const memChrome = resolveComponentChrome(chatSlot, 'memory_badges', {
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      const previewBadges: ZenkoVaultBadge[] = [
        { id: 'p-mem', kind: 'memory', prefix: 'memory', label: 'MEMORY.md', change: 'added', actionLabel: 'saved' },
        { id: 'p-graph', kind: 'graph', prefix: 'graph', label: 'zenko-core', change: 'existing', actionLabel: 'read' },
        { id: 'p-wf', kind: 'workflow', prefix: 'wiki', label: 'architecture.md', change: 'updated', actionLabel: 'synced' },
      ]
      const previewChips = previewBadges.map((b) => ({
        id: b.id,
        text: b.change !== 'existing' && b.actionLabel ? `${b.prefix}: ${b.label} · ${b.actionLabel}` : `${b.prefix}: ${b.label}`,
        change: b.change,
      }))
      const shortModel = activeModel.includes('/') ? activeModel.split('/').pop() : activeModel || 'MiniMax-M3.1-Flash'
      const modelBadgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      return (
        <div className="flex w-full max-w-[580px] items-start gap-3 rounded-xl border border-[var(--border)]/70 bg-[var(--bg)] p-4">
          <AgentAvatar
            variant={ui.motion.orb_style === 'hidden' ? 'zenko_fox' : ui.motion.orb_style}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={28}
          />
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
                  kindFilter="memory"
                  style={badgeStyle}
                  chromeClass={memChrome}
                  skills={[]}
                  chips={previewChips}
                  badges={previewBadges}
                />
              )}
            </div>
            {placement === 'below_header' && badgeStyle !== 'hidden' && (
              <SkillAndMemoryBadges
                kindFilter="memory"
                style={badgeStyle}
                chromeClass={memChrome}
                skills={[]}
                chips={previewChips}
                badges={previewBadges}
              />
            )}
            <div className="flex flex-wrap items-center gap-2 text-[12px] text-[var(--muted)]">
              <span>Completed 6 steps</span>
              {placement === 'steps_row' && badgeStyle !== 'hidden' && (
                <SkillAndMemoryBadges
                  inline
                  kindFilter="memory"
                  style={badgeStyle}
                  chromeClass={memChrome}
                  skills={[]}
                  chips={previewChips}
                  badges={previewBadges}
                />
              )}
            </div>
            {badgeStyle === 'hidden' && (
              <span className="mt-2 block font-mono text-[11px] text-[var(--muted)]">
                Memory &amp; Vault badges hidden in chat.
              </span>
            )}
          </div>
        </div>
      )
    },

    data_tables: () => (
      <div
        className={cn(
          'w-full max-w-[620px]',
          resolveComponentChrome(chatSlot, 'data_tables', {
            padIfStyled: 'p-2',
            radiusClass: 'rounded-[var(--radius)]',
          }),
        )}
      >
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
          composerStyle={ui.components.composer}
          popoverStyle={ui.surface.popover_style === 'crisp' ? 'crisp' : 'gooey'}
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

    restore_points: () => <RestorePointsPreview ui={ui} />,

    cron_cards: () => (
      <div className={cn('w-full max-w-[620px]', resolveComponentChrome(chatSlot, 'cron_cards', { padIfStyled: 'p-2.5' }))}>
        <CronCardsPreview ui={ui} onToast={ctx.onTestToast} />
      </div>
    ),

    agent_roster: () => {
      const rosterStyle = ui.components.workspace_views?.agent_roster_style || 'uistacks_agent_roster'
      const rosterChrome = resolveComponentChrome(chatSlot, 'agent_roster', { padIfStyled: 'p-2.5' })
      return (
        <div className={cn('w-full max-w-[620px]', rosterChrome)}>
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

    model_fallback: () => (
      <div className={cn('w-full max-w-[620px]', resolveComponentChrome(chatSlot, 'model_fallback', { padIfStyled: 'p-2.5' }))}>
        <ModelFallbackPreview ui={ui} activeModel={activeModel} />
      </div>
    ),

    mcp_servers: () => (
      <div className={cn('w-full max-w-[620px]', resolveComponentChrome(chatSlot, 'mcp_servers', { padIfStyled: 'p-2.5' }))}>
        <McpServersPreview ui={ui} />
      </div>
    ),

    agent_builder: () => (
      <div className={cn('w-full max-w-[620px]', resolveComponentChrome(chatSlot, 'agent_builder', { padIfStyled: 'p-2.5' }))}>
        <AgentBuilderPreview ui={ui} onToast={ctx.onTestToast} />
      </div>
    ),

    concise_button: () => <ZModeButtonPreview ctx={ctx} />,

    composer_animation: () => <ComposerAnimationPreview ctx={ctx} />,

    input_cursor: () => <InputCursorPreview ui={ui} />,

    model_badge: () => {
      const badgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      const badgeChrome = resolveComponentChrome(chatSlot, 'model_badge', {
        padIfStyled: 'px-2 py-0.5',
        radiusClass: 'rounded-md',
      })
      const shortModel = activeModel.includes('/')
        ? activeModel.split('/').pop()
        : activeModel || 'MiniMax-M3.1-Flash'
      return (
        <div className="flex w-full max-w-[520px] flex-col items-center gap-3 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/75 px-6 py-7">
          <div className="flex flex-wrap items-center justify-center gap-2.5 text-[13px]">
            <AgentAvatar
              variant={ui.motion.orb_style === 'hidden' ? 'zenko_fox' : ui.motion.orb_style}
              frame={chatSlot.agent_avatar_frame || 'squircle'}
              icons={ui.icons}
              size={24}
            />
            <span className="font-semibold text-[var(--fg)]">Zenko</span>
            {badgeStyle !== 'hidden' ? (
              <span
                className={cn(
                  'cursor-default transition-transform duration-150 hover:-translate-y-px',
                  MODEL_BADGE_CLASS[badgeStyle] || MODEL_BADGE_CLASS.bordered_chip,
                  badgeChrome,
                )}
              >
                {shortModel}
              </span>
            ) : (
              <span className="font-mono text-[11px] text-[var(--muted)]">(model badge hidden)</span>
            )}
          </div>
        </div>
      )
    },

    timestamps: () => {
      const tsChrome = resolveComponentChrome(chatSlot, 'timestamps', {
        padIfStyled: 'px-2 py-0.5',
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      const sampleIso = new Date(Date.now() - 120_000).toISOString()
      const formatted = formatTurnTimestamp(sampleIso, chatSlot.timestamp_format || 'time_12h')
      return (
        <div className="flex w-full max-w-[520px] flex-col gap-3 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/75 p-5">
          <div className="flex items-center justify-between text-[12.5px]">
            <span className="font-medium text-[var(--fg)]">Zenko</span>
            {ui.widgets.show_timestamps ? (
              <span className={cn('font-mono text-[11px] tabular-nums text-[var(--muted)]', tsChrome)}>
                {formatted}
              </span>
            ) : (
              <span className="font-mono text-[11px] text-[var(--muted)]/60">
                Timestamps hidden (toggle below)
              </span>
            )}
          </div>
          <p className="text-[13px] text-[var(--fg)]/85">
            Workspace checks passed across all 8 crates cleanly.
          </p>
        </div>
      )
    },

    day_dividers: () => {
      const dividerStyle = chatSlot.divider_style || 'classic_line'
      const divChrome = resolveComponentChrome(chatSlot, 'day_dividers', {
        padIfStyled: 'px-3 py-1.5',
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      return (
        <div className="flex w-full max-w-[540px] flex-col gap-4 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/75 p-5">
          {chatSlot.show_day_separators === false ? (
            <span className="text-center font-mono text-[11.5px] text-[var(--muted)]">
              Day &amp; compaction dividers hidden.
            </span>
          ) : (
            <div className={cn('flex flex-col gap-4', divChrome)}>
              {dividerStyle === 'classic_line' ? (
                <DayDivider label="Today" />
              ) : (
                <ChatCnConversationDivider label="Today" meta="4 turns" styleVariant={dividerStyle} />
              )}
              {dividerStyle === 'classic_line' ? (
                <DayDivider label="Context compacted · 14 messages" />
              ) : (
                <ChatCnConversationDivider
                  label="Context compacted"
                  meta="14 messages · 62% saved"
                  styleVariant={dividerStyle}
                />
              )}
            </div>
          )}
        </div>
      )
    },

    token_cost: () => {
      const tokenChrome = resolveComponentChrome(chatSlot, 'token_cost', {
        padIfStyled: 'px-2.5 py-1',
        radiusClass: 'rounded-[var(--radius-sm)]',
      })
      const fmt = chatSlot.token_format || 'compact_whole'
      return (
        <div className="flex w-full max-w-[520px] flex-col items-center gap-3 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/75 px-6 py-7">
          {ui.widgets.show_cost_badges === false ? (
            <span className="font-mono text-[11.5px] text-[var(--muted)]">
              Token &amp; cost badges hidden in message footers.
            </span>
          ) : (
            <span
              className={cn(
                'inline-flex items-center font-mono text-[11.5px] tabular-nums text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
                tokenChrome,
              )}
            >
              {formatTokenCount(417340, fmt)} tok · {formatTokenCount(363520, fmt)} cached · $0.0192
            </span>
          )}
        </div>
      )
    },

    chat_metadata: () => {
      const badgeStyle = chatSlot.model_badge_style || 'bordered_chip'
      return (
        <div className="flex w-full max-w-[560px] flex-col gap-3 rounded-xl border border-[var(--border)]/65 bg-[var(--bg)]/70 p-5">
          {chatSlot.show_day_separators !== false && <DayDivider label="Today" />}
          <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
            <span className="font-semibold text-[var(--fg)]">Zenko</span>
            {badgeStyle !== 'hidden' && (
              <span
                className={cn(
                  'cursor-default rounded-md px-1.5 py-0.5 font-mono text-[10.5px] transition-all duration-150 hover:-translate-y-px hover:border-[var(--accent)]/60 hover:text-[var(--fg)]',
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
              className="w-fit cursor-default font-mono text-[11px] tabular-nums text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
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

    left_menubar_collapsed: () => (
      <div className="flex min-h-[360px] items-center justify-center gap-6">
        <Sidebar
          inlinePreview
          open={false}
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
        <div className="flex max-w-[240px] flex-col gap-1.5 text-left">
          <span className="text-[12.5px] font-semibold text-[var(--fg)]">
            Collapsed Left Rail
          </span>
          <span className="text-[11.5px] leading-relaxed text-[var(--muted)]">
            Shown whenever the left sidebar is collapsed. Customize rail layout, border, corners, and background independently.
          </span>
        </div>
      </div>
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

    preview_sidebar: () => (
      <div className="flex w-full flex-col items-center gap-3">
        <GlobalPreviewSidebar inlinePreview uiOverride={ui} />
        <span className="text-center text-[11px] text-[var(--muted)]">
          Switch between 3D Preview, Web, Markdown, Slides, and Spreadsheets via the Preview Side Menu Bar or tabs above — every shell, tab, badge, and link option updates live.
        </span>
      </div>
    ),

    desktop_titlebar: () => {
      const cfg = resolveDesktopTitlebarConfig(ui.components?.desktop_titlebar)
      const isSidebarMode = cfg.layoutMode === 'sidebar_integrated'
      const isAutoHideMode = cfg.layoutMode === 'auto_hide'
      return (
        <div className="flex w-full max-w-[660px] flex-col gap-3">
          <div className="group/tb-preview relative overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg)] shadow-lg">
            {isAutoHideMode ? (
              <div className="pointer-events-auto absolute inset-x-0 top-0 z-20 -translate-y-full opacity-0 transition-[transform,opacity] duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] group-hover/tb-preview:translate-y-0 group-hover/tb-preview:opacity-100">
                <DesktopTitlebar
                  inlinePreview
                  ui={ui}
                  contextLabel="Zenko Desktop · Active Session"
                  onChangeAppZoom={(nextPct) =>
                    ctx.onPatchUi?.((d) => {
                      d.layout.app_zoom_percent = nextPct
                    })
                  }
                />
              </div>
            ) : !isSidebarMode ? (
              <DesktopTitlebar
                inlinePreview
                ui={ui}
                contextLabel="Zenko Desktop · Active Session"
                onChangeAppZoom={(nextPct) =>
                  ctx.onPatchUi?.((d) => {
                    d.layout.app_zoom_percent = nextPct
                  })
                }
              />
            ) : null}
            <div className="flex h-[154px] items-stretch justify-between gap-4 bg-[var(--bg)] p-3">
              <div className="flex h-full w-40 shrink-0 flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)]/75 bg-[var(--surface)] pb-2.5 pt-1.5">
                {isSidebarMode ? (
                  <DesktopSidebarControlsBar inlinePreview ui={ui} className="px-2.5 pb-1 pt-0.5" />
                ) : null}
                <div className="flex flex-col gap-2 px-2.5 pt-0.5">
                  <div className="flex items-center gap-1.5">
                    <ZenkoFoxLogo size={14} />
                    <span className="font-mono text-[11px] font-semibold text-[var(--fg)]">
                      Zenko
                    </span>
                  </div>
                  <div className="h-2 w-20 rounded-full bg-[var(--accent)]/45" />
                  <div className="h-2 w-24 rounded-full bg-[var(--fg)]/18" />
                  <div className="h-2 w-16 rounded-full bg-[var(--fg)]/12" />
                </div>
              </div>
              <div className="flex flex-1 flex-col justify-center gap-1.5 px-1">
                <div className="text-[12.5px] font-medium text-[var(--fg)]">
                  {isSidebarMode
                    ? 'Full Top Bar Hidden · Controls in Left Menubar'
                    : isAutoHideMode
                      ? 'Auto-Hide Top Bar (Hover Preview to Reveal)'
                      : 'Pinned Themed Desktop Top Bar'}
                </div>
                <div className="text-[11px] leading-relaxed text-[var(--muted)]">
                  {isSidebarMode
                    ? 'Maximum vertical space — minimal Close, Minimize & Restore controls + drag grip sit cleanly at the top of the Left Sidebar.'
                    : isAutoHideMode
                      ? 'Zero top offset while working — glide your cursor to the top edge of the window to slide the bar smoothly down.'
                      : 'Window controls, drag strip, and zoom pill inherit your active 60/30/10 theme while keeping the Right Dock cleanly below.'}
                </div>
              </div>
              <div className="flex flex-col items-center gap-1.5 self-start rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1.5">
                <span className="size-3 rounded bg-[var(--fg)]/20" />
                <span className="size-3 rounded bg-[var(--accent)]/60" />
                <span className="size-3 rounded bg-[var(--fg)]/15" />
                <span className="size-3 rounded bg-[var(--fg)]/15" />
              </div>
            </div>
          </div>
          <span className="text-center text-[11px] text-[var(--muted)]">
            {isAutoHideMode
              ? 'Hover over the preview window above to test the smooth auto-hide top bar reveal.'
              : 'Changes apply live to Zenko Desktop — switch Top Bar Mode above to compare Pinned, Auto-Hide, and Left Sidebar Controls.'}
          </span>
        </div>
      )
    },

    display_zoom: () => {
      const appZoom = clampAppZoom(ui.layout?.app_zoom_percent)
      const chatZoom = clampChatZoom(ui.layout?.chat_zoom_percent)
      return (
        <div className="flex w-full max-w-[620px] flex-col gap-4">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium text-[var(--fg)]">Total App Zoom</span>
                <span className="font-mono text-[11.5px] font-semibold text-[var(--accent)]">
                  {appZoom}%
                </span>
              </div>
              <div className="flex gap-1">
                {DESKTOP_ZOOM_PRESETS.map((pct) => (
                  <button
                    key={pct}
                    type="button"
                    onClick={() =>
                      ctx.onPatchUi?.((d) => {
                        d.layout.app_zoom_percent = pct
                      })
                    }
                    className={cn(
                      'flex-1 cursor-pointer rounded-[var(--radius-sm)] border py-1 font-mono text-[10.5px] transition-colors',
                      appZoom === pct
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-semibold text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {pct}%
                  </button>
                ))}
              </div>
            </div>

            <div className="flex flex-col gap-2 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium text-[var(--fg)]">Chat Page Zoom</span>
                <span className="font-mono text-[11.5px] font-semibold text-[var(--accent)]">
                  {chatZoom}%
                </span>
              </div>
              <div className="flex gap-1">
                {DESKTOP_ZOOM_PRESETS.map((pct) => (
                  <button
                    key={pct}
                    type="button"
                    onClick={() =>
                      ctx.onPatchUi?.((d) => {
                        d.layout.chat_zoom_percent = pct
                      })
                    }
                    className={cn(
                      'flex-1 cursor-pointer rounded-[var(--radius-sm)] border py-1 font-mono text-[10.5px] transition-colors',
                      chatZoom === pct
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-semibold text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {pct}%
                  </button>
                ))}
              </div>
            </div>
          </div>

          <div className="overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--bg)] p-4">
            <div
              className="flex flex-col gap-1.5"
              style={chatZoom !== 100 ? { zoom: `${chatZoom}%` } : undefined}
            >
              <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--accent)]">
                Chat Scale Preview ({chatZoom}%)
              </span>
              <p className="text-[13px] leading-relaxed text-[var(--fg)]">
                Zenko scales the full desktop viewport natively via WebView zoom and lets you tune Chat reading scale independently.
              </p>
            </div>
          </div>
        </div>
      )
    },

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

    scrollbars_progress: () => {
      const ind = ui.surface.scroll_indicator || 'none'
      const sb = resolveGlobalScrollbarTokens(ui.surface)
      if (ind === 'beui_smooth_scroll' || ind === 'beui_scroll_reveal') {
        return <BeuiScrollEffectPreview ui={ui} kind={ind} />
      }
      const scrollChrome = cn(
        resolveComponentChrome(chatSlot, 'scrollbars'),
        resolveComponentChrome(chatSlot, 'scroll_container'),
      )
      return (
        <div
          data-slot="global-scrollbar-preview"
          data-scrollbar-width={sb.widthPx}
          data-scrollbar-thumb-height={sb.thumbHeightPx}
          data-scrollbar-h-thumb-width={sb.horizontalThumbWidthPx}
          data-scrollbar-color={sb.colorKey}
          className="flex w-full max-w-[580px] flex-col gap-2.5"
          style={{
            ['--scrollbar-size' as string]: `${sb.widthPx}px`,
            ['--scrollbar-thumb-height' as string]: `${sb.thumbHeightPx}px`,
            ['--scrollbar-h-thumb-width' as string]: `${sb.horizontalThumbWidthPx}px`,
            ['--scrollbar-thumb' as string]: sb.thumb,
            ['--scrollbar-thumb-hover' as string]: sb.thumbHover,
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--muted)]">
            <span>
              {sb.styleKey} · {sb.widthPx}px · V:{sb.thumbHeightPx}px · H:{sb.horizontalThumbWidthPx}px · {sb.colorKey}
            </span>
            <span>
              indicator: {ind} · smooth: {ui.motion.smooth_scroll !== false ? 'on' : 'off'}
            </span>
          </div>
          {ind === 'heroui_scroll_shadow' ? (
            <HeroScrollShadow
              size={40}
              className={cn(
                'max-h-36 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-4 pr-5 text-[12.5px] leading-relaxed text-[var(--fg)]/88',
                scrollChrome,
              )}
            >
              <p className="mb-2.5">
                <strong>HeroUI v3 ScrollShadow</strong> — smooth top &amp; bottom CSS linear-gradient masks track scroll boundaries automatically.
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
            </HeroScrollShadow>
          ) : (
            <CompactScrollArea
              autoHeight
              smooth={ui.motion.smooth_scroll !== false}
              minThumbPx={Math.max(8, Math.round(sb.thumbHeightPx * 0.65))}
              maxThumbPx={sb.thumbHeightPx}
              className={cn(
                'rounded-xl border border-[var(--border)] bg-[var(--surface)]/75',
                scrollChrome,
              )}
              viewportClassName="max-h-32 p-3.5 pr-5 text-[12.5px] leading-relaxed text-[var(--fg)]/88"
            >
              <p className="mb-2">
                Scroll vertically here to preview your <strong>Global Vertical Scrollbar</strong>{' '}
                (applied across the whole website except Right Dock).
              </p>
              <p className="mb-2 text-[var(--muted)]">
                Native Rust 24/7 daemon with SQLite WAL storage, mimalloc, rustls, and bounded Tokio workers.
              </p>
              <p className="mb-2 text-[var(--muted)]">
                Zero Node.js at runtime — the entire React + Tailwind WebUI is compiled and embedded directly via rust-embed.
              </p>
              <p className="font-mono text-[11.5px]" style={{ color: 'var(--accent)' }}>
                --&gt; AGENT ok 1.1s · 28.4 MB VmRSS
              </p>
            </CompactScrollArea>
          )}
          <GlobalHorizontalScrollbarPreviewBox
            thumbWidthPx={sb.horizontalThumbWidthPx}
            chromeClass={scrollChrome}
          />
        </div>
      )
    },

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
      <div
        className={cn(
          'flex w-full max-w-[540px] flex-col items-center gap-3.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5 text-center',
          resolveComponentChrome(chatSlot, 'motion_speed'),
        )}
      >
        <div className="font-mono text-[11px] text-[var(--muted)]">
          Theme transition: <span style={{ color: 'var(--accent)' }}>{themeTransition}</span>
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

    buttons: () => {
      const btnChrome = resolveComponentChrome(chatSlot, 'buttons')
      return (
      <div className="flex flex-wrap items-center justify-center gap-3 py-2">
        {ui.buttons.style === 'libraries_metal_fx' ? (
          <LibrariesMetalFx preset="chromatic" variant="button" strength={0.95}>
            <button
              type="button"
              className={cn(
                'inline-flex cursor-pointer items-center gap-1.5 px-4 py-2 text-[13px] font-medium text-[var(--fg)]',
                btnChrome,
              )}
            >
              <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary MetalFx
            </button>
          </LibrariesMetalFx>
        ) : ui.buttons.style === 'vengeance_liquid' ? (
          <LiquidButton className={btnChrome}>
            <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary Liquid
          </LiquidButton>
        ) : ui.buttons.style === 'vengeance_animated' ? (
          <AnimatedButton className={btnChrome}>
            <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary Animated
          </AnimatedButton>
        ) : (
          <button
            type="button"
            className={cn(
              'z-btn z-btn-primary transition-transform duration-150 hover:-translate-y-0.5 active:scale-95',
              btnChrome,
            )}
          >
            <ZenkoIcon slot="sparkle" icons={ui.icons} size={14} /> Primary
          </button>
        )}
        <button
          type="button"
          className={cn(
            'z-btn z-btn-vermilion-soft transition-transform duration-150 hover:-translate-y-0.5 active:scale-95',
            btnChrome,
          )}
        >
          <ZenkoIcon slot="plus" icons={ui.icons} size={14} /> Accent Soft
        </button>
        <button
          type="button"
          className={cn(
            'z-btn z-btn-secondary transition-transform duration-150 hover:-translate-y-0.5 active:scale-95',
            btnChrome,
          )}
        >
          <ZenkoIcon slot="terminal" icons={ui.icons} size={14} /> Secondary
        </button>
        <button
          type="button"
          className={cn(
            'z-btn z-btn-ghost transition-transform duration-150 hover:-translate-y-0.5 active:scale-95',
            btnChrome,
          )}
        >
          Ghost
        </button>
        <button
          type="button"
          className={cn(
            'z-btn z-btn-danger transition-transform duration-150 hover:-translate-y-0.5 active:scale-95',
            btnChrome,
          )}
        >
          Danger
        </button>
      </div>
      )
    },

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
        <div
          className={cn(
            'flex w-full max-w-[560px] flex-col gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-5',
            resolveComponentChrome(chatSlot, 'link_hover'),
          )}
        >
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

    hover_hints: () => {
      const hintChrome = resolveComponentChrome(chatSlot, 'hover_hints')
      return (
      <div className="flex w-full max-w-[580px] flex-col items-center gap-5">
        {ui.surface.show_hover_hints === false ? (
          <div className="rounded-xl border border-dashed border-[var(--border)] px-5 py-4 font-mono text-[11.5px] text-[var(--muted)]">
            Hover hints are currently disabled across the WebUI.
          </div>
        ) : (
          <div className="flex flex-wrap items-center justify-center gap-3">
            <ZenkoTooltipBadge label="Dashboard" className={hintChrome} />
            <ZenkoTooltipBadge label="Chat Workbench" className={hintChrome} />
            <ZenkoTooltipBadge label="Customization" shortcut="⌘." className={hintChrome} />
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
      )
    },

    dashboard_preview: () => <DashboardMiniPreview ui={ui} section="all" />,
    dashboard_layout: () => (
      <div className={cn('w-full', resolveComponentChrome(chatSlot, 'dashboard_layout', { padIfStyled: 'p-2.5' }))}>
        <DashboardMiniPreview ui={ui} section="layout" />
      </div>
    ),
    dashboard_charts: () => (
      <div className={cn('w-full', resolveComponentChrome(chatSlot, 'dashboard_charts', { padIfStyled: 'p-2.5' }))}>
        <DashboardMiniPreview ui={ui} section="charts" />
      </div>
    ),
    dashboard_heatmap: () => (
      <div className={cn('w-full', resolveComponentChrome(chatSlot, 'dashboard_heatmap', { padIfStyled: 'p-2.5' }))}>
        <DashboardMiniPreview ui={ui} section="heatmap" />
      </div>
    ),
    dashboard_modules: () => (
      <div className={cn('w-full', resolveComponentChrome(chatSlot, 'dashboard_modules', { padIfStyled: 'p-2.5' }))}>
        <DashboardMiniPreview ui={ui} section="modules" />
      </div>
    ),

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
      const taskChrome = resolveComponentChrome(chatSlot, 'tasks_plans', {
        padIfStyled: 'p-2.5',
        radiusClass: 'rounded-[var(--radius)]',
      })
      return (
        <div className={cn('w-full max-w-[560px]', taskChrome)}>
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
      const qChrome = resolveComponentChrome(chatSlot, 'questionnaires', {
        padIfStyled: 'p-2.5',
        radiusClass: 'rounded-[var(--radius)]',
      })
      return (
        <div className={cn('w-full max-w-[560px]', qChrome)}>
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
          <Tabs
            value={ctx.previewTab}
            onValueChange={ctx.setPreviewTab}
            variant={
              tabsVariant === 'segment' || tabsVariant === 'underline' ? tabsVariant : 'pill'
            }
          >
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

    tabs_only: () => {
      const tabsChrome = resolveComponentChrome(chatSlot, 'tabs')
      return (
        <div className="flex w-full max-w-[540px] flex-col items-center gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/70 p-5">
          <div className="font-mono text-[11px] text-[var(--muted)]">
            Tabs style: <span style={{ color: 'var(--accent)' }}>{tabsVariant}</span>
          </div>
          {tabsVariant === 'beui_tabs' || tabsVariant === 'beui_expandable_tabs' ? (
            <BeuiTabsPreview
              ui={ui}
              variant={tabsVariant}
              value={ctx.previewTab}
              onValueChange={ctx.setPreviewTab}
            />
          ) : tabsVariant === 'skiper96' ? (
            <div className={tabsChrome}>
              <ExpandableTabs
                value={ctx.previewTab}
                onValueChange={ctx.setPreviewTab}
                items={[
                  { id: 'overview', label: 'Overview', icon: <Layers size={14} /> },
                  { id: 'activity', label: 'Activity', icon: <Activity size={14} /> },
                  { id: 'settings', label: 'Settings', icon: <Settings size={14} /> },
                ]}
              />
            </div>
          ) : (
            <Tabs
              value={ctx.previewTab}
              onValueChange={ctx.setPreviewTab}
              variant={tabsVariant as 'pill' | 'segment' | 'underline'}
              className={tabsChrome}
            >
              <TabsList>
                <TabsTrigger value="overview">Overview</TabsTrigger>
                <TabsTrigger value="activity">Activity</TabsTrigger>
                <TabsTrigger value="settings">Settings</TabsTrigger>
              </TabsList>
            </Tabs>
          )}
        </div>
      )
    },

    accordion_only: () => {
      const accChrome = resolveComponentChrome(chatSlot, 'accordion_style', { padIfStyled: 'p-2.5' })
      return (
      <div className={cn('w-full max-w-[560px]', accChrome)}>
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
      )
    },

    alerts_only: () => {
      if ((ui.surface.alert_style || 'beui_alert') === 'beui_alert') {
        return <BeuiAlertPreview ui={ui} />
      }
      if (ui.surface.alert_style === 'kryptonite_alert') {
        return (
          <div className="flex w-full max-w-[540px] flex-col gap-2.5">
            <KryptoniteAlert
              tone="info"
              title="Workspace synchronized"
              description="Kryptonite crystalline alerts feature a specular top beam and soft radial corner aura."
              className={resolveComponentChrome(chatSlot, 'alert')}
            />
            <KryptoniteAlert
              tone="success"
              title="Build verified"
              description="All Rust crates and React components built cleanly."
              className={resolveComponentChrome(chatSlot, 'alert')}
            />
          </div>
        )
      }
      if (ui.surface.alert_style === 'knowns_alert') {
        return (
          <div className="flex w-full max-w-[540px] flex-col gap-2.5">
            <KnownsAlert
              variant="info"
              title="Workspace synchronized"
              description="Knowns-UI alert cards inherit your global theme colors and custom per-component chrome."
              className={resolveComponentChrome(chatSlot, 'alert')}
            />
            <KnownsAlert
              variant="success"
              title="Build verified"
              description="All Rust crates and React components built cleanly."
              className={resolveComponentChrome(chatSlot, 'alert')}
            />
          </div>
        )
      }
      const alertChrome = resolveComponentChrome(chatSlot, 'alert')
      return (
        <div className={cn('w-full max-w-[540px]', alertChrome)}>
          <OverlaysPreview ctx={ctx} section="alerts" />
        </div>
      )
    },
    command_palette_only: () => (
      <div className={cn('w-full max-w-[560px]', resolveComponentChrome(chatSlot, 'command_palette', { padIfStyled: 'p-2' }))}>
        <OverlaysPreview ctx={ctx} section="palette" />
      </div>
    ),
    modals_popovers_only: () => {
      const pop = ui.surface.popover_style || 'gooey'
      if (pop === 'beui_popover' || pop === 'beui_popover_morph') {
        return <BeuiPopoverPreview ui={ui} mode={pop} />
      }
      const popChrome = cn(
        resolveComponentChrome(chatSlot, 'popover'),
        resolveComponentChrome(chatSlot, 'modal'),
        resolveComponentChrome(chatSlot, 'command_palette'),
      )
      return (
        <div className={popChrome}>
          <OverlaysPreview ctx={ctx} section="modals" />
        </div>
      )
    },

    overlays: () => <OverlaysPreview ctx={ctx} />,

    toasts: () => {
      if (ui.surface.toast_style === 'beui_toast_stack') {
        return <BeuiToastStackPreview ui={ui} />
      }
      return <ToastPreview ctx={ctx} />
    },

    notices_banners: () => {
      const noticeStyle = chatSlot.notice_banner_style || 'chatcn_banners'
      const noticeChrome = resolveComponentChrome(chatSlot, 'notices_banners', {
        padIfStyled: 'p-2.5',
        radiusClass: 'rounded-[var(--radius)]',
      })
      return (
        <div className={cn('flex w-full max-w-[620px] flex-col gap-3', noticeChrome)}>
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
            title="Notice Banner"
            message="Inline status notices strictly inherit your global 60/30/10 theme palette."
            tone="accent"
          />
        </div>
      )
    },

    artifact_math: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="math"
        rawFallback={'$$ E[T] = \\frac{\\sum_{i=1}^{n} t_i}{n} \\pm \\sigma $$'}
      >
        <ChatCnMath expression="E[T] = \frac{\sum_{i=1}^{n} t_i}{n} \pm \sigma" />
      </ArtifactPreviewStage>
    ),

    artifact_mermaid: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="mermaid"
        rawFallback={'flowchart LR\n  User[Prompt] --> Plan[Reasoning]\n  Plan --> Tools[Tool Batch]\n  Tools --> Out[Response]'}
      >
        <ChatCnMermaid
          code={'flowchart LR\n  User[Prompt] --> Plan[Reasoning]\n  Plan --> Tools[Tool Batch]\n  Tools --> Out[Response]'}
        />
      </ArtifactPreviewStage>
    ),

    artifact_json: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="json"
        rawFallback={'{\n  "rss_mb": 28.4,\n  "wal_mode": true,\n  "crates": 8,\n  "streaming": "sse"\n}'}
      >
        <ChatCnJsonViewer
          title="Runtime Snapshot"
          data={{ rss_mb: 28.4, wal_mode: true, crates: 8, streaming: 'sse' }}
        />
      </ArtifactPreviewStage>
    ),

    artifact_ansi: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="ansi"
        rawFallback={'✓ Finished release profile in 4.8s · 0 warnings'}
      >
        <div className="rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="mb-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
            ANSI Terminal Output
          </div>
          <ChatCnAnsiOutput text={'\x1b[1;32m✓ Finished\x1b[0m release profile in \x1b[33m4.8s\x1b[0m · 0 warnings'} />
        </div>
      </ArtifactPreviewStage>
    ),

    artifact_commit: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="commit"
        rawFallback={'{"sha":"4c99bce8a1","branch":"main","filesChanged":14,"additions":642,"deletions":88}'}
      >
        <ChatCnCommitCard
          commit={{
            sha: '4c99bce8a1',
            message: 'feat(webui): pillar-aware customization studio & floating mode menu',
            author: 'zenko-bot',
            branch: 'main',
            timestamp: 'just now',
            filesChanged: 14,
            additions: 642,
            deletions: 88,
          }}
        />
      </ArtifactPreviewStage>
    ),

    artifact_tests: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="tests"
        rawFallback={'running 184 tests\ntest result: ok. 184 passed; 0 failed; finished in 2.1s'}
      >
        <ChatCnTestResults
          report={{
            suite: 'cargo test --workspace',
            passed: 184,
            failed: 0,
            durationLabel: '2.1s',
            cases: [
              { name: 'ui::legacy_ui_customization_deserializes_with_beui_defaults', status: 'passed', durationMs: 4 },
              { name: 'studio_schema::enforces_global_theme_colors_and_fonts_only', status: 'passed', durationMs: 2 },
            ],
          }}
        />
      </ArtifactPreviewStage>
    ),

    artifact_package: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="package"
        rawFallback={'{"name":"zenko-core","version":"0.1.138","registry":"cargo","license":"MIT"}'}
      >
        <ChatCnPackageInfo
          pkg={{
            name: 'zenko-core',
            previousVersion: '0.1.137',
            version: '0.1.138',
            registry: 'cargo',
            license: 'MIT',
            description: 'Declarative Studio schema & zero-hardcoding runtime core.',
          }}
        />
      </ArtifactPreviewStage>
    ),

    artifact_schema: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="schema"
        rawFallback={'PATCH /api/sessions/{id}\n{ title?: string, pinned?: boolean, project_id?: string | null }'}
      >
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
      </ArtifactPreviewStage>
    ),

    artifact_deploy: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="deploy"
        rawFallback={'{"target":"zenko-webui (embedded)","status":"ready","branch":"main","duration":"3.2s"}'}
      >
        <ChatCnDeployStatus
          deploy={{
            target: 'zenko-webui (embedded)',
            status: 'ready',
            branch: 'main',
            durationLabel: '3.2s',
            url: 'http://127.0.0.1:4190',
          }}
        />
      </ArtifactPreviewStage>
    ),

    artifact_genui: () => (
      <ArtifactPreviewStage
        chatSlot={chatSlot}
        artifactKey="genui"
        rawFallback={'{"type":"metrics","title":"Zenko Performance Summary","metrics":[{"label":"Idle RAM","value":"28 MB"}]}'}
      >
        <div className="flex flex-col gap-3">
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
      </ArtifactPreviewStage>
    ),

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
        <div className={cn('w-full max-w-[660px]', resolveComponentChrome(chatSlot, 'browser_chrome', { padIfStyled: 'p-2' }))}>
          <ZenkoBrowserLivePreview
            overlay={b}
            themeMode={activeMode}
            replayTick={ctx.replayTick}
            tall
          />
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
        <div className={cn('w-full max-w-[660px]', resolveComponentChrome(chatSlot, 'browser_beam', { padIfStyled: 'p-2' }))}>
          <ZenkoBrowserLivePreview
            overlay={b}
            themeMode={activeMode}
            replayTick={ctx.replayTick}
            tall
          />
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
        <div className={cn('w-full max-w-[660px]', resolveComponentChrome(chatSlot, 'browser_cursor', { padIfStyled: 'p-2' }))}>
          <ZenkoBrowserLivePreview
            overlay={b}
            themeMode={activeMode}
            replayTick={ctx.replayTick}
            tall
          />
        </div>
      )
    },
  }

  return (MAP[previewKey] || MAP.surfaces)()
}
