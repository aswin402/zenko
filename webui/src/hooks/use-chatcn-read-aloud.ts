"use client"

import * as React from "react"
import { AdaptiveTtsPlayer } from "@/lib/tts-pipeline"
import {
  claimReadAloud,
  releaseReadAloud,
  updateReadAloud,
} from "@/lib/voice-bus"
import {
  extractSpokenMarkdown,
  getTtsPlaybackProfile,
  loadVoiceConfig,
  splitParagraphSentences,
  splitSpokenSentences,
  unlockVoiceAudioContext,
} from "@/lib/voice"

/* -------------------------------------------------------------------------------------------------
 * Types
 * -----------------------------------------------------------------------------------------------*/

export type ReadAloudStatus = "idle" | "loading" | "playing" | "paused" | "error"

/** When a sentence is spoken in the audio, in seconds. Index-aligned with `splitSentences`. */
export interface ReadAloudTiming {
  start: number
  end: number
}

/** What `onSynthesize` may return: a URL, or a URL with sentence timings. */
export interface ReadAloudSynthesis {
  url: string
  timings?: ReadAloudTiming[]
}

export interface ReadAloudSentence {
  text: string
  /** Character offsets in the source text. */
  start: number
  end: number
}

export interface UseChatcnReadAloudOptions {
  /** The assistant output markdown. Cleaned so only output prose is read aloud seamlessly. */
  text: string
  /** A ready audio URL. Wins over `onSynthesize`, adaptive pipeline, and speech. */
  src?: string
  /** Sentence timings for `src`, for highlighting the sentence being read. */
  timings?: ReadAloudTiming[]
  /** Active Zenko TTS provider ID (selects declarative concurrency, chunk budget & PCM streaming profile). */
  provider?: string
  /** Use Zenko's adaptive progressive chunker + gapless Web Audio / PCM streaming pipeline directly. */
  useAdaptivePipeline?: boolean
  /** Custom synthesis callback for non-default backends (automatically chunked & scheduled gaplessly). */
  onSynthesize?: (
    text: string,
    options: { signal: AbortSignal },
  ) => Promise<string | ReadAloudSynthesis>
  /** Use the browser's Web Speech API when there is no audio. Default true. */
  speech?: boolean
  /** BCP 47 language for speech, for example `en-GB`. */
  lang?: string
  /** Preferred speech voice name, if installed. */
  voice?: string
  rate?: number
  defaultRate?: number
  onRateChange?: (rate: number) => void
  /** The sentence being read changed. `-1` when nothing is being read. */
  onSentenceChange?: (index: number) => void
  onEnd?: () => void
  onError?: (error: Error) => void
}

export interface UseChatcnReadAloudResult {
  status: ReadAloudStatus
  /** 0 to 1. */
  progress: number
  /** Seconds read so far. */
  elapsed: number
  /** Total length in seconds when known. */
  duration?: number
  rate: number
  setRate: (rate: number) => void
  /** Zero-based index of the sentence currently being spoken, or -1. */
  sentence: number
  /** Total speakable sentences extracted from output markdown. */
  sentenceCount: number
  sentences: ReadAloudSentence[]
  /** False when there is no audio and the browser has no speech engine. */
  supported: boolean
  engine: "audio" | "speech" | null
  error?: string
  play: () => void
  pause: () => void
  toggle: () => void
  /** Stop and go back to idle. Pass `smoothFade = true` for click-free 40ms barge-in fade. */
  stop: (smoothFade?: boolean) => void
  retry: () => void
  /** Skip forward/backward by `delta` sentences/chunks. */
  seekSentence: (delta: number) => void
  /** Samples live WebAudio output spectrum (`0..1`) for real-time audio-reactive visualizers. */
  getAudioLevels: (binCount?: number) => number[]
}

/* -------------------------------------------------------------------------------------------------
 * Sentences (Intl.Segmenter with zero-regex deterministic fallback)
 * -----------------------------------------------------------------------------------------------*/

/** Splits text into sentences with character offsets. Uses `Intl.Segmenter` where available. */
export function splitSentences(text: string, locale?: string): ReadAloudSentence[] {
  const out: ReadAloudSentence[] = []
  const push = (start: number, end: number) => {
    const raw = text.slice(start, end)
    const lead = raw.length - raw.trimStart().length
    const trimmed = raw.trim()
    if (trimmed)
      out.push({ text: trimmed, start: start + lead, end: start + lead + trimmed.length })
  }
  const Segmenter = (
    Intl as unknown as {
      Segmenter?: new (
        l?: string,
        o?: { granularity: "sentence" },
      ) => { segment: (t: string) => Iterable<{ segment: string; index: number }> }
    }
  ).Segmenter
  if (Segmenter) {
    for (const s of new Segmenter(locale, { granularity: "sentence" }).segment(text))
      push(s.index, s.index + s.segment.length)
    return out
  }
  let searchFrom = 0
  for (const piece of splitParagraphSentences(text, Math.max(256, text.length))) {
    const idx = text.indexOf(piece, searchFrom)
    const start = idx >= 0 ? idx : searchFrom
    out.push({ text: piece, start, end: start + piece.length })
    searchFrom = start + piece.length
  }
  return out
}

function revokeIfBlob(url?: string) {
  if (url && url.startsWith("blob:")) {
    try {
      URL.revokeObjectURL(url)
    } catch {
      // ignore
    }
  }
}

function speechAvailable() {
  return typeof window !== "undefined" && "speechSynthesis" in window
}

function webAudioAvailable() {
  if (typeof window === "undefined") return false
  const w = window as unknown as {
    AudioContext?: unknown
    webkitAudioContext?: unknown
  }
  return Boolean(w.AudioContext || w.webkitAudioContext)
}

/* -------------------------------------------------------------------------------------------------
 * Hook
 * -----------------------------------------------------------------------------------------------*/

/**
 * Read an assistant message aloud from cleaned output markdown:
 * - With `useAdaptivePipeline` or `onSynthesize` (+ Web Audio API): runs Zenko's progressive
 *   sentence/paragraph chunker + provider-aware bounded sliding-window prefetcher + gapless
 *   Web Audio scheduler (with native Candle Kokoro incremental PCM streaming for sub-second TTFA
 *   and zero extra local RAM).
 * - With static `src`: plays the provided audio URL directly.
 * - With neither: speaks cleaned markdown sentences through the browser Web Speech API.
 */
export function useChatcnReadAloud({
  text,
  src,
  timings: timingsProp,
  provider,
  useAdaptivePipeline = false,
  onSynthesize,
  speech = true,
  lang,
  voice,
  rate: rateProp,
  defaultRate = 1,
  onRateChange,
  onSentenceChange,
  onEnd,
  onError,
}: UseChatcnReadAloudOptions): UseChatcnReadAloudResult {
  const [status, setStatus] = React.useState<ReadAloudStatus>("idle")
  const [progress, setProgress] = React.useState(0)
  const [elapsed, setElapsed] = React.useState(0)
  const [duration, setDuration] = React.useState<number>()
  const [error, setError] = React.useState<string>()
  const [innerRate, setInnerRate] = React.useState(defaultRate)
  const [sentence, setSentence] = React.useState(-1)
  const [canSpeak, setCanSpeak] = React.useState(false)
  const rate = rateProp ?? innerRate
  const instanceId = React.useId()

  const sentences = React.useMemo(() => splitSentences(text, lang), [text, lang])
  const cleanedText = React.useMemo(() => extractSpokenMarkdown(text), [text])
  const spokenQueue = React.useMemo(() => splitSpokenSentences(text), [text])
  const hasBackendAudio = Boolean(src || useAdaptivePipeline || onSynthesize)
  const engine: "audio" | "speech" | null = hasBackendAudio
    ? "audio"
    : speech && canSpeak
      ? "speech"
      : null

  React.useEffect(() => setCanSpeak(speechAvailable()), [])

  const latest = React.useRef({
    onSentenceChange,
    onEnd,
    onError,
    onSynthesize,
    provider,
    useAdaptivePipeline,
    rate,
    text,
    cleanedText,
    spokenQueue,
    voice,
    lang,
  })
  latest.current = {
    onSentenceChange,
    onEnd,
    onError,
    onSynthesize,
    provider,
    useAdaptivePipeline,
    rate,
    text,
    cleanedText,
    spokenQueue,
    voice,
    lang,
  }

  const audio = React.useRef<HTMLAudioElement | null>(null)
  const playerRef = React.useRef<AdaptiveTtsPlayer | null>(null)
  const resolved = React.useRef<{ url: string; timings?: ReadAloudTiming[] } | null>(null)
  const abort = React.useRef<AbortController | null>(null)
  const speechPos = React.useRef({ index: 0, char: 0 })
  const speechToken = React.useRef(0)
  const clock = React.useRef({ base: 0, since: 0 })
  const startTimer = React.useRef(0)

  const sentenceRef = React.useRef(-1)
  const report = React.useCallback((index: number) => {
    if (sentenceRef.current === index) return
    sentenceRef.current = index
    setSentence(index)
    latest.current.onSentenceChange?.(index)
  }, [])

  const fail = React.useCallback((message: string) => {
    setStatus("error")
    setError(message)
    latest.current.onError?.(new Error(message))
  }, [])

  /* ------------------------------ direct <Audio> URL path ------------------------------ */

  const timingsRef = React.useRef(timingsProp)
  timingsRef.current = resolved.current?.timings ?? timingsProp

  const ensureAudio = React.useCallback(
    (url: string) => {
      if (audio.current && audio.current.src === new URL(url, location.href).href)
        return audio.current
      audio.current?.pause()
      const el = new Audio(url)
      el.preload = "auto"
      el.playbackRate = latest.current.rate
      el.addEventListener("loadedmetadata", () => {
        if (Number.isFinite(el.duration)) setDuration(el.duration)
      })
      el.addEventListener("playing", () => setStatus("playing"))
      el.addEventListener("ended", () => {
        setStatus("idle")
        setProgress(0)
        setElapsed(0)
        report(-1)
        latest.current.onEnd?.()
      })
      el.addEventListener("error", () =>
        fail("The audio could not load. Check your voice settings, then retry."),
      )
      audio.current = el
      return el
    },
    [fail, report],
  )

  React.useEffect(() => {
    if (engine !== "audio" || status !== "playing" || playerRef.current) return
    let raf = 0
    const tick = () => {
      const el = audio.current
      if (el) {
        const d = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : 0
        setElapsed(el.currentTime)
        setProgress(d ? el.currentTime / d : 0)
        const t = timingsRef.current
        if (t) report(t.findIndex((s) => el.currentTime >= s.start && el.currentTime < s.end))
      }
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [engine, status, report])

  const playAdaptivePipeline = React.useCallback(async () => {
    setError(undefined)
    if (!latest.current.cleanedText) {
      fail("Nothing speakable in output markdown.")
      return
    }

    if (playerRef.current) {
      await playerRef.current.play()
      return
    }

    // Unlock Web Audio synchronously inside the user gesture before awaiting config/synthesis.
    const preUnlockedCtx = unlockVoiceAudioContext()
    setStatus("loading")
    // Ensure backend declarative playback profiles are loaded before planning chunks.
    await loadVoiceConfig()
    const profile = getTtsPlaybackProfile(latest.current.provider)
    const player = new AdaptiveTtsPlayer({
      markdown: latest.current.text,
      profile,
      provider: latest.current.provider,
      voice: latest.current.voice,
      rate: latest.current.rate,
      audioContext: preUnlockedCtx,
      customSynthesize: latest.current.useAdaptivePipeline ? undefined : latest.current.onSynthesize,
      callbacks: {
        onStatusChange: (next) => setStatus(next),
        onProgress: ({ elapsed: el, progress: prog, duration: dur, sentenceIndex }) => {
          setElapsed(el)
          setProgress(prog)
          if (dur !== undefined) setDuration(dur)
          report(sentenceIndex)
        },
        onEnd: () => {
          report(-1)
          latest.current.onEnd?.()
        },
        onError: (msg) => {
          setStatus("error")
          setError(msg)
          latest.current.onError?.(new Error(msg))
        },
      },
    })
    playerRef.current = player
    await player.play()
  }, [fail, report])

  const playAudio = React.useCallback(async () => {
    setError(undefined)
    if (!src && (latest.current.useAdaptivePipeline || latest.current.onSynthesize) && webAudioAvailable()) {
      await playAdaptivePipeline()
      return
    }

    let source = src ? { url: src, timings: timingsProp } : resolved.current
    if (!source && latest.current.onSynthesize) {
      const speakBody = latest.current.cleanedText
      if (!speakBody) {
        fail("Nothing speakable in output markdown.")
        return
      }
      setStatus("loading")
      abort.current?.abort()
      const controller = new AbortController()
      abort.current = controller
      try {
        const result = await latest.current.onSynthesize(speakBody, { signal: controller.signal })
        if (controller.signal.aborted) {
          revokeIfBlob(typeof result === "string" ? result : result.url)
          return
        }
        source = typeof result === "string" ? { url: result } : result
        resolved.current = source
      } catch (err) {
        if (controller.signal.aborted) return
        fail(
          err instanceof Error && err.message
            ? err.message
            : "Speech could not be generated. Try again in a moment.",
        )
        return
      }
    }
    if (!source) return
    const el = ensureAudio(source.url)
    if (el.readyState < 3) setStatus("loading")
    try {
      await el.play()
    } catch (err) {
      if ((err as Error)?.name === "AbortError") return
      fail("Playback was blocked. Press play again to start it.")
    }
  }, [src, timingsProp, ensureAudio, fail, playAdaptivePipeline])

  /* ------------------------------ browser speech fallback ------------------------------ */

  const speakFrom = React.useCallback(
    (index: number, char: number) => {
      const synth = window.speechSynthesis
      const token = ++speechToken.current
      synth.cancel()
      const queue = latest.current.spokenQueue
      const line = queue[index]
      if (!line) {
        setStatus("idle")
        setProgress(0)
        setElapsed(0)
        report(-1)
        latest.current.onEnd?.()
        return
      }
      speechPos.current = { index, char }
      const utter = new SpeechSynthesisUtterance(line.slice(char))
      utter.rate = latest.current.rate
      if (latest.current.lang) utter.lang = latest.current.lang
      const wanted = latest.current.voice
      if (wanted) {
        const match = synth.getVoices().find((v) => v.name === wanted)
        if (match) utter.voice = match
      }
      const total = Math.max(1, queue.length)
      utter.onstart = () => {
        if (token !== speechToken.current) return
        window.clearTimeout(startTimer.current)
        clock.current.since = performance.now()
        setStatus("playing")
        report(index)
        setProgress(index / total)
      }
      utter.onboundary = (event) => {
        if (token !== speechToken.current) return
        const at = char + event.charIndex
        speechPos.current = { index, char: at }
        setProgress((index + Math.min(1, at / Math.max(1, line.length))) / total)
      }
      utter.onend = () => {
        if (token !== speechToken.current) return
        if (clock.current.since > 0) {
          clock.current.base += (performance.now() - clock.current.since) / 1000
          clock.current.since = 0
        }
        speakFrom(index + 1, 0)
      }
      utter.onerror = (event) => {
        if (token !== speechToken.current) return
        if (event.error === "interrupted" || event.error === "canceled") return
        fail("Speech stopped unexpectedly. Check your system voices, then retry.")
      }
      synth.speak(utter)
      window.clearTimeout(startTimer.current)
      startTimer.current = window.setTimeout(() => {
        if (token === speechToken.current && !synth.speaking)
          fail("Speech did not start. Check that a system voice is installed, then retry.")
      }, 5000)
    },
    [fail, report],
  )

  React.useEffect(() => {
    if (engine !== "speech" || status !== "playing") return
    const id = window.setInterval(() => {
      const c = clock.current
      setElapsed(c.base + (c.since > 0 ? (performance.now() - c.since) / 1000 : 0))
    }, 250)
    return () => window.clearInterval(id)
  }, [engine, status])

  /* ------------------------------ controls ------------------------------ */

  const play = React.useCallback(() => {
    if (engine === "audio") return void playAudio()
    if (engine !== "speech") return
    if (latest.current.spokenQueue.length === 0) {
      fail("Nothing speakable in output markdown.")
      return
    }
    setError(undefined)
    if (status === "idle" || status === "error") {
      clock.current = { base: 0, since: performance.now() }
      setElapsed(0)
      setStatus("loading")
      speakFrom(0, 0)
      return
    }
    clock.current.since = performance.now()
    setStatus("loading")
    speakFrom(speechPos.current.index, speechPos.current.char)
  }, [engine, status, playAudio, speakFrom, fail])

  const pause = React.useCallback(() => {
    if (engine === "audio") {
      if (playerRef.current) {
        playerRef.current.pause()
        return
      }
      audio.current?.pause()
      setStatus("paused")
      return
    }
    if (engine === "speech") {
      speechToken.current++
      window.clearTimeout(startTimer.current)
      window.speechSynthesis.cancel()
      const c = clock.current
      if (status === "playing") c.base += (performance.now() - c.since) / 1000
      setStatus("paused")
    }
  }, [engine, status])

  const stop = React.useCallback(
    (smoothFade = false) => {
      abort.current?.abort()
      playerRef.current?.stop(smoothFade)
      speechToken.current++
      window.clearTimeout(startTimer.current)
      if (speechAvailable()) window.speechSynthesis.cancel()
      if (audio.current) {
        audio.current.pause()
        audio.current.currentTime = 0
      }
      speechPos.current = { index: 0, char: 0 }
      setStatus("idle")
      setProgress(0)
      setElapsed(0)
      setError(undefined)
      report(-1)
      releaseReadAloud(instanceId)
    },
    [instanceId, report],
  )

  const seekSentence = React.useCallback(
    (delta: number) => {
      if (playerRef.current) {
        void playerRef.current.seekSentence(delta)
        return
      }
      if (engine === "speech") {
        const nextIdx = Math.max(
          0,
          Math.min(Math.max(0, latest.current.spokenQueue.length - 1), speechPos.current.index + delta),
        )
        speakFrom(nextIdx, 0)
      }
    },
    [engine, speakFrom],
  )

  const getAudioLevels = React.useCallback((binCount = 5): number[] => {
    if (playerRef.current) {
      return playerRef.current.getOutputLevels(binCount)
    }
    return Array.from({ length: binCount }, () => 0.22)
  }, [])

  const toggle = React.useCallback(() => {
    if (status === "loading") stop(false)
    else if (status === "playing") pause()
    else play()
  }, [status, pause, play, stop])

  // Exclusive Read Aloud ownership + live Floating Dock bus publication.
  const busActiveRef = React.useRef(false)
  React.useEffect(() => {
    const active = status === "loading" || status === "playing" || status === "paused"
    if (active) {
      const idx = sentence >= 0 ? sentence : 0
      const handle = {
        id: instanceId,
        status,
        sentenceIndex: idx,
        sentenceCount: spokenQueue.length,
        currentSentenceText: spokenQueue[idx] ?? cleanedText.slice(0, 140),
        elapsed,
        duration,
        progress,
        rate,
        providerLabel: provider || "Voice",
        getAudioLevels,
        toggle,
        stop,
        setRate: (next: number) => {
          if (rateProp === undefined) setInnerRate(next)
          onRateChange?.(next)
          latest.current.rate = next
          playerRef.current?.setRate(next)
          if (audio.current) audio.current.playbackRate = next
        },
        seekSentence,
      }
      if (!busActiveRef.current) {
        busActiveRef.current = true
        claimReadAloud(handle)
      } else {
        updateReadAloud(handle)
      }
    } else if (busActiveRef.current) {
      busActiveRef.current = false
      releaseReadAloud(instanceId)
    }
  }, [
    cleanedText,
    duration,
    elapsed,
    getAudioLevels,
    instanceId,
    onRateChange,
    progress,
    provider,
    rate,
    rateProp,
    seekSentence,
    sentence,
    spokenQueue,
    status,
    stop,
    toggle,
  ])

  React.useEffect(() => {
    return () => {
      releaseReadAloud(instanceId)
    }
  }, [instanceId])

  const setRate = React.useCallback(
    (next: number) => {
      if (rateProp === undefined) setInnerRate(next)
      onRateChange?.(next)
      latest.current.rate = next
      playerRef.current?.setRate(next)
      if (audio.current) audio.current.playbackRate = next
      if (engine === "speech" && status === "playing")
        speakFrom(speechPos.current.index, speechPos.current.char)
    },
    [rateProp, onRateChange, engine, status, speakFrom],
  )

  const retry = React.useCallback(() => {
    if (playerRef.current) {
      playerRef.current.clearCache()
    }
    if (engine === "audio" && !src) {
      revokeIfBlob(resolved.current?.url)
      resolved.current = null
    }
    if (audio.current?.error) audio.current = null
    play()
  }, [engine, src, play])

  React.useEffect(() => {
    void text
    void src
    void provider
    void voice
    setStatus("idle")
    setProgress(0)
    setElapsed(0)
    setDuration(undefined)
    return () => {
      abort.current?.abort()
      playerRef.current?.dispose()
      playerRef.current = null
      speechToken.current++
      window.clearTimeout(startTimer.current)
      if (speechAvailable()) window.speechSynthesis.cancel()
      audio.current?.pause()
      audio.current = null
      revokeIfBlob(resolved.current?.url)
      resolved.current = null
    }
  }, [text, src, provider, voice])

  return {
    status,
    progress,
    elapsed,
    duration,
    rate,
    setRate,
    sentence,
    sentenceCount: engine === "speech" || playerRef.current ? spokenQueue.length : 0,
    sentences,
    supported: engine !== null && (Boolean(src) || cleanedText.length > 0),
    engine,
    error,
    play,
    pause,
    toggle,
    stop,
    retry,
    seekSentence,
    getAudioLevels,
  }
}
