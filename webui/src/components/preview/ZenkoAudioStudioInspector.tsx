/**
 * Zero-Dependency FilmCraft Broadcast Audio Studio Inspector for Zenko's Right Preview Sidebar
 * & Fullscreen Stage (`.wav`, `.mp3`, `.ogg`, `.opus`, `.flac`, `.m4a`, `.aac`).
 * Features:
 * - HiDPI mirrored Peak + RMS Waveform with instant click/drag scrubbing & `1x..8x` zoom
 * - Live 60fps Web Audio `AnalyserNode` logarithmic 48-band FFT Spectrum + Peak-Hold VU Meter
 * - Broadcast Telemetry Strip: Integrated LUFS, Sample Peak (dBFS), Crest Factor, Sample Rate, Channels
 * - Target Loudness Standard check (`-16 / -14 / -23 LUFS`), A/B Loop markers (`I` / `O` / `X`), speed (`0.5x..2x`)
 * Strictly adheres to Zenko's 60/30/10 CSS theme tokens with zero extra npm dependencies.
 */

import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react'
import {
  Loader2,
  Maximize2,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  RotateCw,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import {
  decodeAudioSummaryFromUrl,
  drawPhaseGoniometerCanvas,
  drawSpectrogramCanvas,
  drawSpectrumCanvas,
  drawWaveformCanvas,
  type DecodedAudioSummary,
} from './media/audioAnalysis'
import {
  AUDIO_LOUDNESS_TARGETS,
  AUDIO_PLAYBACK_SPEEDS,
  AUDIO_VISUALIZER_DESCRIPTORS,
  AUDIO_WAVEFORM_ZOOMS,
  formatAudioClock,
  formatMediaBytes,
  type AudioVisualizerMode,
} from './media/types'

export interface ZenkoAudioStudioInspectorProps {
  src: string
  title: string
  ext: string
  fileBytes?: number
  onOpenFullscreenBrowser?: () => void
  className?: string
}

export function ZenkoAudioStudioInspector({
  src,
  title,
  ext,
  fileBytes,
  onOpenFullscreenBrowser,
  className,
}: ZenkoAudioStudioInspectorProps) {
  const audioRef = useRef<HTMLAudioElement>(null)
  const waveCanvasRef = useRef<HTMLCanvasElement>(null)
  const specCanvasRef = useRef<HTMLCanvasElement>(null)
  const spectrogramCanvasRef = useRef<HTMLCanvasElement>(null)
  const gonioCanvasRef = useRef<HTMLCanvasElement>(null)
  const audioCtxRef = useRef<AudioContext | null>(null)
  const analyserRef = useRef<AnalyserNode | null>(null)
  const analyserLRef = useRef<AnalyserNode | null>(null)
  const analyserRRef = useRef<AnalyserNode | null>(null)
  const sourceNodeRef = useRef<MediaElementAudioSourceNode | null>(null)
  const peakHoldRef = useRef<number>(0)
  const phaseCorrRef = useRef<number>(0)

  const [summary, setSummary] = useState<DecodedAudioSummary | null>(null)
  const [decoding, setDecoding] = useState(true)
  const [playing, setPlaying] = useState(false)
  const [currentTime, setCurrentTime] = useState(0)
  const [duration, setDuration] = useState(0)
  const [playbackRate, setPlaybackRate] = useState(1)
  const [muted, setMuted] = useState(false)
  const [volume, setVolume] = useState(1)
  const [vizMode, setVizMode] = useState<AudioVisualizerMode>('dual')
  const [zoom, setZoom] = useState(1)
  const [targetIdx, setTargetIdx] = useState(0)
  const [loopIn, setLoopIn] = useState<number | null>(null)
  const [loopOut, setLoopOut] = useState<number | null>(null)
  const [loopEnabled, setLoopEnabled] = useState(false)
  const [hoverFrac, setHoverFrac] = useState<number | null>(null)
  const [scrubbing, setScrubbing] = useState(false)

  // Decode waveform & broadcast loudness asynchronously on `src` change
  useEffect(() => {
    const controller = new AbortController()
    setDecoding(true)
    setSummary(null)
    setPlaying(false)
    setCurrentTime(0)
    setLoopIn(null)
    setLoopOut(null)
    setLoopEnabled(false)
    peakHoldRef.current = 0

    void decodeAudioSummaryFromUrl(src, controller.signal)
      .then((res) => {
        if (controller.signal.aborted) return
        setSummary(res)
        if (res && res.durationSec > 0) {
          setDuration((prev) => (prev > 0 ? prev : res.durationSec))
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!controller.signal.aborted) setDecoding(false)
      })

    return () => controller.abort()
  }, [src])

  // Clean up Web Audio graph on unmount
  useEffect(() => {
    return () => {
      sourceNodeRef.current?.disconnect()
      analyserRef.current?.disconnect()
      analyserLRef.current?.disconnect()
      analyserRRef.current?.disconnect()
      if (audioCtxRef.current && audioCtxRef.current.state !== 'closed') {
        void audioCtxRef.current.close().catch(() => {})
      }
    }
  }, [])

  useEffect(() => {
    const a = audioRef.current
    if (!a) return
    a.muted = muted
    a.volume = volume
    a.playbackRate = playbackRate
  }, [muted, volume, playbackRate])

  const ensureWebAudioGraph = useCallback(() => {
    const el = audioRef.current
    if (!el) return
    if (!audioCtxRef.current) {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext
      if (!AudioCtx) return
      const ctx = new AudioCtx()
      const analyser = ctx.createAnalyser()
      analyser.fftSize = 2048
      analyser.smoothingTimeConstant = 0.78
      const splitter = ctx.createChannelSplitter(2)
      const analyserL = ctx.createAnalyser()
      const analyserR = ctx.createAnalyser()
      analyserL.fftSize = 1024
      analyserR.fftSize = 1024
      try {
        const node = ctx.createMediaElementSource(el)
        node.connect(analyser)
        analyser.connect(ctx.destination)
        node.connect(splitter)
        splitter.connect(analyserL, 0)
        splitter.connect(analyserR, 1)
        audioCtxRef.current = ctx
        analyserRef.current = analyser
        analyserLRef.current = analyserL
        analyserRRef.current = analyserR
        sourceNodeRef.current = node
      } catch {
        void ctx.close().catch(() => {})
      }
    } else if (audioCtxRef.current.state === 'suspended') {
      void audioCtxRef.current.resume().catch(() => {})
    }
  }, [])

  const seekTo = useCallback(
    (nextSec: number) => {
      const clamped = Math.max(0, Math.min(duration || 0, nextSec))
      setCurrentTime(clamped)
      if (audioRef.current) {
        audioRef.current.currentTime = clamped
      }
    },
    [duration],
  )

  const togglePlay = useCallback(() => {
    const a = audioRef.current
    if (!a) return
    ensureWebAudioGraph()
    if (a.paused || a.ended) {
      if (loopEnabled && loopIn !== null && loopOut !== null && a.currentTime >= loopOut) {
        a.currentTime = loopIn
      }
      a.muted = muted
      a.volume = volume
      a.playbackRate = playbackRate
      void a.play().catch(() => setPlaying(false))
    } else {
      a.pause()
    }
  }, [ensureWebAudioGraph, loopEnabled, loopIn, loopOut, muted, playbackRate, volume])

  // Render HiDPI Waveform whenever state changes
  const progress = duration > 0 ? Math.min(1, Math.max(0, currentTime / duration)) : 0
  const loopInFrac = loopIn !== null && duration > 0 ? loopIn / duration : null
  const loopOutFrac = loopOut !== null && duration > 0 ? loopOut / duration : null

  const showWaveform = vizMode === 'waveform' || vizMode === 'dual'
  const showSpectrum = vizMode === 'spectrum' || vizMode === 'dual'
  const showSpectrogram = vizMode === 'spectrogram'
  const showGoniometer = vizMode === 'goniometer' || vizMode === 'dual'

  useEffect(() => {
    if (!showWaveform || !waveCanvasRef.current) return
    drawWaveformCanvas(waveCanvasRef.current, {
      summary,
      progress,
      hoverFrac,
      loopInFrac,
      loopOutFrac,
      loopEnabled,
      zoom,
    })
  }, [showWaveform, summary, progress, hoverFrac, loopInFrac, loopOutFrac, loopEnabled, zoom])

  useEffect(() => {
    if (!showSpectrogram || !spectrogramCanvasRef.current) return
    drawSpectrogramCanvas(spectrogramCanvasRef.current, {
      summary,
      progress,
      hoverFrac,
      loopInFrac,
      loopOutFrac,
      loopEnabled,
      zoom,
    })
  }, [showSpectrogram, summary, progress, hoverFrac, loopInFrac, loopOutFrac, loopEnabled, zoom])

  // 60fps Live FFT Spectrum, VU Meter & Stereo Phase Goniometer loop
  useEffect(() => {
    if (!showSpectrum && !showGoniometer) return
    let raf = 0
    const freqBuf = analyserRef.current
      ? new Uint8Array(analyserRef.current.frequencyBinCount)
      : null
    const timeBuf = analyserRef.current
      ? new Uint8Array(analyserRef.current.frequencyBinCount)
      : null
    const leftBuf = analyserLRef.current ? new Float32Array(analyserLRef.current.fftSize) : null
    const rightBuf = analyserRRef.current ? new Float32Array(analyserRRef.current.fftSize) : null

    const tick = () => {
      const specCanvas = specCanvasRef.current
      if (showSpectrum && specCanvas) {
        const analyser = analyserRef.current
        if (analyser && freqBuf && timeBuf && playing) {
          analyser.getByteFrequencyData(freqBuf)
          analyser.getByteTimeDomainData(timeBuf)
          drawSpectrumCanvas(specCanvas, freqBuf, timeBuf, peakHoldRef)
        } else {
          peakHoldRef.current *= 0.88
          drawSpectrumCanvas(specCanvas, null, null, peakHoldRef)
        }
      }
      const gonioCanvas = gonioCanvasRef.current
      if (showGoniometer && gonioCanvas) {
        if (analyserLRef.current && analyserRRef.current && leftBuf && rightBuf && playing) {
          analyserLRef.current.getFloatTimeDomainData(leftBuf)
          analyserRRef.current.getFloatTimeDomainData(rightBuf)
          drawPhaseGoniometerCanvas(gonioCanvas, leftBuf, rightBuf, phaseCorrRef)
        } else {
          drawPhaseGoniometerCanvas(gonioCanvas, null, null, phaseCorrRef)
        }
      }
      if (playing || peakHoldRef.current > 0.01) {
        raf = window.requestAnimationFrame(tick)
      }
    }
    raf = window.requestAnimationFrame(tick)
    return () => window.cancelAnimationFrame(raf)
  }, [showSpectrum, showGoniometer, playing])

  // Pointer scrubbing mapped accurately through waveform/spectrogram zoom window
  const fracFromCanvasPointer = useCallback(
    (canvas: HTMLCanvasElement, clientX: number): number => {
      const rect = canvas.getBoundingClientRect()
      const local = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)))
      const viewSpan = 1 / Math.max(1, zoom)
      const viewStart = Math.max(0, Math.min(1 - viewSpan, progress - viewSpan * 0.5))
      return Math.max(0, Math.min(1, viewStart + local * viewSpan))
    },
    [progress, zoom],
  )

  const onWavePointerDown = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId)
    setScrubbing(true)
    const f = fracFromCanvasPointer(e.currentTarget, e.clientX)
    seekTo(f * duration)
  }

  const onWavePointerMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const f = fracFromCanvasPointer(e.currentTarget, e.clientX)
    setHoverFrac(f)
    if (scrubbing) seekTo(f * duration)
  }

  const onWavePointerUp = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (scrubbing) {
      e.currentTarget.releasePointerCapture(e.pointerId)
      setScrubbing(false)
    }
  }

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return
      const key = e.key.toLowerCase()
      if (key === ' ') {
        e.preventDefault()
        togglePlay()
      } else if (key === 'j' || key === 'arrowleft') {
        e.preventDefault()
        seekTo(currentTime - 5)
      } else if (key === 'l' || key === 'arrowright') {
        e.preventDefault()
        seekTo(currentTime + 5)
      } else if (key === 'i') {
        e.preventDefault()
        setLoopIn(currentTime)
        if (loopOut !== null && loopOut > currentTime) setLoopEnabled(true)
      } else if (key === 'o') {
        e.preventDefault()
        setLoopOut(currentTime)
        if (loopIn !== null && currentTime > loopIn) setLoopEnabled(true)
      } else if (key === 'x') {
        e.preventDefault()
        setLoopIn(null)
        setLoopOut(null)
        setLoopEnabled(false)
      } else if (key === 'm') {
        e.preventDefault()
        setMuted((m) => !m)
      }
    },
    [currentTime, loopIn, loopOut, seekTo, togglePlay],
  )

  const activeTarget = AUDIO_LOUDNESS_TARGETS[targetIdx] ?? AUDIO_LOUDNESS_TARGETS[0]
  const lufsDelta = summary ? summary.integratedLufs - activeTarget.targetLufs : null
  const sizeLabel = formatMediaBytes(fileBytes)

  const cycleSpeed = () => {
    const idx = AUDIO_PLAYBACK_SPEEDS.indexOf(playbackRate)
    setPlaybackRate(AUDIO_PLAYBACK_SPEEDS[(idx + 1) % AUDIO_PLAYBACK_SPEEDS.length])
  }

  const cycleZoom = () => {
    const idx = AUDIO_WAVEFORM_ZOOMS.indexOf(zoom)
    setZoom(AUDIO_WAVEFORM_ZOOMS[(idx + 1) % AUDIO_WAVEFORM_ZOOMS.length])
  }

  return (
    <div
      tabIndex={0}
      onKeyDown={handleKeyDown}
      className={cn(
        'flex h-full min-h-0 w-full flex-col bg-[var(--bg)] text-[var(--fg)] outline-none',
        className,
      )}
    >
      <audio
        ref={audioRef}
        src={src}
        crossOrigin="anonymous"
        preload="metadata"
        onLoadedMetadata={(e) => {
          const d = e.currentTarget.duration
          if (Number.isFinite(d) && d > 0) setDuration(d)
        }}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onTimeUpdate={(e) => {
          const a = e.currentTarget
          if (loopEnabled && loopIn !== null && loopOut !== null && loopOut > loopIn) {
            if (a.currentTime >= loopOut || a.currentTime < loopIn - 0.1) {
              a.currentTime = loopIn
            }
          }
          setCurrentTime(a.currentTime)
        }}
      />

      {/* Top Audio Studio Controls Bar */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1.5">
        <div className="flex items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] p-0.5">
          {AUDIO_VISUALIZER_DESCRIPTORS.map((d) => (
            <button
              key={d.id}
              type="button"
              onClick={() => setVizMode(d.id)}
              className={cn(
                'rounded-md px-2 py-0.5 text-[10.5px] font-medium transition-colors',
                vizMode === d.id
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {d.label}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-1">
          {showWaveform || showSpectrogram ? (
            <button
              type="button"
              onClick={cycleZoom}
              title="Cycle horizontal waveform zoom (1x / 2x / 4x / 8x)"
              className={cn(
                'h-6 rounded-md border px-2 font-mono text-[10.5px] transition-colors',
                zoom > 1
                  ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {zoom}×
            </button>
          ) : null}

          <button
            type="button"
            onClick={() => setTargetIdx((i) => (i + 1) % AUDIO_LOUDNESS_TARGETS.length)}
            title="Cycle broadcast loudness target (-16 Web / -14 Streaming / -23 EBU R128)"
            className="h-6 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
          >
            Target {activeTarget.label}
          </button>

          <button
            type="button"
            onClick={cycleSpeed}
            title="Cycle playback speed"
            className={cn(
              'h-6 rounded-md border px-1.5 font-mono text-[10.5px] transition-colors',
              playbackRate !== 1
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {playbackRate}×
          </button>

          {onOpenFullscreenBrowser ? (
            <button
              type="button"
              onClick={onOpenFullscreenBrowser}
              title="Open full screen in ZBrowser"
              className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
            >
              <Maximize2 className="size-3" />
            </button>
          ) : null}
        </div>
      </div>

      {/* Main Broadcast Audio Stage */}
      <div className="flex min-h-0 flex-1 flex-col justify-center gap-3 overflow-auto p-4">
        {/* Track Header + Broadcast Loudness Telemetry Grid */}
        <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/65 p-3">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="truncate text-xs font-semibold text-[var(--fg)]">{title}</div>
              <div className="mt-0.5 font-mono text-[10.5px] uppercase text-[var(--muted)]">
                {ext}
                {summary ? ` · ${(summary.sampleRate / 1000).toFixed(1)} kHz` : ''}
                {summary ? ` · ${summary.channels === 1 ? 'Mono' : `${summary.channels}ch Stereo`}` : ''}
                {sizeLabel ? ` · ${sizeLabel}` : ''}
              </div>
            </div>
            <div className="shrink-0 font-mono text-xs tabular-nums text-[var(--fg)]">
              {formatAudioClock(currentTime)}
              <span className="text-[var(--muted)]"> / {formatAudioClock(duration)}</span>
            </div>
          </div>

          <div className="mt-2.5 grid grid-cols-3 gap-2">
            <div className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5">
              <div className="text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                Integrated
              </div>
              <div className="mt-0.5 flex items-baseline gap-1.5 font-mono text-xs font-semibold text-[var(--fg)]">
                {decoding ? (
                  <Loader2 className="size-3 animate-spin text-[var(--muted)]" />
                ) : summary ? (
                  <>
                    <span>{summary.integratedLufs.toFixed(1)} LUFS</span>
                    {lufsDelta !== null ? (
                      <span
                        className={cn(
                          'text-[10px] font-normal',
                          Math.abs(lufsDelta) <= 2.0
                            ? 'text-[var(--muted)]'
                            : 'text-[var(--accent)]',
                        )}
                      >
                        {lufsDelta >= 0 ? `+${lufsDelta.toFixed(1)}` : lufsDelta.toFixed(1)}
                      </span>
                    ) : null}
                  </>
                ) : (
                  <span className="text-[var(--muted)]">Stream</span>
                )}
              </div>
            </div>

            <div className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5">
              <div className="text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                Sample Peak
              </div>
              <div
                className={cn(
                  'mt-0.5 font-mono text-xs font-semibold',
                  summary && summary.peakDbfs > -0.5 ? 'text-[var(--accent)]' : 'text-[var(--fg)]',
                )}
              >
                {decoding ? '…' : summary ? `${summary.peakDbfs.toFixed(1)} dBFS` : '—'}
              </div>
            </div>

            <div className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5">
              <div className="text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                Crest Factor
              </div>
              <div className="mt-0.5 font-mono text-xs font-semibold text-[var(--fg)]">
                {decoding ? '…' : summary ? `${summary.crestDb.toFixed(1)} dB` : '—'}
              </div>
            </div>
          </div>
        </div>

        {/* HiDPI Scrubbable Waveform Canvas */}
        {showWaveform ? (
          <div className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]">
            {hoverFrac !== null && duration > 0 ? (
              <div className="pointer-events-none absolute top-2 right-2.5 z-10 rounded border border-[var(--border)] bg-[var(--surface)]/92 px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-[var(--fg)]">
                {formatAudioClock(hoverFrac * duration)}
              </div>
            ) : null}
            <canvas
              ref={waveCanvasRef}
              onPointerDown={onWavePointerDown}
              onPointerMove={onWavePointerMove}
              onPointerUp={onWavePointerUp}
              onPointerLeave={() => setHoverFrac(null)}
              className={cn(
                'block w-full cursor-pointer select-none',
                vizMode === 'dual' ? 'h-[136px]' : 'h-[240px]',
              )}
            />
          </div>
        ) : null}

        {/* HiDPI Scrubbable Time-Frequency STFT Spectrogram */}
        {showSpectrogram ? (
          <div className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]">
            {hoverFrac !== null && duration > 0 ? (
              <div className="pointer-events-none absolute top-2 right-2.5 z-10 rounded border border-[var(--border)] bg-[var(--surface)]/92 px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-[var(--fg)]">
                {formatAudioClock(hoverFrac * duration)}
              </div>
            ) : null}
            <canvas
              ref={spectrogramCanvasRef}
              onPointerDown={onWavePointerDown}
              onPointerMove={onWavePointerMove}
              onPointerUp={onWavePointerUp}
              onPointerLeave={() => setHoverFrac(null)}
              className="block h-[230px] w-full cursor-pointer select-none"
            />
          </div>
        ) : null}

        {/* Live 60fps Logarithmic FFT Spectrum & Stereo Phase Goniometer */}
        {showSpectrum || showGoniometer ? (
          <div
            className={cn(
              'grid gap-3',
              showSpectrum && showGoniometer ? 'grid-cols-1 sm:grid-cols-[1fr_180px]' : 'grid-cols-1',
            )}
          >
            {showSpectrum ? (
              <div className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]">
                <canvas
                  ref={specCanvasRef}
                  className={cn('block w-full', vizMode === 'dual' ? 'h-[126px]' : 'h-[220px]')}
                />
              </div>
            ) : null}
            {showGoniometer ? (
              <div className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg)]">
                <canvas
                  ref={gonioCanvasRef}
                  className={cn('block w-full', vizMode === 'dual' ? 'h-[126px]' : 'h-[220px]')}
                />
              </div>
            ) : null}
          </div>
        ) : null}
      </div>

      {/* Bottom Transport & A/B Loop Dock */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-[var(--border)] bg-[var(--surface)]/85 px-3 py-2.5">
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={togglePlay}
            title="Play / Pause (Space)"
            className="inline-flex size-7 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] transition-opacity hover:opacity-90"
          >
            {playing ? (
              <Pause className="size-3.5 fill-current" />
            ) : (
              <Play className="size-3.5 translate-x-[0.5px] fill-current" />
            )}
          </button>
          <button
            type="button"
            onClick={() => seekTo(currentTime - 5)}
            title="Back 5 seconds (J)"
            className="inline-flex h-6 items-center gap-0.5 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <RotateCcw className="size-3" />
            <span>5s</span>
          </button>
          <button
            type="button"
            onClick={() => seekTo(currentTime + 5)}
            title="Forward 5 seconds (L)"
            className="inline-flex h-6 items-center gap-0.5 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <span>5s</span>
            <RotateCw className="size-3" />
          </button>

          <div className="mx-1 h-4 w-px bg-[var(--border)]" />

          <button
            type="button"
            onClick={() => setLoopIn(currentTime)}
            title="Set Loop In (I)"
            className={cn(
              'h-6 rounded-md border px-1.5 font-mono text-[10.5px] transition-colors',
              loopIn !== null
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            In
          </button>
          <button
            type="button"
            onClick={() => {
              setLoopOut(currentTime)
              if (loopIn !== null && currentTime > loopIn) setLoopEnabled(true)
            }}
            title="Set Loop Out (O)"
            className={cn(
              'h-6 rounded-md border px-1.5 font-mono text-[10.5px] transition-colors',
              loopOut !== null
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            Out
          </button>
          <button
            type="button"
            onClick={() => setLoopEnabled((v) => !v)}
            title="Toggle A/B Loop"
            className={cn(
              'inline-flex size-6 items-center justify-center rounded-md border transition-colors',
              loopEnabled
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/14 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <RefreshCw className="size-3" />
          </button>
          {loopIn !== null || loopOut !== null ? (
            <button
              type="button"
              onClick={() => {
                setLoopIn(null)
                setLoopOut(null)
                setLoopEnabled(false)
              }}
              title="Clear A/B Loop (X)"
              className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setMuted((m) => !m)}
            title={muted ? 'Unmute (M)' : 'Mute (M)'}
            className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]"
          >
            {muted || volume <= 0.01 ? (
              <VolumeX className="size-3" />
            ) : (
              <Volume2 className="size-3" />
            )}
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.02}
            value={muted ? 0 : volume}
            onChange={(e) => {
              const val = Number(e.target.value)
              setVolume(val)
              if (val > 0 && muted) setMuted(false)
            }}
            aria-label="Audio volume"
            className="h-1 w-16 cursor-pointer accent-[var(--accent)]"
          />
        </div>
      </div>
    </div>
  )
}
