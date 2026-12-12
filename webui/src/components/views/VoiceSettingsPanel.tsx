import { useEffect, useRef, useState } from 'react'
import {
  Check,
  Cpu,
  Download,
  ExternalLink,
  KeyRound,
  Loader2,
  Mic,
  Play,
  RefreshCw,
  Square,
  Trash2,
  Volume2,
} from 'lucide-react'
import { api } from '@/lib/api'
import {
  DEFAULT_VOICE_CONFIG,
  publishVoiceConfig,
  synthesizeWithZenkoVoice,
  type VoiceBootstrapPayload,
  type VoiceConfigState,
  type VoiceEdgeVoiceInfo,
  type VoiceLocalEngineStatus,
  type VoiceLocalModelInfo,
  type VoiceProviderInfo,
} from '@/lib/voice'
import { cn } from '@/lib/utils'

function formatModelBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return ''
  const mb = bytes / (1024 * 1024)
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`
}

export function VoiceSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [ttsProviders, setTtsProviders] = useState<VoiceProviderInfo[]>([])
  const [sttProviders, setSttProviders] = useState<VoiceProviderInfo[]>([])
  const [edgeVoices, setEdgeVoices] = useState<VoiceEdgeVoiceInfo[]>([])
  const [kokoroVoices, setKokoroVoices] = useState<VoiceEdgeVoiceInfo[]>([])
  const [localModels, setLocalModels] = useState<VoiceLocalModelInfo[]>([])
  const [localEngine, setLocalEngine] = useState<VoiceLocalEngineStatus | null>(null)
  const [engineBusy, setEngineBusy] = useState<'start' | 'stop' | 'unload' | 'probe' | null>(null)
  const [modelsDir, setModelsDir] = useState('')
  const [keys, setKeys] = useState({
    groq: false,
    sarvam: false,
    deepgram: false,
    openai: false,
    custom: false,
  })
  const [groqKey, setGroqKey] = useState('')
  const [sarvamKey, setSarvamKey] = useState('')
  const [deepgramKey, setDeepgramKey] = useState('')
  const [customKey, setCustomKey] = useState('')
  const [saving, setSaving] = useState(false)
  const [testingLang, setTestingLang] = useState<'en' | 'ta' | null>(null)
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const audioRef = useRef<HTMLAudioElement | null>(null)

  const probeLocalEngine = async (quiet = true) => {
    if (!quiet) setEngineBusy('probe')
    try {
      const st = await api<VoiceLocalEngineStatus>('/api/voice/local/status')
      setLocalEngine(st)
    } catch {
      // ignore probe hiccup
    } finally {
      if (!quiet) setEngineBusy(null)
    }
  }

  const controlLocalEngine = async (action: 'start' | 'stop' | 'unload') => {
    setEngineBusy(action)
    try {
      const res = await api<{ ok?: boolean; status?: VoiceLocalEngineStatus; error?: string }>(
        '/api/voice/local/control',
        { method: 'POST', body: JSON.stringify({ action }) },
      )
      if (res.status) setLocalEngine(res.status)
      else await probeLocalEngine(true)
      const msg =
        action === 'start'
          ? 'Local CPU voice engine started'
          : action === 'stop'
            ? 'Local CPU voice engine stopped'
            : 'Unloaded local voice model weights from RAM'
      toast(msg, 'success')
    } catch (e: any) {
      toast(e?.message || `Failed to ${action} local voice engine`, 'error')
    } finally {
      setEngineBusy(null)
    }
  }

  const refresh = async () => {
    try {
      const res = await api<VoiceBootstrapPayload>('/api/voice/config')
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (Array.isArray(res.tts_providers)) setTtsProviders(res.tts_providers)
      if (Array.isArray(res.stt_providers)) setSttProviders(res.stt_providers)
      if (Array.isArray(res.edge_voices)) setEdgeVoices(res.edge_voices)
      if (Array.isArray(res.kokoro_voices)) setKokoroVoices(res.kokoro_voices)
      if (Array.isArray(res.local_models)) setLocalModels(res.local_models)
      if (res.models_dir) setModelsDir(res.models_dir)
      if (res.keys) setKeys(res.keys)
    } catch {
      // ignore initial load hiccup
    }
    void probeLocalEngine(true)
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

  const patchVoice = async (
    patch: Partial<VoiceConfigState> & {
      groq_api_key?: string
      sarvam_api_key?: string
      deepgram_api_key?: string
      custom_api_key?: string
    },
    quiet = false,
  ) => {
    setSaving(true)
    try {
      const res = await api<{ ok: boolean; config: VoiceConfigState; keys?: typeof keys }>(
        '/api/voice/config',
        {
          method: 'PATCH',
          body: JSON.stringify(patch),
        },
      )
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (res.keys) setKeys(res.keys)
      if (!quiet) toast('Voice settings saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save voice settings', 'error')
    } finally {
      setSaving(false)
    }
  }

  const handleTestSpeak = async (lang: 'en' | 'ta') => {
    setTestingLang(lang)
    const sampleText =
      lang === 'ta'
        ? 'வணக்கம்! ஜென்கோ தமிழ் குரல் சோதனை வெற்றிகரமாக இயங்குகிறது.'
        : 'Hello! Zenko voice synthesis is active and ready for English and Tamil.'
    try {
      if (cfg.tts_provider === 'browser') {
        if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
          window.speechSynthesis.cancel()
          const u = new SpeechSynthesisUtterance(sampleText)
          u.lang = lang === 'ta' ? 'ta-IN' : 'en-US'
          u.rate = cfg.tts_rate || 1.0
          window.speechSynthesis.speak(u)
          toast(`Playing via Browser Web Speech (${lang.toUpperCase()})`, 'info')
        } else {
          toast('Browser SpeechSynthesis not supported here', 'error')
        }
        return
      }
      const url = await synthesizeWithZenkoVoice(sampleText, {
        provider: cfg.tts_provider,
        rate: cfg.tts_rate,
      })
      if (audioRef.current) {
        audioRef.current.pause()
      }
      const el = new Audio(url)
      audioRef.current = el
      el.onended = () => URL.revokeObjectURL(url)
      await el.play()
      toast(`Playing ${lang === 'ta' ? 'Tamil' : 'English'} via ${cfg.tts_provider}`, 'success')
    } catch (e: any) {
      toast(e?.message || 'Voice test failed', 'error')
    } finally {
      setTestingLang(null)
    }
  }

  const handleDownloadModel = async (id: string) => {
    setDownloadingId(id)
    try {
      const res = await api<{ ok: boolean; local_models?: VoiceLocalModelInfo[]; size_bytes?: number }>(
        `/api/voice/models/${encodeURIComponent(id)}/download`,
        { method: 'POST' },
      )
      if (Array.isArray(res.local_models)) setLocalModels(res.local_models)
      toast(
        `Downloaded ${id}${res.size_bytes ? ` (${formatModelBytes(res.size_bytes)})` : ''}`,
        'success',
      )
    } catch (e: any) {
      toast(e?.message || `Failed to download ${id}`, 'error')
    } finally {
      setDownloadingId(null)
    }
  }

  const handleDeleteModel = async (id: string) => {
    try {
      const res = await api<{ ok: boolean; local_models?: VoiceLocalModelInfo[] }>(
        `/api/voice/models/${encodeURIComponent(id)}`,
        { method: 'DELETE' },
      )
      if (Array.isArray(res.local_models)) setLocalModels(res.local_models)
      toast(`Removed local model ${id}`, 'info')
    } catch (e: any) {
      toast(e?.message || `Failed to remove ${id}`, 'error')
    }
  }

  const isLocalTts = cfg.tts_provider === 'local_server'
  const enVoices = isLocalTts && kokoroVoices.length > 0
    ? kokoroVoices
    : edgeVoices.filter((v) => v.lang === 'en')
  const taVoices = edgeVoices.filter((v) => v.lang === 'ta')
  const localHealth = localEngine?.health
  const localActiveBoth = cfg.tts_provider === 'local_server' && cfg.stt_provider === 'local_server'

  return (
    <div className="flex flex-col gap-5">
      {/* 0. Local CPU Voice Engine (Kokoro EN + MMS Tamil + Faster-Whisper + Ada Tamil 74M) */}
      <div className="z-surface-card flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="inline-flex items-center gap-2 text-[14.5px] font-semibold text-[var(--fg)]">
              <Cpu className="size-4 text-[var(--accent)]" />
              <span>Local CPU Voice Engine (Offline EN + தமிழ்)</span>
              <span
                className={cn(
                  'rounded-full border px-2 py-0.5 font-mono text-[10px]',
                  localEngine?.online
                    ? 'border-[var(--accent)]/50 bg-[var(--accent)]/14 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]',
                )}
              >
                {localEngine?.online
                  ? `Online · ${localHealth?.rss_mb ?? 0} MB RAM`
                  : localEngine?.engine_installed
                    ? 'Installed · Offline'
                    : 'Not Installed'}
              </span>
            </h2>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Zero-PyTorch ONNX + CTranslate2 server on{' '}
              <code className="font-mono text-[11px] text-[var(--fg)]">
                {localEngine?.base_url || 'http://127.0.0.1:8880'}
              </code>{' '}
              with automatic idle model unloading and mixed English/Tamil routing.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {!localActiveBoth && localEngine?.online ? (
              <button
                type="button"
                disabled={saving}
                onClick={() =>
                  void patchVoice({
                    tts_provider: 'local_server',
                    stt_provider: 'local_server',
                    tts_voice_en: cfg.tts_voice_en.startsWith('af_') || cfg.tts_voice_en.startsWith('am_') || cfg.tts_voice_en.startsWith('bf_') || cfg.tts_voice_en.startsWith('bm_')
                      ? cfg.tts_voice_en
                      : 'af_heart',
                    tts_local_url: `${localEngine.base_url}/v1/audio/speech`,
                    stt_local_url: `${localEngine.base_url}/v1/audio/transcriptions`,
                  })
                }
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 py-1 text-[11.5px] font-medium text-[var(--primary-fg)] hover:opacity-90 disabled:opacity-50"
              >
                <Check className="size-3" />
                <span>Use Local TTS + STT</span>
              </button>
            ) : null}
            {localEngine?.online ? (
              <>
                <button
                  type="button"
                  disabled={engineBusy !== null}
                  onClick={() => void controlLocalEngine('unload')}
                  className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60 disabled:opacity-50"
                >
                  {engineBusy === 'unload' ? <Loader2 className="size-3 animate-spin" /> : null}
                  <span>Unload RAM</span>
                </button>
                <button
                  type="button"
                  disabled={engineBusy !== null}
                  onClick={() => void controlLocalEngine('stop')}
                  className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60 disabled:opacity-50"
                >
                  {engineBusy === 'stop' ? (
                    <Loader2 className="size-3 animate-spin" />
                  ) : (
                    <Square className="size-3" />
                  )}
                  <span>Stop</span>
                </button>
              </>
            ) : (
              <button
                type="button"
                disabled={engineBusy !== null || !localEngine?.engine_installed}
                onClick={() => void controlLocalEngine('start')}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] px-2.5 py-1 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-45"
              >
                {engineBusy === 'start' ? (
                  <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
                ) : (
                  <Play className="size-3 text-[var(--accent)]" />
                )}
                <span>Start Engine</span>
              </button>
            )}
            <button
              type="button"
              disabled={engineBusy !== null}
              onClick={() => void probeLocalEngine(false)}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11.5px] text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
            >
              <RefreshCw className={cn('size-3', engineBusy === 'probe' && 'animate-spin')} />
            </button>
          </div>
        </div>

        {localHealth?.installed ? (
          <div className="flex flex-wrap items-center gap-2 text-[11px]">
            {[
              { key: 'tts_en', label: 'EN TTS · Kokoro-82M', ok: !!localHealth.installed.tts_en },
              { key: 'tts_ta', label: 'தமிழ் TTS · MMS VITS', ok: !!localHealth.installed.tts_ta },
              { key: 'stt_en', label: 'EN/Auto STT · Whisper Small', ok: !!localHealth.installed.stt_en },
              { key: 'stt_ta', label: 'தமிழ் STT · Ada 74M', ok: !!localHealth.installed.stt_ta },
            ].map((cap) => {
              const loaded = (localHealth.loaded || []).includes(cap.key)
              return (
                <span
                  key={cap.key}
                  className={cn(
                    'inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-mono text-[10.5px]',
                    cap.ok
                      ? 'border-[var(--accent)]/40 bg-[var(--accent)]/10 text-[var(--fg)]'
                      : 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]',
                  )}
                >
                  {cap.ok ? <Check className="size-2.5 text-[var(--accent)]" /> : null}
                  <span>{cap.label}</span>
                  {loaded ? <span className="text-[var(--accent)]">· warm</span> : null}
                </span>
              )
            })}
          </div>
        ) : null}
      </div>

      {/* 1. Text-to-Speech (Read Aloud) */}
      <div className="z-surface-card flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="inline-flex items-center gap-2 text-[14.5px] font-semibold text-[var(--fg)]">
              <Volume2 className="size-4 text-[var(--accent)]" />
              <span>Text-to-Speech (Read Aloud)</span>
            </h2>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Powers the Read Aloud button on every assistant message with automatic English &amp; Tamil
              (<span className="font-mono">தமிழ்</span>) script detection.
            </p>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={testingLang !== null}
              onClick={() => void handleTestSpeak('en')}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60 disabled:opacity-50"
            >
              {testingLang === 'en' ? (
                <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
              ) : (
                <Play className="size-3 text-[var(--accent)]" />
              )}
              <span>Test EN</span>
            </button>
            <button
              type="button"
              disabled={testingLang !== null}
              onClick={() => void handleTestSpeak('ta')}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60 disabled:opacity-50"
            >
              {testingLang === 'ta' ? (
                <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
              ) : (
                <Play className="size-3 text-[var(--accent)]" />
              )}
              <span>Test தமிழ்</span>
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
          {ttsProviders.map((p) => {
            const active = cfg.tts_provider === p.id
            return (
              <button
                key={p.id}
                type="button"
                disabled={saving}
                onClick={() => void patchVoice({ tts_provider: p.id })}
                className={cn(
                  'flex cursor-pointer flex-col items-start gap-1 rounded-xl border p-3 text-left transition-all',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                    : 'border-[var(--border)] bg-[var(--surface)]/65 hover:border-[var(--border-strong)]',
                )}
              >
                <div className="flex w-full items-center justify-between gap-2">
                  <span className="text-[12.5px] font-semibold text-[var(--fg)]">{p.label}</span>
                  {active ? <Check className="size-3.5 shrink-0 text-[var(--accent)]" /> : null}
                </div>
                <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                  {p.badge}
                </span>
                <p className="mt-0.5 text-[11px] leading-relaxed text-[var(--muted)]">
                  {p.description}
                </p>
              </button>
            )
          })}
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">
              {isLocalTts ? 'English Local Voice (Kokoro-82M)' : 'English Neural Voice'}
            </label>
            <select
              value={
                enVoices.some((v) => v.id === cfg.tts_voice_en)
                  ? cfg.tts_voice_en
                  : enVoices[0]?.id || cfg.tts_voice_en
              }
              onChange={(e) => void patchVoice({ tts_voice_en: e.target.value })}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            >
              {enVoices.map((v) => (
                <option key={v.id} value={v.id}>
                  {v.label} ({v.gender})
                </option>
              ))}
            </select>
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">
              Tamil Voice (தமிழ்)
            </label>
            <select
              value={cfg.tts_voice_ta}
              onChange={(e) => void patchVoice({ tts_voice_ta: e.target.value })}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            >
              {taVoices.map((v) => (
                <option key={v.id} value={v.id}>
                  {v.label} ({v.gender})
                </option>
              ))}
            </select>
          </div>
          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between text-[11.5px]">
              <span className="font-medium text-[var(--fg)]">Speaking Rate</span>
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
                void patchVoice({ tts_rate: Number((e.target as HTMLInputElement).value) })
              }
              className="mt-1.5 w-full accent-[var(--accent)]"
            />
          </div>
        </div>

        <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-[var(--border)] bg-[var(--surface)]/60 px-3.5 py-2.5">
          <div>
            <div className="text-[12.5px] font-medium text-[var(--fg)]">
              Auto-Route Tamil Script (தமிழ் → Tamil Voice)
            </div>
            <div className="text-[11px] text-[var(--muted)]">
              Detects Tamil Unicode characters in agent replies and automatically speaks them using your
              Tamil neural voice while speaking English replies with your English voice.
            </div>
          </div>
          <input
            type="checkbox"
            checked={cfg.tts_auto_detect_tamil}
            onChange={(e) => void patchVoice({ tts_auto_detect_tamil: e.target.checked })}
            className="size-4 accent-[var(--accent)]"
          />
        </label>

        {cfg.tts_provider === 'local_server' ? (
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">
                Local TTS Endpoint (OpenAI `/v1/audio/speech`)
              </label>
              <input
                type="text"
                value={cfg.tts_local_url}
                onChange={(e) => setCfg((c) => ({ ...c, tts_local_url: e.target.value }))}
                onBlur={() => void patchVoice({ tts_local_url: cfg.tts_local_url }, true)}
                placeholder="http://127.0.0.1:8880/v1/audio/speech"
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              />
            </div>
            <div className="flex flex-col gap-1">
              <label className="text-[11.5px] font-medium text-[var(--fg)]">Local TTS Model ID</label>
              <input
                type="text"
                value={cfg.tts_model}
                onChange={(e) => setCfg((c) => ({ ...c, tts_model: e.target.value }))}
                onBlur={() => void patchVoice({ tts_model: cfg.tts_model }, true)}
                placeholder="kokoro"
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              />
            </div>
          </div>
        ) : null}
      </div>

      {/* 2. Speech-to-Text (Chat Input Mic Dictation) */}
      <div className="z-surface-card flex flex-col gap-4">
        <div>
          <h2 className="inline-flex items-center gap-2 text-[14.5px] font-semibold text-[var(--fg)]">
            <Mic className="size-4 text-[var(--accent)]" />
            <span>Speech-to-Text (Chat Input Mic)</span>
          </h2>
          <p className="mt-0.5 text-[12px] text-[var(--muted)]">
            Dictate English, Tamil, or Tanglish prompts straight into the Chat Composer using free cloud
            APIs, live browser recognition, or a local CPU model server.
          </p>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
          {sttProviders.map((p) => {
            const active = cfg.stt_provider === p.id
            return (
              <button
                key={p.id}
                type="button"
                disabled={saving}
                onClick={() => void patchVoice({ stt_provider: p.id })}
                className={cn(
                  'flex cursor-pointer flex-col items-start gap-1 rounded-xl border p-3 text-left transition-all',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                    : 'border-[var(--border)] bg-[var(--surface)]/65 hover:border-[var(--border-strong)]',
                )}
              >
                <div className="flex w-full items-center justify-between gap-2">
                  <span className="text-[12.5px] font-semibold text-[var(--fg)]">{p.label}</span>
                  {active ? <Check className="size-3.5 shrink-0 text-[var(--accent)]" /> : null}
                </div>
                <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                  {p.badge}
                </span>
                <p className="mt-0.5 text-[11px] leading-relaxed text-[var(--muted)]">
                  {p.description}
                </p>
              </button>
            )
          })}
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">Dictation Language</label>
            <select
              value={cfg.stt_language}
              onChange={(e) => void patchVoice({ stt_language: e.target.value })}
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            >
              <option value="auto">Auto-Detect (English + Tamil + Tanglish)</option>
              <option value="en-IN">Indian English (en-IN)</option>
              <option value="en-US">English (en-US)</option>
              <option value="ta-IN">Tamil (தமிழ் · ta-IN)</option>
            </select>
          </div>
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">STT Model</label>
            <input
              type="text"
              value={cfg.stt_model}
              onChange={(e) => setCfg((c) => ({ ...c, stt_model: e.target.value }))}
              onBlur={() => void patchVoice({ stt_model: cfg.stt_model }, true)}
              placeholder="whisper-large-v3-turbo"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
        </div>

        {cfg.stt_provider === 'local_server' ? (
          <div className="flex flex-col gap-1">
            <label className="text-[11.5px] font-medium text-[var(--fg)]">
              Local STT Endpoint (OpenAI `/v1/audio/transcriptions`)
            </label>
            <input
              type="text"
              value={cfg.stt_local_url}
              onChange={(e) => setCfg((c) => ({ ...c, stt_local_url: e.target.value }))}
              onBlur={() => void patchVoice({ stt_local_url: cfg.stt_local_url }, true)}
              placeholder="http://127.0.0.1:8880/v1/audio/transcriptions"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            />
          </div>
        ) : null}

        <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-[var(--border)] bg-[var(--surface)]/60 px-3.5 py-2.5">
          <div>
            <div className="text-[12.5px] font-medium text-[var(--fg)]">
              Auto-Send Prompt After Dictation
            </div>
            <div className="text-[11px] text-[var(--muted)]">
              Leave OFF to review or edit dictated text before sending; turn ON for hands-free voice chat.
            </div>
          </div>
          <input
            type="checkbox"
            checked={cfg.auto_send_after_dictation}
            onChange={(e) => void patchVoice({ auto_send_after_dictation: e.target.checked })}
            className="size-4 accent-[var(--accent)]"
          />
        </label>
      </div>

      {/* 3. Encrypted Voice API Keys (ChaCha20-Poly1305 Vault) */}
      <div className="z-surface-card flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="inline-flex items-center gap-2 text-[14.5px] font-semibold text-[var(--fg)]">
              <KeyRound className="size-4 text-[var(--accent)]" />
              <span>Voice Provider API Keys (Encrypted Vault)</span>
            </h2>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Only required if you select Groq Whisper, Sarvam AI, or Deepgram. Edge TTS and Browser
              dictation require zero keys.
            </p>
          </div>
          <button
            type="button"
            disabled={saving || (!groqKey && !sarvamKey && !deepgramKey && !customKey)}
            onClick={async () => {
              await patchVoice({
                ...(groqKey.trim() ? { groq_api_key: groqKey.trim() } : {}),
                ...(sarvamKey.trim() ? { sarvam_api_key: sarvamKey.trim() } : {}),
                ...(deepgramKey.trim() ? { deepgram_api_key: deepgramKey.trim() } : {}),
                ...(customKey.trim() ? { custom_api_key: customKey.trim() } : {}),
              })
              setGroqKey('')
              setSarvamKey('')
              setDeepgramKey('')
              setCustomKey('')
            }}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45"
          >
            <span>Save Keys to Vault</span>
          </button>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {[
            {
              label: 'Groq API Key (Free Whisper Turbo)',
              saved: keys.groq,
              value: groqKey,
              onChange: setGroqKey,
              placeholder: 'gsk_...',
            },
            {
              label: 'Sarvam AI Key (Best Tamil / Tanglish)',
              saved: keys.sarvam,
              value: sarvamKey,
              onChange: setSarvamKey,
              placeholder: 'sk_...',
            },
            {
              label: 'Deepgram API Key ($200 Free Credits)',
              saved: keys.deepgram,
              value: deepgramKey,
              onChange: setDeepgramKey,
              placeholder: 'Token...',
            },
            {
              label: 'Local / Custom Voice Server Key (optional)',
              saved: keys.custom,
              value: customKey,
              onChange: setCustomKey,
              placeholder: 'Optional bearer token',
            },
          ].map((item) => (
            <div key={item.label} className="flex flex-col gap-1">
              <div className="flex items-center justify-between gap-2 text-[11.5px]">
                <span className="font-medium text-[var(--fg)]">{item.label}</span>
                {item.saved ? (
                  <span className="rounded-full border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-2 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                    Saved in Vault
                  </span>
                ) : null}
              </div>
              <input
                type="password"
                value={item.value}
                onChange={(e) => item.onChange(e.target.value)}
                placeholder={item.saved ? '•••••••• (enter new key to replace)' : item.placeholder}
                className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
              />
            </div>
          ))}
        </div>
      </div>

      {/* 4. Curated Local Small CPU Models (Hugging Face Download Manager) */}
      <div className="z-surface-card flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
              Recommended Local Small Models (CPU / Low-RAM)
            </h2>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Curated small ONNX / GGML / INT8 English &amp; Tamil models tuned for CPU-only laptops
              (&lt;500 MB RAM). Downloads save under{' '}
              <code className="font-mono text-[11px] text-[var(--fg)]">
                {modelsDir || '~/.zenko/models/voice'}
              </code>
              .
            </p>
          </div>
          <button
            type="button"
            onClick={() => void refresh()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60"
          >
            <RefreshCw className="size-3.5" />
            <span>Scan Disk</span>
          </button>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {localModels.map((m) => {
            const busy = downloadingId === m.id
            return (
              <div
                key={m.id}
                className="flex flex-col justify-between gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/70 p-3.5"
              >
                <div className="flex flex-col gap-1.5">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-[var(--accent)]">
                          {m.kind}
                        </span>
                        <span className="text-[13px] font-semibold text-[var(--fg)]">{m.label}</span>
                      </div>
                      <div className="mt-0.5 font-mono text-[10.5px] text-[var(--muted)]">
                        {m.repo_id} · {m.size_label} · {m.ram_label}
                      </div>
                    </div>
                    {m.installed ? (
                      <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--accent)]/45 bg-[var(--accent)]/12 px-2 py-0.5 font-mono text-[10px] text-[var(--accent)]">
                        <Check className="size-2.5" />
                        Installed {formatModelBytes(m.size_on_disk_bytes)}
                      </span>
                    ) : null}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="rounded-full border border-[var(--border)] px-2 py-0.5 font-mono text-[10px] text-[var(--fg)]">
                      {m.languages}
                    </span>
                    <span className="rounded-full border border-[var(--accent)]/35 bg-[var(--accent)]/10 px-2 py-0.5 font-mono text-[10px] text-[var(--accent)]">
                      {m.recommended_badge}
                    </span>
                  </div>
                  <p className="text-[11.5px] leading-relaxed text-[var(--muted)]">{m.notes}</p>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border)]/70 pt-2">
                  <a
                    href={m.hf_url}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--muted)] hover:text-[var(--accent)]"
                  >
                    <ExternalLink className="size-3" />
                    <span>Hugging Face</span>
                  </a>
                  <div className="flex items-center gap-1.5">
                    {m.installed ? (
                      <button
                        type="button"
                        onClick={() => void handleDeleteModel(m.id)}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
                      >
                        <Trash2 className="size-3" />
                        <span>Remove</span>
                      </button>
                    ) : m.can_direct_download ? (
                      <button
                        type="button"
                        disabled={downloadingId !== null}
                        onClick={() => void handleDownloadModel(m.id)}
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)] disabled:opacity-50"
                      >
                        {busy ? (
                          <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
                        ) : (
                          <Download className="size-3 text-[var(--accent)]" />
                        )}
                        <span>{busy ? 'Downloading…' : 'Download to Zenko'}</span>
                      </button>
                    ) : (
                      <a
                        href={m.hf_url}
                        target="_blank"
                        rel="noreferrer"
                        className="inline-flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] text-[var(--fg)] hover:border-[var(--accent)]/60"
                      >
                        <ExternalLink className="size-3 text-[var(--accent)]" />
                        <span>Open HF Repo</span>
                      </a>
                    )}
                  </div>
                </div>
              </div>
            )
          })}
        </div>
      </div>
    </div>
  )
}
