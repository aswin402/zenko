import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import {
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronRight,
  Cpu,
  KeyRound,
  RefreshCw,
  Search,
} from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { api, formatCompactTokens } from '@/lib/api'
import { SPRING_PANEL } from '@/lib/ease'
import type {
  ComponentSlots,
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
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ModelPicker as RareModelPicker, type PickerModel } from '@/components/rareui/model-picker'
import { ChatCnModelPickerPanel } from '@/components/chatcn'
import { EasyUiModelPickerPanel } from '@/components/ui/extra-registry-variants'
import { KokonutModelSelector } from '@/components/kokonutui/ai-extended'
import { BeuiProModelPicker } from '@/components/beui-pro'

function formatModelPrice(m: ModelInfo): string {
  if (m.is_free) return 'FREE'
  if (m.prompt_price_per_m == null) return ''
  return `$${m.prompt_price_per_m.toFixed(m.prompt_price_per_m < 1 ? 2 : 1)}/M`
}

type ModelTriggerChrome =
  | 'bordered_filled'
  | 'border_only'
  | 'background_only'
  | 'accent_tint'
  | 'minimal_bare'

const MODEL_TRIGGER_CHROME_CLASS: Record<ModelTriggerChrome, string> = {
  bordered_filled:
    'border border-[var(--border)] bg-[var(--surface)]/92 text-[var(--fg)]/92 hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
  border_only:
    'border border-[var(--border)] bg-transparent text-[var(--fg)]/90 hover:border-[var(--accent)]/50',
  background_only:
    'border border-transparent bg-[var(--card)] text-[var(--fg)]/90 hover:bg-[var(--card)]/80',
  accent_tint:
    'border border-[var(--accent)]/38 bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] text-[var(--fg)] hover:border-[var(--accent)]/65',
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
  showProvider?: boolean
  showIcon?: boolean
  pillClass: string
  open: boolean
  onOpenChange: (next: boolean) => void
  onSelectProviderModel: (providerId: string, modelId: string) => void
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
  showProvider = true,
  showIcon = true,
  pillClass,
  open,
  onOpenChange,
  onSelectProviderModel,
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
}: ModelPickerProps) {
  const effectiveTriggerClass = cn(
    MODEL_TRIGGER_CHROME_CLASS[triggerChrome] || MODEL_TRIGGER_CHROME_CLASS.bordered_filled,
    pillClass,
  )
  const containerRef = useRef<HTMLDivElement>(null)
  const popoverRef = useRef<HTMLDivElement>(null)
  const [popoverCoords, setPopoverCoords] = useState<{ left: number; bottom: number } | null>(null)
  const [step, setStep] = useState<'providers' | 'models'>('providers')
  const [browsingProvider, setBrowsingProvider] = useState<string>(activeProvider)
  const [cache, setCache] = useState<Record<string, ModelInfo[]>>({})
  const [loading, setLoading] = useState(false)
  const [query, setQuery] = useState('')
  const [freeOnly, setFreeOnly] = useState(false)
  const reqSeq = useRef(0)

  // Seed cache with active provider models already bootstrapped
  useEffect(() => {
    if (activeProvider && activeModels.length > 0) {
      setCache((prev) => ({ ...prev, [activeProvider]: activeModels }))
    }
  }, [activeProvider, activeModels])

  // Position portalled popover cleanly above trigger so overflow-hidden composer loaders never clip it!
  useLayoutEffect(() => {
    if (!open || inlinePreview || typeof window === 'undefined') {
      setPopoverCoords(null)
      return
    }
    const updatePosition = () => {
      const el = containerRef.current
      if (!el) return
      const rect = el.getBoundingClientRect()
      const maxWidth = pickerStyle === 'split_pane' ? 470 : 350
      const clampedLeft = Math.max(12, Math.min(rect.left, window.innerWidth - maxWidth - 12))
      const bottom = Math.max(12, window.innerHeight - rect.top + 8)
      setPopoverCoords({ left: clampedLeft, bottom })
    }
    updatePosition()
    window.addEventListener('resize', updatePosition)
    window.addEventListener('scroll', updatePosition, true)
    return () => {
      window.removeEventListener('resize', updatePosition)
      window.removeEventListener('scroll', updatePosition, true)
    }
  }, [open, inlinePreview, pickerStyle])

  // Close popover on outside click or Escape key (non-preview mode)
  useEffect(() => {
    if (!open || inlinePreview) return
    const onPointer = (e: MouseEvent) => {
      const target = e.target as Node
      if (
        containerRef.current?.contains(target) ||
        popoverRef.current?.contains(target)
      ) {
        return
      }
      onOpenChange(false)
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onOpenChange(false)
      }
    }
    window.addEventListener('mousedown', onPointer)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('mousedown', onPointer)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [open, inlinePreview, onOpenChange])

  // Reset to Providers step every time drilldown popover opens
  useEffect(() => {
    if (open) {
      setQuery('')
      setFreeOnly(false)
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
  const shortModel = activeModel
    ? activeModel.includes('/')
      ? activeModel.split('/').pop()
      : activeModel
    : 'Select model'

  const freeCount = useMemo(
    () => browsingModels.filter((m) => m.is_free).length,
    [browsingModels],
  )

  const filteredModels = useMemo(() => {
    const q = query.trim().toLowerCase()
    return browsingModels.filter((m) => {
      if (freeOnly && !m.is_free) return false
      if (!q) return true
      return m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)
    })
  }, [browsingModels, query, freeOnly])

  const enterProvider = (providerId: string) => {
    setBrowsingProvider(providerId)
    setQuery('')
    setFreeOnly(false)
    setStep('models')
    fetchProviderModels(providerId)
  }

  const pickModel = (providerId: string, modelId: string) => {
    onSelectProviderModel(providerId, modelId)
    setQuery('')
    if (!inlinePreview) onOpenChange(false)
  }

  const renderProviderList = (compact = false) => (
    <div className="flex flex-col gap-0.5">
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
              onClick={() => setFreeOnly(false)}
              className={cn(
                'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                !freeOnly
                  ? 'bg-[var(--card)] font-medium text-[var(--fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              All ({browsingModels.length})
            </button>
            <button
              type="button"
              onClick={() => setFreeOnly(true)}
              className={cn(
                'cursor-pointer rounded-md px-2 py-0.5 font-mono text-[10.5px] transition-colors',
                freeOnly
                  ? 'font-medium text-[var(--accent)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
              style={
                freeOnly
                  ? { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' }
                  : undefined
              }
            >
              Free ({freeCount})
            </button>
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
              <KeyRound size={10} /> Add Key
            </button>
          )}
        </div>

        <CompactScrollArea autoHeight viewportClassName="max-h-60 pr-2.5">
          {loading ? (
            <div className="py-6 text-center font-mono text-[11px] text-[var(--muted)]">
              Loading live models...
            </div>
          ) : filteredModels.length === 0 ? (
            <div className="py-5 text-center font-mono text-[11px] text-[var(--muted)]">
              {query.trim()
                ? 'Press Enter to use this custom model ID'
                : 'No live models available — click Refresh or add API key'}
            </div>
          ) : (
            filteredModels.slice(0, 60).map((m) => {
              const selected = browsingProvider === activeProvider && m.id === activeModel
              return (
                <button
                  key={m.id}
                  type="button"
                  onClick={() => pickModel(browsingProvider, m.id)}
                  className={cn(
                    'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left transition-colors',
                    selected
                      ? 'bg-[var(--card)] text-[var(--fg)]'
                      : 'hover:bg-[var(--card)]/70',
                  )}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      {selected && (
                        <Check size={11.5} className="shrink-0" style={{ color: 'var(--accent)' }} />
                      )}
                      <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                        {m.name}
                      </span>
                      {m.is_free && (
                        <span
                          className="shrink-0 rounded px-1 font-mono text-[9.5px] font-semibold"
                          style={{
                            color: 'var(--accent)',
                            backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                          }}
                        >
                          FREE
                        </span>
                      )}
                    </div>
                    <div className="truncate font-mono text-[10px] text-[var(--muted)]">{m.id}</div>
                  </div>
                  <div className="flex shrink-0 flex-col items-end font-mono text-[10px] text-[var(--muted)]">
                    <span>
                      {m.context_length != null ? formatCompactTokens(m.context_length) : '—'}
                    </span>
                    {!m.is_free && m.prompt_price_per_m != null && (
                      <span className="text-[9.5px] opacity-75">{formatModelPrice(m)}</span>
                    )}
                  </div>
                </button>
              )
            })
          )}
        </CompactScrollArea>
      </div>
    )
  }

  const rareModels = useMemo<PickerModel[]>(() => {
    const providerLabel = currentDesc?.label || browsingProvider || activeDesc?.label || activeProvider
    const sourceModels = browsingModels.length > 0 ? browsingModels : activeModels
    const list = sourceModels.slice(0, 60).map((m) => {
      const ctxLabel = m.context_length != null ? formatCompactTokens(m.context_length) : 'live'
      const priceLabel = formatModelPrice(m)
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
        models={cache[browsingProvider] || activeModels}
        browsingProvider={browsingProvider}
        onBrowseProvider={enterProvider}
        onSelect={pickModel}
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
          badge: formatModelPrice(m) || undefined,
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
            badge: formatModelPrice(m) || undefined,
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
        'rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-2.5 shadow-[0_18px_48px_rgba(0,0,0,0.45)]',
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

  const triggerPillButton = (
    <button
      type="button"
      data-slot="model-picker-trigger"
      data-trigger-chrome={triggerChrome}
      data-show-provider={showProvider ? 'true' : 'false'}
      data-show-icon={showIcon ? 'true' : 'false'}
      onClick={() => !inlinePreview && onOpenChange(!open)}
      className={cn(
        'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full px-2.5 text-[12px] transition-colors',
        effectiveTriggerClass,
      )}
    >
      {showIcon ? <Cpu size={12.5} style={{ color: 'var(--accent)' }} /> : null}
      {showProvider && activeDesc ? (
        <span className="hidden text-[11px] text-[var(--muted)] sm:inline">
          {activeDesc.label}
        </span>
      ) : null}
      {showProvider && activeDesc ? (
        <span className="hidden text-[var(--border)] sm:inline">/</span>
      ) : null}
      <span className="max-w-[155px] truncate font-medium text-[var(--fg)]">{shortModel}</span>
      {activeMeta?.is_free && (
        <span
          className="rounded px-1 font-mono text-[9.5px] font-semibold"
          style={{
            color: 'var(--accent)',
            backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
          }}
        >
          FREE
        </span>
      )}
      {showThinkingControl && pinnedThinkingMeta && (
        <span
          className="inline-flex items-center gap-1 rounded-full px-1.5 py-px font-mono text-[9.5px] font-medium text-[var(--accent)]"
          style={{
            backgroundColor: 'color-mix(in srgb, var(--accent) 12%, transparent)',
          }}
        >
          <DepthSignalBars levelId={pinnedThinkingMeta.id} active={true} />
          <span>{pinnedThinkingMeta.short_label}</span>
        </span>
      )}
      <ChevronDown
        size={12}
        className={cn('text-[var(--muted)] transition-transform', open && 'rotate-180')}
      />
    </button>
  )

  if (inlinePreview) {
    return (
      <div className="inline-flex flex-col items-start gap-2.5">
        {triggerPillButton}
        <div data-composer-menu-anim={menuAnimation || undefined}>{popoverBody}</div>
      </div>
    )
  }

  const portalPopover =
    typeof document !== 'undefined'
      ? createPortal(
          <AnimatePresence>
            {open && popoverCoords ? (
              <motion.div
                ref={popoverRef}
                initial={menuAnimation === 'instant' ? false : { opacity: 0, y: 6, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={menuAnimation === 'instant' ? undefined : { opacity: 0, y: 6, scale: 0.98 }}
                transition={menuAnimation === 'instant' ? { duration: 0 } : SPRING_PANEL}
                data-slot="model-picker-portal"
                data-composer-menu-anim={menuAnimation || undefined}
                style={{ left: popoverCoords.left, bottom: popoverCoords.bottom }}
                className="fixed z-[90] max-h-[min(520px,calc(100vh-80px))]"
              >
                {popoverBody}
              </motion.div>
            ) : null}
          </AnimatePresence>,
          document.body,
        )
      : null

  return (
    <div ref={containerRef} className="relative">
      {triggerPillButton}
      {portalPopover}
    </div>
  )
}
