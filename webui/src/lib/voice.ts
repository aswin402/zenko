import { api } from '@/lib/api'

export interface VoiceConfigState {
  tts_provider: string
  tts_voice_en: string
  tts_voice_ta: string
  tts_auto_detect_tamil: boolean
  tts_rate: number
  tts_local_url: string
  tts_model: string
  stt_provider: string
  stt_language: string
  stt_model: string
  stt_local_url: string
  auto_send_after_dictation: boolean
  active_local_tts_model: string
  active_local_stt_model: string
}

export interface VoiceProviderInfo {
  id: string
  label: string
  badge: string
  description: string
  needs_api_key: boolean
  vault_slot: string
  supports_english: boolean
  supports_tamil: boolean
  free_tier_note: string
}

export interface VoiceEdgeVoiceInfo {
  id: string
  label: string
  lang: string
  gender: string
}

export interface VoiceLocalModelInfo {
  id: string
  kind: 'tts' | 'stt'
  label: string
  repo_id: string
  hf_url: string
  direct_download_url: string
  can_direct_download: boolean
  filename: string
  size_label: string
  ram_label: string
  languages: string
  recommended_badge: string
  notes: string
  installed: boolean
  size_on_disk_bytes: number
  local_path: string
}

export interface VoiceLocalHealth {
  ok: boolean
  engine?: string
  rss_mb?: number
  idle_unload_secs?: number
  cpu_threads?: number
  models_dir?: string
  installed?: {
    tts_en?: boolean
    tts_ta?: boolean
    stt_en?: boolean
    stt_ta?: boolean
  }
  loaded?: string[]
}

export interface VoiceLocalEngineStatus {
  online: boolean
  engine_installed: boolean
  base_url: string
  engine_dir?: string
  health?: VoiceLocalHealth | null
  error?: string | null
}

export interface VoiceBootstrapPayload {
  config: VoiceConfigState
  tts_providers: VoiceProviderInfo[]
  stt_providers: VoiceProviderInfo[]
  edge_voices: VoiceEdgeVoiceInfo[]
  kokoro_voices?: VoiceEdgeVoiceInfo[]
  local_models: VoiceLocalModelInfo[]
  models_dir: string
  keys: {
    groq: boolean
    sarvam: boolean
    deepgram: boolean
    openai: boolean
    custom: boolean
  }
}

export const DEFAULT_VOICE_CONFIG: VoiceConfigState = {
  tts_provider: 'edge_tts',
  tts_voice_en: 'en-US-AriaNeural',
  tts_voice_ta: 'ta-IN-PallaviNeural',
  tts_auto_detect_tamil: true,
  tts_rate: 1.0,
  tts_local_url: 'http://127.0.0.1:8880/v1/audio/speech',
  tts_model: 'kokoro',
  stt_provider: 'browser',
  stt_language: 'auto',
  stt_model: 'whisper-large-v3-turbo',
  stt_local_url: 'http://127.0.0.1:8880/v1/audio/transcriptions',
  auto_send_after_dictation: false,
  active_local_tts_model: 'kokoro-82m-onnx',
  active_local_stt_model: 'faster-whisper-small',
}

let cachedVoiceConfig: VoiceConfigState | null = null
let inflightVoicePromise: Promise<VoiceConfigState> | null = null
const listeners = new Set<(cfg: VoiceConfigState) => void>()

export function subscribeVoiceConfig(fn: (cfg: VoiceConfigState) => void): () => void {
  listeners.add(fn)
  return () => listeners.delete(fn)
}

export function publishVoiceConfig(cfg: VoiceConfigState) {
  cachedVoiceConfig = cfg
  for (const fn of listeners) fn(cfg)
}

export function getCachedVoiceConfig(): VoiceConfigState {
  return cachedVoiceConfig || DEFAULT_VOICE_CONFIG
}

export async function loadVoiceConfig(force = false): Promise<VoiceConfigState> {
  if (!force && cachedVoiceConfig) return cachedVoiceConfig
  if (!force && inflightVoicePromise) return inflightVoicePromise
  inflightVoicePromise = api<VoiceBootstrapPayload>('/api/voice/config')
    .then((res) => {
      const next = res?.config || DEFAULT_VOICE_CONFIG
      publishVoiceConfig(next)
      return next
    })
    .catch(() => cachedVoiceConfig || DEFAULT_VOICE_CONFIG)
    .finally(() => {
      inflightVoicePromise = null
    })
  return inflightVoicePromise
}

export function hasTamilScript(text: string): boolean {
  return /[\u0B80-\u0BFF]/.test(text)
}

/**
 * Calls Zenko's backend `/api/voice/tts` (Edge Neural TTS, Sarvam Bulbul, Deepgram Aura-2,
 * Local CPU Server, or OpenAI) and returns an object URL ready for `ReadAloudPlayer`.
 */
export async function synthesizeWithZenkoVoice(
  text: string,
  opts?: { signal?: AbortSignal; provider?: string; voice?: string; rate?: number },
): Promise<string> {
  const res = await fetch('/api/voice/tts', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    signal: opts?.signal,
    body: JSON.stringify({
      text,
      ...(opts?.provider ? { provider: opts.provider } : {}),
      ...(opts?.voice ? { voice: opts.voice } : {}),
      ...(opts?.rate ? { rate: opts.rate } : {}),
    }),
  })
  if (!res.ok) {
    let errText = `TTS HTTP ${res.status}`
    try {
      const j = await res.json()
      if (j?.error) errText = String(j.error)
    } catch {
      // ignore non-JSON error
    }
    throw new Error(errText)
  }
  const blob = await res.blob()
  return URL.createObjectURL(blob)
}

function blobToBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => {
      const raw = typeof reader.result === 'string' ? reader.result : ''
      const comma = raw.indexOf(',')
      resolve(comma >= 0 ? raw.slice(comma + 1) : raw)
    }
    reader.onerror = () => reject(reader.error || new Error('Failed to encode audio'))
    reader.readAsDataURL(blob)
  })
}

export async function transcribeAudioBlob(
  blob: Blob,
  opts?: { provider?: string; language?: string },
): Promise<{ text: string; provider: string; language: string; latency_ms: number }> {
  const audio_base64 = await blobToBase64(blob)
  const mime = blob.type || 'audio/webm'
  const ext = mime.includes('ogg') ? 'ogg' : mime.includes('mp4') ? 'm4a' : mime.includes('wav') ? 'wav' : 'webm'
  return api<{ text: string; provider: string; language: string; latency_ms: number }>(
    '/api/voice/stt',
    {
      method: 'POST',
      body: JSON.stringify({
        audio_base64,
        mime_type: mime,
        filename: `dictation.${ext}`,
        ...(opts?.provider ? { provider: opts.provider } : {}),
        ...(opts?.language ? { language: opts.language } : {}),
      }),
    },
  )
}
