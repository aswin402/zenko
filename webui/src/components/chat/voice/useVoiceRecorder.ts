'use client'

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  getCachedVoiceConfig,
  loadVoiceConfig,
  subscribeVoiceConfig,
  transcribeAudioBlob,
  type VoiceConfigState,
} from '@/lib/voice'
import { bargeInStopAll } from '@/lib/voice-bus'

export type VoiceRecorderPhase =
  | 'idle'
  | 'recording'
  | 'paused'
  | 'review'
  | 'transcribing'
  | 'sent'

export interface VoiceReviewRecording {
  blob: Blob
  url: string | null
  durationMs: number
  peaks: number[]
}

export interface VoiceRecorderController {
  phase: VoiceRecorderPhase
  elapsedMs: number
  elapsedSec: number
  level: number
  bins: number[]
  history: number[]
  interimText: string
  review: VoiceReviewRecording | null
  voiceCfg: VoiceConfigState
  providerLabel: string
  canPause: boolean
  start: () => Promise<void>
  pause: () => void
  resume: () => void
  stop: (confirm?: boolean) => void
  discard: () => void
  submitReview: () => Promise<void>
  toggle: () => void
}

interface BrowserSpeechRecognition {
  lang: string
  continuous: boolean
  interimResults: boolean
  onresult: ((event: any) => void) | null
  onerror: ((event: any) => void) | null
  onend: (() => void) | null
  start: () => void
  stop: () => void
  abort?: () => void
}

const BIN_COUNT = 32
const HISTORY_COUNT = 44
const REVIEW_PEAKS_COUNT = 32
const SAMPLE_INTERVAL_MS = 75
const SENT_FLASH_MS = 1100

export const STT_PROVIDER_LABELS: Record<string, string> = {
  native_rust: 'Local Rust Whisper',
  groq: 'Groq Whisper',
  sarvam: 'Sarvam Tamil/EN',
  deepgram: 'Deepgram Nova-3',
  local_server: 'Local STT Server',
  openai: 'OpenAI STT',
  browser: 'Browser Live',
}

const BROWSER_LANG_MAP: Record<string, string> = {
  ta: 'ta-IN',
  'ta-IN': 'ta-IN',
  'en-IN': 'en-IN',
  en: 'en-US',
  'en-US': 'en-US',
}

/**
 * Deterministic organic voice wave envelope (zero Math.random — 100% SSR/hydration safe).
 */
export function deterministicWaveBar(index: number, count: number, phase = 0): number {
  const pos = count > 1 ? index / (count - 1) : 0.5
  const envelope = Math.sin(pos * Math.PI) * 0.62 + 0.38
  const h1 = Math.abs(Math.sin((index + 1) * 1.15 + phase * 0.72))
  const h2 = Math.abs(Math.cos((index + 2) * 0.67 - phase * 0.44))
  return Math.min(1, Math.max(0.14, envelope * (0.32 + 0.68 * (h1 * 0.6 + h2 * 0.4))))
}

export function deterministicWaveArray(count: number, phase = 0): number[] {
  return Array.from({ length: count }, (_, i) => deterministicWaveBar(i, count, phase))
}

export function formatVoiceClock(ms: number, padMinutes = false): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000))
  const mins = Math.floor(totalSec / 60)
  const secs = totalSec % 60
  const mStr = padMinutes ? String(mins).padStart(2, '0') : String(mins)
  return `${mStr}:${String(secs).padStart(2, '0')}`
}

function getSpeechRecognitionCtor(): (new () => BrowserSpeechRecognition) | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as Record<string, any>
  return w.SpeechRecognition || w.webkitSpeechRecognition || null
}

function resolveBrowserRecognitionLang(lang: string): string {
  if (BROWSER_LANG_MAP[lang]) return BROWSER_LANG_MAP[lang]
  return typeof navigator !== 'undefined' && navigator.language ? navigator.language : 'en-US'
}

function downsamplePeaks(levels: number[], targetCount = REVIEW_PEAKS_COUNT): number[] {
  if (levels.length === 0) return deterministicWaveArray(targetCount, 1.4)
  const out: number[] = []
  for (let i = 0; i < targetCount; i++) {
    const start = Math.floor((i / targetCount) * levels.length)
    const end = Math.max(start + 1, Math.floor(((i + 1) / targetCount) * levels.length))
    let peak = 0
    for (let j = start; j < end && j < levels.length; j++) {
      if (levels[j] > peak) peak = levels[j]
    }
    out.push(peak)
  }
  const maxVal = Math.max(...out, 0.15)
  return out.map((v) => Math.min(1, Math.max(0.16, 0.16 + (v / maxVal) * 0.84)))
}

function idleBins(): number[] {
  return Array.from({ length: BIN_COUNT }, () => 0.14)
}

function idleHistory(): number[] {
  return Array.from({ length: HISTORY_COUNT }, () => 0.12)
}

export interface UseVoiceRecorderOptions {
  disabled?: boolean
  /** When true (e.g. Tweenly AI Recorder), stopping audio capture enters scrubbable playback review unless auto-send is enabled. */
  enableReview?: boolean
  onTranscript: (text: string, autoSend: boolean) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}

/**
 * Unified dual-engine Chat Composer STT & live Web Audio AnalyserNode recorder hook.
 *
 * Powers both compact toolbar triggers (`VoiceMicButton`) and full-composer voice decks
 * (`BeUI Voice Note`, `Full-Composer Voice Deck`, `Assistant-UI Composer Voice`,
 * `Tweenly AI Recorder`) from a single synchronized recording state machine.
 */
export function useVoiceRecorder({
  disabled = false,
  enableReview = false,
  onTranscript,
  onNotify,
}: UseVoiceRecorderOptions): VoiceRecorderController {
  const [voiceCfg, setVoiceCfg] = useState<VoiceConfigState>(getCachedVoiceConfig)
  const [phase, setPhase] = useState<VoiceRecorderPhase>('idle')
  const [elapsedMs, setElapsedMs] = useState(0)
  const [level, setLevel] = useState(0)
  const [bins, setBins] = useState<number[]>(idleBins)
  const [history, setHistory] = useState<number[]>(idleHistory)
  const [interimText, setInterimText] = useState('')
  const [review, setReview] = useState<VoiceReviewRecording | null>(null)
  const [canPause, setCanPause] = useState(false)

  const recognitionRef = useRef<BrowserSpeechRecognition | null>(null)
  const mediaRecRef = useRef<MediaRecorder | null>(null)
  const mediaStreamRef = useRef<MediaStream | null>(null)
  const audioCtxRef = useRef<AudioContext | null>(null)
  const analyserRef = useRef<AnalyserNode | null>(null)
  const chunksRef = useRef<Blob[]>([])
  const collectedLevelsRef = useRef<number[]>([])
  const finalBrowserTranscriptRef = useRef('')
  const interimBrowserTranscriptRef = useRef('')
  const cancelRef = useRef(false)
  const baseElapsedMsRef = useRef(0)
  const segStartMsRef = useRef(0)
  const simTickRef = useRef(0)
  const reviewUrlRef = useRef<string | null>(null)
  const sentTimerRef = useRef<number | undefined>(undefined)
  const sampleTimerRef = useRef<number | undefined>(undefined)
  const enableReviewRef = useRef(enableReview)
  enableReviewRef.current = enableReview

  useEffect(() => {
    const unsub = subscribeVoiceConfig(setVoiceCfg)
    void loadVoiceConfig()
    return unsub
  }, [])

  const revokeReviewUrl = useCallback(() => {
    if (reviewUrlRef.current) {
      try {
        URL.revokeObjectURL(reviewUrlRef.current)
      } catch {
        // ignore
      }
      reviewUrlRef.current = null
    }
  }, [])

  const stopAudioMeter = useCallback(() => {
    if (sampleTimerRef.current !== undefined) {
      window.clearInterval(sampleTimerRef.current)
      sampleTimerRef.current = undefined
    }
    analyserRef.current = null
    if (audioCtxRef.current) {
      try {
        void audioCtxRef.current.close()
      } catch {
        // ignore
      }
      audioCtxRef.current = null
    }
  }, [])

  const cleanupMedia = useCallback(() => {
    stopAudioMeter()
    try {
      mediaStreamRef.current?.getTracks().forEach((t) => t.stop())
    } catch {
      // ignore
    }
    mediaStreamRef.current = null
    mediaRecRef.current = null
    setCanPause(false)
  }, [stopAudioMeter])

  const flashSent = useCallback(() => {
    setPhase('sent')
    if (sentTimerRef.current !== undefined) window.clearTimeout(sentTimerRef.current)
    sentTimerRef.current = window.setTimeout(() => {
      setPhase((curr) => (curr === 'sent' ? 'idle' : curr))
    }, SENT_FLASH_MS)
  }, [])

  const runTranscribe = useCallback(
    async (blob: Blob, cfg: VoiceConfigState) => {
      if (blob.size < 256) {
        setPhase('idle')
        return
      }
      setPhase('transcribing')
      try {
        const res = await transcribeAudioBlob(blob, {
          provider: cfg.stt_provider,
          language: cfg.stt_language,
        })
        if (res.text?.trim()) {
          onTranscript(res.text.trim(), Boolean(cfg.auto_send_after_dictation))
          flashSent()
        } else {
          onNotify?.('No speech detected in recording.', 'info')
          setPhase('idle')
        }
      } catch (err: any) {
        onNotify?.(err?.message || 'Transcription failed — check Settings -> Speech-to-Text', 'error')
        setPhase('idle')
      }
    },
    [flashSent, onNotify, onTranscript],
  )

  useEffect(() => {
    if (phase !== 'recording') {
      if (sampleTimerRef.current !== undefined) {
        window.clearInterval(sampleTimerRef.current)
        sampleTimerRef.current = undefined
      }
      return
    }
    const freqBuf = analyserRef.current ? new Uint8Array(analyserRef.current.frequencyBinCount) : null
    const timeBuf = analyserRef.current ? new Uint8Array(analyserRef.current.fftSize) : null

    sampleTimerRef.current = window.setInterval(() => {
      const nowMs = baseElapsedMsRef.current + (Date.now() - segStartMsRef.current)
      setElapsedMs(nowMs)
      simTickRef.current += 0.35

      const analyser = analyserRef.current
      if (analyser && freqBuf && timeBuf) {
        analyser.getByteTimeDomainData(timeBuf)
        let sumSq = 0
        for (let i = 0; i < timeBuf.length; i++) {
          const norm = (timeBuf[i] - 128) / 128
          sumSq += norm * norm
        }
        const rms = Math.min(1, Math.sqrt(sumSq / timeBuf.length) * 3.4)
        const nextLevel = Math.max(0.08, rms)

        analyser.getByteFrequencyData(freqBuf)
        const nextBins: number[] = []
        const usableBins = Math.max(1, Math.floor(freqBuf.length * 0.72))
        for (let i = 0; i < BIN_COUNT; i++) {
          const idx = Math.min(usableBins - 1, Math.floor((i / BIN_COUNT) * usableBins))
          const val = freqBuf[idx] / 255
          const smooth = Math.min(1, Math.max(0.14, val * 1.15 + nextLevel * 0.25))
          nextBins.push(smooth)
        }
        collectedLevelsRef.current.push(nextLevel)
        setLevel(nextLevel)
        setBins(nextBins)
        setHistory((prev) => [...prev.slice(1), nextLevel])
      } else {
        const tick = simTickRef.current
        const nextBins = deterministicWaveArray(BIN_COUNT, tick)
        const nextLevel = deterministicWaveBar(Math.floor(BIN_COUNT / 2), BIN_COUNT, tick)
        collectedLevelsRef.current.push(nextLevel)
        setLevel(nextLevel)
        setBins(nextBins)
        setHistory((prev) => [...prev.slice(1), nextLevel])
      }
    }, SAMPLE_INTERVAL_MS)

    return () => {
      if (sampleTimerRef.current !== undefined) {
        window.clearInterval(sampleTimerRef.current)
        sampleTimerRef.current = undefined
      }
    }
  }, [phase])

  useEffect(() => {
    return () => {
      if (sentTimerRef.current !== undefined) window.clearTimeout(sentTimerRef.current)
      try {
        recognitionRef.current?.stop()
      } catch {
        // ignore
      }
      cleanupMedia()
      revokeReviewUrl()
    }
  }, [cleanupMedia, revokeReviewUrl])

  const discard = useCallback(() => {
    cancelRef.current = true
    setInterimText('')
    finalBrowserTranscriptRef.current = ''
    interimBrowserTranscriptRef.current = ''
    if (recognitionRef.current) {
      try {
        if (recognitionRef.current.abort) recognitionRef.current.abort()
        else recognitionRef.current.stop()
      } catch {
        // ignore
      }
      recognitionRef.current = null
    }
    if (mediaRecRef.current && mediaRecRef.current.state !== 'inactive') {
      try {
        mediaRecRef.current.stop()
      } catch {
        // ignore
      }
    }
    cleanupMedia()
    revokeReviewUrl()
    setReview(null)
    setElapsedMs(0)
    setLevel(0)
    setBins(idleBins())
    setHistory(idleHistory())
    setPhase('idle')
  }, [cleanupMedia, revokeReviewUrl])

  const stop = useCallback(
    (confirm = true) => {
      if (!confirm) {
        discard()
        return
      }
      cancelRef.current = false
      if (recognitionRef.current) {
        const rec = recognitionRef.current
        recognitionRef.current = null
        try {
          rec.stop()
        } catch {
          // ignore
        }
        return
      }
      if (mediaRecRef.current && mediaRecRef.current.state !== 'inactive') {
        try {
          if (mediaRecRef.current.state === 'paused') {
            mediaRecRef.current.resume()
          }
          mediaRecRef.current.stop()
        } catch {
          cleanupMedia()
          setPhase('idle')
        }
        return
      }
      setPhase('idle')
    },
    [cleanupMedia, discard],
  )

  const pause = useCallback(() => {
    const rec = mediaRecRef.current
    if (!rec || rec.state !== 'recording') return
    try {
      rec.pause()
      baseElapsedMsRef.current += Date.now() - segStartMsRef.current
      setElapsedMs(baseElapsedMsRef.current)
      setPhase('paused')
    } catch {
      // ignore
    }
  }, [])

  const resume = useCallback(() => {
    const rec = mediaRecRef.current
    if (!rec || rec.state !== 'paused') return
    try {
      rec.resume()
      segStartMsRef.current = Date.now()
      setPhase('recording')
    } catch {
      // ignore
    }
  }, [])

  const submitReview = useCallback(async () => {
    if (!review) return
    const blob = review.blob
    bargeInStopAll()
    const cfg = await loadVoiceConfig()
    revokeReviewUrl()
    setReview(null)
    setElapsedMs(0)
    await runTranscribe(blob, cfg)
  }, [review, revokeReviewUrl, runTranscribe])

  const start = useCallback(async () => {
    if (disabled || phase === 'recording' || phase === 'paused' || phase === 'transcribing') return
    bargeInStopAll()
    const cfg = await loadVoiceConfig()
    revokeReviewUrl()
    setReview(null)
    setInterimText('')
    finalBrowserTranscriptRef.current = ''
    interimBrowserTranscriptRef.current = ''
    collectedLevelsRef.current = []
    cancelRef.current = false
    baseElapsedMsRef.current = 0
    segStartMsRef.current = Date.now()
    setElapsedMs(0)
    setHistory(idleHistory())
    setBins(idleBins())

    // Mode 1: Browser Live Web Speech Recognition
    if (cfg.stt_provider === 'browser') {
      const Ctor = getSpeechRecognitionCtor()
      if (!Ctor) {
        onNotify?.(
          'Browser SpeechRecognition unavailable here — switch STT provider to Native Rust Whisper or Groq in Settings -> Speech-to-Text.',
          'error',
        )
        return
      }
      try {
        const rec = new Ctor()
        rec.lang = resolveBrowserRecognitionLang(cfg.stt_language)
        rec.continuous = true
        rec.interimResults = true
        rec.onresult = (event: any) => {
          let finalStr = finalBrowserTranscriptRef.current
          let interimStr = ''
          for (let i = event.resultIndex ?? 0; i < (event.results?.length ?? 0); i++) {
            const res = event.results[i]
            const text = String(res?.[0]?.transcript || '').trim()
            if (!text) continue
            if (res.isFinal) {
              finalStr = finalStr ? `${finalStr} ${text}` : text
            } else {
              interimStr = interimStr ? `${interimStr} ${text}` : text
            }
          }
          finalBrowserTranscriptRef.current = finalStr
          interimBrowserTranscriptRef.current = interimStr
          setInterimText([finalStr, interimStr].filter(Boolean).join(' ').trim())
        }
        rec.onerror = (event: any) => {
          const code = event?.error || 'mic error'
          if (code !== 'no-speech' && code !== 'aborted') {
            onNotify?.(`Dictation error: ${code}`, 'error')
          }
          recognitionRef.current = null
          setPhase('idle')
          setInterimText('')
        }
        rec.onend = () => {
          recognitionRef.current = null
          const combined = [
            finalBrowserTranscriptRef.current,
            interimBrowserTranscriptRef.current,
          ]
            .filter(Boolean)
            .join(' ')
            .trim()
          finalBrowserTranscriptRef.current = ''
          interimBrowserTranscriptRef.current = ''
          setInterimText('')
          if (!cancelRef.current && combined) {
            onTranscript(combined, Boolean(cfg.auto_send_after_dictation))
            flashSent()
          } else {
            setPhase('idle')
          }
        }
        recognitionRef.current = rec
        setCanPause(false)
        setPhase('recording')
        rec.start()
      } catch (e: any) {
        onNotify?.(e?.message || 'Could not start browser dictation', 'error')
        setPhase('idle')
      }
      return
    }

    // Mode 2: Real Microphone Audio -> AnalyserNode + MediaRecorder -> Zenko Rust `/api/voice/stt`
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      onNotify?.('Microphone access is unavailable in this browser context.', 'error')
      return
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      mediaStreamRef.current = stream
      chunksRef.current = []

      // Attach live Web Audio AnalyserNode for reactive frequency bars
      try {
        const AudioCtx =
          window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
        if (AudioCtx) {
          const ctx = new AudioCtx()
          if (ctx.state === 'suspended') {
            await ctx.resume().catch(() => {})
          }
          const source = ctx.createMediaStreamSource(stream)
          const analyser = ctx.createAnalyser()
          analyser.fftSize = 128
          analyser.smoothingTimeConstant = 0.72
          source.connect(analyser)
          audioCtxRef.current = ctx
          analyserRef.current = analyser
        }
      } catch {
        // Fallback to smooth animated wave if AudioContext is blocked
      }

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
        const wasCancelled = cancelRef.current
        const totalDurationMs =
          baseElapsedMsRef.current + (segStartMsRef.current ? Date.now() - segStartMsRef.current : 0)
        const recordedMime = recorder.mimeType || 'audio/webm'
        const blob = new Blob(chunksRef.current, { type: recordedMime })
        const peaks = downsamplePeaks(collectedLevelsRef.current)
        chunksRef.current = []
        collectedLevelsRef.current = []
        cleanupMedia()

        if (wasCancelled || blob.size < 256) {
          setPhase('idle')
          return
        }

        if (enableReviewRef.current && !cfg.auto_send_after_dictation) {
          const url = typeof URL !== 'undefined' ? URL.createObjectURL(blob) : null
          reviewUrlRef.current = url
          setReview({ blob, url, durationMs: Math.max(1000, totalDurationMs), peaks })
          setPhase('review')
          return
        }

        await runTranscribe(blob, cfg)
      }

      mediaRecRef.current = recorder
      setCanPause(typeof recorder.pause === 'function')
      segStartMsRef.current = Date.now()
      setPhase('recording')
      recorder.start()
    } catch (e: any) {
      cleanupMedia()
      onNotify?.(e?.message || 'Microphone permission denied', 'error')
      setPhase('idle')
    }
  }, [cleanupMedia, disabled, flashSent, onNotify, onTranscript, phase, revokeReviewUrl, runTranscribe])

  const toggle = useCallback(() => {
    if (phase === 'recording' || phase === 'paused') {
      stop(true)
    } else if (phase === 'review') {
      void submitReview()
    } else if (phase === 'idle' || phase === 'sent') {
      void start()
    }
  }, [phase, start, stop, submitReview])

  const providerLabel = useMemo(
    () => STT_PROVIDER_LABELS[voiceCfg.stt_provider] ?? 'Browser Live',
    [voiceCfg.stt_provider],
  )

  return {
    phase,
    elapsedMs,
    elapsedSec: Math.floor(elapsedMs / 1000),
    level,
    bins,
    history,
    interimText,
    review,
    voiceCfg,
    providerLabel,
    canPause,
    start,
    pause,
    resume,
    stop,
    discard,
    submitReview,
    toggle,
  }
}
