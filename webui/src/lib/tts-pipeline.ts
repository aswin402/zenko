import {
  extractSpokenParagraphs,
  openZenkoVoiceStream,
  splitParagraphSentences,
  synthesizeWithZenkoVoiceBytes,
  type VoiceTtsPlaybackProfile,
} from '@/lib/voice'

/* -------------------------------------------------------------------------------------------------
 * Protocol constants matching crates/zenko-core/src/constants.rs
 * -----------------------------------------------------------------------------------------------*/

const ZKTS_MAGIC = [0x5a, 0x4b, 0x54, 0x53] as const // "ZKTS"
const ZKTS_VERSION = 1
const ZKTS_HEADER_BYTES = 12
const ZKTS_FRAME_HEADER_BYTES = 8
const ZKTS_FLAG_FINAL = 1
const ZKTS_STREAM_CONTENT_TYPE = 'application/vnd.zenko.tts-stream'
const SCHEDULE_LEAD_SECS = 0.02
const FADE_OUT_SECS = 0.04

/** Providers whose remote API ignores `rate` and always renders at 1.0× speed. */
const BACKEND_IGNORES_RATE_PROVIDERS: ReadonlySet<string> = new Set([
  'gemini',
  'groq',
  'cartesia',
  'elevenlabs',
  'deepgram',
])

/* -------------------------------------------------------------------------------------------------
 * Public types
 * -----------------------------------------------------------------------------------------------*/

export type TtsPipelineStatus = 'idle' | 'loading' | 'playing' | 'paused' | 'error'

export interface PlannedTtsChunk {
  index: number
  text: string
  sentenceStart: number
  sentenceEnd: number
  pauseAfterMs: number
  charWeight: number
  charOffset: number
}

export interface DecodedPcmFrame {
  buffer: AudioBuffer
  pauseBeforeMs: number
  isFinal: boolean
  byteLength: number
}

export interface TtsPipelineCallbacks {
  onStatusChange: (status: TtsPipelineStatus) => void
  onProgress: (info: {
    elapsed: number
    progress: number
    duration?: number
    sentenceIndex: number
  }) => void
  onEnd: () => void
  onError: (message: string) => void
}

export interface TtsCustomSynthesizer {
  (text: string, options: { signal: AbortSignal }): Promise<string | { url: string }>
}

export interface AdaptiveTtsPlayerConfig {
  markdown: string
  profile: VoiceTtsPlaybackProfile
  provider?: string
  voice?: string
  rate: number
  /** Optional gesture-unlocked AudioContext created synchronously inside the user click handler. */
  audioContext?: AudioContext | null
  customSynthesize?: TtsCustomSynthesizer
  callbacks: TtsPipelineCallbacks
}

/* -------------------------------------------------------------------------------------------------
 * Progressive Paragraph- & Sentence-Aware Chunk Planner (Zero Regex)
 * -----------------------------------------------------------------------------------------------*/

/**
 * Plans progressive Read Aloud chunks from cleaned assistant markdown:
 * - Chunk 0 is capped tightly at `profile.first_chunk_chars` (single opening sentence or clause)
 *   for minimal Time-To-First-Audio (TTFA).
 * - Chunks 1..N greedily pack consecutive sentences within the same paragraph up to
 *   `profile.chunk_chars`, never merging across paragraph breaks and stamping
 *   `profile.paragraph_pause_ms` after paragraph-ending chunks.
 */
export function planReadAloudChunks(
  markdown: string,
  profile: VoiceTtsPlaybackProfile,
): PlannedTtsChunk[] {
  const paragraphs = extractSpokenParagraphs(markdown)
  if (paragraphs.length === 0) return []

  const firstBudget = Math.max(48, Math.min(profile.first_chunk_chars, profile.chunk_chars))
  const steadyBudget = Math.max(80, profile.chunk_chars)
  const paragraphPauseMs = Math.max(0, profile.paragraph_pause_ms)

  const planned: PlannedTtsChunk[] = []
  let globalSentenceIdx = 0
  let cumulativeChars = 0

  for (let pIdx = 0; pIdx < paragraphs.length; pIdx++) {
    const isLastParagraph = pIdx === paragraphs.length - 1
    const rawSentences = splitParagraphSentences(paragraphs[pIdx], steadyBudget)
    if (rawSentences.length === 0) continue

    // Ensure the very first sentence of the message respects the tight TTFA budget.
    const sentences: string[] = []
    for (let sIdx = 0; sIdx < rawSentences.length; sIdx++) {
      const s = rawSentences[sIdx]
      if (planned.length === 0 && sentences.length === 0 && s.length > firstBudget) {
        sentences.push(...splitParagraphSentences(s, firstBudget))
      } else {
        sentences.push(s)
      }
    }

    let cursor = 0
    while (cursor < sentences.length) {
      const isVeryFirstChunk = planned.length === 0
      const budget = isVeryFirstChunk ? firstBudget : steadyBudget
      const startSentence = globalSentenceIdx + cursor
      let text = sentences[cursor]
      let endCursor = cursor

      // Chunk 0 stays a single opening sentence/clause for fastest first audio;
      // steady-state chunks greedily pack consecutive sentences within the paragraph.
      if (!isVeryFirstChunk) {
        while (endCursor + 1 < sentences.length) {
          const candidate = `${text} ${sentences[endCursor + 1]}`
          if (candidate.length > budget) break
          text = candidate
          endCursor++
        }
      }

      const endsParagraph = endCursor === sentences.length - 1
      const pauseAfterMs = endsParagraph && !isLastParagraph ? paragraphPauseMs : 0

      planned.push({
        index: planned.length,
        text,
        sentenceStart: startSentence,
        sentenceEnd: globalSentenceIdx + endCursor,
        pauseAfterMs,
        charWeight: text.length,
        charOffset: cumulativeChars,
      })
      cumulativeChars += text.length
      cursor = endCursor + 1
    }

    globalSentenceIdx += sentences.length
  }

  return planned
}

/* -------------------------------------------------------------------------------------------------
 * Incremental Binary PCM Stream Decoder (3-State Byte FSM, O(N), Zero Regex)
 * -----------------------------------------------------------------------------------------------*/

class ByteAccumulator {
  private buf = new Uint8Array(4096)
  private head = 0
  private tail = 0

  get available(): number {
    return this.tail - this.head
  }

  push(chunk: Uint8Array) {
    const needed = this.available + chunk.byteLength
    if (this.buf.byteLength - this.tail < chunk.byteLength) {
      if (this.buf.byteLength >= needed) {
        this.buf.copyWithin(0, this.head, this.tail)
        this.tail -= this.head
        this.head = 0
      } else {
        let nextCap = this.buf.byteLength * 2
        while (nextCap < needed) nextCap *= 2
        const next = new Uint8Array(nextCap)
        next.set(this.buf.subarray(this.head, this.tail), 0)
        this.tail -= this.head
        this.head = 0
        this.buf = next
      }
    }
    this.buf.set(chunk, this.tail)
    this.tail += chunk.byteLength
  }

  readSlice(length: number): Uint8Array {
    const view = this.buf.subarray(this.head, this.head + length)
    this.head += length
    if (this.head === this.tail) {
      this.head = 0
      this.tail = 0
    }
    return view
  }
}

type StreamFsmState = 'header' | 'frame_header' | 'frame_body'

async function consumeZenkoPcmStream(
  response: Response,
  audioCtx: AudioContext,
  onFrame: (frame: DecodedPcmFrame) => void,
  signal: AbortSignal,
): Promise<void> {
  const reader = response.body?.getReader()
  if (!reader) {
    throw new Error('Streaming TTS response did not expose a readable body.')
  }

  const acc = new ByteAccumulator()
  let state: StreamFsmState = 'header'
  let sampleRate = 24000
  let pendingPayloadBytes = 0
  let pendingPauseMs = 0
  let pendingFlags = 0

  const onAbort = () => {
    void reader.cancel().catch(() => {})
  }
  signal.addEventListener('abort', onAbort, { once: true })

  try {
    while (true) {
      const { value, done } = await reader.read()
      if (signal.aborted) return
      if (value && value.byteLength > 0) {
        acc.push(value)
      }

      let progressed = true
      while (progressed) {
        progressed = false
        switch (state) {
          case 'header': {
            if (acc.available < ZKTS_HEADER_BYTES) break
            const hdr = acc.readSlice(ZKTS_HEADER_BYTES)
            const magicOk =
              hdr[0] === ZKTS_MAGIC[0] &&
              hdr[1] === ZKTS_MAGIC[1] &&
              hdr[2] === ZKTS_MAGIC[2] &&
              hdr[3] === ZKTS_MAGIC[3]
            if (!magicOk || hdr[4] !== ZKTS_VERSION) {
              throw new Error('Unexpected Zenko TTS binary stream header.')
            }
            const view = new DataView(hdr.buffer, hdr.byteOffset, hdr.byteLength)
            sampleRate = Math.max(8000, view.getUint32(8, true))
            state = 'frame_header'
            progressed = true
            break
          }
          case 'frame_header': {
            if (acc.available < ZKTS_FRAME_HEADER_BYTES) break
            const fhdr = acc.readSlice(ZKTS_FRAME_HEADER_BYTES)
            const view = new DataView(fhdr.buffer, fhdr.byteOffset, fhdr.byteLength)
            pendingPayloadBytes = view.getUint32(0, true)
            pendingPauseMs = view.getUint16(4, true)
            pendingFlags = view.getUint16(6, true)
            state = 'frame_body'
            progressed = true
            break
          }
          case 'frame_body': {
            if (acc.available < pendingPayloadBytes) break
            const body = acc.readSlice(pendingPayloadBytes)
            const sampleCount = Math.floor(body.byteLength / 2)
            if (sampleCount > 0) {
              const audioBuffer = audioCtx.createBuffer(1, sampleCount, sampleRate)
              const channel = audioBuffer.getChannelData(0)
              const view = new DataView(body.buffer, body.byteOffset, sampleCount * 2)
              for (let i = 0; i < sampleCount; i++) {
                channel[i] = view.getInt16(i * 2, true) / 32768
              }
              onFrame({
                buffer: audioBuffer,
                pauseBeforeMs: pendingPauseMs,
                isFinal: (pendingFlags & ZKTS_FLAG_FINAL) !== 0,
                byteLength: sampleCount * 4,
              })
            }
            state = 'frame_header'
            progressed = true
            break
          }
        }
      }

      if (done) break
    }
  } finally {
    signal.removeEventListener('abort', onAbort)
    reader.releaseLock()
  }
}

/* -------------------------------------------------------------------------------------------------
 * Bounded Replay Cache & Adaptive Sliding-Window Gapless Web Audio Player
 * -----------------------------------------------------------------------------------------------*/

interface CachedChunkAudio {
  frames: DecodedPcmFrame[]
  totalBytes: number
  totalDuration: number
}

interface ScheduledSourceEntry {
  node: AudioBufferSourceNode
  chunkIndex: number
  sentenceStart: number
  startCtxTime: number
  durationSecs: number
  charOffset: number
  charWeight: number
}

function getAudioContextCtor(): typeof AudioContext | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as {
    AudioContext?: typeof AudioContext
    webkitAudioContext?: typeof AudioContext
  }
  return w.AudioContext ?? w.webkitAudioContext ?? null
}

function revokeBlobUrl(url: string) {
  if (!url.startsWith('blob:')) return
  try {
    URL.revokeObjectURL(url)
  } catch {
    // ignore
  }
}

/**
 * Adaptive Bounded Sliding-Window TTS Playback Engine:
 * - Local providers (`max_concurrency = 1`): strict FIFO scheduling on the single in-process
 *   model instance (0 extra RAM) + incremental Kokoro PCM frame streaming when supported.
 * - Cloud providers (`max_concurrency = 2..3`, `prefetch_ahead = 3`): priority-ordered parallel
 *   lookahead while Chunk 0 starts speaking immediately.
 * - Sample-accurate gapless Web Audio scheduling (`AudioBufferSourceNode`) with explicit
 *   completion tracking that never halts prematurely during slow-network rebuffering.
 */
export class AdaptiveTtsPlayer {
  readonly chunks: readonly PlannedTtsChunk[]
  private readonly profile: VoiceTtsPlaybackProfile
  private readonly provider?: string
  private readonly voice?: string
  private readonly customSynthesize?: TtsCustomSynthesizer
  private readonly callbacks: TtsPipelineCallbacks
  private readonly totalChars: number

  private audioCtx: AudioContext | null = null
  private masterGain: GainNode | null = null
  private outputAnalyser: AnalyserNode | null = null
  private analyserFreqBuf: Uint8Array<ArrayBuffer> | null = null
  private status: TtsPipelineStatus = 'idle'
  private readonly synthRate: number
  private readonly backendAppliedRate: number
  private rate: number
  private runToken = 0
  private playCursor = 0
  private nextScheduleCtxTime = 0
  private playbackOriginCtxTime = 0
  private completedChars = 0
  private lastReportedSentence = -1

  private readonly cache = new Map<number, CachedChunkAudio>()
  private readonly chunkDurations = new Map<number, number>()
  private cachedBytes = 0
  private readonly inFlight = new Map<number, AbortController>()
  private readonly streamingChunks = new Set<number>()
  private readonly activeSources = new Set<ScheduledSourceEntry>()
  private rafId = 0

  constructor(config: AdaptiveTtsPlayerConfig) {
    this.profile = config.profile
    this.provider = config.provider
    this.voice = config.voice
    const initialRate = Math.max(0.5, Math.min(2.0, config.rate || 1))
    this.synthRate = initialRate
    this.backendAppliedRate =
      config.provider && BACKEND_IGNORES_RATE_PROVIDERS.has(config.provider) ? 1 : initialRate
    this.rate = initialRate
    this.customSynthesize = config.customSynthesize
    this.callbacks = config.callbacks
    if (config.audioContext && config.audioContext.state !== 'closed') {
      this.attachAudioContext(config.audioContext)
    }
    this.chunks = planReadAloudChunks(config.markdown, config.profile)
    this.totalChars = this.chunks.reduce((sum, c) => sum + c.charWeight, 0)
  }

  private get effectivePlaybackRate(): number {
    return Math.max(0.25, Math.min(4.0, this.rate / this.backendAppliedRate))
  }

  private get resolvedTotalDuration(): number | undefined {
    if (this.chunkDurations.size < this.chunks.length || this.chunks.length === 0) return undefined
    let sum = 0
    for (const d of this.chunkDurations.values()) sum += d
    return sum > 0 ? sum / this.effectivePlaybackRate : undefined
  }

  get chunkCount(): number {
    return this.chunks.length
  }

  get currentStatus(): TtsPipelineStatus {
    return this.status
  }

  private setStatus(next: TtsPipelineStatus) {
    if (this.status === next) return
    this.status = next
    this.callbacks.onStatusChange(next)
  }

  private attachAudioContext(ctx: AudioContext): AudioContext {
    const gain = ctx.createGain()
    gain.gain.value = 1
    const analyser = ctx.createAnalyser()
    analyser.fftSize = 64
    analyser.smoothingTimeConstant = 0.72
    gain.connect(analyser)
    analyser.connect(ctx.destination)
    this.audioCtx = ctx
    this.masterGain = gain
    this.outputAnalyser = analyser
    this.analyserFreqBuf = new Uint8Array(new ArrayBuffer(analyser.frequencyBinCount))
    return ctx
  }

  private ensureAudioContext(): AudioContext {
    if (this.audioCtx && this.audioCtx.state !== 'closed') {
      return this.audioCtx
    }
    const Ctor = getAudioContextCtor()
    if (!Ctor) {
      throw new Error('Web Audio API is unavailable in this browser.')
    }
    return this.attachAudioContext(new Ctor())
  }

  /**
   * Samples live WebAudio FFT output amplitude (`0..1`) across `binCount` speech bands
   * so Read Aloud equalizers and the Live Voice Orb react directly to actual audio.
   */
  getOutputLevels(binCount = 5): number[] {
    const analyser = this.outputAnalyser
    const buf = this.analyserFreqBuf
    if (!analyser || !buf || this.status !== 'playing') {
      return Array.from({ length: binCount }, () => 0.16)
    }
    analyser.getByteFrequencyData(buf)
    const usable = Math.max(1, Math.floor(buf.length * 0.75))
    const out: number[] = []
    for (let i = 0; i < binCount; i++) {
      const start = Math.floor((i / binCount) * usable)
      const end = Math.max(start + 1, Math.floor(((i + 1) / binCount) * usable))
      let sum = 0
      for (let j = start; j < end; j++) sum += buf[j]
      const norm = sum / ((end - start) * 255)
      out.push(Math.min(1, Math.max(0.18, Math.pow(norm, 0.72) * 1.35)))
    }
    return out
  }

  private storeInCache(chunkIndex: number, entry: CachedChunkAudio) {
    const existing = this.cache.get(chunkIndex)
    if (existing) {
      this.cachedBytes = Math.max(0, this.cachedBytes - existing.totalBytes)
    }
    this.cache.set(chunkIndex, entry)
    this.cachedBytes += entry.totalBytes
    this.evictCacheWithinBudget()
  }

  private evictCacheWithinBudget() {
    const cap = Math.max(2 * 1024 * 1024, this.profile.max_cache_bytes)
    if (this.cachedBytes <= cap) return
    // Evict already-played chunks first so upcoming lookahead buffers stay resident.
    for (const [idx, entry] of this.cache) {
      if (this.cachedBytes <= cap) break
      if (idx < this.playCursor) {
        this.cache.delete(idx)
        this.cachedBytes = Math.max(0, this.cachedBytes - entry.totalBytes)
      }
    }
  }

  async play(): Promise<void> {
    if (this.chunks.length === 0) {
      this.fail('Nothing speakable in output markdown.')
      return
    }

    if (this.status === 'paused' && this.audioCtx) {
      try {
        await this.audioCtx.resume()
        this.setStatus(this.activeSources.size > 0 ? 'playing' : 'loading')
        this.startProgressLoop()
        this.pumpScheduler(this.runToken)
        return
      } catch {
        this.stop()
      }
    }

    this.abortAndClearActive()
    const token = ++this.runToken
    this.playCursor = 0
    this.completedChars = 0
    this.lastReportedSentence = -1

    let ctx: AudioContext
    try {
      ctx = this.ensureAudioContext()
      if (ctx.state === 'suspended') {
        await ctx.resume()
      }
    } catch (err) {
      this.fail(
        err instanceof Error && err.message
          ? err.message
          : 'Audio playback could not start. Press play again.',
      )
      return
    }

    if (token !== this.runToken) return
    if (this.masterGain) {
      this.masterGain.gain.cancelScheduledValues(ctx.currentTime)
      this.masterGain.gain.setValueAtTime(1, ctx.currentTime)
    }
    this.playbackOriginCtxTime = ctx.currentTime
    this.nextScheduleCtxTime = ctx.currentTime + SCHEDULE_LEAD_SECS
    this.setStatus('loading')
    this.startProgressLoop()
    this.pumpScheduler(token)
  }

  /** Jumps forward/backward by `delta` planned chunks (sentence-aligned skip) without audio clicks. */
  async seekSentence(delta: number): Promise<void> {
    if (this.chunks.length === 0) return
    const currentIdx = Math.max(0, Math.min(this.chunks.length - 1, this.playCursor - 1))
    let activeChunkIdx = currentIdx
    if (this.audioCtx && this.activeSources.size > 0) {
      const now = this.audioCtx.currentTime
      for (const entry of this.activeSources) {
        if (now >= entry.startCtxTime && now <= entry.startCtxTime + entry.durationSecs) {
          activeChunkIdx = entry.chunkIndex
          break
        }
      }
    }
    const targetIdx = Math.max(0, Math.min(this.chunks.length - 1, activeChunkIdx + delta))
    this.abortAndClearActive(false)
    const token = ++this.runToken
    this.playCursor = targetIdx
    this.completedChars = this.chunks[targetIdx]?.charOffset ?? 0
    const ctx = this.ensureAudioContext()
    if (ctx.state === 'suspended') {
      await ctx.resume().catch(() => {})
    }
    if (token !== this.runToken) return
    if (this.masterGain) {
      this.masterGain.gain.cancelScheduledValues(ctx.currentTime)
      this.masterGain.gain.setValueAtTime(1, ctx.currentTime)
    }
    this.nextScheduleCtxTime = ctx.currentTime + SCHEDULE_LEAD_SECS
    this.setStatus('loading')
    this.startProgressLoop()
    this.pumpScheduler(token)
  }

  pause() {
    if (this.status !== 'playing' && this.status !== 'loading') return
    if (this.audioCtx && this.audioCtx.state === 'running') {
      void this.audioCtx.suspend().catch(() => {})
    }
    this.stopProgressLoop()
    this.setStatus('paused')
  }

  stop(smoothFade = false) {
    this.runToken++
    this.abortAndClearActive(smoothFade)
    this.playCursor = 0
    this.completedChars = 0
    this.lastReportedSentence = -1
    this.setStatus('idle')
    this.callbacks.onProgress({
      elapsed: 0,
      progress: 0,
      duration: this.resolvedTotalDuration,
      sentenceIndex: -1,
    })
  }

  setRate(nextRate: number) {
    const clamped = Math.max(0.5, Math.min(2.0, nextRate))
    this.rate = clamped
    const ratio = this.effectivePlaybackRate
    for (const entry of this.activeSources) {
      try {
        entry.node.playbackRate.value = ratio
      } catch {
        // ignore ended node
      }
    }
  }

  clearCache() {
    this.cache.clear()
    this.chunkDurations.clear()
    this.cachedBytes = 0
  }

  dispose() {
    this.runToken++
    this.abortAndClearActive(false)
    this.clearCache()
    if (this.audioCtx && this.audioCtx.state !== 'closed') {
      void this.audioCtx.close().catch(() => {})
    }
    this.audioCtx = null
    this.masterGain = null
    this.outputAnalyser = null
    this.analyserFreqBuf = null
  }

  private abortAndClearActive(smoothFade = false) {
    this.stopProgressLoop()
    for (const ctrl of this.inFlight.values()) {
      ctrl.abort()
    }
    this.inFlight.clear()
    this.streamingChunks.clear()

    const ctx = this.audioCtx
    const gain = this.masterGain
    const toStop = Array.from(this.activeSources)
    this.activeSources.clear()

    if (smoothFade && ctx && gain && ctx.state === 'running' && toStop.length > 0) {
      const now = ctx.currentTime
      try {
        gain.gain.cancelScheduledValues(now)
        gain.gain.setValueAtTime(Math.max(0.001, gain.gain.value), now)
        gain.gain.exponentialRampToValueAtTime(0.0001, now + FADE_OUT_SECS)
      } catch {
        // ignore gain ramp errors
      }
      for (const entry of toStop) {
        entry.node.onended = null
        try {
          entry.node.stop(now + FADE_OUT_SECS + 0.005)
        } catch {
          // ignore
        }
      }
      return
    }

    for (const entry of toStop) {
      try {
        entry.node.onended = null
        entry.node.stop()
        entry.node.disconnect()
      } catch {
        // ignore already stopped
      }
    }
  }

  private fail(message: string) {
    this.runToken++
    this.abortAndClearActive()
    this.setStatus('error')
    this.callbacks.onError(message)
  }

  private startProgressLoop() {
    if (this.rafId !== 0 || typeof requestAnimationFrame === 'undefined') return
    const tick = () => {
      this.rafId = 0
      if (this.status !== 'playing' && this.status !== 'loading') return
      this.emitProgressSnapshot()
      this.rafId = requestAnimationFrame(tick)
    }
    this.rafId = requestAnimationFrame(tick)
  }

  private stopProgressLoop() {
    if (this.rafId !== 0 && typeof cancelAnimationFrame !== 'undefined') {
      cancelAnimationFrame(this.rafId)
      this.rafId = 0
    }
  }

  private emitProgressSnapshot() {
    const ctx = this.audioCtx
    if (!ctx) return
    const now = ctx.currentTime
    const elapsed = Math.max(0, now - this.playbackOriginCtxTime)

    let activeEntry: ScheduledSourceEntry | undefined
    for (const entry of this.activeSources) {
      if (now >= entry.startCtxTime && now <= entry.startCtxTime + entry.durationSecs) {
        activeEntry = entry
        break
      }
      if (!activeEntry || entry.startCtxTime < activeEntry.startCtxTime) {
        activeEntry = entry
      }
    }

    const activeFrac =
      activeEntry && activeEntry.durationSecs > 0
        ? Math.max(0, Math.min(1, (now - activeEntry.startCtxTime) / activeEntry.durationSecs))
        : 0
    const spokenChars = activeEntry
      ? activeEntry.charOffset + activeEntry.charWeight * activeFrac
      : this.completedChars
    const progress =
      this.totalChars > 0 ? Math.max(0, Math.min(1, spokenChars / this.totalChars)) : 0
    let sentenceIndex = this.lastReportedSentence
    if (activeEntry) {
      const chunk = this.chunks[activeEntry.chunkIndex]
      const span = chunk ? Math.max(0, chunk.sentenceEnd - chunk.sentenceStart) : 0
      sentenceIndex = activeEntry.sentenceStart + Math.min(span, Math.floor(activeFrac * (span + 1)))
    } else if (this.playCursor < this.chunks.length) {
      sentenceIndex = this.chunks[this.playCursor].sentenceStart
    }

    this.lastReportedSentence = sentenceIndex
    this.callbacks.onProgress({
      elapsed,
      progress,
      duration: this.resolvedTotalDuration,
      sentenceIndex,
    })
  }

  /**
   * Schedules any contiguous ready chunks from `playCursor` forward, then fills
   * the bounded sliding-window prefetch queue strictly in ascending chunk order.
   */
  private pumpScheduler(token: number) {
    if (token !== this.runToken || this.status === 'paused' || this.status === 'idle') return

    // 1. Schedule all contiguous cached chunks starting at playCursor.
    while (this.playCursor < this.chunks.length) {
      if (this.streamingChunks.has(this.playCursor)) break
      const cached = this.cache.get(this.playCursor)
      if (!cached) break
      const chunk = this.chunks[this.playCursor]
      this.scheduleFramesForChunk(token, chunk, cached.frames)
      this.playCursor++
    }

    // 2. Check explicit completion invariant (prevents premature halt while chunks are in flight).
    if (
      this.playCursor >= this.chunks.length &&
      this.activeSources.size === 0 &&
      this.streamingChunks.size === 0
    ) {
      this.stopProgressLoop()
      this.setStatus('idle')
      this.callbacks.onProgress({
        elapsed: 0,
        progress: 0,
        duration: this.resolvedTotalDuration,
        sentenceIndex: -1,
      })
      this.callbacks.onEnd()
      return
    }

    // 3. Fill bounded sliding prefetch window strictly in priority order (lowest index first).
    const useNativePcmStream = this.profile.supports_pcm_stream && !this.customSynthesize
    const maxConcurrency = Math.max(1, useNativePcmStream ? 1 : this.profile.max_concurrency)
    const lookaheadLimit = Math.min(
      this.chunks.length - 1,
      this.playCursor + Math.max(1, this.profile.prefetch_ahead),
    )

    for (let idx = this.playCursor; idx <= lookaheadLimit; idx++) {
      if (this.inFlight.size >= maxConcurrency) break
      if (this.cache.has(idx) || this.inFlight.has(idx) || this.streamingChunks.has(idx)) continue
      const chunk = this.chunks[idx]
      if (useNativePcmStream && idx === this.playCursor) {
        void this.runStreamingChunk(token, chunk)
      } else {
        void this.runBufferedChunk(token, chunk)
      }
    }
  }

  private scheduleFramesForChunk(
    token: number,
    chunk: PlannedTtsChunk,
    frames: readonly DecodedPcmFrame[],
  ) {
    if (frames.length === 0) return
    const totalFrameDuration = frames.reduce((s, f) => s + f.buffer.duration, 0)
    let consumedWeight = 0

    for (let i = 0; i < frames.length; i++) {
      const frame = frames[i]
      const isLastFrame = i === frames.length - 1
      const share =
        totalFrameDuration > 0 ? (frame.buffer.duration / totalFrameDuration) * chunk.charWeight : chunk.charWeight
      const pauseAfterMs = isLastFrame ? chunk.pauseAfterMs : 0
      this.scheduleAudioBuffer(
        token,
        chunk,
        frame.buffer,
        frame.pauseBeforeMs,
        pauseAfterMs,
        chunk.charOffset + consumedWeight,
        share,
      )
      consumedWeight += share
    }
  }

  private scheduleAudioBuffer(
    token: number,
    chunk: PlannedTtsChunk,
    buffer: AudioBuffer,
    pauseBeforeMs: number,
    pauseAfterMs: number,
    charOffset: number,
    charWeight: number,
  ) {
    if (token !== this.runToken || !this.audioCtx) return
    const ctx = this.audioCtx
    const source = ctx.createBufferSource()
    const playbackRatio = this.effectivePlaybackRate
    source.buffer = buffer
    source.playbackRate.value = playbackRatio
    source.connect(this.masterGain ?? ctx.destination)

    const lead = pauseBeforeMs / 1000
    const startAt = Math.max(ctx.currentTime + SCHEDULE_LEAD_SECS, this.nextScheduleCtxTime + lead)
    const scaledDuration = buffer.duration / playbackRatio
    this.nextScheduleCtxTime = startAt + scaledDuration + pauseAfterMs / 1000

    const entry: ScheduledSourceEntry = {
      node: source,
      chunkIndex: chunk.index,
      sentenceStart: chunk.sentenceStart,
      startCtxTime: startAt,
      durationSecs: scaledDuration,
      charOffset,
      charWeight,
    }
    this.activeSources.add(entry)
    this.setStatus('playing')

    source.onended = () => {
      source.disconnect()
      this.activeSources.delete(entry)
      if (token !== this.runToken) return
      this.completedChars = Math.max(this.completedChars, charOffset + charWeight)

      if (
        this.activeSources.size === 0 &&
        (this.playCursor < this.chunks.length || this.streamingChunks.size > 0) &&
        this.status === 'playing'
      ) {
        this.setStatus('loading')
      }
      this.pumpScheduler(token)
    }

    source.start(startAt)
  }

  /**
   * Streams incremental Kokoro-82M binary PCM frames directly into Web Audio as each
   * progressive token chunk completes on the server (sub-second TTFA, zero extra RAM).
   */
  private async runStreamingChunk(token: number, chunk: PlannedTtsChunk) {
    const controller = new AbortController()
    this.inFlight.set(chunk.index, controller)
    this.streamingChunks.add(chunk.index)

    const frames: DecodedPcmFrame[] = []
    let totalBytes = 0
    let totalDuration = 0
    let consumedWeight = 0
    let frameIndex = 0

    try {
      const ctx = this.ensureAudioContext()
      const res = await openZenkoVoiceStream(chunk.text, {
        signal: controller.signal,
        provider: this.provider,
        voice: this.voice,
        rate: this.synthRate,
      })
      if (token !== this.runToken || controller.signal.aborted) return

      const ct = (res.headers.get('content-type') || '').toLowerCase()
      if (ct.includes(ZKTS_STREAM_CONTENT_TYPE)) {
        await consumeZenkoPcmStream(
          res,
          ctx,
          (frame) => {
            if (token !== this.runToken || controller.signal.aborted) return
            frames.push(frame)
            totalBytes += frame.byteLength
            totalDuration += frame.buffer.duration
            const pauseAfter = frame.isFinal ? chunk.pauseAfterMs : 0
            const remaining = Math.max(1, chunk.charWeight - consumedWeight)
            const share = frame.isFinal
              ? remaining
              : Math.min(remaining, Math.max(1, Math.round(chunk.charWeight * 0.28)))
            this.scheduleAudioBuffer(
              token,
              chunk,
              frame.buffer,
              frame.pauseBeforeMs,
              pauseAfter,
              chunk.charOffset + consumedWeight,
              share,
            )
            consumedWeight = Math.min(chunk.charWeight, consumedWeight + share)
            frameIndex++
          },
          controller.signal,
        )
      } else {
        // Provider switched dynamically to a non-streaming cloud backend; decode returned audio cleanly.
        const raw = await res.arrayBuffer()
        if (token !== this.runToken || controller.signal.aborted) return
        const decoded = await ctx.decodeAudioData(raw.slice(0))
        const frame: DecodedPcmFrame = {
          buffer: decoded,
          pauseBeforeMs: 0,
          isFinal: true,
          byteLength: decoded.length * decoded.numberOfChannels * 4,
        }
        frames.push(frame)
        totalBytes = frame.byteLength
        totalDuration = decoded.duration
        this.scheduleFramesForChunk(token, chunk, frames)
      }

      if (token !== this.runToken || controller.signal.aborted) return
      if (frames.length === 0) {
        throw new Error('Speech engine returned empty audio for chunk.')
      }

      this.storeInCache(chunk.index, { frames, totalBytes, totalDuration })
      this.chunkDurations.set(chunk.index, totalDuration)
      if (this.playCursor === chunk.index) {
        this.playCursor = chunk.index + 1
      }
    } catch (err) {
      if (token !== this.runToken || controller.signal.aborted) return
      this.fail(
        err instanceof Error && err.message
          ? err.message
          : 'Speech stream could not be generated. Try again in a moment.',
      )
      return
    } finally {
      this.inFlight.delete(chunk.index)
      this.streamingChunks.delete(chunk.index)
    }

    if (token === this.runToken) {
      this.pumpScheduler(token)
    }
  }

  /**
   * Synthesizes a single planned chunk via `/api/voice/tts` (or custom `onSynthesize`),
   * decodes directly into Web Audio `AudioBuffer`, stores within the bounded replay cache,
   * and immediately triggers the gapless scheduler.
   */
  private async runBufferedChunk(token: number, chunk: PlannedTtsChunk) {
    const controller = new AbortController()
    this.inFlight.set(chunk.index, controller)

    try {
      const ctx = this.ensureAudioContext()
      let rawBuffer: ArrayBuffer

      if (this.customSynthesize) {
        const result = await this.customSynthesize(chunk.text, { signal: controller.signal })
        const url = typeof result === 'string' ? result : result.url
        try {
          const resp = await fetch(url, { signal: controller.signal })
          if (!resp.ok) throw new Error(`Audio fetch failed (${resp.status})`)
          rawBuffer = await resp.arrayBuffer()
        } finally {
          revokeBlobUrl(url)
        }
      } else {
        const { buffer } = await synthesizeWithZenkoVoiceBytes(chunk.text, {
          signal: controller.signal,
          provider: this.provider,
          voice: this.voice,
          rate: this.synthRate,
        })
        rawBuffer = buffer
      }

      if (token !== this.runToken || controller.signal.aborted) return
      const decoded = await ctx.decodeAudioData(rawBuffer.slice(0))
      if (token !== this.runToken || controller.signal.aborted) return

      const byteLength = decoded.length * decoded.numberOfChannels * 4
      const entry: CachedChunkAudio = {
        frames: [{ buffer: decoded, pauseBeforeMs: 0, isFinal: true, byteLength }],
        totalBytes: byteLength,
        totalDuration: decoded.duration,
      }
      this.storeInCache(chunk.index, entry)
      this.chunkDurations.set(chunk.index, decoded.duration)
    } catch (err) {
      if (token !== this.runToken || controller.signal.aborted) return
      this.fail(
        err instanceof Error && err.message
          ? err.message
          : 'Speech could not be generated. Try again in a moment.',
      )
      return
    } finally {
      this.inFlight.delete(chunk.index)
    }

    if (token === this.runToken) {
      this.pumpScheduler(token)
    }
  }
}
