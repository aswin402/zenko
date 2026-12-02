import { useEffect, useRef, useState } from 'react'
import {
  Check,
  ChevronDown,
  ChevronUp,
  Globe,
  Layers,
  Palette,
  Plus,
  RefreshCw,
  RotateCcw,
  Sliders,
  Trash2,
  X,
  Zap,
} from 'lucide-react'
import { api, formatCompactTokens } from '@/lib/api'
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
  WebSearchProviderDescriptor,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  FALLBACK_CONCISE_MODES,
  FALLBACK_ZMODES,
  formatZModeSpecChips,
  type ConciseUpdatePatch,
} from '@/components/chat/ZModeControl'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { Tabs, TabsList, TabsTrigger } from '@/components/motion/tabs'
import { TokenEconomyPanel } from './TokenEconomyPanel'
import { BrowserBeamFrame, BrowserOverlayStudio } from './BrowserOverlayStudio'
import { InputField, ScrollPage, splitShellArgs, type SecondaryTabsVariant } from './shared'

// ─── Setup & Settings View ────────────────────────────────────────────────────

export function SetupView({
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
  tabsVariant = 'pill',
  smoothScroll = true,
  toast,
}: {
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
  tabsVariant?: SecondaryTabsVariant
  smoothScroll?: boolean
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [setupSection, setSetupSection] = useState<'all' | 'core' | 'extensions'>('all')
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

  // Phase 7: Pluggable Web Search + External MCP Client Servers + Pooled LSP
  const [searchEnabled, setSearchEnabled] = useState(config?.web_search?.enabled ?? true)
  const [searchProvider, setSearchProvider] = useState(config?.web_search?.provider || 'auto')
  const [searxngUrl, setSearxngUrl] = useState(config?.web_search?.searxng_url || '')
  const [allowPrivateSearxng, setAllowPrivateSearxng] = useState(
    Boolean(config?.web_search?.allow_private_searxng),
  )
  const [braveKey, setBraveKey] = useState('')
  const [tavilyKey, setTavilyKey] = useState('')
  const [savingSearch, setSavingSearch] = useState(false)

  // Phase 12: ZBrowser Native Multi-Engine Agent Browser (Customizable Priority Order)
  const [browserEnabled, setBrowserEnabled] = useState(config?.browser?.enabled ?? true)
  const [browserBackend, setBrowserBackend] = useState(config?.browser?.backend || 'auto')
  const [browserPriority, setBrowserPriority] = useState<string[]>(
    Array.isArray(config?.browser?.priority_order) ? config.browser.priority_order : [],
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
  const [browserOverlay, setBrowserOverlay] = useState<BrowserOverlayConfig>({
    chrome_style: config?.browser?.overlay?.chrome_style || 'minimal',
    window_controls: config?.browser?.overlay?.window_controls || 'minimal_glyphs',
    beam_enabled: config?.browser?.overlay?.beam_enabled ?? true,
    beam_style: config?.browser?.overlay?.beam_style || 'md',
    beam_color_variant: config?.browser?.overlay?.beam_color_variant || 'theme_accent',
    beam_strength: config?.browser?.overlay?.beam_strength ?? 0.75,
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
  const [browserWindowControlStyles, setBrowserWindowControlStyles] = useState<BrowserMenuPositionDescriptor[]>([])
  const [browserStatus, setBrowserStatus] = useState<BrowserStatusPayload | null>(null)
  const [savingBrowser, setSavingBrowser] = useState(false)
  const [browserActionBusy, setBrowserActionBusy] = useState<string | null>(null)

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
      if (Array.isArray(res?.window_control_styles)) setBrowserWindowControlStyles(res.window_control_styles)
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

  const save = async () => {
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
          fallbacks: fallbacks.split(',').map((s: string) => s.trim()).filter(Boolean),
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
      onSaved()
    } catch (e: any) {
      toast(e.message, 'error')
    } finally {
      setSaving(false)
    }
  }

  return (
    <ScrollPage smoothScroll={smoothScroll}>
      <div className="mx-auto flex w-full max-w-[860px] flex-col gap-6">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[22px] font-semibold tracking-[-0.03em]" style={{ fontFamily: 'var(--font-display)' }}>
              Settings & Setup
            </h1>
            <p className="mt-1 text-[13px] text-[var(--muted)]">
              Secrets are encrypted at rest with ChaCha20-Poly1305 and never exposed to shell tools or LLM context.
            </p>
          </div>
          <Tabs
            value={setupSection}
            onValueChange={(v) => setSetupSection(v as 'all' | 'core' | 'extensions')}
            variant={tabsVariant}
          >
            <TabsList>
              <TabsTrigger value="all" icon={<Layers size={13} />}>All</TabsTrigger>
              <TabsTrigger value="core" icon={<Sliders size={13} />}>Providers &amp; Policy</TabsTrigger>
              <TabsTrigger value="extensions" icon={<Globe size={13} />}>Search &amp; MCP</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>

        {setupSection !== 'extensions' && (
        <div className="grid gap-5 md:grid-cols-2">
          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <strong className="text-[14px]">{activeDesc?.label || 'LLM'} Provider</strong>
              <span
                className="rounded-full border px-2 py-0.5 font-mono text-[11px]"
                style={
                  !needsKey || hasSelectedKey
                    ? {
                        color: 'var(--muted)',
                        borderColor: 'var(--border)',
                        backgroundColor: 'var(--surface)',
                      }
                    : {
                        color: 'var(--accent)',
                        borderColor: 'color-mix(in srgb, var(--accent) 38%, transparent)',
                        backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
                      }
                }
              >
                {!needsKey ? 'No Key Needed' : hasSelectedKey ? 'Vault Key Set' : 'Key Required'}
              </span>
            </div>

            <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
              <span>Provider</span>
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
            {activeDesc && (
              <p className="-mt-1 text-[11.5px] text-[var(--muted)]">{activeDesc.description}</p>
            )}

            <InputField
              label={needsKey ? 'API Key (blank keeps existing)' : 'API Key (optional)'}
              type="password"
              value={apiKey}
              onChange={setApiKey}
              placeholder={activeDesc?.vault_secret_key || 'Paste API key...'}
              mono
            />
            <InputField label="Base URL" value={baseUrl} onChange={setBaseUrl} mono />
            <InputField
              label="Lead Model (auto-discovered if blank)"
              value={leadModel}
              onChange={setLeadModel}
              placeholder="Pick live model below or paste ID..."
              mono
            />
            <InputField
              label="Fast / Subagent Model"
              value={fastModel}
              onChange={setFastModel}
              placeholder="Optional faster model ID..."
              mono
            />

            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between text-[11px] text-[var(--muted)]">
                <span>
                  Live Working Models ({discoveredModels.length}) · Free First
                </span>
                <button
                  type="button"
                  onClick={() => loadLiveModels(providerKind, baseUrl, true)}
                  className="inline-flex cursor-pointer items-center gap-1 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
                >
                  <RefreshCw size={10.5} className={loadingModels ? 'animate-spin' : ''} /> Refresh
                </button>
              </div>
              <CompactScrollArea
                autoHeight
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]"
                viewportClassName="max-h-36 p-2 pr-3"
              >
                <div className="flex flex-wrap gap-1.5">
                {loadingModels ? (
                  <span className="font-mono text-[11px] text-[var(--muted)]">
                    Fetching live models & context windows...
                  </span>
                ) : discoveredModels.length === 0 ? (
                  <span className="font-mono text-[11px] text-[var(--muted)]">
                    No live models fetched yet — verify key or click Refresh.
                  </span>
                ) : (
                  discoveredModels.slice(0, 24).map((m) => (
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
                      <span>{m.id}</span>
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

            {providerKind === 'openrouter' && (
              <InputField label="Fallbacks (comma-separated)" value={fallbacks} onChange={setFallbacks} mono />
            )}
            <div className="flex items-center gap-2">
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
                Verify Key
              </button>
              {providerStatus && (
                <span className="font-mono text-[11.5px] text-[var(--muted)]">{providerStatus}</span>
              )}
            </div>
          </div>

          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <strong className="text-[14px]">Telegram, Workspace & Policy</strong>
              <span className="font-mono text-[11px] text-[var(--muted)]">
                {hasTelegram ? 'TG Token Set' : 'Optional'}
              </span>
            </div>
            <InputField label="Telegram Bot Token (@BotFather)" type="password" value={tgToken} onChange={setTgToken} placeholder="123456:AAH..." mono />
            <label className="flex cursor-pointer items-center gap-2 text-[13px]">
              <input type="checkbox" checked={tgEnabled} onChange={(e) => setTgEnabled(e.target.checked)} className="accent-[var(--accent)]" />
              <span>Enable 24/7 Telegram Gateway</span>
            </label>
            <div className="flex items-center gap-2">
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
                    setTgStatus(`@${res.username || res.first_name}`)
                  } catch (e: any) {
                    setTgStatus(e.message)
                  }
                }}
              >
                Test Bot
              </button>
              {tgStatus && <span className="font-mono text-[11.5px] text-[var(--muted)]">{tgStatus}</span>}
            </div>

            <div className="my-1 h-px bg-[var(--border)]" />
            <InputField label="Workspace Directory" value={workspaceDir} onChange={setWorkspaceDir} mono />
            <div className="grid grid-cols-2 gap-3">
              <InputField label="Daily Cap (USD)" value={budget} onChange={setBudget} mono />
              <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                <span>Execution Policy</span>
                <ZenkoSelect
                  ariaLabel="Execution Policy"
                  value={policyMode}
                  onChange={setPolicyMode}
                  options={[
                    { value: 'autonomous', label: 'Autonomous', hint: 'Full freedom + dangerous-command guard' },
                    { value: 'balanced', label: 'Balanced', hint: 'Ask before shell commands' },
                    { value: 'strict', label: 'Strict', hint: 'Ask before writes & shell' },
                    { value: 'plan', label: 'Plan', hint: 'Read-only inspection' },
                  ]}
                />
              </div>
            </div>
            <div className="flex items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)]/50 px-3.5 py-2.5">
              <div>
                <div className="text-[12.5px] font-medium text-[var(--fg)]">
                  Live Response Streaming
                </div>
                <div className="text-[11px] text-[var(--muted)]">
                  Stream model tokens in real time over SSE (can also be pinned in Chatbox or Right Dock via Customization).
                </div>
              </div>
              <button
                type="button"
                role="switch"
                aria-label="Toggle Live Response Streaming"
                aria-checked={effectiveStreaming}
                onClick={() => {
                  if (onToggleStreaming) {
                    onToggleStreaming()
                  } else {
                    setLocalStreaming((v: boolean) => !v)
                  }
                }}
                className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
                style={{
                  backgroundColor: effectiveStreaming ? 'var(--accent)' : 'var(--bg)',
                  borderColor: effectiveStreaming ? 'var(--accent)' : 'var(--border)',
                }}
              >
                <span
                  className={cn(
                    'inline-block h-3.5 w-3.5 rounded-full bg-white shadow-xs transition-transform',
                    effectiveStreaming ? 'translate-x-5' : 'translate-x-1',
                  )}
                />
              </button>
            </div>
            <button type="button" disabled={saving} onClick={save} className="z-btn z-btn-primary mt-auto w-full py-2.5">
              <Check size={14} /> {saving ? 'Saving...' : 'Save Configuration'}
            </button>
          </div>

          {/* Unified ZMode Engine (Bundles Context Compression, Code Minimalism & Token Economy) */}
          <div className="z-surface-card flex flex-col gap-3.5 md:col-span-2">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="flex items-start gap-2.5">
                <div
                  className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border"
                  style={
                    zmode !== 'lite'
                      ? {
                          borderColor: 'color-mix(in srgb, var(--accent) 45%, var(--border))',
                          backgroundColor: 'color-mix(in srgb, var(--accent) 12%, var(--surface))',
                          color: 'var(--accent)',
                        }
                      : {
                          borderColor: 'var(--border)',
                          backgroundColor: 'var(--surface)',
                          color: 'var(--muted)',
                        }
                  }
                >
                  <Zap size={15} />
                </div>
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <strong className="text-[14px]">ZMode Engine</strong>
                    <span
                      className="rounded-full border px-2 py-0.5 font-mono text-[10.5px]"
                      style={
                        zmode !== 'lite'
                          ? {
                              color: 'var(--accent)',
                              borderColor: 'color-mix(in srgb, var(--accent) 42%, transparent)',
                              backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
                            }
                          : {
                              color: 'var(--muted)',
                              borderColor: 'var(--border)',
                              backgroundColor: 'var(--surface)',
                            }
                      }
                    >
                      {activeZModeDesc.label.toUpperCase()}
                      {zmodeCustomized ? ' · CUSTOM' : ''}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[12px] text-[var(--muted)]">
                    Unified efficiency preset bundling concise prose, 7-rung code minimalism, 3-tier dedup/Read-Less,
                    compaction ratios, soft tool pruning, and P90 loop guard. Synced live with the chat bar and{' '}
                    <code className="font-mono">zenko.toml</code>.
                  </p>
                </div>
              </div>

              <div className="flex items-center gap-2">
                {zmodeCustomized && onSelectZMode && (
                  <button
                    type="button"
                    disabled={savingConcise}
                    onClick={() => applyZModeSelection(zmode)}
                    className="z-btn z-btn-secondary z-btn-sm"
                  >
                    <RotateCcw size={12} />
                    <span>Reset to {activeZModeDesc.label}</span>
                  </button>
                )}
                {onCustomizeConciseButton && (
                  <button
                    type="button"
                    onClick={onCustomizeConciseButton}
                    className="z-btn z-btn-secondary z-btn-sm"
                  >
                    <Palette size={12} />
                    <span>Customize Chat Button</span>
                  </button>
                )}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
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
                      'flex cursor-pointer flex-col gap-1.5 rounded-xl border p-3 text-left transition-all disabled:opacity-60',
                      selected
                        ? 'border-[var(--accent)] bg-[var(--accent)]/10 text-[var(--fg)]'
                        : 'border-[var(--border)] bg-[var(--bg)]/60 text-[var(--fg)]/85 hover:border-[var(--muted)]/55',
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex items-center gap-1.5 text-[12.5px] font-semibold">
                        <span>{m.label}</span>
                        {m.id === 'balanced' && (
                          <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1 py-px font-mono text-[9.5px] font-normal text-[var(--muted)]">
                            Default
                          </span>
                        )}
                      </span>
                      {selected && (
                        <span
                          className="flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[var(--primary-fg)]"
                          style={{ backgroundColor: 'var(--accent)' }}
                        >
                          <Check size={10} strokeWidth={2.8} />
                        </span>
                      )}
                    </div>
                    <span className="text-[11px] font-medium leading-snug text-[var(--fg)]/80">
                      {m.tagline}
                    </span>
                    <span className="text-[10.5px] leading-snug text-[var(--muted)]">
                      {m.description}
                    </span>
                    <div className="mt-auto flex flex-wrap gap-1 pt-1">
                      {chips.slice(0, 4).map((chip) => (
                        <span
                          key={chip}
                          className="rounded border border-[var(--border)]/80 bg-[var(--surface)]/80 px-1.5 py-px font-mono text-[9.5px] text-[var(--muted)]"
                        >
                          {chip}
                        </span>
                      ))}
                    </div>
                  </button>
                )
              })}
            </div>

            <div className="border-t border-[var(--border)]/70 pt-2.5">
              <button
                type="button"
                onClick={() => setFineTuneOpen((v) => !v)}
                className="flex w-full cursor-pointer items-center justify-between rounded-lg px-1 py-1 text-left text-[12px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
              >
                <span className="flex items-center gap-1.5 font-medium">
                  <Sliders size={12.5} />
                  <span>Fine-Tune Context Overrides</span>
                  <span className="font-mono text-[10.5px] opacity-80">
                    (prose: {conciseMode} · read-less: {readLessEnabled ? 'on' : 'off'} · auto-clarity:{' '}
                    {autoClarityEnabled ? 'on' : 'off'})
                  </span>
                </span>
                <ChevronDown
                  size={13}
                  className={cn('transition-transform duration-150', fineTuneOpen && 'rotate-180')}
                />
              </button>

              {fineTuneOpen && (
                <div className="mt-2.5 flex flex-col gap-3">
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    {effectiveConciseModes.map((m) => {
                      const selected = conciseMode === m.id
                      return (
                        <button
                          key={m.id}
                          type="button"
                          disabled={savingConcise}
                          onClick={() => applyConcisePatch({ concise_mode: m.id })}
                          className={cn(
                            'flex cursor-pointer flex-col gap-0.5 rounded-xl border p-2.5 text-left transition-all disabled:opacity-60',
                            selected
                              ? 'border-[var(--accent)] bg-[var(--accent)]/10 text-[var(--fg)]'
                              : 'border-[var(--border)] bg-[var(--bg)]/60 text-[var(--fg)]/85 hover:border-[var(--muted)]/55',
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
                    <div className="flex items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)]/50 px-3.5 py-2.5">
                      <div>
                        <div className="text-[12.5px] font-medium text-[var(--fg)]">
                          Auto-Clarity Safety Hatch
                        </div>
                        <div className="text-[11px] text-[var(--muted)]">
                          Always expands to full clear English for security warnings or irreversible ops.
                        </div>
                      </div>
                      <button
                        type="button"
                        role="switch"
                        aria-label="Toggle Auto-Clarity"
                        aria-checked={autoClarityEnabled}
                        disabled={savingConcise}
                        onClick={() => applyConcisePatch({ auto_clarity: !autoClarityEnabled })}
                        className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
                        style={{
                          backgroundColor: autoClarityEnabled ? 'var(--accent)' : 'var(--bg)',
                          borderColor: autoClarityEnabled ? 'var(--accent)' : 'var(--border)',
                        }}
                      >
                        <span
                          className={cn(
                            'inline-block h-3.5 w-3.5 rounded-full bg-white shadow-xs transition-transform',
                            autoClarityEnabled ? 'translate-x-5' : 'translate-x-1',
                          )}
                        />
                      </button>
                    </div>

                    <div className="flex items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg)]/50 px-3.5 py-2.5">
                      <div>
                        <div className="text-[12.5px] font-medium text-[var(--fg)]">
                          Read-Less Tool Compression
                        </div>
                        <div className="text-[11px] text-[var(--muted)]">
                          Compresses verbose JSON, CSV, test logs, and build output before LLM context (never alters{' '}
                          <code className="font-mono">read_file</code>).
                        </div>
                      </div>
                      <button
                        type="button"
                        role="switch"
                        aria-label="Toggle Read-Less Tool Compression"
                        aria-checked={readLessEnabled}
                        disabled={savingConcise}
                        onClick={() => applyConcisePatch({ read_less: !readLessEnabled })}
                        className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors"
                        style={{
                          backgroundColor: readLessEnabled ? 'var(--accent)' : 'var(--bg)',
                          borderColor: readLessEnabled ? 'var(--accent)' : 'var(--border)',
                        }}
                      >
                        <span
                          className={cn(
                            'inline-block h-3.5 w-3.5 rounded-full bg-white shadow-xs transition-transform',
                            readLessEnabled ? 'translate-x-5' : 'translate-x-1',
                          )}
                        />
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Native Token Economy Engine (Micro-Skills, Soft Tool Pruning, P90 Loop Guard, Net ROI Ledger) */}
          <TokenEconomyPanel
            toast={toast}
            syncKey={`${zmode}:${zmodeCustomized ? '1' : '0'}`}
            onEconomyConfigChanged={(customized) => {
              if (typeof customized === 'boolean') onZModeCustomizedChange?.(customized)
            }}
          />
        </div>
        )}

        {/* Phase 7: Pluggable Web Search, External MCP Client Servers & Pooled LSP */}
        {setupSection !== 'core' && (
        <div className="grid gap-5 md:grid-cols-2">
          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <strong className="text-[14px]">ZSearch Native Metasearch (zsearch)</strong>
              <label className="flex cursor-pointer items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
                <input
                  type="checkbox"
                  checked={searchEnabled}
                  onChange={(e) => setSearchEnabled(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>{searchEnabled ? 'Enabled' : 'Disabled'}</span>
              </label>
            </div>
            <p className="text-[11.5px] leading-relaxed text-[var(--muted)]">
              Parallel category-routed metasearch with Weighted RRF, Readability extraction, and zero-RAM SQLite FTS5 recall cache.
            </p>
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
            <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--muted)]">
              <input
                type="checkbox"
                checked={allowPrivateSearxng}
                onChange={(e) => setAllowPrivateSearxng(e.target.checked)}
                className="accent-[var(--accent)]"
              />
              <span>Allow local/LAN SearXNG URL (SSRF opt-in)</span>
            </label>
            <div className="grid grid-cols-2 gap-3">
              <InputField
                label={hasTavilySearchKey ? 'Tavily Key (Set)' : 'Tavily API Key'}
                type="password"
                value={tavilyKey}
                onChange={setTavilyKey}
                placeholder="tvly-..."
                mono
              />
              <InputField
                label={hasBraveSearchKey ? 'Brave Key (Set)' : 'Brave Search Key'}
                type="password"
                value={braveKey}
                onChange={setBraveKey}
                placeholder="BSA..."
                mono
              />
            </div>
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
              className="z-btn z-btn-secondary z-btn-sm mt-auto w-full"
            >
              <Check size={13} /> {savingSearch ? 'Saving...' : 'Save Web Search'}
            </button>
          </div>

          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <strong className="text-[14px]">ZBrowser Agent Browser (zbrowser)</strong>
              <label className="flex cursor-pointer items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
                <input
                  type="checkbox"
                  checked={browserEnabled}
                  onChange={(e) => setBrowserEnabled(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>{browserEnabled ? 'Enabled' : 'Disabled'}</span>
              </label>
            </div>
            <p className="text-[11.5px] leading-relaxed text-[var(--muted)]">
              Native Rust multi-engine browser prioritizing Zenko Browser (WebKit2GTK) first, then Firefox (native WebDriver BiDi), your chosen browser (Helium, Safari, Brave, Vivaldi, Edge), and Chrome/Chromium (CDP) for both GUI and Headless modes.
            </p>
            <BrowserBeamFrame overlay={browserOverlay} active={Boolean(browserStatus?.running)} borderRadius={10}>
            <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface-2)] px-3 py-2 font-mono text-[11px]">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2 text-[var(--text)]">
                  <span>
                    {browserStatus?.running
                      ? `Running · ${browserStatus.backend || 'cdp'} · ${browserStatus.mode} · ${browserStatus.tab_count} tab${browserStatus.tab_count === 1 ? '' : 's'}${browserStatus.suspended_tab_count ? ` (${browserStatus.suspended_tab_count} idle)` : ''}${browserStatus.downloads_count ? ` · ${browserStatus.downloads_count} dl` : ''}`
                      : `Hibernated · 0 MB RAM${browserStatus?.available_backends?.length ? ` · ready: ${browserStatus.available_backends.join(', ')}` : ''}`}
                  </span>
                  {browserStatus?.running &&
                    (typeof browserStatus.pss_mb === 'number' || typeof browserStatus.rss_mb === 'number') && (
                      <ZenkoTooltip
                        label={`Physical RAM (PSS): ${browserStatus.pss_mb ?? browserStatus.rss_mb} MB${typeof browserStatus.rss_mb === 'number' ? ` · RSS: ${browserStatus.rss_mb} MB` : ''}${typeof browserStatus.renderer_count === 'number' ? ` · ${browserStatus.renderer_count} renderer${browserStatus.renderer_count === 1 ? '' : 's'}` : ''}`}
                        side="top"
                      >
                        <span className="cursor-default rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[10px] text-[var(--accent)]">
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
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-xs)] border border-[var(--accent)] bg-[var(--bg)] px-2.5 py-1.5 text-[10.5px]">
                  <span className="truncate text-[var(--text)]">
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
              {browserStatus?.running && browserStatus.last_action && (
                <div className="truncate text-[10.5px] text-[var(--muted)]">
                  last: {browserStatus.last_action}
                </div>
              )}
              {browserStatus?.running && Array.isArray(browserStatus.tabs) && browserStatus.tabs.length > 0 && (
                <div className="flex flex-col gap-1 border-t border-[var(--border)] pt-2">
                  {browserStatus.tabs.map((tab) => (
                    <div
                      key={tab.id}
                      className="flex items-center justify-between gap-2 rounded-[var(--radius-xs)] bg-[var(--bg)] px-2 py-1 text-[10.5px]"
                    >
                      <span className="truncate text-[var(--text)]">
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
            <div className="grid grid-cols-2 gap-3">
              <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                <span>Rendering Engine</span>
                <ZenkoSelect
                  ariaLabel="Browser Rendering Engine"
                  value={browserBackend}
                  onChange={setBrowserBackend}
                  options={[
                    { value: 'auto', label: 'Auto (Follow Priority Order Below)' },
                    ...browserEngines.map((eng) => ({
                      value: eng.id,
                      label: eng.label,
                      hint: browserStatus?.available_backends?.includes(eng.id) ? 'ready' : undefined,
                    })),
                  ]}
                />
              </div>
              <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                <span>Default Launch Mode</span>
                <ZenkoSelect
                  ariaLabel="Browser Default Mode"
                  value={browserMode}
                  onChange={setBrowserMode}
                  options={[
                    { value: 'headless', label: 'Headless (Silent Low-RAM)' },
                    { value: 'gui', label: 'GUI (Visible Desktop Window)' },
                    { value: 'attach', label: 'Attach (Existing CDP Endpoint)' },
                  ]}
                />
              </div>
            </div>

            <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-col">
                  <span className="text-[12px] font-medium text-[var(--text)]">
                    Browser Priority Order (GUI &amp; Headless)
                  </span>
                  <span className="text-[10.5px] text-[var(--muted)]">
                    Used when Rendering Engine is Auto. First ready browser wins for both GUI and Headless.
                  </span>
                </div>
                <button
                  type="button"
                  disabled={browserDefaultPriority.length === 0}
                  onClick={() => setBrowserPriority([...browserDefaultPriority])}
                  className="z-btn z-btn-secondary z-btn-sm"
                  title="Reset to default: Zenko Browser -> Firefox -> User Choice -> Chrome"
                >
                  <RotateCcw size={11} />
                  <span>Reset Default</span>
                </button>
              </div>
              <div className="flex flex-col gap-1">
                {browserPriority.map((id, idx) => {
                  const meta = browserEngines.find((e) => e.id === id)
                  const ready = Boolean(browserStatus?.available_backends?.includes(id))
                  return (
                    <div
                      key={id}
                      className="flex items-center justify-between gap-2 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[11.5px]"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="w-5 shrink-0 font-mono text-[10.5px] text-[var(--accent)]">
                          #{idx + 1}
                        </span>
                        <span className="truncate text-[var(--text)]">
                          {meta?.label || id}
                        </span>
                        <span className="hidden font-mono text-[10px] text-[var(--muted)] sm:inline">
                          {id}
                        </span>
                        <span
                          className={cn(
                            'shrink-0 rounded-[var(--radius-xs)] border px-1.5 py-0.5 font-mono text-[9.5px]',
                            ready
                              ? 'border-[var(--accent)] text-[var(--accent)]'
                              : 'border-[var(--border)] text-[var(--muted)]',
                          )}
                        >
                          {ready ? 'ready' : 'not found'}
                        </span>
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
                          aria-label={`Remove ${id} from priority`}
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
                const availableToAdd = browserEngines.filter(
                  (eng) => !browserPriority.includes(eng.id),
                )
                if (availableToAdd.length === 0) return null
                const selectedAdd = browserAddEngine || availableToAdd[0].id
                return (
                  <div className="flex items-center gap-2 pt-1">
                    <div className="flex-1">
                      <ZenkoSelect
                        ariaLabel="Add browser engine to priority list"
                        value={selectedAdd}
                        onChange={setBrowserAddEngine}
                        options={availableToAdd.map((eng) => ({
                          value: eng.id,
                          label: eng.label,
                          hint: browserStatus?.available_backends?.includes(eng.id)
                            ? 'ready'
                            : eng.category,
                        }))}
                      />
                    </div>
                    <button
                      type="button"
                      onClick={() => addBrowserPriority(selectedAdd)}
                      className="z-btn z-btn-secondary z-btn-sm shrink-0"
                    >
                      <Plus size={12} />
                      <span>Add</span>
                    </button>
                  </div>
                )
              })()}
            </div>

            <div className="grid grid-cols-2 gap-3">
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
            </div>
            <div className="grid grid-cols-2 gap-3">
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
                placeholder="120"
                mono
              />
            </div>
            <div className="grid grid-cols-3 gap-3">
              <InputField
                label="Idle Hibernate (secs)"
                value={browserIdleTimeoutSecs}
                onChange={setBrowserIdleTimeoutSecs}
                placeholder="300"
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
            <div className="flex flex-wrap items-center gap-4 text-[12px] text-[var(--muted)]">
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserAutoSpa}
                  onChange={(e) => setBrowserAutoSpa(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Auto-escalate JS SPAs in zsearch</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserMuteAudioInGui}
                  onChange={(e) => setBrowserMuteAudioInGui(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Mute audio in GUI windows</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserBlockTrackers}
                  onChange={(e) => setBrowserBlockTrackers(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Block analytics &amp; ad trackers (headless)</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserBlockImagesHeadless}
                  onChange={(e) => setBrowserBlockImagesHeadless(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Block images (headless)</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserAllowLocalhost}
                  onChange={(e) => setBrowserAllowLocalhost(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Allow localhost dev servers</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserAllowPrivateLan}
                  onChange={(e) => setBrowserAllowPrivateLan(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>Allow private LAN (RFC1918)</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input
                  type="checkbox"
                  checked={browserNoFocusSteal}
                  onChange={(e) => setBrowserNoFocusSteal(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>No focus steal (GUI windows)</span>
              </label>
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
            <button
              type="button"
              disabled={savingBrowser}
              onClick={async () => {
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
                  toast('Saved browser settings', 'success')
                  onRefreshBootstrap?.()
                } catch (e: any) {
                  toast(e.message, 'error')
                } finally {
                  setSavingBrowser(false)
                }
              }}
              className="z-btn z-btn-secondary z-btn-sm mt-auto w-full"
            >
              <Check size={13} /> {savingBrowser ? 'Saving...' : 'Save Browser Settings'}
            </button>
          </div>

          <div className="z-surface-card flex flex-col gap-3">
            <div className="flex items-center justify-between">
              <strong className="text-[14px]">External MCP Client ({mcpServers.length})</strong>
              <button
                type="button"
                onClick={() => setMcpAddOpen((o) => !o)}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                {mcpAddOpen ? <X size={12} /> : <Plus size={12} />}
                <span>{mcpAddOpen ? 'Cancel' : 'Add Server'}</span>
              </button>
            </div>
            <p className="-mt-1 text-[11.5px] text-[var(--muted)]">
              Connect stdio or Streamable HTTP MCP servers. Tools register lazily as deferred <code className="font-mono">mcp__&lt;server&gt;__*</code> schemas.
            </p>

            {mcpAddOpen && (
              <div className="flex flex-col gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
                <div className="grid grid-cols-2 gap-2.5">
                  <InputField label="Server Name" value={mcpName} onChange={setMcpName} placeholder="github" mono />
                  <div className="flex flex-col gap-1 text-[11.5px] text-[var(--muted)]">
                    <span>Transport</span>
                    <ZenkoSelect
                      ariaLabel="MCP Transport"
                      value={mcpTransport}
                      onChange={(v) => setMcpTransport(v as 'stdio' | 'http')}
                      className="bg-[var(--surface)]"
                      options={[
                        { value: 'stdio', label: 'stdio', hint: 'Local process' },
                        { value: 'http', label: 'http', hint: 'Streamable 2025-03-26' },
                      ]}
                    />
                  </div>
                </div>
                {mcpTransport === 'stdio' ? (
                  <div className="grid grid-cols-2 gap-2.5">
                    <InputField label="Command" value={mcpCommand} onChange={setMcpCommand} placeholder="npx" mono />
                    <InputField label="Args (space-separated)" value={mcpArgs} onChange={setMcpArgs} placeholder="-y @modelcontextprotocol/server-..." mono />
                  </div>
                ) : (
                  <div className="grid grid-cols-2 gap-2.5">
                    <InputField label="Endpoint URL" value={mcpUrl} onChange={setMcpUrl} placeholder="https://mcp.example.com/mcp" mono />
                    <InputField label="Auth Vault Key (opt)" value={mcpAuthSecret} onChange={setMcpAuthSecret} placeholder="MCP_TOKEN" mono />
                  </div>
                )}
                <div className="flex flex-wrap items-center gap-3 text-[11.5px] text-[var(--muted)]">
                  <div className="w-48">
                    <ZenkoSelect
                      ariaLabel="MCP Tool Risk Level"
                      value={mcpRisk}
                      onChange={setMcpRisk}
                      className="bg-[var(--surface)] py-1 text-[11.5px]"
                      options={[
                        { value: '', label: 'Risk: Moderate (default)' },
                        { value: 'safe', label: 'Risk: Safe (Plan Mode ok)' },
                        { value: 'dangerous', label: 'Risk: Dangerous (HITL)' },
                      ]}
                    />
                  </div>
                  <label className="flex cursor-pointer items-center gap-1.5">
                    <input type="checkbox" checked={mcpParallel} onChange={(e) => setMcpParallel(e.target.checked)} className="accent-[var(--accent)]" />
                    <span>Parallel</span>
                  </label>
                  {mcpTransport === 'http' && (
                    <label className="flex cursor-pointer items-center gap-1.5">
                      <input type="checkbox" checked={mcpAllowPrivate} onChange={(e) => setMcpAllowPrivate(e.target.checked)} className="accent-[var(--accent)]" />
                      <span>Local URL</span>
                    </label>
                  )}
                </div>
                <button
                  type="button"
                  disabled={!mcpName.trim() || mcpBusy === '__add__'}
                  onClick={async () => {
                    setMcpBusy('__add__')
                    try {
                      const res = await api<{ servers: McpServerStatus[]; sync_error?: string | null }>('/api/mcp/servers', {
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
                      })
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
                  className="z-btn z-btn-primary z-btn-sm w-full"
                >
                  {mcpBusy === '__add__' ? 'Syncing...' : 'Save & Sync Tools'}
                </button>
              </div>
            )}

            <CompactScrollArea autoHeight viewportClassName="max-h-52 pr-2.5">
              <div className="flex flex-col gap-1.5">
              {mcpServers.length === 0 ? (
                <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5 font-mono text-[11.5px] text-[var(--muted)]">
                  No external MCP servers configured yet.
                </div>
              ) : (
                mcpServers.map((srv) => (
                  <div
                    key={srv.name}
                    className="flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <button
                        type="button"
                        onClick={() => setExpandedMcp(expandedMcp === srv.name ? null : srv.name)}
                        className="flex min-w-0 cursor-pointer items-center gap-2 text-left"
                      >
                        <span className="truncate font-mono text-[12px] font-medium text-[var(--fg)]">
                          {srv.name}
                        </span>
                        <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                          {srv.transport}
                        </span>
                        <span className="font-mono text-[10.5px] text-[var(--muted)]">
                          {srv.enabled ? `${srv.tool_count} tool${srv.tool_count === 1 ? '' : 's'}` : 'disabled'}
                          {srv.catalog_dirty ? ' · dirty' : ''}
                        </span>
                      </button>
                      <div className="flex items-center gap-1">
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
                          className="z-btn z-btn-ghost z-btn-sm px-1.5 font-mono text-[10px]"
                          title={srv.enabled ? 'Disable server' : 'Enable server'}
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
                          className="z-btn z-btn-ghost z-btn-sm px-1.5"
                          title="Sync tools/list"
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
                          className="z-btn z-btn-ghost z-btn-sm px-1.5 text-[var(--muted)] hover:text-[var(--fg)]"
                          title="Remove server"
                        >
                          <Trash2 size={12} />
                        </button>
                      </div>
                    </div>
                    {srv.last_error && (
                      <div className="font-mono text-[10.5px] text-[var(--accent)]">
                        {srv.last_error}
                      </div>
                    )}
                    {expandedMcp === srv.name && srv.tools.length > 0 && (
                      <div className="flex flex-wrap gap-1 border-t border-[var(--border)] pt-1.5">
                        {srv.tools.map((t) => (
                          <span
                            key={t}
                            className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]"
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
            </CompactScrollArea>

            <div className="mt-auto flex items-center justify-between border-t border-[var(--border)] pt-2.5 text-[11px] text-[var(--muted)]">
              <span className="font-mono">
                LSP Pool: {lspActive.length} active · {lspRegistry.length || 5} built-in langs
              </span>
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
                  className="z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]"
                >
                  Stop Pool
                </button>
              )}
            </div>
          </div>
        </div>
        )}
      </div>
    </ScrollPage>
  )
}

