import { useEffect, useRef, useState } from 'react'
import {
  Check,
  Cpu,
  Download,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Play,
  RefreshCw,
  Trash2,
  Volume2,
} from 'lucide-react'
import { api } from '@/lib/api'
import {
  DEFAULT_EDGE_VOICES,
  DEFAULT_KOKORO_VOICES,
  DEFAULT_LOCAL_VOICE_MODELS,
  DEFAULT_TTS_PROVIDERS,
  DEFAULT_VOICE_CONFIG,
  ONLINE_TTS_MODELS,
  ONLINE_TTS_VOICES,
  VOICE_RAM_POLICY_OPTIONS,
  formatVoiceBytes,
  publishVoiceConfig,
  synthesizeWithZenkoVoice,
  type VoiceBootstrapPayload,
  type VoiceConfigState,
  type VoiceEdgeVoiceInfo,
  type VoiceLocalModelInfo,
  type VoiceNativeStatus,
  type VoiceProviderInfo,
} from '@/lib/voice'
import { cn } from '@/lib/utils'

type TtsCloudKeyField = 'openai_api_key' | 'sarvam_api_key' | 'deepgram_api_key' | 'custom_api_key'
type TtsSavedKeySlot = 'openai' | 'sarvam' | 'deepgram' | 'custom'

const CLOUD_KEY_META: Readonly<
  Record<
    string,
    { field: TtsCloudKeyField; savedKey: TtsSavedKeySlot; label: string; placeholder: string }
  >
> = {
  openai: {
    field: 'openai_api_key',
    savedKey: 'openai',
    label: 'OpenAI API Key',
    placeholder: 'sk-...',
  },
  sarvam: {
    field: 'sarvam_api_key',
    savedKey: 'sarvam',
    label: 'Sarvam AI API Key',
    placeholder: 'sk_...',
  },
  deepgram: {
    field: 'deepgram_api_key',
    savedKey: 'deepgram',
    label: 'Deepgram API Key',
    placeholder: 'Token...',
  },
  local_server: {
    field: 'custom_api_key',
    savedKey: 'custom',
    label: 'Endpoint Bearer Key (Optional)',
    placeholder: 'Optional bearer token',
  },
}

const DEFAULT_TTS_PROVIDER_DEFAULTS: Readonly<
  Record<string, { model?: string; voice?: string }>
> = {
  native_rust: { model: 'kokoro', voice: 'af_heart' },
  edge_tts: { voice: 'en-US-AriaNeural' },
  openai: { model: 'gpt-4o-mini-tts', voice: 'alloy' },
  deepgram: { model: 'aura-2-thalia-en', voice: 'aura-2-thalia-en' },
  sarvam: { model: 'bulbul:v2', voice: 'anushka' },
}

export function TtsSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [providers, setProviders] = useState<VoiceProviderInfo[]>(DEFAULT_TTS_PROVIDERS)
  const [edgeVoices, setEdgeVoices] = useState<VoiceEdgeVoiceInfo[]>(DEFAULT_EDGE_VOICES)
  const [kokoroVoices, setKokoroVoices] = useState<VoiceEdgeVoiceInfo[]>(DEFAULT_KOKORO_VOICES)
  const [models, setModels] = useState<VoiceLocalModelInfo[]>(() =>
    DEFAULT_LOCAL_VOICE_MODELS.filter((m) => m.kind === 'tts'),
  )
  const [nativeStatus, setNativeStatus] = useState<VoiceNativeStatus | null>(null)
  const [keys, setKeys] = useState({ groq: false, sarvam: false, deepgram: false, openai: false, custom: false })
  const [loadError, setLoadError] = useState<string | null>(null)
  const [apiKeyDraft, setApiKeyDraft] = useState('')
  const [saving, setSaving] = useState(false)
  const [testing, setTesting] = useState(false)
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const [unloading, setUnloading] = useState(false)
  const audioRef = useRef<HTMLAudioElement | null>(null)

  const refresh = async () => {
    try {
      const res = await api<VoiceBootstrapPayload>('/api/voice/config')
      setLoadError(null)
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (Array.isArray(res.tts_providers) && res.tts_providers.length > 0) {
        setProviders(res.tts_providers)
      }
      if (Array.isArray(res.edge_voices) && res.edge_voices.length > 0) {
        setEdgeVoices(res.edge_voices)
      }
      if (Array.isArray(res.kokoro_voices) && res.kokoro_voices.length > 0) {
        setKokoroVoices(res.kokoro_voices)
      }
      if (Array.isArray(res.local_models) && res.local_models.length > 0) {
        setModels(res.local_models.filter((m) => m.kind === 'tts'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      if (res.keys) setKeys(res.keys)
    } catch (e: any) {
      setLoadError(e?.message || 'Unable to sync live voice state from Zenko daemon')
    }
  }

  useEffect(() => {
    void refresh()
    return () => {
      if (audioRef.current) {
        audioRef.current.pause()
        audioRef.current = null
      }
    }
  }, [])

  const patch = async (
    body: Partial<VoiceConfigState> & {
      openai_api_key?: string
      sarvam_api_key?: string
      deepgram_api_key?: string
      custom_api_key?: string
    },
    quiet = false,
  ) => {
    setSaving(true)
    try {
      const res = await api<{
        ok: boolean
        config: VoiceConfigState
        native_status?: VoiceNativeStatus
        keys?: typeof keys
      }>('/api/voice/config', { method: 'PATCH', body: JSON.stringify(body) })
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (res.native_status) setNativeStatus(res.native_status)
      if (res.keys) setKeys(res.keys)
      if (!quiet) toast('TTS settings saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save TTS settings', 'error')
    } finally {
      setSaving(false)
    }
  }

  const handleTest = async () => {
    setTesting(true)
    const sample = 'Hello! Zenko native speech synthesis is ready.'
    try {
      if (cfg.tts_provider === 'browser') {
        if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
          window.speechSynthesis.cancel()
          const u = new SpeechSynthesisUtterance(sample)
          u.lang = 'en-US'
          u.rate = cfg.tts_rate || 1.0
          window.speechSynthesis.speak(u)
        } else {
          toast('Browser speech synthesis unavailable', 'error')
        }
        return
      }
      const url = await synthesizeWithZenkoVoice(sample, {
        provider: cfg.tts_provider,
        rate: cfg.tts_rate,
      })
      if (audioRef.current) audioRef.current.pause()
      const el = new Audio(url)
      audioRef.current = el
      el.onended = () => URL.revokeObjectURL(url)
      await el.play()
      void refresh()
    } catch (e: any) {
      toast(e?.message || 'TTS test failed', 'error')
    } finally {
      setTesting(false)
    }
  }

  const handleDownload = async (id: string) => {
    setDownloadingId(id)
    try {
      const res = await api<{
        ok: boolean
        local_models?: VoiceLocalModelInfo[]
        native_status?: VoiceNativeStatus
        size_bytes?: number
      }>(`/api/voice/models/${encodeURIComponent(id)}/download`, { method: 'POST' })
      if (Array.isArray(res.local_models)) {
        setModels(res.local_models.filter((m) => m.kind === 'tts'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      await patch({ tts_provider: 'native_rust', active_local_tts_model: id }, true)
      toast(
        `Downloaded ${id}${res.size_bytes ? ` (${formatVoiceBytes(res.size_bytes)})` : ''}`,
        'success',
      )
    } catch (e: any) {
      toast(e?.message || `Download failed for ${id}`, 'error')
    } finally {
      setDownloadingId(null)
    }
  }

  const handleDelete = async (id: string) => {
    try {
      const res = await api<{
        ok: boolean
        local_models?: VoiceLocalModelInfo[]
        native_status?: VoiceNativeStatus
      }>(`/api/voice/models/${encodeURIComponent(id)}`, { method: 'DELETE' })
      if (Array.isArray(res.local_models)) {
        setModels(res.local_models.filter((m) => m.kind === 'tts'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      toast(`Removed ${id}`, 'info')
    } catch (e: any) {
      toast(e?.message || `Failed to remove ${id}`, 'error')
    }
  }

  const handleUnload = async () => {
    setUnloading(true)
    try {
      const res = await api<{ native_status?: VoiceNativeStatus }>('/api/voice/local/control', {
        method: 'POST',
        body: JSON.stringify({ action: 'unload' }),
      })
      if (res.native_status) setNativeStatus(res.native_status)
      toast('Unloaded TTS weights from RAM', 'info')
    } catch (e: any) {
      toast(e?.message || 'Unload failed', 'error')
    } finally {
      setUnloading(false)
    }
  }

  const isNative = cfg.tts_provider === 'native_rust'
  const isKokoroVoice = isNative || cfg.tts_provider === 'local_server'
  const onlineModels = ONLINE_TTS_MODELS[cfg.tts_provider] || []
  const onlineVoices = ONLINE_TTS_VOICES[cfg.tts_provider]
  const tamilVoices = edgeVoices.filter((v) => v.lang === 'ta')
  const voiceList: ReadonlyArray<VoiceEdgeVoiceInfo> = onlineVoices
    ? onlineVoices
    : isKokoroVoice && kokoroVoices.length > 0
      ? kokoroVoices
      : edgeVoices.filter((v) => v.lang === 'en')
  const selectedVoice = voiceList.some((v) => v.id === cfg.tts_voice_en)
    ? cfg.tts_voice_en
    : voiceList[0]?.id || cfg.tts_voice_en
  const selectedOnlineModel = onlineModels.some((m) => m.id === cfg.tts_model)
    ? cfg.tts_model
    : onlineModels[0]?.id || cfg.tts_model
  const cloudKeyMeta = CLOUD_KEY_META[cfg.tts_provider]
  const activeProviderMeta = providers.find((p) => p.id === cfg.tts_provider)
  const localProviders = providers.filter((p) => !p.needs_api_key && p.id !== 'local_server')
  const onlineProviders = providers.filter((p) => p.needs_api_key || p.id === 'local_server')

  const selectProvider = (providerId: string) => {
    const preset = DEFAULT_TTS_PROVIDER_DEFAULTS[providerId]
    const nextPatch: Partial<VoiceConfigState> = { tts_provider: providerId }
    const nextOnlineModels = ONLINE_TTS_MODELS[providerId]
    if (nextOnlineModels && !nextOnlineModels.some((m) => m.id === cfg.tts_model)) {
      nextPatch.tts_model = preset?.model || nextOnlineModels[0].id
    }
    const nextVoices = ONLINE_TTS_VOICES[providerId]
      ? ONLINE_TTS_VOICES[providerId]
      : providerId === 'native_rust'
        ? kokoroVoices
        : providerId === 'edge_tts'
          ? edgeVoices.filter((v) => v.lang === 'en')
          : null
    if (nextVoices && nextVoices.length > 0 && !nextVoices.some((v) => v.id === cfg.tts_voice_en)) {
      nextPatch.tts_voice_en = preset?.voice || nextVoices[0].id
    }
    void patch(nextPatch)
  }

  const renderProviderButton = (p: VoiceProviderInfo) => {
    const active = cfg.tts_provider === p.id
    const keyMeta = CLOUD_KEY_META[p.id]
    const hasKey = keyMeta ? keys[keyMeta.savedKey] : false
    return (
      <button
        key={p.id}
        type="button"
        data-tts-provider={p.id}
        disabled={saving}
        onClick={() => selectProvider(p.id)}
        className={cn(
          'flex cursor-pointer flex-col items-start gap-1 rounded-xl border px-3 py-2.5 text-left transition-all',
          active
            ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
            : 'border-[var(--border)] bg-[var(--surface)]/55 hover:border-[var(--border-strong)]',
        )}
      >
        <div className="flex w-full items-center justify-between gap-1.5">
          <span className="truncate text-[12px] font-semibold text-[var(--fg)]">{p.label}</span>
          {active ? (
            <Check className="size-3 shrink-0 text-[var(--accent)]" />
          ) : p.needs_api_key && hasKey ? (
            <KeyRound className="size-3 shrink-0 text-[var(--accent)]/80" />
          ) : null}
        </div>
        <span className="font-mono text-[10px] text-[var(--muted)]">{p.badge}</span>
      </button>
    )
  }

  return (
    <div className="flex flex-col gap-4" data-slot="tts-settings-panel">
      {loadError ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--accent)]/40 bg-[var(--surface)] px-3.5 py-2.5 text-[12px]">
          <span className="text-[var(--muted)]">
            Showing built-in provider catalog · {loadError}
          </span>
          <button
            type="button"
            onClick={() => void refresh()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)]"
          >
            <RefreshCw className="size-3 text-[var(--accent)]" />
            <span>Retry Sync</span>
          </button>
        </div>
      ) : null}

      {/* Header + Engine Selector */}
      <div className="z-surface-card flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Volume2 className="size-4 text-[var(--accent)]" />
            <h2 className="text-[14px] font-semibold text-[var(--fg)]">Speech Synthesis Engine</h2>
            {isNative && nativeStatus ? (
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                {nativeStatus.tts_loaded
                  ? 'In-Memory · Warm'
                  : nativeStatus.tts_installed
                    ? 'Ready · Idle'
                    : 'Model Not Downloaded'}
              </span>
            ) : null}
          </div>
          <div className="flex items-center gap-1.5">
            {nativeStatus?.tts_loaded ? (
              <button
                type="button"
                disabled={unloading}
                onClick={() => void handleUnload()}
                className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--fg)] disabled:opacity-50"
              >
                {unloading ? 'Unloading…' : 'Unload RAM'}
              </button>
            ) : null}
            <button
              type="button"
              disabled={testing}
              onClick={() => void handleTest()}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] px-2.5 py-1 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-50"
            >
              {testing ? (
                <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
              ) : (
                <Play className="size-3 text-[var(--accent)]" />
              )}
              <span>Test Voice</span>
            </button>
          </div>
        </div>

        {/* Built-in & Free Providers */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
            <Cpu className="size-3 text-[var(--accent)]" />
            <span>Local &amp; Free Engines</span>
          </div>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
            {localProviders.map(renderProviderButton)}
          </div>
        </div>

        {/* Online Cloud API Providers & Custom Endpoint */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
            <Globe className="size-3 text-[var(--accent)]" />
            <span>Online Cloud API Providers &amp; Custom Endpoint</span>
          </div>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {onlineProviders.map(renderProviderButton)}
          </div>
        </div>

        {activeProviderMeta ? (
          <p className="text-[11.5px] text-[var(--muted)]">
            {activeProviderMeta.description}
            {activeProviderMeta.free_tier_note ? ` · ${activeProviderMeta.free_tier_note}` : ''}
          </p>
        ) : null}

        {/* Online Model + Voice + Speed controls */}
        <div className="grid grid-cols-1 gap-3 border-t border-[var(--border)]/60 pt-3 sm:grid-cols-2">
          {onlineModels.length > 0 ? (
            <div className="flex flex-col gap-1">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">Online Model</label>
              <select
                data-slot="tts-online-model-select"
                value={selectedOnlineModel}
                onChange={(e) => {
                  const nextModel = e.target.value
                  void patch(
                    cfg.tts_provider === 'deepgram'
                      ? { tts_model: nextModel, tts_voice_en: nextModel }
                      : { tts_model: nextModel },
                  )
                }}
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              >
                {onlineModels.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.label} — {m.hint}
                  </option>
                ))}
              </select>
            </div>
          ) : null}

          {cfg.tts_provider !== 'browser' && cfg.tts_provider !== 'deepgram' ? (
            <div className="flex flex-col gap-1">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">
                {isKokoroVoice
                  ? 'Voice (Kokoro English)'
                  : cfg.tts_provider === 'openai'
                    ? 'OpenAI Voice'
                    : cfg.tts_provider === 'sarvam'
                      ? 'Sarvam Speaker'
                      : 'English Voice'}
              </label>
              <select
                data-slot="tts-voice-select"
                value={selectedVoice}
                onChange={(e) => void patch({ tts_voice_en: e.target.value })}
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              >
                {voiceList.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.label} · {v.gender}
                  </option>
                ))}
              </select>
            </div>
          ) : null}

          {cfg.tts_provider === 'edge_tts' && tamilVoices.length > 0 ? (
            <div className="flex flex-col gap-1">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">
                Tamil Voice (Auto-Routed)
              </label>
              <select
                value={
                  tamilVoices.some((v) => v.id === cfg.tts_voice_ta)
                    ? cfg.tts_voice_ta
                    : tamilVoices[0].id
                }
                onChange={(e) => void patch({ tts_voice_ta: e.target.value })}
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              >
                {tamilVoices.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.label} · {v.gender}
                  </option>
                ))}
              </select>
            </div>
          ) : null}

          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between text-[11.5px]">
              <span className="font-medium text-[var(--fg)]">Speed</span>
              <span className="font-mono text-[11px] text-[var(--accent)]">
                {(cfg.tts_rate || 1).toFixed(2)}×
              </span>
            </div>
            <input
              type="range"
              min={0.75}
              max={1.75}
              step={0.05}
              value={cfg.tts_rate || 1}
              onChange={(e) => setCfg((c) => ({ ...c, tts_rate: Number(e.target.value) }))}
              onMouseUp={(e) =>
                void patch({ tts_rate: Number((e.target as HTMLInputElement).value) })
              }
              className="mt-1.5 w-full accent-[var(--accent)]"
            />
          </div>

          {cfg.tts_provider === 'edge_tts' || cfg.tts_provider === 'sarvam' ? (
            <label className="flex cursor-pointer items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/55 px-3 py-2">
              <div>
                <div className="text-[12px] font-medium text-[var(--fg)]">Auto-Detect Tamil</div>
                <div className="text-[10.5px] text-[var(--muted)]">
                  Switch automatically when Tamil script is present
                </div>
              </div>
              <input
                type="checkbox"
                checked={cfg.tts_auto_detect_tamil}
                onChange={(e) => void patch({ tts_auto_detect_tamil: e.target.checked })}
                className="size-4 accent-[var(--accent)]"
              />
            </label>
          ) : null}
        </div>
      </div>

      {/* Contextual: Built-in Rust Model */}
      {isNative ? (
        <div className="z-surface-card flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-[13px] font-semibold text-[var(--fg)]">Built-in Rust TTS Model</h3>
              <p className="text-[11.5px] text-[var(--muted)]">
                Pure-Rust Candle with memory-mapped safetensors cache &amp; automatic RAM unload.
              </p>
            </div>
            <label className="flex items-center gap-2 text-[11.5px] text-[var(--muted)]">
              <span>RAM Unload</span>
              <select
                value={cfg.tts_idle_unload_secs ?? 300}
                onChange={(e) => void patch({ tts_idle_unload_secs: Number(e.target.value) })}
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11.5px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              >
                {VOICE_RAM_POLICY_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="flex flex-col gap-2">
            {models.map((m) => {
              const busy = downloadingId === m.id
              return (
                <div
                  key={m.id}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface)]/55 px-3.5 py-2.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[12.5px] font-semibold text-[var(--fg)]">{m.label}</span>
                      <span className="font-mono text-[10.5px] text-[var(--muted)]">
                        {m.size_label} · {m.ram_label}
                      </span>
                      {m.installed ? (
                        <span className="inline-flex items-center gap-1 rounded-full border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-2 py-0.5 font-mono text-[10px] text-[var(--accent)]">
                          <Check className="size-2.5" />
                          {formatVoiceBytes(m.size_on_disk_bytes)}
                        </span>
                      ) : null}
                    </div>
                    <p className="mt-0.5 text-[11px] text-[var(--muted)]">{m.notes}</p>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <a
                      href={m.hf_url}
                      target="_blank"
                      rel="noreferrer"
                      className="rounded-lg border border-[var(--border)] p-1.5 text-[var(--muted)] hover:text-[var(--accent)]"
                      title="View on Hugging Face"
                    >
                      <ExternalLink className="size-3.5" />
                    </a>
                    {m.installed ? (
                      <button
                        type="button"
                        onClick={() => void handleDelete(m.id)}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
                      >
                        <Trash2 className="size-3" />
                        <span>Remove</span>
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={downloadingId !== null}
                        onClick={() => void handleDownload(m.id)}
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1 text-[11.5px] font-medium text-[var(--primary-fg)] hover:opacity-90 disabled:opacity-50"
                      >
                        {busy ? <Loader2 className="size-3 animate-spin" /> : <Download className="size-3" />}
                        <span>{busy ? 'Downloading…' : 'Download'}</span>
                      </button>
                    )}
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      ) : null}

      {/* Contextual: Custom Endpoint */}
      {cfg.tts_provider === 'local_server' ? (
        <div className="z-surface-card grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Endpoint URL</label>
            <input
              type="text"
              value={cfg.tts_local_url}
              onChange={(e) => setCfg((c) => ({ ...c, tts_local_url: e.target.value }))}
              onBlur={() => void patch({ tts_local_url: cfg.tts_local_url }, true)}
              placeholder="http://127.0.0.1:8880/v1/audio/speech"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Model ID</label>
            <input
              type="text"
              value={cfg.tts_model}
              onChange={(e) => setCfg((c) => ({ ...c, tts_model: e.target.value }))}
              onBlur={() => void patch({ tts_model: cfg.tts_model }, true)}
              placeholder="kokoro"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
        </div>
      ) : null}

      {/* Contextual: Single Cloud API Key (only shown when selected provider needs one) */}
      {cloudKeyMeta ? (
        <div className="z-surface-card flex flex-wrap items-end gap-2.5">
          <div className="flex min-w-[220px] flex-1 flex-col gap-1">
            <div className="flex items-center justify-between text-[11.5px]">
              <span className="inline-flex items-center gap-1.5 font-medium text-[var(--fg)]">
                <KeyRound className="size-3.5 text-[var(--accent)]" />
                {cloudKeyMeta.label}
              </span>
              {keys[cloudKeyMeta.savedKey] ? (
                <span className="font-mono text-[10px] text-[var(--accent)]">Saved in Vault</span>
              ) : null}
            </div>
            <input
              type="password"
              value={apiKeyDraft}
              onChange={(e) => setApiKeyDraft(e.target.value)}
              placeholder={keys[cloudKeyMeta.savedKey] ? '•••••••• (enter new key to replace)' : cloudKeyMeta.placeholder}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
          <button
            type="button"
            disabled={saving || !apiKeyDraft.trim()}
            onClick={async () => {
              await patch({ [cloudKeyMeta.field]: apiKeyDraft.trim() })
              setApiKeyDraft('')
            }}
            className="cursor-pointer rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg)] hover:opacity-90 disabled:opacity-45"
          >
            Save Key
          </button>
        </div>
      ) : null}
    </div>
  )
}
