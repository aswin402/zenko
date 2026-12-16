import { useEffect, useRef, useState } from 'react'
import {
  Check,
  Cpu,
  Download,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Mic,
  RefreshCw,
  Square,
  Trash2,
} from 'lucide-react'
import { api } from '@/lib/api'
import {
  DEFAULT_LOCAL_VOICE_MODELS,
  DEFAULT_STT_PROVIDERS,
  DEFAULT_VOICE_CONFIG,
  ONLINE_STT_MODELS,
  VOICE_RAM_POLICY_OPTIONS,
  formatVoiceBytes,
  publishVoiceConfig,
  transcribeAudioBlob,
  type VoiceBootstrapPayload,
  type VoiceConfigState,
  type VoiceLocalModelInfo,
  type VoiceNativeStatus,
  type VoiceProviderInfo,
} from '@/lib/voice'
import { cn } from '@/lib/utils'

type SttCloudKeyField =
  | 'groq_api_key'
  | 'openai_api_key'
  | 'sarvam_api_key'
  | 'deepgram_api_key'
  | 'custom_api_key'
type SttSavedKeySlot = 'groq' | 'openai' | 'sarvam' | 'deepgram' | 'custom'

const CLOUD_KEY_META: Readonly<
  Record<
    string,
    { field: SttCloudKeyField; savedKey: SttSavedKeySlot; label: string; placeholder: string }
  >
> = {
  groq: {
    field: 'groq_api_key',
    savedKey: 'groq',
    label: 'Groq API Key',
    placeholder: 'gsk_...',
  },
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

export function SttSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [providers, setProviders] = useState<VoiceProviderInfo[]>(DEFAULT_STT_PROVIDERS)
  const [models, setModels] = useState<VoiceLocalModelInfo[]>(() =>
    DEFAULT_LOCAL_VOICE_MODELS.filter((m) => m.kind === 'stt'),
  )
  const [nativeStatus, setNativeStatus] = useState<VoiceNativeStatus | null>(null)
  const [keys, setKeys] = useState({ groq: false, sarvam: false, deepgram: false, openai: false, custom: false })
  const [loadError, setLoadError] = useState<string | null>(null)
  const [apiKeyDraft, setApiKeyDraft] = useState('')
  const [saving, setSaving] = useState(false)
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const [unloading, setUnloading] = useState(false)
  const [recording, setRecording] = useState(false)
  const [transcribing, setTranscribing] = useState(false)
  const [testResult, setTestResult] = useState<{ text: string; ms: number } | null>(null)
  const recorderRef = useRef<MediaRecorder | null>(null)
  const chunksRef = useRef<Blob[]>([])

  const refresh = async () => {
    try {
      const res = await api<VoiceBootstrapPayload>('/api/voice/config')
      setLoadError(null)
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (Array.isArray(res.stt_providers) && res.stt_providers.length > 0) {
        setProviders(res.stt_providers)
      }
      if (Array.isArray(res.local_models) && res.local_models.length > 0) {
        setModels(res.local_models.filter((m) => m.kind === 'stt'))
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
      if (recorderRef.current && recorderRef.current.state !== 'inactive') {
        recorderRef.current.stop()
      }
    }
  }, [])

  const patch = async (
    body: Partial<VoiceConfigState> & {
      groq_api_key?: string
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
      if (!quiet) toast('STT settings saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save STT settings', 'error')
    } finally {
      setSaving(false)
    }
  }

  const toggleMicTest = async () => {
    if (recording && recorderRef.current) {
      recorderRef.current.stop()
      setRecording(false)
      return
    }
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      toast('Microphone capture is unavailable in this browser', 'error')
      return
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      const rec = new MediaRecorder(stream)
      chunksRef.current = []
      rec.ondataavailable = (ev) => {
        if (ev.data.size > 0) chunksRef.current.push(ev.data)
      }
      rec.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop())
        const blob = new Blob(chunksRef.current, { type: rec.mimeType || 'audio/webm' })
        setTranscribing(true)
        try {
          const out = await transcribeAudioBlob(blob, {
            provider: cfg.stt_provider === 'browser' ? 'native_rust' : cfg.stt_provider,
            language: cfg.stt_language,
          })
          setTestResult({ text: out.text || '(silence detected)', ms: out.latency_ms })
          void refresh()
        } catch (e: any) {
          toast(e?.message || 'Transcription failed', 'error')
        } finally {
          setTranscribing(false)
        }
      }
      recorderRef.current = rec
      rec.start()
      setTestResult(null)
      setRecording(true)
    } catch (e: any) {
      toast(e?.message || 'Microphone permission denied', 'error')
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
        setModels(res.local_models.filter((m) => m.kind === 'stt'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      await patch({ stt_provider: 'native_rust', active_local_stt_model: id }, true)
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
        setModels(res.local_models.filter((m) => m.kind === 'stt'))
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
      toast('Unloaded STT weights from RAM', 'info')
    } catch (e: any) {
      toast(e?.message || 'Unload failed', 'error')
    } finally {
      setUnloading(false)
    }
  }

  const isNative = cfg.stt_provider === 'native_rust'
  const onlineModels = ONLINE_STT_MODELS[cfg.stt_provider] || []
  const selectedOnlineModel = onlineModels.some((m) => m.id === cfg.stt_model)
    ? cfg.stt_model
    : onlineModels[0]?.id || cfg.stt_model
  const cloudKeyMeta = CLOUD_KEY_META[cfg.stt_provider]
  const activeProviderMeta = providers.find((p) => p.id === cfg.stt_provider)
  const localProviders = providers.filter((p) => !p.needs_api_key && p.id !== 'local_server')
  const onlineProviders = providers.filter((p) => p.needs_api_key || p.id === 'local_server')

  const selectProvider = (providerId: string) => {
    const nextPatch: Partial<VoiceConfigState> = { stt_provider: providerId }
    const nextOnlineModels = ONLINE_STT_MODELS[providerId]
    if (nextOnlineModels && !nextOnlineModels.some((m) => m.id === cfg.stt_model)) {
      nextPatch.stt_model = nextOnlineModels[0].id
    }
    void patch(nextPatch)
  }

  const renderProviderButton = (p: VoiceProviderInfo) => {
    const active = cfg.stt_provider === p.id
    const keyMeta = CLOUD_KEY_META[p.id]
    const hasKey = keyMeta ? keys[keyMeta.savedKey] : false
    return (
      <button
        key={p.id}
        type="button"
        data-stt-provider={p.id}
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
    <div className="flex flex-col gap-4" data-slot="stt-settings-panel">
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
            <Mic className="size-4 text-[var(--accent)]" />
            <h2 className="text-[14px] font-semibold text-[var(--fg)]">Speech Recognition Engine</h2>
            {isNative && nativeStatus ? (
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                {nativeStatus.stt_loaded
                  ? 'In-Memory · Warm'
                  : nativeStatus.stt_installed
                    ? 'Ready · Idle'
                    : 'Model Not Downloaded'}
              </span>
            ) : null}
          </div>
          <div className="flex items-center gap-1.5">
            {nativeStatus?.stt_loaded ? (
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
              disabled={transcribing}
              onClick={() => void toggleMicTest()}
              className={cn(
                'inline-flex cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium transition-colors disabled:opacity-50',
                recording
                  ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)] hover:border-[var(--accent)]',
              )}
            >
              {transcribing ? (
                <Loader2 className="size-3 animate-spin" />
              ) : recording ? (
                <Square className="size-3" />
              ) : (
                <Mic className="size-3 text-[var(--accent)]" />
              )}
              <span>{transcribing ? 'Transcribing…' : recording ? 'Stop & Transcribe' : 'Test Mic'}</span>
            </button>
          </div>
        </div>

        {testResult ? (
          <div className="flex items-center justify-between gap-2 rounded-lg border border-[var(--accent)]/35 bg-[var(--surface)] px-3 py-2 text-[12px]">
            <span className="text-[var(--fg)]">{testResult.text}</span>
            <span className="shrink-0 font-mono text-[10.5px] text-[var(--accent)]">
              {testResult.ms} ms
            </span>
          </div>
        ) : null}

        {/* Built-in & Free Engines */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
            <Cpu className="size-3 text-[var(--accent)]" />
            <span>Local &amp; Free Engines</span>
          </div>
          <div className="grid grid-cols-2 gap-2">
            {localProviders.map(renderProviderButton)}
          </div>
        </div>

        {/* Online Cloud API Providers & Custom Endpoint */}
        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
            <Globe className="size-3 text-[var(--accent)]" />
            <span>Online Cloud API Providers &amp; Custom Endpoint</span>
          </div>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-5">
            {onlineProviders.map(renderProviderButton)}
          </div>
        </div>

        {activeProviderMeta ? (
          <p className="text-[11.5px] text-[var(--muted)]">
            {activeProviderMeta.description}
            {activeProviderMeta.free_tier_note ? ` · ${activeProviderMeta.free_tier_note}` : ''}
          </p>
        ) : null}

        {/* Online Model + Language + Auto-send row */}
        <div className="grid grid-cols-1 items-center gap-3 border-t border-[var(--border)]/60 pt-3 sm:grid-cols-2">
          {onlineModels.length > 0 ? (
            <div className="flex flex-col gap-1 sm:col-span-2">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">Online Model</label>
              <select
                data-slot="stt-online-model-select"
                value={selectedOnlineModel}
                onChange={(e) => void patch({ stt_model: e.target.value })}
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

          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Language</label>
            <select
              value={isNative ? 'en-US' : cfg.stt_language}
              disabled={isNative}
              onChange={(e) => void patch({ stt_language: e.target.value })}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)] disabled:opacity-65"
            >
              {isNative ? (
                <option value="en-US">English (Tiny/Base EN Candle)</option>
              ) : (
                <>
                  <option value="auto">Auto-Detect</option>
                  <option value="en-US">English (en-US)</option>
                  <option value="en-IN">Indian English (en-IN)</option>
                  <option value="ta-IN">Tamil (தமிழ் · ta-IN)</option>
                </>
              )}
            </select>
          </div>
          <label className="flex cursor-pointer items-center justify-between gap-3 rounded-lg border border-[var(--border)] bg-[var(--surface)]/55 px-3 py-2">
            <div>
              <div className="text-[12px] font-medium text-[var(--fg)]">Auto-Send After Dictation</div>
              <div className="text-[10.5px] text-[var(--muted)]">Send immediately when recording stops</div>
            </div>
            <input
              type="checkbox"
              checked={cfg.auto_send_after_dictation}
              onChange={(e) => void patch({ auto_send_after_dictation: e.target.checked })}
              className="size-4 accent-[var(--accent)]"
            />
          </label>
        </div>
      </div>

      {/* Contextual: Built-in Rust Whisper Models */}
      {isNative ? (
        <div className="z-surface-card flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-[13px] font-semibold text-[var(--fg)]">Built-in Rust STT Models (Candle)</h3>
              <p className="text-[11.5px] text-[var(--muted)]">
                4-bit Q4_0 (24 MB) &amp; 8-bit Q8_0 (42 MB) English Whisper running natively in Rust.
              </p>
            </div>
            <label className="flex items-center gap-2 text-[11.5px] text-[var(--muted)]">
              <span>RAM Unload</span>
              <select
                value={cfg.stt_idle_unload_secs ?? 300}
                onChange={(e) => void patch({ stt_idle_unload_secs: Number(e.target.value) })}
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
              const selected = cfg.active_local_stt_model === m.id
              return (
                <div
                  key={m.id}
                  className={cn(
                    'flex flex-wrap items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 transition-colors',
                    selected
                      ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_7%,var(--surface))]'
                      : 'border-[var(--border)] bg-[var(--surface)]/55',
                  )}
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
                      <>
                        {!selected ? (
                          <button
                            type="button"
                            onClick={() => void patch({ active_local_stt_model: m.id })}
                            className="cursor-pointer rounded-lg border border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)]"
                          >
                            Use
                          </button>
                        ) : (
                          <span className="rounded-lg border border-[var(--accent)]/40 px-2 py-1 font-mono text-[10.5px] text-[var(--accent)]">
                            Active
                          </span>
                        )}
                        <button
                          type="button"
                          onClick={() => void handleDelete(m.id)}
                          className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--card)] p-1.5 text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
                          title="Remove model"
                        >
                          <Trash2 className="size-3" />
                        </button>
                      </>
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
      {cfg.stt_provider === 'local_server' ? (
        <div className="z-surface-card grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Endpoint URL</label>
            <input
              type="text"
              value={cfg.stt_local_url}
              onChange={(e) => setCfg((c) => ({ ...c, stt_local_url: e.target.value }))}
              onBlur={() => void patch({ stt_local_url: cfg.stt_local_url }, true)}
              placeholder="http://127.0.0.1:8880/v1/audio/transcriptions"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Model ID</label>
            <input
              type="text"
              value={cfg.stt_model}
              onChange={(e) => setCfg((c) => ({ ...c, stt_model: e.target.value }))}
              onBlur={() => void patch({ stt_model: cfg.stt_model }, true)}
              placeholder="whisper-1"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
        </div>
      ) : null}

      {/* Contextual: Single Cloud API Key */}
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
