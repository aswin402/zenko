import { api } from '@/lib/api'

export type VoiceInputMode = 'live_flow' | 'live_voice' | 'recorder'

export interface VoiceInputModeDescriptor {
  id: VoiceInputMode
  label: string
  short_label: string
  badge: string
  description: string
}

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
  stt_input_mode?: VoiceInputMode
  stt_clean_fillers?: boolean
  auto_send_after_dictation: boolean
  active_local_tts_model: string
  active_local_stt_model: string
  tts_idle_unload_secs?: number
  stt_idle_unload_secs?: number
}

export const DEFAULT_VOICE_INPUT_MODES: VoiceInputModeDescriptor[] = [
  {
    id: 'live_flow',
    label: 'Voice Flow',
    short_label: 'Flow',
    badge: 'Live Words · Rust WS',
    description:
      'Stream words live into the prompt input as you speak via Zenko native Rust PCM16 WebSocket, adaptive VAD, and LocalAgreement-2.',
  },
  {
    id: 'live_voice',
    label: 'Live Voice',
    short_label: 'Live',
    badge: 'Full-Duplex · Voice Chat',
    description:
      'Hands-free conversational Live Voice session with continuous listening, AI replies, and spoken audio playback.',
  },
  {
    id: 'recorder',
    label: 'Voice Recorder',
    short_label: 'Record',
    badge: 'Clip · Waveform',
    description:
      'Record a full voice clip with reactive waveform bars and optional scrubbable review before transcribing.',
  },
]

const VOICE_INPUT_MODE_ALIASES: Readonly<Record<string, VoiceInputMode>> = {
  live_flow: 'live_flow',
  flow: 'live_flow',
  live_voice: 'live_voice',
  live: 'live_voice',
  voice_chat: 'live_voice',
  conversational: 'live_voice',
  recorder: 'recorder',
  clip: 'recorder',
  dictation_recorder: 'recorder',
}

export function normalizeVoiceInputMode(raw?: string): VoiceInputMode {
  const key = (raw || '').trim().toLowerCase()
  return VOICE_INPUT_MODE_ALIASES[key] ?? 'live_flow'
}

export function buildVoiceLiveWsUrl(params: {
  provider?: string
  language?: string
  cleanFillers?: boolean
}): string {
  const proto = typeof window !== 'undefined' && window.location.protocol === 'https:' ? 'wss:' : 'ws:'
  const host = typeof window !== 'undefined' ? window.location.host : '127.0.0.1:7777'
  const qs = new URLSearchParams()
  if (params.provider) qs.set('provider', params.provider)
  if (params.language) qs.set('language', params.language)
  if (params.cleanFillers !== undefined) qs.set('clean_fillers', String(params.cleanFillers))
  const suffix = qs.toString()
  return `${proto}//${host}/api/voice/stt/live${suffix ? `?${suffix}` : ''}`
}

export const VOICE_RAM_POLICY_OPTIONS: ReadonlyArray<{ value: number; label: string }> = [
  { value: 0, label: 'Immediate (0 MB idle)' },
  { value: 30, label: 'After 30 seconds' },
  { value: 60, label: 'After 1 minute' },
  { value: 300, label: 'After 5 minutes (Recommended)' },
  { value: 1800, label: 'After 30 minutes (Warm)' },
]

export interface OnlineVoiceModelOption {
  id: string
  label: string
  hint: string
}

export const DEFAULT_TTS_PROVIDERS: VoiceProviderInfo[] = [
  {
    id: 'native_rust',
    label: 'Built-in Local (Rust · ONNX · GGUF)',
    badge: 'Offline · Zero Python',
    description:
      'In-process Candle, ONNX Runtime & native GGUF TTS (Chotu-TTS, Kitten-TTS-2, Kokoro-82M, Phonon-31M, NeuTTS-2E, ZONOS3-Mini) with idle RAM unload.',
    needs_api_key: false,
    vault_slot: '',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: '100% offline local Q4/INT4/INT8 models',
  },
  {
    id: 'edge_tts',
    label: 'Edge Neural',
    badge: 'Free · Zero Key',
    description: 'Pure-Rust WebSocket neural voices with automatic English & Tamil routing.',
    needs_api_key: false,
    vault_slot: '',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Free neural voices, zero API key',
  },
  {
    id: 'gemini',
    label: 'Google Gemini TTS',
    badge: 'Free · AI Studio',
    description: 'Expressive neural TTS (gemini-2.5-flash-preview-tts) reusing your Gemini AI Studio vault key.',
    needs_api_key: true,
    vault_slot: 'GEMINI_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Free AI Studio tier · Shared Gemini key',
  },
  {
    id: 'groq',
    label: 'Groq Orpheus',
    badge: 'Free Daily Tier',
    description: 'Ultra-fast LPU Canopy Labs Orpheus TTS (canopylabs/orpheus-v1-english) reusing your Groq vault key.',
    needs_api_key: true,
    vault_slot: 'GROQ_API_KEY',
    supports_english: true,
    supports_tamil: false,
    free_tier_note: 'Free daily tier · Shared Groq key',
  },
  {
    id: 'cartesia',
    label: 'Cartesia Sonic',
    badge: '20k Credits/mo',
    description: 'Sub-100ms Sonic-3 multilingual neural voices with 20,000 free monthly credits that roll over.',
    needs_api_key: true,
    vault_slot: 'CARTESIA_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: '20,000 free credits/mo',
  },
  {
    id: 'elevenlabs',
    label: 'ElevenLabs',
    badge: '10k Credits/mo',
    description: 'Studio-grade Flash v2.5 (~75ms, 0.5 credit/char = 20k chars/mo) and Multilingual v2 voices.',
    needs_api_key: true,
    vault_slot: 'ELEVENLABS_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: '10,000 free credits/mo',
  },
  {
    id: 'openai',
    label: 'OpenAI TTS',
    badge: 'Online · API Key',
    description: 'OpenAI gpt-4o-mini-tts / tts-1 / tts-1-hd via encrypted OpenAI vault key.',
    needs_api_key: true,
    vault_slot: 'OPENAI_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Pay-as-you-go API key',
  },
  {
    id: 'deepgram',
    label: 'Deepgram Aura-2',
    badge: 'Online · $200 Credits',
    description: 'Ultra-low-latency cloud English TTS (aura-2-thalia-en, apollo, orion, luna).',
    needs_api_key: true,
    vault_slot: 'DEEPGRAM_API_KEY',
    supports_english: true,
    supports_tamil: false,
    free_tier_note: '$200 free credits',
  },
  {
    id: 'sarvam',
    label: 'Sarvam Bulbul',
    badge: 'Online · Tamil + IN EN',
    description: 'Indian-language neural TTS (bulbul:v2 / v1) via encrypted Sarvam vault key.',
    needs_api_key: true,
    vault_slot: 'SARVAM_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Free starter credits on signup',
  },
  {
    id: 'local_server',
    label: 'Custom Endpoint',
    badge: 'OpenAI /v1/audio',
    description: 'Connect to an external OpenAI-compatible /v1/audio/speech HTTP server.',
    needs_api_key: false,
    vault_slot: 'VOICE_CUSTOM_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Self-hosted HTTP server',
  },
]

export const DEFAULT_STT_PROVIDERS: VoiceProviderInfo[] = [
  {
    id: 'native_rust',
    label: 'Built-in Local (Rust · ONNX · GGUF)',
    badge: 'Offline · EN / TA / Tanglish',
    description:
      'In-process Parakeet Tamil-Kili (Tanglish), Koyal Tamil, Moonshine Q4, Candle Whisper & Qwen3-ASR GGUF on CPU with zero Python and idle RAM unload.',
    needs_api_key: false,
    vault_slot: '',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: '100% offline local EN / Tamil / Tanglish models',
  },
  {
    id: 'browser',
    label: 'Browser Live',
    badge: 'Instant · Interim',
    description: 'Real-time speech recognition directly in Chrome/Edge.',
    needs_api_key: false,
    vault_slot: '',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Zero setup, live interim text',
  },
  {
    id: 'groq',
    label: 'Groq Whisper',
    badge: 'Online · Free Tier',
    description: 'Fast ~250 ms LPU whisper-large-v3-turbo via encrypted Groq vault key.',
    needs_api_key: true,
    vault_slot: 'GROQ_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Free daily tier',
  },
  {
    id: 'openai',
    label: 'OpenAI Whisper',
    badge: 'Online · API Key',
    description: 'OpenAI whisper-1 / gpt-4o-transcribe / gpt-4o-mini-transcribe via encrypted OpenAI vault key.',
    needs_api_key: true,
    vault_slot: 'OPENAI_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Pay-as-you-go API key',
  },
  {
    id: 'deepgram',
    label: 'Deepgram Nova-3',
    badge: 'Online · $200 Credits',
    description: 'Multilingual cloud transcription with smart punctuation (nova-3 / nova-2).',
    needs_api_key: true,
    vault_slot: 'DEEPGRAM_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: '$200 free credits',
  },
  {
    id: 'sarvam',
    label: 'Sarvam Saarika',
    badge: 'Online · Tamil & EN',
    description: 'Indian English, Tamil, and code-switching STT (saarika:v2.5 / saaras:v2) via encrypted Sarvam key.',
    needs_api_key: true,
    vault_slot: 'SARVAM_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Free starter credits',
  },
  {
    id: 'local_server',
    label: 'Custom Endpoint',
    badge: 'OpenAI /v1/audio',
    description: 'Connect to an external OpenAI-compatible /v1/audio/transcriptions server.',
    needs_api_key: false,
    vault_slot: 'VOICE_CUSTOM_API_KEY',
    supports_english: true,
    supports_tamil: true,
    free_tier_note: 'Self-hosted HTTP server',
  },
]

export const DEFAULT_EDGE_VOICES: VoiceEdgeVoiceInfo[] = [
  { id: 'en-US-AriaNeural', label: 'Aria (US English)', lang: 'en', gender: 'Female' },
  { id: 'en-US-GuyNeural', label: 'Guy (US English)', lang: 'en', gender: 'Male' },
  { id: 'en-IN-NeerjaNeural', label: 'Neerja (Indian English)', lang: 'en', gender: 'Female' },
  { id: 'en-IN-PrabhatNeural', label: 'Prabhat (Indian English)', lang: 'en', gender: 'Male' },
  { id: 'en-GB-SoniaNeural', label: 'Sonia (UK English)', lang: 'en', gender: 'Female' },
  { id: 'ta-IN-PallaviNeural', label: 'Pallavi (தமிழ் · Tamil)', lang: 'ta', gender: 'Female' },
  { id: 'ta-IN-ValluvarNeural', label: 'Valluvar (தமிழ் · Tamil)', lang: 'ta', gender: 'Male' },
]

export const DEFAULT_KOKORO_VOICES: VoiceEdgeVoiceInfo[] = [
  { id: 'af_heart', label: 'Heart (US)', lang: 'en', gender: 'Female' },
  { id: 'af_bella', label: 'Bella (US)', lang: 'en', gender: 'Female' },
  { id: 'af_sarah', label: 'Sarah (US)', lang: 'en', gender: 'Female' },
  { id: 'af_nova', label: 'Nova (US)', lang: 'en', gender: 'Female' },
  { id: 'am_michael', label: 'Michael (US)', lang: 'en', gender: 'Male' },
  { id: 'am_adam', label: 'Adam (US)', lang: 'en', gender: 'Male' },
  { id: 'bf_emma', label: 'Emma (UK)', lang: 'en', gender: 'Female' },
  { id: 'bm_george', label: 'George (UK)', lang: 'en', gender: 'Male' },
]

export const ONLINE_TTS_MODELS: Readonly<Record<string, ReadonlyArray<OnlineVoiceModelOption>>> = {
  gemini: [
    { id: 'gemini-2.5-flash-preview-tts', label: 'gemini-2.5-flash-preview-tts', hint: 'Fast expressive multilingual (Recommended)' },
    { id: 'gemini-2.5-pro-preview-tts', label: 'gemini-2.5-pro-preview-tts', hint: 'Highest fidelity Gemini narration' },
  ],
  groq: [
    { id: 'canopylabs/orpheus-v1-english', label: 'canopylabs/orpheus-v1-english', hint: 'Fast LPU expressive English (Recommended)' },
    { id: 'canopylabs/orpheus-arabic-saudi', label: 'canopylabs/orpheus-arabic-saudi', hint: 'Arabic Saudi dialect synthesis' },
  ],
  cartesia: [
    { id: 'sonic-3', label: 'sonic-3', hint: 'Ultra-low-latency multilingual (Recommended)' },
    { id: 'sonic-3.6', label: 'sonic-3.6', hint: 'Latest Sonic 3.6 neural voice model' },
    { id: 'sonic-turbo', label: 'sonic-turbo', hint: 'Fastest streaming response' },
  ],
  elevenlabs: [
    { id: 'eleven_flash_v2_5', label: 'eleven_flash_v2_5', hint: '~75ms · 0.5 credit/char (20k chars/mo free)' },
    { id: 'eleven_multilingual_v2', label: 'eleven_multilingual_v2', hint: 'Rich studio multilingual narration' },
    { id: 'eleven_turbo_v2_5', label: 'eleven_turbo_v2_5', hint: 'Balanced speed & natural prosody' },
  ],
  openai: [
    { id: 'gpt-4o-mini-tts', label: 'gpt-4o-mini-tts', hint: 'Expressive & fast (Recommended)' },
    { id: 'tts-1', label: 'tts-1', hint: 'Low-latency standard' },
    { id: 'tts-1-hd', label: 'tts-1-hd', hint: 'High-definition audio' },
  ],
  sarvam: [
    { id: 'bulbul:v2', label: 'bulbul:v2', hint: 'Latest Indian EN & Tamil neural TTS' },
    { id: 'bulbul:v1', label: 'bulbul:v1', hint: 'Classic Bulbul v1 voice engine' },
  ],
  deepgram: [
    { id: 'aura-2-thalia-en', label: 'aura-2-thalia-en', hint: 'Aura-2 Female US (Recommended)' },
    { id: 'aura-2-apollo-en', label: 'aura-2-apollo-en', hint: 'Aura-2 Male US' },
    { id: 'aura-2-orion-en', label: 'aura-2-orion-en', hint: 'Aura-2 Deep Male US' },
    { id: 'aura-2-luna-en', label: 'aura-2-luna-en', hint: 'Aura-2 Soft Female US' },
    { id: 'aura-2-asteria-en', label: 'aura-2-asteria-en', hint: 'Aura-2 Crisp Female US' },
    { id: 'aura-2-arcas-en', label: 'aura-2-arcas-en', hint: 'Aura-2 Calm Male US' },
  ],
}

export const ONLINE_TTS_VOICES: Readonly<Record<string, ReadonlyArray<VoiceEdgeVoiceInfo>>> = {
  gemini: [
    { id: 'Kore', label: 'Kore (Firm)', lang: 'en', gender: 'Female' },
    { id: 'Puck', label: 'Puck (Upbeat)', lang: 'en', gender: 'Male' },
    { id: 'Charon', label: 'Charon (Informative)', lang: 'en', gender: 'Male' },
    { id: 'Fenrir', label: 'Fenrir (Excitable)', lang: 'en', gender: 'Male' },
    { id: 'Aoede', label: 'Aoede (Breezy)', lang: 'en', gender: 'Female' },
    { id: 'Leda', label: 'Leda (Youthful)', lang: 'en', gender: 'Female' },
    { id: 'Zephyr', label: 'Zephyr (Bright)', lang: 'en', gender: 'Female' },
    { id: 'Orus', label: 'Orus (Warm)', lang: 'en', gender: 'Male' },
  ],
  groq: [
    { id: 'troy', label: 'Troy (Orpheus EN)', lang: 'en', gender: 'Male' },
    { id: 'hannah', label: 'Hannah (Orpheus EN)', lang: 'en', gender: 'Female' },
    { id: 'autumn', label: 'Autumn (Orpheus EN)', lang: 'en', gender: 'Female' },
    { id: 'diana', label: 'Diana (Orpheus EN)', lang: 'en', gender: 'Female' },
    { id: 'daniel', label: 'Daniel (Orpheus EN)', lang: 'en', gender: 'Male' },
    { id: 'austin', label: 'Austin (Orpheus EN)', lang: 'en', gender: 'Male' },
  ],
  cartesia: [
    { id: 'f786b574-daa5-4673-aa0c-cbe3e8534c02', label: 'Katie (Sonic)', lang: 'en', gender: 'Female' },
    { id: 'db6b0ed5-d5d3-463d-ae85-518a07d3c2b4', label: 'Skylar (Sonic)', lang: 'en', gender: 'Female' },
    { id: '15a9cd88-84b0-4a8b-95f2-5d583b54c72e', label: 'Reading Lady (Sonic)', lang: 'en', gender: 'Female' },
    { id: 'd46abd1d-2d02-43e8-819f-51fb652c1c61', label: 'Newsman (Sonic)', lang: 'en', gender: 'Male' },
  ],
  elevenlabs: [
    { id: '21m00Tcm4TlvDq8ikWAM', label: 'Rachel (Calm)', lang: 'en', gender: 'Female' },
    { id: '9BWtsMINqrJLrRacOk9x', label: 'Aria (Expressive)', lang: 'en', gender: 'Female' },
    { id: 'EXAVITQu4vr4xnSDxMaL', label: 'Sarah (Soft)', lang: 'en', gender: 'Female' },
    { id: 'CwhRBWXzGAHq8TQ4Fs17', label: 'Roger (Confident)', lang: 'en', gender: 'Male' },
    { id: 'IKne3meq5aSn9XLyUdCD', label: 'Charlie (Natural)', lang: 'en', gender: 'Male' },
    { id: 'JBFqnCBsd6RMkjVDRZzb', label: 'George (Warm)', lang: 'en', gender: 'Male' },
  ],
  openai: [
    { id: 'alloy', label: 'Alloy', lang: 'en', gender: 'Neutral' },
    { id: 'ash', label: 'Ash', lang: 'en', gender: 'Male' },
    { id: 'ballad', label: 'Ballad', lang: 'en', gender: 'Neutral' },
    { id: 'coral', label: 'Coral', lang: 'en', gender: 'Female' },
    { id: 'echo', label: 'Echo', lang: 'en', gender: 'Male' },
    { id: 'fable', label: 'Fable', lang: 'en', gender: 'Neutral' },
    { id: 'nova', label: 'Nova', lang: 'en', gender: 'Female' },
    { id: 'onyx', label: 'Onyx', lang: 'en', gender: 'Male' },
    { id: 'sage', label: 'Sage', lang: 'en', gender: 'Female' },
    { id: 'shimmer', label: 'Shimmer', lang: 'en', gender: 'Female' },
    { id: 'verse', label: 'Verse', lang: 'en', gender: 'Male' },
  ],
  sarvam: [
    { id: 'anushka', label: 'Anushka (IN / Tamil)', lang: 'en', gender: 'Female' },
    { id: 'abhilash', label: 'Abhilash (IN / Tamil)', lang: 'en', gender: 'Male' },
    { id: 'manisha', label: 'Manisha (IN / Tamil)', lang: 'en', gender: 'Female' },
    { id: 'vidya', label: 'Vidya (IN / Tamil)', lang: 'en', gender: 'Female' },
    { id: 'arya', label: 'Arya (IN / Tamil)', lang: 'en', gender: 'Female' },
    { id: 'karun', label: 'Karun (IN / Tamil)', lang: 'en', gender: 'Male' },
    { id: 'hitesh', label: 'Hitesh (IN / Tamil)', lang: 'en', gender: 'Male' },
  ],
  deepgram: [
    { id: 'aura-2-thalia-en', label: 'Thalia (Aura-2)', lang: 'en', gender: 'Female' },
    { id: 'aura-2-apollo-en', label: 'Apollo (Aura-2)', lang: 'en', gender: 'Male' },
    { id: 'aura-2-orion-en', label: 'Orion (Aura-2)', lang: 'en', gender: 'Male' },
    { id: 'aura-2-luna-en', label: 'Luna (Aura-2)', lang: 'en', gender: 'Female' },
    { id: 'aura-2-asteria-en', label: 'Asteria (Aura-2)', lang: 'en', gender: 'Female' },
    { id: 'aura-2-arcas-en', label: 'Arcas (Aura-2)', lang: 'en', gender: 'Male' },
  ],
}

export const ONLINE_STT_MODELS: Readonly<Record<string, ReadonlyArray<OnlineVoiceModelOption>>> = {
  groq: [
    { id: 'whisper-large-v3-turbo', label: 'whisper-large-v3-turbo', hint: 'Fastest ~250ms multilingual (Recommended)' },
    { id: 'whisper-large-v3', label: 'whisper-large-v3', hint: 'Highest multilingual accuracy' },
    { id: 'distil-whisper-large-v3-en', label: 'distil-whisper-large-v3-en', hint: 'Ultra-fast English only' },
  ],
  openai: [
    { id: 'gpt-4o-mini-transcribe', label: 'gpt-4o-mini-transcribe', hint: 'Fast & low cost (Recommended)' },
    { id: 'gpt-4o-transcribe', label: 'gpt-4o-transcribe', hint: 'Highest OpenAI accuracy' },
    { id: 'whisper-1', label: 'whisper-1', hint: 'Classic Whisper v2 API' },
  ],
  deepgram: [
    { id: 'nova-3', label: 'nova-3', hint: 'Latest high-accuracy multilingual (Recommended)' },
    { id: 'nova-2', label: 'nova-2', hint: 'Stable fast transcription' },
    { id: 'nova-2-conversationalai', label: 'nova-2-conversationalai', hint: 'Tuned for short voice prompts' },
    { id: 'enhanced', label: 'enhanced', hint: 'Legacy Deepgram Enhanced' },
  ],
  sarvam: [
    { id: 'saarika:v2.5', label: 'saarika:v2.5', hint: 'Latest Indian EN & Tamil transcription (Recommended)' },
    { id: 'saarika:v2', label: 'saarika:v2', hint: 'Saarika v2 multilingual' },
    { id: 'saaras:v2', label: 'saaras:v2', hint: 'Speech-to-English translation' },
  ],
}

export const DEFAULT_LOCAL_VOICE_MODELS: VoiceLocalModelInfo[] = [
  {
    id: 'chotu-tts-v0.3-int8',
    kind: 'tts',
    engine: 'onnx_chotu',
    quant: 'INT8',
    label: 'Chotu-TTS v0.3 (INT8 ONNX · 1.2 MB)',
    repo_id: 'KingNish/Chotu-TTS-v0.3',
    hf_url: 'https://huggingface.co/KingNish/Chotu-TTS-v0.3',
    file_count: 11,
    can_direct_download: true,
    size_label: '~1.2 MB',
    ram_label: '~45 MB RAM',
    languages: 'English (8 Voices)',
    default_voice: 'af_heart',
    supports_streaming: true,
    recommended_badge: 'Fastest · 5 ms TTFA · 110× RT',
    notes: '792K-param duplex streaming TTS (Apache 2.0) running in-process via ONNX Runtime + pure-Rust G2P.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'kitten-tts-2-mini-int4',
    kind: 'tts',
    engine: 'onnx_kitten',
    quant: 'INT4 (Q4)',
    label: 'Kitten-TTS-2 Mini (INT4 Q4 ONNX)',
    repo_id: 'KittenML/kitten-tts-2-mini',
    hf_url: 'https://huggingface.co/KittenML/kitten-tts-2-mini',
    file_count: 5,
    can_direct_download: true,
    size_label: '~54 MB',
    ram_label: '~160 MB RAM',
    languages: 'English (11 Voices)',
    default_voice: 'eleanor',
    supports_streaming: true,
    recommended_badge: 'Q4 · Expressive · Compact',
    notes: '82M Kitten-TTS-2 Mini quantized to true INT4/Q4 ONNX running natively in-process at 24 kHz.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'kokoro-82m-onnx-q4',
    kind: 'tts',
    engine: 'onnx_kokoro',
    quant: 'Q4F16',
    label: 'Kokoro-82M (Q4F16 ONNX)',
    repo_id: 'onnx-community/Kokoro-82M-v1.0-ONNX',
    hf_url: 'https://huggingface.co/hexgrad/Kokoro-82M',
    file_count: 11,
    can_direct_download: true,
    size_label: '~152 MB',
    ram_label: '~240 MB RAM',
    languages: 'English (8 Voices)',
    default_voice: 'af_heart',
    supports_streaming: true,
    recommended_badge: 'Q4 · Crisp Natural English',
    notes: 'Quantized Q4F16 Kokoro-82M ONNX running in-process via ONNX Runtime + pure-Rust G2P.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'kokoro-82m-candle',
    kind: 'tts',
    engine: 'candle_kokoro',
    quant: 'F32',
    label: 'Kokoro-82M (Pure-Rust Candle)',
    repo_id: 'hexgrad/Kokoro-82M',
    hf_url: 'https://huggingface.co/hexgrad/Kokoro-82M',
    file_count: 10,
    can_direct_download: true,
    size_label: '~330 MB',
    ram_label: '~450 MB RAM',
    languages: 'English (8 Voices)',
    default_voice: 'af_heart',
    supports_streaming: true,
    recommended_badge: 'Pure Rust · Zero Shared Libs',
    notes: 'Apache 2.0 StyleTTS2/ISTFTNet running natively inside Zenko with pure-Rust G2P.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'phonon-31m-en-q4k',
    kind: 'tts',
    engine: 'cli_phonon',
    quant: 'Q4K',
    label: 'Gradium Phonon-31M EN (Q4K GGUF)',
    repo_id: 'gradium/phonon-31m-en',
    hf_url: 'https://huggingface.co/gradium/phonon-31m-en',
    file_count: 5,
    can_direct_download: true,
    size_label: '~53 MB',
    ram_label: '~150 MB RAM',
    languages: 'English',
    default_voice: 'default',
    supports_streaming: false,
    recommended_badge: 'Q4K · Flow-Matching Mimi',
    notes: '31M flow-matching transformer + Mimi codec running via native Rust ptts binary on CPU.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'neutts-2e-int8',
    kind: 'tts',
    engine: 'onnx_neu_tts',
    quant: 'INT8',
    label: 'Neuphonic NeuTTS-2E (Emotional INT8 ONNX)',
    repo_id: 'neuphonic/neutts-2e',
    hf_url: 'https://huggingface.co/neuphonic/neutts-2e',
    file_count: 5,
    can_direct_download: true,
    size_label: '~654 MB',
    ram_label: '~780 MB RAM',
    languages: 'English (4 Speakers · 7 Emotions)',
    default_voice: 'emily',
    supports_streaming: false,
    recommended_badge: 'Emotional · 4 Speakers',
    notes: 'Expressive on-device NeuTTS-2E LM + NeuCodec INT8 decoder running natively in-process.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'zonos3-mini-q4',
    kind: 'tts',
    engine: 'cli_zonos3',
    quant: 'Q4_K_M',
    label: 'Zyphra ZONOS3-Mini (AD-Q4_K_M GGUF)',
    repo_id: 'AtomicChat/ZONOS3-Mini-GGUF',
    hf_url: 'https://huggingface.co/Zyphra/ZONOS3-Mini',
    file_count: 2,
    can_direct_download: true,
    size_label: '~1.55 GB',
    ram_label: '~1.8 GB RAM',
    languages: '43 Languages (EN, TA, HI, DE, FR, JA…)',
    default_voice: 'Savannah_en-American_F_1',
    supports_streaming: false,
    recommended_badge: 'Q4_K_M · 43 Languages · 44.1 kHz',
    notes: '100M-active MoE TTS + 44.1 kHz ZAC codec running natively via llama-tts (GGML).',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'tinyasr-en-int4',
    kind: 'stt',
    engine: 'tiny_asr',
    quant: 'INT4',
    label: 'TinyASR English / EU (INT4 Zipformer)',
    repo_id: 'TelegramMessenger/TinyASR',
    hf_url: 'https://huggingface.co/TelegramMessenger/TinyASR',
    file_count: 2,
    can_direct_download: true,
    size_label: '~33 MB',
    ram_label: '~120 MB RAM',
    languages: 'English · Spanish · Italian · Portuguese',
    supports_streaming: true,
    recommended_badge: '33 MB · Punctuated · Ultra-Fast',
    notes: 'Telegram pure-Rust SIMD INT4 Zipformer with Silero VAD, punctuation, and capitalization.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'tinyasr-tamil-int4',
    kind: 'stt',
    engine: 'tiny_asr',
    quant: 'INT4',
    label: 'TinyASR Tamil / Indic (INT4 Zipformer)',
    repo_id: 'TelegramMessenger/TinyASR',
    hf_url: 'https://huggingface.co/TelegramMessenger/TinyASR',
    file_count: 2,
    can_direct_download: true,
    size_label: '~39 MB',
    ram_label: '~120 MB RAM',
    languages: 'Tamil · Telugu · Kannada · Malayalam',
    supports_streaming: true,
    recommended_badge: '39 MB · Native Tamil · INT4',
    notes: 'Telegram pure-Rust SIMD INT4 South-Indic Zipformer pack with built-in Silero VAD and punctuation.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'atd-nano-fp32',
    kind: 'turn_detection',
    engine: 'onnx_atd_nano',
    quant: 'FP32',
    label: 'ATD-Nano (ONNX · Barge-In & Turn Detector)',
    repo_id: 'anandh8x/ATD-Nano',
    hf_url: 'https://huggingface.co/anandh8x/ATD-Nano',
    file_count: 3,
    can_direct_download: true,
    size_label: '~33 MB',
    ram_label: '~90 MB RAM',
    languages: 'Active Turn-Taking · Barge-In · Live Voice',
    supports_streaming: true,
    recommended_badge: '8.6M · 320ms Barge-In + EOT',
    notes: 'Streaming acoustic barge-in and end-of-turn detector for Live Voice and Voice Flow.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'parakeet-tamil-kili-int8',
    kind: 'stt',
    engine: 'onnx_parakeet_tdt',
    quant: 'INT8',
    label: 'Parakeet Tamil-Kili (INT8 ONNX · Tanglish)',
    repo_id: 'shrirajh/parakeet-tamil-kili',
    hf_url: 'https://huggingface.co/shrirajh/parakeet-tamil-kili',
    file_count: 6,
    can_direct_download: true,
    size_label: '~918 MB',
    ram_label: '~1.1 GB RAM',
    languages: 'English · Tamil · Tanglish',
    supports_streaming: true,
    recommended_badge: 'Best Tanglish + Tamil · Code-Switch',
    notes: 'Fine-tuned Parakeet-TDT-0.6B-v3 for conversational Tamil & Tanglish—keeps English words in Latin script natively in-process.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'tamil-asr-qwen3-q4',
    kind: 'stt',
    engine: 'cli_qwen3_asr',
    quant: 'Q4_K_M',
    label: 'Tamil-ASR Qwen3 1.7B (Q4_K_M GGUF)',
    repo_id: 'lemuralabs/tamil-asr-qwen3',
    hf_url: 'https://huggingface.co/lemuralabs/tamil-asr-qwen3',
    file_count: 2,
    can_direct_download: true,
    size_label: '~1.39 GB',
    ram_label: '~1.7 GB RAM',
    languages: 'Tamil · Tanglish · English',
    supports_streaming: false,
    recommended_badge: 'Q4_K_M · 7.95% FLEURS-ta CER',
    notes: 'Apache-2.0 Qwen3-ASR 1.7B Tamil/Tanglish LLM-ASR running natively via llama-mtmd-cli (GGML, zero Python).',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'koyal-ta-120m-int8',
    kind: 'stt',
    engine: 'onnx_nemo_tdt',
    quant: 'INT8',
    label: 'Koyal Tamil 120M (INT8 ONNX · Compact)',
    repo_id: 'adalat-ai/koyal-ta-120m-1.0-onnx',
    hf_url: 'https://huggingface.co/adalat-ai/koyal-ta-120m-1.0-onnx',
    file_count: 4,
    can_direct_download: true,
    size_label: '~192 MB',
    ram_label: '~280 MB RAM',
    languages: 'Tamil (Punctuated + Numerals)',
    supports_streaming: true,
    recommended_badge: 'Compact 192 MB · Pure Tamil',
    notes: '120M FastConformer-TDT INT8 ONNX for clean punctuated Tamil dictation with numeral formatting at ultra-low RAM.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'moonshine-base-q4',
    kind: 'stt',
    engine: 'onnx_moonshine',
    quant: 'Q4',
    label: 'Moonshine Base (Q4 ONNX · High-Acc EN)',
    repo_id: 'onnx-community/moonshine-base-ONNX',
    hf_url: 'https://huggingface.co/UsefulSensors/moonshine-base',
    file_count: 4,
    can_direct_download: true,
    size_label: '~97 MB',
    ram_label: '~210 MB RAM',
    languages: 'English',
    supports_streaming: true,
    recommended_badge: 'Best Fast English · Q4',
    notes: '61M variable-length raw PCM encoder Q4 ONNX — sharper English accuracy than Tiny with snappy live dictation.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'moonshine-tiny-q4',
    kind: 'stt',
    engine: 'onnx_moonshine',
    quant: 'Q4',
    label: 'Moonshine Tiny (Q4 ONNX)',
    repo_id: 'onnx-community/moonshine-tiny-ONNX',
    hf_url: 'https://huggingface.co/UsefulSensors/moonshine-tiny',
    file_count: 4,
    can_direct_download: true,
    size_label: '~56 MB',
    ram_label: '~130 MB RAM',
    languages: 'English',
    supports_streaming: true,
    recommended_badge: 'Recommended · Q4 · Fast Live STT',
    notes: '27M edge ASR with variable-length raw PCM encoder — ideal for snappy Wispr-style live dictation.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'whisper-tiny-en-q8',
    kind: 'stt',
    engine: 'candle_whisper',
    quant: 'Q8_0',
    label: 'Whisper Tiny EN (Q8_0 GGUF)',
    repo_id: 'lmz/candle-whisper',
    hf_url: 'https://huggingface.co/lmz/candle-whisper',
    file_count: 3,
    can_direct_download: true,
    size_label: '~42 MB',
    ram_label: '~140 MB RAM',
    languages: 'English',
    supports_streaming: true,
    recommended_badge: 'Tiny & Stable · Pure Rust',
    notes: '39M Q8_0 quantized English Whisper running natively in Candle.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'whisper-tiny-en-q4',
    kind: 'stt',
    engine: 'candle_whisper',
    quant: 'Q4_0',
    label: 'Whisper Tiny EN (Q4_0 GGUF)',
    repo_id: 'lmz/candle-whisper',
    hf_url: 'https://huggingface.co/lmz/candle-whisper',
    file_count: 3,
    can_direct_download: true,
    size_label: '~24 MB',
    ram_label: '~95 MB RAM',
    languages: 'English',
    supports_streaming: true,
    recommended_badge: 'Ultra-Tiny (24 MB)',
    notes: 'Smallest pure-Rust Candle English STT checkpoint for ultra-low RAM and disk footprint.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
  {
    id: 'whisper-base-en',
    kind: 'stt',
    engine: 'candle_whisper',
    quant: 'F32',
    label: 'Whisper Base EN (Safetensors)',
    repo_id: 'openai/whisper-base.en',
    hf_url: 'https://huggingface.co/openai/whisper-base.en',
    file_count: 3,
    can_direct_download: true,
    size_label: '~145 MB',
    ram_label: '~310 MB RAM',
    languages: 'English',
    supports_streaming: true,
    recommended_badge: 'Higher Accuracy EN',
    notes: '74M English Whisper for stronger accuracy on accented or technical speech, 100% pure Rust.',
    installed: false,
    size_on_disk_bytes: 0,
    local_path: '',
  },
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
  kind: 'tts' | 'stt' | 'turn_detection'
  engine?: string
  quant?: string
  label: string
  repo_id: string
  hf_url: string
  file_count?: number
  can_direct_download: boolean
  size_label: string
  ram_label: string
  languages: string
  default_voice?: string
  voices?: VoiceEdgeVoiceInfo[]
  supports_streaming?: boolean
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

export interface VoiceTtsPlaybackProfile {
  provider_id: string
  max_concurrency: number
  prefetch_ahead: number
  first_chunk_chars: number
  chunk_chars: number
  supports_pcm_stream: boolean
  paragraph_pause_ms: number
  max_cache_bytes: number
}

export interface VoiceBootstrapPayload {
  config: VoiceConfigState
  tts_providers: VoiceProviderInfo[]
  tts_playback_profiles?: VoiceTtsPlaybackProfile[]
  stt_providers: VoiceProviderInfo[]
  input_modes?: VoiceInputModeDescriptor[]
  edge_voices: VoiceEdgeVoiceInfo[]
  kokoro_voices?: VoiceEdgeVoiceInfo[]
  local_models: VoiceLocalModelInfo[]
  native_status?: VoiceNativeStatus
  models_dir: string
  keys: {
    groq: boolean
    gemini: boolean
    cartesia: boolean
    elevenlabs: boolean
    sarvam: boolean
    deepgram: boolean
    openai: boolean
    custom: boolean
  }
  key_previews?: Partial<
    Record<
      'groq' | 'gemini' | 'cartesia' | 'elevenlabs' | 'sarvam' | 'deepgram' | 'openai' | 'custom',
      string
    >
  >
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
  stt_input_mode: 'live_flow',
  stt_clean_fillers: true,
  auto_send_after_dictation: false,
  active_local_tts_model: 'kokoro-82m-candle',
  active_local_stt_model: 'whisper-tiny-en-q4',
  tts_idle_unload_secs: 300,
  stt_idle_unload_secs: 300,
}

export function formatVoiceBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return ''
  const mb = bytes / (1024 * 1024)
  return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`
}

const CONSERVATIVE_FALLBACK_TTS_PROFILE: VoiceTtsPlaybackProfile = {
  provider_id: 'default',
  max_concurrency: 1,
  prefetch_ahead: 2,
  first_chunk_chars: 120,
  chunk_chars: 260,
  supports_pcm_stream: false,
  paragraph_pause_ms: 180,
  max_cache_bytes: 12 * 1024 * 1024,
}

let cachedVoiceConfig: VoiceConfigState | null = null
let cachedPlaybackProfiles = new Map<string, VoiceTtsPlaybackProfile>()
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

export function publishVoicePlaybackProfiles(profiles?: readonly VoiceTtsPlaybackProfile[]) {
  if (!profiles || profiles.length === 0) return
  const next = new Map<string, VoiceTtsPlaybackProfile>()
  for (const p of profiles) {
    if (p?.provider_id) next.set(p.provider_id, p)
  }
  cachedPlaybackProfiles = next
}

export function getTtsPlaybackProfile(providerId?: string): VoiceTtsPlaybackProfile {
  const id = (providerId || cachedVoiceConfig?.tts_provider || DEFAULT_VOICE_CONFIG.tts_provider).trim()
  return cachedPlaybackProfiles.get(id) ?? CONSERVATIVE_FALLBACK_TTS_PROFILE
}

export function getCachedVoiceConfig(): VoiceConfigState {
  return cachedVoiceConfig || DEFAULT_VOICE_CONFIG
}

export async function loadVoiceConfig(force = false): Promise<VoiceConfigState> {
  if (!force && cachedVoiceConfig) return cachedVoiceConfig
  if (!force && inflightVoicePromise) return inflightVoicePromise
  inflightVoicePromise = api<VoiceBootstrapPayload>('/api/voice/config')
    .then((res) => {
      publishVoicePlaybackProfiles(res?.tts_playback_profiles)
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
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i)
    if (code >= 0x0b80 && code <= 0x0bff) return true
  }
  return false
}

function isSpeakableCodePoint(code: number): boolean {
  return (
    (code >= 0x30 && code <= 0x39) || // 0-9
    (code >= 0x41 && code <= 0x5a) || // A-Z
    (code >= 0x61 && code <= 0x7a) || // a-z
    (code >= 0x00c0 && code <= 0x024f) || // Latin extended
    (code >= 0x0900 && code <= 0x0d7f) || // Indic scripts including Tamil (0x0B80..0x0BFF)
    (code >= 0x3040 && code <= 0x9fff) // CJK / Kana
  )
}

export function hasSpeakableChar(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    if (isSpeakableCodePoint(text.charCodeAt(i))) return true
  }
  return false
}

function collapseSpaces(input: string): string {
  let out = ''
  let prevSpace = true
  for (let i = 0; i < input.length; i++) {
    const code = input.charCodeAt(i)
    const isWs = code === 0x20 || code === 0x09 || code === 0x0a || code === 0x0d || code === 0x0c
    if (isWs) {
      if (!prevSpace) {
        out += ' '
        prevSpace = true
      }
      continue
    }
    out += input[i]
    prevSpace = false
  }
  return out.endsWith(' ') ? out.slice(0, -1) : out
}

const KNOWN_ABBREVIATIONS = new Set([
  'mr',
  'mrs',
  'ms',
  'dr',
  'prof',
  'sr',
  'jr',
  'st',
  'vs',
  'etc',
  'e.g',
  'i.e',
  'eg',
  'ie',
  'fig',
  'no',
  'inc',
  'ltd',
])

function stripTaggedBlocks(input: string, openTag: string, closeTag: string): string {
  const lower = input.toLowerCase()
  let out = ''
  let pos = 0
  while (pos < input.length) {
    const start = lower.indexOf(openTag, pos)
    if (start < 0) {
      out += input.slice(pos)
      break
    }
    out += input.slice(pos, start)
    const end = lower.indexOf(closeTag, start + openTag.length)
    if (end < 0) break
    pos = end + closeTag.length
  }
  return out
}

function isSentenceEndChar(ch: string): boolean {
  return ch === '.' || ch === '!' || ch === '?' || ch === '।' || ch === '。' || ch === '！' || ch === '？'
}

function stripInlineMarkdownLine(line: string): string {
  let out = ''
  let i = 0
  while (i < line.length) {
    // Strip markdown images `![alt](url)`
    if (line[i] === '!' && line[i + 1] === '[') {
      const closeBr = line.indexOf(']', i + 2)
      if (closeBr > i && line[closeBr + 1] === '(') {
        const closePar = line.indexOf(')', closeBr + 2)
        if (closePar > closeBr) {
          i = closePar + 1
          continue
        }
      }
    }
    // Convert markdown links `[label](url)` -> `label`
    if (line[i] === '[') {
      const closeBr = line.indexOf(']', i + 1)
      if (closeBr > i && line[closeBr + 1] === '(') {
        const closePar = line.indexOf(')', closeBr + 2)
        if (closePar > closeBr) {
          const label = line.slice(i + 1, closeBr)
          for (const c of label) {
            if (c !== '`' && c !== '*' && c !== '~') out += c
          }
          i = closePar + 1
          continue
        }
      }
    }
    // Skip bare URLs (`http://...`, `https://...`) so TTS does not spell out links
    if (line.startsWith('https://', i) || line.startsWith('http://', i)) {
      while (i < line.length && !/\s/.test(line[i])) i++
      continue
    }
    // Skip inline HTML tags `<...>`
    if (line[i] === '<') {
      const closeTag = line.indexOf('>', i + 1)
      if (closeTag > i && closeTag - i <= 48) {
        i = closeTag + 1
        continue
      }
    }
    const ch = line[i]
    if (ch === '`' || ch === '*' || ch === '~' || ch === '$') {
      i++
      continue
    }
    if (ch === '—' || ch === '–') {
      out += ', '
      i++
      continue
    }
    if (ch === '/' && i > 0 && i + 1 < line.length && line[i - 1] !== ' ' && line[i + 1] !== ' ') {
      out += ' or '
      i++
      continue
    }
    out += ch
    i++
  }
  return collapseSpaces(out)
}

function trimListPrefix(trimmed: string): string {
  let s = trimmed
  while (s.startsWith('#') || s.startsWith('>')) {
    s = s.slice(1).trimStart()
  }
  if (s.startsWith('- ') || s.startsWith('* ') || s.startsWith('+ ') || s.startsWith('• ')) {
    s = s.slice(2).trimStart()
  } else {
    // Strip leading numbered list marker like `1. ` or `2) `
    let idx = 0
    while (idx < s.length && s[idx] >= '0' && s[idx] <= '9') idx++
    if (idx > 0 && idx <= 3 && (s[idx] === '.' || s[idx] === ')') && s[idx + 1] === ' ') {
      s = s.slice(idx + 2).trimStart()
    }
  }
  if (s.startsWith('[ ] ') || s.startsWith('[x] ') || s.startsWith('[X] ')) {
    s = s.slice(4).trimStart()
  }
  return s.trim()
}

/**
 * Extracts clean, paragraph-preserving prose blocks from assistant output markdown:
 * strips `<thought>`/`<thinking>` blocks, fenced code blocks, markdown tables,
 * formatting syntax, and raw URLs while preserving paragraph boundaries for natural TTS pacing.
 */
export function extractSpokenParagraphs(markdown: string): string[] {
  if (!markdown || !markdown.trim()) return []
  let src = stripTaggedBlocks(markdown, '<thought>', '</thought>')
  src = stripTaggedBlocks(src, '<thinking>', '</thinking>')

  const paragraphs: string[] = []
  let currentLines: string[] = []
  let inFence = false

  const flushParagraph = () => {
    if (currentLines.length === 0) return
    paragraphs.push(currentLines.join(' '))
    currentLines = []
  }

  for (const rawLine of src.split('\n')) {
    const trimmed = (rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine).trim()
    if (trimmed.startsWith('```') || trimmed.startsWith('~~~')) {
      inFence = !inFence
      flushParagraph()
      continue
    }
    if (inFence) continue
    if (!trimmed) {
      flushParagraph()
      continue
    }

    // Skip horizontal rules & markdown table separator rows
    let allRuleChars = true
    for (const ch of trimmed) {
      if (ch !== '-' && ch !== '=' && ch !== '|' && ch !== ':' && ch !== ' ' && ch !== '_') {
        allRuleChars = false
        break
      }
    }
    if (allRuleChars) {
      flushParagraph()
      continue
    }

    // Skip markdown table rows (`| col | col |`) so TTS doesn't drone over raw pipe tables
    if (trimmed.startsWith('|') && trimmed.endsWith('|')) {
      flushParagraph()
      continue
    }

    const isHeading = trimmed.startsWith('#')
    if (isHeading) flushParagraph()

    const strippedPrefix = trimListPrefix(trimmed)
    if (!strippedPrefix) continue
    const cleaned = stripInlineMarkdownLine(strippedPrefix)
    if (!cleaned) continue

    const lastCh = cleaned[cleaned.length - 1]
    currentLines.push(isSentenceEndChar(lastCh) ? cleaned : `${cleaned}.`)
    if (isHeading) flushParagraph()
  }

  flushParagraph()
  return paragraphs.filter(hasSpeakableChar)
}

/**
 * Extracts clean, natural prose sentences from assistant output markdown alone:
 * strips `<thought>`/`<thinking>` blocks, fenced code blocks, markdown tables,
 * formatting syntax, and raw URLs so TTS speaks only the actual answer cleanly.
 */
export function extractSpokenMarkdown(markdown: string): string {
  return extractSpokenParagraphs(markdown).join('\n\n')
}

function splitLongClause(sentence: string, maxChars: number): string[] {
  if (sentence.length <= maxChars) return [sentence]
  const out: string[] = []
  let remaining = sentence.trim()
  while (remaining.length > maxChars) {
    let splitAt = -1
    for (const sep of ['; ', ': ', ', ']) {
      const idx = remaining.lastIndexOf(sep, maxChars)
      if (idx >= Math.floor(maxChars * 0.35)) {
        splitAt = idx + sep.length
        break
      }
    }
    if (splitAt < 0) {
      const spaceIdx = remaining.lastIndexOf(' ', maxChars)
      splitAt = spaceIdx > 24 ? spaceIdx + 1 : maxChars
    }
    const head = remaining.slice(0, splitAt).trim()
    if (head) out.push(head)
    remaining = remaining.slice(splitAt).trim()
  }
  if (remaining) out.push(remaining)
  return out
}

/**
 * Deterministically splits a single cleaned prose paragraph into speakable sentences
 * capped at `maxChars` without regular expressions.
 */
export function splitParagraphSentences(paragraph: string, maxChars = 190): string[] {
  const trimmed = paragraph.trim()
  if (!trimmed) return []

  const sentences: string[] = []
  let start = 0
  for (let i = 0; i < trimmed.length; i++) {
    const ch = trimmed[i]
    if (!isSentenceEndChar(ch)) continue

    // Keep decimal numbers (`3.14`) and version strings (`0.1.171`) intact
    if (ch === '.') {
      const prev = i > 0 ? trimmed[i - 1] : ''
      const next = i + 1 < trimmed.length ? trimmed[i + 1] : ''
      if (prev >= '0' && prev <= '9' && next >= '0' && next <= '9') continue
      // Keep common abbreviations (`Dr.`, `e.g.`, `v0.1`) intact
      const before = trimmed.slice(start, i)
      const lastSpace = before.lastIndexOf(' ')
      const word = (lastSpace >= 0 ? before.slice(lastSpace + 1) : before).toLowerCase()
      if (KNOWN_ABBREVIATIONS.has(word)) continue
      if (next && next !== ' ' && next !== '"' && next !== "'" && next !== ')' && next !== ']') {
        continue
      }
    }

    // Advance past trailing closing quotes/brackets or repeated punctuation (`?!`, `...`)
    let end = i + 1
    while (
      end < trimmed.length &&
      (isSentenceEndChar(trimmed[end]) ||
        trimmed[end] === '"' ||
        trimmed[end] === "'" ||
        trimmed[end] === ')' ||
        trimmed[end] === ']')
    ) {
      end++
    }
    const chunk = trimmed.slice(start, end).trim()
    if (chunk) {
      sentences.push(...splitLongClause(chunk, maxChars))
    }
    start = end
    while (start < trimmed.length && trimmed[start] === ' ') start++
    i = start - 1
  }

  if (start < trimmed.length) {
    const tail = trimmed.slice(start).trim()
    if (tail) sentences.push(...splitLongClause(tail, maxChars))
  }

  return sentences.filter(hasSpeakableChar)
}

/**
 * Splits assistant output markdown into short, speakable sentences (~40–190 chars each)
 * so sentence-by-sentence pipelined TTS starts speaking immediately instead of waiting
 * for the entire message to synthesize at once.
 */
export function splitSpokenSentences(markdown: string, maxChars = 190): string[] {
  const paragraphs = extractSpokenParagraphs(markdown)
  const sentences: string[] = []
  for (const para of paragraphs) {
    sentences.push(...splitParagraphSentences(para, maxChars))
  }
  return sentences
}

export interface ZenkoVoiceSynthesisOptions {
  signal?: AbortSignal
  provider?: string
  modelId?: string
  voice?: string
  rate?: number
}

function buildVoiceTtsBody(text: string, opts?: ZenkoVoiceSynthesisOptions): string {
  return JSON.stringify({
    text,
    ...(opts?.provider ? { provider: opts.provider } : {}),
    ...(opts?.modelId ? { model_id: opts.modelId } : {}),
    ...(opts?.voice ? { voice: opts.voice } : {}),
    ...(opts?.rate ? { rate: opts.rate } : {}),
  })
}

/**
 * Deterministic zero-regex Wispr-style text polish for committed dictation chunks:
 * cleans stray space before punctuation and capitalizes sentence starts when appending
 * into an empty or sentence-terminated prompt.
 */
export function polishDictationChunk(existingPrompt: string, rawChunk: string): string {
  const collapsed = collapseSpaces(rawChunk)
  if (!collapsed) return ''
  let out = ''
  for (let i = 0; i < collapsed.length; i++) {
    const ch = collapsed[i]
    if (
      ch === ' ' &&
      i + 1 < collapsed.length &&
      (collapsed[i + 1] === ',' ||
        collapsed[i + 1] === '.' ||
        collapsed[i + 1] === '?' ||
        collapsed[i + 1] === '!' ||
        collapsed[i + 1] === ';' ||
        collapsed[i + 1] === ':')
    ) {
      continue
    }
    out += ch
  }
  const prevTrim = existingPrompt.trimEnd()
  const needsCap =
    prevTrim.length === 0 ||
    prevTrim.endsWith('.') ||
    prevTrim.endsWith('!') ||
    prevTrim.endsWith('?') ||
    prevTrim.endsWith('\n')
  if (needsCap && out.length > 0) {
    const firstCode = out.charCodeAt(0)
    if (firstCode >= 0x61 && firstCode <= 0x7a) {
      out = out[0].toUpperCase() + out.slice(1)
    }
  }
  return out
}

export async function extractVoiceHttpError(res: Response): Promise<string> {
  let errText = `TTS HTTP ${res.status}`
  try {
    const j = await res.json()
    if (j?.error) errText = String(j.error)
  } catch {
    // ignore non-JSON error
  }
  return errText
}

/**
 * Fetches raw synthesized audio bytes from `/api/voice/tts` for direct Web Audio decoding
 * without intermediate object-URL churn.
 */
export async function synthesizeWithZenkoVoiceBytes(
  text: string,
  opts?: ZenkoVoiceSynthesisOptions,
): Promise<{ buffer: ArrayBuffer; contentType: string }> {
  const res = await fetch('/api/voice/tts', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    signal: opts?.signal,
    body: buildVoiceTtsBody(text, opts),
  })
  if (!res.ok) {
    throw new Error(await extractVoiceHttpError(res))
  }
  const contentType = res.headers.get('content-type') || 'audio/mpeg'
  const buffer = await res.arrayBuffer()
  return { buffer, contentType }
}

/**
 * Opens an incremental binary PCM stream from `/api/voice/tts/stream` (native Candle Kokoro-82M)
 * or falls back transparently to standard encoded audio if another provider responds.
 */
export async function openZenkoVoiceStream(
  text: string,
  opts?: ZenkoVoiceSynthesisOptions,
): Promise<Response> {
  const res = await fetch('/api/voice/tts/stream', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    signal: opts?.signal,
    body: buildVoiceTtsBody(text, opts),
  })
  if (!res.ok) {
    throw new Error(await extractVoiceHttpError(res))
  }
  return res
}

/**
 * Calls Zenko's backend `/api/voice/tts` (Built-in Pure-Rust Candle Kokoro-82M, Edge Neural,
 * Sarvam Bulbul, Deepgram Aura-2, OpenAI, or Custom Endpoint) and returns an audio object URL.
 */
export async function synthesizeWithZenkoVoice(
  text: string,
  opts?: ZenkoVoiceSynthesisOptions,
): Promise<string> {
  const { buffer, contentType } = await synthesizeWithZenkoVoiceBytes(text, opts)
  const blob = new Blob([buffer], { type: contentType })
  return URL.createObjectURL(blob)
}

function resolveAudioContextCtor(): typeof AudioContext | null {
  if (typeof window === 'undefined') return null
  return (
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext ||
    null
  )
}

/**
 * Synchronously creates and resumes an `AudioContext` inside a user gesture handler before any
 * async synthesis fetch, preventing WebKit/Safari/WebKitGTK `NotAllowedError` after slow TTS loads.
 */
export function unlockVoiceAudioContext(): AudioContext | null {
  const Ctor = resolveAudioContextCtor()
  if (!Ctor) return null
  try {
    const ctx = new Ctor()
    if (ctx.state === 'suspended') {
      void ctx.resume().catch(() => {})
    }
    return ctx
  } catch {
    return null
  }
}

export interface VoiceAudioPlaybackHandle {
  stop: () => void
}

/**
 * Plays synthesized WAV/MP3 audio bytes through a gesture-unlocked `AudioContext` (immune to
 * WebKit/Safari autoplay expiry after multi-second local inference), falling back to `<audio>`.
 */
export async function playVoiceAudioBytes(
  buffer: ArrayBuffer,
  contentType: string,
  unlockedCtx?: AudioContext | null,
): Promise<VoiceAudioPlaybackHandle> {
  const ctx = unlockedCtx && unlockedCtx.state !== 'closed' ? unlockedCtx : unlockVoiceAudioContext()
  if (ctx) {
    try {
      if (ctx.state === 'suspended') {
        await ctx.resume()
      }
      const decoded = await ctx.decodeAudioData(buffer.slice(0))
      const source = ctx.createBufferSource()
      source.buffer = decoded
      source.connect(ctx.destination)
      let stopped = false
      const cleanup = () => {
        if (stopped) return
        stopped = true
        try {
          source.onended = null
          source.stop()
        } catch {
          // already ended
        }
        try {
          source.disconnect()
        } catch {
          // ignore
        }
        void ctx.close().catch(() => {})
      }
      source.onended = cleanup
      source.start(0)
      return { stop: cleanup }
    } catch {
      void ctx.close().catch(() => {})
    }
  }

  const url = URL.createObjectURL(new Blob([buffer], { type: contentType }))
  const el = new Audio(url)
  let stopped = false
  const cleanup = () => {
    if (stopped) return
    stopped = true
    try {
      el.pause()
      el.src = ''
    } catch {
      // ignore
    }
    URL.revokeObjectURL(url)
  }
  el.onended = cleanup
  try {
    await el.play()
  } catch (err) {
    cleanup()
    throw err
  }
  return { stop: cleanup }
}

const PCM_WAV_WORKLET_SOURCE = `
class ZenkoPcmWavTap extends AudioWorkletProcessor {
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (ch && ch.length > 0) {
      const copy = new Float32Array(ch.length);
      copy.set(ch);
      this.port.postMessage(copy.buffer, [copy.buffer]);
    }
    return true;
  }
}
registerProcessor('zenko-pcm-wav-tap', ZenkoPcmWavTap);
`

function resampleMonoFloat32(
  chunks: Float32Array[],
  totalSamples: number,
  inputRate: number,
  targetRate: number,
): Float32Array {
  if (totalSamples === 0) return new Float32Array(0)
  const merged = new Float32Array(totalSamples)
  let offset = 0
  for (const c of chunks) {
    merged.set(c, offset)
    offset += c.length
  }
  if (inputRate === targetRate || inputRate <= 0) return merged
  const ratio = inputRate / targetRate
  const outLen = Math.max(1, Math.floor(totalSamples / ratio))
  const out = new Float32Array(outLen)
  if (ratio >= 1) {
    // Anti-alias box-average decimation (prevents high-frequency foldover into 16 kHz STT).
    for (let i = 0; i < outLen; i++) {
      const start = Math.floor(i * ratio)
      const end = Math.min(totalSamples, Math.max(start + 1, Math.floor((i + 1) * ratio)))
      let sum = 0
      for (let j = start; j < end; j++) sum += merged[j]
      out[i] = sum / (end - start)
    }
    return out
  }
  for (let i = 0; i < outLen; i++) {
    const srcPos = i * ratio
    const idx = Math.floor(srcPos)
    const frac = srcPos - idx
    const a = merged[idx] ?? 0
    const b = merged[Math.min(totalSamples - 1, idx + 1)] ?? a
    out[i] = a + (b - a) * frac
  }
  return out
}

export interface PcmWavRecorder {
  readonly analyser: AnalyserNode
  readonly state: 'recording' | 'paused' | 'inactive'
  pause: () => void
  resume: () => void
  stop: () => Blob
  dispose: () => void
}

/**
 * Pure Web Audio 16 kHz mono PCM WAV recorder (`AudioWorkletNode` with `ScriptProcessorNode`
 * fallback). Works natively in WebKitGTK/Tauri, Safari, Chrome, and Firefox with zero
 * `MediaRecorder` codec failures or WebM/Opus re-decoding overhead.
 */
export async function createPcmWavRecorder(
  stream: MediaStream,
  targetSampleRate = 16000,
): Promise<PcmWavRecorder> {
  const Ctor = resolveAudioContextCtor()
  if (!Ctor) {
    throw new Error('Web Audio API unavailable in this browser.')
  }
  const ctx = new Ctor()
  if (ctx.state === 'suspended') {
    await ctx.resume().catch(() => {})
  }

  const source = ctx.createMediaStreamSource(stream)
  const analyser = ctx.createAnalyser()
  analyser.fftSize = 128
  analyser.smoothingTimeConstant = 0.72
  const silentGain = ctx.createGain()
  silentGain.gain.value = 0

  const chunks: Float32Array[] = []
  let totalSamples = 0
  let state: 'recording' | 'paused' | 'inactive' = 'recording'
  let workletNode: AudioWorkletNode | null = null
  let scriptNode: ScriptProcessorNode | null = null

  const pushChunk = (samples: Float32Array) => {
    if (state !== 'recording' || samples.length === 0) return
    chunks.push(samples)
    totalSamples += samples.length
  }

  source.connect(analyser)
  let workletAttached = false
  if (ctx.audioWorklet && typeof AudioWorkletNode !== 'undefined') {
    const modUrl = URL.createObjectURL(
      new Blob([PCM_WAV_WORKLET_SOURCE], { type: 'application/javascript' }),
    )
    try {
      await ctx.audioWorklet.addModule(modUrl)
      workletNode = new AudioWorkletNode(ctx, 'zenko-pcm-wav-tap')
      workletNode.port.onmessage = (ev: MessageEvent<ArrayBuffer>) => {
        if (ev.data instanceof ArrayBuffer) {
          pushChunk(new Float32Array(ev.data))
        }
      }
      analyser.connect(workletNode)
      workletNode.connect(silentGain)
      silentGain.connect(ctx.destination)
      workletAttached = true
    } catch {
      workletAttached = false
    } finally {
      URL.revokeObjectURL(modUrl)
    }
  }

  if (!workletAttached) {
    scriptNode = ctx.createScriptProcessor(4096, 1, 1)
    scriptNode.onaudioprocess = (ev) => {
      const input = ev.inputBuffer.getChannelData(0)
      if (input.length > 0) {
        const copy = new Float32Array(input.length)
        copy.set(input)
        pushChunk(copy)
      }
    }
    analyser.connect(scriptNode)
    scriptNode.connect(silentGain)
    silentGain.connect(ctx.destination)
  }

  const teardown = () => {
    if (state === 'inactive') return
    state = 'inactive'
    try {
      if (workletNode) {
        workletNode.port.onmessage = null
        workletNode.disconnect()
      }
      if (scriptNode) {
        scriptNode.onaudioprocess = null
        scriptNode.disconnect()
      }
      analyser.disconnect()
      source.disconnect()
      silentGain.disconnect()
    } catch {
      // ignore disconnect errors
    }
    void ctx.close().catch(() => {})
  }

  return {
    analyser,
    get state() {
      return state
    },
    pause() {
      if (state === 'recording') state = 'paused'
    },
    resume() {
      if (state === 'paused') state = 'recording'
    },
    stop() {
      const sampleRate = ctx.sampleRate || targetSampleRate
      teardown()
      const pcm = resampleMonoFloat32(chunks, totalSamples, sampleRate, targetSampleRate)
      chunks.length = 0
      totalSamples = 0
      return encodePcm16MonoWav(pcm, targetSampleRate)
    },
    dispose() {
      teardown()
      chunks.length = 0
      totalSamples = 0
    },
  }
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
  opts?: { provider?: string; modelId?: string; language?: string },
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
        ...(opts?.modelId ? { model_id: opts.modelId } : {}),
        ...(opts?.language ? { language: opts.language } : {}),
      }),
    },
  )
}
