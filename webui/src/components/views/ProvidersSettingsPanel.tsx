import { useEffect, useMemo, useState } from 'react'
import {
  Activity,
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  ExternalLink,
  FlaskConical,
  KeyRound,
  LayoutGrid,
  Link2,
  Plus,
  RefreshCw,
  RotateCcw,
  Route,
  Search,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  X,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import type {
  CliAgentStatus,
  ModelInfo,
  OpenAiOAuthStatus,
  ProviderDescriptor,
  ProviderTier,
  VaultKeyEntry,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { ProviderLogo } from './ProviderLogo'
import { LocalRuntimesSection } from './LocalRuntimesSection'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { SettingsBadge, SettingsSwitch } from './settingsPrimitives'

/**
 * Style 1 — Precision Icon Cards (Raycast / Vercel Marketplace aesthetic)
 * Framed brand SVG provider logos, visible masked API keys for configured providers,
 * per-provider vault key save/revoke, and cross-provider Fallback chain editor.
 */

type TierFilter = 'all' | 'configured' | 'free_tier' | 'trial_credits' | 'local' | 'paid'

const TIER_FILTERS: readonly { id: TierFilter; label: string; icon: LucideIcon }[] = [
  { id: 'all', label: 'All', icon: LayoutGrid },
  { id: 'configured', label: 'Configured', icon: ShieldCheck },
  { id: 'free_tier', label: 'Free', icon: Sparkles },
  { id: 'trial_credits', label: 'Trial', icon: FlaskConical },
  { id: 'local', label: 'Local', icon: Terminal },
  { id: 'paid', label: 'Paid', icon: KeyRound },
]

const FALLBACK_SEP = '::'

function inferTier(p: ProviderDescriptor): ProviderTier {
  if (p.tier) return p.tier
  if (p.is_local_free || p.id === 'ollama') return 'local_free'
  if (p.id === 'custom') return 'custom'
  return p.requires_api_key ? 'paid' : 'local_free'
}

function tierMatches(tier: ProviderTier, filter: TierFilter, isConfigured: boolean): boolean {
  if (filter === 'all') return true
  if (filter === 'configured') return isConfigured
  if (filter === 'local') return tier === 'local_free' || tier === 'custom'
  return tier === filter
}

function tierShortLabel(tier: ProviderTier): string {
  switch (tier) {
    case 'free_tier':
      return 'Free'
    case 'trial_credits':
      return 'Trial'
    case 'local_free':
      return 'Local'
    case 'custom':
      return 'Custom'
    default:
      return 'Paid'
  }
}

function parseFallbackEntry(
  raw: string,
  activeProviderId: string,
  providers: readonly ProviderDescriptor[],
): { providerId: string; providerLabel: string; modelId: string } {
  const trimmed = raw.trim()
  const idx = trimmed.indexOf(FALLBACK_SEP)
  if (idx > 0) {
    const pid = trimmed.slice(0, idx).trim()
    const mid = trimmed.slice(idx + FALLBACK_SEP.length).trim()
    const desc = providers.find((p) => p.id.toLowerCase() === pid.toLowerCase())
    if (desc && mid) {
      return { providerId: desc.id, providerLabel: desc.label, modelId: mid }
    }
  }
  const activeDesc = providers.find((p) => p.id === activeProviderId)
  return {
    providerId: activeProviderId,
    providerLabel: activeDesc?.label || activeProviderId,
    modelId: trimmed,
  }
}

export function ProvidersSettingsPanel({
  providers,
  cliAgents = [],
  openaiCodexOAuth = null,
  configuredProviders,
  providerKeyPreviews = {},
  activeProviderKind,
  activeLeadModel,
  providerKind,
  activeDesc,
  apiKey,
  setApiKey,
  baseUrl,
  setBaseUrl,
  fallbacks,
  onFallbacksUpdated,
  providerStatus,
  setProviderStatus,
  effectiveStreaming,
  onToggleStreaming,
  saving,
  onSelectProvider,
  onSave,
  onVaultChanged,
  toast,
}: {
  providers: ProviderDescriptor[]
  cliAgents?: CliAgentStatus[]
  openaiCodexOAuth?: OpenAiOAuthStatus | null
  configuredProviders: Record<string, boolean>
  providerKeyPreviews?: Record<string, string>
  activeProviderKind: string
  activeLeadModel: string
  providerKind: string
  activeDesc: ProviderDescriptor | null
  apiKey: string
  setApiKey: (v: string) => void
  baseUrl: string
  setBaseUrl: (v: string) => void
  fallbacks: readonly string[]
  onFallbacksUpdated: (next: string[]) => void
  providerStatus: string
  setProviderStatus: (v: string) => void
  effectiveStreaming: boolean
  onToggleStreaming: () => void
  saving: boolean
  onSelectProvider: (id: string) => void
  onSave: (exitAfter: boolean) => void
  onVaultChanged?: () => void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [tierFilter, setTierFilter] = useState<TierFilter>('all')
  const [providerSearch, setProviderSearch] = useState('')
  const [verifying, setVerifying] = useState(false)
  const [keyBusy, setKeyBusy] = useState(false)
  const [localPreviews, setLocalPreviews] = useState<Record<string, string>>(providerKeyPreviews)
  const [localConfigured, setLocalConfigured] = useState<Record<string, boolean>>(configuredProviders)
  const [oauthState, setOauthState] = useState<OpenAiOAuthStatus | null>(openaiCodexOAuth)
  const [oauthBusy, setOauthBusy] = useState(false)
  const [oauthAuthorizeUrl, setOauthAuthorizeUrl] = useState('')

  // Fallbacks editor state
  const [fbProvider, setFbProvider] = useState<string>(activeProviderKind || providers[0]?.id || 'openrouter')
  const [fbModelDraft, setFbModelDraft] = useState('')
  const [fbSuggestions, setFbSuggestions] = useState<ModelInfo[]>([])
  const [savingFallbacks, setSavingFallbacks] = useState(false)

  useEffect(() => {
    if (openaiCodexOAuth) setOauthState(openaiCodexOAuth)
  }, [openaiCodexOAuth])

  // Poll loopback OAuth completion while browser sign-in is in flight
  useEffect(() => {
    if (!oauthState?.pending_flow) return
    let active = true
    const timer = window.setInterval(() => {
      api<OpenAiOAuthStatus>('/api/oauth/openai-codex/status')
        .then((next) => {
          if (!active) return
          setOauthState(next)
          if (!next.pending_flow) {
            setOauthAuthorizeUrl('')
            if (next.connected) {
              setLocalConfigured((prev) => ({ ...prev, openai_codex: true }))
              if (next.preview) {
                setLocalPreviews((prev) => ({ ...prev, openai_codex: next.preview as string }))
              }
              toast(next.preview || 'Signed in with ChatGPT', 'success')
              onVaultChanged?.()
            } else if (next.last_error) {
              toast(next.last_error, 'error')
            }
          }
        })
        .catch(() => {})
    }, 1500)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [oauthState?.pending_flow])

  useEffect(() => {
    setLocalPreviews((prev) => ({ ...prev, ...providerKeyPreviews }))
  }, [providerKeyPreviews])

  useEffect(() => {
    setLocalConfigured((prev) => ({ ...prev, ...configuredProviders }))
  }, [configuredProviders])

  // Sync live masked key previews from /api/vault/keys on mount
  useEffect(() => {
    let active = true
    api<{ keys?: VaultKeyEntry[] }>('/api/vault/keys')
      .then((res) => {
        if (!active || !Array.isArray(res?.keys)) return
        const previews: Record<string, string> = {}
        const conf: Record<string, boolean> = {}
        for (const row of res.keys) {
          if (row.category === 'provider' && row.provider_id) {
            conf[row.provider_id] = Boolean(row.configured)
            if (row.configured && row.masked_preview) {
              previews[row.provider_id] = row.masked_preview
            }
          }
        }
        setLocalPreviews(previews)
        setLocalConfigured((prev) => ({ ...prev, ...conf }))
      })
      .catch(() => {})
    return () => {
      active = false
    }
  }, [])

  // Lazily fetch lightweight autocomplete suggestions for the selected fallback provider
  useEffect(() => {
    if (!fbProvider) return
    let active = true
    const qs = new URLSearchParams({ provider: fbProvider })
    api<ModelInfo[]>(`/api/models?${qs.toString()}`)
      .then((list) => {
        if (active && Array.isArray(list)) setFbSuggestions(list.slice(0, 60))
      })
      .catch(() => {
        if (active) setFbSuggestions([])
      })
    return () => {
      active = false
    }
  }, [fbProvider])

  const isProviderConfigured = (p: ProviderDescriptor): boolean =>
    !p.requires_api_key || Boolean(localConfigured[p.id] || localPreviews[p.id])

  const configuredApiCount = useMemo(
    () => providers.filter((p) => p.requires_api_key && Boolean(localConfigured[p.id] || localPreviews[p.id])).length,
    [providers, localConfigured, localPreviews],
  )

  const visibleProviders = useMemo(() => {
    const q = providerSearch.trim().toLowerCase()
    return providers.filter((p) => {
      if (!tierMatches(inferTier(p), tierFilter, isProviderConfigured(p))) return false
      if (!q) return true
      return `${p.id} ${p.label}`.toLowerCase().includes(q)
    })
  }, [providers, tierFilter, providerSearch, localConfigured, localPreviews])

  const fallbackProviderOptions = useMemo(() => {
    const ready = providers.filter((p) => isProviderConfigured(p))
    const rest = providers.filter((p) => !isProviderConfigured(p))
    return [...ready, ...rest]
  }, [providers, localConfigured, localPreviews])

  const needsKey = activeDesc ? activeDesc.requires_api_key : true
  const isOAuthProvider = Boolean(activeDesc?.uses_oauth)
  const savedPreview =
    (isOAuthProvider ? oauthState?.preview : '') || localPreviews[providerKind] || ''
  const hasSelectedKey = isOAuthProvider
    ? Boolean(oauthState?.connected || localConfigured[providerKind] || savedPreview)
    : Boolean(localConfigured[providerKind] || savedPreview)

  const handleStartOAuth = async () => {
    setOauthBusy(true)
    try {
      const res = await api<{
        ok: boolean
        authorize_url: string
        status?: OpenAiOAuthStatus
      }>('/api/oauth/openai-codex/start', { method: 'POST' })
      if (res.status) setOauthState(res.status)
      setOauthAuthorizeUrl(res.authorize_url || '')
      if (res.authorize_url) {
        window.open(res.authorize_url, '_blank', 'noopener,noreferrer')
      }
      toast('Complete Sign in with ChatGPT in the opened browser tab', 'info')
    } catch (e: any) {
      toast(e?.message || 'Failed to start ChatGPT sign-in', 'error')
    } finally {
      setOauthBusy(false)
    }
  }

  const handleCancelOAuth = async () => {
    setOauthBusy(true)
    try {
      const res = await api<{ status?: OpenAiOAuthStatus }>('/api/oauth/openai-codex/cancel', {
        method: 'POST',
      })
      if (res.status) setOauthState(res.status)
      setOauthAuthorizeUrl('')
    } catch {
    } finally {
      setOauthBusy(false)
    }
  }

  const handleLogoutOAuth = async () => {
    setOauthBusy(true)
    try {
      const res = await api<{ status?: OpenAiOAuthStatus }>('/api/oauth/openai-codex', {
        method: 'DELETE',
      })
      if (res.status) setOauthState(res.status)
      setOauthAuthorizeUrl('')
      setLocalConfigured((prev) => ({ ...prev, openai_codex: false }))
      setLocalPreviews((prev) => {
        const next = { ...prev }
        delete next.openai_codex
        return next
      })
      setProviderStatus('')
      toast('Signed out of ChatGPT', 'info')
      onVaultChanged?.()
    } catch (e: any) {
      toast(e?.message || 'Failed to sign out', 'error')
    } finally {
      setOauthBusy(false)
    }
  }
  const isSelectedActiveProvider = providerKind === activeProviderKind
  const isCustomBaseUrl = Boolean(
    activeDesc && baseUrl.trim() && baseUrl.trim() !== activeDesc.default_base_url,
  )
  const needsCloudflareAccountId =
    providerKind === 'cloudflare' && baseUrl.includes('YOUR_ACCOUNT_ID')

  const handleSaveVaultKey = async () => {
    if (!activeDesc?.vault_secret_key || !apiKey.trim()) return
    setKeyBusy(true)
    try {
      const res = await api<{ ok: boolean; masked_preview?: string | null }>('/api/vault/keys', {
        method: 'POST',
        body: JSON.stringify({
          slot: activeDesc.vault_secret_key,
          value: apiKey.trim(),
        }),
      })
      const masked = res.masked_preview || '••••••••'
      setLocalPreviews((prev) => ({ ...prev, [providerKind]: masked }))
      setLocalConfigured((prev) => ({ ...prev, [providerKind]: true }))
      setApiKey('')
      setProviderStatus('')
      toast(`Saved ${activeDesc.label} key`, 'success')
      onVaultChanged?.()
    } catch (e: any) {
      toast(e?.message || 'Failed to save key', 'error')
    } finally {
      setKeyBusy(false)
    }
  }

  const handleRemoveVaultKey = async () => {
    if (!activeDesc?.vault_secret_key) return
    setKeyBusy(true)
    try {
      await api(`/api/vault/keys/${encodeURIComponent(activeDesc.vault_secret_key)}`, {
        method: 'DELETE',
      })
      setLocalPreviews((prev) => {
        const next = { ...prev }
        delete next[providerKind]
        return next
      })
      setLocalConfigured((prev) => ({ ...prev, [providerKind]: false }))
      setProviderStatus('')
      toast(`Removed ${activeDesc.label} key`, 'info')
      onVaultChanged?.()
    } catch (e: any) {
      toast(e?.message || 'Failed to remove key', 'error')
    } finally {
      setKeyBusy(false)
    }
  }

  const handleVerify = async () => {
    setVerifying(true)
    setProviderStatus('Checking…')
    try {
      const res = await api<{ model_count?: number }>('/api/setup/verify-provider', {
        method: 'POST',
        body: JSON.stringify({
          provider_kind: providerKind,
          api_key: apiKey.trim() || null,
          base_url: baseUrl.trim(),
        }),
      })
      setProviderStatus(`Connected · ${res.model_count || 0} models`)
    } catch (e: any) {
      setProviderStatus(e?.message || 'Failed')
    } finally {
      setVerifying(false)
    }
  }

  const persistFallbacks = async (nextList: string[]) => {
    const prev = [...fallbacks]
    onFallbacksUpdated(nextList)
    setSavingFallbacks(true)
    try {
      const res = await api<{ ok: boolean; fallbacks?: string[] }>('/api/setup/fallbacks', {
        method: 'PATCH',
        body: JSON.stringify({ fallbacks: nextList }),
      })
      if (Array.isArray(res.fallbacks)) {
        onFallbacksUpdated(res.fallbacks)
      }
      onVaultChanged?.()
    } catch (e: any) {
      onFallbacksUpdated(prev)
      toast(e?.message || 'Failed to save fallbacks', 'error')
    } finally {
      setSavingFallbacks(false)
    }
  }

  const addFallbackRoute = () => {
    const cleanModel = fbModelDraft.trim()
    if (!cleanModel) return
    const entry = cleanModel.includes(FALLBACK_SEP)
      ? cleanModel
      : `${fbProvider}${FALLBACK_SEP}${cleanModel}`
    if (fallbacks.includes(entry)) {
      setFbModelDraft('')
      return
    }
    setFbModelDraft('')
    void persistFallbacks([...fallbacks, entry])
  }

  const moveFallback = (idx: number, delta: -1 | 1) => {
    const target = idx + delta
    if (target < 0 || target >= fallbacks.length) return
    const next = [...fallbacks]
    const [item] = next.splice(idx, 1)
    next.splice(target, 0, item)
    void persistFallbacks(next)
  }

  const removeFallback = (idx: number) => {
    void persistFallbacks(fallbacks.filter((_, i) => i !== idx))
  }

  const activeProviderMeta = providers.find((p) => p.id === activeProviderKind)

  return (
    <div className="flex flex-col gap-5">
      {/* 1. Provider Logo Grid with Configured Keys */}
      <section className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {TIER_FILTERS.map((f) => {
              const Icon = f.icon
              const active = tierFilter === f.id
              return (
                <button
                  key={f.id}
                  type="button"
                  onClick={() => setTierFilter(f.id)}
                  className={cn(
                    'inline-flex h-7.5 cursor-pointer items-center gap-1.5 rounded-full border px-3 text-[12px] font-medium transition-colors',
                    active
                      ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_12%,var(--surface))] text-[var(--fg)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
                  )}
                >
                  <Icon size={12.5} style={active ? { color: 'var(--accent)' } : undefined} />
                  <span>{f.label}</span>
                  {f.id === 'configured' && configuredApiCount > 0 ? (
                    <span
                      className="font-mono text-[10.5px] tabular-nums"
                      style={{ color: active ? 'var(--accent)' : 'var(--muted)' }}
                    >
                      {configuredApiCount}
                    </span>
                  ) : null}
                </button>
              )
            })}
          </div>

          <div className="relative w-44">
            <Search
              size={12.5}
              className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--muted)]"
            />
            <input
              type="text"
              value={providerSearch}
              onChange={(e) => setProviderSearch(e.target.value)}
              placeholder="Search providers…"
              aria-label="Filter providers"
              className="h-7.5 w-full rounded-full border border-[var(--border)] bg-[var(--surface)] pl-8 pr-3 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
        </div>

        {visibleProviders.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[var(--border)] px-4 py-8 text-center text-[12px] text-[var(--muted)]">
            No matching providers.
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {visibleProviders.map((p) => {
              const selected = p.id === providerKind
              const isActive = p.id === activeProviderKind
              const preview = localPreviews[p.id]
              const saved = Boolean(localConfigured[p.id] || preview)
              const tier = inferTier(p)
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => onSelectProvider(p.id)}
                  className={cn(
                    'group flex min-w-0 cursor-pointer items-center gap-2.5 rounded-[10px] border p-2.5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40',
                    selected
                      ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_8%,var(--surface))]'
                      : 'border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
                  )}
                >
                  <div
                    className={cn(
                      'flex h-8 w-8 shrink-0 items-center justify-center rounded-[8px] border transition-colors',
                      selected
                        ? 'border-[color-mix(in_srgb,var(--accent)_40%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--bg))] text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--bg)] text-[var(--fg)]/85 group-hover:text-[var(--fg)]',
                    )}
                  >
                    <ProviderLogo id={p.id} size={16} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-[12.5px] font-medium leading-tight text-[var(--fg)]">
                        {p.label}
                      </span>
                      {isActive ? (
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: 'var(--accent)' }}
                          title="Active provider"
                        />
                      ) : null}
                    </div>
                    <div className="mt-0.5 truncate text-[10.5px] text-[var(--muted)]">
                      {p.requires_api_key && preview ? (
                        <span className="font-mono" style={{ color: 'var(--accent)' }}>
                          {preview}
                        </span>
                      ) : p.requires_api_key && saved ? (
                        <span style={{ color: 'var(--accent)' }}>
                          {p.uses_oauth ? 'Signed in' : 'Key saved'}
                        </span>
                      ) : (
                        <span>{p.uses_oauth ? 'ChatGPT OAuth' : tierShortLabel(tier)}</span>
                      )}
                    </div>
                  </div>
                  {selected ? (
                    <span
                      className="flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full"
                      style={{
                        backgroundColor: 'var(--accent)',
                        color: 'var(--primary-fg)',
                      }}
                    >
                      <Check size={10.5} strokeWidth={3} />
                    </span>
                  ) : null}
                </button>
              )
            })}
          </div>
        )}
      </section>

      {/* 2. Selected Provider API Key & Connection Card */}
      <section className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border)] bg-[var(--card)]/55 px-4 py-3">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[9px] border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)]">
              <ProviderLogo id={providerKind} size={19} />
            </div>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className="truncate text-[13.5px] font-semibold text-[var(--fg)]">
                  {activeDesc?.label || providerKind}
                </span>
                {isSelectedActiveProvider ? (
                  <SettingsBadge label="Active" tone="accent" />
                ) : null}
                <SettingsBadge
                  label={
                    isOAuthProvider
                      ? hasSelectedKey
                        ? 'Signed in'
                        : 'Sign in needed'
                      : !needsKey
                        ? 'No key'
                        : hasSelectedKey
                          ? 'Configured'
                          : 'Key needed'
                  }
                  tone={needsKey && !hasSelectedKey ? 'accent' : 'neutral'}
                />
              </div>
              {activeDesc?.free_quota ? (
                <div className="mt-0.5 truncate text-[11.5px] text-[var(--muted)]">
                  {activeDesc.free_quota}
                </div>
              ) : null}
            </div>
          </div>

          {!isOAuthProvider && activeDesc?.signup_url ? (
            <a
              href={activeDesc.signup_url}
              target="_blank"
              rel="noreferrer"
              className="z-btn z-btn-secondary z-btn-sm"
            >
              <span>Get key</span>
              <ExternalLink size={11.5} />
            </a>
          ) : null}
        </div>

        <div className="flex flex-col gap-3.5 p-4">
          {isOAuthProvider ? (
            <div className="flex flex-col gap-3">
              {hasSelectedKey ? (
                <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-[8px] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <ShieldCheck
                      size={14}
                      style={{ color: 'var(--accent)' }}
                      className="shrink-0"
                    />
                    <div className="min-w-0">
                      <div className="truncate text-[12.5px] font-medium text-[var(--fg)]">
                        {savedPreview || 'Signed in with ChatGPT'}
                      </div>
                      {oauthState?.client_id_preview ? (
                        <div className="font-mono text-[11px] text-[var(--muted)]">
                          Client {oauthState.client_id_preview}
                          {oauthState.has_refresh_token ? ' · Auto-refresh active' : ''}
                        </div>
                      ) : null}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      disabled={oauthBusy}
                      onClick={() => void handleStartOAuth()}
                      className="z-btn z-btn-secondary z-btn-sm"
                    >
                      <RefreshCw size={12} />
                      <span>Re-auth</span>
                    </button>
                    <button
                      type="button"
                      disabled={oauthBusy}
                      onClick={() => void handleLogoutOAuth()}
                      className="z-btn z-btn-ghost z-btn-sm text-[var(--muted)] hover:text-[var(--destructive)]"
                    >
                      <Trash2 size={12} />
                      <span>Sign out</span>
                    </button>
                  </div>
                </div>
              ) : null}

              {oauthState?.pending_flow ? (
                <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-[8px] border border-[color-mix(in_srgb,var(--accent)_40%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_8%,var(--bg))] px-3 py-2.5">
                  <span className="text-[12px] text-[var(--fg)]">
                    Waiting for ChatGPT sign-in callback on loopback...
                  </span>
                  <div className="flex items-center gap-1.5">
                    {oauthAuthorizeUrl ? (
                      <a
                        href={oauthAuthorizeUrl}
                        target="_blank"
                        rel="noreferrer"
                        className="z-btn z-btn-secondary z-btn-sm"
                      >
                        <span>Open browser</span>
                        <ExternalLink size={11.5} />
                      </a>
                    ) : null}
                    <button
                      type="button"
                      disabled={oauthBusy}
                      onClick={() => void handleCancelOAuth()}
                      className="z-btn z-btn-ghost z-btn-sm"
                    >
                      <X size={12} />
                      <span>Cancel</span>
                    </button>
                  </div>
                </div>
              ) : !hasSelectedKey ? (
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-[8px] border border-[var(--border)] bg-[var(--bg)] px-3.5 py-3">
                  <div className="min-w-0">
                    <div className="text-[12.5px] font-medium text-[var(--fg)]">
                      Connect your ChatGPT Plus / Pro / Codex plan
                    </div>
                    <div className="mt-0.5 text-[11.5px] text-[var(--muted)]">
                      Official OpenAI OAuth PKCE flow. No API key required.
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={oauthBusy}
                    onClick={() => void handleStartOAuth()}
                    className="z-btn z-btn-primary z-btn-sm shrink-0"
                  >
                    <ExternalLink size={12.5} />
                    <span>{oauthBusy ? 'Starting…' : 'Sign in with ChatGPT'}</span>
                  </button>
                </div>
              ) : null}

              {oauthState?.last_error ? (
                <div className="text-[11.5px] text-[var(--destructive)]">
                  {oauthState.last_error}
                </div>
              ) : null}
            </div>
          ) : (
            <>
              {/* Visible Masked Saved API Key Row */}
              {needsKey && hasSelectedKey ? (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-[8px] border border-[var(--border)] bg-[var(--bg)] px-3 py-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <KeyRound size={13.5} style={{ color: 'var(--accent)' }} className="shrink-0" />
                    <span className="truncate font-mono text-[12px] font-medium text-[var(--fg)]">
                      {savedPreview || '••••••••'}
                    </span>
                    <span className="hidden text-[11px] text-[var(--muted)] sm:inline">
                      {activeDesc?.vault_secret_key}
                    </span>
                  </div>
                  <button
                    type="button"
                    disabled={keyBusy}
                    onClick={() => void handleRemoveVaultKey()}
                    className="z-btn z-btn-ghost z-btn-sm text-[var(--muted)] hover:text-[var(--destructive)]"
                    title="Remove saved API key"
                  >
                    <Trash2 size={12} />
                    <span>Remove</span>
                  </button>
                </div>
              ) : null}

              <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
                <label className="flex min-w-0 flex-col gap-1.5">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="text-[12px] font-medium text-[var(--fg)]">
                      {hasSelectedKey ? 'Replace API key' : 'API key'}
                    </span>
                    <span className="text-[11px] text-[var(--muted)]">
                      {needsKey ? (hasSelectedKey ? 'Optional' : 'Required') : 'Optional'}
                    </span>
                  </div>
                  <div className="flex min-w-0 items-center gap-1.5">
                    <div className="relative flex min-w-0 flex-1 items-center">
                      <KeyRound
                        size={13}
                        className="pointer-events-none absolute left-2.5 text-[var(--muted)]"
                      />
                      <input
                        type="password"
                        value={apiKey}
                        onChange={(e) => setApiKey(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' && apiKey.trim()) {
                            e.preventDefault()
                            void handleSaveVaultKey()
                          }
                        }}
                        placeholder={
                          hasSelectedKey
                            ? 'Paste new key…'
                            : activeDesc?.vault_secret_key || 'API key…'
                        }
                        className="h-9 min-w-0 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] pl-8 pr-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                    {apiKey.trim() && activeDesc?.vault_secret_key ? (
                      <button
                        type="button"
                        disabled={keyBusy}
                        onClick={() => void handleSaveVaultKey()}
                        className="z-btn z-btn-primary z-btn-sm h-9 shrink-0"
                      >
                        {keyBusy ? '…' : 'Save key'}
                      </button>
                    ) : null}
                  </div>
                </label>

                <label className="flex min-w-0 flex-col gap-1.5">
                  <span className="text-[12px] font-medium text-[var(--fg)]">Base URL</span>
                  <div className="flex min-w-0 items-center gap-1.5">
                    <div className="relative flex min-w-0 flex-1 items-center">
                      <Link2
                        size={13}
                        className="pointer-events-none absolute left-2.5 text-[var(--muted)]"
                      />
                      <input
                        type="text"
                        value={baseUrl}
                        onChange={(e) => setBaseUrl(e.target.value)}
                        className="h-9 min-w-0 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] pl-8 pr-2.5 font-mono text-[12px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                    {isCustomBaseUrl && activeDesc ? (
                      <button
                        type="button"
                        title="Reset URL"
                        onClick={() => setBaseUrl(activeDesc.default_base_url)}
                        className="z-btn z-btn-secondary z-btn-icon h-9 w-9 shrink-0"
                      >
                        <RotateCcw size={13} />
                      </button>
                    ) : null}
                  </div>
                </label>
              </div>
            </>
          )}

          {needsCloudflareAccountId ? (
            <div className="text-[11.5px]" style={{ color: 'var(--accent)' }}>
              Replace <code className="font-mono">YOUR_ACCOUNT_ID</code> with your Cloudflare Account ID.
            </div>
          ) : null}

          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border)] pt-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                disabled={verifying}
                onClick={() => void handleVerify()}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                <ShieldCheck size={13} />
                <span>{verifying ? 'Checking…' : 'Verify'}</span>
              </button>
              {providerStatus ? (
                <span className="font-mono text-[11.5px] text-[var(--muted)]">{providerStatus}</span>
              ) : null}
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="inline-flex cursor-pointer items-center gap-2 text-[12.5px] text-[var(--fg)]">
                <Activity size={13} className="text-[var(--muted)]" />
                <span>Stream</span>
                <SettingsSwitch
                  label="Stream responses"
                  checked={effectiveStreaming}
                  onToggle={onToggleStreaming}
                />
              </label>

              <button
                type="button"
                disabled={saving}
                onClick={() => onSave(false)}
                className="z-btn z-btn-primary z-btn-sm"
              >
                <Check size={13} />
                <span>
                  {saving ? 'Saving…' : isSelectedActiveProvider ? 'Save' : 'Use provider'}
                </span>
              </button>
            </div>
          </div>
        </div>
      </section>

      {/* 2.5 Local Model Runtime Launchers (for Local / Custom Providers) */}
      {activeDesc?.is_local_free || providerKind === 'custom' ? (
        <LocalRuntimesSection
          providerKind={providerKind}
          providerLabel={activeDesc?.label || providerKind}
          defaultBaseUrl={baseUrl || activeDesc?.default_base_url || 'http://127.0.0.1:8080/v1'}
          onRuntimeChanged={onVaultChanged}
          toast={toast}
        />
      ) : null}

      {/* 3. Fallbacks Configuration Card (Cross-Provider & Same-Provider Failover) */}
      <section className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/55 px-4 py-2.5">
          <div className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--fg)]">
            <Route size={14} className="text-[var(--muted)]" />
            <span>Fallbacks</span>
            <span className="font-mono text-[11.5px] font-normal tabular-nums text-[var(--muted)]">
              {fallbacks.length}
            </span>
          </div>
          {savingFallbacks ? (
            <span className="text-[11px] text-[var(--muted)]">Saving…</span>
          ) : null}
        </div>

        <div className="flex flex-col gap-2.5 p-4">
          {/* Primary active route */}
          <div className="flex items-center justify-between gap-3 rounded-[8px] border border-[color-mix(in_srgb,var(--accent)_35%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_7%,var(--bg))] px-3 py-2">
            <div className="flex min-w-0 items-center gap-2.5">
              <ProviderLogo id={activeProviderKind} size={15} className="text-[var(--accent)]" />
              <span className="text-[12px] font-medium text-[var(--fg)]">
                {activeProviderMeta?.label || activeProviderKind}
              </span>
              <span className="truncate font-mono text-[11.5px] text-[var(--muted)]">
                {activeLeadModel || 'Default model'}
              </span>
            </div>
            <SettingsBadge label="Primary" tone="accent" />
          </div>

          {/* Configured failover chain */}
          {fallbacks.length === 0 ? (
            <div className="rounded-[8px] border border-dashed border-[var(--border)] px-3 py-4 text-center text-[12px] text-[var(--muted)]">
              No fallback routes configured.
            </div>
          ) : (
            <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[8px] border border-[var(--border)] bg-[var(--bg)]">
              {fallbacks.map((raw, idx) => {
                const parsed = parseFallbackEntry(raw, activeProviderKind, providers)
                return (
                  <div
                    key={`${raw}-${idx}`}
                    className="flex items-center justify-between gap-3 px-3 py-2"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <span className="w-5 shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]">
                        #{idx + 1}
                      </span>
                      <ProviderLogo id={parsed.providerId} size={14} className="text-[var(--fg)]/80" />
                      <span className="shrink-0 text-[12px] font-medium text-[var(--fg)]">
                        {parsed.providerLabel}
                      </span>
                      <span className="truncate font-mono text-[11.5px] text-[var(--muted)]">
                        {parsed.modelId}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-0.5">
                      <button
                        type="button"
                        disabled={idx === 0 || savingFallbacks}
                        onClick={() => moveFallback(idx, -1)}
                        aria-label={`Move ${raw} up`}
                        className="z-btn z-btn-ghost z-btn-icon h-6.5 w-6.5"
                      >
                        <ChevronUp size={12.5} />
                      </button>
                      <button
                        type="button"
                        disabled={idx === fallbacks.length - 1 || savingFallbacks}
                        onClick={() => moveFallback(idx, 1)}
                        aria-label={`Move ${raw} down`}
                        className="z-btn z-btn-ghost z-btn-icon h-6.5 w-6.5"
                      >
                        <ChevronDown size={12.5} />
                      </button>
                      <button
                        type="button"
                        disabled={savingFallbacks}
                        onClick={() => removeFallback(idx)}
                        aria-label={`Remove ${raw}`}
                        className="z-btn z-btn-ghost z-btn-icon h-6.5 w-6.5 text-[var(--muted)] hover:text-[var(--destructive)]"
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </div>
                )
              })}
            </div>
          )}

          {/* Add cross-provider or same-provider fallback */}
          <div className="flex flex-wrap items-center gap-2 pt-1">
            <div className="w-44 shrink-0">
              <ZenkoSelect
                ariaLabel="Fallback provider"
                value={fbProvider}
                onChange={(next) => setFbProvider(next)}
                className="h-8.5 py-0 text-[12px]"
                options={fallbackProviderOptions.map((p) => ({
                  value: p.id,
                  label: p.label,
                  hint: p.requires_api_key && isProviderConfigured(p) ? 'Key saved' : undefined,
                  icon: <ProviderLogo id={p.id} size={13} />,
                }))}
              />
            </div>

            <input
              type="text"
              list="zenko-fallback-model-suggestions"
              value={fbModelDraft}
              onChange={(e) => setFbModelDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault()
                  addFallbackRoute()
                }
              }}
              placeholder="Model ID (e.g. gemini-2.5-flash)…"
              className="h-8.5 min-w-[180px] flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
            />
            <datalist id="zenko-fallback-model-suggestions">
              {fbSuggestions.map((m) => (
                <option key={m.id} value={m.id} />
              ))}
            </datalist>

            <button
              type="button"
              disabled={!fbModelDraft.trim() || savingFallbacks}
              onClick={addFallbackRoute}
              className="z-btn z-btn-secondary z-btn-sm h-8.5 shrink-0"
            >
              <Plus size={12.5} />
              <span>Add</span>
            </button>
          </div>
        </div>
      </section>

      {/* 4. Local CLI Agents Card (Official Codex & Gemini CLI Bridges) */}
      {cliAgents.length > 0 ? (
        <section className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/55 px-4 py-2.5">
            <div className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--fg)]">
              <Terminal size={14} className="text-[var(--muted)]" />
              <span>CLI Agents</span>
              <span className="font-mono text-[11.5px] font-normal tabular-nums text-[var(--muted)]">
                {cliAgents.filter((a) => a.installed).length}/{cliAgents.length}
              </span>
            </div>
            <span className="text-[11px] text-[var(--muted)]">Official local CLI auth</span>
          </div>

          <div className="divide-y divide-[var(--border)]">
            {cliAgents.map((agent) => {
              const cmdToCopy = agent.installed ? agent.login_command : agent.install_hint
              return (
                <div
                  key={agent.id}
                  className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <span
                      className={cn(
                        'flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border',
                        agent.installed
                          ? 'border-[color-mix(in_srgb,var(--accent)_40%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_10%,var(--bg))] text-[var(--accent)]'
                          : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                      )}
                    >
                      <ProviderLogo id={agent.provider_logo_id} size={16} />
                    </span>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[12.5px] font-medium text-[var(--fg)]">
                          {agent.label}
                        </span>
                        <code className="rounded bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
                          {agent.tool_name}
                        </code>
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-[var(--muted)]">
                        <span>{agent.plan_label}</span>
                        <span>·</span>
                        <span className="font-mono">
                          {agent.installed ? `Auth: ${agent.login_command}` : agent.install_hint}
                        </span>
                      </div>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      type="button"
                      onClick={() => {
                        if (navigator.clipboard?.writeText) {
                          void navigator.clipboard.writeText(cmdToCopy)
                          toast(`Copied \`${cmdToCopy}\``, 'info')
                        }
                      }}
                      title={`Copy ${cmdToCopy}`}
                      className="z-btn z-btn-ghost z-btn-sm h-7 px-2 font-mono text-[11px]"
                    >
                      <Copy size={11.5} />
                      <span>{agent.installed ? agent.login_command : 'Install cmd'}</span>
                    </button>
                    <SettingsBadge
                      label={agent.installed ? 'Ready' : 'Not found'}
                      tone={agent.installed ? 'accent' : 'neutral'}
                    />
                  </div>
                </div>
              )
            })}
          </div>
        </section>
      ) : null}
    </div>
  )
}
