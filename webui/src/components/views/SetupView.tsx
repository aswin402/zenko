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
import { api, formatCompactTokens } from '@/lib/api'
import { EASE_OUT } from '@/lib/ease'
import type {
  BrowserBeamColorDescriptor,
  BrowserBeamStyleDescriptor,
  BrowserCursorStyleDescriptor,
  BrowserEngineDescriptor,
  BrowserMenuPositionDescriptor,
  BrowserOverlayConfig,
  BrowserStatusPayload,
  ConciseMode,
  ConciseModeDescriptor,
  LspServerDescriptor,
  LspServerRuntimeStatus,
  McpServerStatus,
  ModelInfo,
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
  formatZModeSpecChips,
  type ConciseUpdatePatch,
} from '@/components/chat/ZModeControl'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { TokenEconomyPanel } from './TokenEconomyPanel'
import { BrowserBeamFrame, BrowserOverlayStudio } from './BrowserOverlayStudio'
import { InputField, splitShellArgs, type SecondaryTabsVariant } from './shared'
import { UiStacksMcpServers, UiStacksModelFallback } from '@/components/uistacks'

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

const DEFAULT_SETTINGS_GROUPS: readonly SettingsGroupSchema[] = [
  {
    id: 'core',
    label: 'Core & Models',
    description: 'Providers, models, workspace, budget, and policy.',
    pages: [
      {
        id: 'providers',
        label: 'Providers & Models',
        subtitle: 'Configure LLM providers, encrypted API keys, base URLs, and live model discovery.',
        icon: 'cpu',
        keywords: ['provider', 'model', 'api', 'key'],
      },
      {
        id: 'workspace',
        label: 'Workspace & Policy',
        subtitle: 'Control workspace directory, daily USD spend ceiling, policy, and streaming.',
        icon: 'shield',
        keywords: ['workspace', 'budget', 'policy', 'streaming'],
      },
      {
        id: 'notifications',
        label: 'Toast Notifications',
        subtitle: 'Choose which live agent, task, memory, skill, approval, and system toasts appear.',
        icon: 'bell',
        keywords: ['toast', 'notifications', 'alerts', 'mute', 'thinking'],
      },
    ],
  },
  {
    id: 'intelligence',
    label: 'Intelligence & Economy',
    description: 'Adaptive ZMode context engineering and Token Economy.',
    pages: [
      {
        id: 'zmode',
        label: 'ZMode Engine',
        subtitle: 'Tune token density, reasoning verbosity, prose compaction, and Read-Less efficiency.',
        icon: 'zap',
        keywords: ['zmode', 'concise', 'context'],
      },
      {
        id: 'economy',
        label: 'Token Economy',
        subtitle: 'Manage Micro-Skills, soft tool pruning, P90 loop guardrails, and ROI savings.',
        icon: 'gauge',
        keywords: ['economy', 'pruning', 'roi'],
      },
      {
        id: 'autocomplete',
        label: 'ZenkoSuggest Autocomplete',
        subtitle: 'Offline ghost-text completion and optional Tier-2 Fast AI fallback.',
        icon: 'sparkles',
        keywords: ['autocomplete', 'ghost', 'suggest'],
      },
      {
        id: 'tts',
        label: 'Text-to-Speech (TTS)',
        subtitle: 'Read Aloud speech synthesis (Built-in Rust Candle, Edge Neural, Browser, Cloud).',
        icon: 'volume',
        keywords: ['tts', 'voice', 'speech', 'kokoro'],
      },
      {
        id: 'stt',
        label: 'Speech-to-Text (STT)',
        subtitle: 'Chat mic dictation (Built-in Rust Candle Whisper, Browser Live, Cloud).',
        icon: 'mic',
        keywords: ['stt', 'mic', 'whisper', 'dictation'],
      },
    ],
  },
  {
    id: 'integrations',
    label: 'Channels & Extensions',
    description: 'Telegram gateway, ZSearch metasearch, external MCP, and pooled LSP.',
    pages: [
      {
        id: 'telegram',
        label: 'Telegram Gateway',
        subtitle: 'Connect a 24/7 Telegram bot with encrypted token storage and verification.',
        icon: 'message',
        keywords: ['telegram', 'bot', 'gateway'],
      },
      {
        id: 'zsearch',
        label: 'ZSearch Web Search',
        subtitle: 'Configure zero-API-key metasearch cascade, SearXNG, Tavily, and Brave keys.',
        icon: 'globe',
        keywords: ['search', 'searxng', 'tavily', 'brave'],
      },
      {
        id: 'mcp_lsp',
        label: 'MCP Servers & LSP Pool',
        subtitle: 'Attach external stdio/HTTP MCP servers and inspect the pooled LSP daemon.',
        icon: 'plug',
        keywords: ['mcp', 'lsp', 'tools'],
      },
    ],
  },
  {
    id: 'browser',
    label: 'Agent Browser',
    description: 'Native ZBrowser engine controls, priority order, and visual HUD.',
    pages: [
      {
        id: 'zbrowser_engine',
        label: 'ZBrowser Engine',
        subtitle: 'Manage native WebKit/Chromium browser lifecycle, tabs, RAM, and domain guards.',
        icon: 'compass',
        keywords: ['browser', 'cdp', 'ram', 'tabs'],
      },
      {
        id: 'zbrowser_overlay',
        label: 'Overlay & Cursor HUD',
        subtitle: 'Configure live Border Beam / Aura, Bibata AI Cursor, and Page-Agent HUD.',
        icon: 'sparkles',
        keywords: ['overlay', 'beam', 'cursor', 'hud'],
      },
    ],
  },
]

function SettingSwitchRow({
  title,
  description,
  checked,
  disabled = false,
  onToggle,
}: {
  title: string
  description: ReactNode
  checked: boolean
  disabled?: boolean
  onToggle: () => void
}) {
  return (
    <div className="z-card-item flex min-w-0 items-center justify-between gap-4 px-3.5 py-3">
      <div className="min-w-0">
        <div className="text-[12.5px] font-medium text-[var(--fg)]">{title}</div>
        <div className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">{description}</div>
      </div>
      <button
        type="button"
        role="switch"
        aria-label={title}
        aria-checked={checked}
        disabled={disabled}
        onClick={onToggle}
        className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors disabled:opacity-60"
        style={{
          backgroundColor: checked ? 'var(--accent)' : 'var(--bg)',
          borderColor: checked ? 'var(--accent)' : 'var(--border)',
        }}
      >
        <span
          className={cn(
            'inline-block h-3.5 w-3.5 rounded-full bg-white shadow-xs transition-transform',
            checked ? 'translate-x-5' : 'translate-x-1',
          )}
        />
      </button>
    </div>
  )
}

function StatusPill({ label, accent = false }: { label: string; accent?: boolean }) {
  return (
    <span
      className="shrink-0 rounded-full border px-2 py-0.5 font-mono text-[10.5px]"
      style={
        accent
          ? {
              color: 'var(--accent)',
              borderColor: 'color-mix(in srgb, var(--accent) 40%, transparent)',
              backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
            }
          : {
              color: 'var(--muted)',
              borderColor: 'var(--border)',
              backgroundColor: 'var(--surface)',
            }
      }
    >
      {label}
    </span>
  )
}

/**
 * Full-Screen Hierarchical Settings Studio (mirroring AppearanceStudio's 2-pane Studio shell).
 * - Driven declaratively from Rust `SETTINGS_STUDIO_SCHEMA` via `/api/bootstrap` (zero hardcoded menus).
 * - Preserves 100% of provider, workspace, ZMode, Token Economy, Telegram, ZSearch, MCP/LSP, and ZBrowser controls.
 * - Strictly respects 60/30/10 CSS tokens + user card/border/background customizations + zero horizontal overflow.
 */
export function SetupView({
  ui,
  settingsSchema = [],
  executionPolicyOptions = [],
  browserEngineOptions = [],
  browserLaunchModeOptions = [],
  config,
  providers,
  configuredProviders,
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
  configuredProviders: Record<string, boolean>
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
    () =>
      groups.flatMap((grp) =>
        grp.pages.map((page) => ({ group: grp, page })),
      ),
    [groups],
  )

  const [activePageId, setActivePageId] = useState<string>(
    () =>
      initialPageId && flatPages.some((p) => p.page.id === initialPageId)
        ? initialPageId
        : flatPages[0]?.page.id || 'providers',
  )
  useEffect(() => {
    if (initialPageId && flatPages.some((p) => p.page.id === initialPageId)) {
      setActivePageId(initialPageId)
    }
  }, [initialPageId, flatPages])
  const [expandedGroups, setExpandedGroups] = useState<Record<string, boolean>>(() =>
    Object.fromEntries(groups.map((g) => [g.id, true])),
  )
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
  const activeIndex = flatPages.findIndex((item) => item.page.id === activeEntry?.page.id)

  const selectPage = (pageId: string) => {
    setActivePageId(pageId)
    setMobileNavOpen(false)
    const found = flatPages.find((item) => item.page.id === pageId)
    if (found) {
      setExpandedGroups((prev) => ({ ...prev, [found.group.id]: true }))
    }
  }

  const goStep = (delta: -1 | 1) => {
    if (flatPages.length === 0) return
    const nextIdx = (activeIndex + delta + flatPages.length) % flatPages.length
    selectPage(flatPages[nextIdx].page.id)
  }

  const searchHits = useMemo(() => {
    const q = searchQuery.trim().toLowerCase()
    if (!q) return []
    return flatPages.filter(({ group, page }) => {
      const hay = `${group.label} ${page.label} ${page.subtitle} ${page.keywords.join(' ')}`.toLowerCase()
      return hay.includes(q)
    })
  }, [flatPages, searchQuery])

  // ─── Core Provider, Workspace, Telegram & Policy State ──────────────────────
  const initialKind = config?.provider?.kind || providers[0]?.id || 'openrouter'
  const [providerKind, setProviderKind] = useState(initialKind)
  const activeDesc =
    providers.find((p) => p.id === providerKind) || providers[0] || null

  const [apiKey, setApiKey] = useState('')
  const [baseUrl, setBaseUrl] = useState(
    config?.provider?.base_url || activeDesc?.default_base_url || '',
  )
  const [leadModel, setLeadModel] = useState(config?.provider?.lead_model || '')
  const [fastModel, setFastModel] = useState(config?.provider?.fast_model || '')
  const [fallbacks, setFallbacks] = useState((config?.provider?.fallbacks || []).join(', '))
  const [discoveredModels, setDiscoveredModels] = useState<ModelInfo[]>([])
  const [modelFilter, setModelFilter] = useState('')
  const [loadingModels, setLoadingModels] = useState(false)
  const fetchSeq = useRef(0)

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
  const [fineTuneOpen, setFineTuneOpen] = useState(false)

  const effectiveZModes = zmodes.length > 0 ? zmodes : FALLBACK_ZMODES
  const activeZModeDesc =
    effectiveZModes.find((m) => m.id === zmode) ?? effectiveZModes[1] ?? effectiveZModes[0]
  const effectiveConciseModes =
    conciseModes.length > 0 ? conciseModes : FALLBACK_CONCISE_MODES

  const effectivePolicyOptions: StudioOption[] =
    executionPolicyOptions.length > 0
      ? executionPolicyOptions
      : [
          { value: 'autonomous', label: 'Autonomous', hint: 'Full self-directed execution + dangerous-command guard' },
          { value: 'balanced', label: 'Balanced', hint: 'Ask approval before destructive shell commands' },
          { value: 'strict', label: 'Strict', hint: 'Ask approval before writes & shell execution' },
          { value: 'plan', label: 'Plan Only', hint: 'Read-only inspection and architectural planning' },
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

  // ─── ZSearch, MCP/LSP & ZBrowser State ──────────────────────────────────────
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
      if (config.browser.overlay) {
        setBrowserOverlay((prev) => ({ ...prev, ...config.browser.overlay }))
      }
    }
    void refreshBrowserStatus()
  }, [config?.browser])

  const hasSelectedKey = Boolean(configuredProviders[providerKind])
  const needsKey = activeDesc ? activeDesc.requires_api_key : true

  const loadLiveModels = async (kind: string, url: string, refresh = false) => {
    const seq = ++fetchSeq.current
    setLoadingModels(true)
    try {
      const qs = new URLSearchParams({ provider: kind })
      if (url.trim()) qs.set('base_url', url.trim())
      if (refresh) qs.set('refresh', 'true')
      const list = await api<ModelInfo[]>(`/api/models?${qs.toString()}`)
      if (seq !== fetchSeq.current) return
      setDiscoveredModels(list)
      setLeadModel((prev: string) => prev.trim() || list[0]?.id || '')
      setFastModel((prev: string) => prev.trim() || list[0]?.id || '')
    } catch {
      if (seq === fetchSeq.current) setDiscoveredModels([])
    } finally {
      if (seq === fetchSeq.current) setLoadingModels(false)
    }
  }

  useEffect(() => {
    loadLiveModels(providerKind, baseUrl)
  }, [providerKind])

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

  const saveCoreSetup = async (exitAfter = false) => {
    setSaving(true)
    try {
      const resolvedLead = leadModel.trim() || discoveredModels[0]?.id || ''
      const resolvedFast = fastModel.trim() || resolvedLead
      await api('/api/setup', {
        method: 'POST',
        body: JSON.stringify({
          provider_kind: providerKind,
          api_key: apiKey.trim() || null,
          base_url: baseUrl.trim(),
          lead_model: resolvedLead,
          fast_model: resolvedFast,
          fallbacks: fallbacks
            .split(',')
            .map((s: string) => s.trim())
            .filter(Boolean),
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
      toast(`Saved ${activeDesc?.label || providerKind} to ~/.zenko/zenko.toml & vault.enc`, 'success')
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
          overlay: browserOverlay,
        }),
      })
      await refreshBrowserStatus()
      toast('Saved ZBrowser configuration', 'success')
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

  const filteredModels = useMemo(() => {
    const q = modelFilter.trim().toLowerCase()
    const source = q
      ? discoveredModels.filter(
          (m) => m.id.toLowerCase().includes(q) || (m.name || '').toLowerCase().includes(q),
        )
      : discoveredModels
    return source.slice(0, 32)
  }, [discoveredModels, modelFilter])

  // Compact sidebar badges driven purely by live state (60/30/10 monochrome + accent)
  const PAGE_STATUS_BADGE: Record<string, string | undefined> = {
    providers: !needsKey ? 'local' : hasSelectedKey ? 'ready' : 'setup',
    workspace: policyMode,
    zmode: activeZModeDesc?.label,
    telegram: tgEnabled ? 'on' : 'off',
    zsearch: searchEnabled ? 'on' : 'off',
    mcp_lsp: `${mcpServers.length} MCP`,
    zbrowser_engine: browserStatus?.running ? 'live' : 'idle',
  }

  const activeMode: 'dark' | 'light' = ui?.mode === 'light' ? 'light' : 'dark'
  const themeTransition = ui?.motion?.theme_transition || 'circle-blur'

  // ─── Declarative Page Renderers (zero if/else chains!) ─────────────────────
  const PAGE_RENDERERS: Record<string, () => ReactNode> = {
    providers: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                Active Provider &amp; Credentials
              </h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Secrets encrypt at rest via ChaCha20-Poly1305 in <code className="font-mono">vault.enc</code> and never enter shell or LLM context.
              </p>
            </div>
            <StatusPill
              label={!needsKey ? 'No Key Needed' : hasSelectedKey ? 'Vault Key Set' : 'Key Required'}
              accent={needsKey && !hasSelectedKey}
            />
          </div>

          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
              <span>LLM Provider</span>
              <ZenkoSelect
                ariaLabel="LLM Provider"
                value={providerKind}
                onChange={selectProvider}
                options={providers.map((p) => ({
                  value: p.id,
                  label: `${p.label}${configuredProviders[p.id] && p.requires_api_key ? ' · Key Set' : ''}`,
                }))}
              />
            </div>
            <InputField
              label={needsKey ? 'API Key (blank keeps saved key)' : 'API Key (optional)'}
              type="password"
              value={apiKey}
              onChange={setApiKey}
              placeholder={activeDesc?.vault_secret_key || 'Paste API key...'}
              mono
            />
          </div>

          {activeDesc && (
            <p className="-mt-1 text-[12px] text-[var(--muted)]">{activeDesc.description}</p>
          )}

          <InputField label="API Base URL" value={baseUrl} onChange={setBaseUrl} mono />

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              className="z-btn z-btn-secondary z-btn-sm"
              onClick={async () => {
                setProviderStatus('Verifying...')
                try {
                  const res = await api('/api/setup/verify-provider', {
                    method: 'POST',
                    body: JSON.stringify({
                      provider_kind: providerKind,
                      api_key: apiKey.trim() || null,
                      base_url: baseUrl.trim(),
                    }),
                  })
                  setProviderStatus(`Connected · ${res.model_count || 0} models`)
                  loadLiveModels(providerKind, baseUrl, true)
                } catch (e: any) {
                  setProviderStatus(e.message)
                }
              }}
            >
              Verify Connection
            </button>
            {providerStatus && (
              <span className="font-mono text-[11.5px] text-[var(--muted)]">{providerStatus}</span>
            )}
          </div>

          <SettingSwitchRow
            title="Live Response Streaming"
            description="Stream model thinking and response tokens live over SSE as they arrive. Applies immediately across all chats."
            checked={effectiveStreaming}
            onToggle={() => {
              if (onToggleStreaming) {
                onToggleStreaming()
              } else {
                setLocalStreaming((v: boolean) => !v)
              }
            }}
          />
        </div>

        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Model Routing</h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Pick a lead reasoning model and an optional fast model for subagents and summaries.
              </p>
            </div>
            <button
              type="button"
              onClick={() => loadLiveModels(providerKind, baseUrl, true)}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              <RefreshCw size={12} className={loadingModels ? 'animate-spin' : ''} />
              <span>Refresh Live Models</span>
            </button>
          </div>

          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <InputField
              label="Lead Model (auto-discovered if blank)"
              value={leadModel}
              onChange={setLeadModel}
              placeholder="Pick from live list below or paste ID..."
              mono
            />
            <InputField
              label="Fast / Subagent Model"
              value={fastModel}
              onChange={setFastModel}
              placeholder="Optional faster model ID..."
              mono
            />
          </div>

          {providerKind === 'openrouter' &&
            ((ui?.components.workspace_views?.model_fallback_style || 'uistacks_model_fallback') ===
            'uistacks_model_fallback' ? (
              <UiStacksModelFallback
                primaryModel={leadModel}
                fallbacks={fallbacks
                  .split(',')
                  .map((s: string) => s.trim())
                  .filter(Boolean)}
                onChange={(nextList) => setFallbacks(nextList.join(', '))}
              />
            ) : (
              <InputField
                label="OpenRouter Fallback Models (comma-separated)"
                value={fallbacks}
                onChange={setFallbacks}
                placeholder="anthropic/claude-sonnet-4, google/gemini-2.5-flash"
                mono
              />
            ))}

          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-mono text-[11px] text-[var(--muted)]">
                Live Working Models ({discoveredModels.length}) · Free First
              </span>
              <div className="relative w-full sm:w-56">
                <Search
                  size={12}
                  className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--muted)]"
                />
                <input
                  type="text"
                  value={modelFilter}
                  onChange={(e) => setModelFilter(e.target.value)}
                  placeholder="Filter models..."
                  className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] py-1 pl-7 pr-2.5 font-mono text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 focus:border-[var(--accent)] focus:outline-none"
                />
              </div>
            </div>
            <CompactScrollArea
              autoHeight
              className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]"
              viewportClassName="max-h-48 p-2.5 pr-3"
            >
              <div className="flex flex-wrap gap-1.5">
                {loadingModels ? (
                  <span className="font-mono text-[11px] text-[var(--muted)]">
                    Fetching live models &amp; context windows...
                  </span>
                ) : filteredModels.length === 0 ? (
                  <span className="font-mono text-[11px] text-[var(--muted)]">
                    No matching models — verify your API key or click Refresh.
                  </span>
                ) : (
                  filteredModels.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => setLeadModel(m.id)}
                      className={
                        leadModel === m.id
                          ? 'z-btn z-btn-vermilion-soft z-btn-sm font-mono text-[10.5px]'
                          : 'z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]'
                      }
                    >
                      <span className="truncate">{m.id}</span>
                      {m.is_free && (
                        <span className="ml-1 font-semibold" style={{ color: 'var(--accent)' }}>
                          FREE
                        </span>
                      )}
                      {m.context_length != null && (
                        <span className="ml-1 text-[var(--muted)]">
                          {formatCompactTokens(m.context_length)}
                        </span>
                      )}
                    </button>
                  ))
                )}
              </div>
            </CompactScrollArea>
          </div>

          <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border)] pt-3">
            <button
              type="button"
              disabled={saving}
              onClick={() => saveCoreSetup(false)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {saving ? 'Saving...' : 'Save Provider Settings'}
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => saveCoreSetup(true)}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              Save &amp; Return to Chat
            </button>
          </div>
        </div>
      </div>
    ),

    workspace: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <InputField
              label="Workspace Root Directory"
              value={workspaceDir}
              onChange={setWorkspaceDir}
              placeholder="."
              mono
            />
            <InputField
              label="Daily Spend Ceiling (USD)"
              value={budget}
              onChange={setBudget}
              placeholder="5"
              mono
            />
          </div>

          <div className="flex flex-col gap-2">
            <div>
              <div className="text-[12.5px] font-semibold text-[var(--fg)]">Execution Policy</div>
              <div className="text-[11.5px] text-[var(--muted)]">
                Controls which actions Zenko executes autonomously vs. requesting human-in-the-loop approval.
              </div>
            </div>
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              {effectivePolicyOptions.map((opt) => {
                const selected = policyMode === opt.value
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => setPolicyMode(opt.value)}
                    className={cn(
                      'flex cursor-pointer flex-col gap-1 rounded-[var(--radius)] p-3 text-left transition-all',
                      selected
                        ? 'border border-[var(--accent)] bg-[var(--accent)]/10 text-[var(--fg)]'
                        : 'z-card-item text-[var(--fg)]/85 hover:text-[var(--fg)]',
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[12.5px] font-semibold">{opt.label}</span>
                      {selected && (
                        <span
                          className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[var(--primary-fg)]"
                          style={{ backgroundColor: 'var(--accent)' }}
                        >
                          <Check size={10} strokeWidth={2.8} />
                        </span>
                      )}
                    </div>
                    <span className="text-[11px] leading-snug text-[var(--muted)]">{opt.hint}</span>
                  </button>
                )
              })}
            </div>
          </div>

          <SettingSwitchRow
            title="Live Response Streaming"
            description="Stream model thinking and response tokens live over SSE as they arrive (synced with Providers & Models)."
            checked={effectiveStreaming}
            onToggle={() => {
              if (onToggleStreaming) {
                onToggleStreaming()
              } else {
                setLocalStreaming((v: boolean) => !v)
              }
            }}
          />

          <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border)] pt-3">
            <button
              type="button"
              disabled={saving}
              onClick={() => saveCoreSetup(false)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {saving ? 'Saving...' : 'Save Workspace & Policy'}
            </button>
          </div>
        </div>
      </div>
    ),

    zmode: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="flex items-center gap-2">
              <Zap size={15} style={{ color: 'var(--accent)' }} />
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                Adaptive ZMode Profile
              </h2>
              <StatusPill
                label={zmodeCustomized ? `${activeZModeDesc?.label || zmode} · Custom` : activeZModeDesc?.label || zmode}
                accent
              />
            </div>
            <div className="flex flex-wrap items-center gap-2">
              {zmodeCustomized && onSelectZMode && (
                <button
                  type="button"
                  disabled={savingConcise}
                  onClick={() => applyZModeSelection(zmode)}
                  className="z-btn z-btn-secondary z-btn-sm"
                >
                  <RotateCcw size={12} /> Reset to Preset
                </button>
              )}
              {onCustomizeConciseButton && (
                <button
                  type="button"
                  onClick={onCustomizeConciseButton}
                  className="z-btn z-btn-secondary z-btn-sm"
                >
                  <Palette size={12.5} /> Customize Chat Button
                </button>
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
            {effectiveZModes.map((m) => {
              const selected = zmode === m.id
              const chips = formatZModeSpecChips(m)
              return (
                <button
                  key={m.id}
                  type="button"
                  disabled={savingConcise}
                  onClick={() => applyZModeSelection(m.id)}
                  className={cn(
                    'flex cursor-pointer flex-col gap-2 rounded-[var(--radius)] p-3.5 text-left transition-all disabled:opacity-60',
                    selected
                      ? 'border border-[var(--accent)] bg-[var(--accent)]/10 text-[var(--fg)]'
                      : 'z-card-item text-[var(--fg)]/85 hover:text-[var(--fg)]',
                  )}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13px] font-semibold">{m.label}</span>
                    {selected && (
                      <span
                        className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[var(--primary-fg)]"
                        style={{ backgroundColor: 'var(--accent)' }}
                      >
                        <Check size={10} strokeWidth={2.8} />
                      </span>
                    )}
                  </div>
                  <span className="text-[11.5px] font-medium text-[var(--fg)]/85">{m.tagline}</span>
                  <span className="text-[11px] leading-snug text-[var(--muted)]">{m.description}</span>
                  {chips.length > 0 && (
                    <div className="mt-auto flex flex-wrap gap-1 pt-1">
                      {chips.map((chip) => (
                        <span
                          key={chip}
                          className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]"
                        >
                          {chip}
                        </span>
                      ))}
                    </div>
                  )}
                </button>
              )
            })}
          </div>

          {/* Fine-Tune Overrides */}
          <div className="border-t border-[var(--border)] pt-3">
            <button
              type="button"
              onClick={() => setFineTuneOpen((v) => !v)}
              className="flex w-full cursor-pointer items-center justify-between text-left text-[12.5px] font-medium text-[var(--fg)]"
            >
              <span className="inline-flex items-center gap-2">
                <Sliders size={13.5} style={{ color: 'var(--accent)' }} />
                <span>Fine-Tune Context Overrides</span>
              </span>
              <ChevronDown
                size={14}
                className={cn('text-[var(--muted)] transition-transform', fineTuneOpen && 'rotate-180')}
              />
            </button>

            {fineTuneOpen && (
              <div className="mt-3.5 flex flex-col gap-3.5">
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                  {effectiveConciseModes.map((m) => {
                    const selected = conciseMode === m.id
                    return (
                      <button
                        key={m.id}
                        type="button"
                        disabled={savingConcise}
                        onClick={() => applyConcisePatch({ concise_mode: m.id })}
                        className={cn(
                          'flex cursor-pointer flex-col gap-0.5 rounded-[var(--radius-sm)] p-2.5 text-left transition-all disabled:opacity-60',
                          selected
                            ? 'border border-[var(--accent)] bg-[var(--accent)]/10 text-[var(--fg)]'
                            : 'z-card-item text-[var(--fg)]/85',
                        )}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-[12px] font-semibold">Prose · {m.label}</span>
                          <span className="font-mono text-[10px] text-[var(--muted)]">
                            {m.target_reduction_pct > 0 ? `-${m.target_reduction_pct}%` : 'Full'}
                          </span>
                        </div>
                        <span className="text-[10.5px] leading-snug text-[var(--muted)]">
                          {m.description}
                        </span>
                      </button>
                    )
                  })}
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <SettingSwitchRow
                    title="Auto-Clarity Safety Hatch"
                    description="Always expands to full clear English for security warnings or irreversible operations."
                    checked={autoClarityEnabled}
                    disabled={savingConcise}
                    onToggle={() => applyConcisePatch({ auto_clarity: !autoClarityEnabled })}
                  />
                  <SettingSwitchRow
                    title="Read-Less Tool Compression"
                    description={
                      <>
                        Compresses verbose JSON, CSV, test logs, and build output before LLM context (never alters{' '}
                        <code className="font-mono">read_file</code>).
                      </>
                    }
                    checked={readLessEnabled}
                    disabled={savingConcise}
                    onToggle={() => applyConcisePatch({ read_less: !readLessEnabled })}
                  />
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    ),

    economy: () => (
      <div className="flex flex-col gap-5">
        <TokenEconomyPanel
          toast={toast}
          syncKey={`${zmode}:${zmodeCustomized ? '1' : '0'}`}
          onEconomyConfigChanged={(customized) => {
            if (typeof customized === 'boolean') onZModeCustomizedChange?.(customized)
          }}
        />
      </div>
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
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Telegram Bot Credentials</h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Run Zenko 24/7 over Telegram with encrypted ChaCha20-Poly1305 bot token storage and owner pairing.
              </p>
            </div>
            <StatusPill label={hasTelegram ? 'Token Saved' : 'Optional'} accent={!hasTelegram} />
          </div>

          <InputField
            label="Telegram Bot Token (@BotFather)"
            type="password"
            value={tgToken}
            onChange={setTgToken}
            placeholder="123456:AAH..."
            mono
          />

          <SettingSwitchRow
            title="Enable 24/7 Telegram Gateway"
            description="Automatically start long-polling Telegram updates when the Zenko daemon boots."
            checked={tgEnabled}
            onToggle={() => setTgEnabled((v) => !v)}
          />

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] pt-3">
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                className="z-btn z-btn-secondary z-btn-sm"
                onClick={async () => {
                  setTgStatus('Verifying...')
                  try {
                    const res = await api('/api/setup/verify-telegram', {
                      method: 'POST',
                      body: JSON.stringify({ token: tgToken.trim() || null }),
                    })
                    setTgStatus(`Connected: @${res.username || res.first_name}`)
                  } catch (e: any) {
                    setTgStatus(e.message)
                  }
                }}
              >
                Test Bot Token
              </button>
              {tgStatus && <span className="font-mono text-[11.5px] text-[var(--muted)]">{tgStatus}</span>}
            </div>
            <button
              type="button"
              disabled={saving}
              onClick={() => saveCoreSetup(false)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {saving ? 'Saving...' : 'Save Telegram Settings'}
            </button>
          </div>
        </div>
      </div>
    ),

    zsearch: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                ZSearch Native Metasearch
              </h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Parallel category-routed metasearch with Weighted RRF, Readability extraction, and zero-RAM SQLite FTS5 recall cache.
              </p>
            </div>
            <StatusPill label={searchEnabled ? 'Enabled' : 'Disabled'} accent={searchEnabled} />
          </div>

          <SettingSwitchRow
            title="Enable Native ZSearch"
            description="Allow Zenko to run fast local metasearch queries and extract clean article prose."
            checked={searchEnabled}
            onToggle={() => setSearchEnabled((v: boolean) => !v)}
          />

          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
              <span>Backend Cascade</span>
              <ZenkoSelect
                ariaLabel="Web Search Backend Cascade"
                value={searchProvider}
                onChange={setSearchProvider}
                options={webSearchProviders.map((p) => ({ value: p.id, label: p.label }))}
              />
            </div>
            <InputField
              label="SearXNG Base URL (optional)"
              value={searxngUrl}
              onChange={setSearxngUrl}
              placeholder="http://127.0.0.1:8080"
              mono
            />
          </div>

          <SettingSwitchRow
            title="Allow Local / LAN SearXNG Endpoint"
            description="Explicit SSRF opt-in when pointing ZSearch at a self-hosted SearXNG instance on localhost or RFC1918 LAN."
            checked={allowPrivateSearxng}
            onToggle={() => setAllowPrivateSearxng((v) => !v)}
          />

          <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
            <InputField
              label={hasTavilySearchKey ? 'Tavily API Key (Saved)' : 'Tavily API Key (optional)'}
              type="password"
              value={tavilyKey}
              onChange={setTavilyKey}
              placeholder="tvly-..."
              mono
            />
            <InputField
              label={hasBraveSearchKey ? 'Brave Search Key (Saved)' : 'Brave Search Key (optional)'}
              type="password"
              value={braveKey}
              onChange={setBraveKey}
              placeholder="BSA..."
              mono
            />
          </div>

          <div className="flex justify-end border-t border-[var(--border)] pt-3">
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
                  toast('Saved web search settings', 'success')
                  onRefreshBootstrap?.()
                } catch (e: any) {
                  toast(e.message, 'error')
                } finally {
                  setSavingSearch(false)
                }
              }}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {savingSearch ? 'Saving...' : 'Save Web Search'}
            </button>
          </div>
        </div>
      </div>
    ),

    mcp_lsp: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                External MCP Client Servers ({mcpServers.length})
              </h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Connect stdio or Streamable HTTP MCP servers. Tools register lazily as deferred{' '}
                <code className="font-mono">mcp__&lt;server&gt;__*</code> schemas with zero context bloat.
              </p>
            </div>
            <button
              type="button"
              onClick={() => setMcpAddOpen((o) => !o)}
              className="z-btn z-btn-primary z-btn-sm"
            >
              {mcpAddOpen ? <X size={12.5} /> : <Plus size={12.5} />}
              <span>{mcpAddOpen ? 'Cancel' : 'Add MCP Server'}</span>
            </button>
          </div>

          {mcpAddOpen && (
            <div className="z-card-item flex flex-col gap-3 p-3.5">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <InputField label="Server Name" value={mcpName} onChange={setMcpName} placeholder="github" mono />
                <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                  <span>Transport</span>
                  <ZenkoSelect
                    ariaLabel="MCP Transport"
                    value={mcpTransport}
                    onChange={(v) => setMcpTransport(v as 'stdio' | 'http')}
                    options={[
                      { value: 'stdio', label: 'stdio', hint: 'Local subprocess' },
                      { value: 'http', label: 'http', hint: 'Streamable HTTP 2025-03-26' },
                    ]}
                  />
                </div>
              </div>
              {mcpTransport === 'stdio' ? (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <InputField label="Command" value={mcpCommand} onChange={setMcpCommand} placeholder="npx" mono />
                  <InputField
                    label="Args (space-separated)"
                    value={mcpArgs}
                    onChange={setMcpArgs}
                    placeholder="-y @modelcontextprotocol/server-..."
                    mono
                  />
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <InputField
                    label="Endpoint URL"
                    value={mcpUrl}
                    onChange={setMcpUrl}
                    placeholder="https://mcp.example.com/mcp"
                    mono
                  />
                  <InputField
                    label="Auth Vault Key (optional)"
                    value={mcpAuthSecret}
                    onChange={setMcpAuthSecret}
                    placeholder="MCP_TOKEN"
                    mono
                  />
                </div>
              )}
              <div className="flex flex-wrap items-center gap-4 text-[12px] text-[var(--muted)]">
                <div className="w-56">
                  <ZenkoSelect
                    ariaLabel="MCP Tool Risk Level"
                    value={mcpRisk}
                    onChange={setMcpRisk}
                    options={[
                      { value: '', label: 'Risk: Moderate (default)' },
                      { value: 'safe', label: 'Risk: Safe (Plan Mode ok)' },
                      { value: 'dangerous', label: 'Risk: Dangerous (HITL)' },
                    ]}
                  />
                </div>
                <label className="flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={mcpParallel}
                    onChange={(e) => setMcpParallel(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                  <span>Supports Parallel</span>
                </label>
                {mcpTransport === 'http' && (
                  <label className="flex cursor-pointer items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={mcpAllowPrivate}
                      onChange={(e) => setMcpAllowPrivate(e.target.checked)}
                      className="accent-[var(--accent)]"
                    />
                    <span>Allow Local / LAN URL</span>
                  </label>
                )}
              </div>
              <div className="flex justify-end">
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
                        res.sync_error
                          ? `Saved MCP server (sync warning: ${res.sync_error})`
                          : 'Saved & synced MCP server',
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
                  {mcpBusy === '__add__' ? 'Syncing...' : 'Save & Sync Tools'}
                </button>
              </div>
            </div>
          )}

          <div className="flex flex-col gap-2">
            {mcpServers.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-dashed border-[var(--border)] px-4 py-6 text-center font-mono text-[11.5px] text-[var(--muted)]">
                No external MCP servers configured yet. Click &ldquo;Add MCP Server&rdquo; to connect one.
              </div>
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
                        ? `Updated ${srv.name} (sync warning: ${res.sync_error})`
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
              mcpServers.map((srv) => (
                <div key={srv.name} className="z-card-item flex flex-col gap-2 px-3.5 py-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <button
                      type="button"
                      onClick={() => setExpandedMcp(expandedMcp === srv.name ? null : srv.name)}
                      className="flex min-w-0 flex-1 cursor-pointer flex-wrap items-center gap-2 text-left"
                    >
                      <span className="truncate font-mono text-[12.5px] font-semibold text-[var(--fg)]">
                        {srv.name}
                      </span>
                      <span className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                        {srv.transport}
                      </span>
                      <span className="font-mono text-[11px] text-[var(--muted)]">
                        {srv.enabled ? `${srv.tool_count} tool${srv.tool_count === 1 ? '' : 's'}` : 'disabled'}
                        {srv.catalog_dirty ? ' · dirty' : ''}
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
                            toast(
                              res.sync_error
                                ? `Updated ${srv.name} (sync warning: ${res.sync_error})`
                                : `${srv.name} ${srv.enabled ? 'disabled' : 'enabled'}`,
                              res.sync_error ? 'info' : 'success',
                            )
                          } catch (e: any) {
                            toast(e.message, 'error')
                          } finally {
                            setMcpBusy(null)
                          }
                        }}
                        className="z-btn z-btn-secondary z-btn-sm font-mono text-[10.5px]"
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
                        <RefreshCw size={12.5} className={mcpBusy === srv.name ? 'animate-spin' : ''} />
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
                        title="Remove server"
                      >
                        <Trash2 size={12.5} />
                      </button>
                    </div>
                  </div>
                  {srv.last_error && (
                    <div className="font-mono text-[11px] [overflow-wrap:anywhere] text-[var(--accent)]">
                      {srv.last_error}
                    </div>
                  )}
                  {expandedMcp === srv.name && srv.tools.length > 0 && (
                    <div className="flex flex-wrap gap-1.5 border-t border-[var(--border)] pt-2">
                      {srv.tools.map((t) => (
                        <span
                          key={t}
                          className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--muted)]"
                        >
                          {t}
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        </div>

        <div className="z-surface-card flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Pooled LSP Diagnostics</h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Lazy-spawned language servers with automatic idle reaping for zero idle RAM overhead.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <StatusPill label={`${lspActive.length} active · ${lspRegistry.length || 5} langs`} />
              {lspActive.length > 0 && (
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await api('/api/lsp/stop', { method: 'POST' })
                      onLspUpdated?.([])
                      toast('Stopped pooled LSP servers', 'info')
                    } catch (e: any) {
                      toast(e.message, 'error')
                    }
                  }}
                  className="z-btn z-btn-secondary z-btn-sm"
                >
                  Stop Pool
                </button>
              )}
            </div>
          </div>

          {lspRegistry.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {lspRegistry.map((lang) => {
                const running = lspActive.some((a) => a.server_id === lang.id && a.running)
                return (
                  <span
                    key={lang.id}
                    className={cn(
                      'rounded-[var(--radius-sm)] border px-2.5 py-1 font-mono text-[11px]',
                      running
                        ? 'border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_10%,transparent)] text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                    )}
                  >
                    {lang.label} ({lang.command})
                  </span>
                )
              })}
            </div>
          )}
        </div>
      </div>
    ),

    zbrowser_engine: () => {
      const effectiveEngineOpts =
        browserEngines.length > 0
          ? [
              { value: 'auto', label: 'Auto (Follow Priority Order Below)' },
              ...browserEngines.map((eng) => ({
                value: eng.id,
                label: eng.label,
                hint: browserStatus?.available_backends?.includes(eng.id) ? 'ready' : undefined,
              })),
            ]
          : browserEngineOptions.length > 0
            ? browserEngineOptions.map((o) => ({ value: o.value, label: o.label, hint: o.hint }))
            : [{ value: 'auto', label: 'Auto (Follow Priority Order Below)' }]

      const effectiveLaunchOpts =
        browserLaunchModeOptions.length > 0
          ? [
              ...browserLaunchModeOptions.map((o) => ({ value: o.value, label: o.label, hint: o.hint })),
              { value: 'attach', label: 'Attach (Existing CDP Endpoint)' },
            ]
          : [
              { value: 'headless', label: 'Headless (Silent Low-RAM)' },
              { value: 'gui', label: 'GUI (Visible Desktop Window)' },
              { value: 'attach', label: 'Attach (Existing CDP Endpoint)' },
            ]

      const browserCheckboxes: ReadonlyArray<{
        label: string
        checked: boolean
        toggle: () => void
      }> = [
        { label: 'Auto-escalate JS SPAs in zsearch', checked: browserAutoSpa, toggle: () => setBrowserAutoSpa((v: boolean) => !v) },
        { label: 'Mute audio in GUI windows', checked: browserMuteAudioInGui, toggle: () => setBrowserMuteAudioInGui((v: boolean) => !v) },
        { label: 'Block analytics & ad trackers (headless)', checked: browserBlockTrackers, toggle: () => setBrowserBlockTrackers((v: boolean) => !v) },
        { label: 'Block images (headless)', checked: browserBlockImagesHeadless, toggle: () => setBrowserBlockImagesHeadless((v: boolean) => !v) },
        { label: 'Allow localhost dev servers', checked: browserAllowLocalhost, toggle: () => setBrowserAllowLocalhost((v: boolean) => !v) },
        { label: 'Allow private LAN (RFC1918)', checked: browserAllowPrivateLan, toggle: () => setBrowserAllowPrivateLan((v: boolean) => !v) },
        { label: 'No focus steal (GUI windows)', checked: browserNoFocusSteal, toggle: () => setBrowserNoFocusSteal((v: boolean) => !v) },
      ]

      return (
        <div className="flex flex-col gap-5">
          {/* Live Telemetry & Runtime Controls */}
          <div className="z-surface-card flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                  ZBrowser Runtime &amp; Tabs
                </h2>
                <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                  Native Rust multi-engine browser prioritizing WebKit2GTK, Firefox BiDi, and Chromium CDP.
                </p>
              </div>
              <StatusPill
                label={browserEnabled ? (browserStatus?.running ? 'Running' : 'Hibernated') : 'Disabled'}
                accent={Boolean(browserStatus?.running)}
              />
            </div>

            <SettingSwitchRow
              title="Enable ZBrowser Agent Tool"
              description="Allow Zenko to open pages, run Page-Agent DOM actions, capture screenshots, and drive forms."
              checked={browserEnabled}
              onToggle={() => setBrowserEnabled((v: boolean) => !v)}
            />

            <BrowserBeamFrame
              overlay={browserOverlay}
              active={Boolean(browserStatus?.running)}
              borderRadius={10}
            >
              <div className="flex flex-col gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 font-mono text-[11px]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2 text-[var(--fg)]">
                    <span>
                      {browserStatus?.running
                        ? `Running · ${browserStatus.backend || 'cdp'} · ${browserStatus.mode} · ${browserStatus.tab_count} tab${browserStatus.tab_count === 1 ? '' : 's'}${browserStatus.suspended_tab_count ? ` (${browserStatus.suspended_tab_count} idle)` : ''}${browserStatus.downloads_count ? ` · ${browserStatus.downloads_count} dl` : ''}`
                        : `Hibernated · 0 MB RAM${browserStatus?.available_backends?.length ? ` · ready: ${browserStatus.available_backends.join(', ')}` : ''}`}
                    </span>
                    {browserStatus?.running &&
                      (typeof browserStatus.pss_mb === 'number' || typeof browserStatus.rss_mb === 'number') && (
                        <ZenkoTooltip
                          label={`Physical RAM (PSS): ${browserStatus.pss_mb ?? browserStatus.rss_mb} MB${typeof browserStatus.rss_mb === 'number' ? ` · RSS: ${browserStatus.rss_mb} MB` : ''}`}
                          side="top"
                        >
                          <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] text-[var(--accent)]">
                            {typeof browserStatus.pss_mb === 'number'
                              ? `${browserStatus.pss_mb} MB RAM`
                              : `${browserStatus.rss_mb} MB RSS`}
                            {typeof browserStatus.renderer_count === 'number'
                              ? ` · ${browserStatus.renderer_count} proc`
                              : ''}
                          </span>
                        </ZenkoTooltip>
                      )}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {(
                      [
                        { act: 'show', label: 'GUI' },
                        { act: 'hide', label: 'Headless' },
                        { act: 'devtools', label: 'DevTools' },
                        { act: 'trim_memory', label: 'Trim RAM' },
                        { act: 'suspend_idle', label: 'Suspend Idle' },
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
                            toast(`Browser ${label} succeeded`, 'success')
                          } catch (e: any) {
                            toast(e.message, 'error')
                          } finally {
                            setBrowserActionBusy(null)
                          }
                        }}
                        className="z-btn z-btn-secondary z-btn-sm"
                      >
                        {browserActionBusy === act ? '...' : label}
                      </button>
                    ))}
                  </div>
                </div>

                {browserStatus?.running && browserStatus.pending_dialog && (
                  <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--accent)] bg-[var(--surface)] px-2.5 py-1.5 text-[10.5px]">
                    <span className="truncate text-[var(--fg)]">
                      JS {browserStatus.pending_dialog.dialog_type}: &ldquo;{browserStatus.pending_dialog.message}&rdquo;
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
                              toast(`Dialog ${label.toLowerCase()}ed`, 'success')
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
                )}

                {browserStatus?.running && Array.isArray(browserStatus.tabs) && browserStatus.tabs.length > 0 && (
                  <div className="flex flex-col gap-1 border-t border-[var(--border)] pt-2">
                    {browserStatus.tabs.map((tab) => (
                      <div
                        key={tab.id}
                        className="flex items-center justify-between gap-2 rounded bg-[var(--surface)] px-2.5 py-1 text-[10.5px]"
                      >
                        <span className="min-w-0 truncate text-[var(--fg)]">
                          <span className={tab.active ? 'text-[var(--accent)]' : 'text-[var(--muted)]'}>
                            {tab.active ? '● ' : '○ '}[{tab.index}]
                          </span>{' '}
                          {tab.title || tab.url || 'about:blank'}
                        </span>
                        <span className="shrink-0 text-[10px] text-[var(--muted)]">
                          {tab.workspace || 'default'}
                          {tab.isolated ? ' · space' : ''}
                          {tab.playing_audio ? ' · audio' : ''}
                          {tab.suspended ? ' · suspended' : ''}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </BrowserBeamFrame>
          </div>

          {/* Engine, Priority Order & Advanced Guards */}
          <div className="z-surface-card flex flex-col gap-4">
            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
              <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                <span>Rendering Engine</span>
                <ZenkoSelect
                  ariaLabel="Browser Rendering Engine"
                  value={browserBackend}
                  onChange={setBrowserBackend}
                  options={effectiveEngineOpts}
                />
              </div>
              <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                <span>Default Launch Mode</span>
                <ZenkoSelect
                  ariaLabel="Browser Default Mode"
                  value={browserMode}
                  onChange={setBrowserMode}
                  options={effectiveLaunchOpts}
                />
              </div>
            </div>

            <div className="z-card-item flex flex-col gap-2.5 p-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <div className="text-[12.5px] font-medium text-[var(--fg)]">
                    Browser Priority Order (GUI &amp; Headless)
                  </div>
                  <div className="text-[11px] text-[var(--muted)]">
                    Used when Rendering Engine is Auto — first ready engine wins.
                  </div>
                </div>
                <button
                  type="button"
                  disabled={browserDefaultPriority.length === 0}
                  onClick={() => setBrowserPriority([...browserDefaultPriority])}
                  className="z-btn z-btn-secondary z-btn-sm"
                >
                  <RotateCcw size={11.5} /> Reset Default
                </button>
              </div>
              <div className="flex flex-col gap-1.5">
                {browserPriority.map((id, idx) => {
                  const meta = browserEngines.find((e) => e.id === id)
                  const ready = Boolean(browserStatus?.available_backends?.includes(id))
                  return (
                    <div
                      key={id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[11.5px]"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="w-5 shrink-0 font-mono text-[10.5px] text-[var(--accent)]">
                          #{idx + 1}
                        </span>
                        <span className="truncate text-[var(--fg)]">{meta?.label || id}</span>
                        <StatusPill label={ready ? 'ready' : 'not found'} accent={ready} />
                      </div>
                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          aria-label={`Move ${id} up`}
                          disabled={idx === 0}
                          onClick={() => moveBrowserPriority(idx, -1)}
                          className="z-btn z-btn-secondary z-btn-sm px-1.5"
                        >
                          <ChevronUp size={12} />
                        </button>
                        <button
                          type="button"
                          aria-label={`Move ${id} down`}
                          disabled={idx === browserPriority.length - 1}
                          onClick={() => moveBrowserPriority(idx, 1)}
                          className="z-btn z-btn-secondary z-btn-sm px-1.5"
                        >
                          <ChevronDown size={12} />
                        </button>
                        <button
                          type="button"
                          aria-label={`Remove ${id}`}
                          disabled={browserPriority.length <= 1}
                          onClick={() => removeBrowserPriority(id)}
                          className="z-btn z-btn-secondary z-btn-sm px-1.5"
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
                  <div className="flex flex-wrap items-center gap-2 pt-1">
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
            </div>

            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
              <InputField
                label="Custom Browser Binary (optional)"
                value={browserBinary}
                onChange={setBrowserBinary}
                placeholder={browserStatus?.binary_path || 'Auto-discovered'}
                mono
              />
              <InputField
                label="Attach CDP URL (optional)"
                value={browserCdpUrl}
                onChange={setBrowserCdpUrl}
                placeholder="http://127.0.0.1:9222"
                mono
              />
              <InputField
                label="Proxy URL (HTTP/SOCKS5, optional)"
                value={browserProxyUrl}
                onChange={setBrowserProxyUrl}
                placeholder="http://127.0.0.1:8080 or socks5://..."
                mono
              />
              <InputField
                label="Auto-Suspend Idle Tabs (secs, 0=off)"
                value={browserTabSuspendSecs}
                onChange={setBrowserTabSuspendSecs}
                placeholder="60"
                mono
              />
            </div>

            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-3">
              <InputField
                label="Idle Hibernate (secs)"
                value={browserIdleTimeoutSecs}
                onChange={setBrowserIdleTimeoutSecs}
                placeholder="180"
                mono
              />
              <InputField
                label="Viewport Width (px)"
                value={browserViewportWidth}
                onChange={setBrowserViewportWidth}
                placeholder="1280"
                mono
              />
              <InputField
                label="Viewport Height (px)"
                value={browserViewportHeight}
                onChange={setBrowserViewportHeight}
                placeholder="800"
                mono
              />
            </div>

            <InputField
              label="Allowed Domains Whitelist (comma-separated, optional)"
              value={browserAllowedDomains}
              onChange={setBrowserAllowedDomains}
              placeholder="Empty = unrestricted (e.g. example.com, *.github.com)"
              mono
            />

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              {browserCheckboxes.map((opt) => (
                <label
                  key={opt.label}
                  className="z-card-item flex cursor-pointer items-center gap-2.5 px-3 py-2 text-[12px] text-[var(--fg)]/85"
                >
                  <input
                    type="checkbox"
                    checked={opt.checked}
                    onChange={opt.toggle}
                    className="accent-[var(--accent)]"
                  />
                  <span>{opt.label}</span>
                </label>
              ))}
            </div>

            <div className="flex justify-end border-t border-[var(--border)] pt-3">
              <button
                type="button"
                disabled={savingBrowser}
                onClick={saveBrowserConfig}
                className="z-btn z-btn-primary z-btn-sm"
              >
                <Check size={13} /> {savingBrowser ? 'Saving...' : 'Save Browser Settings'}
              </button>
            </div>
          </div>
        </div>
      )
    },

    zbrowser_overlay: () => (
      <div className="flex flex-col gap-5">
        <div className="z-surface-card flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
                Browser Overlay, Beam &amp; Bibata Cursor
              </h2>
              <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                Live preview and configuration for Zenko Browser&apos;s GPU border aura, AI pointer, and Page-Agent HUD.
              </p>
            </div>
            {onOpenAppearance && (
              <button
                type="button"
                onClick={() => onOpenAppearance({ categoryId: 'zenko_browser', subId: 'browser_chrome' })}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <Palette size={12.5} /> Open in Appearance Studio
              </button>
            )}
          </div>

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

          <div className="flex justify-end border-t border-[var(--border)] pt-3">
            <button
              type="button"
              disabled={savingBrowser}
              onClick={saveBrowserConfig}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Check size={13} /> {savingBrowser ? 'Saving...' : 'Save Browser Overlay'}
            </button>
          </div>
        </div>
      </div>
    ),
  }

  const renderPageContent = () => {
    const renderer = PAGE_RENDERERS[activeEntry?.page.id || 'providers'] || PAGE_RENDERERS.providers
    return renderer()
  }

  return (
    <div className="relative flex h-full w-full min-w-0 flex-1 overflow-hidden bg-[var(--bg)]">
      {/* Mobile Sidebar Backdrop */}
      {mobileNavOpen && (
        <button
          type="button"
          aria-label="Close settings menu"
          onClick={() => setMobileNavOpen(false)}
          className="fixed inset-0 z-30 bg-black/55 backdrop-blur-[2px] md:hidden"
        />
      )}

      {/* Left Hierarchical Settings Studio Sidebar */}
      <aside
        className={cn(
          'fixed inset-y-0 left-0 z-40 flex w-[274px] max-w-[85vw] shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg)] transition-transform duration-200 md:static md:translate-x-0',
          mobileNavOpen ? 'translate-x-0 shadow-2xl' : '-translate-x-full',
        )}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3.5">
          <button
            type="button"
            onClick={() => (onBackToChat ? onBackToChat() : onSaved())}
            className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <ArrowLeft size={14} />
            <span>Back to Chat</span>
          </button>
          {onToggleMode && (
            <ZenkoTooltip
              label={activeMode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
              side="bottom"
            >
              <ThemeToggle
                mode={activeMode}
                variant={themeTransition}
                iconVariant={ui?.motion?.theme_toggle_icon || 'default'}
                start="top-left"
                onToggle={onToggleMode}
                aria-label="Switch global Dark / Light theme"
                className="h-7 w-7 rounded-lg border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]"
                iconClassName="size-3.5"
              />
            </ZenkoTooltip>
          )}
        </div>

        {/* Instant Keyboard Search (/) */}
        <div className="border-b border-[var(--border)]/70 px-3 py-2.5">
          <div className="relative flex items-center">
            <Search
              size={13}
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
              placeholder="Search settings... (/)"
              aria-label="Search Settings Studio"
              className="w-full rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 py-1.5 pl-8 pr-7 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/70 transition-colors focus:border-[var(--accent)] focus:outline-none"
            />
            {searchQuery && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setSearchQuery('')}
                className="absolute right-2 flex h-4 w-4 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={11.5} />
              </button>
            )}
          </div>
        </div>

        {/* Hierarchical Settings Tree */}
        <CompactScrollArea className="flex-1" viewportClassName="px-3 py-4 pr-3.5">
          <nav className="flex flex-col gap-3">
            {searchQuery.trim() ? (
              <div className="flex flex-col gap-1.5">
                <div className="mb-1 flex items-center justify-between px-2 font-mono text-[10.5px] text-[var(--muted)]">
                  <span>Results ({searchHits.length})</span>
                  <button
                    type="button"
                    onClick={() => setSearchQuery('')}
                    className="cursor-pointer text-[var(--accent)] hover:underline"
                  >
                    Reset
                  </button>
                </div>
                {searchHits.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-[var(--border)] px-3 py-4 text-center text-[11.5px] text-[var(--muted)]">
                    No settings match &ldquo;{searchQuery.trim()}&rdquo;.
                  </div>
                ) : (
                  searchHits.map(({ group, page }) => {
                    const IconComp = PAGE_ICON_MAP[page.icon] || Sliders
                    const active = activeEntry?.page.id === page.id
                    return (
                      <button
                        key={page.id}
                        type="button"
                        onClick={() => selectPage(page.id)}
                        className={cn(
                          'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg px-2.5 py-2 text-left transition-colors',
                          active
                            ? 'bg-[var(--card)] text-[var(--fg)]'
                            : 'text-[var(--fg)]/85 hover:bg-[var(--surface)]',
                        )}
                      >
                        <span className="flex items-center gap-2 text-[12.5px] font-medium">
                          <IconComp size={13} style={{ color: active ? 'var(--accent)' : 'var(--muted)' }} />
                          <span className="truncate">{page.label}</span>
                        </span>
                        <span className="pl-5 font-mono text-[10px] text-[var(--muted)]">
                          {group.label}
                        </span>
                      </button>
                    )
                  })
                )}
              </div>
            ) : (
              groups.map((grp) => {
                const isOpen = expandedGroups[grp.id] !== false
                return (
                  <div key={grp.id} className="flex flex-col gap-1">
                    <button
                      type="button"
                      onClick={() =>
                        setExpandedGroups((prev) => ({ ...prev, [grp.id]: !isOpen }))
                      }
                      className="flex w-full cursor-pointer items-center justify-between px-2 py-1 text-left font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
                    >
                      <span className="truncate">{grp.label}</span>
                      <ChevronDown
                        size={12}
                        className={cn('shrink-0 transition-transform duration-150', !isOpen && '-rotate-90')}
                      />
                    </button>
                    {isOpen && (
                      <div className="flex flex-col gap-0.5 border-l border-[var(--border)] pl-2">
                        {grp.pages.map((page: SettingsPageSchema) => {
                          const IconComp = PAGE_ICON_MAP[page.icon] || Sliders
                          const active = activeEntry?.page.id === page.id
                          const badge = PAGE_STATUS_BADGE[page.id]
                          return (
                            <button
                              key={page.id}
                              type="button"
                              onClick={() => selectPage(page.id)}
                              className={cn(
                                'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition-colors',
                                active
                                  ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                                  : 'text-[var(--muted)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
                              )}
                            >
                              <span className="flex min-w-0 items-center gap-2">
                                <IconComp
                                  size={13.5}
                                  className="shrink-0"
                                  style={{ color: active ? 'var(--accent)' : undefined }}
                                />
                                <span className="truncate">{page.label}</span>
                              </span>
                              {badge && (
                                <span
                                  className={cn(
                                    'shrink-0 font-mono text-[10px]',
                                    active ? 'text-[var(--accent)]' : 'text-[var(--muted)]/80',
                                  )}
                                >
                                  {badge}
                                </span>
                              )}
                            </button>
                          )
                        })}
                      </div>
                    )}
                  </div>
                )
              })
            )}
          </nav>
        </CompactScrollArea>

        {/* Cross-Studio Footer Shortcut */}
        {onOpenAppearance && (
          <div className="border-t border-[var(--border)] p-3">
            <button
              type="button"
              onClick={() => onOpenAppearance()}
              className="z-card-item flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-[12px] font-medium text-[var(--fg)]/90 transition-colors hover:text-[var(--fg)]"
            >
              <span className="inline-flex items-center gap-2">
                <Palette size={13.5} style={{ color: 'var(--accent)' }} />
                <span>Appearance Studio</span>
              </span>
              <ArrowRight size={12.5} className="text-[var(--muted)]" />
            </button>
          </div>
        )}
      </aside>

      {/* Right Full-Screen Settings Stage */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {/* Compact Mobile Top Bar (<md) */}
        <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--bg)] px-4 py-2.5 md:hidden">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setMobileNavOpen(true)}
              aria-label="Open Settings sections"
              className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
            >
              <PanelLeftOpen size={15} />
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
            <ArrowLeft size={13.5} /> Chat
          </button>
        </div>

        <CompactScrollArea
          smooth={smoothScroll}
          className="min-h-0 min-w-0 flex-1"
          viewportClassName="px-4 py-6 sm:px-8 sm:py-8 lg:px-14"
        >
          <div className="mx-auto flex w-full max-w-[980px] flex-col gap-7">
            {/* Page Breadcrumb + Title + Prev/Next Navigation */}
            <div className="flex flex-wrap items-start justify-between gap-4 border-b border-[var(--border)]/70 pb-5">
              <div className="min-w-0">
                {activeEntry && (
                  <div className="mb-1 font-mono text-[11px] text-[var(--muted)]">
                    Settings / {activeEntry.group.label} / {activeEntry.page.label}
                  </div>
                )}
                <h1
                  className="text-[26px] font-semibold tracking-[-0.03em] text-[var(--fg)] sm:text-[28px]"
                  style={{ fontFamily: 'var(--font-display)' }}
                >
                  {activeEntry?.page.label || 'Settings Studio'}
                </h1>
                <p className="mt-1 max-w-2xl text-[13.5px] leading-relaxed text-[var(--muted)]">
                  {activeEntry?.page.subtitle}
                </p>
              </div>

              <div className="flex shrink-0 items-center gap-1.5">
                <ZenkoTooltip label="Previous section" side="bottom">
                  <button
                    type="button"
                    onClick={() => goStep(-1)}
                    aria-label="Previous settings section"
                    className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
                  >
                    <ArrowLeft size={13.5} />
                  </button>
                </ZenkoTooltip>
                <ZenkoTooltip label="Next section" side="bottom">
                  <button
                    type="button"
                    onClick={() => goStep(1)}
                    aria-label="Next settings section"
                    className="z-btn z-btn-secondary z-btn-icon h-8 w-8 rounded-lg"
                  >
                    <ArrowRight size={13.5} />
                  </button>
                </ZenkoTooltip>
              </div>
            </div>

            {/* Active Settings Section Body */}
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={activeEntry?.page.id || 'providers'}
                initial={reduce ? { opacity: 1 } : { opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reduce ? { opacity: 1 } : { opacity: 0, y: -4 }}
                transition={{ duration: 0.16, ease: EASE_OUT }}
                className="min-w-0"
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
