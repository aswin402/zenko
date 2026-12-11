import { memo, useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  Brain,
  FolderOpen,
  GitBranch,
  Hand,
  ListChecks,
  Network,
  Paperclip,
  Pencil,
  Wrench,
  X,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import type {
  ComponentSlots,
  ContextBreakdown,
  ModelInfo,
  PermissionMode as ZenkoPermissionMode,
  ProviderDescriptor,
  QueuedPrompt,
  ReasoningEffort,
  ThinkingLevelDescriptor,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { CHAT_WIDTH_CLASS, resolveChatColumnMaxWidthStyle } from '@/components/chat/ChatStream'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { ZModeControl } from '@/components/chat/ZModeControl'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { InlineChip, type InlineChipKind } from '@/components/ui/chatcn/inline-chip'
import {
  PromptInput,
  PromptInputActions,
  PromptInputButton,
  PromptInputSubmit,
  PromptInputTextarea,
  PromptInputToolbar,
  PromptInputTools,
  type PromptInputVariant,
} from '@/components/ui/chatcn/prompt-input'
import {
  PermissionMode,
  type PermissionModeOption,
} from '@/components/ui/chatcn/permission-mode'
import { ContextMeter, ContextMeterMenuBody } from '@/components/ui/chatcn/context-meter'
import { ContextMeter as BeuiContextMeter } from '@/components/beui-kit/components/agents/context-meter'
import { AiElementsContext } from '@/components/ai-elements'
import { BoardUiChip } from '@/components/boardui/BoardUiKit'
import { ComposerRimLoader } from '@/components/chat/ComposerRimLoader'
import { LibrariesMetalFx } from '@/components/libraries/LibrariesDevKit'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  PROMPT_ATTACH_VARIANT_CLASS,
  PROMPT_PERMISSION_VARIANT_CLASS,
} from '@/lib/variant-styles'
import { QueuedMessages } from '@/components/ui/chatcn/queued-messages'
import {
  UiStacksConnectorsStrip,
  UiStacksContextMeter,
  type UiStacksConnectorItem,
} from '@/components/uistacks'
import SmoothUiContextMeter from '@/components/smoothui/ai-context-meter'
import KokonutContextMeter from '@/components/kokonutui/ai-context-meter'
import { AuiContextDisplay } from '@/components/assistant-ui/elements/extended-elements'
import { BeuiProContextMeter } from '@/components/beui-pro'
import { UiArcUsageMeter } from '@/components/uiarc/usage-meter'

const COMPOSER_WIDTH_CLASS: Record<string, string> = {
  compact: 'max-w-[680px]',
  balanced: 'max-w-[780px]',
  wide: 'max-w-[920px]',
  xl: 'max-w-[1080px]',
  ultra: 'max-w-[1280px]',
}

const CUSTOM_COMPOSER_SHELL_CLASS: Readonly<Record<string, string>> = {
  beui_prompt_input:
    'rounded-[24px] border-2 border-[var(--border-strong)] bg-[color-mix(in_srgb,var(--card)_84%,var(--bg))] px-1 backdrop-blur-md shadow-[0_10px_30px_-14px_color-mix(in_srgb,var(--fg)_18%,transparent)] transition-all',
  uistacks_docked:
    'rounded-t-[14px] rounded-b-none border-x-0 border-b-0 border-t-2 border-t-[color-mix(in_srgb,var(--accent)_48%,var(--border))] bg-[var(--surface)]/96 shadow-none backdrop-blur-md',
  tweenly_ai_input:
    'rounded-[28px] border border-[color-mix(in_srgb,var(--accent)_36%,var(--border))] bg-[linear-gradient(180deg,color-mix(in_srgb,var(--card)_96%,var(--surface)),var(--surface))] shadow-[0_14px_34px_-18px_rgba(0,0,0,0.52),inset_0_1px_0_color-mix(in_srgb,var(--fg)_9%,transparent)] transition-all',
  easyui_prompt_input:
    'rounded-[10px] border border-[var(--border-strong)] bg-[var(--bg)] shadow-none transition-all',
  motion_brew_prompt:
    'rounded-[22px] border border-[var(--border)] bg-[color-mix(in_srgb,var(--surface)_92%,var(--card))] p-1 shadow-[0_14px_32px_-16px_rgba(0,0,0,0.52),inset_0_0_0_1px_color-mix(in_srgb,var(--fg)_4%,transparent)] transition-all',
  beui_pro_input:
    'rounded-[12px] border border-[var(--border-strong)] border-l-2 border-l-[var(--accent)] bg-[var(--card)] shadow-[0_6px_22px_-12px_rgba(0,0,0,0.45)] transition-all',
}

type ComposerBackdropStyle =
  | 'soft_blur_shadow'
  | 'deep_frosted_veil'
  | 'top_bottom_vignette'
  | 'crisp_shadow'
  | 'none'

interface ComposerBackdropSpec {
  hasVeil: boolean
  blurScale: number
  topFadePct: number
  midFadePct: number
  botFadePct: number
  shadowVariant: 'soft' | 'deep' | 'subtle' | 'crisp' | 'none'
}

const COMPOSER_BACKDROP_PRESETS: Readonly<Record<ComposerBackdropStyle, ComposerBackdropSpec>> = {
  soft_blur_shadow: {
    hasVeil: true,
    blurScale: 1,
    topFadePct: 46,
    midFadePct: 78,
    botFadePct: 92,
    shadowVariant: 'soft',
  },
  deep_frosted_veil: {
    hasVeil: true,
    blurScale: 1.35,
    topFadePct: 68,
    midFadePct: 88,
    botFadePct: 97,
    shadowVariant: 'deep',
  },
  top_bottom_vignette: {
    hasVeil: true,
    blurScale: 0.65,
    topFadePct: 62,
    midFadePct: 84,
    botFadePct: 96,
    shadowVariant: 'subtle',
  },
  crisp_shadow: {
    hasVeil: false,
    blurScale: 0,
    topFadePct: 0,
    midFadePct: 0,
    botFadePct: 0,
    shadowVariant: 'crisp',
  },
  none: {
    hasVeil: false,
    blurScale: 0,
    topFadePct: 0,
    midFadePct: 0,
    botFadePct: 0,
    shadowVariant: 'none',
  },
}

const CONTEXT_MENTION_ITEMS: ReadonlyArray<{
  id: string
  label: string
  hint: string
  insert: string
  chipKind: InlineChipKind
  icon: LucideIcon
}> = [
  {
    id: 'workspace',
    label: '@workspace',
    hint: 'Inspect current repository structure & files',
    insert: '@workspace ',
    chipKind: 'folder',
    icon: FolderOpen,
  },
  {
    id: 'git_diff',
    label: '@git-diff',
    hint: 'Reference uncommitted working tree changes',
    insert: '@git-diff ',
    chipKind: 'file',
    icon: GitBranch,
  },
  {
    id: 'memories',
    label: '@memories',
    hint: 'Recall persisted project memories & decisions',
    insert: '@memories ',
    chipKind: 'symbol',
    icon: Brain,
  },
  {
    id: 'skills',
    label: '@skills',
    hint: 'Match and apply relevant workspace playbooks',
    insert: '@skills ',
    chipKind: 'command',
    icon: Wrench,
  },
  {
    id: 'graph',
    label: '@graph',
    hint: 'Query Knowledge Graph entities & relationships',
    insert: '@graph ',
    chipKind: 'url',
    icon: Network,
  },
]

const ZENKO_PERMISSION_MODES: PermissionModeOption[] = [
  {
    id: 'autonomous',
    label: 'Autonomous',
    icon: <Zap className="size-3.5" />,
    description: 'Full freedom · asks only on dangerous shell commands',
  },
  {
    id: 'balanced',
    label: 'Balanced',
    icon: <Pencil className="size-3.5" />,
    description: 'Auto-runs file edits & safe tools · asks on shell',
  },
  {
    id: 'strict',
    label: 'Strict',
    icon: <Hand className="size-3.5" />,
    description: 'Asks before writes and shell commands',
  },
  {
    id: 'plan',
    label: 'Plan',
    icon: <ListChecks className="size-3.5" />,
    description: 'Read-only exploration and structured planning',
  },
]

/**
 * Zenko Chat Composer built cleanly on official ChatCN primitives (`PromptInput`,
 * `PermissionMode`, `ContextMeter`, `SendButton`, `QueuedMessages`) inheriting
 * global 60/30/10 theme tokens and themed icons with zero hardcoded colors or fluff.
 */
export const PromptComposer = memo(function PromptComposer({
  value,
  onChange,
  onSend,
  onStop,
  queuedPrompts = [],
  onCancelQueued,
  onPromoteQueued,
  isRunning,
  isOrchestratingBg = false,
  activeProvider,
  activeModel,
  providers,
  zmodes = [],
  zmode = 'balanced',
  zmodeCustomized = false,
  onSelectZMode,
  thinkingLevels = [],
  thinkingEffort = null,
  onSelectThinkingEffort,
  configuredProviders,
  models,
  onSelectProviderModel,
  permissionMode,
  onChangePermission,
  activeSessionId,
  totalTokens,
  branchEditBanner,
  onCancelBranchEdit,
  composerStyle,
  chatSlot,
  contentWidth = 'balanced',
  popoverStyle = 'gooey',
  themeMode = 'dark',
  extraTools,
  compactWrapper = false,
  previewActiveLoader = false,
  previewBackdrop = false,
}: {
  value: string
  onChange: (v: string) => void
  onSend: () => void
  onStop: () => void
  queuedPrompts?: QueuedPrompt[]
  onCancelQueued?: (qid: string) => void
  onPromoteQueued?: (qid: string) => void
  isRunning: boolean
  isOrchestratingBg?: boolean
  activeProvider: string
  activeModel: string
  providers: ProviderDescriptor[]
  zmodes?: ZModeDescriptor[]
  zmode?: ZMode
  zmodeCustomized?: boolean
  onSelectZMode?: (mode: ZMode) => Promise<void> | void
  thinkingLevels?: readonly ThinkingLevelDescriptor[]
  thinkingEffort?: ReasoningEffort | null
  onSelectThinkingEffort?: (effort: ReasoningEffort | null) => Promise<void> | void
  configuredProviders: Record<string, boolean>
  models: ModelInfo[]
  onSelectProviderModel: (providerId: string, modelId: string) => void
  permissionMode: ZenkoPermissionMode
  onChangePermission: (p: ZenkoPermissionMode) => void
  streamingEnabled?: boolean
  onToggleStreaming?: () => void
  activeSessionId?: string | null
  totalTokens: number
  branchEditBanner: boolean
  onCancelBranchEdit: () => void
  onOpenSettings?: () => void
  connectors?: readonly UiStacksConnectorItem[]
  onSelectConnector?: (connector: UiStacksConnectorItem) => void
  composerStyle: ComponentSlots['composer']
  chatSlot?: ComponentSlots['chat_page']
  contentWidth?: ComponentSlots['chat_page']['content_width']
  popoverStyle?: 'gooey' | 'crisp'
  themeMode?: 'dark' | 'light'
  extraTools?: ReactNode
  compactWrapper?: boolean
  previewActiveLoader?: boolean
  previewBackdrop?: boolean
}) {
  const [attachOpen, setAttachOpen] = useState(false)
  const [modelOpen, setModelOpen] = useState(false)
  const [conciseOpen, setConciseOpen] = useState(false)
  const [contextData, setContextData] = useState<ContextBreakdown | null>(null)

  useEffect(() => {
    setContextData(null)
  }, [activeSessionId])

  useEffect(() => {
    if (!activeSessionId || isRunning) return
    let alive = true
    api<ContextBreakdown>(`/api/sessions/${encodeURIComponent(activeSessionId)}/context`)
      .then((data) => {
        if (alive) setContextData(data)
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [activeSessionId, isRunning, totalTokens])

  const activeModelMeta = useMemo(
    () => models.find((m) => m.id === activeModel),
    [models, activeModel],
  )
  const contextLimit =
    contextData?.context_window ?? activeModelMeta?.context_length ?? 128_000
  const activeContextTokens =
    contextData?.total_tokens ?? (totalTokens > 0 ? totalTokens : 0)

  const rawComposerVariant = chatSlot?.chatcn_composer_variant || 'default'
  const isBeuiPromptShell = rawComposerVariant === 'beui_prompt_input'
  const isUiStacksDockedShell = rawComposerVariant === 'uistacks_docked'
  const isTweenlyAiInput = rawComposerVariant === 'tweenly_ai_input'
  const isEasyUiPromptInput = rawComposerVariant === 'easyui_prompt_input'
  const isMotionBrewPrompt = rawComposerVariant === 'motion_brew_prompt'
  const isBeuiProInput = rawComposerVariant === 'beui_pro_input'
  const composerVariant: PromptInputVariant = isBeuiPromptShell
    ? 'floating'
    : isUiStacksDockedShell ||
        isTweenlyAiInput ||
        isEasyUiPromptInput ||
        isMotionBrewPrompt ||
        isBeuiProInput
      ? 'default'
      : (rawComposerVariant as PromptInputVariant)
  const composerLoaderStyle = chatSlot?.composer_loader_style || 'none'
  const inlineChipStyle = chatSlot?.inline_chip_style || 'chatcn'
  const sendButtonEffect = chatSlot?.send_button_effect || 'default'
  const contextMeterMenuStyle = (chatSlot?.context_meter_menu_style || 'detailed_breakdown') as
    | 'detailed_breakdown'
    | 'compact_bars'
    | 'minimal_summary'
  const showConnectorsStrip = Boolean(chatSlot?.chatcn_show_connectors_strip)
  const connectorsVariant = (chatSlot?.uistacks_connectors_variant || 'uistacks_strip') as
    | 'uistacks_strip'
    | 'compact_dots'
    | 'minimal_count'
    | 'hidden'
  const connectorsChrome = resolveComponentChrome(chatSlot, 'uistacks_connectors_strip')
  const defaultConnectors = useMemo<UiStacksConnectorItem[]>(
    () => [
      { id: 'zsearch', label: 'ZSearch', kind: 'search', active: true, detail: 'Web search cascade' },
      { id: 'zbrowser', label: 'ZBrowser', kind: 'browser', active: true, detail: 'Native browser engine' },
      { id: 'mcp', label: 'MCP', kind: 'mcp', active: true, detail: 'Model Context Protocol' },
      { id: 'lsp', label: 'LSP Pool', kind: 'lsp', active: true, detail: 'Code intelligence' },
    ],
    [],
  )
  const composerWidthKey = chatSlot?.chatcn_composer_width || 'balanced'
  const composerWidthClass =
    composerWidthKey === 'match_stream'
      ? CHAT_WIDTH_CLASS[contentWidth] || 'max-w-[780px]'
      : COMPOSER_WIDTH_CLASS[composerWidthKey] || 'max-w-[780px]'
  const composerCustomMaxWidthStyle =
    composerWidthKey === 'match_stream' ? resolveChatColumnMaxWidthStyle(chatSlot) : undefined
  const sendShape = (chatSlot?.chatcn_send_button_shape || 'round') as 'round' | 'square'
  const contextMeterVariant = chatSlot?.chatcn_context_meter_variant || 'ring'
  const promptInputChrome = resolveComponentChrome(chatSlot, 'prompt_input')
  const attachChrome = resolveComponentChrome(chatSlot, 'prompt_attach')
  const modelPickerChrome = resolveComponentChrome(chatSlot, 'prompt_model_picker')
  const permissionChrome = resolveComponentChrome(chatSlot, 'prompt_permission')
  const zmodeChrome = resolveComponentChrome(chatSlot, 'prompt_zmode')
  const contextMeterChrome = resolveComponentChrome(chatSlot, 'context_meter')
  const contextMeterMenuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
  const sendButtonChrome = resolveComponentChrome(chatSlot, 'send_button')
  const inlineChipChrome = resolveComponentChrome(chatSlot, 'inline_chip')
  const menuPanelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const reasoningEffortChrome = resolveComponentChrome(chatSlot, 'chatcn_reasoning_effort')
  const composerCursorChrome = resolveComponentChrome(chatSlot, 'composer_cursor')
  const composerCursorStyle = chatSlot?.composer_cursor_style || 'skiper106_smooth'
  const composerCursorSpeed = chatSlot?.composer_cursor_speed || 'smooth'
  const composerInputAnimation = chatSlot?.composer_input_animation || 'skiper106_focus'
  const rawBackdropStyle = (chatSlot?.composer_backdrop_style ||
    'soft_blur_shadow') as ComposerBackdropStyle
  const backdropSpec =
    COMPOSER_BACKDROP_PRESETS[rawBackdropStyle] || COMPOSER_BACKDROP_PRESETS.soft_blur_shadow
  const backdropBlurPx = Math.max(
    0,
    Math.min(
      36,
      Math.round(Number(chatSlot?.composer_backdrop_blur_px ?? 12) * backdropSpec.blurScale),
    ),
  )
  const showBackdropVeil =
    (!compactWrapper || previewBackdrop) && backdropSpec.hasVeil
  const showBackdropShadow =
    (!compactWrapper || previewBackdrop) &&
    chatSlot?.composer_backdrop_shadow !== false &&
    backdropSpec.shadowVariant !== 'none'
  const menuAnim = chatSlot?.composer_menu_animation || 'transitions_dropdown'
  const menuDensity = (chatSlot?.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const showAttach = chatSlot?.chatcn_show_attach_button !== false
  const attachVariant = chatSlot?.prompt_attach_variant || 'ghost_icon'
  const attachVariantCls = PROMPT_ATTACH_VARIANT_CLASS[attachVariant] || ''
  const permissionVariant = chatSlot?.prompt_permission_variant || 'chatcn_dropdown'
  const permissionVariantCls = PROMPT_PERMISSION_VARIANT_CLASS[permissionVariant] || ''
  const showModelPicker = chatSlot?.chatcn_show_model_picker !== false
  const showPermission = chatSlot?.chatcn_show_permission_mode !== false
  const showZMode = chatSlot?.chatcn_show_zmode !== false
  const showContextMeter = chatSlot?.chatcn_show_context_meter !== false
  const showInlineChips = chatSlot?.chatcn_show_inline_chips !== false
  const thinkingSelectorStyle = composerStyle.thinking_selector_style || 'chatcn_reasoning_effort'
  const modelPickerStyle = composerStyle.model_picker_style || 'chatcn_model_picker'
  const zmodeButtonStyle = composerStyle.concise_button_style || 'minimal_ghost'

  const activeMentionChips = useMemo(
    () =>
      showInlineChips
        ? CONTEXT_MENTION_ITEMS.filter((item) => value.includes(item.label))
        : [],
    [showInlineChips, value],
  )

  const placeholder = isRunning
    ? isOrchestratingBg
      ? 'Managing background tasks — type to steer live…'
      : 'Zenko is working — type to queue your next prompt…'
    : 'Ask Zenko anything…'

  const promptStatus = isRunning
    ? value.trim().length > 0
      ? 'idle'
      : 'streaming'
    : 'idle'

  const contextSegments = useMemo(() => {
    if (!contextData) return undefined
    return [
      { key: 'system', label: 'System (KV frozen)', tokens: contextData.tier1_tokens },
      { key: 'memory', label: 'Memory & Skills', tokens: contextData.tier2_tokens },
      { key: 'tools', label: 'Tools', tokens: contextData.tool_schema_tokens },
      { key: 'messages', label: 'History', tokens: contextData.history_tokens },
    ].filter((s) => s.tokens > 0)
  }, [contextData])

  const queuedItems = useMemo(
    () =>
      queuedPrompts.map((q) => ({
        id: q.id,
        text: q.text,
        mode: 'after-run' as const,
      })),
    [queuedPrompts],
  )

  return (
    <div
      data-slot="composer-dock-shell"
      data-backdrop-style={rawBackdropStyle}
      className={cn(
        'pointer-events-none w-full bg-transparent relative isolate',
        compactWrapper
          ? previewBackdrop
            ? 'px-3 pb-7 pt-9'
            : 'px-0 py-0'
          : 'px-5 pb-4 pt-2 sm:px-14 md:px-16',
      )}
    >
      {showBackdropVeil ? (
        <div
          aria-hidden="true"
          data-slot="composer-floating-backdrop"
          data-backdrop-style={rawBackdropStyle}
          data-blur-px={backdropBlurPx}
          className={cn(
            'pointer-events-none absolute inset-x-0 bottom-0 z-0',
            previewBackdrop ? 'top-0' : '-top-8',
          )}
        >
          {/* Feathered top & bottom backdrop blur veil — blurs scrolled content above & below composer */}
          {backdropBlurPx > 0 ? (
            <div
              className="absolute inset-0"
              style={{
                backdropFilter: `blur(${backdropBlurPx}px)`,
                WebkitBackdropFilter: `blur(${backdropBlurPx}px)`,
                maskImage:
                  'linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.55) 18%, #000 40%, #000 88%, rgba(0,0,0,0.85) 100%)',
                WebkitMaskImage:
                  'linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.55) 18%, #000 40%, #000 88%, rgba(0,0,0,0.85) 100%)',
              }}
            />
          ) : null}
          {/* Soft top-to-bottom theme canvas vignette fading above & below the floating card */}
          <div
            className="absolute inset-0"
            style={{
              background: `linear-gradient(to bottom, transparent 0%, color-mix(in srgb, var(--bg) ${backdropSpec.topFadePct}%, transparent) 26%, color-mix(in srgb, var(--bg) ${backdropSpec.midFadePct}%, transparent) 62%, color-mix(in srgb, var(--bg) ${backdropSpec.botFadePct}%, transparent) 100%)`,
            }}
          />
          {/* Subtle top & bottom ambient edge shadow bands */}
          {showBackdropShadow ? (
            <>
              <div
                className="zenko-composer-edge-top pointer-events-none absolute inset-x-0 top-2 h-8"
                data-shadow-variant={backdropSpec.shadowVariant}
              />
              <div
                className="zenko-composer-edge-bottom pointer-events-none absolute inset-x-0 bottom-0 h-6"
                data-shadow-variant={backdropSpec.shadowVariant}
              />
            </>
          ) : null}
        </div>
      ) : null}
      <div
        style={composerCustomMaxWidthStyle}
        className={cn(
          'pointer-events-auto relative z-10 mx-auto flex w-full min-w-0 flex-col gap-2',
          composerWidthClass,
        )}
      >
        {branchEditBanner ? (
          <div className="flex items-center justify-between rounded-chatcn-md bg-chatcn-surface px-3 py-1.5 chatcn-text-12 text-chatcn-fg-muted shadow-chatcn-xs">
            <span>Editing a previous turn — sending creates a new branch.</span>
            <button
              type="button"
              onClick={onCancelBranchEdit}
              className="inline-flex cursor-pointer items-center gap-1 text-chatcn-fg hover:opacity-80"
            >
              <X className="size-3.5" />
              <span>Cancel</span>
            </button>
          </div>
        ) : null}

        {queuedItems.length > 0 ? (
          <QueuedMessages
            items={queuedItems}
            onItemsChange={(next) => {
              const nextIds = new Set(next.map((item) => item.id))
              for (const prev of queuedItems) {
                if (!nextIds.has(prev.id)) onCancelQueued?.(prev.id)
              }
              for (const item of next) {
                if (item.mode === 'steer') onPromoteQueued?.(item.id)
              }
            }}
          />
        ) : null}

        {showConnectorsStrip ? (
          <UiStacksConnectorsStrip
            connectors={defaultConnectors}
            variant={connectorsVariant}
            className={cn('px-0.5', connectorsChrome)}
          />
        ) : null}

        {activeMentionChips.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1.5 px-0.5">
            {activeMentionChips.map((item) => {
              const Icon = item.icon
              const handleRemove = () =>
                onChange(value.replace(item.insert, '').replace(item.label, '').trimStart())
              return inlineChipStyle === 'boardui_chip' ? (
                <BoardUiChip
                  key={item.id}
                  label={item.label}
                  icon={<Icon className="size-3.5" />}
                  tone="neutral"
                  className={inlineChipChrome}
                  onRemove={handleRemove}
                />
              ) : (
                <InlineChip
                  key={item.id}
                  kind={item.chipKind}
                  label={item.label}
                  className={inlineChipChrome}
                  onRemove={handleRemove}
                />
              )
            })}
          </div>
        ) : null}

        {(() => {
          const submitButtonNode =
            sendButtonEffect === 'libraries_metal_fx' ? (
              <LibrariesMetalFx
                preset="chromatic"
                variant={sendShape === 'round' ? 'circle' : 'button'}
                strength={0.85}
              >
                <PromptInputSubmit shape={sendShape} className={sendButtonChrome} />
              </LibrariesMetalFx>
            ) : (
              <PromptInputSubmit shape={sendShape} className={sendButtonChrome} />
            )

          const meterSegmentsList =
            contextSegments && contextSegments.length > 0
              ? contextSegments
              : [{ key: 'context', label: 'Active context', tokens: activeContextTokens }]

          const customShellClass = CUSTOM_COMPOSER_SHELL_CLASS[rawComposerVariant]
          const loaderActive = isRunning || previewActiveLoader
          const promptInputEl = (
        <PromptInput
          value={value}
          onValueChange={onChange}
          onSubmit={() => {
            if (value.trim()) onSend()
          }}
          onStop={onStop}
          status={promptStatus}
          variant={composerVariant}
          suppressDefaultSurface={Boolean(customShellClass)}
          clearOnSubmit={false}
          className={cn(
            customShellClass,
            composerInputAnimation === 'skiper106_focus' && 'zenko-composer-skiper-focus',
            composerInputAnimation === 'none' && 'focus-within:shadow-none',
            showBackdropShadow && 'zenko-composer-float-shadow',
            loaderActive && composerLoaderStyle === 'boardui_composer_loader' && 'bg-transparent shadow-none',
            promptInputChrome,
          )}
          data-composer-variant={rawComposerVariant}
          data-composer-shadow={showBackdropShadow ? backdropSpec.shadowVariant : undefined}
          data-composer-focus={composerInputAnimation}
        >
          <PromptInputTextarea
            placeholder={placeholder}
            cursorStyle={composerCursorStyle}
            cursorSpeed={composerCursorSpeed}
            inputAnimation={composerInputAnimation}
            cursorWrapperClassName={composerCursorChrome}
          />

          {composerVariant === 'minimal' ? (
            submitButtonNode
          ) : (
            <PromptInputToolbar>
              <PromptInputTools className="flex-wrap">
                {showAttach ? (
                  <Popover open={attachOpen} onOpenChange={setAttachOpen}>
                    <Tooltip content="Insert context reference">
                      <PopoverTrigger asChild>
                        <PromptInputButton
                          aria-label="Insert context reference"
                          data-attach-variant={attachVariant}
                          className={cn(attachVariantCls, attachChrome)}
                        >
                          <Paperclip className="size-4" />
                          {attachVariant === 'labeled_pill' || attachVariant === 'dashed_chip' ? (
                            <span className="text-[11.5px] font-medium">Context</span>
                          ) : null}
                        </PromptInputButton>
                      </PopoverTrigger>
                    </Tooltip>
                    <PopoverContent
                      side="top"
                      align="start"
                      data-composer-menu-anim={menuAnim}
                      className={cn('w-64 p-1.5', menuPanelChrome)}
                    >
                      <div className="flex flex-col gap-0.5">
                        {CONTEXT_MENTION_ITEMS.map((item) => {
                          const Icon = item.icon
                          return (
                            <button
                              key={item.id}
                              type="button"
                              onClick={() => {
                                onChange(
                                  value && !value.endsWith(' ')
                                    ? `${value} ${item.insert}`
                                    : `${value}${item.insert}`,
                                )
                                setAttachOpen(false)
                              }}
                              className={cn(
                                'flex w-full cursor-pointer items-start gap-2.5 rounded-chatcn-sm px-2.5 text-left transition-colors hover:bg-chatcn-fill-hover',
                                menuDensity === 'comfortable' ? 'py-2.5' : 'py-1.5',
                              )}
                            >
                              <Icon className="mt-0.5 size-3.5 shrink-0 text-chatcn-fg-subtle" />
                              <span className="flex min-w-0 flex-col">
                                <span className="chatcn-text-13 font-medium text-chatcn-fg">
                                  {item.label}
                                </span>
                                <span className="chatcn-text-12 text-chatcn-fg-subtle">
                                  {item.hint}
                                </span>
                              </span>
                            </button>
                          )
                        })}
                      </div>
                    </PopoverContent>
                  </Popover>
                ) : null}

                {showModelPicker ? (
                  <ModelPicker
                    activeProvider={activeProvider}
                    activeModel={activeModel}
                    providers={providers}
                    configuredProviders={configuredProviders}
                    activeModels={models}
                    onSelectProviderModel={onSelectProviderModel}
                    open={modelOpen}
                    onOpenChange={(next) => {
                      setModelOpen(next)
                      if (next) {
                        setAttachOpen(false)
                        setConciseOpen(false)
                      }
                    }}
                    pickerStyle={modelPickerStyle}
                    triggerChrome={composerStyle.model_trigger_chrome || 'bordered_filled'}
                    showProvider={composerStyle.model_picker_show_provider !== false}
                    showIcon={composerStyle.model_picker_show_icon !== false}
                    pillClass={modelPickerChrome}
                    showThinkingControl={true}
                    thinkingSelectorStyle={thinkingSelectorStyle}
                    reasoningEffortChrome={reasoningEffortChrome}
                    menuPanelClassName={menuPanelChrome}
                    menuAnimation={menuAnim}
                    menuDensity={menuDensity}
                    thinkingLevels={thinkingLevels}
                    thinkingEffort={thinkingEffort}
                    onSelectThinkingEffort={onSelectThinkingEffort}
                  />
                ) : null}

                {showPermission ? (
                  <PermissionMode
                    modes={ZENKO_PERMISSION_MODES}
                    value={permissionMode}
                    onValueChange={(next) => onChangePermission(next as ZenkoPermissionMode)}
                    side="top"
                    className={cn(permissionVariantCls, permissionChrome)}
                    menuPanelClassName={menuPanelChrome}
                    menuAnimation={menuAnim}
                    menuDensity={menuDensity}
                  />
                ) : null}

                {showZMode ? (
                  <ZModeControl
                    zmodes={zmodes}
                    zmode={zmode}
                    zmodeCustomized={zmodeCustomized}
                    onSelectZMode={onSelectZMode}
                    composerStyle={{
                      ...composerStyle,
                      concise_button_style: zmodeButtonStyle,
                      concise_button_chrome:
                        zmodeButtonStyle === 'minimal_ghost'
                          ? 'minimal_bare'
                          : composerStyle.concise_button_chrome || 'bordered_filled',
                    }}
                    popoverStyle={popoverStyle}
                    triggerClassName={zmodeChrome}
                    menuPanelClassName={menuPanelChrome}
                    menuAnimation={menuAnim}
                    menuDensity={menuDensity}
                    open={conciseOpen}
                    onOpenChange={(next) => {
                      setConciseOpen(next)
                      if (next) {
                        setModelOpen(false)
                        setAttachOpen(false)
                      }
                    }}
                  />
                ) : null}

                {extraTools}
              </PromptInputTools>

              <PromptInputActions>
                {showContextMeter ? (
                  contextMeterVariant === 'aui_context_display' ? (
                    <AuiContextDisplay
                      used={activeContextTokens}
                      limit={contextLimit}
                      model={activeModel}
                      segments={meterSegmentsList}
                      menuAnimation={menuAnim}
                      className={contextMeterChrome}
                      panelClassName={contextMeterMenuChrome}
                    />
                  ) : contextMeterVariant === 'beui_pro_context_meter' ? (
                    <Popover>
                      <PopoverTrigger asChild>
                        <button
                          type="button"
                          aria-label="Open context breakdown"
                          className="inline-flex cursor-pointer items-center border-0 bg-transparent p-0 outline-none"
                        >
                          <BeuiProContextMeter
                            used={activeContextTokens}
                            limit={contextLimit}
                            segments={meterSegmentsList.map((s) => ({
                              id: s.key,
                              label: s.label,
                              tokens: s.tokens,
                            }))}
                            className={contextMeterChrome}
                          />
                        </button>
                      </PopoverTrigger>
                      <PopoverContent
                        side="top"
                        align="end"
                        data-composer-menu-anim={menuAnim}
                        className={cn('w-72 p-0', contextMeterMenuChrome)}
                      >
                        <ContextMeterMenuBody
                          limit={contextLimit}
                          used={activeContextTokens}
                          segments={meterSegmentsList}
                          model={activeModel}
                          menuStyle={contextMeterMenuStyle}
                        />
                      </PopoverContent>
                    </Popover>
                  ) : contextMeterVariant === 'uiarc_usage_meter' ? (
                    <Popover>
                      <PopoverTrigger asChild>
                        <button
                          type="button"
                          aria-label="Open context usage arc"
                          className={cn(
                            'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55',
                            contextMeterChrome,
                          )}
                        >
                          <span className="size-2 rounded-full bg-[var(--accent)]" />
                          <span className="tabular-nums">
                            {Math.min(100, Math.round((activeContextTokens / Math.max(1, contextLimit)) * 100))}%
                          </span>
                        </button>
                      </PopoverTrigger>
                      <PopoverContent
                        side="top"
                        align="end"
                        data-composer-menu-anim={menuAnim}
                        className={cn('w-80 p-0', contextMeterMenuChrome)}
                      >
                        <UiArcUsageMeter
                          compact
                          title="Context Window"
                          primaryValue={`${Math.min(100, Math.round((activeContextTokens / Math.max(1, contextLimit)) * 100))}%`}
                          primaryCaption={activeModel || 'Context'}
                          primaryPct={Math.min(100, Math.round((activeContextTokens / Math.max(1, contextLimit)) * 100))}
                          segments={meterSegmentsList.map((s) => ({
                            id: s.key,
                            label: s.label,
                            valueLabel: `${Math.round(s.tokens / 1000)}k`,
                            pct: Math.min(100, Math.round((s.tokens / Math.max(1, contextLimit)) * 100)),
                          }))}
                        />
                      </PopoverContent>
                    </Popover>
                  ) : contextMeterVariant === 'smoothui_meter' ? (
                    <Popover>
                      <PopoverTrigger asChild>
                        <div className="inline-flex items-center">
                          <SmoothUiContextMeter
                            used={activeContextTokens}
                            limit={contextLimit}
                            chrome="bordered_filled"
                            className={contextMeterChrome}
                          />
                        </div>
                      </PopoverTrigger>
                      <PopoverContent
                        side="top"
                        align="end"
                        data-composer-menu-anim={menuAnim}
                        className={cn('w-72 p-0', contextMeterMenuChrome)}
                      >
                        <ContextMeterMenuBody
                          limit={contextLimit}
                          used={activeContextTokens}
                          segments={meterSegmentsList}
                          model={activeModel}
                          menuStyle={contextMeterMenuStyle}
                        />
                      </PopoverContent>
                    </Popover>
                  ) : contextMeterVariant === 'kokonut_meter' ? (
                    <KokonutContextMeter
                      compact
                      chrome="bordered_filled"
                      limit={contextLimit}
                      model={activeModel}
                      className={contextMeterChrome}
                      panelClassName={contextMeterMenuChrome}
                      segments={meterSegmentsList.map((s) => ({
                        id: s.label,
                        label: s.label,
                        tokens: s.tokens,
                      }))}
                    />
                  ) : contextMeterVariant === 'uistacks_meter' ? (
                    <Popover>
                      <PopoverTrigger asChild>
                        <button
                          type="button"
                          aria-label="Open context breakdown"
                          className="inline-flex cursor-pointer items-center border-0 bg-transparent p-0 outline-none"
                        >
                          <UiStacksContextMeter
                            used={activeContextTokens}
                            limit={contextLimit}
                            className={contextMeterChrome}
                          />
                        </button>
                      </PopoverTrigger>
                      <PopoverContent
                        side="top"
                        align="end"
                        data-composer-menu-anim={menuAnim}
                        className={cn('w-72 p-0', contextMeterMenuChrome)}
                      >
                        <ContextMeterMenuBody
                          limit={contextLimit}
                          used={activeContextTokens}
                          segments={meterSegmentsList}
                          model={activeModel}
                          menuStyle={contextMeterMenuStyle}
                        />
                      </PopoverContent>
                    </Popover>
                  ) : contextMeterVariant === 'beui_meter' ? (
                    <BeuiContextMeter
                      segments={meterSegmentsList}
                      limit={contextLimit}
                      className={contextMeterChrome}
                      panelClassName={contextMeterMenuChrome}
                    />
                  ) : contextMeterVariant === 'ai_elements_context' ? (
                    <AiElementsContext
                      usedTokens={activeContextTokens}
                      maxTokens={contextLimit}
                      model={activeModel}
                      segments={contextSegments}
                      className={contextMeterChrome}
                      panelClassName={contextMeterMenuChrome}
                    />
                  ) : (
                    <ContextMeter
                      limit={contextLimit}
                      used={activeContextTokens}
                      breakdown={contextSegments}
                      variant={contextMeterVariant === 'bar' ? 'bar' : 'ring'}
                      model={activeModel}
                      className={contextMeterChrome}
                      panelClassName={contextMeterMenuChrome}
                      menuStyle={contextMeterMenuStyle}
                      menuAnimation={menuAnim}
                    />
                  )
                ) : null}
                {submitButtonNode}
              </PromptInputActions>
            </PromptInputToolbar>
          )}
        </PromptInput>
          )

          return (
            <ComposerRimLoader
              chatSlot={chatSlot}
              active={loaderActive}
              themeMode={themeMode}
              radius={20}
            >
              {promptInputEl}
            </ComposerRimLoader>
          )
        })()}
      </div>
    </div>
  )
})
