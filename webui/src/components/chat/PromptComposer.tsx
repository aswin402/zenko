import { memo, useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import {
  AtSign,
  Brain,
  FileCode2,
  FilePlus,
  FileText,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  GitBranch,
  Loader2,
  Network,
  Paperclip,
  Plus,
  Search,
  Upload,
  Wrench,
  X,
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
import type { SendButtonIconKey } from '@/components/ui/chatcn/send-button'
import {
  COMPOSER_MAX_ATTACHMENTS,
  COMPOSER_MAX_FILE_BYTES,
  ComposerAttachmentsStrip,
  filesToComposerAttachments,
  formatAttachmentBytes,
  type ComposerAttachmentItem,
} from '@/components/assistant-ui/elements/composer-attachments'
import { PermissionMode } from '@/components/ui/chatcn/permission-mode'
import {
  ContextMeterControl,
  type ContextMeterMenuStyleKey,
} from '@/components/chat/ContextMeterControl'
import { FabricKitMoreMenu, ZENKO_PERMISSION_MODES } from '@/components/chat/FabricKitMoreMenu'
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
  default:
    'rounded-[16px] border border-[var(--border)]/85 bg-[var(--card)] shadow-[var(--composer-shell-shadow)] transition-all',
  floating:
    'rounded-[22px] border border-[var(--border)]/65 bg-[color-mix(in_srgb,var(--card)_56%,transparent)] backdrop-blur-2xl shadow-[var(--composer-shell-shadow),inset_0_1px_0_color-mix(in_srgb,var(--fg)_10%,transparent)] transition-all',
  minimal:
    'rounded-full border border-[var(--border)] bg-[var(--card)]/92 px-2.5 py-1.5 flex-row items-center gap-1.5 shadow-[var(--composer-shell-shadow)] transition-all',
  hero:
    'rounded-[22px] border border-[var(--border)]/90 bg-[var(--card)] p-1.5 shadow-[var(--composer-shell-shadow)] transition-all',
  fabrickit_textarea:
    'rounded-[16px] border border-[var(--border)] bg-[color-mix(in_srgb,var(--card)_72%,transparent)] backdrop-blur-md shadow-[var(--composer-shell-shadow)] transition-all',
  breeze_glow_prompt:
    'zenko-breeze-glow-prompt relative rounded-[20px] border border-[color-mix(in_srgb,var(--accent)_46%,var(--border))] bg-[color-mix(in_srgb,var(--surface)_90%,var(--card))] shadow-[0_0_34px_-8px_color-mix(in_srgb,var(--accent)_48%,transparent),inset_0_1px_0_color-mix(in_srgb,var(--accent)_30%,transparent)] backdrop-blur-lg transition-all focus-within:border-[color-mix(in_srgb,var(--accent)_80%,var(--border))] focus-within:shadow-[0_0_48px_-6px_color-mix(in_srgb,var(--accent)_62%,transparent),inset_0_1px_0_color-mix(in_srgb,var(--accent)_45%,transparent)]',
  mvpblocks_v0_chat:
    'zenko-mvpblocks-v0-chat relative overflow-hidden rounded-[16px] border border-[var(--border-strong)] bg-[var(--card)] shadow-[var(--composer-shell-shadow)] transition-all focus-within:border-[color-mix(in_srgb,var(--fg)_28%,var(--border-strong))]',
  beui_prompt_input:
    'rounded-[24px] border-2 border-[var(--border-strong)] bg-[color-mix(in_srgb,var(--card)_88%,var(--bg))] px-1.5 py-0.5 backdrop-blur-md shadow-[var(--composer-shell-shadow)] transition-all',
  uistacks_docked:
    'rounded-t-[14px] rounded-b-none border-x-0 border-b-0 border-t-2 border-t-[color-mix(in_srgb,var(--accent)_72%,var(--border))] bg-[var(--surface)]/96 shadow-[0_-10px_28px_-14px_color-mix(in_srgb,var(--accent)_22%,transparent)] backdrop-blur-md transition-all',
  tweenly_ai_input:
    'rounded-[28px] border border-[color-mix(in_srgb,var(--accent)_42%,var(--border))] bg-[linear-gradient(180deg,color-mix(in_srgb,var(--card)_98%,var(--surface)),var(--surface))] px-1.5 py-0.5 ring-1 ring-inset ring-[color-mix(in_srgb,var(--accent)_18%,transparent)] shadow-[var(--composer-shell-shadow),inset_0_1px_0_color-mix(in_srgb,var(--fg)_12%,transparent)] transition-all',
  easyui_prompt_input:
    'rounded-[8px] border border-[var(--border-strong)] bg-[var(--bg)] shadow-[inset_0_1px_0_color-mix(in_srgb,var(--fg)_6%,transparent)] transition-all',
  motion_brew_prompt:
    'rounded-[22px] border border-[var(--border)] bg-[color-mix(in_srgb,var(--fg)_3%,var(--surface))] p-1.5 shadow-[var(--composer-shell-shadow),inset_0_0_0_1px_color-mix(in_srgb,var(--fg)_6%,transparent)] transition-all',
  beui_pro_input:
    'rounded-[10px] border border-[var(--border-strong)] border-l-[3px] border-l-[var(--accent)] bg-[var(--card)] shadow-[var(--composer-shell-shadow)] transition-all',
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

const HALO_SHADOW_BASE: Readonly<
  Record<
    Exclude<ComposerBackdropSpec['shadowVariant'], 'none'>,
    {
      haloTop: number
      haloMid: number
      haloBot: number
      edgeTop: number
      edgeBot: number
      edgeSide: number
    }
  >
> = {
  soft: { haloTop: 48, haloMid: 36, haloBot: 58, edgeTop: 42, edgeBot: 50, edgeSide: 36 },
  crisp: { haloTop: 48, haloMid: 36, haloBot: 58, edgeTop: 42, edgeBot: 50, edgeSide: 36 },
  deep: { haloTop: 64, haloMid: 48, haloBot: 74, edgeTop: 56, edgeBot: 66, edgeSide: 48 },
  subtle: { haloTop: 30, haloMid: 24, haloBot: 38, edgeTop: 28, edgeBot: 34, edgeSide: 24 },
}

function resolveComposerShadowVars(
  densityPct: number,
  shadowVariant: ComposerBackdropSpec['shadowVariant'],
  themeMode: 'dark' | 'light',
): CSSProperties {
  const clamped = Math.max(0, Math.min(200, Math.round(densityPct)))
  if (clamped === 0 || shadowVariant === 'none') {
    return {
      '--composer-shell-shadow': 'none',
      '--composer-shadow-color-top': 'transparent',
      '--composer-shadow-color-bot': 'transparent',
      '--composer-shadow-scale': '0',
    } as CSSProperties
  }

  const d = clamped / 100
  const boost = d > 1 ? 1 + (d - 1) * 0.45 : 1
  const base = HALO_SHADOW_BASE[shadowVariant] ?? HALO_SHADOW_BASE.soft
  const mixPct = (v: number) => `${Math.max(0, Math.min(100, Math.round(v * d)))}%`
  const shadowScale = Number((0.72 + 0.28 * d).toFixed(2))

  if (themeMode === 'light') {
    const topInk = Math.min(48, Math.round(7 * d * boost))
    const botInk = Math.min(62, Math.round(13 * d * boost))
    const shellBot = Math.min(60, Math.round(14 * d * boost))
    const shellTop = Math.min(44, Math.round(8 * d * boost))
    return {
      '--composer-shadow-scale': String(shadowScale),
      '--composer-shadow-color-top': `color-mix(in srgb, var(--fg) ${topInk}%, transparent)`,
      '--composer-shadow-color-bot': `color-mix(in srgb, var(--fg) ${botInk}%, transparent)`,
      '--composer-shell-shadow': `0 ${Math.round(10 * shadowScale)}px ${Math.round(26 * shadowScale)}px -14px color-mix(in srgb, var(--fg) ${shellBot}%, transparent), 0 2px ${Math.round(8 * shadowScale)}px -4px color-mix(in srgb, var(--fg) ${shellTop}%, transparent)`,
      '--composer-halo-top-pct': mixPct(base.haloTop),
      '--composer-halo-mid-pct': mixPct(base.haloMid),
      '--composer-halo-bot-pct': mixPct(base.haloBot),
      '--composer-edge-top-pct': mixPct(base.edgeTop),
      '--composer-edge-bot-pct': mixPct(base.edgeBot),
      '--composer-edge-side-pct': mixPct(base.edgeSide),
    } as CSSProperties
  }

  const darkAlpha = Math.min(100, Math.round(d * 100))
  const topBg = Math.min(92, Math.round(56 * Math.min(1.65, d)))
  const topBorder = Math.min(34, Math.round(18 * Math.min(1.5, d)))
  const botBg = Math.min(96, Math.round(70 * Math.min(1.4, d)))
  const botFg = Math.min(18, Math.round(8 * Math.min(1.6, d)))
  const topColor =
    d <= 1
      ? `color-mix(in srgb, color-mix(in srgb, var(--bg) 56%, var(--border-strong) 18%) ${darkAlpha}%, transparent)`
      : `color-mix(in srgb, var(--bg) ${topBg}%, var(--border-strong) ${topBorder}%)`
  const botColor =
    d <= 1
      ? `color-mix(in srgb, color-mix(in srgb, var(--bg) 70%, var(--fg) 8%) ${darkAlpha}%, transparent)`
      : `color-mix(in srgb, var(--bg) ${botBg}%, var(--fg) ${botFg}%)`
  const shellPrimary =
    d <= 1
      ? `color-mix(in srgb, color-mix(in srgb, var(--bg) 62%, var(--fg) 10%) ${darkAlpha}%, transparent)`
      : `color-mix(in srgb, var(--bg) ${Math.min(96, Math.round(62 * Math.min(1.55, d)))}%, var(--fg) ${Math.min(20, Math.round(10 * Math.min(1.6, d)))}%)`
  const shellSecondary = `color-mix(in srgb, var(--border-strong) ${Math.min(68, Math.round(34 * d))}%, transparent)`

  return {
    '--composer-shadow-scale': String(shadowScale),
    '--composer-shadow-color-top': topColor,
    '--composer-shadow-color-bot': botColor,
    '--composer-shell-shadow': `0 ${Math.round(10 * shadowScale)}px ${Math.round(26 * shadowScale)}px -14px ${shellPrimary}, 0 2px ${Math.round(8 * shadowScale)}px -4px ${shellSecondary}`,
    '--composer-halo-top-pct': mixPct(base.haloTop),
    '--composer-halo-mid-pct': mixPct(base.haloMid),
    '--composer-halo-bot-pct': mixPct(base.haloBot),
    '--composer-edge-top-pct': mixPct(base.edgeTop),
    '--composer-edge-bot-pct': mixPct(base.edgeBot),
    '--composer-edge-side-pct': mixPct(base.edgeSide),
  } as CSSProperties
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
  streamingEnabled = true,
  onToggleStreaming,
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

  const wsSearchActive = attachOpen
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
  }, [activeSessionId, activeProvider, activeModel, isRunning, totalTokens])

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
  const isBreezeGlowPrompt = rawComposerVariant === 'breeze_glow_prompt'
  const isMvpBlocksV0Chat = rawComposerVariant === 'mvpblocks_v0_chat'
  const isBeuiPromptShell = rawComposerVariant === 'beui_prompt_input'
  const isUiStacksDockedShell = rawComposerVariant === 'uistacks_docked'
  const isTweenlyAiInput = rawComposerVariant === 'tweenly_ai_input'
  const isEasyUiPromptInput = rawComposerVariant === 'easyui_prompt_input'
  const isMotionBrewPrompt = rawComposerVariant === 'motion_brew_prompt'
  const isBeuiProInput = rawComposerVariant === 'beui_pro_input'
  const composerVariant: PromptInputVariant = isBeuiPromptShell
    ? 'floating'
    : isFabricKitMinimal ||
        isBreezeGlowPrompt ||
        isMvpBlocksV0Chat ||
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
  const fabrickitMoreTriggerStyle = chatSlot?.fabrickit_more_trigger_style || 'corner_dots'
  const fabrickitMoreMenuStyle = chatSlot?.fabrickit_more_menu_style || 'clean_stack'
  const fabrickitMoreTriggerChrome = resolveComponentChrome(
    chatSlot,
    'prompt_fabrickit_more_trigger',
  )
  const fabrickitMoreMenuChrome = resolveComponentChrome(chatSlot, 'prompt_fabrickit_more_menu')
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
  const shadowDensityPct = Math.max(
    0,
    Math.min(200, Math.round(Number(chatSlot?.composer_backdrop_shadow_density ?? 100))),
  )
  const showBackdropVeil =
    (!compactWrapper || previewBackdrop) && backdropSpec.hasVeil
  const showBackdropShadow =
    (!compactWrapper || previewBackdrop) &&
    chatSlot?.composer_backdrop_shadow !== false &&
    shadowDensityPct > 0 &&
    backdropSpec.shadowVariant !== 'none'
  const composerShadowVars = resolveComposerShadowVars(
    showBackdropShadow ? shadowDensityPct : 0,
    backdropSpec.shadowVariant,
    themeMode,
  )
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
  const sendButtonIcon = (chatSlot?.chatcn_send_button_icon || 'arrow_up') as SendButtonIconKey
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

  const showBottomOcclusion =
    (!compactWrapper || previewBackdrop) && rawBackdropStyle !== 'none'
  const bottomOcclusionBlurPx = Math.min(40, Math.max(14, backdropBlurPx + 8))

  return (
    <div
      data-slot="composer-dock-shell"
      data-backdrop-style={rawBackdropStyle}
      style={composerShadowVars}
      className={cn(
        'pointer-events-none w-full bg-transparent relative',
        compactWrapper
          ? previewBackdrop
            ? 'px-3 pb-7 pt-9'
            : 'px-0 py-0'
          : 'px-5 pb-4 pt-2 sm:px-14 md:px-16',
      )}
    >
      {/* Full-bleed bottom occlusion veil + extra bottom blur & shadow so scrolled chat text never leaks below the composer */}
      {showBottomOcclusion ? (
        <div
          aria-hidden="true"
          data-slot="composer-bottom-occlusion"
          data-backdrop-shadow-density={showBackdropShadow ? shadowDensityPct : 0}
          className="pointer-events-none absolute inset-x-0 bottom-0 z-0 overflow-hidden"
          style={{ height: compactWrapper ? '78%' : '82%', minHeight: '96px' }}
        >
          <div
            data-slot="composer-bottom-blur"
            className="absolute inset-0"
            style={{
              backdropFilter: `blur(${bottomOcclusionBlurPx}px)`,
              WebkitBackdropFilter: `blur(${bottomOcclusionBlurPx}px)`,
              maskImage:
                'linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.48) 26%, #000 54%, #000 100%)',
              WebkitMaskImage:
                'linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.48) 26%, #000 54%, #000 100%)',
            }}
          />
          <div
            data-slot="composer-bottom-veil"
            className="zenko-composer-bottom-curtain absolute inset-0"
          />
          {showBackdropShadow ? (
            <div
              data-slot="composer-bottom-shadow-cushion"
              className="zenko-composer-bottom-shadow absolute inset-x-0 bottom-0 h-14"
              data-shadow-variant={backdropSpec.shadowVariant}
            />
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
          const effectiveSendShape = isMvpBlocksV0Chat ? 'square' : sendShape
          const submitButtonNode =
            sendButtonEffect === 'libraries_metal_fx' ? (
              <LibrariesMetalFx
                preset="chromatic"
                variant={effectiveSendShape === 'round' ? 'circle' : 'button'}
                strength={0.85}
              >
                <PromptInputSubmit shape={effectiveSendShape} sendIcon={sendButtonIcon} className={sendButtonChrome} />
              </LibrariesMetalFx>
            ) : (
              <PromptInputSubmit shape={effectiveSendShape} sendIcon={sendButtonIcon} className={sendButtonChrome} />
            )

          const meterSegmentsList =
            contextSegments && contextSegments.length > 0
              ? contextSegments
              : [{ key: 'context', label: 'Active context', tokens: activeContextTokens }]

          const attachPopoverNode = showAttach ? (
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
          ) : null

          const modelPickerNode = showModelPicker ? (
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
                  setMoreOpen(false)
                }
              }}
              pickerStyle={modelPickerStyle}
              triggerChrome={composerStyle.model_trigger_chrome || 'bordered_filled'}
              triggerDisplay={composerStyle.model_trigger_display || 'full'}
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
          ) : null

          const contextMeterNode = showContextMeter ? (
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
          ) : null

          const voiceMicNode = showVoiceMic ? (
            <VoiceMicButton
              variant={voiceMicVariant}
              recorder={voiceRecorder}
              className={voiceMicChrome}
            />
          ) : null

          const customShellClass =
            CUSTOM_COMPOSER_SHELL_CLASS[rawComposerVariant] || CUSTOM_COMPOSER_SHELL_CLASS.default
          const loaderActive = isRunning || previewActiveLoader
          const promptInputEl = (
        <div className="relative w-full min-w-0">
          {isBreezeGlowPrompt ? (
            <span
              aria-hidden="true"
              data-slot="breeze-glow-aura"
              className="zenko-breeze-glow-aura pointer-events-none absolute -inset-[5px] -z-10 rounded-[25px] blur-[16px]"
              style={{
                background:
                  'radial-gradient(85% 95% at 50% 0%, color-mix(in srgb, var(--accent) 44%, transparent) 0%, color-mix(in srgb, var(--accent) 18%, transparent) 55%, transparent 100%)',
              }}
            />
          ) : null}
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
            isBreezeGlowPrompt && 'relative min-h-[104px]',
            isMvpBlocksV0Chat && 'relative min-h-[112px]',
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
          {isBreezeGlowPrompt ? (
            <span
              aria-hidden="true"
              data-slot="breeze-glow-rim"
              className="pointer-events-none absolute inset-x-6 top-0 h-[1.5px] rounded-full"
              style={{
                background:
                  'linear-gradient(90deg, transparent 0%, color-mix(in srgb, var(--accent) 85%, var(--fg)) 50%, transparent 100%)',
              }}
            />
          ) : null}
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
            <div
              className={cn(
                'relative w-full min-w-0',
                isMotionBrewPrompt &&
                  'rounded-[16px] border border-[var(--border)]/65 bg-[var(--bg)]/60',
                isEasyUiPromptInput && 'flex items-start pl-3',
              )}
            >
              {isEasyUiPromptInput ? (
                <span
                  aria-hidden="true"
                  data-slot="easyui-prompt-cue"
                  className="pointer-events-none select-none pt-3.5 font-mono text-[12px] font-semibold text-[var(--accent)]"
                >
                  &gt;_
                </span>
              ) : null}
              <PromptInputTextarea
                placeholder={placeholder}
                cursorStyle={composerCursorStyle}
                cursorSpeed={composerCursorSpeed}
                inputAnimation={composerInputAnimation}
                cursorWrapperClassName={cn(
                  composerCursorChrome,
                  isFabricKitMinimal && 'pb-1',
                  isMvpBlocksV0Chat && 'min-h-[64px]',
                  isEasyUiPromptInput && 'pl-1.5',
                )}
                className={cn(rawComposerVariant === 'hero' && 'text-[15.5px] leading-relaxed')}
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
            </div>
          )}

          {composerVariant === 'minimal' ? (
            submitButtonNode
          ) : isFabricKitMinimal ? (
            <div
              data-slot="fabrickit-corner-dock"
              className="flex items-center justify-between gap-2 px-2.5 pb-2 pt-0.5"
            >
              <div className="flex min-w-0 flex-wrap items-center gap-1">
                {attachPopoverNode}
                {modelPickerNode}
                {extraTools}
              </div>

              <div className="flex shrink-0 items-center gap-1">
                {contextMeterNode}
                {voiceMicNode}
                {submitButtonNode}
                <FabricKitMoreMenu
                  open={moreOpen}
                  onOpenChange={(next) => {
                    setMoreOpen(next)
                    if (next) {
                      setModelOpen(false)
                      setAttachOpen(false)
                      setConciseOpen(false)
                    }
                  }}
                  permissionMode={permissionMode}
                  onChangePermission={onChangePermission}
                  showPermission={showPermission}
                  zmodes={zmodes}
                  zmode={zmode}
                  onSelectZMode={onSelectZMode}
                  showZMode={showZMode}
                  streamingEnabled={streamingEnabled}
                  onToggleStreaming={onToggleStreaming}
                  isRunning={isRunning}
                  onStop={onStop}
                  triggerStyle={fabrickitMoreTriggerStyle}
                  menuStyle={fabrickitMoreMenuStyle}
                  triggerChrome={fabrickitMoreTriggerChrome}
                  menuChrome={cn(menuPanelChrome, fabrickitMoreMenuChrome)}
                  menuAnimation={menuAnim}
                />
              </div>
            </div>
          ) : (
            <PromptInputToolbar
              className={cn(
                isMvpBlocksV0Chat &&
                  'mt-1 border-t border-[var(--border)]/65 bg-[color-mix(in_srgb,var(--fg)_2.5%,var(--surface))] px-3 py-2',
                isEasyUiPromptInput &&
                  'border-t border-[var(--border)]/70 bg-[color-mix(in_srgb,var(--surface)_60%,transparent)] px-2.5 py-1.5',
                isMotionBrewPrompt && 'px-1.5 pt-1.5 pb-0.5',
              )}
            >
              <PromptInputTools className="flex-wrap">
                {attachPopoverNode}
                {modelPickerNode}

                {showPermission ? (
                  <PermissionMode
                    modes={ZENKO_PERMISSION_MODES}
                    value={permissionMode}
                    onValueChange={(next) => onChangePermission(next as ZenkoPermissionMode)}
                    side="top"
                    triggerDisplay={composerStyle.permission_trigger_display || 'full'}
                    className={cn(permissionVariantCls, permissionChrome)}
                    menuPanelClassName={effectivePermissionMenuChrome}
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
                    triggerDisplay={composerStyle.zmode_trigger_display || 'full'}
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
                {contextMeterNode}
                {voiceMicNode}
                {submitButtonNode}
              </PromptInputActions>
            </PromptInputToolbar>
          )}
        </PromptInput>
        </div>
          )

          const showTodoDrawer =
            chatSlot?.chatcn_show_todo_list !== false && sessionTasks.length > 0
          const shellRadiusPx = resolveComposerShellRadiusPx(
            rawComposerVariant,
            chatSlot?.component_chrome?.prompt_input,
          )
          const haloFeatherMask =
            'linear-gradient(to right, transparent 0%, rgba(0,0,0,0.44) 14px, #000 34px, #000 calc(100% - 34px), rgba(0,0,0,0.44) calc(100% - 14px), transparent 100%), linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.44) 16px, #000 44px, #000 100%)'
          const haloShadowMask =
            'linear-gradient(to right, transparent 0%, rgba(0,0,0,0.5) 12px, #000 28px, #000 calc(100% - 28px), rgba(0,0,0,0.5) calc(100% - 12px), transparent 100%), linear-gradient(to bottom, transparent 0%, rgba(0,0,0,0.5) 12px, #000 30px, #000 100%)'
          const avgVeilPct = Math.round((backdropSpec.topFadePct + backdropSpec.botFadePct) / 2)
          return (
            <div
              data-backdrop-shadow-density={showBackdropShadow ? shadowDensityPct : 0}
              style={composerShadowVars}
              className="relative flex w-full min-w-0 flex-col"
            >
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
                        className="pointer-events-none absolute -top-11 -bottom-8 -left-8 -right-8"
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
                      <span data-slot="composer-edge-blur-bottom" data-covered-by="composer-halo-blur" className="pointer-events-none absolute inset-x-0 -bottom-8 h-9" />
                      <span data-slot="composer-edge-blur-left" data-covered-by="composer-halo-blur" className="pointer-events-none absolute -left-8 inset-y-0 w-9" />
                      <span data-slot="composer-edge-blur-right" data-covered-by="composer-halo-blur" className="pointer-events-none absolute -right-8 inset-y-0 w-9" />
                    </>
                  ) : null}

                  {/* Continuous 360° rounded theme-bg veil wrapping all 4 edges AND all 4 corners */}
                  {showBackdropVeil && (backdropSpec.topFadePct > 0 || backdropSpec.botFadePct > 0) ? (
                    <div
                      data-slot="composer-halo-veil"
                      data-corners-covered="true"
                      className="pointer-events-none absolute -top-11 -bottom-8 -left-8 -right-8"
                      style={{
                        borderRadius: `${shellRadiusPx + 28}px`,
                        background: `linear-gradient(to bottom, color-mix(in srgb, var(--bg) ${backdropSpec.topFadePct}%, transparent) 0%, color-mix(in srgb, var(--bg) ${avgVeilPct}%, transparent) 46%, color-mix(in srgb, var(--bg) ${Math.min(100, Math.max(backdropSpec.botFadePct, 94))}%, transparent) 78%, var(--bg) 100%)`,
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
                        className="zenko-composer-halo-shadow pointer-events-none absolute -top-8 -bottom-8 -left-7 -right-7"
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
                        className="zenko-composer-edge-bottom pointer-events-none absolute inset-x-0 -bottom-7 h-8"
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
                    themeMode={themeMode}
                    previewFocused={previewFocused}
                    suppressRim={loaderActive}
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
