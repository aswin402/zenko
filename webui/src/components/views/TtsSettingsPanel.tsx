import { useEffect, useRef, useState } from 'react'
import {
  Check,
  Download,
  ExternalLink,
  KeyRound,
  Loader2,
  Play,
  Trash2,
  Volume2,
} from 'lucide-react'
import { api } from '@/lib/api'
import {
  DEFAULT_VOICE_CONFIG,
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

const CLOUD_KEY_META: Record<string, { field: 'sarvam_api_key' | 'deepgram_api_key' | 'custom_api_key'; savedKey: 'sarvam' | 'deepgram' | 'custom'; label: string; placeholder: string }> = {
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

export function TtsSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [providers, setProviders] = useState<VoiceProviderInfo[]>([])
  const [edgeVoices, setEdgeVoices] = useState<VoiceEdgeVoiceInfo[]>([])
  const [kokoroVoices, setKokoroVoices] = useState<VoiceEdgeVoiceInfo[]>([])
  const [models, setModels] = useState<VoiceLocalModelInfo[]>([])
  const [nativeStatus, setNativeStatus] = useState<VoiceNativeStatus | null>(null)
  const [keys, setKeys] = useState({ groq: false, sarvam: false, deepgram: false, openai: false, custom: false })
  const [apiKeyDraft, setApiKeyDraft] = useState('')
  const [saving, setSaving] = useState(false)
  const [testing, setTesting] = useState(false)
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const [unloading, setUnloading] = useState(false)
  const audioRef = useRef<HTMLAudioElement | null>(null)

  const refresh = async () => {
    try {
      const res = await api<VoiceBootstrapPayload>('/api/voice/config')
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (Array.isArray(res.tts_providers)) setProviders(res.tts_providers)
      if (Array.isArray(res.edge_voices)) setEdgeVoices(res.edge_voices)
      if (Array.isArray(res.kokoro_voices)) setKokoroVoices(res.kokoro_voices)
      if (Array.isArray(res.local_models)) setModels(res.local_models.filter((m) => m.kind === 'tts'))
      if (res.native_status) setNativeStatus(res.native_status)
      if (res.keys) setKeys(res.keys)
    } catch {
      // ignore initial load hiccup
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
  const voiceList = isKokoroVoice && kokoroVoices.length > 0
    ? kokoroVoices
    : edgeVoices.filter((v) => v.lang === 'en')
  const selectedVoice = voiceList.some((v) => v.id === cfg.tts_voice_en)
    ? cfg.tts_voice_en
    : voiceList[0]?.id || cfg.tts_voice_en
  const cloudKeyMeta = CLOUD_KEY_META[cfg.tts_provider]

  return (
    <div className="flex flex-col gap-4">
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

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
          {providers.map((p) => {
            const active = cfg.tts_provider === p.id
            return (
              <button
                key={p.id}
                type="button"
                disabled={saving}
                onClick={() => {
                  const nextVoice =
                    p.id === 'native_rust' && !cfg.tts_voice_en.startsWith('af_') && !cfg.tts_voice_en.startsWith('am_') && !cfg.tts_voice_en.startsWith('bf_') && !cfg.tts_voice_en.startsWith('bm_')
                      ? 'af_heart'
                      : undefined
                  void patch({ tts_provider: p.id, ...(nextVoice ? { tts_voice_en: nextVoice } : {}) })
                }}
                className={cn(
                  'flex cursor-pointer flex-col items-start gap-1 rounded-xl border px-3 py-2.5 text-left transition-all',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                    : 'border-[var(--border)] bg-[var(--surface)]/55 hover:border-[var(--border-strong)]',
                )}
              >
                <div className="flex w-full items-center justify-between gap-1.5">
                  <span className="truncate text-[12px] font-semibold text-[var(--fg)]">{p.label}</span>
                  {active ? <Check className="size-3 shrink-0 text-[var(--accent)]" /> : null}
                </div>
                <span className="font-mono text-[10px] text-[var(--muted)]">{p.badge}</span>
              </button>
            )
          })}
        </div>

        {/* Voice + Speed row */}
        <div className="grid grid-cols-1 gap-3 border-t border-[var(--border)]/60 pt-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">
              {isKokoroVoice ? 'Voice (Kokoro English)' : 'Voice'}
            </label>
            <select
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
                value={cfg.tts_idle_unload_secs ?? 30}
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
