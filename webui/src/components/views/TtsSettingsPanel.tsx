import { useEffect, useRef, useState } from 'react'
import {
  Download,
  ExternalLink,
  Loader2,
  Play,
  RefreshCw,
  Trash2,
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
  playVoiceAudioBytes,
  publishVoiceConfig,
  publishVoicePlaybackProfiles,
  synthesizeWithZenkoVoiceBytes,
  unlockVoiceAudioContext,
  type VoiceAudioPlaybackHandle,
  type VoiceBootstrapPayload,
  type VoiceConfigState,
  type VoiceEdgeVoiceInfo,
  type VoiceLocalModelInfo,
  type VoiceNativeStatus,
  type VoiceProviderInfo,
} from '@/lib/voice'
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

const TTS_CLOUD_KEY_DESCRIPTORS: readonly VoiceCloudKeyDescriptor[] = [
  {
    providerId: 'gemini',
    slot: 'gemini',
    field: 'gemini_api_key',
    label: 'Google Gemini TTS',
    placeholder: 'AIza…',
    sharedWithLlm: true,
  },
  {
    providerId: 'groq',
    slot: 'groq',
    field: 'groq_api_key',
    label: 'Groq Orpheus',
    placeholder: 'gsk_…',
    sharedWithLlm: true,
  },
  {
    providerId: 'cartesia',
    slot: 'cartesia',
    field: 'cartesia_api_key',
    label: 'Cartesia Sonic (20k/mo free)',
    placeholder: 'sk_car_…',
  },
  {
    providerId: 'elevenlabs',
    slot: 'elevenlabs',
    field: 'elevenlabs_api_key',
    label: 'ElevenLabs (10k/mo free)',
    placeholder: 'sk_…',
  },
  {
    providerId: 'deepgram',
    slot: 'deepgram',
    field: 'deepgram_api_key',
    label: 'Deepgram Aura-2 ($200 credits)',
    placeholder: 'Token…',
  },
  {
    providerId: 'sarvam',
    slot: 'sarvam',
    field: 'sarvam_api_key',
    label: 'Sarvam Bulbul',
    placeholder: 'sk_…',
  },
  {
    providerId: 'openai',
    slot: 'openai',
    field: 'openai_api_key',
    label: 'OpenAI TTS',
    placeholder: 'sk-…',
    sharedWithLlm: true,
  },
  {
    providerId: 'local_server',
    slot: 'custom',
    field: 'custom_api_key',
    label: 'Custom Endpoint Bearer',
    placeholder: 'Optional bearer token',
  },
]

const TTS_KEY_SLOT_BY_PROVIDER: Readonly<Record<string, VoiceKeySlot>> = {
  gemini: 'gemini',
  groq: 'groq',
  cartesia: 'cartesia',
  elevenlabs: 'elevenlabs',
  openai: 'openai',
  deepgram: 'deepgram',
  sarvam: 'sarvam',
  local_server: 'custom',
}

const DEFAULT_TTS_PROVIDER_DEFAULTS: Readonly<
  Record<string, { model?: string; voice?: string }>
> = {
  native_rust: { model: 'kokoro', voice: 'af_heart' },
  edge_tts: { voice: 'en-US-AriaNeural' },
  gemini: { model: 'gemini-2.5-flash-preview-tts', voice: 'Kore' },
  groq: { model: 'canopylabs/orpheus-v1-english', voice: 'troy' },
  cartesia: { model: 'sonic-3', voice: 'f786b574-daa5-4673-aa0c-cbe3e8534c02' },
  elevenlabs: { model: 'eleven_flash_v2_5', voice: '21m00Tcm4TlvDq8ikWAM' },
  openai: { model: 'gpt-4o-mini-tts', voice: 'alloy' },
  deepgram: { model: 'aura-2-thalia-en', voice: 'aura-2-thalia-en' },
  sarvam: { model: 'bulbul:v2', voice: 'anushka' },
}

function sanitizeTtsProvider(id?: string): string {
  const clean = (id || '').trim()
  return !clean || clean === 'browser' ? 'edge_tts' : clean
}

export function TtsSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<VoiceConfigState>(DEFAULT_VOICE_CONFIG)
  const [providers, setProviders] = useState<VoiceProviderInfo[]>(() =>
    DEFAULT_TTS_PROVIDERS.filter((p) => p.id !== 'browser'),
  )
  const [edgeVoices, setEdgeVoices] = useState<VoiceEdgeVoiceInfo[]>(DEFAULT_EDGE_VOICES)
  const [kokoroVoices, setKokoroVoices] = useState<VoiceEdgeVoiceInfo[]>(DEFAULT_KOKORO_VOICES)
  const [models, setModels] = useState<VoiceLocalModelInfo[]>(() =>
    DEFAULT_LOCAL_VOICE_MODELS.filter((m) => m.kind === 'tts'),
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
  const [testing, setTesting] = useState(false)
  const [testingModelId, setTestingModelId] = useState<string | null>(null)
  const [modelBenchMs, setModelBenchMs] = useState<Record<string, number>>({})
  const [downloadingId, setDownloadingId] = useState<string | null>(null)
  const [unloading, setUnloading] = useState(false)
  const playbackRef = useRef<VoiceAudioPlaybackHandle | null>(null)

  const refresh = async () => {
    try {
      const res = await api<VoiceBootstrapPayload>('/api/voice/config')
      setLoadError(null)
      publishVoicePlaybackProfiles(res.tts_playback_profiles)
      if (res.config) {
        const nextCfg = {
          ...res.config,
          tts_provider: sanitizeTtsProvider(res.config.tts_provider),
        }
        setCfg(nextCfg)
        publishVoiceConfig(nextCfg)
      }
      if (Array.isArray(res.tts_providers) && res.tts_providers.length > 0) {
        setProviders(res.tts_providers.filter((p) => p.id !== 'browser'))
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
      if (res.key_previews) setKeyPreviews(res.key_previews)
    } catch (e: any) {
      setLoadError(e?.message || 'Offline catalog')
    }
  }

  useEffect(() => {
    void refresh()
    return () => {
      playbackRef.current?.stop()
      playbackRef.current = null
    }
  }, [])

  const patch = async (
    body: Partial<VoiceConfigState> & {
      groq_api_key?: string
      gemini_api_key?: string
      cartesia_api_key?: string
      elevenlabs_api_key?: string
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
        const nextCfg = {
          ...res.config,
          tts_provider: sanitizeTtsProvider(res.config.tts_provider),
        }
        setCfg(nextCfg)
        publishVoiceConfig(nextCfg)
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

  const handleTest = async (overrideModelId?: string) => {
    const targetModelId = overrideModelId || (activeProviderId === 'native_rust' ? cfg.active_local_tts_model : undefined)
    // Unlock Web Audio synchronously inside the click gesture before awaiting synthesis.
    const unlockedCtx = unlockVoiceAudioContext()
    if (overrideModelId) setTestingModelId(overrideModelId)
    else setTesting(true)
    const sample = 'Hello! Zenko speech synthesis is ready.'
    const started = performance.now()
    try {
      const targetModel = overrideModelId ? models.find((m) => m.id === overrideModelId) : undefined
      const { buffer, contentType } = await synthesizeWithZenkoVoiceBytes(sample, {
        provider: overrideModelId ? 'native_rust' : sanitizeTtsProvider(cfg.tts_provider),
        modelId: targetModelId,
        voice: targetModel?.default_voice || undefined,
        rate: cfg.tts_rate,
      })
      const ms = Math.round(performance.now() - started)
      if (targetModelId) {
        setModelBenchMs((prev) => ({ ...prev, [targetModelId]: ms }))
      }
      playbackRef.current?.stop()
      playbackRef.current = await playVoiceAudioBytes(buffer, contentType, unlockedCtx)
      toast(`Synthesized in ${ms} ms`, 'success')
      void refresh()
    } catch (e: any) {
      if (unlockedCtx && unlockedCtx.state !== 'closed') {
        void unlockedCtx.close().catch(() => {})
      }
      toast(e?.message || 'TTS test failed', 'error')
    } finally {
      if (overrideModelId) setTestingModelId(null)
      else setTesting(false)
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
        setModels(res.local_models.filter((m) => m.kind === 'tts'))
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

  const activeProviderId = sanitizeTtsProvider(cfg.tts_provider)
  const isNative = activeProviderId === 'native_rust'
  const activeLocalModel = models.find((m) => m.id === cfg.active_local_tts_model) || models[0]
  const activeLocalVoices =
    activeLocalModel?.voices && activeLocalModel.voices.length > 0
      ? activeLocalModel.voices
      : kokoroVoices
  const isKokoroVoice = isNative || activeProviderId === 'local_server'
  const onlineModels = ONLINE_TTS_MODELS[activeProviderId] || []
  const onlineVoices = ONLINE_TTS_VOICES[activeProviderId]
  const tamilVoices = edgeVoices.filter((v) => v.lang === 'ta')
  const voiceList: ReadonlyArray<VoiceEdgeVoiceInfo> = onlineVoices
    ? onlineVoices
    : isNative && activeLocalVoices.length > 0
      ? activeLocalVoices
      : isKokoroVoice && kokoroVoices.length > 0
        ? kokoroVoices
        : edgeVoices.filter((v) => v.lang === 'en')
  const selectedVoice = voiceList.some((v) => v.id === cfg.tts_voice_en)
    ? cfg.tts_voice_en
    : voiceList[0]?.id || cfg.tts_voice_en
  const selectedOnlineModel = onlineModels.some((m) => m.id === cfg.tts_model)
    ? cfg.tts_model
    : onlineModels[0]?.id || cfg.tts_model
  const selectedTamilVoice = tamilVoices.some((v) => v.id === cfg.tts_voice_ta)
    ? cfg.tts_voice_ta
    : tamilVoices[0]?.id || cfg.tts_voice_ta

  const selectProvider = (providerId: string) => {
    const cleanId = sanitizeTtsProvider(providerId)
    const preset = DEFAULT_TTS_PROVIDER_DEFAULTS[cleanId]
    const nextPatch: Partial<VoiceConfigState> = { tts_provider: cleanId }
    const nextOnlineModels = ONLINE_TTS_MODELS[cleanId]
    if (nextOnlineModels && !nextOnlineModels.some((m) => m.id === cfg.tts_model)) {
      nextPatch.tts_model = preset?.model || nextOnlineModels[0].id
    }
    const nextVoices = ONLINE_TTS_VOICES[cleanId]
      ? ONLINE_TTS_VOICES[cleanId]
      : cleanId === 'native_rust'
        ? kokoroVoices
        : cleanId === 'edge_tts'
          ? edgeVoices.filter((v) => v.lang === 'en')
          : null
    if (nextVoices && nextVoices.length > 0 && !nextVoices.some((v) => v.id === cfg.tts_voice_en)) {
      nextPatch.tts_voice_en = preset?.voice || nextVoices[0].id
    }
    void patch(nextPatch)
  }

  return (
    <div className="flex flex-col gap-6" data-slot="tts-settings-panel">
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
                  nativeStatus.tts_loaded
                    ? 'Warm'
                    : nativeStatus.tts_installed
                      ? 'Ready'
                      : 'Not downloaded'
                }
                tone={nativeStatus.tts_loaded ? 'accent' : 'neutral'}
              />
            ) : null}
            {nativeStatus?.tts_loaded ? (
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
              disabled={testing}
              onClick={() => void handleTest()}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              {testing ? <Loader2 size={11.5} className="animate-spin" /> : <Play size={11.5} />}
              <span>Test voice</span>
            </button>
          </>
        }
      >
        <VoiceProviderSelector
          providers={providers}
          activeProviderId={activeProviderId}
          keys={keys}
          keySlotByProvider={TTS_KEY_SLOT_BY_PROVIDER}
          saving={saving}
          dataAttr="tts"
          onSelect={selectProvider}
        />
      </SettingsGroup>

      <SettingsGroup title="Model & Voice Configuration">
        <SettingsPanel>
          <div className="grid grid-cols-1 gap-3.5 p-4 sm:grid-cols-2">
            {onlineModels.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Model</span>
                <ZenkoSelect
                  ariaLabel="TTS Model"
                  mono
                  value={selectedOnlineModel}
                  onChange={(nextModel) => {
                    void patch(
                      activeProviderId === 'deepgram'
                        ? { tts_model: nextModel, tts_voice_en: nextModel }
                        : { tts_model: nextModel },
                    )
                  }}
                  options={onlineModels.map((m) => ({
                    value: m.id,
                    label: m.label,
                    hint: m.hint,
                  }))}
                />
              </div>
            ) : null}

            {activeProviderId !== 'deepgram' ? (
              <div className="flex flex-col gap-1.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Voice</span>
                <ZenkoSelect
                  ariaLabel="TTS Voice"
                  value={selectedVoice}
                  onChange={(v) => void patch({ tts_voice_en: v })}
                  options={voiceList.map((v) => ({
                    value: v.id,
                    label: v.label,
                    hint: v.gender,
                  }))}
                />
              </div>
            ) : null}

            {activeProviderId === 'edge_tts' && tamilVoices.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <span className="text-[12px] font-medium text-[var(--fg)]">Tamil voice</span>
                <ZenkoSelect
                  ariaLabel="Tamil TTS Voice"
                  value={selectedTamilVoice}
                  onChange={(v) => void patch({ tts_voice_ta: v })}
                  options={tamilVoices.map((v) => ({
                    value: v.id,
                    label: v.label,
                    hint: v.gender,
                  }))}
                />
              </div>
            ) : null}

            <div className="flex flex-col gap-2">
              <div className="flex items-baseline justify-between text-[12px]">
                <span className="font-medium text-[var(--fg)]">Speaking rate</span>
                <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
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
                onPointerUp={(e) =>
                  void patch({ tts_rate: Number((e.target as HTMLInputElement).value) })
                }
                onKeyUp={(e) =>
                  void patch({ tts_rate: Number((e.target as HTMLInputElement).value) })
                }
                className="mt-1 w-full accent-[var(--accent)]"
              />
            </div>
          </div>

          {activeProviderId === 'edge_tts' || activeProviderId === 'sarvam' ? (
            <div className="border-t border-[var(--border)]">
              <SettingsToggleRow
                title="Auto-detect Tamil script"
                hint="Automatically switch to the configured Tamil voice when Tamil text is present."
                checked={cfg.tts_auto_detect_tamil}
                onToggle={() => void patch({ tts_auto_detect_tamil: !cfg.tts_auto_detect_tamil })}
              />
            </div>
          ) : null}
        </SettingsPanel>
      </SettingsGroup>

      {isNative ? (
        <SettingsGroup
          title="Local Models (Rust · ONNX · GGUF)"
          action={
            <div className="w-48">
              <ZenkoSelect
                ariaLabel="RAM unload timeout"
                value={String(cfg.tts_idle_unload_secs ?? 300)}
                onChange={(val) => void patch({ tts_idle_unload_secs: Number(val) })}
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
                const isTestingThis = testingModelId === m.id
                const selected = cfg.active_local_tts_model === m.id
                const benchMs = modelBenchMs[m.id]
                return (
                  <div
                    key={m.id}
                    className={`flex flex-wrap items-center justify-between gap-3 px-4 py-3 ${
                      selected ? 'bg-[color-mix(in_srgb,var(--accent)_6%,var(--card))]' : ''
                    }`}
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
                        {benchMs !== undefined ? (
                          <span className="font-mono text-[10.5px] tabular-nums text-[var(--accent)]">
                            {benchMs} ms
                          </span>
                        ) : null}
                      </div>
                      <span className="text-[11.5px] text-[var(--muted)]">{m.notes}</span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <a
                        href={m.hf_url}
                        target="_blank"
                        rel="noreferrer"
                        className="z-btn z-btn-ghost z-btn-icon h-7 w-7"
                        title="Hugging Face"
                      >
                        <ExternalLink size={12} />
                      </a>
                      {m.installed ? (
                        <>
                          <button
                            type="button"
                            disabled={testingModelId !== null || testing}
                            onClick={() => void handleTest(m.id)}
                            className="z-btn z-btn-ghost z-btn-sm"
                            title="Synthesize a test sample with this model"
                          >
                            {isTestingThis ? (
                              <Loader2 size={11.5} className="animate-spin" />
                            ) : (
                              <Play size={11.5} />
                            )}
                            <span>Test</span>
                          </button>
                          {selected ? (
                            <SettingsBadge label="Active" tone="accent" />
                          ) : (
                            <button
                              type="button"
                              onClick={() => {
                                const nextVoice =
                                  m.voices && m.voices.some((v) => v.id === cfg.tts_voice_en)
                                    ? cfg.tts_voice_en
                                    : m.default_voice || cfg.tts_voice_en
                                void patch({
                                  active_local_tts_model: m.id,
                                  tts_voice_en: nextVoice,
                                })
                              }}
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

      {activeProviderId === 'local_server' ? (
        <SettingsGroup title="Custom Server Endpoint">
          <SettingsPanel padded>
            <div className="grid grid-cols-1 gap-3.5 sm:grid-cols-2">
              <SettingsField
                label="Endpoint URL"
                value={cfg.tts_local_url}
                onChange={(v) => setCfg((c) => ({ ...c, tts_local_url: v }))}
                onBlur={() => void patch({ tts_local_url: cfg.tts_local_url }, true)}
                placeholder="http://127.0.0.1:8880/v1/audio/speech"
                mono
              />
              <SettingsField
                label="Model ID"
                value={cfg.tts_model}
                onChange={(v) => setCfg((c) => ({ ...c, tts_model: v }))}
                onBlur={() => void patch({ tts_model: cfg.tts_model }, true)}
                placeholder="kokoro"
                mono
              />
            </div>
          </SettingsPanel>
        </SettingsGroup>
      ) : null}

      <VoiceApiCredentialsGroup
        activeProviderId={activeProviderId}
        descriptors={TTS_CLOUD_KEY_DESCRIPTORS}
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
