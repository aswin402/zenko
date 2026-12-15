import { memo, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import {
  ArrowUp,
  AtSign,
  Brain,
  Check,
  ChevronLeft,
  ChevronRight,
  Cpu,
  FileCode2,
  FilePlus,
  FileText,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Gauge,
  GitBranch,
  ListChecks,
  Loader2,
  Mic,
  Network,
  Paperclip,
  Plus,
  Search,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Square,
  Upload,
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
  SessionTask,
  ThinkingLevelDescriptor,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { CHAT_WIDTH_CLASS, resolveChatColumnMaxWidthStyle } from '@/components/chat/ChatStream'
import { ModelPicker } from '@/components/chat/ModelPicker'
import { ZModeControl } from '@/components/chat/ZModeControl'
import {
  VoiceComposerDeck,
  VoiceMicButton,
  isComposerDeckVoiceVariant,
  useVoiceRecorder,
  voiceVariantEnablesReview,
} from '@/components/chat/VoiceMicButton'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { InlineChip, type InlineChipKind } from '@/components/ui/chatcn/inline-chip'
import {
  PromptInput,
  PromptInputActions,
  PromptInputAttachments,
  PromptInputButton,
  PromptInputSubmit,
  PromptInputTextarea,
  PromptInputToolbar,
  PromptInputTools,
  type PromptInputVariant,
} from '@/components/ui/chatcn/prompt-input'
import {
  COMPOSER_MAX_ATTACHMENTS,
  COMPOSER_MAX_FILE_BYTES,
  ComposerAttachmentsStrip,
  filesToComposerAttachments,
  formatAttachmentBytes,
  type ComposerAttachmentItem,
} from '@/components/assistant-ui/elements/composer-attachments'
import {
  PermissionMode,
  type PermissionModeOption,
} from '@/components/ui/chatcn/permission-mode'
import {
  ContextMeterControl,
  ContextMeterMenuContent,
  type ContextMeterMenuStyleKey,
} from '@/components/chat/ContextMeterControl'
import { BoardUiChip } from '@/components/boardui/BoardUiKit'
import { ComposerRimLoader } from '@/components/chat/ComposerRimLoader'
import {
  ComposerFocusFrame,
  resolveComposerFocusColor,
  resolveComposerShellRadiusPx,
} from '@/components/chat/ComposerFocusFrame'
import { ComposerTodoDrawer } from '@/components/chat/ComposerTodoDrawer'
import { LibrariesMetalFx } from '@/components/libraries/LibrariesDevKit'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  PROMPT_ATTACH_VARIANT_CLASS,
  PROMPT_PERMISSION_VARIANT_CLASS,
} from '@/lib/variant-styles'
import { QueuedMessages } from '@/components/ui/chatcn/queued-messages'
import {
  UiStacksConnectorsStrip,
  type UiStacksConnectorItem,
} from '@/components/uistacks'

const COMPOSER_WIDTH_CLASS: Record<string, string> = {
  compact: 'max-w-[680px]',
  balanced: 'max-w-[780px]',
  wide: 'max-w-[920px]',
  xl: 'max-w-[1080px]',
  ultra: 'max-w-[1280px]',
}

const CUSTOM_COMPOSER_SHELL_CLASS: Readonly<Record<string, string>> = {
  fabrickit_textarea:
    'rounded-[18px] border border-[var(--border)] bg-[var(--surface)]/95 shadow-[0_6px_22px_-12px_color-mix(in_srgb,var(--fg)_18%,transparent)] transition-all',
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
    topFadePct: 54,
    midFadePct: 0,
    botFadePct: 72,
    shadowVariant: 'soft',
  },
  deep_frosted_veil: {
    hasVeil: true,
    blurScale: 1.4,
    topFadePct: 72,
    midFadePct: 0,
    botFadePct: 86,
    shadowVariant: 'deep',
  },
  top_bottom_vignette: {
    hasVeil: true,
    blurScale: 0.75,
    topFadePct: 82,
    midFadePct: 0,
    botFadePct: 92,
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

const ATTACH_TRIGGER_ICONS: Readonly<Record<string, LucideIcon>> = {
  paperclip: Paperclip,
  plus: Plus,
  folder_plus: FolderPlus,
  upload: Upload,
  at_sign: AtSign,
  file_plus: FilePlus,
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
    icon: <ShieldCheck className="size-3.5" />,
    description: 'Full freedom · asks only on dangerous shell commands',
  },
  {
    id: 'balanced',
    label: 'Balanced',
    icon: <SlidersHorizontal className="size-3.5" />,
    description: 'Auto-runs file edits & safe tools · asks on shell',
  },
  {
    id: 'strict',
    label: 'Strict',
    icon: <ShieldAlert className="size-3.5" />,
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
  menuOpenAnimation,
  themeMode = 'dark',
  extraTools,
  compactWrapper = false,
  previewActiveLoader = false,
  previewBackdrop = false,
  previewFocused = false,
  sessionTasks = [],
  attachments,
  onAttachmentsChange,
  onNotify,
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
  menuOpenAnimation?: string
  themeMode?: 'dark' | 'light'
  extraTools?: ReactNode
  compactWrapper?: boolean
  previewActiveLoader?: boolean
  previewBackdrop?: boolean
  previewFocused?: boolean
  sessionTasks?: readonly SessionTask[]
  attachments?: ComposerAttachmentItem[]
  onAttachmentsChange?: (next: ComposerAttachmentItem[]) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}) {
  const [attachOpen, setAttachOpen] = useState(false)
  const [modelOpen, setModelOpen] = useState(false)
  const [conciseOpen, setConciseOpen] = useState(false)
  const [moreOpen, setMoreOpen] = useState(false)
  const [moreSubmenu, setMoreSubmenu] = useState<
    'root' | 'model' | 'attach' | 'permission' | 'zmode' | 'context'
  >('root')
  const [contextData, setContextData] = useState<ContextBreakdown | null>(null)
  const [internalAttachments, setInternalAttachments] = useState<ComposerAttachmentItem[]>([])
  const [wsQuery, setWsQuery] = useState('')
  const [wsKind, setWsKind] = useState<'all' | 'files' | 'dirs'>('all')
  const [wsResults, setWsResults] = useState<
    Array<{ path: string; name: string; is_dir: boolean; size_bytes: number; ext: string }>
  >([])
  const [wsLoading, setWsLoading] = useState(false)
  const [ghostState, setGhostState] = useState<{ text: string; source: string }>({
    text: '',
    source: 'history',
  })
  const [ghostDismissedFor, setGhostDismissedFor] = useState<string>('')
  const prevValueRef = useRef<string>(value)
  const filePickerRef = useRef<HTMLInputElement>(null)
  const folderPickerRef = useRef<HTMLInputElement>(null)

  const stagedAttachments = attachments ?? internalAttachments
  const setStagedAttachments = useCallback(
    (updater: ComposerAttachmentItem[] | ((prev: ComposerAttachmentItem[]) => ComposerAttachmentItem[])) => {
      if (onAttachmentsChange) {
        const next = typeof updater === 'function' ? updater(stagedAttachments) : updater
        onAttachmentsChange(next)
      } else {
        setInternalAttachments(updater)
      }
    },
    [onAttachmentsChange, stagedAttachments],
  )

  const handleIncomingFiles = useCallback(
    async (files: File[], source: 'paste' | 'drop' | 'picker' | 'folder') => {
      if (!files.length) return
      const { accepted, rejected } = await filesToComposerAttachments(
        files,
        source,
        stagedAttachments.length,
      )
      if (accepted.length > 0) {
        setStagedAttachments([...stagedAttachments, ...accepted])
      }
      if (rejected.length > 0) {
        onNotify?.(rejected[0], 'error')
      }
    },
    [onNotify, setStagedAttachments, stagedAttachments],
  )

  const handleAttachWorkspaceHit = useCallback(
    (hit: { path: string; name: string; is_dir: boolean; size_bytes: number; ext: string }) => {
      if (stagedAttachments.some((a) => a.workspace_path === hit.path)) {
        onNotify?.(`Already attached: ${hit.path}`, 'info')
        return
      }
      if (stagedAttachments.length >= COMPOSER_MAX_ATTACHMENTS) {
        onNotify?.(`Limit of ${COMPOSER_MAX_ATTACHMENTS} attachments reached.`, 'error')
        return
      }
      const nextItem: ComposerAttachmentItem = {
        id: `ws_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`,
        name: hit.name || hit.path,
        mime_type: hit.is_dir ? 'inode/directory' : 'text/plain',
        size_bytes: hit.size_bytes,
        kind: hit.is_dir ? 'workspace_folder' : 'workspace_file',
        workspace_path: hit.path,
        source: 'workspace',
      }
      setStagedAttachments([...stagedAttachments, nextItem])
      setAttachOpen(false)
    },
    [onNotify, setStagedAttachments, stagedAttachments],
  )

  const handleRemoveAttachment = useCallback(
    (id: string) => {
      setStagedAttachments(stagedAttachments.filter((a) => a.id !== id))
    },
    [setStagedAttachments, stagedAttachments],
  )

  const wsSearchActive = attachOpen || (moreOpen && moreSubmenu === 'attach')
  useEffect(() => {
    if (!wsSearchActive) return
    let alive = true
    setWsLoading(true)
    const timer = window.setTimeout(() => {
      const params = new URLSearchParams()
      if (wsQuery.trim()) params.set('q', wsQuery.trim())
      if (wsKind !== 'all') params.set('kind', wsKind)
      params.set('limit', '24')
      api<{
        root: string
        entries: Array<{ path: string; name: string; is_dir: boolean; size_bytes: number; ext: string }>
      }>(`/api/workspace/files?${params.toString()}`)
        .then((res) => {
          if (alive) setWsResults(Array.isArray(res.entries) ? res.entries : [])
        })
        .catch(() => {
          if (alive) setWsResults([])
        })
        .finally(() => {
          if (alive) setWsLoading(false)
        })
    }, 120)
    return () => {
      alive = false
      window.clearTimeout(timer)
    }
  }, [wsSearchActive, wsQuery, wsKind])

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
  const isFabricKitMinimal = rawComposerVariant === 'fabrickit_textarea'
  const isBeuiPromptShell = rawComposerVariant === 'beui_prompt_input'
  const isUiStacksDockedShell = rawComposerVariant === 'uistacks_docked'
  const isTweenlyAiInput = rawComposerVariant === 'tweenly_ai_input'
  const isEasyUiPromptInput = rawComposerVariant === 'easyui_prompt_input'
  const isMotionBrewPrompt = rawComposerVariant === 'motion_brew_prompt'
  const isBeuiProInput = rawComposerVariant === 'beui_pro_input'
  const composerVariant: PromptInputVariant = isBeuiPromptShell
    ? 'floating'
    : isFabricKitMinimal ||
        isUiStacksDockedShell ||
        isTweenlyAiInput ||
        isEasyUiPromptInput ||
        isMotionBrewPrompt ||
        isBeuiProInput
      ? 'default'
      : (rawComposerVariant as PromptInputVariant)
  const composerLoaderStyle = chatSlot?.composer_loader_style || 'none'
  const inlineChipStyle = chatSlot?.inline_chip_style || 'chatcn'
  const sendButtonEffect = chatSlot?.send_button_effect || 'default'
  const contextMeterMenuStyle = (chatSlot?.context_meter_menu_style ||
    'detailed_breakdown') as ContextMeterMenuStyleKey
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
  const attachmentsChrome = resolveComponentChrome(chatSlot, 'composer_attachments')
  const attachmentsVariant = chatSlot?.composer_attachments_variant || 'aui_composer_attachments'
  const attachmentsShowSize = chatSlot?.composer_attachments_show_size !== false
  const modelPickerChrome = resolveComponentChrome(chatSlot, 'prompt_model_picker')
  const modelMenuChrome = resolveComponentChrome(chatSlot, 'prompt_model_menu')
  const permissionChrome = resolveComponentChrome(chatSlot, 'prompt_permission')
  const permissionMenuChrome = resolveComponentChrome(chatSlot, 'prompt_permission_menu')
  const zmodeChrome = resolveComponentChrome(chatSlot, 'prompt_zmode')
  const zmodeMenuChrome = resolveComponentChrome(chatSlot, 'prompt_zmode_menu')
  const contextMeterChrome = resolveComponentChrome(chatSlot, 'context_meter')
  const contextMeterMenuChrome = resolveComponentChrome(chatSlot, 'context_meter_menu')
  const sendButtonChrome = resolveComponentChrome(chatSlot, 'send_button')
  const inlineChipChrome = resolveComponentChrome(chatSlot, 'inline_chip')
  const menuPanelChrome = resolveComponentChrome(chatSlot, 'prompt_menu_panel')
  const effectiveModelMenuChrome = modelMenuChrome || menuPanelChrome
  const effectivePermissionMenuChrome = permissionMenuChrome || menuPanelChrome
  const effectiveZmodeMenuChrome = zmodeMenuChrome || menuPanelChrome
  const reasoningEffortChrome = resolveComponentChrome(chatSlot, 'chatcn_reasoning_effort')
  const composerCursorChrome = resolveComponentChrome(chatSlot, 'composer_cursor')
  const composerCursorStyle = chatSlot?.composer_cursor_style || 'skiper106_smooth'
  const composerCursorSpeed = chatSlot?.composer_cursor_speed || 'smooth'
  const composerInputAnimation = chatSlot?.composer_input_animation || 'skiper106_focus'
  const composerFocusStyle = chatSlot?.composer_focus_style || 'accent_border'
  const composerFocusColorCss = resolveComposerFocusColor(chatSlot)
  const composerFocusWidthPx = Math.max(
    1,
    Math.min(3, Number(chatSlot?.composer_focus_width_px ?? 1.5)),
  )
  const composerFocusIntensity = (chatSlot?.composer_focus_intensity || 'balanced') as
    | 'subtle'
    | 'balanced'
    | 'vivid'
  const composerFocusGlowScale =
    composerFocusIntensity === 'subtle' ? 0.6 : composerFocusIntensity === 'vivid' ? 1.55 : 1
  const autocompleteEnabled = chatSlot?.composer_autocomplete_enabled !== false
  const autocompleteStyle = (chatSlot?.composer_autocomplete_style || 'muted_ghost') as
    | 'muted_ghost'
    | 'italic_whisper'
    | 'accent_tint'
    | 'shimmer_hint'
    | 'underline_draft'
  const autocompleteOpacity = Number(chatSlot?.composer_autocomplete_opacity ?? 48)
  const autocompleteHint = (chatSlot?.composer_autocomplete_hint || 'tab_pill') as
    | 'tab_pill'
    | 'arrow_pill'
    | 'source_pill'
    | 'hidden'
  const autocompleteChrome = resolveComponentChrome(chatSlot, 'composer_autocomplete')

  // Zero-flicker local prefix slicing + debounced Tier-1 ZenkoSuggest + optional Tier-2 AI pause fetch
  useEffect(() => {
    const prev = prevValueRef.current
    prevValueRef.current = value

    if (!autocompleteEnabled || previewBackdrop || value.trim().length < 2) {
      if (ghostState.text) setGhostState({ text: '', source: 'history' })
      return
    }
    if (ghostDismissedFor === value) {
      return
    }
    if (ghostDismissedFor && ghostDismissedFor !== value) {
      setGhostDismissedFor('')
    }

    // If the user typed characters matching the start of our current ghost text, slice it synchronously!
    if (
      ghostState.text &&
      value.length > prev.length &&
      value.startsWith(prev)
    ) {
      const typedDelta = value.slice(prev.length)
      if (ghostState.text.toLowerCase().startsWith(typedDelta.toLowerCase())) {
        setGhostState((cur) => ({ ...cur, text: cur.text.slice(typedDelta.length) }))
      } else {
        setGhostState({ text: '', source: 'history' })
      }
    } else if (value !== prev) {
      setGhostState({ text: '', source: 'history' })
    }

    let cancelled = false
    const controller = new AbortController()
    let aiTimer: number | undefined

    const tier1Timer = window.setTimeout(() => {
      api<{
        completion: string
        source: string
        confidence: number
        engine_mode: string
      }>('/api/suggest', {
        method: 'POST',
        body: JSON.stringify({ prefix: value, allow_ai: false }),
        signal: controller.signal,
      })
        .then((res) => {
          if (cancelled) return
          if (res.completion) {
            setGhostState({ text: res.completion, source: res.source || 'history' })
          }
          const wantsAiPause =
            (res.engine_mode === 'hybrid' && (!res.completion || res.confidence < 0.58)) ||
            res.engine_mode === 'ai_only'
          if (wantsAiPause && value.trim().length >= 4) {
            aiTimer = window.setTimeout(() => {
              if (cancelled) return
              api<{ completion: string; source: string }>('/api/suggest', {
                method: 'POST',
                body: JSON.stringify({ prefix: value, allow_ai: true }),
                signal: controller.signal,
              })
                .then((aiRes) => {
                  if (!cancelled && aiRes.completion) {
                    setGhostState({ text: aiRes.completion, source: aiRes.source || 'fast_ai' })
                  }
                })
                .catch(() => {})
            }, 380)
          }
        })
        .catch(() => {})
    }, 50)

    return () => {
      cancelled = true
      window.clearTimeout(tier1Timer)
      if (aiTimer !== undefined) window.clearTimeout(aiTimer)
      controller.abort()
    }
  }, [autocompleteEnabled, previewBackdrop, value, ghostDismissedFor])

  const acceptGhostFull = useCallback(() => {
    if (!ghostState.text) return
    const next = `${value}${ghostState.text}`
    setGhostState({ text: '', source: 'history' })
    onChange(next)
  }, [ghostState.text, onChange, value])

  const acceptGhostWord = useCallback(() => {
    if (!ghostState.text) return
    // Consume leading whitespace + next word/path segment cleanly (Fish Shell / VS Code style)
    const match = ghostState.text.match(/^(\s*\S+)/)
    const chunk = match ? match[1] : ghostState.text
    const remainder = ghostState.text.slice(chunk.length)
    setGhostState((cur) => ({ ...cur, text: remainder }))
    onChange(`${value}${chunk}`)
  }, [ghostState.text, onChange, value])

  const dismissGhost = useCallback(() => {
    setGhostDismissedFor(value)
    setGhostState({ text: '', source: 'history' })
  }, [value])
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
  const menuAnim =
    menuOpenAnimation ||
    (typeof document !== 'undefined' ? document.documentElement.dataset.menuOpenAnim : undefined) ||
    chatSlot?.composer_menu_animation ||
    'transitions_dropdown'
  const menuDensity = (chatSlot?.composer_menu_density || 'compact') as 'compact' | 'comfortable'
  const showAttach = chatSlot?.chatcn_show_attach_button !== false
  const attachVariant = chatSlot?.prompt_attach_variant || 'ghost_icon'
  const attachVariantCls = PROMPT_ATTACH_VARIANT_CLASS[attachVariant] || ''
  const attachIconKey = chatSlot?.prompt_attach_icon || 'paperclip'
  const AttachIcon = ATTACH_TRIGGER_ICONS[attachIconKey] || Paperclip
  const sendButtonIcon = (chatSlot?.chatcn_send_button_icon || 'arrow_up') as
    | 'arrow_up'
    | 'send_plane'
    | 'corner_return'
    | 'chevron_up'
    | 'sparkles'
    | 'bolt'
  const modelEffortDisplay = (composerStyle.model_picker_effort_display || 'hidden') as
    | 'hidden'
    | 'icon_only'
    | 'icon_and_label'
  const permissionVariant = chatSlot?.prompt_permission_variant || 'chatcn_dropdown'
  const permissionVariantCls = PROMPT_PERMISSION_VARIANT_CLASS[permissionVariant] || ''
  const showModelPicker = chatSlot?.chatcn_show_model_picker !== false
  const showPermission = chatSlot?.chatcn_show_permission_mode !== false
  const showZMode = chatSlot?.chatcn_show_zmode !== false
  const showContextMeter = chatSlot?.chatcn_show_context_meter !== false
  const showVoiceMic = chatSlot?.chatcn_show_voice_mic !== false
  const voiceMicVariant = chatSlot?.prompt_voice_mic_variant || 'ghost_icon'
  const voiceMicChrome = resolveComponentChrome(chatSlot, 'prompt_voice_mic')
  const latestValueRef = useRef(value)
  latestValueRef.current = value
  const voiceRecorder = useVoiceRecorder({
    disabled: !showVoiceMic,
    enableReview: voiceVariantEnablesReview(voiceMicVariant),
    onNotify,
    onTranscript: (spoken, autoSend) => {
      const current = latestValueRef.current
      const next = current.trim() ? `${current.trimEnd()} ${spoken}` : spoken
      onChange(next)
      if (autoSend) {
        window.setTimeout(() => onSend(), 40)
      }
    },
  })
  const showVoiceDeck =
    showVoiceMic &&
    isComposerDeckVoiceVariant(voiceMicVariant) &&
    (voiceRecorder.phase === 'recording' ||
      voiceRecorder.phase === 'paused' ||
      voiceRecorder.phase === 'review' ||
      voiceRecorder.phase === 'transcribing')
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
    ? value.trim().length > 0 || stagedAttachments.length > 0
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
        'pointer-events-none w-full bg-transparent relative',
        compactWrapper
          ? previewBackdrop
            ? 'px-3 pb-7 pt-9'
            : 'px-0 py-0'
          : 'px-5 pb-4 pt-2 sm:px-14 md:px-16',
      )}
    >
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
                <PromptInputSubmit shape={sendShape} sendIcon={sendButtonIcon} className={sendButtonChrome} />
              </LibrariesMetalFx>
            ) : (
              <PromptInputSubmit shape={sendShape} sendIcon={sendButtonIcon} className={sendButtonChrome} />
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
            if (value.trim() || stagedAttachments.length > 0) onSend()
          }}
          onStop={onStop}
          onFiles={(files, source) => void handleIncomingFiles(files, source)}
          onFilesRejected={(rejections) => {
            if (rejections[0]) {
              onNotify?.(
                `${rejections[0].file.name}: ${rejections[0].reason.replace('-', ' ')}`,
                'error',
              )
            }
          }}
          maxFiles={COMPOSER_MAX_ATTACHMENTS}
          maxFileSize={COMPOSER_MAX_FILE_BYTES}
          hasContent={stagedAttachments.length > 0}
          dropLabel="Drop images, docs, or code files"
          dropHint="Also supports Ctrl+V paste & workspace folder search"
          status={promptStatus}
          variant={composerVariant}
          suppressDefaultSurface={Boolean(customShellClass)}
          suppressDefaultFocusRing={true}
          clearOnSubmit={false}
          className={cn(
            customShellClass,
            isFabricKitMinimal && 'relative min-h-[96px]',
            loaderActive && composerLoaderStyle === 'boardui_composer_loader' && 'bg-transparent shadow-none',
            promptInputChrome,
          )}
          style={
            {
              '--zenko-composer-focus-color': composerFocusColorCss,
              '--zenko-composer-focus-w': `${composerFocusWidthPx}px`,
              '--zenko-composer-focus-glow-scale': String(composerFocusGlowScale),
            } as CSSProperties
          }
          data-composer-variant={rawComposerVariant}
          data-composer-shadow={showBackdropShadow ? backdropSpec.shadowVariant : undefined}
          data-composer-focus={composerInputAnimation}
          data-composer-focus-style={composerFocusStyle}
          data-composer-focus-color={chatSlot?.composer_focus_color || 'theme_accent'}
          data-composer-focus-intensity={composerFocusIntensity}
          data-preview-focused={previewFocused ? 'true' : undefined}
        >
          <input
            ref={filePickerRef}
            type="file"
            multiple
            accept="image/*,.pdf,.txt,.md,.markdown,.json,.csv,.tsv,.xml,.yml,.yaml,.toml,.rs,.ts,.tsx,.js,.jsx,.py,.go,.java,.c,.cpp,.h,.html,.css,.sql,.sh,.doc,.docx,.xlsx,.zip"
            tabIndex={-1}
            aria-hidden="true"
            className="hidden"
            onChange={(e) => {
              const picked = Array.from(e.target.files ?? [])
              if (picked.length > 0) void handleIncomingFiles(picked, 'picker')
              e.target.value = ''
            }}
          />
          <input
            ref={(el) => {
              folderPickerRef.current = el
              if (el) {
                el.setAttribute('webkitdirectory', '')
                el.setAttribute('directory', '')
              }
            }}
            type="file"
            multiple
            tabIndex={-1}
            aria-hidden="true"
            className="hidden"
            onChange={(e) => {
              const picked = Array.from(e.target.files ?? [])
              if (picked.length > 0) void handleIncomingFiles(picked, 'folder')
              e.target.value = ''
            }}
          />

          {stagedAttachments.length > 0 ? (
            <PromptInputAttachments className="px-3 pt-3 pb-0.5">
              <ComposerAttachmentsStrip
                items={stagedAttachments}
                variant={attachmentsVariant}
                showSize={attachmentsShowSize}
                itemChromeClass={attachmentsChrome}
                onRemove={handleRemoveAttachment}
                onAdd={() => setAttachOpen(true)}
              />
            </PromptInputAttachments>
          ) : null}

          {showVoiceDeck && isComposerDeckVoiceVariant(voiceMicVariant) ? (
            <VoiceComposerDeck
              variant={voiceMicVariant}
              recorder={voiceRecorder}
              chromeClassName={voiceMicChrome}
            />
          ) : (
            <PromptInputTextarea
              placeholder={placeholder}
              cursorStyle={composerCursorStyle}
              cursorSpeed={composerCursorSpeed}
              inputAnimation={composerInputAnimation}
              cursorWrapperClassName={cn(composerCursorChrome, isFabricKitMinimal && 'pr-9 pb-7')}
              ghostText={autocompleteEnabled ? ghostState.text : ''}
              ghostSource={ghostState.source}
              ghostStyle={autocompleteStyle}
              ghostOpacity={autocompleteOpacity}
              ghostHintBadge={autocompleteHint}
              ghostBadgeChrome={autocompleteChrome}
              onAcceptGhostFull={acceptGhostFull}
              onAcceptGhostWord={acceptGhostWord}
              onDismissGhost={dismissGhost}
            />
          )}

          {composerVariant === 'minimal' ? (
            submitButtonNode
          ) : isFabricKitMinimal ? (
            <div
              data-slot="fabrickit-corner-dock"
              className="absolute right-2.5 bottom-2 z-20 flex items-center gap-1"
            >
              {isRunning ? (
                <Tooltip content="Stop generating">
                  <button
                    type="button"
                    aria-label="Stop generating"
                    onClick={onStop}
                    className="inline-flex size-6 cursor-pointer items-center justify-center rounded-full border border-[var(--border)] bg-[var(--card)]/90 text-[var(--accent)] transition-colors hover:border-[var(--accent)]/60 hover:bg-[var(--card)]"
                  >
                    <Square className="size-2.5 fill-current" />
                  </button>
                </Tooltip>
              ) : null}
              <Popover
                open={moreOpen}
                onOpenChange={(next) => {
                  setMoreOpen(next)
                  if (!next) setMoreSubmenu('root')
                  if (next) {
                    setModelOpen(false)
                    setAttachOpen(false)
                    setConciseOpen(false)
                  }
                }}
              >
                <Tooltip content="Composer controls (Model, Attach, Voice, Permission, ZMode, Context)">
                  <PopoverTrigger asChild>
                    <button
                      type="button"
                      aria-label="More composer controls"
                      data-slot="fabrickit-more-trigger"
                      data-corner-grip="true"
                      className="inline-flex size-6 cursor-pointer items-center justify-center rounded-md text-[var(--muted)]/65 transition-colors hover:bg-[var(--card)]/70 hover:text-[var(--fg)] data-[state=open]:text-[var(--accent)]"
                    >
                      <svg
                        width="14"
                        height="14"
                        viewBox="0 0 14 14"
                        fill="currentColor"
                        aria-hidden="true"
                      >
                        <circle cx="10.8" cy="4.2" r="1.45" />
                        <circle cx="5.2" cy="10.2" r="1.45" />
                        <circle cx="10.8" cy="10.2" r="1.45" />
                      </svg>
                    </button>
                  </PopoverTrigger>
                </Tooltip>
                <PopoverContent
                  side="top"
                  align="end"
                  sideOffset={10}
                  data-slot="fabrickit-more-menu"
                  data-composer-menu-anim={menuAnim}
                  className={cn(
                    'w-76 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[var(--fg)] shadow-chatcn-lg',
                    menuPanelChrome,
                  )}
                >
                  {moreSubmenu === 'root' ? (
                    <div className="flex flex-col gap-0.5" data-slot="fabrickit-more-root">
                      <div className="flex items-center justify-between px-2 py-1">
                        <span className="font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                          Composer Controls
                        </span>
                        <span className="font-mono text-[10px] text-[var(--muted)]/70">
                          Enter to send
                        </span>
                      </div>

                      {showModelPicker ? (
                        <button
                          type="button"
                          data-slot="fabrickit-more-item-model"
                          onClick={() => setMoreSubmenu('model')}
                          className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                        >
                          <span className="flex min-w-0 items-center gap-2">
                            <Cpu className="size-3.5 shrink-0 text-[var(--accent)]" />
                            <span className="font-medium text-[var(--fg)]">Model</span>
                          </span>
                          <span className="flex max-w-[140px] shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                            <span className="truncate">{activeModel || 'Select model'}</span>
                            <ChevronRight className="size-3.5 shrink-0" />
                          </span>
                        </button>
                      ) : null}

                      {showAttach ? (
                        <button
                          type="button"
                          data-slot="fabrickit-more-item-attach"
                          onClick={() => setMoreSubmenu('attach')}
                          className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                        >
                          <span className="flex min-w-0 items-center gap-2">
                            <Paperclip className="size-3.5 shrink-0 text-[var(--accent)]" />
                            <span className="font-medium text-[var(--fg)]">Attach & Workspace</span>
                          </span>
                          <span className="flex shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                            <span>{stagedAttachments.length > 0 ? `${stagedAttachments.length} staged` : 'Files'}</span>
                            <ChevronRight className="size-3.5" />
                          </span>
                        </button>
                      ) : null}

                      {showVoiceMic ? (
                        <button
                          type="button"
                          data-slot="fabrickit-more-item-voice"
                          onClick={() => {
                            voiceRecorder.toggle()
                            setMoreOpen(false)
                          }}
                          className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                        >
                          <span className="flex min-w-0 items-center gap-2">
                            <Mic
                              className={cn(
                                'size-3.5 shrink-0',
                                voiceRecorder.phase === 'recording'
                                  ? 'animate-pulse text-[var(--destructive)]'
                                  : 'text-[var(--accent)]',
                              )}
                            />
                            <span className="font-medium text-[var(--fg)]">
                              {voiceRecorder.phase === 'recording' ? 'Stop Voice Input' : 'Voice Dictation'}
                            </span>
                          </span>
                          <span className="font-mono text-[11px] text-[var(--muted)]">
                            {voiceRecorder.phase === 'recording' ? 'Live' : 'Mic'}
                          </span>
                        </button>
                      ) : null}

                      {showPermission ? (() => {
                        const activePerm =
                          ZENKO_PERMISSION_MODES.find((m) => m.id === permissionMode) ||
                          ZENKO_PERMISSION_MODES[0]
                        return (
                          <button
                            type="button"
                            data-slot="fabrickit-more-item-permission"
                            onClick={() => setMoreSubmenu('permission')}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <span className="text-[var(--accent)]">{activePerm.icon}</span>
                              <span className="font-medium text-[var(--fg)]">Permission Mode</span>
                            </span>
                            <span className="flex shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                              <span>{activePerm.label}</span>
                              <ChevronRight className="size-3.5" />
                            </span>
                          </button>
                        )
                      })() : null}

                      {showZMode ? (() => {
                        const activeZm = zmodes.find((z) => z.id === zmode)
                        return (
                          <button
                            type="button"
                            data-slot="fabrickit-more-item-zmode"
                            onClick={() => setMoreSubmenu('zmode')}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <Zap className="size-3.5 text-[var(--accent)]" />
                              <span className="font-medium text-[var(--fg)]">ZMode</span>
                            </span>
                            <span className="flex shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                              <span>{activeZm?.label || zmode}</span>
                              <ChevronRight className="size-3.5" />
                            </span>
                          </button>
                        )
                      })() : null}

                      {showContextMeter ? (() => {
                        const pct =
                          contextLimit > 0
                            ? Math.min(100, Math.round((activeContextTokens / contextLimit) * 1000) / 10)
                            : 0
                        return (
                          <button
                            type="button"
                            data-slot="fabrickit-more-item-context"
                            onClick={() => setMoreSubmenu('context')}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors hover:bg-[var(--card)]"
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <Gauge className="size-3.5 text-[var(--accent)]" />
                              <span className="font-medium text-[var(--fg)]">Context Meter</span>
                            </span>
                            <span className="flex shrink-0 items-center gap-1.5 font-mono text-[11px] tabular-nums text-[var(--muted)]">
                              <span>{pct.toFixed(1)}%</span>
                              <ChevronRight className="size-3.5" />
                            </span>
                          </button>
                        )
                      })() : null}

                      <div className="mt-1 border-t border-[var(--border)]/65 pt-1.5">
                        {isRunning ? (
                          <button
                            type="button"
                            onClick={() => {
                              onStop()
                              setMoreOpen(false)
                            }}
                            className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-lg bg-[var(--destructive)]/15 px-3 py-1.5 text-[12px] font-medium text-[var(--destructive)] transition-colors hover:bg-[var(--destructive)]/25"
                          >
                            <Square className="size-3 fill-current" />
                            <span>Stop Run</span>
                          </button>
                        ) : (
                          <button
                            type="button"
                            disabled={!value.trim() && stagedAttachments.length === 0}
                            onClick={() => {
                              if (value.trim() || stagedAttachments.length > 0) {
                                onSend()
                                setMoreOpen(false)
                              }
                            }}
                            className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
                          >
                            <ArrowUp className="size-3.5" />
                            <span>Send Message</span>
                          </button>
                        )}
                      </div>
                    </div>
                  ) : moreSubmenu === 'model' ? (
                    <div className="flex flex-col gap-1" data-slot="fabrickit-more-sub-model">
                      <button
                        type="button"
                        onClick={() => setMoreSubmenu('root')}
                        className="flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                      >
                        <ChevronLeft className="size-3.5" />
                        <span>Model & Reasoning Effort</span>
                      </button>
                      <div className="max-h-48 space-y-0.5 overflow-y-auto pr-0.5">
                        {models.map((m) => {
                          const selected = m.id === activeModel
                          return (
                            <button
                              key={m.id}
                              type="button"
                              onClick={() => {
                                onSelectProviderModel(m.source || activeProvider, m.id)
                                setMoreOpen(false)
                                setMoreSubmenu('root')
                              }}
                              className={cn(
                                'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] transition-colors',
                                selected
                                  ? 'bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                                  : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
                              )}
                            >
                              <span className="truncate font-mono text-[11.5px]">{m.name || m.id}</span>
                              {selected ? <Check className="size-3.5 shrink-0 text-[var(--accent)]" /> : null}
                            </button>
                          )
                        })}
                      </div>
                      {thinkingLevels.length > 0 && onSelectThinkingEffort ? (
                        <div className="mt-1 border-t border-[var(--border)]/65 pt-1.5">
                          <div className="mb-1 px-2 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                            Reasoning Effort
                          </div>
                          <div className="flex flex-wrap gap-1 px-1.5">
                            {thinkingLevels.map((lvl) => {
                              const active = (thinkingEffort || 'auto') === lvl.id
                              return (
                                <button
                                  key={lvl.id}
                                  type="button"
                                  onClick={() => onSelectThinkingEffort(lvl.id as ReasoningEffort)}
                                  className={cn(
                                    'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                                    active
                                      ? 'border-[var(--accent)] bg-[var(--accent)]/14 text-[var(--accent)]'
                                      : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
                                  )}
                                >
                                  {lvl.label}
                                </button>
                              )
                            })}
                          </div>
                        </div>
                      ) : null}
                    </div>
                  ) : moreSubmenu === 'attach' ? (
                    <div className="flex flex-col gap-1.5" data-slot="fabrickit-more-sub-attach">
                      <button
                        type="button"
                        onClick={() => setMoreSubmenu('root')}
                        className="flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                      >
                        <ChevronLeft className="size-3.5" />
                        <span>Attach Files & Workspace</span>
                      </button>
                      <div className="grid grid-cols-2 gap-1.5 px-1">
                        <button
                          type="button"
                          onClick={() => {
                            setMoreOpen(false)
                            filePickerRef.current?.click()
                          }}
                          className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/50"
                        >
                          <Upload className="size-3.5 text-[var(--accent)]" />
                          <span>Upload files</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setMoreOpen(false)
                            folderPickerRef.current?.click()
                          }}
                          className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/50"
                        >
                          <FolderPlus className="size-3.5 text-[var(--accent)]" />
                          <span>Upload folder</span>
                        </button>
                      </div>
                      <div className="relative px-1">
                        <Search className="pointer-events-none absolute left-3.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--muted)]" />
                        <input
                          type="text"
                          value={wsQuery}
                          onChange={(e) => setWsQuery(e.target.value)}
                          placeholder="Search workspace files…"
                          aria-label="Search workspace files"
                          className="w-full rounded-chatcn-sm border border-[var(--border)] bg-[var(--bg)] py-1.5 pl-8 pr-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]/60"
                        />
                      </div>
                      <div className="max-h-36 space-y-0.5 overflow-y-auto px-1">
                        {wsResults.slice(0, 8).map((hit) => (
                          <button
                            key={hit.path}
                            type="button"
                            onClick={() => {
                              handleAttachWorkspaceHit(hit)
                              setMoreOpen(false)
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1 text-left font-mono text-[11px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
                          >
                            {hit.is_dir ? (
                              <FolderOpen className="size-3 shrink-0 text-[var(--accent)]" />
                            ) : (
                              <FileCode2 className="size-3 shrink-0 text-[var(--muted)]" />
                            )}
                            <span className="truncate">{hit.path}</span>
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : moreSubmenu === 'permission' ? (
                    <div className="flex flex-col gap-0.5" data-slot="fabrickit-more-sub-permission">
                      <button
                        type="button"
                        onClick={() => setMoreSubmenu('root')}
                        className="mb-1 flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                      >
                        <ChevronLeft className="size-3.5" />
                        <span>Permission Mode</span>
                      </button>
                      {ZENKO_PERMISSION_MODES.map((m) => {
                        const selected = m.id === permissionMode
                        return (
                          <button
                            key={m.id}
                            type="button"
                            onClick={() => {
                              onChangePermission(m.id as ZenkoPermissionMode)
                              setMoreOpen(false)
                              setMoreSubmenu('root')
                            }}
                            className={cn(
                              'flex w-full cursor-pointer items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
                              selected
                                ? 'bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                                : 'hover:bg-[var(--card)]',
                            )}
                          >
                            <span className="flex min-w-0 items-start gap-2">
                              <span className={cn('mt-0.5 shrink-0', selected ? 'text-[var(--accent)]' : 'text-[var(--muted)]')}>
                                {m.icon}
                              </span>
                              <span className="min-w-0">
                                <span className="block text-[12px] font-medium text-[var(--fg)]">{m.label}</span>
                                <span className="block text-[10.5px] leading-snug text-[var(--muted)]">{m.description}</span>
                              </span>
                            </span>
                            {selected ? <Check className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" /> : null}
                          </button>
                        )
                      })}
                    </div>
                  ) : moreSubmenu === 'zmode' ? (
                    <div className="flex flex-col gap-0.5" data-slot="fabrickit-more-sub-zmode">
                      <button
                        type="button"
                        onClick={() => setMoreSubmenu('root')}
                        className="mb-1 flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                      >
                        <ChevronLeft className="size-3.5" />
                        <span>ZMode</span>
                      </button>
                      {(zmodes.length > 0
                        ? zmodes
                        : [
                            { id: 'fast' as ZMode, label: 'Fast', tagline: 'Minimal tokens, fast replies' },
                            { id: 'balanced' as ZMode, label: 'Balanced', tagline: 'Default quality & speed' },
                            { id: 'deep' as ZMode, label: 'Deep', tagline: 'Extended reasoning & thorough checks' },
                          ]
                      ).map((zm) => {
                        const selected = zm.id === zmode
                        return (
                          <button
                            key={zm.id}
                            type="button"
                            onClick={() => {
                              onSelectZMode?.(zm.id)
                              setMoreOpen(false)
                              setMoreSubmenu('root')
                            }}
                            className={cn(
                              'flex w-full cursor-pointer items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
                              selected
                                ? 'bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                                : 'hover:bg-[var(--card)]',
                            )}
                          >
                            <span className="min-w-0">
                              <span className="block text-[12px] font-medium text-[var(--fg)]">{zm.label}</span>
                              {'tagline' in zm && zm.tagline ? (
                                <span className="block text-[10.5px] leading-snug text-[var(--muted)]">{zm.tagline}</span>
                              ) : null}
                            </span>
                            {selected ? <Check className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" /> : null}
                          </button>
                        )
                      })}
                    </div>
                  ) : (
                    <div className="flex flex-col gap-1" data-slot="fabrickit-more-sub-context">
                      <button
                        type="button"
                        onClick={() => setMoreSubmenu('root')}
                        className="flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                      >
                        <ChevronLeft className="size-3.5" />
                        <span>Context Window</span>
                      </button>
                      <ContextMeterMenuContent
                        used={activeContextTokens}
                        limit={contextLimit}
                        segments={meterSegmentsList}
                        model={activeModel}
                        menuStyle={contextMeterMenuStyle}
                      />
                    </div>
                  )}
                </PopoverContent>
              </Popover>
            </div>
          ) : (
            <PromptInputToolbar>
              <PromptInputTools className="flex-wrap">
                {showAttach ? (
                  <Popover open={attachOpen} onOpenChange={setAttachOpen}>
                    <Tooltip content="Attach files, search folders, or paste (Ctrl+V)">
                      <PopoverTrigger asChild>
                        <PromptInputButton
                          aria-label="Attach files or search workspace folders"
                          data-attach-variant={attachVariant}
                          data-attach-icon={attachIconKey}
                          className={cn(attachVariantCls, attachChrome)}
                        >
                          <AttachIcon className="size-4" />
                        </PromptInputButton>
                      </PopoverTrigger>
                    </Tooltip>
                    <PopoverContent
                      side="top"
                      align="start"
                      data-composer-menu-anim={menuAnim}
                      className={cn('w-80 p-2', menuPanelChrome)}
                    >
                      {/* Row 1: OS File & Folder Upload Triggers */}
                      <div className="grid grid-cols-2 gap-1.5 pb-2">
                        <button
                          type="button"
                          onClick={() => {
                            setAttachOpen(false)
                            filePickerRef.current?.click()
                          }}
                          className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:bg-[var(--card)]"
                        >
                          <Upload className="size-3.5 text-[var(--accent)]" />
                          <span>Upload files</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setAttachOpen(false)
                            folderPickerRef.current?.click()
                          }}
                          className="flex cursor-pointer items-center justify-center gap-1.5 rounded-chatcn-sm border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:bg-[var(--card)]"
                        >
                          <FolderPlus className="size-3.5 text-[var(--accent)]" />
                          <span>Upload folder</span>
                        </button>
                      </div>

                      {/* Row 2: Live Workspace Files & Folders Search */}
                      <div className="border-t border-[var(--border)]/70 pt-2 pb-1.5">
                        <div className="mb-1.5 flex items-center justify-between gap-2 px-0.5">
                          <span className="inline-flex items-center gap-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                            <FolderSearch className="size-3 text-[var(--accent)]" />
                            <span>Search workspace</span>
                          </span>
                          <div className="flex items-center gap-0.5">
                            {(['all', 'files', 'dirs'] as const).map((k) => (
                              <button
                                key={k}
                                type="button"
                                onClick={() => setWsKind(k)}
                                className={cn(
                                  'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors',
                                  wsKind === k
                                    ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                                )}
                              >
                                {k === 'all' ? 'All' : k === 'files' ? 'Files' : 'Folders'}
                              </button>
                            ))}
                          </div>
                        </div>
                        <div className="relative mb-1.5">
                          <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-[var(--muted)]" />
                          <input
                            type="text"
                            value={wsQuery}
                            onChange={(e) => setWsQuery(e.target.value)}
                            placeholder="Filter files or folders…"
                            aria-label="Search workspace files and folders"
                            className="w-full rounded-chatcn-sm border border-[var(--border)] bg-[var(--bg)] py-1.5 pl-8 pr-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]/60"
                          />
                        </div>
                        <div className="max-h-40 space-y-0.5 overflow-y-auto pr-0.5">
                          {wsLoading ? (
                            <div className="flex items-center justify-center gap-1.5 py-3 text-[11.5px] text-[var(--muted)]">
                              <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                              <span>Scanning workspace…</span>
                            </div>
                          ) : wsResults.length === 0 ? (
                            <div className="py-2.5 text-center text-[11.5px] text-[var(--muted)]">
                              No matching files or folders
                            </div>
                          ) : (
                            wsResults.map((hit) => {
                              const already = stagedAttachments.some(
                                (a) => a.workspace_path === hit.path,
                              )
                              return (
                                <button
                                  key={hit.path}
                                  type="button"
                                  onClick={() => handleAttachWorkspaceHit(hit)}
                                  className={cn(
                                    'flex w-full cursor-pointer items-center gap-2 rounded-chatcn-sm px-2 text-left transition-colors hover:bg-chatcn-fill-hover',
                                    menuDensity === 'comfortable' ? 'py-1.5' : 'py-1',
                                    already && 'opacity-55',
                                  )}
                                >
                                  {hit.is_dir ? (
                                    <FolderOpen className="size-3.5 shrink-0 text-[var(--accent)]" />
                                  ) : hit.ext ? (
                                    <FileCode2 className="size-3.5 shrink-0 text-[var(--muted)]" />
                                  ) : (
                                    <FileText className="size-3.5 shrink-0 text-[var(--muted)]" />
                                  )}
                                  <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--fg)]">
                                    {hit.path}
                                    {hit.is_dir ? '/' : ''}
                                  </span>
                                  {!hit.is_dir && hit.size_bytes > 0 ? (
                                    <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
                                      {formatAttachmentBytes(hit.size_bytes)}
                                    </span>
                                  ) : null}
                                </button>
                              )
                            })
                          )}
                        </div>
                      </div>

                      {/* Row 3: Quick @context Mentions */}
                      <div className="border-t border-[var(--border)]/70 pt-1.5">
                        <div className="mb-1 flex items-center justify-between px-0.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                          <span>Context references</span>
                          <span>Ctrl+V to paste</span>
                        </div>
                        <div className="flex flex-wrap gap-1">
                          {CONTEXT_MENTION_ITEMS.map((item) => {
                            const Icon = item.icon
                            return (
                              <Tooltip key={item.id} content={item.hint}>
                                <button
                                  type="button"
                                  onClick={() => {
                                    onChange(
                                      value && !value.endsWith(' ')
                                        ? `${value} ${item.insert}`
                                        : `${value}${item.insert}`,
                                    )
                                    setAttachOpen(false)
                                  }}
                                  className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--accent)]"
                                >
                                  <Icon className="size-3 text-[var(--muted)]" />
                                  <span>{item.label}</span>
                                </button>
                              </Tooltip>
                            )
                          })}
                        </div>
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
                    effortDisplay={modelEffortDisplay}
                    pillClass={modelPickerChrome}
                    showThinkingControl={true}
                    thinkingSelectorStyle={thinkingSelectorStyle}
                    reasoningEffortChrome={reasoningEffortChrome}
                    menuPanelClassName={effectiveModelMenuChrome}
                    menuAnimation={menuAnim}
                    menuDensity={menuDensity}
                    thinkingLevels={thinkingLevels}
                    thinkingEffort={thinkingEffort}
                    onSelectThinkingEffort={onSelectThinkingEffort}
                  />
                ) : null}

                {!isFabricKitMinimal && showPermission ? (
                  <PermissionMode
                    modes={ZENKO_PERMISSION_MODES}
                    value={permissionMode}
                    onValueChange={(next) => onChangePermission(next as ZenkoPermissionMode)}
                    side="top"
                    className={cn(permissionVariantCls, permissionChrome)}
                    menuPanelClassName={effectivePermissionMenuChrome}
                    menuAnimation={menuAnim}
                    menuDensity={menuDensity}
                  />
                ) : null}

                {!isFabricKitMinimal && showZMode ? (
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
                    menuPanelClassName={effectiveZmodeMenuChrome}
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
                {!isFabricKitMinimal && showContextMeter ? (
                  <ContextMeterControl
                    used={activeContextTokens}
                    limit={contextLimit}
                    segments={meterSegmentsList}
                    model={activeModel}
                    triggerVariant={contextMeterVariant}
                    menuStyle={contextMeterMenuStyle}
                    menuAnimation={menuAnim}
                    side="top"
                    triggerClassName={contextMeterChrome}
                    menuClassName={contextMeterMenuChrome}
                  />
                ) : null}
                {showVoiceMic ? (
                  <VoiceMicButton
                    variant={voiceMicVariant}
                    recorder={voiceRecorder}
                    className={voiceMicChrome}
                  />
                ) : null}
                {submitButtonNode}
              </PromptInputActions>
            </PromptInputToolbar>
          )}
        </PromptInput>
          )

          const showTodoDrawer =
            chatSlot?.chatcn_show_todo_list !== false && sessionTasks.length > 0
          const shellRadiusPx = resolveComposerShellRadiusPx(
            rawComposerVariant,
            chatSlot?.component_chrome?.prompt_input,
          )
          const haloFeatherMask =
            'linear-gradient(to right, transparent 0%, rgba(0,0,0,0.44) 14px, #000 34px, #000 calc(100% - 34px), rgba(0,0,0,0.44) calc(100% - 14px), transparent 100%), linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.44) 16px, #000 44px, #000 calc(100% - 22px), rgba(0,0,0,0.44) calc(100% - 8px), transparent 100%)'
          const haloShadowMask =
            'linear-gradient(to right, transparent 0%, rgba(0,0,0,0.5) 12px, #000 28px, #000 calc(100% - 28px), rgba(0,0,0,0.5) calc(100% - 12px), transparent 100%), linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.5) 12px, #000 30px, #000 calc(100% - 18px), rgba(0,0,0,0.5) calc(100% - 8px), transparent 100%)'
          const avgVeilPct = Math.round((backdropSpec.topFadePct + backdropSpec.botFadePct) / 2)
          return (
            <div className="relative flex w-full min-w-0 flex-col">
              {/* Seamless 360° corner-to-corner feathered blur + veil + ambient shadow halo directly sampling scrolling chat text */}
              {showBackdropVeil || showBackdropShadow ? (
                <div
                  aria-hidden="true"
                  data-slot="composer-floating-backdrop"
                  data-backdrop-style={rawBackdropStyle}
                  data-blur-px={backdropBlurPx}
                  data-corners-covered="true"
                  className="pointer-events-none absolute inset-0 z-0"
                >
                  {/* Continuous 360° rounded outer backdrop-blur wrapping all 4 edges AND all 4 corners with zero seams */}
                  {showBackdropVeil && backdropBlurPx > 0 ? (
                    <>
                      <div
                        data-slot="composer-halo-blur"
                        data-corners-covered="true"
                        className="pointer-events-none absolute -top-11 -bottom-6 -left-8 -right-8"
                        style={{
                          borderRadius: `${shellRadiusPx + 28}px`,
                          backdropFilter: `blur(${backdropBlurPx}px)`,
                          WebkitBackdropFilter: `blur(${backdropBlurPx}px)`,
                          maskImage: haloFeatherMask,
                          WebkitMaskImage: haloFeatherMask,
                          maskComposite: 'intersect',
                          WebkitMaskComposite: 'source-in',
                        }}
                      />
                      {/* Semantic edge-zone anchors covered by unified 360° halo (zero duplicate blur pass) */}
                      <span data-slot="composer-edge-blur-top" data-covered-by="composer-halo-blur" className="pointer-events-none absolute inset-x-0 -top-11 h-12" />
                      <span data-slot="composer-edge-blur-bottom" data-covered-by="composer-halo-blur" className="pointer-events-none absolute inset-x-0 -bottom-6 h-7" />
                      <span data-slot="composer-edge-blur-left" data-covered-by="composer-halo-blur" className="pointer-events-none absolute -left-8 inset-y-0 w-9" />
                      <span data-slot="composer-edge-blur-right" data-covered-by="composer-halo-blur" className="pointer-events-none absolute -right-8 inset-y-0 w-9" />
                    </>
                  ) : null}

                  {/* Continuous 360° rounded theme-bg veil wrapping all 4 edges AND all 4 corners */}
                  {showBackdropVeil && (backdropSpec.topFadePct > 0 || backdropSpec.botFadePct > 0) ? (
                    <div
                      data-slot="composer-halo-veil"
                      data-corners-covered="true"
                      className="pointer-events-none absolute -top-11 -bottom-6 -left-8 -right-8"
                      style={{
                        borderRadius: `${shellRadiusPx + 28}px`,
                        background: `linear-gradient(to bottom, color-mix(in srgb, var(--bg) ${backdropSpec.topFadePct}%, transparent) 0%, color-mix(in srgb, var(--bg) ${avgVeilPct}%, transparent) 54%, color-mix(in srgb, var(--bg) ${backdropSpec.botFadePct}%, transparent) 100%)`,
                        maskImage: haloFeatherMask,
                        WebkitMaskImage: haloFeatherMask,
                        maskComposite: 'intersect',
                        WebkitMaskComposite: 'source-in',
                      }}
                    />
                  ) : null}

                  {/* Continuous 360° rounded ambient shadow halo + corner-feathered directional reinforcement */}
                  {showBackdropShadow ? (
                    <>
                      <div
                        data-slot="composer-halo-shadow"
                        data-corners-covered="true"
                        data-shadow-variant={backdropSpec.shadowVariant}
                        className="zenko-composer-halo-shadow pointer-events-none absolute -top-8 -bottom-6 -left-7 -right-7"
                        style={{
                          borderRadius: `${shellRadiusPx + 24}px`,
                          maskImage: haloShadowMask,
                          WebkitMaskImage: haloShadowMask,
                          maskComposite: 'intersect',
                          WebkitMaskComposite: 'source-in',
                        }}
                      />
                      <div
                        className="zenko-composer-edge-top pointer-events-none absolute inset-x-0 -top-7 h-8"
                        data-shadow-variant={backdropSpec.shadowVariant}
                      />
                      <div
                        className="zenko-composer-edge-bottom pointer-events-none absolute inset-x-0 -bottom-5 h-6"
                        data-shadow-variant={backdropSpec.shadowVariant}
                      />
                      <div
                        className="zenko-composer-edge-left pointer-events-none absolute -left-6 inset-y-0 w-7"
                        data-shadow-variant={backdropSpec.shadowVariant}
                      />
                      <div
                        className="zenko-composer-edge-right pointer-events-none absolute -right-6 inset-y-0 w-7"
                        data-shadow-variant={backdropSpec.shadowVariant}
                      />
                    </>
                  ) : null}
                </div>
              ) : null}
              <div className="relative z-10 flex w-full min-w-0 flex-col">
                {showTodoDrawer ? (
                  <ComposerTodoDrawer tasks={sessionTasks} chatSlot={chatSlot} />
                ) : null}
                <div
                  data-slot="composer-elevation-shell"
                  data-composer-shadow={showBackdropShadow ? backdropSpec.shadowVariant : undefined}
                  style={{ borderRadius: `${shellRadiusPx}px` }}
                  className={cn(
                    'w-full min-w-0 bg-transparent',
                    showBackdropShadow && 'zenko-composer-float-shadow',
                  )}
                >
                  <ComposerFocusFrame
                    chatSlot={chatSlot}
                    rawComposerVariant={rawComposerVariant}
                    previewFocused={previewFocused}
                  >
                    <ComposerRimLoader
                      chatSlot={chatSlot}
                      active={loaderActive}
                      themeMode={themeMode}
                      radius={shellRadiusPx}
                    >
                      {promptInputEl}
                    </ComposerRimLoader>
                  </ComposerFocusFrame>
                </div>
              </div>
            </div>
          )
        })()}
      </div>
    </div>
  )
})
