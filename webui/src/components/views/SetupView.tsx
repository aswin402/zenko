import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  Activity,
  ArrowLeft,
  ArrowRight,
  Bell,
  Braces,
  Check,
  ChevronDown,
  ChevronUp,
  Cpu,
  Globe,
  Globe2,
  MessageSquare,
  Mic,
  Palette,
  PanelLeftOpen,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  Volume2,
  X,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import { EASE_OUT } from '@/lib/ease'
import type {
  BrowserBeamColorDescriptor,
  BrowserBeamStyleDescriptor,
  BrowserCursorStyleDescriptor,
  BrowserEngineDescriptor,
  BrowserMenuPositionDescriptor,
  BrowserOverlayConfig,
  BrowserStatusPayload,
  CliAgentStatus,
  ConciseMode,
  ConciseModeDescriptor,
  LspServerDescriptor,
  LspServerRuntimeStatus,
  McpServerStatus,
  OpenAiOAuthStatus,
  ProviderDescriptor,
  SettingsGroupSchema,
  SettingsPageSchema,
  StudioOption,
  ToastNotificationsConfig,
  UiCustomization,
  WebSearchProviderDescriptor,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { AutocompleteSettingsPanel } from '@/components/views/AutocompleteSettingsPanel'
import { ToastSettingsPanel } from '@/components/views/ToastSettingsPanel'
import { TtsSettingsPanel } from '@/components/views/TtsSettingsPanel'
import { SttSettingsPanel } from '@/components/views/SttSettingsPanel'
import {
  FALLBACK_CONCISE_MODES,
  FALLBACK_ZMODES,
  type ConciseUpdatePatch,
} from '@/components/chat/ZModeControl'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { TokenEconomyPanel } from './TokenEconomyPanel'
import { ProvidersSettingsPanel } from './ProvidersSettingsPanel'
import { ZModeSettingsPanel } from './ZModeSettingsPanel'
import { BrowserBeamFrame, BrowserOverlayStudio } from './BrowserOverlayStudio'
import { BrowserProfilePanel } from './BrowserProfilePanel'
import { splitShellArgs, type SecondaryTabsVariant } from './shared'
import { UiStacksMcpServers } from '@/components/uistacks'
import {
  SettingsBadge,
  SettingsField,
  SettingsGroup,
  SettingsPanel,
  SettingsSwitch,
  SettingsToggleRow,
} from './settingsPrimitives'

const PAGE_ICON_MAP: Record<string, LucideIcon> = {
  cpu: Cpu,
  shield: Shield,
  bell: Bell,
  zap: Zap,
  gauge: Activity,
  message: MessageSquare,
  globe: Globe,
  plug: Braces,
  compass: Globe2,
  sparkles: Sparkles,
  volume: Volume2,
  mic: Mic,
}

const PAGE_STYLE_BADGE: Readonly<Record<string, string>> = {
  providers: 'Style 1 · Icon Cards',
  notifications: 'Style 2 · Hairline List',
  zmode: 'Style 3 · Tactile Bento',
  economy: 'Style 4 · Swiss Ledger',
}

const DEFAULT_SETTINGS_GROUPS: readonly SettingsGroupSchema[] = [
  {
    id: 'core',
    label: 'Core',
    description: '',
    pages: [
      {
        id: 'providers',
        label: 'Providers & Models',
        subtitle: '',
        icon: 'cpu',
        keywords: ['provider', 'model', 'api', 'key', 'free', 'groq', 'mistral', 'opencode'],
      },
      {
        id: 'workspace',
        label: 'Workspace & Policy',
        subtitle: '',
        icon: 'shield',
        keywords: ['workspace', 'budget', 'policy', 'streaming'],
      },
      {
        id: 'notifications',
        label: 'Notifications',
        subtitle: '',
        icon: 'bell',
        keywords: ['toast', 'notifications', 'alerts', 'mute'],
      },
    ],
  },
  {
    id: 'intelligence',
    label: 'Intelligence',
    description: '',
    pages: [
      {
        id: 'zmode',
        label: 'ZMode',
        subtitle: '',
        icon: 'zap',
        keywords: ['zmode', 'concise', 'context'],
      },
      {
        id: 'economy',
        label: 'Token Economy',
        subtitle: '',
        icon: 'gauge',
        keywords: ['economy', 'pruning', 'roi'],
      },
      {
        id: 'autocomplete',
        label: 'Autocomplete',
        subtitle: '',
        icon: 'sparkles',
        keywords: ['autocomplete', 'ghost', 'suggest'],
      },
      {
        id: 'tts',
        label: 'Text-to-Speech',
        subtitle: '',
        icon: 'volume',
        keywords: ['tts', 'voice', 'speech', 'kokoro'],
      },
      {
        id: 'stt',
        label: 'Speech-to-Text',
        subtitle: '',
        icon: 'mic',
        keywords: ['stt', 'mic', 'whisper', 'dictation'],
      },
    ],
  },
  {
    id: 'integrations',
    label: 'Integrations',
    description: '',
    pages: [
      {
        id: 'telegram',
        label: 'Telegram',
        subtitle: '',
        icon: 'message',
        keywords: ['telegram', 'bot', 'gateway'],
      },
      {
        id: 'zsearch',
        label: 'Web Search',
        subtitle: '',
        icon: 'globe',
        keywords: ['search', 'searxng', 'tavily', 'brave'],
      },
      {
        id: 'mcp_lsp',
        label: 'MCP & LSP',
        subtitle: '',
        icon: 'plug',
        keywords: ['mcp', 'lsp', 'tools'],
      },
    ],
  },
  {
    id: 'browser',
    label: 'Browser',
    description: '',
    pages: [
      {
        id: 'zbrowser_engine',
        label: 'Browser Engine',
        subtitle: '',
        icon: 'compass',
        keywords: ['browser', 'cdp', 'ram', 'tabs'],
      },
      {
        id: 'zbrowser_overlay',
        label: 'Overlay & Cursor',
        subtitle: '',
        icon: 'sparkles',
        keywords: ['overlay', 'beam', 'cursor', 'hud'],
      },
    ],
  },
]

export function SetupView({
  ui,
  settingsSchema = [],
  executionPolicyOptions = [],
  browserEngineOptions = [],
  browserLaunchModeOptions = [],
  config,
  providers,
  cliAgents = [],
  openaiCodexOAuth = null,
  configuredProviders,
  providerKeyPreviews = {},
  zmodes = [],
  zmode = 'balanced',
  zmodeCustomized = false,
  onSelectZMode,
  onZModeCustomizedChange,
  conciseModes = [],
  conciseMode = 'lite',
  autoClarityEnabled = true,
  readLessEnabled = true,
  streamingEnabled,
  onToggleStreaming,
  onUpdateConcise,
  onCustomizeConciseButton,
  onOpenAppearance,
  onBackToChat,
  onToggleMode,
  hasTelegram,
  webSearchProviders = [],
  hasBraveSearchKey = false,
  hasTavilySearchKey = false,
  mcpServers = [],
  lspRegistry = [],
  lspActive = [],
  onMcpUpdated,
  onLspUpdated,
  onSaved,
  onRefreshBootstrap,
  onNotificationsUpdated,
  initialPageId = null,
  smoothScroll = true,
  toast,
}: {
  ui?: UiCustomization
  settingsSchema?: SettingsGroupSchema[]
  executionPolicyOptions?: StudioOption[]
  browserEngineOptions?: StudioOption[]
  browserLaunchModeOptions?: StudioOption[]
  config: any
  providers: ProviderDescriptor[]
  cliAgents?: CliAgentStatus[]
  openaiCodexOAuth?: OpenAiOAuthStatus | null
  configuredProviders: Record<string, boolean>
  providerKeyPreviews?: Record<string, string>
  zmodes?: ZModeDescriptor[]
  zmode?: ZMode
  zmodeCustomized?: boolean
  onSelectZMode?: (mode: ZMode) => Promise<void> | void
  onZModeCustomizedChange?: (customized: boolean) => void
  conciseModes?: ConciseModeDescriptor[]
  conciseMode?: ConciseMode
  autoClarityEnabled?: boolean
  readLessEnabled?: boolean
  streamingEnabled?: boolean
  onToggleStreaming?: () => Promise<void> | void
  onUpdateConcise?: (patch: ConciseUpdatePatch) => Promise<void> | void
  onCustomizeConciseButton?: () => void
  onOpenAppearance?: (target?: { categoryId: string; subId: string }) => void
  onBackToChat?: () => void
  onToggleMode?: () => void
  hasTelegram: boolean
  webSearchProviders?: WebSearchProviderDescriptor[]
  hasBraveSearchKey?: boolean
  hasTavilySearchKey?: boolean
  mcpServers?: McpServerStatus[]
  lspRegistry?: LspServerDescriptor[]
  lspActive?: LspServerRuntimeStatus[]
  onMcpUpdated?: (servers: McpServerStatus[]) => void
  onLspUpdated?: (active: LspServerRuntimeStatus[]) => void
  onSaved: () => void
  onRefreshBootstrap?: () => void
  onNotificationsUpdated?: (next: ToastNotificationsConfig) => void
  initialPageId?: string | null
  tabsVariant?: SecondaryTabsVariant
  smoothScroll?: boolean
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const reduce = useReducedMotion() ?? false
  const groups = settingsSchema.length > 0 ? settingsSchema : DEFAULT_SETTINGS_GROUPS
  const flatPages = useMemo(
    () => groups.flatMap((grp) => grp.pages.map((page) => ({ group: grp, page }))),
    [groups],
  )

  const [activePageId, setActivePageId] = useState<string>(() =>
    initialPageId && flatPages.some((p) => p.page.id === initialPageId)
      ? initialPageId
      : flatPages[0]?.page.id || 'providers',
  )
  useEffect(() => {
    if (initialPageId && flatPages.some((p) => p.page.id === initialPageId)) {
      setActivePageId(initialPageId)
    }
  }, [initialPageId, flatPages])

  const [searchQuery, setSearchQuery] = useState('')
  const [mobileNavOpen, setMobileNavOpen] = useState(false)
  const searchInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === '/' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const tag = (e.target as HTMLElement | null)?.tagName
        if (tag !== 'INPUT' && tag !== 'TEXTAREA' && !(e.target as HTMLElement | null)?.isContentEditable) {
          e.preventDefault()
          searchInputRef.current?.focus()
        }
      } else if (e.key === 'Escape' && document.activeElement === searchInputRef.current) {
        setSearchQuery('')
        searchInputRef.current?.blur()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  const activeEntry =
    flatPages.find((item) => item.page.id === activePageId) || flatPages[0]

  const selectPage = (pageId: string) => {
    setActivePageId(pageId)
    setMobileNavOpen(false)
  }

  const searchHits = useMemo(() => {
    const q = searchQuery.trim().toLowerCase()
    if (!q) return []
    return flatPages.filter(({ group, page }) => {
      const hay = `${group.label} ${page.label} ${page.subtitle} ${page.keywords.join(' ')}`.toLowerCase()
      return hay.includes(q)
    })
  }, [flatPages, searchQuery])

  // Core Provider, Workspace, Telegram & Policy State
  const initialKind = config?.provider?.kind || providers[0]?.id || 'openrouter'
  const [providerKind, setProviderKind] = useState(initialKind)
  const activeDesc = providers.find((p) => p.id === providerKind) || providers[0] || null

  const [apiKey, setApiKey] = useState('')
  const [baseUrl, setBaseUrl] = useState(
    config?.provider?.base_url || activeDesc?.default_base_url || '',
  )
  const [leadModel, setLeadModel] = useState(config?.provider?.lead_model || '')
  const [fastModel, setFastModel] = useState(config?.provider?.fast_model || '')
  const [fallbacksList, setFallbacksList] = useState<string[]>(() =>
    Array.isArray(config?.provider?.fallbacks) ? config.provider.fallbacks : [],
  )
  useEffect(() => {
    if (Array.isArray(config?.provider?.fallbacks)) {
      setFallbacksList(config.provider.fallbacks)
    }
  }, [config?.provider?.fallbacks])

  const [tgToken, setTgToken] = useState('')
  const [tgEnabled, setTgEnabled] = useState(Boolean(config?.telegram?.enabled))
  const [workspaceDir, setWorkspaceDir] = useState(config?.general?.workspace_dir || '.')
  const [budget, setBudget] = useState(String(config?.general?.daily_spend_limit_usd ?? 5))
  const [policyMode, setPolicyMode] = useState(config?.policy?.mode || 'autonomous')
  const [localStreaming, setLocalStreaming] = useState(
    streamingEnabled ?? config?.provider?.enable_streaming ?? true,
  )
  const effectiveStreaming = streamingEnabled ?? localStreaming
  const [providerStatus, setProviderStatus] = useState('')
  const [tgStatus, setTgStatus] = useState('')
  const [saving, setSaving] = useState(false)
  const [savingConcise, setSavingConcise] = useState(false)

  const effectiveZModes = zmodes.length > 0 ? zmodes : FALLBACK_ZMODES
  const effectiveConciseModes =
    conciseModes.length > 0 ? conciseModes : FALLBACK_CONCISE_MODES

  const effectivePolicyOptions: StudioOption[] =
    executionPolicyOptions.length > 0
      ? executionPolicyOptions
      : [
          { value: 'autonomous', label: 'Autonomous', hint: 'Run tools directly' },
          { value: 'balanced', label: 'Balanced', hint: 'Confirm destructive commands' },
          { value: 'strict', label: 'Strict', hint: 'Confirm writes & shell' },
          { value: 'plan', label: 'Plan only', hint: 'Read-only mode' },
        ]

  const applyZModeSelection = async (nextMode: ZMode) => {
    if (!onSelectZMode) return
    setSavingConcise(true)
    try {
      await onSelectZMode(nextMode)
    } finally {
      setSavingConcise(false)
    }
  }

  const applyConcisePatch = async (patch: ConciseUpdatePatch) => {
    if (!onUpdateConcise) return
    setSavingConcise(true)
    try {
      await onUpdateConcise(patch)
    } finally {
      setSavingConcise(false)
    }
  }

  // ZSearch, MCP/LSP & ZBrowser State
  const [searchEnabled, setSearchEnabled] = useState(config?.web_search?.enabled ?? true)
  const [searchProvider, setSearchProvider] = useState(config?.web_search?.provider || 'auto')
  const [searxngUrl, setSearxngUrl] = useState(config?.web_search?.searxng_url || '')
  const [allowPrivateSearxng, setAllowPrivateSearxng] = useState(
    Boolean(config?.web_search?.allow_private_searxng),
  )
  const [tavilyKey, setTavilyKey] = useState('')
  const [braveKey, setBraveKey] = useState('')
  const [savingSearch, setSavingSearch] = useState(false)

  const [browserEnabled, setBrowserEnabled] = useState(config?.browser?.enabled ?? true)
  const [browserBackend, setBrowserBackend] = useState(config?.browser?.backend || 'auto')
  const [browserPriority, setBrowserPriority] = useState<string[]>(
    Array.isArray(config?.browser?.priority_order) && config.browser.priority_order.length > 0
      ? config.browser.priority_order
      : [],
  )
  const [browserDefaultPriority, setBrowserDefaultPriority] = useState<string[]>([])
  const [browserEngines, setBrowserEngines] = useState<BrowserEngineDescriptor[]>([])
  const [browserAddEngine, setBrowserAddEngine] = useState('')
  const [browserMode, setBrowserMode] = useState(config?.browser?.default_mode || 'headless')
  const [browserBinary, setBrowserBinary] = useState(config?.browser?.binary_path || '')
  const [browserCdpUrl, setBrowserCdpUrl] = useState(config?.browser?.cdp_url || '')
  const [browserProxyUrl, setBrowserProxyUrl] = useState(config?.browser?.proxy_url || '')
  const [browserAllowedDomains, setBrowserAllowedDomains] = useState(
    Array.isArray(config?.browser?.allowed_domains)
      ? config.browser.allowed_domains.join(', ')
      : '',
  )
  const [browserBlockTrackers, setBrowserBlockTrackers] = useState(
    config?.browser?.block_trackers ?? true,
  )
  const [browserBlockImagesHeadless, setBrowserBlockImagesHeadless] = useState(
    config?.browser?.block_images_in_headless ?? true,
  )
  const [browserMuteAudioInGui, setBrowserMuteAudioInGui] = useState(
    config?.browser?.mute_audio_in_gui ?? false,
  )
  const [browserAllowLocalhost, setBrowserAllowLocalhost] = useState(
    config?.browser?.allow_localhost ?? true,
  )
  const [browserAllowPrivateLan, setBrowserAllowPrivateLan] = useState(
    config?.browser?.allow_private_lan ?? false,
  )
  const [browserAutoSpa, setBrowserAutoSpa] = useState(
    config?.browser?.auto_escalate_spa ?? true,
  )
  const [browserNoFocusSteal, setBrowserNoFocusSteal] = useState(
    config?.browser?.no_focus_steal ?? true,
  )
  const [browserIdleTimeoutSecs, setBrowserIdleTimeoutSecs] = useState(
    String(config?.browser?.idle_timeout_secs ?? 180),
  )
  const [browserTabSuspendSecs, setBrowserTabSuspendSecs] = useState(
    String(config?.browser?.tab_suspend_secs ?? 60),
  )
  const [browserViewportWidth, setBrowserViewportWidth] = useState(
    String(config?.browser?.viewport_width ?? 1280),
  )
  const [browserViewportHeight, setBrowserViewportHeight] = useState(
    String(config?.browser?.viewport_height ?? 800),
  )
  const [browserSearchEngine, setBrowserSearchEngine] = useState(
    config?.browser?.search_engine || 'duckduckgo',
  )
  const [browserRememberSessions, setBrowserRememberSessions] = useState(
    config?.browser?.remember_sessions ?? true,
  )
  const [browserSaveHistory, setBrowserSaveHistory] = useState(
    config?.browser?.save_history ?? true,
  )
  const [browserStealthFidelity, setBrowserStealthFidelity] = useState(
    config?.browser?.stealth_fidelity ?? true,
  )
  const [browserDebugLogging, setBrowserDebugLogging] = useState(
    config?.browser?.debug_logging ?? false,
  )
  const [browserHeadlessFastEngine, setBrowserHeadlessFastEngine] = useState(
    config?.browser?.headless_fast_engine ?? false,
  )
  const [browserAutoDomainRouting, setBrowserAutoDomainRouting] = useState(
    config?.browser?.auto_domain_routing ?? true,
  )
  const [browserRestoreLastSession, setBrowserRestoreLastSession] = useState(
    config?.browser?.restore_last_session ?? false,
  )
  const [browserStatus, setBrowserStatus] = useState<BrowserStatusPayload | null>(null)
  const [browserOverlay, setBrowserOverlay] = useState<BrowserOverlayConfig>({
    chrome_style: config?.browser?.overlay?.chrome_style || 'minimal',
    window_controls: config?.browser?.overlay?.window_controls || 'minimal_glyphs',
    beam_enabled: config?.browser?.overlay?.beam_enabled ?? true,
    beam_style: config?.browser?.overlay?.beam_style || 'md',
    beam_color_variant: config?.browser?.overlay?.beam_color_variant || 'theme_accent',
    beam_strength:
      typeof config?.browser?.overlay?.beam_strength === 'number'
        ? config.browser.overlay.beam_strength
        : 0.75,
    cursor_enabled: config?.browser?.overlay?.cursor_enabled ?? true,
    cursor_style: config?.browser?.overlay?.cursor_style || 'bibata_modern_classic',
    cursor_size_px: config?.browser?.overlay?.cursor_size_px ?? 26,
    floating_menu_enabled: config?.browser?.overlay?.floating_menu_enabled ?? true,
    floating_menu_position: config?.browser?.overlay?.floating_menu_position || 'bottom-center',
    page_agent_hud: config?.browser?.overlay?.page_agent_hud ?? true,
  })
  const [browserBeamStyles, setBrowserBeamStyles] = useState<BrowserBeamStyleDescriptor[]>([])
  const [browserBeamColors, setBrowserBeamColors] = useState<BrowserBeamColorDescriptor[]>([])
  const [browserCursorStyles, setBrowserCursorStyles] = useState<BrowserCursorStyleDescriptor[]>([])
  const [browserMenuPositions, setBrowserMenuPositions] = useState<BrowserMenuPositionDescriptor[]>([])
  const [browserChromeStyles, setBrowserChromeStyles] = useState<BrowserMenuPositionDescriptor[]>([])
  const [browserWindowControlStyles, setBrowserWindowControlStyles] = useState<
    BrowserMenuPositionDescriptor[]
  >([])
  const [savingBrowser, setSavingBrowser] = useState(false)
  const [browserActionBusy, setBrowserActionBusy] = useState<string | null>(null)

  const [mcpAddOpen, setMcpAddOpen] = useState(false)
  const [mcpName, setMcpName] = useState('')
  const [mcpTransport, setMcpTransport] = useState<'stdio' | 'http'>('stdio')
  const [mcpCommand, setMcpCommand] = useState('')
  const [mcpArgs, setMcpArgs] = useState('')
  const [mcpUrl, setMcpUrl] = useState('')
  const [mcpAuthSecret, setMcpAuthSecret] = useState('')
  const [mcpRisk, setMcpRisk] = useState('')
  const [mcpParallel, setMcpParallel] = useState(false)
  const [mcpAllowPrivate, setMcpAllowPrivate] = useState(false)
  const [mcpBusy, setMcpBusy] = useState<string | null>(null)
  const [expandedMcp, setExpandedMcp] = useState<string | null>(null)

  const refreshBrowserStatus = async () => {
    try {
      const res = await api<{
        status: BrowserStatusPayload
        config?: any
        engines?: BrowserEngineDescriptor[]
        default_priority_order?: string[]
        beam_styles?: BrowserBeamStyleDescriptor[]
        beam_colors?: BrowserBeamColorDescriptor[]
        cursor_styles?: BrowserCursorStyleDescriptor[]
        menu_positions?: BrowserMenuPositionDescriptor[]
        chrome_styles?: BrowserMenuPositionDescriptor[]
        window_control_styles?: BrowserMenuPositionDescriptor[]
      }>('/api/browser/status')
      if (res?.status) setBrowserStatus(res.status)
      if (Array.isArray(res?.engines)) setBrowserEngines(res.engines)
      if (Array.isArray(res?.beam_styles)) setBrowserBeamStyles(res.beam_styles)
      if (Array.isArray(res?.beam_colors)) setBrowserBeamColors(res.beam_colors)
      if (Array.isArray(res?.cursor_styles)) setBrowserCursorStyles(res.cursor_styles)
      if (Array.isArray(res?.menu_positions)) setBrowserMenuPositions(res.menu_positions)
      if (Array.isArray(res?.chrome_styles)) setBrowserChromeStyles(res.chrome_styles)
      if (Array.isArray(res?.window_control_styles)) {
        setBrowserWindowControlStyles(res.window_control_styles)
      }
      if (res?.config?.overlay) {
        setBrowserOverlay((prev) => ({ ...prev, ...res.config.overlay }))
      }
      if (Array.isArray(res?.default_priority_order)) {
        setBrowserDefaultPriority(res.default_priority_order)
        setBrowserPriority((prev) =>
          prev.length > 0
            ? prev
            : Array.isArray(res?.config?.priority_order) && res.config.priority_order.length > 0
              ? res.config.priority_order
              : res.default_priority_order || [],
        )
      }
    } catch {
      /* ignore when offline */
    }
  }

  useEffect(() => {
    if (!config?.web_search) return
    setSearchEnabled(config.web_search.enabled ?? true)
    setSearchProvider(config.web_search.provider || 'auto')
    setSearxngUrl(config.web_search.searxng_url || '')
    setAllowPrivateSearxng(Boolean(config.web_search.allow_private_searxng))
  }, [config?.web_search])

  useEffect(() => {
    if (config?.browser) {
      setBrowserEnabled(config.browser.enabled ?? true)
      setBrowserBackend(config.browser.backend || 'auto')
      if (Array.isArray(config.browser.priority_order) && config.browser.priority_order.length > 0) {
        setBrowserPriority(config.browser.priority_order)
      }
      setBrowserMode(config.browser.default_mode || 'headless')
      setBrowserBinary(config.browser.binary_path || '')
      setBrowserCdpUrl(config.browser.cdp_url || '')
      setBrowserProxyUrl(config.browser.proxy_url || '')
      setBrowserAllowedDomains(
        Array.isArray(config.browser.allowed_domains)
          ? config.browser.allowed_domains.join(', ')
          : '',
      )
      setBrowserBlockTrackers(config.browser.block_trackers ?? true)
      setBrowserBlockImagesHeadless(config.browser.block_images_in_headless ?? true)
      setBrowserMuteAudioInGui(config.browser.mute_audio_in_gui ?? false)
      setBrowserAllowLocalhost(config.browser.allow_localhost ?? true)
      setBrowserAllowPrivateLan(config.browser.allow_private_lan ?? false)
      setBrowserAutoSpa(config.browser.auto_escalate_spa ?? true)
      setBrowserNoFocusSteal(config.browser.no_focus_steal ?? true)
      setBrowserIdleTimeoutSecs(String(config.browser.idle_timeout_secs ?? 180))
      setBrowserTabSuspendSecs(String(config.browser.tab_suspend_secs ?? 60))
      setBrowserViewportWidth(String(config.browser.viewport_width ?? 1280))
      setBrowserViewportHeight(String(config.browser.viewport_height ?? 800))
      setBrowserSearchEngine(config.browser.search_engine || 'duckduckgo')
      setBrowserRememberSessions(config.browser.remember_sessions ?? true)
      setBrowserSaveHistory(config.browser.save_history ?? true)
      setBrowserStealthFidelity(config.browser.stealth_fidelity ?? true)
      setBrowserDebugLogging(config.browser.debug_logging ?? false)
      setBrowserHeadlessFastEngine(config.browser.headless_fast_engine ?? false)
      setBrowserAutoDomainRouting(config.browser.auto_domain_routing ?? true)
      setBrowserRestoreLastSession(config.browser.restore_last_session ?? false)
      if (config.browser.overlay) {
        setBrowserOverlay((prev) => ({ ...prev, ...config.browser.overlay }))
      }
    }
    void refreshBrowserStatus()
  }, [config?.browser])

  const hasSelectedKey = Boolean(configuredProviders[providerKind])
  const needsKey = activeDesc ? activeDesc.requires_api_key : true

  const selectProvider = (nextKind: string) => {
    setProviderKind(nextKind)
    setApiKey('')
    setProviderStatus('')
    const desc = providers.find((p) => p.id === nextKind)
    if (desc) {
      const sameAsSaved = config?.provider?.kind === nextKind
      const nextUrl = sameAsSaved
        ? config?.provider?.base_url || desc.default_base_url
        : desc.default_base_url
      setBaseUrl(nextUrl)
      setLeadModel(sameAsSaved ? config?.provider?.lead_model || '' : '')
      setFastModel(sameAsSaved ? config?.provider?.fast_model || '' : '')
    }
  }

  const handleStreamingToggle = () => {
    if (onToggleStreaming) {
      onToggleStreaming()
    } else {
      setLocalStreaming((v: boolean) => !v)
    }
  }

  const saveCoreSetup = async (exitAfter = false) => {
    setSaving(true)
    try {
      const resolvedLead = leadModel.trim()
      const resolvedFast = fastModel.trim() || resolvedLead
      await api('/api/setup', {
        method: 'POST',
        body: JSON.stringify({
          provider_kind: providerKind,
          api_key: apiKey.trim() || null,
          base_url: baseUrl.trim(),
          lead_model: resolvedLead,
          fast_model: resolvedFast,
          fallbacks: fallbacksList,
          telegram_bot_token: tgToken.trim() || null,
          telegram_enabled: tgEnabled,
          workspace_dir: workspaceDir.trim(),
          daily_spend_limit_usd: Number(budget || 5),
          policy_mode: policyMode,
          concise_mode: conciseMode,
          auto_clarity: autoClarityEnabled,
          read_less: readLessEnabled,
          enable_streaming: effectiveStreaming,
        }),
      })
      toast(`Saved ${activeDesc?.label || providerKind}`, 'success')
      if (exitAfter) {
        onSaved()
      } else {
        onRefreshBootstrap?.()
      }
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      setSaving(false)
    }
  }

  const saveBrowserConfig = async () => {
    setSavingBrowser(true)
    try {
      const parsedSuspend = Number.parseInt(browserTabSuspendSecs, 10)
      const parsedIdle = Number.parseInt(browserIdleTimeoutSecs, 10)
      const parsedW = Number.parseInt(browserViewportWidth, 10)
      const parsedH = Number.parseInt(browserViewportHeight, 10)
      const allowedList = browserAllowedDomains
        .split(',')
        .map((s: string) => s.trim())
        .filter(Boolean)
      await api('/api/browser/config', {
        method: 'PUT',
        body: JSON.stringify({
          enabled: browserEnabled,
          backend: browserBackend,
          priority_order: browserPriority,
          default_mode: browserMode,
          binary_path: browserBinary,
          cdp_url: browserCdpUrl,
          proxy_url: browserProxyUrl,
          allowed_domains: allowedList,
          allow_localhost: browserAllowLocalhost,
          allow_private_lan: browserAllowPrivateLan,
          block_images_in_headless: browserBlockImagesHeadless,
          block_trackers: browserBlockTrackers,
          mute_audio_in_gui: browserMuteAudioInGui,
          auto_escalate_spa: browserAutoSpa,
          no_focus_steal: browserNoFocusSteal,
          idle_timeout_secs: Number.isFinite(parsedIdle) && parsedIdle >= 30 ? parsedIdle : 180,
          tab_suspend_secs: Number.isFinite(parsedSuspend) && parsedSuspend >= 0 ? parsedSuspend : 60,
          viewport_width: Number.isFinite(parsedW) && parsedW >= 320 ? parsedW : 1280,
          viewport_height: Number.isFinite(parsedH) && parsedH >= 320 ? parsedH : 800,
          search_engine: browserSearchEngine,
          remember_sessions: browserRememberSessions,
          save_history: browserSaveHistory,
          stealth_fidelity: browserStealthFidelity,
          debug_logging: browserDebugLogging,
          headless_fast_engine: browserHeadlessFastEngine,
          auto_domain_routing: browserAutoDomainRouting,
          restore_last_session: browserRestoreLastSession,
          overlay: browserOverlay,
        }),
      })
      await refreshBrowserStatus()
      toast('Saved browser settings', 'success')
      onRefreshBootstrap?.()
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      setSavingBrowser(false)
    }
  }

  const moveBrowserPriority = (idx: number, delta: -1 | 1) => {
    setBrowserPriority((prev) => {
      const nextIdx = idx + delta
      if (nextIdx < 0 || nextIdx >= prev.length) return prev
      const copy = [...prev]
      const [item] = copy.splice(idx, 1)
      copy.splice(nextIdx, 0, item)
      return copy
    })
  }

  const removeBrowserPriority = (id: string) => {
    setBrowserPriority((prev) => (prev.length <= 1 ? prev : prev.filter((item) => item !== id)))
  }

  const addBrowserPriority = (id: string) => {
    const clean = id.trim()
    if (!clean) return
    setBrowserPriority((prev) => (prev.includes(clean) ? prev : [...prev, clean]))
    setBrowserAddEngine('')
  }

  const PAGE_STATUS_HINT: Record<string, { label: string; accent?: boolean } | undefined> = {
    providers: needsKey && !hasSelectedKey ? { label: 'Setup', accent: true } : undefined,
    mcp_lsp: mcpServers.length > 0 ? { label: `${mcpServers.length}` } : undefined,
    zbrowser_engine: browserStatus?.running ? { label: 'Live', accent: true } : undefined,
  }

  const activeMode: 'dark' | 'light' = ui?.mode === 'light' ? 'light' : 'dark'
  const themeTransition = ui?.motion?.theme_transition || 'circle-blur'

  const PAGE_RENDERERS: Record<string, () => ReactNode> = {
    providers: () => (
      <ProvidersSettingsPanel
        providers={providers}
        cliAgents={cliAgents}
        openaiCodexOAuth={openaiCodexOAuth}
        configuredProviders={configuredProviders}
        providerKeyPreviews={providerKeyPreviews}
        activeProviderKind={config?.provider?.kind || providerKind}
        activeLeadModel={config?.provider?.lead_model || ''}
        providerKind={providerKind}
        activeDesc={activeDesc}
        apiKey={apiKey}
        setApiKey={setApiKey}
        baseUrl={baseUrl}
        setBaseUrl={setBaseUrl}
        fallbacks={fallbacksList}
        onFallbacksUpdated={setFallbacksList}
        providerStatus={providerStatus}
        setProviderStatus={setProviderStatus}
        effectiveStreaming={effectiveStreaming}
        onToggleStreaming={handleStreamingToggle}
        saving={saving}
        onSelectProvider={selectProvider}
        onSave={saveCoreSetup}
        onVaultChanged={onRefreshBootstrap}
        toast={toast}
      />
    ),

    workspace: () => (
      <div className="flex flex-col gap-6">
        <SettingsGroup title="Workspace">
          <SettingsPanel padded>
            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
              <SettingsField
                label="Root directory"
                value={workspaceDir}
                onChange={setWorkspaceDir}
                placeholder="."
                mono
              />
              <SettingsField
                label="Daily limit (USD)"
                value={budget}
                onChange={setBudget}
                placeholder="5"
                mono
              />
            </div>
          </SettingsPanel>
        </SettingsGroup>

        <SettingsGroup title="Execution policy">
          <SettingsPanel>
            <div className="divide-y divide-[var(--border)]">
              {effectivePolicyOptions.map((opt) => {
                const selected = policyMode === opt.value
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => setPolicyMode(opt.value)}
                    className={cn(
                      'flex w-full cursor-pointer items-center justify-between gap-4 px-4 py-3 text-left transition-colors',
                      selected
                        ? 'bg-[color-mix(in_srgb,var(--accent)_7%,var(--card))]'
                        : 'hover:bg-[var(--card)]/70',
                    )}
                  >
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium text-[var(--fg)]">{opt.label}</div>
                      {opt.hint ? (
                        <div className="mt-0.5 text-[11.5px] text-[var(--muted)]">{opt.hint}</div>
                      ) : null}
                    </div>
                    <span
                      className={cn(
                        'flex h-4 w-4 shrink-0 items-center justify-center rounded-full border transition-colors',
                        selected
                          ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                          : 'border-[var(--border-strong)] bg-[var(--bg)]',
                      )}
                    >
                      {selected ? <Check size={10} strokeWidth={3} /> : null}
                    </span>
                  </button>
                )
              })}
            </div>
          </SettingsPanel>
        </SettingsGroup>

        <SettingsGroup title="Streaming">
          <SettingsPanel>
            <SettingsToggleRow
              title="Stream responses"
              checked={effectiveStreaming}
              onToggle={handleStreamingToggle}
            />
            <div className="flex justify-end border-t border-[var(--border)] px-4 py-3">
              <button
                type="button"
                disabled={saving}
                onClick={() => saveCoreSetup(false)}
                className="z-btn z-btn-primary z-btn-sm"
              >
                <Check size={13} /> {saving ? 'Saving…' : 'Save'}
              </button>
            </div>
          </SettingsPanel>
        </SettingsGroup>
      </div>
    ),

    zmode: () => (
      <ZModeSettingsPanel
        zmodes={effectiveZModes}
        zmode={zmode}
        zmodeCustomized={zmodeCustomized}
        conciseModes={effectiveConciseModes}
        conciseMode={conciseMode}
        autoClarityEnabled={autoClarityEnabled}
        readLessEnabled={readLessEnabled}
        saving={savingConcise}
        onSelectZMode={onSelectZMode ? (m) => void applyZModeSelection(m) : undefined}
        onUpdateConcise={(patch) => void applyConcisePatch(patch)}
        onCustomizeConciseButton={onCustomizeConciseButton}
      />
    ),

    economy: () => (
      <TokenEconomyPanel
        toast={toast}
        syncKey={`${zmode}:${zmodeCustomized ? '1' : '0'}`}
        onEconomyConfigChanged={(customized) => {
          if (typeof customized === 'boolean') onZModeCustomizedChange?.(customized)
        }}
      />
    ),

    notifications: () => (
      <ToastSettingsPanel
        initialConfig={config?.notifications}
        onConfigUpdated={onNotificationsUpdated}
        toast={toast}
      />
    ),
    autocomplete: () => <AutocompleteSettingsPanel toast={toast} />,
    tts: () => <TtsSettingsPanel toast={toast} />,
    stt: () => <SttSettingsPanel toast={toast} />,

    telegram: () => (
      <SettingsGroup
        title="Bot"
        action={
          <SettingsBadge
            label={hasTelegram ? 'Saved' : 'Not set'}
            tone={!hasTelegram ? 'accent' : 'neutral'}
          />
        }
      >
        <SettingsPanel>
          <div className="p-4">
            <SettingsField
              label="Bot token"
              hint={hasTelegram ? 'Blank keeps saved' : '@BotFather'}
              type="password"
              value={tgToken}
              onChange={setTgToken}
              placeholder="123456:AAH…"
              mono
            />
          </div>
          <div className="border-t border-[var(--border)]">
            <SettingsToggleRow
              title="Start on boot"
              checked={tgEnabled}
              onToggle={() => setTgEnabled((v) => !v)}
            />
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] px-4 py-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                className="z-btn z-btn-secondary z-btn-sm"
                onClick={async () => {
                  setTgStatus('Checking…')
                  try {
                    const res = await api('/api/setup/verify-telegram', {
                      method: 'POST',
                      body: JSON.stringify({ token: tgToken.trim() || null }),
                    })
                    setTgStatus(`@${res.username || res.first_name}`)
                  } catch (e: any) {
                    setTgStatus(e.message)
                  }
                }}
              >
                Verify
              </button>
              {tgStatus ? (
                <span className="font-mono text-[11.5px] text-[var(--muted)]">{tgStatus}</span>
              ) : null}
            </div>
            <button
              type="button"
              disabled={saving}
              onClick={() => saveCoreSetup(false)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {saving ? 'Saving…' : 'Save'}
            </button>
          </div>
        </SettingsPanel>
      </SettingsGroup>
    ),

    zsearch: () => (
      <div className="flex flex-col gap-6">
        <SettingsGroup
          title="Search"
          action={
            <SettingsBadge
              label={searchEnabled ? 'Enabled' : 'Disabled'}
              tone={searchEnabled ? 'accent' : 'neutral'}
            />
          }
        >
          <SettingsPanel>
            <SettingsToggleRow
              title="Enable web search"
              checked={searchEnabled}
              onToggle={() => setSearchEnabled((v: boolean) => !v)}
            />
            <div className="grid grid-cols-1 gap-3.5 border-t border-[var(--border)] p-4 sm:grid-cols-2">
              <div className="flex flex-col gap-1.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Backend</span>
                <ZenkoSelect
                  ariaLabel="Web Search Backend Cascade"
                  value={searchProvider}
                  onChange={setSearchProvider}
                  options={webSearchProviders.map((p) => ({ value: p.id, label: p.label }))}
                />
              </div>
              <SettingsField
                label="SearXNG URL"
                hint="Optional"
                value={searxngUrl}
                onChange={setSearxngUrl}
                placeholder="http://127.0.0.1:8080"
                mono
              />
            </div>
            <div className="border-t border-[var(--border)]">
              <SettingsToggleRow
                title="Allow localhost / LAN SearXNG"
                checked={allowPrivateSearxng}
                onToggle={() => setAllowPrivateSearxng((v) => !v)}
              />
            </div>
          </SettingsPanel>
        </SettingsGroup>

        <SettingsGroup title="API keys">
          <SettingsPanel>
            <div className="grid grid-cols-1 gap-3.5 p-4 sm:grid-cols-2">
              <SettingsField
                label="Tavily"
                hint={hasTavilySearchKey ? 'Saved' : 'Optional'}
                type="password"
                value={tavilyKey}
                onChange={setTavilyKey}
                placeholder="tvly-…"
                mono
              />
              <SettingsField
                label="Brave Search"
                hint={hasBraveSearchKey ? 'Saved' : 'Optional'}
                type="password"
                value={braveKey}
                onChange={setBraveKey}
                placeholder="BSA…"
                mono
              />
            </div>
            <div className="flex justify-end border-t border-[var(--border)] px-4 py-3">
              <button
                type="button"
                disabled={savingSearch}
                onClick={async () => {
                  setSavingSearch(true)
                  try {
                    await api('/api/web-search', {
                      method: 'PUT',
                      body: JSON.stringify({
                        enabled: searchEnabled,
                        provider: searchProvider,
                        searxng_url: searxngUrl,
                        allow_private_searxng: allowPrivateSearxng,
                        tavily_api_key: tavilyKey.trim() || null,
                        brave_api_key: braveKey.trim() || null,
                      }),
                    })
                    setTavilyKey('')
                    setBraveKey('')
                    toast('Saved web search', 'success')
                    onRefreshBootstrap?.()
                  } catch (e: any) {
                    toast(e.message, 'error')
                  } finally {
                    setSavingSearch(false)
                  }
                }}
                className="z-btn z-btn-primary z-btn-sm"
              >
                <Check size={13} /> {savingSearch ? 'Saving…' : 'Save'}
              </button>
            </div>
          </SettingsPanel>
        </SettingsGroup>
      </div>
    ),

    mcp_lsp: () => (
      <div className="flex flex-col gap-6">
        <SettingsGroup
          title="MCP servers"
          action={
            <button
              type="button"
              onClick={() => setMcpAddOpen((o) => !o)}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              {mcpAddOpen ? <X size={12} /> : <Plus size={12} />}
              <span>{mcpAddOpen ? 'Cancel' : 'Add'}</span>
            </button>
          }
        >
          <div className="flex flex-col gap-3">
            {mcpAddOpen ? (
              <SettingsPanel>
                <div className="flex flex-col gap-3.5 p-4">
                  <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                    <SettingsField
                      label="Name"
                      value={mcpName}
                      onChange={setMcpName}
                      placeholder="github"
                      mono
                    />
                    <div className="flex flex-col gap-1.5">
                      <span className="text-[12px] font-medium text-[var(--fg)]">Transport</span>
                      <ZenkoSelect
                        ariaLabel="MCP Transport"
                        value={mcpTransport}
                        onChange={(v) => setMcpTransport(v as 'stdio' | 'http')}
                        options={[
                          { value: 'stdio', label: 'stdio', hint: 'Subprocess' },
                          { value: 'http', label: 'http', hint: 'Streamable HTTP' },
                        ]}
                      />
                    </div>
                  </div>
                  {mcpTransport === 'stdio' ? (
                    <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                      <SettingsField
                        label="Command"
                        value={mcpCommand}
                        onChange={setMcpCommand}
                        placeholder="npx"
                        mono
                      />
                      <SettingsField
                        label="Arguments"
                        value={mcpArgs}
                        onChange={setMcpArgs}
                        placeholder="-y @modelcontextprotocol/server-…"
                        mono
                      />
                    </div>
                  ) : (
                    <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                      <SettingsField
                        label="URL"
                        value={mcpUrl}
                        onChange={setMcpUrl}
                        placeholder="https://mcp.linear.app/mcp"
                        mono
                      />
                      <SettingsField
                        label="Auth vault key"
                        hint="Optional"
                        value={mcpAuthSecret}
                        onChange={setMcpAuthSecret}
                        placeholder="MCP_TOKEN"
                        mono
                      />
                    </div>
                  )}
                  <div className="flex flex-wrap items-center gap-4 text-[12px] text-[var(--muted)]">
                    <div className="w-52">
                      <ZenkoSelect
                        ariaLabel="MCP Tool Risk Level"
                        value={mcpRisk}
                        onChange={setMcpRisk}
                        options={[
                          { value: '', label: 'Risk: Moderate' },
                          { value: 'safe', label: 'Risk: Safe' },
                          { value: 'dangerous', label: 'Risk: Dangerous' },
                        ]}
                      />
                    </div>
                    <label className="flex cursor-pointer items-center gap-2 text-[var(--fg)]">
                      <SettingsSwitch
                        label="Parallel calls"
                        checked={mcpParallel}
                        onToggle={() => setMcpParallel((v) => !v)}
                      />
                      <span>Parallel</span>
                    </label>
                    {mcpTransport === 'http' ? (
                      <label className="flex cursor-pointer items-center gap-2 text-[var(--fg)]">
                        <SettingsSwitch
                          label="Allow local URL"
                          checked={mcpAllowPrivate}
                          onToggle={() => setMcpAllowPrivate((v) => !v)}
                        />
                        <span>Local / LAN</span>
                      </label>
                    ) : null}
                  </div>
                </div>
                <div className="flex justify-end border-t border-[var(--border)] px-4 py-3">
                  <button
                    type="button"
                    disabled={!mcpName.trim() || mcpBusy === '__add__'}
                    onClick={async () => {
                      setMcpBusy('__add__')
                      try {
                        const res = await api<{ servers: McpServerStatus[]; sync_error?: string | null }>(
                          '/api/mcp/servers',
                          {
                            method: 'POST',
                            body: JSON.stringify({
                              name: mcpName.trim(),
                              enabled: true,
                              transport: mcpTransport,
                              command: mcpCommand.trim(),
                              args: splitShellArgs(mcpArgs),
                              url: mcpUrl.trim(),
                              auth_header_secret: mcpAuthSecret.trim() || null,
                              risk_override: mcpRisk || null,
                              supports_parallel: mcpParallel,
                              allow_private_url: mcpAllowPrivate,
                              sync: true,
                            }),
                          },
                        )
                        onMcpUpdated?.(res.servers || [])
                        setMcpAddOpen(false)
                        setMcpName('')
                        setMcpCommand('')
                        setMcpArgs('')
                        setMcpUrl('')
                        setMcpAuthSecret('')
                        toast(
                          res.sync_error ? `Saved (sync: ${res.sync_error})` : 'Saved & synced',
                          res.sync_error ? 'info' : 'success',
                        )
                      } catch (e: any) {
                        toast(e.message, 'error')
                      } finally {
                        setMcpBusy(null)
                      }
                    }}
                    className="z-btn z-btn-primary z-btn-sm"
                  >
                    {mcpBusy === '__add__' ? 'Syncing…' : 'Save & sync'}
                  </button>
                </div>
              </SettingsPanel>
            ) : null}

            {mcpServers.length === 0 ? (
              <SettingsPanel>
                <div className="px-4 py-6 text-center text-[12px] text-[var(--muted)]">
                  No MCP servers configured.
                </div>
              </SettingsPanel>
            ) : (ui?.components.workspace_views?.mcp_servers_style || 'uistacks_mcp_servers') ===
              'uistacks_mcp_servers' ? (
              <UiStacksMcpServers
                servers={mcpServers}
                busyName={mcpBusy}
                onToggle={async (srv) => {
                  setMcpBusy(srv.name)
                  try {
                    const res = await api<{ servers: McpServerStatus[]; sync_error?: string | null }>(
                      `/api/mcp/servers/${encodeURIComponent(srv.name)}/toggle`,
                      { method: 'POST', body: JSON.stringify({ enabled: !srv.enabled }) },
                    )
                    onMcpUpdated?.(res.servers || [])
                    toast(
                      res.sync_error
                        ? `Updated ${srv.name} (${res.sync_error})`
                        : `${srv.name} ${srv.enabled ? 'disabled' : 'enabled'}`,
                      res.sync_error ? 'info' : 'success',
                    )
                  } catch (e: any) {
                    toast(e.message, 'error')
                  } finally {
                    setMcpBusy(null)
                  }
                }}
                onSync={async (srv) => {
                  setMcpBusy(srv.name)
                  try {
                    const res = await api<{ servers: McpServerStatus[] }>(
                      `/api/mcp/servers/${encodeURIComponent(srv.name)}/sync`,
                      { method: 'POST' },
                    )
                    onMcpUpdated?.(res.servers || [])
                    toast(`Synced ${srv.name}`, 'success')
                  } catch (e: any) {
                    toast(e.message, 'error')
                  } finally {
                    setMcpBusy(null)
                  }
                }}
                onDelete={async (name) => {
                  setMcpBusy(name)
                  try {
                    const res = await api<{ servers: McpServerStatus[] }>(
                      `/api/mcp/servers/${encodeURIComponent(name)}`,
                      { method: 'DELETE' },
                    )
                    onMcpUpdated?.(res.servers || [])
                    toast(`Removed ${name}`, 'info')
                  } catch (e: any) {
                    toast(e.message, 'error')
                  } finally {
                    setMcpBusy(null)
                  }
                }}
              />
            ) : (
              <SettingsPanel>
                <div className="divide-y divide-[var(--border)]">
                  {mcpServers.map((srv) => (
                    <div key={srv.name} className="flex flex-col gap-2 px-4 py-3">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <button
                          type="button"
                          onClick={() => setExpandedMcp(expandedMcp === srv.name ? null : srv.name)}
                          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
                        >
                          <span className="truncate font-mono text-[12.5px] font-medium text-[var(--fg)]">
                            {srv.name}
                          </span>
                          <SettingsBadge label={srv.transport} />
                          <span className="text-[11.5px] tabular-nums text-[var(--muted)]">
                            {srv.enabled ? `${srv.tool_count} tools` : 'Off'}
                          </span>
                        </button>
                        <div className="flex shrink-0 items-center gap-1">
                          <button
                            type="button"
                            disabled={mcpBusy === srv.name}
                            onClick={async () => {
                              setMcpBusy(srv.name)
                              try {
                                const res = await api<{ servers: McpServerStatus[]; sync_error?: string | null }>(
                                  `/api/mcp/servers/${encodeURIComponent(srv.name)}/toggle`,
                                  { method: 'POST', body: JSON.stringify({ enabled: !srv.enabled }) },
                                )
                                onMcpUpdated?.(res.servers || [])
                                toast(`${srv.name} ${srv.enabled ? 'disabled' : 'enabled'}`, 'success')
                              } catch (e: any) {
                                toast(e.message, 'error')
                              } finally {
                                setMcpBusy(null)
                              }
                            }}
                            className="z-btn z-btn-secondary z-btn-sm"
                          >
                            {srv.enabled ? 'On' : 'Off'}
                          </button>
                          <button
                            type="button"
                            disabled={mcpBusy === srv.name}
                            onClick={async () => {
                              setMcpBusy(srv.name)
                              try {
                                const res = await api<{ servers: McpServerStatus[] }>(
                                  `/api/mcp/servers/${encodeURIComponent(srv.name)}/sync`,
                                  { method: 'POST' },
                                )
                                onMcpUpdated?.(res.servers || [])
                                toast(`Synced ${srv.name}`, 'success')
                              } catch (e: any) {
                                toast(e.message, 'error')
                              } finally {
                                setMcpBusy(null)
                              }
                            }}
                            className="z-btn z-btn-ghost z-btn-sm px-2"
                            title="Sync tools"
                          >
                            <RefreshCw size={12} className={mcpBusy === srv.name ? 'animate-spin' : ''} />
                          </button>
                          <button
                            type="button"
                            disabled={mcpBusy === srv.name}
                            onClick={async () => {
                              setMcpBusy(srv.name)
                              try {
                                const res = await api<{ servers: McpServerStatus[] }>(
                                  `/api/mcp/servers/${encodeURIComponent(srv.name)}`,
                                  { method: 'DELETE' },
                                )
                                onMcpUpdated?.(res.servers || [])
                                toast(`Removed ${srv.name}`, 'info')
                              } catch (e: any) {
                                toast(e.message, 'error')
                              } finally {
                                setMcpBusy(null)
                              }
                            }}
                            className="z-btn z-btn-ghost z-btn-sm px-2 text-[var(--muted)] hover:text-[var(--destructive)]"
                            title="Remove"
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      </div>
                      {srv.last_error ? (
                        <div className="font-mono text-[11px] [overflow-wrap:anywhere] text-[var(--accent)]">
                          {srv.last_error}
                        </div>
                      ) : null}
                      {expandedMcp === srv.name && srv.tools.length > 0 ? (
                        <div className="flex flex-wrap gap-1.5 border-t border-[var(--border)] pt-2">
                          {srv.tools.map((t) => (
                            <span
                              key={t}
                              className="rounded-[4px] border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]"
                            >
                              {t}
                            </span>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  ))}
                </div>
              </SettingsPanel>
            )}
          </div>
        </SettingsGroup>

        <SettingsGroup
          title="LSP pool"
          action={
            <>
              <SettingsBadge
                label={`${lspActive.length} active`}
                tone={lspActive.length > 0 ? 'accent' : 'neutral'}
              />
              {lspActive.length > 0 ? (
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await api('/api/lsp/stop', { method: 'POST' })
                      onLspUpdated?.([])
                      toast('Stopped LSP pool', 'info')
                    } catch (e: any) {
                      toast(e.message, 'error')
                    }
                  }}
                  className="z-btn z-btn-ghost z-btn-sm"
                >
                  Stop
                </button>
              ) : null}
            </>
          }
        >
          <SettingsPanel>
            <div className="divide-y divide-[var(--border)]">
              {lspRegistry.map((lang) => {
                const running = lspActive.some((a) => a.server_id === lang.id && a.running)
                return (
                  <div
                    key={lang.id}
                    className="flex items-center justify-between gap-3 px-4 py-2.5 text-[12.5px]"
                  >
                    <div className="flex min-w-0 items-center gap-2">
                      <span className="font-medium text-[var(--fg)]">{lang.label}</span>
                      <span className="truncate font-mono text-[11.5px] text-[var(--muted)]">
                        {lang.command}
                      </span>
                    </div>
                    <SettingsBadge label={running ? 'Running' : 'Idle'} tone={running ? 'accent' : 'neutral'} />
                  </div>
                )
              })}
            </div>
          </SettingsPanel>
        </SettingsGroup>
      </div>
    ),

    zbrowser_engine: () => {
      const effectiveEngineOpts =
        browserEngines.length > 0
          ? [
              { value: 'auto', label: 'Auto' },
              ...browserEngines.map((eng) => ({
                value: eng.id,
                label: eng.label,
                hint: browserStatus?.available_backends?.includes(eng.id) ? 'ready' : undefined,
              })),
            ]
          : browserEngineOptions.length > 0
            ? browserEngineOptions.map((o) => ({ value: o.value, label: o.label, hint: o.hint }))
            : [{ value: 'auto', label: 'Auto' }]

      const effectiveLaunchOpts =
        browserLaunchModeOptions.length > 0
          ? [
              ...browserLaunchModeOptions.map((o) => ({ value: o.value, label: o.label, hint: o.hint })),
              { value: 'attach', label: 'Attach (CDP)' },
            ]
          : [
              { value: 'headless', label: 'Headless' },
              { value: 'gui', label: 'GUI' },
              { value: 'attach', label: 'Attach (CDP)' },
            ]

      const browserToggleItems: ReadonlyArray<{
        label: string
        checked: boolean
        toggle: () => void
      }> = [
        {
          label: 'Auto-escalate JS SPAs',
          checked: browserAutoSpa,
          toggle: () => setBrowserAutoSpa((v: boolean) => !v),
        },
        {
          label: 'Block trackers (headless)',
          checked: browserBlockTrackers,
          toggle: () => setBrowserBlockTrackers((v: boolean) => !v),
        },
        {
          label: 'Block images (headless)',
          checked: browserBlockImagesHeadless,
          toggle: () => setBrowserBlockImagesHeadless((v: boolean) => !v),
        },
        {
          label: 'Mute audio (GUI)',
          checked: browserMuteAudioInGui,
          toggle: () => setBrowserMuteAudioInGui((v: boolean) => !v),
        },
        {
          label: 'Prevent focus steal',
          checked: browserNoFocusSteal,
          toggle: () => setBrowserNoFocusSteal((v: boolean) => !v),
        },
        {
          label: 'Allow localhost',
          checked: browserAllowLocalhost,
          toggle: () => setBrowserAllowLocalhost((v: boolean) => !v),
        },
        {
          label: 'Remember Me & persistent logins',
          checked: browserRememberSessions,
          toggle: () => setBrowserRememberSessions((v: boolean) => !v),
        },
        {
          label: 'Save browsing history',
          checked: browserSaveHistory,
          toggle: () => setBrowserSaveHistory((v: boolean) => !v),
        },
        {
          label: 'Standard browser fidelity (non-AI detection)',
          checked: browserStealthFidelity,
          toggle: () => setBrowserStealthFidelity((v: boolean) => !v),
        },
        {
          label: 'Fast zero-paint headless engine (Lightpanda / Moli / Obscura)',
          checked: browserHeadlessFastEngine,
          toggle: () => setBrowserHeadlessFastEngine((v: boolean) => !v),
        },
        {
          label: 'Auto-route DRM & Chrome-first studios (Figma, Docs, Netflix)',
          checked: browserAutoDomainRouting,
          toggle: () => setBrowserAutoDomainRouting((v: boolean) => !v),
        },
        {
          label: 'Restore open tabs on GUI relaunch',
          checked: browserRestoreLastSession,
          toggle: () => setBrowserRestoreLastSession((v: boolean) => !v),
        },
        {
          label: 'Verbose media & network debug logging',
          checked: browserDebugLogging,
          toggle: () => setBrowserDebugLogging((v: boolean) => !v),
        },
        {
          label: 'Allow private LAN',
          checked: browserAllowPrivateLan,
          toggle: () => setBrowserAllowPrivateLan((v: boolean) => !v),
        },
      ]

      return (
        <div className="flex flex-col gap-6">
          <SettingsGroup
            title="Runtime"
            action={
              <SettingsBadge
                label={browserEnabled ? (browserStatus?.running ? 'Running' : 'Hibernated') : 'Disabled'}
                tone={browserStatus?.running ? 'accent' : 'neutral'}
              />
            }
          >
            <SettingsPanel>
              <SettingsToggleRow
                title="Enable browser"
                checked={browserEnabled}
                onToggle={() => setBrowserEnabled((v: boolean) => !v)}
              />
              <div className="border-t border-[var(--border)] p-4">
                <BrowserBeamFrame
                  overlay={browserOverlay}
                  active={Boolean(browserStatus?.running)}
                  borderRadius={8}
                >
                  <div className="flex flex-col gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 text-[12px]">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2 font-mono text-[11.5px] text-[var(--fg)]">
                        <span>
                          {browserStatus?.running
                            ? `${browserStatus.backend || 'cdp'} · ${browserStatus.mode} · ${browserStatus.tab_count} tabs`
                            : `Hibernated · 0 MB${browserStatus?.available_backends?.length ? ` · ${browserStatus.available_backends.join(', ')}` : ''}`}
                        </span>
                        {browserStatus?.running &&
                          (typeof browserStatus.pss_mb === 'number' || typeof browserStatus.rss_mb === 'number') ? (
                          <SettingsBadge
                            label={`${browserStatus.pss_mb ?? browserStatus.rss_mb} MB`}
                            tone="accent"
                          />
                        ) : null}
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        {(
                          [
                            { act: 'show', label: 'GUI' },
                            { act: 'hide', label: 'Headless' },
                            { act: 'devtools', label: 'DevTools' },
                            { act: 'trim_memory', label: 'Trim RAM' },
                            { act: 'suspend_idle', label: 'Suspend' },
                            { act: 'close', label: 'Close' },
                          ] as const
                        ).map(({ act, label }) => (
                          <button
                            key={act}
                            type="button"
                            disabled={browserActionBusy !== null}
                            onClick={async () => {
                              setBrowserActionBusy(act)
                              try {
                                await api('/api/browser/action', {
                                  method: 'POST',
                                  body: JSON.stringify({ action: act }),
                                })
                                await refreshBrowserStatus()
                                toast(`Browser ${label} ok`, 'success')
                              } catch (e: any) {
                                toast(e.message, 'error')
                              } finally {
                                setBrowserActionBusy(null)
                              }
                            }}
                            className="z-btn z-btn-secondary z-btn-sm"
                          >
                            {browserActionBusy === act ? '…' : label}
                          </button>
                        ))}
                      </div>
                    </div>

                    {browserStatus?.running && browserStatus.pending_dialog ? (
                      <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--accent)] bg-[var(--surface)] px-3 py-2 text-[11.5px]">
                        <span className="truncate font-mono text-[var(--fg)]">
                          {browserStatus.pending_dialog.dialog_type}: &ldquo;{browserStatus.pending_dialog.message}&rdquo;
                        </span>
                        <div className="flex items-center gap-1.5">
                          {(
                            [
                              { act: 'dialog_accept', label: 'Accept' },
                              { act: 'dialog_dismiss', label: 'Dismiss' },
                            ] as const
                          ).map(({ act, label }) => (
                            <button
                              key={act}
                              type="button"
                              disabled={browserActionBusy !== null}
                              onClick={async () => {
                                setBrowserActionBusy(act)
                                try {
                                  await api('/api/browser/action', {
                                    method: 'POST',
                                    body: JSON.stringify({ action: act }),
                                  })
                                  await refreshBrowserStatus()
                                  toast(`${label}ed`, 'success')
                                } catch (e: any) {
                                  toast(e.message, 'error')
                                } finally {
                                  setBrowserActionBusy(null)
                                }
                              }}
                              className="z-btn z-btn-secondary z-btn-sm"
                            >
                              {label}
                            </button>
                          ))}
                        </div>
                      </div>
                    ) : null}

                    {browserStatus?.running && Array.isArray(browserStatus.tabs) && browserStatus.tabs.length > 0 ? (
                      <div className="divide-y divide-[var(--border)] border-t border-[var(--border)] pt-1.5">
                        {browserStatus.tabs.map((tab) => (
                          <div
                            key={tab.id}
                            className="flex items-center justify-between gap-2 py-1.5 font-mono text-[11px]"
                          >
                            <span className="min-w-0 truncate text-[var(--fg)]">
                              <span style={{ color: tab.active ? 'var(--accent)' : 'var(--muted)' }}>
                                [{tab.index}]
                              </span>{' '}
                              {tab.title || tab.url || 'about:blank'}
                            </span>
                            <span className="shrink-0 text-[10.5px] text-[var(--muted)]">
                              {tab.workspace || 'default'}
                              {tab.suspended ? ' · suspended' : ''}
                            </span>
                          </div>
                        ))}
                      </div>
                    ) : null}
                  </div>
                </BrowserBeamFrame>
              </div>
            </SettingsPanel>
          </SettingsGroup>

          <SettingsGroup
            title="Engine"
            action={
              browserDefaultPriority.length > 0 ? (
                <button
                  type="button"
                  onClick={() => setBrowserPriority([...browserDefaultPriority])}
                  className="z-btn z-btn-ghost z-btn-sm"
                >
                  <RotateCcw size={11.5} /> Reset order
                </button>
              ) : undefined
            }
          >
            <SettingsPanel padded className="flex flex-col gap-3.5">
              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <div className="flex flex-col gap-1.5">
                  <span className="text-[12px] font-medium text-[var(--fg)]">Backend</span>
                  <ZenkoSelect
                    ariaLabel="Browser Rendering Engine"
                    value={browserBackend}
                    onChange={setBrowserBackend}
                    options={effectiveEngineOpts}
                  />
                </div>
                <div className="flex flex-col gap-1.5">
                  <span className="text-[12px] font-medium text-[var(--fg)]">Launch mode</span>
                  <ZenkoSelect
                    ariaLabel="Browser Default Mode"
                    value={browserMode}
                    onChange={setBrowserMode}
                    options={effectiveLaunchOpts}
                  />
                </div>
              </div>

              <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                {browserPriority.map((id, idx) => {
                  const meta = browserEngines.find((e) => e.id === id)
                  const ready = Boolean(browserStatus?.available_backends?.includes(id))
                  return (
                    <div
                      key={id}
                      className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="w-4 shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]">
                          {idx + 1}.
                        </span>
                        <span className="truncate font-medium text-[var(--fg)]">{meta?.label || id}</span>
                        <SettingsBadge label={ready ? 'Ready' : 'Missing'} tone={ready ? 'accent' : 'neutral'} />
                      </div>
                      <div className="flex shrink-0 items-center gap-0.5">
                        <button
                          type="button"
                          aria-label={`Move ${id} up`}
                          disabled={idx === 0}
                          onClick={() => moveBrowserPriority(idx, -1)}
                          className="z-btn z-btn-ghost z-btn-sm px-1.5"
                        >
                          <ChevronUp size={12} />
                        </button>
                        <button
                          type="button"
                          aria-label={`Move ${id} down`}
                          disabled={idx === browserPriority.length - 1}
                          onClick={() => moveBrowserPriority(idx, 1)}
                          className="z-btn z-btn-ghost z-btn-sm px-1.5"
                        >
                          <ChevronDown size={12} />
                        </button>
                        <button
                          type="button"
                          aria-label={`Remove ${id}`}
                          disabled={browserPriority.length <= 1}
                          onClick={() => removeBrowserPriority(id)}
                          className="z-btn z-btn-ghost z-btn-sm px-1.5"
                        >
                          <X size={12} />
                        </button>
                      </div>
                    </div>
                  )
                })}
              </div>

              {(() => {
                const availableToAdd = browserEngines.filter((eng) => !browserPriority.includes(eng.id))
                if (availableToAdd.length === 0) return null
                const selectedAdd = browserAddEngine || availableToAdd[0].id
                return (
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="min-w-0 flex-1">
                      <ZenkoSelect
                        ariaLabel="Add browser engine"
                        value={selectedAdd}
                        onChange={setBrowserAddEngine}
                        options={availableToAdd.map((eng) => ({
                          value: eng.id,
                          label: eng.label,
                          hint: browserStatus?.available_backends?.includes(eng.id) ? 'ready' : eng.category,
                        }))}
                      />
                    </div>
                    <button
                      type="button"
                      onClick={() => addBrowserPriority(selectedAdd)}
                      className="z-btn z-btn-secondary z-btn-sm shrink-0"
                    >
                      <Plus size={12} /> Add
                    </button>
                  </div>
                )
              })()}
            </SettingsPanel>
          </SettingsGroup>

          <SettingsGroup title="Limits & guards">
            <SettingsPanel>
              <div className="flex flex-col gap-3.5 p-4">
                <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                  <SettingsField
                    label="Binary path"
                    hint="Optional"
                    value={browserBinary}
                    onChange={setBrowserBinary}
                    placeholder={browserStatus?.binary_path || 'Auto'}
                    mono
                  />
                  <SettingsField
                    label="CDP URL"
                    hint="Optional"
                    value={browserCdpUrl}
                    onChange={setBrowserCdpUrl}
                    placeholder="http://127.0.0.1:9222"
                    mono
                  />
                  <SettingsField
                    label="Proxy URL"
                    hint="Optional"
                    value={browserProxyUrl}
                    onChange={setBrowserProxyUrl}
                    placeholder="http://127.0.0.1:8080"
                    mono
                  />
                  <SettingsField
                    label="Allowed domains"
                    hint="Blank = any"
                    value={browserAllowedDomains}
                    onChange={setBrowserAllowedDomains}
                    placeholder="docs.rs, *.github.com"
                    mono
                  />
                </div>
                <div className="grid grid-cols-2 gap-3.5 sm:grid-cols-4">
                  <SettingsField
                    label="Suspend (s)"
                    value={browserTabSuspendSecs}
                    onChange={setBrowserTabSuspendSecs}
                    placeholder="60"
                    mono
                  />
                  <SettingsField
                    label="Hibernate (s)"
                    value={browserIdleTimeoutSecs}
                    onChange={setBrowserIdleTimeoutSecs}
                    placeholder="180"
                    mono
                  />
                  <SettingsField
                    label="Width"
                    value={browserViewportWidth}
                    onChange={setBrowserViewportWidth}
                    placeholder="1280"
                    mono
                  />
                  <SettingsField
                    label="Height"
                    value={browserViewportHeight}
                    onChange={setBrowserViewportHeight}
                    placeholder="800"
                    mono
                  />
                </div>
              </div>

              <div className="border-t border-[var(--border)]">
                {browserToggleItems.map((item) => (
                  <SettingsToggleRow
                    key={item.label}
                    title={item.label}
                    checked={item.checked}
                    onToggle={item.toggle}
                  />
                ))}
              </div>

              <div className="flex justify-end border-t border-[var(--border)] px-4 py-3">
                <button
                  type="button"
                  disabled={savingBrowser}
                  onClick={saveBrowserConfig}
                  className="z-btn z-btn-primary z-btn-sm"
                >
                  <Check size={13} /> {savingBrowser ? 'Saving…' : 'Save'}
                </button>
              </div>
            </SettingsPanel>
          </SettingsGroup>

          <BrowserProfilePanel
            searchEngine={browserSearchEngine}
            onSearchEngineChange={setBrowserSearchEngine}
            toast={toast}
          />
        </div>
      )
    },

    zbrowser_overlay: () => (
      <SettingsGroup
        title="Overlay"
        action={
          onOpenAppearance ? (
            <button
              type="button"
              onClick={() => onOpenAppearance({ categoryId: 'zenko_browser', subId: 'browser_chrome' })}
              className="z-btn z-btn-ghost z-btn-sm"
            >
              <Palette size={12} /> Appearance
            </button>
          ) : undefined
        }
      >
        <SettingsPanel>
          <div className="p-4">
            <BrowserOverlayStudio
              overlay={browserOverlay}
              onChange={setBrowserOverlay}
              beamStyles={browserBeamStyles}
              beamColors={browserBeamColors}
              cursorStyles={browserCursorStyles}
              menuPositions={browserMenuPositions}
              chromeStyles={browserChromeStyles}
              windowControlStyles={browserWindowControlStyles}
            />
          </div>
          <div className="flex justify-end border-t border-[var(--border)] px-4 py-3">
            <button
              type="button"
              disabled={savingBrowser}
              onClick={saveBrowserConfig}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {savingBrowser ? 'Saving…' : 'Save'}
            </button>
          </div>
        </SettingsPanel>
      </SettingsGroup>
    ),
  }

  const renderPageContent = () => {
    const renderer = PAGE_RENDERERS[activeEntry?.page.id || 'providers'] || PAGE_RENDERERS.providers
    return renderer()
  }

  return (
    <div className="relative flex h-full w-full min-w-0 flex-1 overflow-hidden bg-[var(--bg)]">
      {mobileNavOpen ? (
        <button
          type="button"
          aria-label="Close settings menu"
          onClick={() => setMobileNavOpen(false)}
          className="fixed inset-0 z-30 bg-black/55 md:hidden"
        />
      ) : null}

      {/* Sleek 216px Settings Sidebar */}
      <aside
        className={cn(
          'fixed inset-y-0 left-0 z-40 flex w-[216px] max-w-[80vw] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg)] transition-transform duration-150 md:static md:translate-x-0',
          mobileNavOpen ? 'translate-x-0' : '-translate-x-full',
        )}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)] px-3 py-2.5">
          <button
            type="button"
            onClick={() => (onBackToChat ? onBackToChat() : onSaved())}
            className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <ArrowLeft size={13.5} />
            <span>Back</span>
          </button>
          {onToggleMode ? (
            <ZenkoTooltip
              label={activeMode === 'light' ? 'Dark mode' : 'Light mode'}
              side="bottom"
            >
              <ThemeToggle
                mode={activeMode}
                variant={themeTransition}
                iconVariant={ui?.motion?.theme_toggle_icon || 'default'}
                start="top-left"
                onToggle={onToggleMode}
                aria-label="Toggle theme"
                className="h-7 w-7 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]"
                iconClassName="size-3.5"
              />
            </ZenkoTooltip>
          ) : null}
        </div>

        <div className="px-2.5 pb-1 pt-2.5">
          <div className="relative flex items-center">
            <Search
              size={12.5}
              className="pointer-events-none absolute left-2.5 z-10 text-[var(--muted)]"
            />
            <SmoothCaretInput
              ref={searchInputRef}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && searchHits.length > 0) {
                  selectPage(searchHits[0].page.id)
                }
              }}
              placeholder="Search (/)"
              aria-label="Search settings"
              className="h-7.5 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] pl-7.5 pr-6.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 transition-colors focus:border-[var(--accent)] focus:outline-none"
            />
            {searchQuery ? (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setSearchQuery('')}
                className="absolute right-2 flex h-4 w-4 cursor-pointer items-center justify-center text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={11} />
              </button>
            ) : null}
          </div>
        </div>

        <CompactScrollArea className="flex-1" viewportClassName="px-2.5 py-2.5 pr-3">
          <nav aria-label="Settings" className="flex flex-col gap-4">
            {searchQuery.trim() ? (
              <div className="flex flex-col gap-0.5">
                {searchHits.length === 0 ? (
                  <div className="px-2.5 py-4 text-center text-[12px] text-[var(--muted)]">
                    No matches.
                  </div>
                ) : (
                  searchHits.map(({ page }) => {
                    const IconComp = PAGE_ICON_MAP[page.icon] || Sliders
                    const active = activeEntry?.page.id === page.id
                    return (
                      <button
                        key={page.id}
                        type="button"
                        onClick={() => selectPage(page.id)}
                        className={cn(
                          'flex h-8 w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] px-2.5 text-left text-[12.5px] transition-colors',
                          active
                            ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                            : 'text-[var(--muted)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                        )}
                      >
                        <IconComp size={13.5} className="shrink-0 opacity-80" />
                        <span className="truncate">{page.label}</span>
                      </button>
                    )
                  })
                )}
              </div>
            ) : (
              groups.map((grp) => (
                <div key={grp.id} className="flex flex-col gap-0.5">
                  <div className="px-2.5 pb-1 text-[11px] font-medium text-[var(--muted)]">
                    {grp.label}
                  </div>
                  {grp.pages.map((page: SettingsPageSchema) => {
                    const IconComp = PAGE_ICON_MAP[page.icon] || Sliders
                    const active = activeEntry?.page.id === page.id
                    const hint = PAGE_STATUS_HINT[page.id]
                    return (
                      <button
                        key={page.id}
                        type="button"
                        onClick={() => selectPage(page.id)}
                        className={cn(
                          'flex h-8 w-full cursor-pointer items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 text-left text-[12.5px] transition-colors',
                          active
                            ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                            : 'text-[var(--muted)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                        )}
                      >
                        <span className="flex min-w-0 items-center gap-2">
                          <IconComp
                            size={13.5}
                            className={cn('shrink-0', active ? 'text-[var(--fg)]' : 'opacity-70')}
                          />
                          <span className="truncate">{page.label}</span>
                        </span>
                        {hint ? (
                          <span
                            className="shrink-0 text-[10.5px] tabular-nums"
                            style={{ color: hint.accent ? 'var(--accent)' : 'var(--muted)' }}
                          >
                            {hint.label}
                          </span>
                        ) : null}
                      </button>
                    )
                  })}
                </div>
              ))
            )}
          </nav>
        </CompactScrollArea>

        {onOpenAppearance ? (
          <div className="border-t border-[var(--border)] p-2.5">
            <button
              type="button"
              onClick={() => onOpenAppearance()}
              className="flex h-8 w-full cursor-pointer items-center justify-between rounded-[var(--radius-sm)] px-2.5 text-[12px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
            >
              <span className="inline-flex items-center gap-2">
                <Palette size={13.5} />
                <span>Appearance</span>
              </span>
              <ArrowRight size={12.5} />
            </button>
          </div>
        ) : null}
      </aside>

      {/* Main Single-Column Settings Canvas */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex h-11 items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-4 md:hidden">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setMobileNavOpen(true)}
              aria-label="Open settings menu"
              className="z-btn z-btn-secondary z-btn-icon h-7.5 w-7.5"
            >
              <PanelLeftOpen size={14} />
            </button>
            <span className="truncate text-[13px] font-medium text-[var(--fg)]">
              {activeEntry?.page.label || 'Settings'}
            </span>
          </div>
          <button
            type="button"
            onClick={() => (onBackToChat ? onBackToChat() : onSaved())}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1 text-[12px] font-medium text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <ArrowLeft size={13} /> Back
          </button>
        </div>

        <CompactScrollArea
          smooth={smoothScroll}
          className="min-h-0 min-w-0 flex-1"
          viewportClassName="px-5 py-7 sm:px-8 sm:py-9"
        >
          <div className="mx-auto flex w-full max-w-[700px] flex-col gap-6">
            <header className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border)] pb-4">
              <div className="flex min-w-0 items-center gap-2.5">
                {(() => {
                  const HeaderIcon = PAGE_ICON_MAP[activeEntry?.page.icon || ''] || Sliders
                  return <HeaderIcon size={18} className="shrink-0 text-[var(--muted)]" />
                })()}
                <h1
                  className="truncate text-[20px] font-semibold tracking-[-0.02em] text-[var(--fg)]"
                  style={{ fontFamily: 'var(--font-display)' }}
                >
                  {activeEntry?.page.label || 'Settings'}
                </h1>
              </div>
              {activeEntry?.page.id && PAGE_STYLE_BADGE[activeEntry.page.id] ? (
                <span className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--muted)]">
                  {PAGE_STYLE_BADGE[activeEntry.page.id]}
                </span>
              ) : null}
            </header>

            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={activeEntry?.page.id || 'providers'}
                initial={reduce ? { opacity: 1 } : { opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={reduce ? { opacity: 1 } : { opacity: 0 }}
                transition={{ duration: 0.12, ease: EASE_OUT }}
                className="min-w-0 pb-10"
              >
                {renderPageContent()}
              </motion.div>
            </AnimatePresence>
          </div>
        </CompactScrollArea>
      </div>
    </div>
  )
}
