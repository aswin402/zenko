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
  tts_idle_unload_secs?: number
  stt_idle_unload_secs?: number
}

export const VOICE_RAM_POLICY_OPTIONS: ReadonlyArray<{ value: number; label: string }> = [
  { value: 0, label: 'Immediate (0 MB idle)' },
  { value: 30, label: 'After 30 seconds' },
  { value: 60, label: 'After 1 minute' },
  { value: 300, label: 'After 5 minutes' },
]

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
  file_count?: number
  can_direct_download: boolean
  size_label: string
  ram_label: string
  languages: string
  recommended_badge: string
  notes: string
  installed: boolean
  size_on_disk_bytes: number
  local_path: string
}

export interface VoiceNativeStatus {
  tts_loaded: boolean
  stt_loaded: boolean
  tts_model?: string | null
  stt_model?: string | null
  tts_installed: boolean
  stt_installed: boolean
  idle_unload_secs: number
  rss_mb: number
}

export interface VoiceBootstrapPayload {
  config: VoiceConfigState
  tts_providers: VoiceProviderInfo[]
  stt_providers: VoiceProviderInfo[]
  edge_voices: VoiceEdgeVoiceInfo[]
  kokoro_voices?: VoiceEdgeVoiceInfo[]
  local_models: VoiceLocalModelInfo[]
  native_status?: VoiceNativeStatus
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
  tts_voice_en: 'af_heart',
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
  active_local_tts_model: 'kokoro-82m-candle',
  active_local_stt_model: 'whisper-tiny-en-q4',
  tts_idle_unload_secs: 30,
  stt_idle_unload_secs: 30,
}

export function formatVoiceBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return ''
  const mb = bytes / (1024 * 1024)
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`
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
 * Calls Zenko's backend `/api/voice/tts` (Built-in Pure-Rust Candle Kokoro-82M, Edge Neural,
 * Sarvam Bulbul, Deepgram Aura-2, OpenAI, or Custom Endpoint) and returns an audio object URL.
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

function encodePcm16MonoWav(samples: Float32Array, sampleRate: number): Blob {
  const dataLen = samples.length * 2
  const buf = new ArrayBuffer(44 + dataLen)
  const view = new DataView(buf)
  const writeStr = (off: number, s: string) => {
    for (let i = 0; i < s.length; i++) view.setUint8(off + i, s.charCodeAt(i))
  }
  writeStr(0, 'RIFF')
  view.setUint32(4, 36 + dataLen, true)
  writeStr(8, 'WAVE')
  writeStr(12, 'fmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true) // PCM
  view.setUint16(22, 1, true) // mono
  view.setUint32(24, sampleRate, true)
  view.setUint32(28, sampleRate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  writeStr(36, 'data')
  view.setUint32(40, dataLen, true)
  let offset = 44
  for (let i = 0; i < samples.length; i++) {
    const clamped = Math.max(-1, Math.min(1, samples[i]))
    view.setInt16(offset, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true)
    offset += 2
  }
  return new Blob([buf], { type: 'audio/wav' })
}

/**
 * Decodes browser MediaRecorder WebM/OGG/MP4 audio into clean 16 kHz mono PCM WAV
 * right in the browser so Zenko's pure-Rust Candle Whisper needs zero FFmpeg or C codecs.
 */
export async function convertBlobTo16kWav(blob: Blob): Promise<Blob> {
  if (typeof window === 'undefined') return blob
  if (blob.type === 'audio/wav' || blob.type === 'audio/wave') return blob
  const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
  if (!AudioCtx || typeof OfflineAudioContext === 'undefined') return blob
  const ctx = new AudioCtx()
  try {
    const raw = await blob.arrayBuffer()
    const decoded = await ctx.decodeAudioData(raw.slice(0))
    const targetRate = 16000
    const frameCount = Math.max(1, Math.ceil(decoded.duration * targetRate))
    const offline = new OfflineAudioContext(1, frameCount, targetRate)
    const src = offline.createBufferSource()
    src.buffer = decoded
    src.connect(offline.destination)
    src.start(0)
    const rendered = await offline.startRendering()
    return encodePcm16MonoWav(rendered.getChannelData(0), targetRate)
  } catch {
    return blob
  } finally {
    void ctx.close().catch(() => {})
  }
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
  const prepared = await convertBlobTo16kWav(blob)
  const audio_base64 = await blobToBase64(prepared)
  const mime = prepared.type || 'audio/wav'
  const ext = mime.includes('wav')
    ? 'wav'
    : mime.includes('ogg')
      ? 'ogg'
      : mime.includes('mp4')
        ? 'm4a'
        : 'webm'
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
