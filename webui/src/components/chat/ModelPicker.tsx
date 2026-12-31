import { useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronRight,
  Cpu,
  KeyRound,
  RefreshCw,
  Search,
  Star,
} from 'lucide-react'
import { api, formatCompactTokens } from '@/lib/api'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import type {
  ComponentSlots,
  FavoriteModelEntry,
  ModelInfo,
  ProviderDescriptor,
  ReasoningEffort,
  ThinkingLevelDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  DepthSignalBars,
  FALLBACK_THINKING_LEVELS,
  ThinkingDepthInlineSection,
} from '@/components/chat/ThinkingControl'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { CompactScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ModelPicker as RareModelPicker, type PickerModel } from '@/components/rareui/model-picker'
import { ChatCnModelPickerPanel } from '@/components/chatcn'
import { EasyUiModelPickerPanel } from '@/components/ui/extra-registry-variants'
import { KokonutModelSelector } from '@/components/kokonutui/ai-extended'
import { BeuiProModelPicker } from '@/components/beui-pro'

function formatModelPrice(m: ModelInfo, isOAuth?: boolean): string {
  if (isOAuth) return 'PLAN'
  if (m.is_free) return 'FREE'
  if (m.prompt_price_per_m == null) return ''
  return `$${m.prompt_price_per_m.toFixed(m.prompt_price_per_m < 1 ? 2 : 1)}/M`
}

type ModelTriggerChrome =
  | 'bordered_filled'
  | 'border_only'
  | 'background_only'
  | 'accent_tint'
  | 'glass_pill'
  | 'mono_tag'
  | 'soft_dot'
  | 'icon_circle'
  | 'minimal_bare'

type TriggerDisplayMode = 'full' | 'icon_hover_expand' | 'icon_only'

const MODEL_TRIGGER_CHROME_CLASS: Record<ModelTriggerChrome, string> = {
  bordered_filled:
    'border border-[var(--border)] bg-[var(--surface)]/92 text-[var(--fg)]/92 hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
  border_only:
    'border border-[var(--border)] bg-transparent text-[var(--fg)]/90 hover:border-[var(--accent)]/50',
  background_only:
    'border border-transparent bg-[var(--card)] text-[var(--fg)]/90 hover:bg-[var(--card)]/80',
  accent_tint:
    'border border-[var(--accent)]/38 bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] text-[var(--fg)] hover:border-[var(--accent)]/65',
  glass_pill:
    'border border-[var(--border)]/65 bg-[var(--surface)]/55 text-[var(--fg)]/92 backdrop-blur-md hover:border-[var(--accent)]/45 hover:bg-[var(--surface)]/75',
  mono_tag:
    'rounded-[var(--radius-sm)]! border border-[var(--border-strong)]/85 bg-[var(--bg)]/70 font-mono text-[11.5px] text-[var(--fg)]/92 hover:border-[var(--accent)]/55',
  soft_dot:
    'border border-transparent bg-transparent text-[var(--fg)]/90 hover:bg-[var(--card)]/55',
  icon_circle:
    'min-w-7 border border-[var(--border)]/80 bg-[var(--surface)]/80 text-[var(--fg)]/90 hover:border-[var(--accent)]/55 hover:bg-[var(--card)]',
  minimal_bare:
    'border border-transparent bg-transparent text-[var(--fg)]/88 hover:bg-[var(--card)]/55 hover:text-[var(--fg)]',
}

interface ModelPickerProps {
  activeProvider: string
  activeModel: string
  providers: ProviderDescriptor[]
  configuredProviders: Record<string, boolean>
  activeModels: ModelInfo[]
  pickerStyle:
    | 'drilldown'
    | 'chatcn_model_picker'
    | 'beui_pro_model_picker'
    | 'kokonut_model_selector'
    | 'easyui_model_picker'
    | 'split_pane'
    | 'compact_inline'
    | 'rareui_picker'
  triggerChrome?: ModelTriggerChrome
  triggerDisplay?: TriggerDisplayMode
  showProvider?: boolean
  showIcon?: boolean
  effortDisplay?: 'hidden' | 'icon_only' | 'icon_and_label'
  pillClass: string
  open: boolean
  onOpenChange: (next: boolean) => void
  onSelectProviderModel: (providerId: string, modelId: string) => void
  favoriteModels?: readonly FavoriteModelEntry[]
  onToggleFavoriteModel?: (entry: FavoriteModelEntry) => void
  onOpenSettings?: () => void
  thinkingLevels?: readonly ThinkingLevelDescriptor[]
  thinkingEffort?: ReasoningEffort | null
  onSelectThinkingEffort?: (effort: ReasoningEffort | null) => Promise<void> | void
  showThinkingControl?: boolean
  thinkingSelectorStyle?: ComponentSlots['composer']['thinking_selector_style']
  reasoningEffortChrome?: string
  menuPanelClassName?: string
  menuAnimation?: string
  menuDensity?: 'compact' | 'comfortable'
  inlinePreview?: boolean
  previewScope?: 'both' | 'trigger' | 'menu'
}

/**
 * Minimal 2-level Provider -> Live Models picker (zero hardcoded providers or models).
 * Click trigger -> view Providers -> click Provider -> pick live working model (FREE first),
 * with integrated Model Thinking depth selector (Auto / Fast / Balanced / Deep / Max).
 */
export function ModelPicker({
  activeProvider,
  activeModel,
  providers,
  configuredProviders,
  activeModels,
  pickerStyle,
  triggerChrome = 'bordered_filled',
  triggerDisplay = 'full',
  showProvider = true,
  showIcon = true,
  effortDisplay = 'hidden',
  pillClass,
  open,
  onOpenChange,
  onSelectProviderModel,
  favoriteModels = [],
  onToggleFavoriteModel,
  onOpenSettings,
  thinkingLevels,
  thinkingEffort = null,
  onSelectThinkingEffort,
  showThinkingControl = true,
  thinkingSelectorStyle = 'grid_pills',
  reasoningEffortChrome,
  menuPanelClassName,
  menuAnimation,
  menuDensity = 'compact',
  inlinePreview = false,
  previewScope = 'both',
}: ModelPickerProps) {
  const effectiveTriggerClass = cn(
    MODEL_TRIGGER_CHROME_CLASS[triggerChrome] || MODEL_TRIGGER_CHROME_CLASS.bordered_filled,
    pillClass,
  )
  const [step, setStep] = useState<'providers' | 'models'>('providers')
  const [browsingProvider, setBrowsingProvider] = useState<string>(activeProvider)
  const [cache, setCache] = useState<Record<string, ModelInfo[]>>({})
  const [loading, setLoading] = useState(false)
  const [query, setQuery] = useState('')
  const [modelFilter, setModelFilter] = useState<'all' | 'free' | 'favorites'>('all')
  const reqSeq = useRef(0)
  const portalScrollRef = useRef<HTMLDivElement>(null)

  const favoriteKeySet = useMemo(() => {
    const set = new Set<string>()
    for (const fav of favoriteModels) {
      set.add(`${fav.provider_id.toLowerCase()}::${fav.model_id}`)
    }
    return set
  }, [favoriteModels])

  const isFavorite = (providerId: string, modelId: string) =>
    favoriteKeySet.has(`${providerId.toLowerCase()}::${modelId}`)

  const providerLabelById = useMemo(() => {
    const map = new Map<string, string>()
    for (const p of providers) map.set(p.id.toLowerCase(), p.label)
    return map
  }, [providers])

  // Seed cache with active provider models already bootstrapped
  useEffect(() => {
    if (activeProvider && activeModels.length > 0) {
      setCache((prev) => ({ ...prev, [activeProvider]: activeModels }))
    }
  }, [activeProvider, activeModels])

  // Reset to Providers step every time drilldown popover opens
  useEffect(() => {
    if (open) {
      setQuery('')
      setModelFilter('all')
      setBrowsingProvider(activeProvider || providers[0]?.id || '')
      setStep(pickerStyle === 'drilldown' ? 'providers' : 'models')
    }
  }, [open, activeProvider, pickerStyle, providers])

  const fetchProviderModels = async (providerId: string, refresh = false) => {
    if (!providerId) return
    if (!refresh && cache[providerId] && cache[providerId].length > 0) return
    const seq = ++reqSeq.current
    setLoading(true)
    try {
      const qs = new URLSearchParams({ provider: providerId })
      if (refresh) qs.set('refresh', 'true')
      const list = await api<ModelInfo[]>(`/api/models?${qs.toString()}`)
      if (seq !== reqSeq.current) return
      setCache((prev) => ({ ...prev, [providerId]: list }))
    } catch {
      if (seq === reqSeq.current) {
        setCache((prev) => ({ ...prev, [providerId]: prev[providerId] || [] }))
      }
    } finally {
      if (seq === reqSeq.current) setLoading(false)
    }
  }

  // Auto-load models when browsing in split_pane or compact_inline
  useEffect(() => {
    if ((open || inlinePreview) && pickerStyle !== 'drilldown' && browsingProvider) {
      fetchProviderModels(browsingProvider)
    }
  }, [open, inlinePreview, pickerStyle, browsingProvider])

  const currentDesc = providers.find((p) => p.id === browsingProvider) || providers[0]
  const activeDesc = providers.find((p) => p.id === activeProvider)
  const browsingModels = cache[browsingProvider] || (browsingProvider === activeProvider ? activeModels : [])
  const activeMeta = activeModels.find((m) => m.id === activeModel)
  const shortModel =
    activeMeta?.name && !activeMeta.name.includes('/')
      ? activeMeta.name
      : activeModel
        ? activeModel.includes('/')
          ? activeModel.split('/').pop()
          : activeModel
        : 'Select model'

  const freeCount = useMemo(
    () => browsingModels.filter((m) => m.is_free).length,
    [browsingModels],
  )

  const browsingFavoritesCount = useMemo(
    () => browsingModels.filter((m) => isFavorite(browsingProvider, m.id)).length,
    [browsingModels, browsingProvider, favoriteKeySet],
  )

  const filteredModels = useMemo(() => {
    const q = query.trim().toLowerCase()
    return browsingModels.filter((m) => {
      if (modelFilter === 'free' && !m.is_free) return false
      if (modelFilter === 'favorites' && !isFavorite(browsingProvider, m.id)) return false
      if (!q) return true
      return m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)
    })
  }, [browsingModels, query, modelFilter, browsingProvider, favoriteKeySet])

  const enterProvider = (providerId: string) => {
    setBrowsingProvider(providerId)
    setQuery('')
    setModelFilter('all')
    setStep('models')
    fetchProviderModels(providerId)
  }

  const pickModel = (providerId: string, modelId: string) => {
    onSelectProviderModel(providerId, modelId)
    setQuery('')
    if (!inlinePreview) onOpenChange(false)
  }

  const renderFavoritesStrip = (compact = false) => {
    if (favoriteModels.length === 0) return null
    return (
      <div className="mb-1.5 border-b border-[var(--border)] pb-1.5">
        <div className="mb-1 flex items-center justify-between px-2 pt-0.5">
          <span className="inline-flex items-center gap-1 text-[10px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            <Star size={10} className="fill-current text-[var(--accent)]" />
            Favorites
          </span>
          <span className="font-mono text-[9.5px] text-[var(--muted)]">
            {favoriteModels.length}
          </span>
        </div>
        <div className="flex flex-col gap-0.5">
          {favoriteModels.map((fav) => {
            const isCurrent =
              fav.provider_id.toLowerCase() === activeProvider.toLowerCase() &&
              fav.model_id === activeModel
            const pLabel =
              providerLabelById.get(fav.provider_id.toLowerCase()) || fav.provider_id
            const displayLabel =
              fav.label?.trim() ||
              (fav.model_id.includes('/') ? fav.model_id.split('/').pop() || fav.model_id : fav.model_id)
            return (
              <div
                key={`${fav.provider_id}::${fav.model_id}`}
                className={cn(
                  'group flex w-full items-center gap-1 rounded-lg px-2 py-1 transition-colors',
                  isCurrent ? 'bg-[var(--card)] text-[var(--fg)]' : 'hover:bg-[var(--card)]/75',
                )}
              >
                <button
                  type="button"
                  onClick={() => pickModel(fav.provider_id, fav.model_id)}
                  className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 text-left"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      {isCurrent && (
                        <Check size={11} className="shrink-0" style={{ color: 'var(--accent)' }} />
                      )}
                      <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                        {displayLabel}
                      </span>
                    </div>
                    {!compact && (
                      <div className="truncate font-mono text-[9.5px] text-[var(--muted)]">
                        {pLabel}
                      </div>
                    )}
                  </div>
                  {compact ? null : (
                    <span className="shrink-0 rounded bg-[var(--bg)]/60 px-1.5 py-0.5 font-mono text-[9px] text-[var(--muted)]">
                      {pLabel}
                    </span>
                  )}
                </button>
                {onToggleFavoriteModel && (
                  <button
                    type="button"
                    aria-label={`Remove ${displayLabel} from favorites`}
                    title="Remove from favorites"
                    onClick={(e) => {
                      e.stopPropagation()
                      onToggleFavoriteModel(fav)
                    }}
                    className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--accent)] opacity-80 transition-opacity hover:bg-[var(--bg)]/70 hover:opacity-100"
                  >
                    <Star size={11} className="fill-current" />
                  </button>
                )}
              </div>
            )
          })}
        </div>
      </div>
    )
  }

  const renderProviderList = (compact = false) => (
    <div className="flex flex-col gap-0.5">
      {renderFavoritesStrip(compact)}
      {!compact && (
        <div className="mb-1 flex items-center justify-between px-2 pt-0.5">
          <span className="text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            Select Provider
          </span>
          <span className="font-mono text-[10px] text-[var(--muted)]">
            {providers.length} available
          </span>
        </div>
      )}
      {providers.map((p) => {
        const isCurrent = p.id === activeProvider
        const isBrowsing = p.id === browsingProvider
        const isReady = !p.requires_api_key || Boolean(configuredProviders[p.id])
        return (
          <button
            key={p.id}
            type="button"
            onClick={() => enterProvider(p.id)}
            className={cn(
              'group flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
              compact && isBrowsing
                ? 'bg-[var(--card)] text-[var(--fg)]'
                : 'text-[var(--fg)]/88 hover:bg-[var(--card)]',
            )}
          >
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5">
                <span className="truncate text-[12.5px] font-medium">{p.label}</span>
                {isCurrent && (
                  <span
                    className="rounded px-1.5 py-0.5 font-mono text-[9px] font-semibold uppercase"
                    style={{
                      color: 'var(--accent)',
                      backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                    }}
                  >
                    active
                  </span>
                )}
              </div>
              {!compact && (
                <div className="truncate text-[10.5px] text-[var(--muted)]">
                  {!p.requires_api_key
                    ? 'Local · Free'
                    : p.uses_oauth
                      ? isReady
                        ? 'Signed in · ChatGPT'
                        : 'Sign in with ChatGPT'
                      : isReady
                        ? 'Key configured'
                        : 'Configure key in Settings'}
                </div>
              )}
            </div>
            <ChevronRight
              size={13}
              className="shrink-0 text-[var(--muted)] transition-transform group-hover:translate-x-0.5 group-hover:text-[var(--fg)]"
            />
          </button>
        )
      })}
    </div>
  )

  const renderModelsPane = (showBack: boolean) => {
    const isOAuthBrowsing = Boolean(currentDesc?.uses_oauth)
    const needsKey = currentDesc?.requires_api_key && !configuredProviders[browsingProvider]
    return (
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="mb-2 flex items-center justify-between gap-2 border-b border-[var(--border)] pb-2">
          <div className="flex min-w-0 items-center gap-1.5">
            {showBack && (
              <button
                type="button"
                onClick={() => setStep('providers')}
                className="inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                <ArrowLeft size={12} />
                <span>Providers</span>
              </button>
            )}
            <span className="truncate text-[12.5px] font-semibold text-[var(--fg)]">
              {currentDesc?.label || browsingProvider}
            </span>
          </div>
          <ZenkoTooltip label="Refresh models" side="top">
            <button
              type="button"
              disabled={loading}
              onClick={() => fetchProviderModels(browsingProvider, true)}
              className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <RefreshCw size={11.5} className={loading ? 'animate-spin' : ''} />
            </button>
          </ZenkoTooltip>
        </div>

        <div className="relative mb-2">
          <Search
            size={12}
            className="pointer-events-none absolute left-2.5 top-1/2 z-10 -translate-y-1/2 text-[var(--muted)]"
          />
          <SmoothCaretInput
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && query.trim()) {
                const target = filteredModels[0]?.id || query.trim()
                pickModel(browsingProvider, target)
              }
            }}
            placeholder="Search models or paste ID..."
            className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] py-1.5 pl-7 pr-2.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
          />
        </div>

        <div className="mb-1.5 flex items-center justify-between text-[10.5px]">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setModelFilter('all')}
              className={cn(
                'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                modelFilter === 'all'
                  ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              All ({browsingModels.length})
            </button>
            {browsingFavoritesCount > 0 && (
              <button
                type="button"
                onClick={() =>
                  setModelFilter((prev) => (prev === 'favorites' ? 'all' : 'favorites'))
                }
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1 rounded-md px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                  modelFilter === 'favorites'
                    ? 'font-medium text-[var(--accent)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
                style={
                  modelFilter === 'favorites'
                    ? { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' }
                    : undefined
                }
              >
                <Star size={9.5} className={modelFilter === 'favorites' ? 'fill-current' : ''} />
                <span>{browsingFavoritesCount}</span>
              </button>
            )}
            {!isOAuthBrowsing ? (
              <button
                type="button"
                onClick={() => setModelFilter((prev) => (prev === 'free' ? 'all' : 'free'))}
                className={cn(
                  'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                  modelFilter === 'free'
                    ? 'font-medium text-[var(--accent)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
                style={
                  modelFilter === 'free'
                    ? { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' }
                    : undefined
                }
              >
                Free ({freeCount})
              </button>
            ) : (
              <span className="px-1.5 font-mono text-[10px] text-[var(--muted)]">
                Included in ChatGPT plan
              </span>
            )}
          </div>
          {needsKey && onOpenSettings && (
            <button
              type="button"
              onClick={() => {
                onOpenChange(false)
                onOpenSettings()
              }}
              className="inline-flex cursor-pointer items-center gap-1 font-mono text-[10px] text-[var(--accent)] hover:underline"
            >
              <KeyRound size={10} /> {isOAuthBrowsing ? 'Sign in' : 'Add Key'}
            </button>
          )}
        </div>

        <CompactScrollArea
          autoHeight
          minThumbPx={10}
          maxThumbPx={18}
          insetPx={6}
          viewportClassName="max-h-60 pr-2.5"
        >
          {loading ? (
            <div className="py-6 text-center font-mono text-[11px] text-[var(--muted)]">
              Loading live models...
            </div>
          ) : filteredModels.length === 0 ? (
            <div className="py-5 text-center font-mono text-[11px] text-[var(--muted)]">
              {query.trim()
                ? 'Press Enter to use this custom model ID'
                : isOAuthBrowsing
                  ? 'No live models available. Sign in with ChatGPT or click Refresh.'
                  : 'No live models available. Click Refresh or add API key.'}
            </div>
          ) : (
            filteredModels.slice(0, 60).map((m) => {
              const selected = browsingProvider === activeProvider && m.id === activeModel
              const starred = isFavorite(browsingProvider, m.id)
              const badgeLabel = isOAuthBrowsing ? 'PLAN' : m.is_free ? 'FREE' : ''
              return (
                <div
                  key={m.id}
                  className={cn(
                    'group flex w-full items-center justify-between gap-1.5 rounded-lg px-2 py-1.5 transition-colors',
                    selected
                      ? 'bg-[var(--card)] text-[var(--fg)]'
                      : 'hover:bg-[var(--card)]/70',
                  )}
                >
                  <button
                    type="button"
                    onClick={() => pickModel(browsingProvider, m.id)}
                    className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 text-left"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        {selected && (
                          <Check size={11.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
                        )}
                        <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                          {m.name}
                        </span>
                        {badgeLabel && (
                          <span
                            className="shrink-0 rounded px-1 font-mono text-[9.5px] font-semibold"
                            style={{
                              color: 'var(--accent)',
                              backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                            }}
                          >
                            {badgeLabel}
                          </span>
                        )}
                      </div>
                      <div className="truncate font-mono text-[10px] text-[var(--muted)]">{m.id}</div>
                    </div>
                    <div className="flex shrink-0 flex-col items-end font-mono text-[10px] text-[var(--muted)]">
                      <span>
                        {m.context_length != null ? formatCompactTokens(m.context_length) : '—'}
                      </span>
                      {!isOAuthBrowsing && !m.is_free && m.prompt_price_per_m != null && (
                        <span className="text-[9.5px] opacity-75">{formatModelPrice(m)}</span>
                      )}
                    </div>
                  </button>
                  {onToggleFavoriteModel && (
                    <button
                      type="button"
                      aria-label={starred ? `Remove ${m.name} from favorites` : `Add ${m.name} to favorites`}
                      title={starred ? 'Remove from favorites' : 'Add to favorites'}
                      onClick={(e) => {
                        e.stopPropagation()
                        onToggleFavoriteModel({
                          provider_id: browsingProvider,
                          model_id: m.id,
                          label: m.name || m.id,
                        })
                      }}
                      className={cn(
                        'flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md transition-all hover:bg-[var(--bg)]/70',
                        starred
                          ? 'text-[var(--accent)] opacity-100'
                          : 'text-[var(--muted)] opacity-0 group-hover:opacity-90 focus:opacity-100',
                      )}
                    >
                      <Star size={11.5} className={starred ? 'fill-current' : ''} />
                    </button>
                  )}
                </div>
              )
            })
          )}
        </CompactScrollArea>
      </div>
    )
  }

  const rareModels = useMemo<PickerModel[]>(() => {
    const providerLabel = currentDesc?.label || browsingProvider || activeDesc?.label || activeProvider
    const isOAuth = Boolean(currentDesc?.uses_oauth)
    const sourceModels = browsingModels.length > 0 ? browsingModels : activeModels
    const list = sourceModels.slice(0, 60).map((m) => {
      const ctxLabel = m.context_length != null ? formatCompactTokens(m.context_length) : 'live'
      const priceLabel = formatModelPrice(m, isOAuth)
      return {
        id: m.id,
        name: m.name || m.id,
        provider: providerLabel,
        icon: <Cpu size={13} style={{ color: 'var(--accent)' }} />,
        description: `${m.id} · ${ctxLabel}${priceLabel ? ` · ${priceLabel}` : ''}`,
        speed: m.is_free ? 4 : 5,
        intelligence: m.supports_reasoning ? 5 : 4,
      }
    })
    if (
      browsingProvider === activeProvider &&
      activeModel &&
      !list.some((m) => m.id === activeModel)
    ) {
      list.unshift({
        id: activeModel,
        name: shortModel || activeModel,
        provider: providerLabel,
        icon: <Cpu size={13} style={{ color: 'var(--accent)' }} />,
        description: activeModel,
        speed: 4,
        intelligence: 5,
      })
    }
    return list
  }, [
    browsingModels,
    activeModels,
    activeModel,
    browsingProvider,
    activeProvider,
    currentDesc?.label,
    activeDesc?.label,
    shortModel,
  ])

  if (pickerStyle === 'rareui_picker' && rareModels.length > 0) {
    const providerSwitcher =
      providers.length > 1 || showThinkingControl ? (
        <div className="flex flex-col gap-1.5">
          {providers.length > 1 && (
            <div className="flex flex-wrap items-center gap-1">
              {providers.map((p) => {
                const isBrowsing = p.id === browsingProvider
                return (
                  <button
                    key={p.id}
                    type="button"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => enterProvider(p.id)}
                    className={cn(
                      'cursor-pointer rounded-full border px-2 py-0.5 text-[10.5px] font-medium transition-colors',
                      isBrowsing
                        ? 'border-[var(--accent)]/50 text-[var(--fg)]'
                        : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                    style={
                      isBrowsing
                        ? { backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)' }
                        : undefined
                    }
                  >
                    {p.label}
                  </button>
                )
              })}
            </div>
          )}
          {showThinkingControl && (
            <ThinkingDepthInlineSection
              compact
              levels={thinkingLevels}
              value={thinkingEffort}
              onChange={onSelectThinkingEffort}
              selectorStyle={thinkingSelectorStyle}
              innerClassName={reasoningEffortChrome}
            />
          )}
        </div>
      ) : undefined

    return (
      <div className="inline-flex items-center gap-1">
        <RareModelPicker
          models={rareModels}
          value={
            browsingProvider === activeProvider
              ? activeModel || rareModels[0]?.id
              : rareModels[0]?.id
          }
          onChange={(nextModelId) =>
            onSelectProviderModel(browsingProvider || activeProvider, nextModelId)
          }
          searchable
          menuAnimation={menuAnimation}
          triggerClassName={cn('h-7 rounded-full px-2.5 text-[12px]', effectiveTriggerClass)}
          headerSlot={providerSwitcher}
        />
      </div>
    )
  }

  const effectiveThinkingLevels =
    thinkingLevels && thinkingLevels.length > 0 ? thinkingLevels : FALLBACK_THINKING_LEVELS
  const pinnedThinkingMeta = thinkingEffort
    ? effectiveThinkingLevels.find((l) => l.id === thinkingEffort)
    : null

  const popoverBody =
    pickerStyle === 'chatcn_model_picker' ? (
      <ChatCnModelPickerPanel
        activeProvider={activeProvider}
        activeModel={activeModel}
        providers={providers}
        configuredProviders={configuredProviders}
        models={browsingModels}
        browsingProvider={browsingProvider}
        onBrowseProvider={enterProvider}
        onSelect={pickModel}
        favoriteModels={favoriteModels}
        onToggleFavoriteModel={onToggleFavoriteModel}
        loading={loading}
        className={menuPanelClassName}
        density={menuDensity}
        footer={
          showThinkingControl ? (
            <ThinkingDepthInlineSection
              levels={thinkingLevels}
              value={thinkingEffort}
              onChange={onSelectThinkingEffort}
              selectorStyle={thinkingSelectorStyle}
              innerClassName={reasoningEffortChrome}
            />
          ) : undefined
        }
      />
    ) : pickerStyle === 'kokonut_model_selector' ? (
      <KokonutModelSelector
        activeModelId={activeModel}
        className={cn('w-[340px] max-w-[90vw]', menuPanelClassName)}
        models={filteredModels.map((m) => ({
          id: m.id,
          providerId: browsingProvider,
          providerLabel: providers.find((p) => p.id === browsingProvider)?.label || browsingProvider,
          label: m.name || m.id,
          contextLabel: m.context_length ? formatCompactTokens(m.context_length) : undefined,
          badge: formatModelPrice(m, Boolean(currentDesc?.uses_oauth)) || undefined,
        }))}
        onSelect={(pid, mid) => pickModel(pid, mid)}
        footer={
          showThinkingControl ? (
            <ThinkingDepthInlineSection
              levels={thinkingLevels}
              value={thinkingEffort}
              onChange={onSelectThinkingEffort}
              selectorStyle={thinkingSelectorStyle}
              innerClassName={reasoningEffortChrome}
            />
          ) : undefined
        }
      />
    ) : pickerStyle === 'beui_pro_model_picker' ? (
      <div className={cn('w-[340px] max-w-[90vw] flex flex-col gap-2', menuPanelClassName)}>
        {providers.length > 1 ? (
          <div className="flex flex-wrap gap-1 px-0.5">
            {providers.map((p) => {
              const active = p.id === browsingProvider
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => enterProvider(p.id)}
                  className={cn(
                    'cursor-pointer rounded-full border px-2 py-0.5 text-[10.5px] font-medium transition-colors',
                    active
                      ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--fg)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  {p.label}
                </button>
              )
            })}
          </div>
        ) : null}
        <BeuiProModelPicker
          selectedId={activeModel}
          onSelect={(mid) => pickModel(browsingProvider || activeProvider, mid)}
          models={(filteredModels.length > 0 ? filteredModels : activeModels).slice(0, 60).map((m) => ({
            id: m.id,
            label: m.name || m.id,
            provider: providers.find((p) => p.id === browsingProvider)?.label || browsingProvider,
            contextWindow: m.context_length ? formatCompactTokens(m.context_length) : undefined,
            badge: formatModelPrice(m, Boolean(currentDesc?.uses_oauth)) || undefined,
          }))}
        />
        {showThinkingControl ? (
          <div className="rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/92 p-2.5">
            <ThinkingDepthInlineSection
              levels={thinkingLevels}
              value={thinkingEffort}
              onChange={onSelectThinkingEffort}
              selectorStyle={thinkingSelectorStyle}
              innerClassName={reasoningEffortChrome}
            />
          </div>
        ) : null}
      </div>
    ) : pickerStyle === 'easyui_model_picker' ? (
      <EasyUiModelPickerPanel
        activeProvider={activeProvider}
        browsingProvider={browsingProvider}
        onBrowseProvider={enterProvider}
        activeModel={activeModel}
        providers={providers}
        models={filteredModels}
        density={menuDensity}
        className={menuPanelClassName}
        onSelect={(pid, mid) => pickModel(pid, mid)}
      />
    ) : (
    <div
      className={cn(
        'rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-2.5 text-[var(--fg)] shadow-chatcn-lg',
        pickerStyle === 'split_pane' ? 'w-[470px] max-w-[90vw]' : 'w-[330px] max-w-[90vw]',
        menuPanelClassName,
      )}
    >
      {pickerStyle === 'split_pane' ? (
        <div className="flex gap-2.5">
          <div className="w-[152px] shrink-0 border-r border-[var(--border)] pr-2">
            <div className="mb-1.5 px-2 text-[10px] font-semibold tracking-wider text-[var(--muted)] uppercase">
              Providers
            </div>
            {renderProviderList(true)}
          </div>
          {renderModelsPane(false)}
        </div>
      ) : pickerStyle === 'compact_inline' ? (
        <div className="flex flex-col gap-2">
          {renderFavoritesStrip(false)}
          <div className="flex flex-wrap gap-1 border-b border-[var(--border)] pb-2">
            {providers.map((p) => {
              const active = p.id === browsingProvider
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => enterProvider(p.id)}
                  className={cn(
                    'cursor-pointer rounded-full border px-2 py-0.5 text-[11px] font-medium transition-colors',
                    active
                      ? 'border-[var(--accent)]/50 text-[var(--fg)]'
                      : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                  style={
                    active
                      ? { backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)' }
                      : undefined
                  }
                >
                  {p.label}
                </button>
              )
            })}
          </div>
          {renderModelsPane(false)}
        </div>
      ) : step === 'providers' ? (
        renderProviderList(false)
      ) : (
        renderModelsPane(true)
      )}

      {showThinkingControl && (
        <ThinkingDepthInlineSection
          levels={thinkingLevels}
          value={thinkingEffort}
          onChange={onSelectThinkingEffort}
          selectorStyle={thinkingSelectorStyle}
          innerClassName={reasoningEffortChrome}
        />
      )}
    </div>
  )

  const isIconOnly = triggerDisplay === 'icon_only'
  const isHoverExpand = triggerDisplay === 'icon_hover_expand'
  const renderIcon = showIcon || isIconOnly || isHoverExpand || triggerChrome === 'icon_circle'
  const showDotGlyph = triggerChrome === 'soft_dot'

  const expandableBody = (
    <>
      {showProvider && activeDesc ? (
        <span className="hidden text-[11px] text-[var(--muted)] sm:inline">
          {activeDesc.label}
        </span>
      ) : null}
      {showProvider && activeDesc ? (
        <span className="hidden text-[var(--border)] sm:inline">/</span>
      ) : null}
      <span className="min-w-0 max-w-[155px] truncate font-medium text-[var(--fg)]">{shortModel}</span>
      {activeMeta?.is_free && !activeDesc?.uses_oauth && (
        <span
          className="hidden shrink-0 rounded px-1 font-mono text-[9.5px] font-semibold @[360px]:inline"
          style={{
            color: 'var(--accent)',
            backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
          }}
        >
          FREE
        </span>
      )}
      {showThinkingControl && pinnedThinkingMeta && effortDisplay !== 'hidden' && (
        <span
          data-slot="model-effort-badge"
          data-effort-display={effortDisplay}
          className={cn(
            'inline-flex items-center gap-1 rounded-full font-mono text-[9.5px] font-medium text-[var(--accent)]',
            effortDisplay === 'icon_only' ? 'px-1 py-0.5' : 'px-1.5 py-px',
          )}
          style={{
            backgroundColor: 'color-mix(in srgb, var(--accent) 12%, transparent)',
          }}
        >
          <DepthSignalBars levelId={pinnedThinkingMeta.id} active={true} />
          {effortDisplay === 'icon_and_label' ? <span>{pinnedThinkingMeta.short_label}</span> : null}
        </span>
      )}
      <ChevronDown
        size={12}
        className={cn('shrink-0 text-[var(--muted)] transition-transform', open && 'rotate-180')}
      />
    </>
  )

  const triggerPillButton = (
    <button
      type="button"
      data-slot="model-picker-trigger"
      data-trigger-chrome={triggerChrome}
      data-trigger-display={triggerDisplay}
      data-state={open ? 'open' : 'closed'}
      data-show-provider={showProvider ? 'true' : 'false'}
      data-show-icon={renderIcon ? 'true' : 'false'}
      aria-label={`Model: ${activeDesc ? `${activeDesc.label} / ` : ''}${shortModel}`}
      className={cn(
        'zenko-hover-expand-trigger inline-flex h-7 min-w-0 max-w-full cursor-pointer items-center gap-1.5 overflow-hidden rounded-full text-[12px] transition-colors',
        isIconOnly ? 'w-7 shrink-0 justify-center px-0' : 'px-2.5',
        effectiveTriggerClass,
      )}
    >
      {showDotGlyph ? (
        <span
          aria-hidden="true"
          className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]"
        />
      ) : null}
      {renderIcon ? (
        <Cpu size={13} className="shrink-0" style={{ color: 'var(--accent)' }} />
      ) : null}
      {isIconOnly ? null : isHoverExpand ? (
        <span className="zenko-hover-expand-label">{expandableBody}</span>
      ) : (
        expandableBody
      )}
    </button>
  )

  const triggerWithOptionalTip = isIconOnly ? (
    <ZenkoTooltip
      label={`Model: ${activeDesc ? `${activeDesc.label} / ` : ''}${shortModel}`}
      side="top"
      disabled={open}
    >
      {triggerPillButton}
    </ZenkoTooltip>
  ) : (
    triggerPillButton
  )

  if (inlinePreview) {
    if (previewScope === 'trigger') {
      return <div className="inline-flex items-center">{triggerWithOptionalTip}</div>
    }
    if (previewScope === 'menu') {
      return (
        <div className="inline-flex flex-col items-start" data-composer-menu-anim={menuAnimation || undefined}>
          {popoverBody}
        </div>
      )
    }
    return (
      <div className="inline-flex flex-col items-start gap-2.5">
        {triggerWithOptionalTip}
        <div data-composer-menu-anim={menuAnimation || undefined}>{popoverBody}</div>
      </div>
    )
  }

  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      {isIconOnly ? (
        <ZenkoTooltip
          label={`Model: ${activeDesc ? `${activeDesc.label} / ` : ''}${shortModel}`}
          side="top"
          disabled={open}
        >
          <PopoverTrigger asChild>{triggerPillButton}</PopoverTrigger>
        </ZenkoTooltip>
      ) : (
        <PopoverTrigger asChild>{triggerPillButton}</PopoverTrigger>
      )}
      <PopoverContent
        side="top"
        align="start"
        sideOffset={8}
        collisionPadding={12}
        avoidCollisions={true}
        initialFocus={false}
        data-slot="model-picker-portal"
        data-composer-menu-anim={menuAnimation || 'transitions_dropdown'}
        className="w-auto overflow-hidden border-0 bg-transparent p-0 shadow-none"
      >
        <div className="relative">
          <div
            ref={portalScrollRef}
            data-slot="model-picker-scroll"
            className="scrollbar-hide max-h-[min(460px,calc(var(--radix-popover-content-available-height)-8px))] overflow-y-auto overscroll-contain rounded-2xl"
          >
            {popoverBody}
          </div>
          <CompactScrollOverlay
            targetRef={portalScrollRef}
            minThumbPx={10}
            maxThumbPx={18}
            insetPx={8}
            chatScoped={false}
          />
        </div>
      </PopoverContent>
    </Popover>
  )
}
