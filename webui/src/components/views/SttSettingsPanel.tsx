import { useEffect, useRef, useState } from 'react'
import {
  Download,
  ExternalLink,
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
  DEFAULT_VOICE_INPUT_MODES,
  ONLINE_STT_MODELS,
  VOICE_RAM_POLICY_OPTIONS,
  createPcmWavRecorder,
  formatVoiceBytes,
  normalizeVoiceInputMode,
  publishVoiceConfig,
  transcribeAudioBlob,
  type PcmWavRecorder,
  type VoiceBootstrapPayload,
  type VoiceConfigState,
  type VoiceInputMode,
  type VoiceInputModeDescriptor,
  type VoiceLocalModelInfo,
  type VoiceNativeStatus,
  type VoiceProviderInfo,
} from '@/lib/voice'
import { cn } from '@/lib/utils'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import {
  SettingsBadge,
  SettingsField,
  SettingsGroup,
  SettingsPanel,
  SettingsToggleRow,
} from './settingsPrimitives'
import {
  VoiceApiCredentialsGroup,
  VoiceProviderSelector,
  type VoiceCloudKeyDescriptor,
  type VoiceKeyField,
  type VoiceKeySlot,
} from './VoiceSettingsShared'

const STT_CLOUD_KEY_DESCRIPTORS: readonly VoiceCloudKeyDescriptor[] = [
  {
    providerId: 'groq',
    slot: 'groq',
    field: 'groq_api_key',
    label: 'Groq Whisper',
    placeholder: 'gsk_…',
    sharedWithLlm: true,
  },
  {
    providerId: 'openai',
    slot: 'openai',
    field: 'openai_api_key',
    label: 'OpenAI Whisper',
    placeholder: 'sk-…',
    sharedWithLlm: true,
  },
  {
    providerId: 'deepgram',
    slot: 'deepgram',
    field: 'deepgram_api_key',
    label: 'Deepgram Nova-3',
    placeholder: 'Token…',
  },
  {
    providerId: 'sarvam',
    slot: 'sarvam',
    field: 'sarvam_api_key',
    label: 'Sarvam Saarika',
    placeholder: 'sk_…',
  },
  {
    providerId: 'local_server',
    slot: 'custom',
    field: 'custom_api_key',
    label: 'Custom Endpoint Bearer',
    placeholder: 'Optional bearer token',
  },
]

const STT_KEY_SLOT_BY_PROVIDER: Readonly<Record<string, VoiceKeySlot>> = {
  groq: 'groq',
  openai: 'openai',
  deepgram: 'deepgram',
  sarvam: 'sarvam',
  local_server: 'custom',
}

const STT_LANGUAGE_OPTIONS: ReadonlyArray<{ value: string; label: string; hint?: string }> = [
  { value: 'auto', label: 'Auto-detect', hint: 'Automatic language identification' },
  { value: 'en-US', label: 'English (US)', hint: 'en-US' },
  { value: 'en-IN', label: 'Indian English', hint: 'en-IN' },
  { value: 'ta-IN', label: 'Tamil (தமிழ்)', hint: 'ta-IN' },
]

export function SttSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [providers, setProviders] = useState<VoiceProviderInfo[]>(DEFAULT_STT_PROVIDERS)
  const [inputModes, setInputModes] = useState<VoiceInputModeDescriptor[]>(DEFAULT_VOICE_INPUT_MODES)
  const [models, setModels] = useState<VoiceLocalModelInfo[]>(() =>
    DEFAULT_LOCAL_VOICE_MODELS.filter((m) => m.kind === 'stt'),
  )
  const [turnModels, setTurnModels] = useState<VoiceLocalModelInfo[]>(() =>
    DEFAULT_LOCAL_VOICE_MODELS.filter((m) => m.kind === 'turn_detection'),
  )
  const [nativeStatus, setNativeStatus] = useState<VoiceNativeStatus | null>(null)
  const [keys, setKeys] = useState<Record<VoiceKeySlot, boolean>>({
    groq: false,
    gemini: false,
    cartesia: false,
    elevenlabs: false,
    sarvam: false,
    deepgram: false,
    openai: false,
    custom: false,
  })
  const [keyPreviews, setKeyPreviews] = useState<Partial<Record<VoiceKeySlot, string>>>({})
  const [loadError, setLoadError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const [unloading, setUnloading] = useState(false)
  const [recording, setRecording] = useState(false)
  const [transcribing, setTranscribing] = useState(false)
  const [testResult, setTestResult] = useState<{ text: string; ms: number } | null>(null)
  const recorderRef = useRef<PcmWavRecorder | null>(null)
  const streamRef = useRef<MediaStream | null>(null)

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
      if (Array.isArray(res.input_modes) && res.input_modes.length > 0) {
        setInputModes(res.input_modes)
      }
      if (Array.isArray(res.local_models) && res.local_models.length > 0) {
        setModels(res.local_models.filter((m) => m.kind === 'stt'))
        setTurnModels(res.local_models.filter((m) => m.kind === 'turn_detection'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      if (res.keys) setKeys(res.keys)
      if (res.key_previews) setKeyPreviews(res.key_previews)
    } catch (e: any) {
      setLoadError(e?.message || 'Offline catalog')
    }
  }

  useEffect(() => {
    void refresh()
    return () => {
      recorderRef.current?.dispose()
      recorderRef.current = null
      streamRef.current?.getTracks().forEach((t) => t.stop())
      streamRef.current = null
    }
  }, [])

  const patch = async (
    body: Partial<VoiceConfigState> & {
      groq_api_key?: string
      openai_api_key?: string
      sarvam_api_key?: string
      deepgram_api_key?: string
      custom_api_key?: string
      clear_key_slot?: VoiceKeySlot
    },
    quiet = false,
  ) => {
    setSaving(true)
    try {
      const res = await api<{
        ok: boolean
        config: VoiceConfigState
        native_status?: VoiceNativeStatus
        keys?: Record<VoiceKeySlot, boolean>
        key_previews?: Partial<Record<VoiceKeySlot, string>>
      }>('/api/voice/config', { method: 'PATCH', body: JSON.stringify(body) })
      if (res.config) {
        setCfg(res.config)
        publishVoiceConfig(res.config)
      }
      if (res.native_status) setNativeStatus(res.native_status)
      if (res.keys) setKeys(res.keys)
      if (res.key_previews) setKeyPreviews(res.key_previews)
      if (!quiet) toast('Saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Save failed', 'error')
    } finally {
      setSaving(false)
    }
  }

  const toggleMicTest = async () => {
    if (recording && recorderRef.current) {
      const rec = recorderRef.current
      recorderRef.current = null
      const blob = rec.stop()
      streamRef.current?.getTracks().forEach((t) => t.stop())
      streamRef.current = null
      setRecording(false)
      if (blob.size <= 44) {
        toast('No audio captured', 'info')
        return
      }
      setTranscribing(true)
      try {
        const out = await transcribeAudioBlob(blob, {
          provider: cfg.stt_provider === 'browser' ? 'native_rust' : cfg.stt_provider,
          modelId:
            cfg.stt_provider === 'native_rust' || cfg.stt_provider === 'browser'
              ? cfg.active_local_stt_model
              : undefined,
          language: cfg.stt_language,
        })
        setTestResult({ text: out.text || '(silence)', ms: out.latency_ms })
        void refresh()
      } catch (e: any) {
        toast(e?.message || 'Transcription failed', 'error')
      } finally {
        setTranscribing(false)
      }
      return
    }
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      toast('Microphone unavailable', 'error')
      return
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      streamRef.current = stream
      const rec = await createPcmWavRecorder(stream)
      recorderRef.current = rec
      setTestResult(null)
      setRecording(true)
    } catch (e: any) {
      streamRef.current?.getTracks().forEach((t) => t.stop())
      streamRef.current = null
      toast(e?.message || 'Mic permission denied', 'error')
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
        setTurnModels(res.local_models.filter((m) => m.kind === 'turn_detection'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      const isTurnDetector = turnModels.some((m) => m.id === id)
      if (!isTurnDetector) {
        await patch({ stt_provider: 'native_rust', active_local_stt_model: id }, true)
      }
      toast(
        `Downloaded ${id}${res.size_bytes ? ` (${formatVoiceBytes(res.size_bytes)})` : ''}`,
        'success',
      )
    } catch (e: any) {
      toast(e?.message || 'Download failed', 'error')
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
        setTurnModels(res.local_models.filter((m) => m.kind === 'turn_detection'))
      }
      if (res.native_status) setNativeStatus(res.native_status)
      toast(`Removed ${id}`, 'info')
    } catch (e: any) {
      toast(e?.message || 'Remove failed', 'error')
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
      toast('Unloaded from RAM', 'info')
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

  const selectProvider = (providerId: string) => {
    const nextPatch: Partial<VoiceConfigState> = { stt_provider: providerId }
    const nextOnlineModels = ONLINE_STT_MODELS[providerId]
    if (nextOnlineModels && !nextOnlineModels.some((m) => m.id === cfg.stt_model)) {
      nextPatch.stt_model = nextOnlineModels[0].id
    }
    void patch(nextPatch)
  }

  return (
    <div className="flex flex-col gap-6" data-slot="stt-settings-panel">
      {loadError ? (
        <div className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2 text-[12px]">
          <span className="text-[var(--muted)]">{loadError}</span>
          <button type="button" onClick={() => void refresh()} className="z-btn z-btn-secondary z-btn-sm">
            <RefreshCw size={11.5} /> Retry
          </button>
        </div>
      ) : null}

      <SettingsGroup
        title="Provider"
        action={
          <>
            {isNative && nativeStatus ? (
              <SettingsBadge
                label={
                  nativeStatus.stt_loaded
                    ? 'Warm'
                    : nativeStatus.stt_installed
                      ? 'Ready'
                      : 'Not downloaded'
                }
                tone={nativeStatus.stt_loaded ? 'accent' : 'neutral'}
              />
            ) : null}
            {nativeStatus?.stt_loaded ? (
              <button
                type="button"
                disabled={unloading}
                onClick={() => void handleUnload()}
                className="z-btn z-btn-ghost z-btn-sm"
              >
                {unloading ? 'Unloading…' : 'Unload'}
              </button>
            ) : null}
            <button
              type="button"
              disabled={transcribing}
              onClick={() => void toggleMicTest()}
              className={cn(
                'z-btn z-btn-sm',
                recording ? 'z-btn-primary' : 'z-btn-secondary',
              )}
            >
              {transcribing ? (
                <Loader2 size={11.5} className="animate-spin" />
              ) : recording ? (
                <Square size={11.5} />
              ) : (
                <Mic size={11.5} />
              )}
              <span>{transcribing ? 'Transcribing…' : recording ? 'Stop' : 'Test mic'}</span>
            </button>
          </>
        }
      >
        <div className="flex flex-col gap-2.5">
          {testResult ? (
            <div className="flex items-center justify-between gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2 text-[12px]">
              <span className="text-[var(--fg)]">{testResult.text}</span>
              <span className="shrink-0 font-mono text-[11px] tabular-nums" style={{ color: 'var(--accent)' }}>
                {testResult.ms} ms
              </span>
            </div>
          ) : null}

          <VoiceProviderSelector
            providers={providers}
            activeProviderId={cfg.stt_provider}
            keys={keys}
            keySlotByProvider={STT_KEY_SLOT_BY_PROVIDER}
            saving={saving}
            dataAttr="stt"
            onSelect={selectProvider}
          />
        </div>
      </SettingsGroup>

      <SettingsGroup title="Model & Transcription">
        <SettingsPanel>
          <div className="grid grid-cols-1 gap-3.5 p-4 sm:grid-cols-2">
            {onlineModels.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Model</span>
                <ZenkoSelect
                  ariaLabel="STT Model"
                  mono
                  value={selectedOnlineModel}
                  onChange={(next) => void patch({ stt_model: next })}
                  options={onlineModels.map((m) => ({
                    value: m.id,
                    label: m.label,
                    hint: m.hint,
                  }))}
                />
              </div>
            ) : null}

            <div className={cn('flex flex-col gap-1.5', onlineModels.length === 0 && 'sm:col-span-2')}>
              <span className="text-[12px] font-medium text-[var(--fg)]">Language</span>
              <ZenkoSelect
                ariaLabel="STT Language"
                value={isNative ? 'local-auto' : cfg.stt_language}
                disabled={isNative}
                onChange={(next) => void patch({ stt_language: next })}
                options={
                  isNative
                    ? [
                        {
                          value: 'local-auto',
                          label:
                            models.find((m) => m.id === cfg.active_local_stt_model)?.languages ||
                            'English · Tamil · Tanglish (Local)',
                          hint: cfg.active_local_stt_model,
                        },
                      ]
                    : STT_LANGUAGE_OPTIONS
                }
              />
            </div>
          </div>

          <div className="border-t border-[var(--border)] px-4 py-3.5">
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex flex-col gap-0.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Chat Input Voice Mode</span>
                <span className="text-[11px] text-[var(--muted)]">
                  Choose the single voice button shown in the chat input bar: Voice Flow dictation, hands-free Live Voice, or Voice Recorder.
                </span>
              </div>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              {inputModes.map((mode) => {
                const active = normalizeVoiceInputMode(cfg.stt_input_mode) === mode.id
                return (
                  <button
                    key={mode.id}
                    type="button"
                    disabled={saving}
                    onClick={() => void patch({ stt_input_mode: mode.id as VoiceInputMode })}
                    className={cn(
                      'flex cursor-pointer flex-col items-start gap-1 rounded-[var(--radius-sm)] border p-3 text-left transition-colors',
                      active
                        ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_8%,var(--card))]'
                        : 'border-[var(--border)] bg-[var(--surface)]/60 hover:bg-[var(--card)]',
                    )}
                  >
                    <div className="flex w-full items-center justify-between gap-2">
                      <span className="text-[12.5px] font-medium text-[var(--fg)]">{mode.label}</span>
                      <SettingsBadge label={mode.badge} tone={active ? 'accent' : 'neutral'} />
                    </div>
                    <span className="text-[11px] leading-relaxed text-[var(--muted)]">
                      {mode.description}
                    </span>
                  </button>
                )
              })}
            </div>
          </div>

          <div className="border-t border-[var(--border)]">
            <SettingsToggleRow
              title="Clean hesitation fillers (um, uh, erm)"
              hint="Deterministically strips standalone filler sounds in Voice Flow without touching real words."
              checked={cfg.stt_clean_fillers !== false}
              onToggle={() =>
                void patch({ stt_clean_fillers: !(cfg.stt_clean_fillers !== false) })
              }
            />
          </div>

          <div className="border-t border-[var(--border)]">
            <SettingsToggleRow
              title="Auto-send after dictation"
              hint="Submit the transcribed message automatically when dictation stops."
              checked={cfg.auto_send_after_dictation}
              onToggle={() =>
                void patch({ auto_send_after_dictation: !cfg.auto_send_after_dictation })
              }
            />
          </div>
        </SettingsPanel>
      </SettingsGroup>

      {isNative ? (
        <SettingsGroup
          title="Local Models (EN · Tamil · Tanglish · ONNX · GGUF)"
          action={
            <div className="w-48">
              <ZenkoSelect
                ariaLabel="RAM unload timeout"
                value={String(cfg.stt_idle_unload_secs ?? 300)}
                onChange={(val) => void patch({ stt_idle_unload_secs: Number(val) })}
                className="h-7 py-0 text-[11.5px]"
                options={VOICE_RAM_POLICY_OPTIONS.map((opt) => ({
                  value: String(opt.value),
                  label: opt.label,
                }))}
              />
            </div>
          }
        >
          <SettingsPanel>
            <div className="divide-y divide-[var(--border)]">
              {models.map((m) => {
                const busy = downloadingId === m.id
                const selected = cfg.active_local_stt_model === m.id
                return (
                  <div
                    key={m.id}
                    className={cn(
                      'flex flex-wrap items-center justify-between gap-3 px-4 py-3',
                      selected && 'bg-[color-mix(in_srgb,var(--accent)_6%,var(--card))]',
                    )}
                  >
                    <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[12.5px] font-medium text-[var(--fg)]">{m.label}</span>
                        {m.quant ? <SettingsBadge label={m.quant} tone="neutral" /> : null}
                        {m.languages ? <SettingsBadge label={m.languages} tone="neutral" /> : null}
                        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                          {m.size_label} · {m.ram_label}
                        </span>
                        {m.installed ? (
                          <SettingsBadge label={formatVoiceBytes(m.size_on_disk_bytes)} tone="accent" />
                        ) : null}
                      </div>
                      <span className="text-[11.5px] text-[var(--muted)]">{m.notes}</span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <a
                        href={m.hf_url}
                        target="_blank" rel="noopener noreferrer"
                        className="z-btn z-btn-ghost z-btn-icon h-7 w-7"
                        title="Hugging Face"
                      >
                        <ExternalLink size={12} />
                      </a>
                      {m.installed ? (
                        <>
                          {selected ? (
                            <SettingsBadge label="Active" tone="accent" />
                          ) : (
                            <button
                              type="button"
                              onClick={() => void patch({ active_local_stt_model: m.id })}
                              className="z-btn z-btn-secondary z-btn-sm"
                            >
                              Use
                            </button>
                          )}
                          <button
                            type="button"
                            onClick={() => void handleDelete(m.id)}
                            className="z-btn z-btn-ghost z-btn-icon h-7 w-7 text-[var(--muted)] hover:text-[var(--fg)]"
                            title="Remove"
                          >
                            <Trash2 size={12} />
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          disabled={downloadingId !== null}
                          onClick={() => void handleDownload(m.id)}
                          className="z-btn z-btn-primary z-btn-sm"
                        >
                          {busy ? <Loader2 size={11.5} className="animate-spin" /> : <Download size={11.5} />}
                          <span>{busy ? 'Downloading…' : 'Download'}</span>
                        </button>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>
          </SettingsPanel>
        </SettingsGroup>
      ) : null}

      {isNative && turnModels.length > 0 ? (
        <SettingsGroup title="Active Turn Detection & Barge-In (ATD-Nano)">
          <SettingsPanel>
            <div className="divide-y divide-[var(--border)]">
              {turnModels.map((m) => {
                const busy = downloadingId === m.id
                return (
                  <div
                    key={m.id}
                    className={cn(
                      'flex flex-wrap items-center justify-between gap-3 px-4 py-3',
                      m.installed && 'bg-[color-mix(in_srgb,var(--accent)_6%,var(--card))]',
                    )}
                  >
                    <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[12.5px] font-medium text-[var(--fg)]">{m.label}</span>
                        {m.quant ? <SettingsBadge label={m.quant} tone="neutral" /> : null}
                        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                          {m.size_label} · {m.ram_label}
                        </span>
                        {m.installed ? (
                          <SettingsBadge label={formatVoiceBytes(m.size_on_disk_bytes)} tone="accent" />
                        ) : null}
                      </div>
                      <span className="text-[11.5px] text-[var(--muted)]">{m.notes}</span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <a
                        href={m.hf_url}
                        target="_blank" rel="noopener noreferrer"
                        className="z-btn z-btn-ghost z-btn-icon h-7 w-7"
                        title="Hugging Face"
                      >
                        <ExternalLink size={12} />
                      </a>
                      {m.installed ? (
                        <>
                          <SettingsBadge label="Auto-Active" tone="accent" />
                          <button
                            type="button"
                            onClick={() => void handleDelete(m.id)}
                            className="z-btn z-btn-ghost z-btn-icon h-7 w-7 text-[var(--muted)] hover:text-[var(--fg)]"
                            title="Remove"
                          >
                            <Trash2 size={12} />
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          disabled={downloadingId !== null}
                          onClick={() => void handleDownload(m.id)}
                          className="z-btn z-btn-primary z-btn-sm"
                        >
                          {busy ? <Loader2 size={11.5} className="animate-spin" /> : <Download size={11.5} />}
                          <span>{busy ? 'Downloading…' : 'Download'}</span>
                        </button>
                      )}
                    </div>
                  </div>
                )
              })}
            </div>
          </SettingsPanel>
        </SettingsGroup>
      ) : null}

      {cfg.stt_provider === 'local_server' ? (
        <SettingsGroup title="Custom Server Endpoint">
          <SettingsPanel padded>
            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
              <SettingsField
                label="Endpoint URL"
                value={cfg.stt_local_url}
                onChange={(v) => setCfg((c) => ({ ...c, stt_local_url: v }))}
                onBlur={() => void patch({ stt_local_url: cfg.stt_local_url }, true)}
                placeholder="http://127.0.0.1:8880/v1/audio/transcriptions"
                mono
              />
              <SettingsField
                label="Model ID"
                value={cfg.stt_model}
                onChange={(v) => setCfg((c) => ({ ...c, stt_model: v }))}
                onBlur={() => void patch({ stt_model: cfg.stt_model }, true)}
                placeholder="whisper-1"
                mono
              />
            </div>
          </SettingsPanel>
        </SettingsGroup>
      ) : null}

      <VoiceApiCredentialsGroup
        activeProviderId={cfg.stt_provider}
        descriptors={STT_CLOUD_KEY_DESCRIPTORS}
        keys={keys}
        keyPreviews={keyPreviews}
        saving={saving}
        onSaveKey={async (field: VoiceKeyField, value: string) => {
          await patch({ [field]: value } as Record<string, string>)
        }}
        onClearKey={async (slot: VoiceKeySlot) => {
          await patch({ clear_key_slot: slot })
        }}
      />
    </div>
  )
}
