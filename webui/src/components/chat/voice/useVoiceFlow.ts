'use client'

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  buildVoiceLiveWsUrl,
  getCachedVoiceConfig,
  loadVoiceConfig,
  subscribeVoiceConfig,
  type VoiceConfigState,
} from '@/lib/voice'
import { bargeInStopAll } from '@/lib/voice-bus'
import {
  STT_PROVIDER_LABELS,
  deterministicWaveArray,
} from '@/components/chat/voice/useVoiceRecorder'

export type VoiceFlowPhase = 'idle' | 'connecting' | 'listening' | 'flushing'

export interface VoiceFlowController {
  phase: VoiceFlowPhase
  isActive: boolean
  speaking: boolean
  elapsedMs: number
  level: number
  bins: number[]
  interimText: string
  committedWordCount: number
  utteranceEndCount: number
  latencyMs: number | null
  transport: string
  turnDetector: string | null
  providerLabel: string
  voiceCfg: VoiceConfigState
  setAssistantPlaying: (playing: boolean) => void
  start: () => Promise<void>
  stop: (discard?: boolean) => void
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

const TARGET_SAMPLE_RATE = 16_000
const FRAME_SAMPLES = 1_600 // 100 ms @ 16 kHz = 3,200 bytes binary PCM16
const BAR_COUNT = 16
const METER_INTERVAL_MS = 80
const STOP_FLUSH_TIMEOUT_MS = 3_500

const BROWSER_LANG_MAP: Record<string, string> = {
  ta: 'ta-IN',
  'ta-IN': 'ta-IN',
  'en-IN': 'en-IN',
  en: 'en-US',
  'en-US': 'en-US',
}

/**
 * Self-contained AudioWorkletProcessor downsampling hardware mic audio (44.1/48 kHz)
 * with anti-alias box-averaging directly to 16 kHz mono little-endian Int16 PCM frames
 * (1600 samples = 100 ms) in the real-time audio thread with zero WAV/base64 overhead.
 */
const PCM16_WORKLET_SOURCE = `
class ZenkoPcm16Worklet extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const opts = (options && options.processorOptions) || {};
    this.targetRate = opts.targetRate || 16000;
    this.frameSamples = opts.frameSamples || 1600;
    this.ratio = sampleRate / this.targetRate;
    this.accSum = 0;
    this.accWeight = 0;
    this.out = new Int16Array(this.frameSamples);
    this.outIdx = 0;
  }
  process(inputs) {
    const input = inputs[0];
    if (!input || !input[0]) return true;
    const ch = input[0];
    const len = ch.length;
    const ratio = this.ratio;
    for (let i = 0; i < len; i++) {
      this.accSum += ch[i];
      this.accWeight += 1;
      if (this.accWeight >= ratio) {
        const s = this.accSum / this.accWeight;
        this.accSum = 0;
        this.accWeight -= ratio;
        const clamped = s < -1 ? -1 : s > 1 ? 1 : s;
        this.out[this.outIdx++] = clamped < 0 ? (clamped * 32768) | 0 : (clamped * 32767) | 0;
        if (this.outIdx >= this.frameSamples) {
          const sendBuf = this.out;
          this.out = new Int16Array(this.frameSamples);
          this.outIdx = 0;
          this.port.postMessage(sendBuf.buffer, [sendBuf.buffer]);
        }
      }
    }
    return true;
  }
}
registerProcessor('zenko-pcm16-worklet', ZenkoPcm16Worklet);
`

function getSpeechRecognitionCtor(): (new () => BrowserSpeechRecognition) | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as Record<string, any>
  return w.SpeechRecognition || w.webkitSpeechRecognition || null
}

function resolveBrowserLang(lang: string): string {
  if (BROWSER_LANG_MAP[lang]) return BROWSER_LANG_MAP[lang]
  return typeof navigator !== 'undefined' && navigator.language ? navigator.language : 'en-US'
}

function countWords(text: string): number {
  const trimmed = text.trim()
  return trimmed ? trimmed.split(/\s+/).length : 0
}

function idleBars(): number[] {
  return Array.from({ length: BAR_COUNT }, () => 0.16)
}

export interface UseVoiceFlowOptions {
  disabled?: boolean
  /** Called immediately whenever finalized words lock in (Native Rust LocalAgreement-2, Deepgram final, or Browser final). */
  onCommitDelta: (delta: string) => void
  /** Called when Voice Flow completes and `auto_send_after_dictation` is enabled with non-empty speech. */
  onAutoSend?: () => void
  /** Called when ATD-Nano detects a real user barge-in interruption while the assistant is speaking. */
  onBargeIn?: () => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}

/**
 * Real-time **Voice Flow** streaming speech-to-text controller.
 *
 * Streams raw 16 kHz mono PCM16 binary frames via `AudioWorklet` over `/api/voice/stt/live`
 * directly into Zenko's native Rust VAD + Candle Whisper / Deepgram WS / Groq LocalAgreement-2
 * engine, committing words live into the composer while rendering unconfirmed tail words inline.
 */
export function useVoiceFlow({
  disabled = false,
  onCommitDelta,
  onAutoSend,
  onBargeIn,
  onNotify,
}: UseVoiceFlowOptions): VoiceFlowController {
  const [voiceCfg, setVoiceCfg] = useState<VoiceConfigState>(getCachedVoiceConfig)
  const [phase, setPhase] = useState<VoiceFlowPhase>('idle')
  const [speaking, setSpeaking] = useState(false)
  const [elapsedMs, setElapsedMs] = useState(0)
  const [level, setLevel] = useState(0)
  const [bins, setBins] = useState<number[]>(idleBars)
  const [interimText, setInterimText] = useState('')
  const [committedWordCount, setCommittedWordCount] = useState(0)
  const [utteranceEndCount, setUtteranceEndCount] = useState(0)
  const [latencyMs, setLatencyMs] = useState<number | null>(null)
  const [transport, setTransport] = useState('')
  const [turnDetector, setTurnDetector] = useState<string | null>(null)

  const wsRef = useRef<WebSocket | null>(null)
  const streamRef = useRef<MediaStream | null>(null)
  const audioCtxRef = useRef<AudioContext | null>(null)
  const workletNodeRef = useRef<AudioWorkletNode | null>(null)
  const scriptNodeRef = useRef<ScriptProcessorNode | null>(null)
  const analyserRef = useRef<AnalyserNode | null>(null)
  const workletUrlRef = useRef<string | null>(null)
  const recognitionRef = useRef<BrowserSpeechRecognition | null>(null)
  const startedAtRef = useRef(0)
  const meterTimerRef = useRef<number | undefined>(undefined)
  const flushTimerRef = useRef<number | undefined>(undefined)
  const simTickRef = useRef(0)
  const discardedRef = useRef(false)
  const committedAnyRef = useRef(false)
  const autoSendCfgRef = useRef(false)
  const interimRef = useRef('')

  const onCommitDeltaRef = useRef(onCommitDelta)
  onCommitDeltaRef.current = onCommitDelta
  const onAutoSendRef = useRef(onAutoSend)
  onAutoSendRef.current = onAutoSend
  const onBargeInRef = useRef(onBargeIn)
  onBargeInRef.current = onBargeIn
  const onNotifyRef = useRef(onNotify)
  onNotifyRef.current = onNotify

  const setAssistantPlaying = useCallback((playing: boolean) => {
    const ws = wsRef.current
    if (ws && ws.readyState === WebSocket.OPEN) {
      try {
        ws.send(JSON.stringify({ type: 'assistant_state', playing }))
      } catch {
        // ignore
      }
    }
  }, [])

  useEffect(() => {
    const unsub = subscribeVoiceConfig(setVoiceCfg)
    void loadVoiceConfig()
    return unsub
  }, [])

  const stopAudioCapture = useCallback(() => {
    if (meterTimerRef.current !== undefined) {
      window.clearInterval(meterTimerRef.current)
      meterTimerRef.current = undefined
    }
    try {
      workletNodeRef.current?.port.close()
      workletNodeRef.current?.disconnect()
    } catch {
      // ignore
    }
    workletNodeRef.current = null
    try {
      scriptNodeRef.current?.disconnect()
    } catch {
      // ignore
    }
    scriptNodeRef.current = null
    analyserRef.current = null
    if (audioCtxRef.current) {
      try {
        void audioCtxRef.current.close()
      } catch {
        // ignore
      }
      audioCtxRef.current = null
    }
    if (workletUrlRef.current) {
      try {
        URL.revokeObjectURL(workletUrlRef.current)
      } catch {
        // ignore
      }
      workletUrlRef.current = null
    }
    try {
      streamRef.current?.getTracks().forEach((t) => t.stop())
    } catch {
      // ignore
    }
    streamRef.current = null
  }, [])

  const resetToIdle = useCallback(
    (triggerAutoSend = false) => {
      if (flushTimerRef.current !== undefined) {
        window.clearTimeout(flushTimerRef.current)
        flushTimerRef.current = undefined
      }
      stopAudioCapture()
      if (wsRef.current) {
        const ws = wsRef.current
        wsRef.current = null
        ws.onopen = null
        ws.onmessage = null
        ws.onerror = null
        ws.onclose = null
        try {
          if (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING) {
            ws.close()
          }
        } catch {
          // ignore
        }
      }
      if (recognitionRef.current) {
        const rec = recognitionRef.current
        recognitionRef.current = null
        rec.onresult = null
        rec.onerror = null
        rec.onend = null
        try {
          rec.abort ? rec.abort() : rec.stop()
        } catch {
          // ignore
        }
      }
      interimRef.current = ''
      setInterimText('')
      setSpeaking(false)
      setLevel(0)
      setBins(idleBars())
      setPhase('idle')
      if (triggerAutoSend && !discardedRef.current && committedAnyRef.current && autoSendCfgRef.current) {
        window.setTimeout(() => onAutoSendRef.current?.(), 50)
      }
    },
    [stopAudioCapture],
  )

  useEffect(() => {
    return () => {
      resetToIdle(false)
    }
  }, [resetToIdle])

  // Reactive visual meter while listening
  useEffect(() => {
    if (phase !== 'listening' && phase !== 'connecting') {
      if (meterTimerRef.current !== undefined) {
        window.clearInterval(meterTimerRef.current)
        meterTimerRef.current = undefined
      }
      return
    }
    const freqBuf = analyserRef.current ? new Uint8Array(analyserRef.current.frequencyBinCount) : null
    const timeBuf = analyserRef.current ? new Uint8Array(analyserRef.current.fftSize) : null

    meterTimerRef.current = window.setInterval(() => {
      setElapsedMs(Date.now() - startedAtRef.current)
      simTickRef.current += 0.38
      const analyser = analyserRef.current
      if (analyser && freqBuf && timeBuf) {
        analyser.getByteTimeDomainData(timeBuf)
        let sumSq = 0
        for (let i = 0; i < timeBuf.length; i++) {
          const norm = (timeBuf[i] - 128) / 128
          sumSq += norm * norm
        }
        const rms = Math.min(1, Math.sqrt(sumSq / timeBuf.length) * 3.6)
        const nextLevel = Math.max(0.08, rms)
        analyser.getByteFrequencyData(freqBuf)
        const usable = Math.max(1, Math.floor(freqBuf.length * 0.72))
        const nextBins: number[] = []
        for (let i = 0; i < BAR_COUNT; i++) {
          const idx = Math.min(usable - 1, Math.floor((i / BAR_COUNT) * usable))
          const val = freqBuf[idx] / 255
          nextBins.push(Math.min(1, Math.max(0.14, val * 1.15 + nextLevel * 0.28)))
        }
        setLevel(nextLevel)
        setBins(nextBins)
      } else {
        setBins(deterministicWaveArray(BAR_COUNT, simTickRef.current))
      }
    }, METER_INTERVAL_MS)

    return () => {
      if (meterTimerRef.current !== undefined) {
        window.clearInterval(meterTimerRef.current)
        meterTimerRef.current = undefined
      }
    }
  }, [phase])

  const commitChunk = useCallback((raw: string) => {
    const clean = raw.trim()
    if (!clean || discardedRef.current) return
    committedAnyRef.current = true
    setCommittedWordCount((c) => c + countWords(clean))
    onCommitDeltaRef.current(clean)
  }, [])

  const stop = useCallback(
    (discard = false) => {
      discardedRef.current = discard
      if (recognitionRef.current) {
        const rec = recognitionRef.current
        recognitionRef.current = null
        if (!discard && interimRef.current.trim()) {
          commitChunk(interimRef.current)
        }
        try {
          discard && rec.abort ? rec.abort() : rec.stop()
        } catch {
          // ignore
        }
        resetToIdle(!discard)
        return
      }

      stopAudioCapture()
      const ws = wsRef.current
      if (!ws || discard || ws.readyState !== WebSocket.OPEN) {
        resetToIdle(false)
        return
      }

      setPhase('flushing')
      try {
        ws.send(JSON.stringify({ type: 'stop' }))
      } catch {
        resetToIdle(!discard)
        return
      }
      if (flushTimerRef.current !== undefined) window.clearTimeout(flushTimerRef.current)
      flushTimerRef.current = window.setTimeout(() => {
        if (!discardedRef.current && interimRef.current.trim()) {
          commitChunk(interimRef.current)
        }
        resetToIdle(!discardedRef.current)
      }, STOP_FLUSH_TIMEOUT_MS)
    },
    [commitChunk, resetToIdle, stopAudioCapture],
  )

  const start = useCallback(async () => {
    if (disabled || phase !== 'idle') return
    // Instant Gemini/Siri-style barge-in: smoothly fade out any active Read Aloud playback.
    bargeInStopAll()
    const cfg = await loadVoiceConfig()
    discardedRef.current = false
    committedAnyRef.current = false
    autoSendCfgRef.current = Boolean(cfg.auto_send_after_dictation)
    interimRef.current = ''
    setInterimText('')
    setCommittedWordCount(0)
    setUtteranceEndCount(0)
    setLatencyMs(null)
    setSpeaking(false)
    setElapsedMs(0)
    startedAtRef.current = Date.now()

    // Tier 3: Instant client-side Browser SpeechRecognition (commits words live on every final phrase)
    if (cfg.stt_provider === 'browser') {
      const Ctor = getSpeechRecognitionCtor()
      if (!Ctor) {
        onNotifyRef.current?.(
          'Browser SpeechRecognition unavailable here — switch STT provider to Built-in Rust Whisper, Deepgram, or Groq in Settings -> Speech-to-Text.',
          'error',
        )
        return
      }
      try {
        const rec = new Ctor()
        rec.lang = resolveBrowserLang(cfg.stt_language)
        rec.continuous = true
        rec.interimResults = true
        setTransport('browser_speech')
        rec.onresult = (event: any) => {
          let interim = ''
          for (let i = event.resultIndex ?? 0; i < (event.results?.length ?? 0); i++) {
            const res = event.results[i]
            const txt = String(res?.[0]?.transcript || '').trim()
            if (!txt) continue
            if (res.isFinal) {
              commitChunk(txt)
              setUtteranceEndCount((c) => c + 1)
            } else {
              interim = interim ? `${interim} ${txt}` : txt
            }
          }
          setSpeaking(Boolean(interim))
          interimRef.current = interim
          setInterimText(interim)
        }
        rec.onerror = (event: any) => {
          const code = event?.error || 'mic error'
          if (code !== 'no-speech' && code !== 'aborted') {
            onNotifyRef.current?.(`Voice Flow error: ${code}`, 'error')
          }
          resetToIdle(false)
        }
        rec.onend = () => {
          if (recognitionRef.current === rec) {
            recognitionRef.current = null
            if (!discardedRef.current && interimRef.current.trim()) {
              commitChunk(interimRef.current)
            }
            resetToIdle(!discardedRef.current)
          }
        }
        recognitionRef.current = rec
        setPhase('listening')
        rec.start()
      } catch (err: any) {
        onNotifyRef.current?.(err?.message || 'Could not start Browser Voice Flow', 'error')
        resetToIdle(false)
      }
      return
    }

    // Tier 1 & 2: Native Rust Binary PCM16 WebSocket (`/api/voice/stt/live`)
    if (typeof navigator === 'undefined' || !navigator.mediaDevices?.getUserMedia) {
      onNotifyRef.current?.('Microphone access is unavailable in this browser context.', 'error')
      return
    }

    setPhase('connecting')
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          channelCount: 1,
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      })
      streamRef.current = stream

      const wsUrl = buildVoiceLiveWsUrl({
        provider: cfg.stt_provider,
        language: cfg.stt_language,
        cleanFillers: cfg.stt_clean_fillers !== false,
      })
      const ws = new WebSocket(wsUrl)
      ws.binaryType = 'arraybuffer'
      wsRef.current = ws

      const startAudioPipeline = async () => {
        const AudioCtx =
          window.AudioContext ||
          (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
        if (!AudioCtx) {
          throw new Error('Web Audio API unavailable in this browser.')
        }
        const ctx = new AudioCtx()
        if (ctx.state === 'suspended') {
          await ctx.resume().catch(() => {})
        }
        audioCtxRef.current = ctx
        const source = ctx.createMediaStreamSource(stream)
        const analyser = ctx.createAnalyser()
        analyser.fftSize = 64
        analyser.smoothingTimeConstant = 0.7
        source.connect(analyser)
        analyserRef.current = analyser

        const sendPcmBuffer = (buf: ArrayBuffer) => {
          if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
            wsRef.current.send(buf)
          }
        }

        if (ctx.audioWorklet && typeof AudioWorkletNode !== 'undefined') {
          const blob = new Blob([PCM16_WORKLET_SOURCE], { type: 'application/javascript' })
          const url = URL.createObjectURL(blob)
          workletUrlRef.current = url
          await ctx.audioWorklet.addModule(url)
          const worklet = new AudioWorkletNode(ctx, 'zenko-pcm16-worklet', {
            numberOfInputs: 1,
            numberOfOutputs: 0,
            channelCount: 1,
            processorOptions: {
              targetRate: TARGET_SAMPLE_RATE,
              frameSamples: FRAME_SAMPLES,
            },
          })
          worklet.port.onmessage = (ev) => {
            if (ev.data instanceof ArrayBuffer) {
              sendPcmBuffer(ev.data)
            }
          }
          source.connect(worklet)
          workletNodeRef.current = worklet
        } else {
          // Fallback linear resampler when AudioWorklet is unavailable on plain HTTP
          const proc = ctx.createScriptProcessor(4096, 1, 1)
          const ratio = ctx.sampleRate / TARGET_SAMPLE_RATE
          let frac = 0
          let acc = new Int16Array(FRAME_SAMPLES)
          let accIdx = 0
          proc.onaudioprocess = (ev) => {
            const ch = ev.inputBuffer.getChannelData(0)
            let pos = frac
            while (pos < ch.length) {
              const i0 = Math.floor(pos)
              const i1 = i0 + 1 < ch.length ? i0 + 1 : i0
              const t = pos - i0
              const s = ch[i0] * (1 - t) + ch[i1] * t
              const clamped = s < -1 ? -1 : s > 1 ? 1 : s
              acc[accIdx++] = clamped < 0 ? (clamped * 32768) | 0 : (clamped * 32767) | 0
              if (accIdx >= FRAME_SAMPLES) {
                const ready = acc
                acc = new Int16Array(FRAME_SAMPLES)
                accIdx = 0
                sendPcmBuffer(ready.buffer)
              }
              pos += ratio
            }
            frac = pos - ch.length
          }
          source.connect(proc)
          proc.connect(ctx.destination)
          scriptNodeRef.current = proc
        }
      }

      ws.onmessage = (ev) => {
        if (typeof ev.data !== 'string') return
        let msg: any
        try {
          msg = JSON.parse(ev.data)
        } catch {
          return
        }
        switch (msg.type) {
          case 'ready': {
            setTransport(String(msg.transport || 'native_rust_pcm'))
            setTurnDetector(typeof msg.turn_detector === 'string' ? msg.turn_detector : null)
            setPhase('listening')
            void startAudioPipeline().catch((err: any) => {
              onNotifyRef.current?.(err?.message || 'Audio pipeline failed to start', 'error')
              resetToIdle(false)
            })
            break
          }
          case 'vad': {
            setSpeaking(Boolean(msg.speaking))
            break
          }
          case 'turn': {
            if (msg.stop_playback === true) {
              bargeInStopAll()
              onBargeInRef.current?.()
            }
            break
          }
          case 'delta': {
            if (typeof msg.latency_ms === 'number' && msg.latency_ms > 0) {
              setLatencyMs(msg.latency_ms)
            }
            if (typeof msg.speaking === 'boolean') {
              setSpeaking(msg.speaking)
            }
            if (typeof msg.committed === 'string' && msg.committed.trim()) {
              commitChunk(msg.committed)
            }
            const nextInterim = typeof msg.interim === 'string' ? msg.interim : ''
            interimRef.current = nextInterim
            setInterimText(nextInterim)
            if (msg.utterance_end === true) {
              setUtteranceEndCount((c) => c + 1)
            }
            break
          }
          case 'final': {
            if (typeof msg.committed === 'string' && msg.committed.trim()) {
              commitChunk(msg.committed)
            }
            resetToIdle(!discardedRef.current)
            break
          }
          case 'error': {
            onNotifyRef.current?.(
              String(msg.message || 'Voice Flow connection error — check Settings -> Speech-to-Text'),
              'error',
            )
            resetToIdle(false)
            break
          }
        }
      }

      ws.onerror = () => {
        if (wsRef.current === ws) {
          onNotifyRef.current?.('Voice Flow WebSocket disconnected.', 'error')
          resetToIdle(false)
        }
      }

      ws.onclose = () => {
        if (wsRef.current === ws) {
          resetToIdle(!discardedRef.current)
        }
      }
    } catch (err: any) {
      onNotifyRef.current?.(err?.message || 'Microphone permission denied', 'error')
      resetToIdle(false)
    }
  }, [commitChunk, disabled, phase, resetToIdle])

  const toggle = useCallback(() => {
    if (phase === 'idle') {
      void start()
    } else if (phase === 'listening' || phase === 'connecting') {
      stop(false)
    }
  }, [phase, start, stop])

  const providerLabel = useMemo(
    () => STT_PROVIDER_LABELS[voiceCfg.stt_provider] ?? 'Built-in Rust',
    [voiceCfg.stt_provider],
  )

  return {
    phase,
    isActive: phase !== 'idle',
    speaking,
    elapsedMs,
    level,
    bins,
    interimText,
    committedWordCount,
    utteranceEndCount,
    latencyMs,
    transport,
    turnDetector,
    providerLabel,
    voiceCfg,
    setAssistantPlaying,
    start,
    stop,
    toggle,
  }
}
