'use client'

import { useCallback, useEffect, useRef, useState } from 'react'
import { Loader2, Mic, Square } from 'lucide-react'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import {
  getCachedVoiceConfig,
  loadVoiceConfig,
  subscribeVoiceConfig,
  transcribeAudioBlob,
  type VoiceConfigState,
} from '@/lib/voice'
import { cn } from '@/lib/utils'

export type VoiceMicVariant = 'ghost_icon' | 'soft_pill' | 'accent_orb' | 'waveform_pill'

interface BrowserSpeechRecognition {
  lang: string
  continuous: boolean
  interimResults: boolean
  onresult: ((event: any) => void) | null
  onerror: ((event: any) => void) | null
  onend: (() => void) | null
  start: () => void
  stop: () => void
}

function getSpeechRecognitionCtor(): (new () => BrowserSpeechRecognition) | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as Record<string, any>
  return w.SpeechRecognition || w.webkitSpeechRecognition || null
}

function resolveBrowserRecognitionLang(lang: string): string {
  switch (lang) {
    case 'ta':
    case 'ta-IN':
      return 'ta-IN'
    case 'en-IN':
      return 'en-IN'
    case 'en':
    case 'en-US':
      return 'en-US'
    default:
      return typeof navigator !== 'undefined' && navigator.language ? navigator.language : 'en-US'
  }
}

function formatRecTime(secs: number): string {
  const m = Math.floor(secs / 60)
  const s = secs % 60
  return `${m}:${String(s).padStart(2, '0')}`
}

/**
 * Dual-engine Chat Composer Speech-to-Text Microphone button:
 * - `browser`: instant live streaming SpeechRecognition (English & Tamil `ta-IN`).
 * - `groq` / `sarvam` / `deepgram` / `local_server` / `openai`: captures mic audio via
 *   `MediaRecorder` and transcribes through Zenko's pure-Rust `/api/voice/stt` backend.
 */
export function VoiceMicButton({
  variant = 'ghost_icon',
  className,
  disabled = false,
  previewRecording = false,
  onTranscript,
  onNotify,
}: {
  variant?: VoiceMicVariant | string
  className?: string
  disabled?: boolean
  previewRecording?: boolean
  onTranscript: (text: string, autoSend: boolean) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}) {
  const [voiceCfg, setVoiceCfg] = useState<VoiceConfigState>(getCachedVoiceConfig)
  const [recording, setRecording] = useState(false)
  const [transcribing, setTranscribing] = useState(false)
  const [elapsedSec, setElapsedSec] = useState(0)

  const recognitionRef = useRef<BrowserSpeechRecognition | null>(null)
  const mediaRecRef = useRef<MediaRecorder | null>(null)
  const mediaStreamRef = useRef<MediaStream | null>(null)
  const chunksRef = useRef<Blob[]>([])
  const timerRef = useRef<number | undefined>(undefined)

  useEffect(() => {
    const unsub = subscribeVoiceConfig(setVoiceCfg)
    void loadVoiceConfig()
    return unsub
  }, [])

  useEffect(() => {
    if (!recording) {
      window.clearInterval(timerRef.current)
      setElapsedSec(0)
      return
    }
    const started = Date.now()
    timerRef.current = window.setInterval(() => {
      setElapsedSec(Math.floor((Date.now() - started) / 1000))
    }, 300)
    return () => window.clearInterval(timerRef.current)
  }, [recording])

  const cleanupMedia = useCallback(() => {
    try {
      mediaStreamRef.current?.getTracks().forEach((t) => t.stop())
    } catch {
      // ignore
    }
    mediaStreamRef.current = null
    mediaRecRef.current = null
  }, [])

  useEffect(() => {
    return () => {
      try {
        recognitionRef.current?.stop()
      } catch {
        // ignore
      }
      cleanupMedia()
    }
  }, [cleanupMedia])

  const stopRecording = useCallback(() => {
    if (recognitionRef.current) {
      try {
        recognitionRef.current.stop()
      } catch {
        // ignore
      }
      recognitionRef.current = null
      setRecording(false)
      return
    }
    if (mediaRecRef.current && mediaRecRef.current.state !== 'inactive') {
      mediaRecRef.current.stop()
    }
    setRecording(false)
  }, [])

  const startRecording = useCallback(async () => {
    if (disabled || transcribing) return
    const cfg = await loadVoiceConfig()

    // Mode 1: Browser Live Web Speech Recognition
    if (cfg.stt_provider === 'browser') {
      const Ctor = getSpeechRecognitionCtor()
      if (!Ctor) {
        onNotify?.(
          'Browser SpeechRecognition unavailable here — switch STT provider to Groq Whisper, Sarvam, or Local CPU in Settings -> Voice.',
          'error',
        )
        return
      }
      try {
        const rec = new Ctor()
        rec.lang = resolveBrowserRecognitionLang(cfg.stt_language)
        rec.continuous = false
        rec.interimResults = false
        rec.onresult = (event: any) => {
          const parts: string[] = []
          for (let i = event.resultIndex ?? 0; i < (event.results?.length ?? 0); i++) {
            const alt = event.results[i]?.[0]
            if (alt?.transcript) parts.push(String(alt.transcript).trim())
          }
          const combined = parts.join(' ').trim()
          if (combined) {
            onTranscript(combined, Boolean(cfg.auto_send_after_dictation))
          }
        }
        rec.onerror = (event: any) => {
          const code = event?.error || 'mic error'
          if (code !== 'no-speech' && code !== 'aborted') {
            onNotify?.(`Dictation error: ${code}`, 'error')
          }
          setRecording(false)
          recognitionRef.current = null
        }
        rec.onend = () => {
          setRecording(false)
          recognitionRef.current = null
        }
        recognitionRef.current = rec
        setRecording(true)
        rec.start()
      } catch (e: any) {
        onNotify?.(e?.message || 'Could not start browser dictation', 'error')
        setRecording(false)
      }
      return
    }

    // Mode 2: Real Microphone Recording -> Zenko Rust `/api/voice/stt` (Groq / Sarvam / Deepgram / Local CPU)
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      onNotify?.('Microphone access is unavailable in this browser context.', 'error')
      return
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      mediaStreamRef.current = stream
      chunksRef.current = []
      const mimeType =
        typeof MediaRecorder !== 'undefined' && MediaRecorder.isTypeSupported('audio/webm;codecs=opus')
          ? 'audio/webm;codecs=opus'
          : typeof MediaRecorder !== 'undefined' && MediaRecorder.isTypeSupported('audio/webm')
            ? 'audio/webm'
            : ''
      const recorder = mimeType ? new MediaRecorder(stream, { mimeType }) : new MediaRecorder(stream)
      recorder.ondataavailable = (ev) => {
        if (ev.data && ev.data.size > 0) chunksRef.current.push(ev.data)
      }
      recorder.onstop = async () => {
        const recordedMime = recorder.mimeType || 'audio/webm'
        const blob = new Blob(chunksRef.current, { type: recordedMime })
        chunksRef.current = []
        cleanupMedia()
        if (blob.size < 256) return
        setTranscribing(true)
        try {
          const res = await transcribeAudioBlob(blob, {
            provider: cfg.stt_provider,
            language: cfg.stt_language,
          })
          if (res.text?.trim()) {
            onTranscript(res.text.trim(), Boolean(cfg.auto_send_after_dictation))
          } else {
            onNotify?.('No speech detected in recording.', 'info')
          }
        } catch (err: any) {
          onNotify?.(err?.message || 'Transcription failed — check Settings -> Voice', 'error')
        } finally {
          setTranscribing(false)
        }
      }
      mediaRecRef.current = recorder
      setRecording(true)
      recorder.start()
    } catch (e: any) {
      cleanupMedia()
      onNotify?.(e?.message || 'Microphone permission denied', 'error')
      setRecording(false)
    }
  }, [cleanupMedia, disabled, onNotify, onTranscript, transcribing])

  const isActive = recording || previewRecording
  const normalizedVariant: VoiceMicVariant =
    variant === 'soft_pill' || variant === 'accent_orb' || variant === 'waveform_pill'
      ? variant
      : 'ghost_icon'

  const providerLabel =
    voiceCfg.stt_provider === 'groq'
      ? 'Groq Whisper'
      : voiceCfg.stt_provider === 'sarvam'
        ? 'Sarvam Tamil/EN'
        : voiceCfg.stt_provider === 'deepgram'
          ? 'Deepgram Nova-3'
          : voiceCfg.stt_provider === 'local_server'
            ? 'Local CPU STT'
            : voiceCfg.stt_provider === 'openai'
              ? 'OpenAI STT'
              : 'Browser Live'

  const tipLabel = transcribing
    ? `Transcribing via ${providerLabel}…`
    : isActive
      ? 'Stop voice recording'
      : `Voice dictation (${providerLabel})`

  return (
    <Tooltip content={tipLabel}>
      <button
        type="button"
        disabled={disabled || transcribing}
        aria-label={tipLabel}
        aria-pressed={isActive}
        data-slot="prompt-voice-mic"
        data-mic-variant={normalizedVariant}
        data-recording={isActive ? 'true' : undefined}
        onClick={() => {
          if (previewRecording) return
          if (recording) stopRecording()
          else void startRecording()
        }}
        className={cn(
          'inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 transition-all outline-none disabled:cursor-not-allowed disabled:opacity-50',
          normalizedVariant === 'ghost_icon' &&
            'size-8 rounded-full text-[var(--muted)] hover:bg-chatcn-fill-hover hover:text-[var(--fg)]',
          normalizedVariant === 'soft_pill' &&
            'h-8 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/55',
          normalizedVariant === 'accent_orb' &&
            'size-8 rounded-full border border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_22%,var(--surface))]',
          normalizedVariant === 'waveform_pill' &&
            'h-8 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/55',
          isActive &&
            'border-[var(--accent)]! bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))]! text-[var(--accent)]! px-2.5 w-auto',
          className,
        )}
      >
        {transcribing ? (
          <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
        ) : isActive ? (
          <>
            <span className="inline-flex h-3 items-end gap-[2px]" aria-hidden="true">
              <span className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]" />
              <span
                className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                style={{ animationDelay: '150ms' }}
              />
              <span
                className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                style={{ animationDelay: '300ms' }}
              />
            </span>
            <span className="font-mono text-[10.5px] tabular-nums">
              {formatRecTime(previewRecording ? 4 : elapsedSec)}
            </span>
            <Square className="size-2.5 fill-current" />
          </>
        ) : (
          <>
            <Mic className="size-4" />
            {normalizedVariant === 'soft_pill' ? <span>Voice</span> : null}
            {normalizedVariant === 'waveform_pill' ? (
              <span className="inline-flex h-2.5 items-end gap-[2px] opacity-65" aria-hidden="true">
                <span className="h-[45%] w-[2px] rounded-full bg-current" />
                <span className="h-[85%] w-[2px] rounded-full bg-current" />
                <span className="h-[55%] w-[2px] rounded-full bg-current" />
              </span>
            ) : null}
          </>
        )}
      </button>
    </Tooltip>
  )
}
