"use client"

import * as React from "react"
import { splitSpokenSentences } from "@/lib/voice"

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
  /** The assistant output markdown. Cleaned and split sentence-by-sentence for fast TTS playback. */
  text: string
  /** A ready audio URL. Wins over `onSynthesize` and speech. */
  src?: string
  /** Sentence timings for `src`, for highlighting the sentence being read. */
  timings?: ReadAloudTiming[]
  /**
   * Generate speech on demand for a single spoken sentence.
   * Invoked sentence-by-sentence with 1-sentence lookahead prefetch so playback begins immediately.
   */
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
  /** Length in seconds when known (single `src` audio only). */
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
  /** Stop and go back to idle. */
  stop: () => void
  retry: () => void
}

/* -------------------------------------------------------------------------------------------------
 * Sentences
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
  const re = /[^.!?。！？]+(?:[.!?。！？]+["')\]]*|$)\s*/g
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m[0].length === 0) break
    push(m.index, m.index + m[0].length)
  }
  return out
}

function revokeBlobUrls(cache: Map<number, string>) {
  for (const url of cache.values()) {
    if (url.startsWith("blob:")) {
      try {
        URL.revokeObjectURL(url)
      } catch {
        // ignore
      }
    }
  }
  cache.clear()
}

/* -------------------------------------------------------------------------------------------------
 * Hook
 * -----------------------------------------------------------------------------------------------*/

function speechAvailable() {
  return typeof window !== "undefined" && "speechSynthesis" in window
}

/**
 * Read an assistant message aloud cleanly from output markdown alone:
 * - With `onSynthesize`: synthesizes **sentence-by-sentence** with 1-sentence lookahead prefetch
 *   so the first sentence starts playing quickly and subsequent sentences transition gaplessly.
 * - With static `src`: plays the provided audio URL directly.
 * - With neither: speaks cleaned markdown sentences through the browser Web Speech API.
 */
export function useChatcnReadAloud({
  text,
  src,
  timings: timingsProp,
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

  const sentences = React.useMemo(() => splitSentences(text, lang), [text, lang])
  const spokenQueue = React.useMemo(() => splitSpokenSentences(text), [text])
  const engine: "audio" | "speech" | null =
    src || onSynthesize ? "audio" : speech && canSpeak ? "speech" : null

  React.useEffect(() => setCanSpeak(speechAvailable()), [])

  const latest = React.useRef({
    onSentenceChange,
    onEnd,
    onError,
    onSynthesize,
    rate,
    text,
    voice,
    lang,
    spokenQueue,
  })
  latest.current = {
    onSentenceChange,
    onEnd,
    onError,
    onSynthesize,
    rate,
    text,
    voice,
    lang,
    spokenQueue,
  }

  const audio = React.useRef<HTMLAudioElement | null>(null)
  const urlCacheRef = React.useRef<Map<number, string>>(new Map())
  const pendingRef = React.useRef<Map<number, Promise<string>>>(new Map())
  const abort = React.useRef<AbortController | null>(null)
  const runToken = React.useRef(0)
  const activeIdxRef = React.useRef(0)
  const speechPos = React.useRef({ index: 0, char: 0 })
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

  /* ------------------------------ pipelined sentence audio ------------------------------ */

  const fetchSentenceUrl = React.useCallback(
    async (idx: number, token: number): Promise<string | null> => {
      const cached = urlCacheRef.current.get(idx)
      if (cached) return cached
      const existing = pendingRef.current.get(idx)
      if (existing) return existing

      const synthFn = latest.current.onSynthesize
      const chunk = latest.current.spokenQueue[idx]
      if (!synthFn || !chunk) return null

      if (!abort.current || abort.current.signal.aborted) {
        abort.current = new AbortController()
      }
      const signal = abort.current.signal

      const promise = synthFn(chunk, { signal })
        .then((res) => {
          const url = typeof res === "string" ? res : res.url
          if (token === runToken.current && !signal.aborted) {
            urlCacheRef.current.set(idx, url)
            return url
          }
          if (url.startsWith("blob:")) {
            try {
              URL.revokeObjectURL(url)
            } catch {
              // ignore
            }
          }
          return ""
        })
        .finally(() => {
          pendingRef.current.delete(idx)
        })

      pendingRef.current.set(idx, promise)
      const url = await promise
      return url || null
    },
    [],
  )

  const playSentenceAt = React.useCallback(
    async (idx: number, token: number) => {
      const queue = latest.current.spokenQueue
      if (token !== runToken.current) return
      if (idx >= queue.length) {
        setStatus("idle")
        setProgress(0)
        setElapsed(0)
        activeIdxRef.current = 0
        report(-1)
        latest.current.onEnd?.()
        return
      }

      activeIdxRef.current = idx
      report(idx)

      const hasCached = urlCacheRef.current.has(idx)
      if (!hasCached) {
        setStatus("loading")
      }

      let url: string | null = null
      try {
        url = await fetchSentenceUrl(idx, token)
      } catch (err) {
        if (token !== runToken.current || abort.current?.signal.aborted) return
        fail(
          err instanceof Error && err.message
            ? err.message
            : "Speech could not be generated. Try again in a moment.",
        )
        return
      }

      if (token !== runToken.current || !url) return

      // Immediately prefetch the next sentence while this sentence speaks (zero-gap pipeline!)
      if (idx + 1 < queue.length) {
        void fetchSentenceUrl(idx + 1, token).catch(() => {})
      }

      audio.current?.pause()
      const el = new Audio(url)
      el.preload = "auto"
      el.playbackRate = latest.current.rate
      audio.current = el

      el.addEventListener("playing", () => {
        if (token !== runToken.current) return
        clock.current.since = performance.now()
        setStatus("playing")
      })

      el.addEventListener("ended", () => {
        if (token !== runToken.current) return
        if (clock.current.since > 0) {
          clock.current.base += (performance.now() - clock.current.since) / 1000
          clock.current.since = 0
        }
        setProgress((idx + 1) / Math.max(1, queue.length))
        void playSentenceAt(idx + 1, token)
      })

      el.addEventListener("error", () => {
        if (token !== runToken.current) return
        fail("The audio clip could not play. Retry, or check your voice settings.")
      })

      try {
        await el.play()
      } catch (err) {
        if (token !== runToken.current) return
        if ((err as Error)?.name === "AbortError") return
        fail("Playback was blocked. Press play again to start it.")
      }
    },
    [fail, fetchSentenceUrl, report],
  )

  /* ------------------------------ static src audio ------------------------------ */

  const timingsRef = React.useRef(timingsProp)
  timingsRef.current = timingsProp

  const playStaticSrc = React.useCallback(async () => {
    if (!src) return
    setError(undefined)
    const token = ++runToken.current
    audio.current?.pause()
    const el = new Audio(src)
    el.preload = "auto"
    el.playbackRate = latest.current.rate
    audio.current = el
    el.addEventListener("loadedmetadata", () => {
      if (Number.isFinite(el.duration)) setDuration(el.duration)
    })
    el.addEventListener("playing", () => {
      if (token === runToken.current) setStatus("playing")
    })
    el.addEventListener("ended", () => {
      if (token !== runToken.current) return
      setStatus("idle")
      setProgress(0)
      setElapsed(0)
      report(-1)
      latest.current.onEnd?.()
    })
    el.addEventListener("error", () => {
      if (token === runToken.current) {
        fail("The audio could not load. Check your connection, then retry.")
      }
    })
    if (el.readyState < 3) setStatus("loading")
    try {
      await el.play()
    } catch (err) {
      if ((err as Error)?.name === "AbortError") return
      fail("Playback was blocked. Press play again to start it.")
    }
  }, [src, fail, report])

  // Follow playhead / elapsed clock while playing audio.
  React.useEffect(() => {
    if (engine !== "audio" || status !== "playing") return
    let raf = 0
    const tick = () => {
      const el = audio.current
      if (src && el) {
        const d = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : 0
        setElapsed(el.currentTime)
        setProgress(d ? el.currentTime / d : 0)
        const t = timingsRef.current
        if (t) report(t.findIndex((s) => el.currentTime >= s.start && el.currentTime < s.end))
      } else if (el) {
        const total = Math.max(1, latest.current.spokenQueue.length)
        const idx = activeIdxRef.current
        const d = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : 0
        const frac = d ? Math.min(1, el.currentTime / d) : 0
        setProgress((idx + frac) / total)
        const nowElapsed =
          clock.current.base +
          (clock.current.since > 0 ? (performance.now() - clock.current.since) / 1000 : 0)
        setElapsed(nowElapsed)
      }
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [engine, status, src, report])

  /* ------------------------------ browser speech fallback ------------------------------ */

  const speakFrom = React.useCallback(
    (index: number, char: number) => {
      const synth = window.speechSynthesis
      const token = ++runToken.current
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
        if (token !== runToken.current) return
        window.clearTimeout(startTimer.current)
        clock.current.since = performance.now()
        setStatus("playing")
        report(index)
        setProgress(index / total)
      }
      utter.onboundary = (event) => {
        if (token !== runToken.current) return
        const at = char + event.charIndex
        speechPos.current = { index, char: at }
        setProgress((index + Math.min(1, at / Math.max(1, line.length))) / total)
      }
      utter.onend = () => {
        if (token !== runToken.current) return
        if (clock.current.since > 0) {
          clock.current.base += (performance.now() - clock.current.since) / 1000
          clock.current.since = 0
        }
        speakFrom(index + 1, 0)
      }
      utter.onerror = (event) => {
        if (token !== runToken.current) return
        if (event.error === "interrupted" || event.error === "canceled") return
        fail("Speech stopped unexpectedly. Check your system voices, then retry.")
      }
      synth.speak(utter)
      window.clearTimeout(startTimer.current)
      startTimer.current = window.setTimeout(() => {
        if (token === runToken.current && !synth.speaking)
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
    setError(undefined)
    if (engine === "audio") {
      if (src) {
        if (status === "paused" && audio.current) {
          void audio.current.play()
          return
        }
        void playStaticSrc()
        return
      }
      if (latest.current.spokenQueue.length === 0) {
        fail("Nothing speakable in output markdown.")
        return
      }
      if (status === "paused" && audio.current) {
        clock.current.since = performance.now()
        void audio.current.play().catch(() => {
          const token = ++runToken.current
          abort.current = new AbortController()
          void playSentenceAt(activeIdxRef.current, token)
        })
        return
      }
      abort.current?.abort()
      abort.current = new AbortController()
      const token = ++runToken.current
      if (status === "idle" || status === "error") {
        clock.current = { base: 0, since: 0 }
        setElapsed(0)
        setProgress(0)
        activeIdxRef.current = 0
      }
      void playSentenceAt(activeIdxRef.current, token)
      return
    }
    if (engine !== "speech") return
    if (latest.current.spokenQueue.length === 0) {
      fail("Nothing speakable in output markdown.")
      return
    }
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
  }, [engine, src, status, playStaticSrc, playSentenceAt, speakFrom, fail])

  const pause = React.useCallback(() => {
    if (engine === "audio") {
      audio.current?.pause()
      if (status === "playing" && clock.current.since > 0) {
        clock.current.base += (performance.now() - clock.current.since) / 1000
        clock.current.since = 0
      }
      setStatus("paused")
      return
    }
    if (engine === "speech") {
      runToken.current++
      window.clearTimeout(startTimer.current)
      window.speechSynthesis.cancel()
      if (status === "playing" && clock.current.since > 0) {
        clock.current.base += (performance.now() - clock.current.since) / 1000
        clock.current.since = 0
      }
      setStatus("paused")
    }
  }, [engine, status])

  const stop = React.useCallback(() => {
    abort.current?.abort()
    abort.current = null
    pendingRef.current.clear()
    runToken.current++
    window.clearTimeout(startTimer.current)
    if (speechAvailable()) window.speechSynthesis.cancel()
    if (audio.current) {
      audio.current.pause()
      audio.current.currentTime = 0
      audio.current = null
    }
    activeIdxRef.current = 0
    speechPos.current = { index: 0, char: 0 }
    clock.current = { base: 0, since: 0 }
    setStatus("idle")
    setProgress(0)
    setElapsed(0)
    setError(undefined)
    report(-1)
  }, [report])

  const toggle = React.useCallback(() => {
    if (status === "loading") stop()
    else if (status === "playing") pause()
    else play()
  }, [status, pause, play, stop])

  const setRate = React.useCallback(
    (next: number) => {
      if (rateProp === undefined) setInnerRate(next)
      onRateChange?.(next)
      latest.current.rate = next
      if (audio.current) audio.current.playbackRate = next
      if (engine === "speech" && status === "playing")
        speakFrom(speechPos.current.index, speechPos.current.char)
    },
    [rateProp, onRateChange, engine, status, speakFrom],
  )

  const retry = React.useCallback(() => {
    if (engine === "audio" && !src) {
      const idx = activeIdxRef.current
      const old = urlCacheRef.current.get(idx)
      if (old?.startsWith("blob:")) {
        try {
          URL.revokeObjectURL(old)
        } catch {
          // ignore
        }
      }
      urlCacheRef.current.delete(idx)
      pendingRef.current.delete(idx)
    }
    if (audio.current?.error) audio.current = null
    play()
  }, [engine, src, play])

  // Reset & clean up blob URLs whenever message text or static source changes.
  React.useEffect(() => {
    void text
    void src
    setStatus("idle")
    setProgress(0)
    setElapsed(0)
    setDuration(undefined)
    activeIdxRef.current = 0
    return () => {
      abort.current?.abort()
      abort.current = null
      pendingRef.current.clear()
      runToken.current++
      window.clearTimeout(startTimer.current)
      if (speechAvailable()) window.speechSynthesis.cancel()
      audio.current?.pause()
      audio.current = null
      revokeBlobUrls(urlCacheRef.current)
    }
  }, [text, src])

  return {
    status,
    progress,
    elapsed,
    duration,
    rate,
    setRate,
    sentence,
    sentenceCount: spokenQueue.length,
    sentences,
    supported: engine !== null && (Boolean(src) || spokenQueue.length > 0),
    engine,
    error,
    play,
    pause,
    toggle,
    stop,
    retry,
  }
}
