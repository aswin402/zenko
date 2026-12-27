/**
 * Zenko 60/30/10 Theme-Bound Video Player (zero native browser cyan/blue scrubbers).
 * - Unmuted by default (`defaultMuted = false`) so videos with soundtracks/voiceover play audio immediately.
 * - Strictly inherits Zenko's global CSS tokens (`--bg`, `--surface`, `--fg`, `--muted`, `--border`, `--accent`).
 * - Supports 3 customizable player bar variants: `floating_pill`, `minimal_bar`, and `cinema_dock`.
 * - Works both with real HTML5 video sources (`src`) AND interactive Studio demo mode (`demoSlot`).
 */

import { Maximize2, Pause, Play, Volume2, VolumeX } from 'lucide-react'
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import type { VideoPlayerStyle } from '@/lib/media-generation'
import { cn } from '@/lib/utils'

export interface ZenkoVideoPlayerProps {
  src?: string
  poster?: string
  playerStyle?: VideoPlayerStyle
  loop?: boolean
  defaultMuted?: boolean
  onLoadedData?: () => void
  onError?: () => void
  className?: string
  videoClassName?: string
  /** Optional interactive Studio preview canvas when no real `src` URL is supplied. */
  demoSlot?: ReactNode
  demoDurationSec?: number
  /** Optional override for the Fullscreen button (e.g. launching full screen in Zenko Browser). */
  onFullscreenOverride?: () => void
  fullscreenLabel?: string
}

function formatClock(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return '0:00'
  const whole = Math.floor(sec)
  const mins = Math.floor(whole / 60)
  const rem = whole % 60
  return `${mins}:${String(rem).padStart(2, '0')}`
}

const CONTROL_BAR_WRAPPER: Readonly<Record<VideoPlayerStyle, string>> = {
  floating_pill:
    'pointer-events-auto absolute inset-x-2.5 bottom-2.5 z-20 flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--bg)]/88 px-2.5 py-1.5 text-[var(--fg)] shadow-sm backdrop-blur-md transition-opacity duration-150',
  minimal_bar:
    'pointer-events-auto absolute inset-x-0 bottom-0 z-20 flex items-center gap-2 bg-gradient-to-t from-[var(--bg)]/92 via-[var(--bg)]/70 to-transparent px-3 pt-5 pb-2 text-[var(--fg)] transition-opacity duration-150',
  cinema_dock:
    'pointer-events-auto relative z-20 flex shrink-0 items-center gap-2 border-t border-[var(--border)] bg-[var(--surface)]/95 px-3 py-2 text-[var(--fg)]',
}

export function ZenkoVideoPlayer({
  src,
  poster,
  playerStyle = 'floating_pill',
  loop = true,
  defaultMuted = false,
  onLoadedData,
  onError,
  className,
  videoClassName,
  demoSlot,
  demoDurationSec = 8,
  onFullscreenOverride,
  fullscreenLabel,
}: ZenkoVideoPlayerProps) {
  const containerRef = useRef<HTMLDivElement>(null)
  const videoRef = useRef<HTMLVideoElement>(null)
  const isDemo = !src && Boolean(demoSlot)

  const [playing, setPlaying] = useState(false)
  const [currentTime, setCurrentTime] = useState(isDemo ? 2.4 : 0)
  const [duration, setDuration] = useState(isDemo ? demoDurationSec : 0)
  const [muted, setMuted] = useState(defaultMuted)
  const [volume, setVolume] = useState(1)
  const [volumeHovered, setVolumeHovered] = useState(false)

  // Keep video element volume/muted synced without ever muting unexpectedly
  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.muted = muted
    v.volume = volume
  }, [muted, volume])

  // Interactive mock playback ticker for Appearance Studio demo mode
  useEffect(() => {
    if (!isDemo || !playing) return
    let raf = 0
    let last = performance.now()
    const step = (now: number) => {
      const dt = (now - last) / 1000
      last = now
      setCurrentTime((prev) => {
        const next = prev + dt
        if (next >= demoDurationSec) return loop ? 0 : demoDurationSec
        return next
      })
      raf = window.requestAnimationFrame(step)
    }
    raf = window.requestAnimationFrame(step)
    return () => window.cancelAnimationFrame(raf)
  }, [isDemo, playing, demoDurationSec, loop])

  const togglePlay = useCallback(() => {
    if (isDemo) {
      setPlaying((p) => !p)
      return
    }
    const v = videoRef.current
    if (!v) return
    if (v.paused || v.ended) {
      v.muted = muted
      v.volume = volume
      const p = v.play()
      if (p && typeof p.catch === 'function') {
        p.catch(() => {
          setPlaying(false)
        })
      }
    } else {
      v.pause()
    }
  }, [isDemo, muted, volume])

  const handleSeek = useCallback(
    (nextTime: number) => {
      const clamped = Math.max(0, Math.min(duration || 0, nextTime))
      setCurrentTime(clamped)
      if (!isDemo && videoRef.current) {
        videoRef.current.currentTime = clamped
      }
    },
    [duration, isDemo],
  )

  const toggleMute = useCallback(() => {
    setMuted((prev) => {
      const next = !prev
      if (!next && volume <= 0.01) {
        setVolume(0.85)
      }
      return next
    })
  }, [volume])

  const toggleFullscreen = useCallback(() => {
    if (onFullscreenOverride) {
      onFullscreenOverride()
      return
    }
    const el = containerRef.current
    if (!el) return
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {})
    } else if (typeof el.requestFullscreen === 'function') {
      void el.requestFullscreen().catch(() => {})
    }
  }, [onFullscreenOverride])

  const progressPct = duration > 0 ? Math.min(100, Math.max(0, (currentTime / duration) * 100)) : 0
  const effectiveVolume = muted ? 0 : volume
  const volumePct = Math.round(effectiveVolume * 100)

  const controlsBar = (
    <div
      data-slot="zenko-video-controls"
      data-player-style={playerStyle}
      onClick={(e) => e.stopPropagation()}
      className={CONTROL_BAR_WRAPPER[playerStyle] ?? CONTROL_BAR_WRAPPER.floating_pill}
    >
      {/* Play / Pause */}
      <button
        type="button"
        onClick={togglePlay}
        aria-label={playing ? 'Pause video' : 'Play video'}
        aria-pressed={playing}
        className="inline-flex size-7 shrink-0 items-center justify-center rounded-full bg-[var(--accent)]/14 text-[var(--accent)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--accent-fg,white)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent)]"
      >
        {playing ? (
          <Pause key="pause" className="size-3.5 fill-current" />
        ) : (
          <Play key="play" className="size-3.5 translate-x-[0.5px] fill-current" />
        )}
      </button>

      {/* Theme-accent timeline scrubber */}
      <div className="relative flex min-w-0 flex-1 items-center">
        <input
          type="range"
          min={0}
          max={duration > 0 ? duration : 1}
          step={0.05}
          value={currentTime}
          onChange={(e) => handleSeek(Number.parseFloat(e.target.value))}
          aria-label="Seek video timeline"
          style={{
            background: `linear-gradient(to right, var(--accent) 0%, var(--accent) ${progressPct}%, color-mix(in srgb, var(--fg) 22%, transparent) ${progressPct}%, color-mix(in srgb, var(--fg) 22%, transparent) 100%)`,
          }}
          className={cn(
            'zenko-video-range h-1.5 w-full cursor-pointer appearance-none rounded-full outline-none',
            '[&::-webkit-slider-thumb]:size-3 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border [&::-webkit-slider-thumb]:border-[var(--bg)] [&::-webkit-slider-thumb]:bg-[var(--accent)] [&::-webkit-slider-thumb]:shadow-xs [&::-webkit-slider-thumb]:transition-transform [&::-webkit-slider-thumb]:hover:scale-115',
            '[&::-moz-range-thumb]:size-3 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border [&::-moz-range-thumb]:border-[var(--bg)] [&::-moz-range-thumb]:bg-[var(--accent)]',
          )}
        />
      </div>

      {/* Tabular time readout */}
      <span className="shrink-0 select-none font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
        <span className="text-[var(--fg)]">{formatClock(currentTime)}</span>
        <span className="mx-0.5 opacity-55">/</span>
        <span>{formatClock(duration)}</span>
      </span>

      {/* Mute / Unmute + hover volume slider */}
      <div
        className="relative flex shrink-0 items-center gap-1"
        onMouseEnter={() => setVolumeHovered(true)}
        onMouseLeave={() => setVolumeHovered(false)}
      >
        <button
          type="button"
          onClick={toggleMute}
          aria-label={muted ? 'Unmute video' : 'Mute video'}
          className={cn(
            'inline-flex size-6 items-center justify-center rounded-full transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent)]',
            muted
              ? 'text-[var(--muted)] hover:text-[var(--fg)]'
              : 'text-[var(--fg)] hover:text-[var(--accent)]',
          )}
        >
          {muted || volume <= 0.01 ? (
            <VolumeX className="size-3.5" />
          ) : (
            <Volume2 className="size-3.5" />
          )}
        </button>

        <div
          className={cn(
            'overflow-hidden transition-all duration-150',
            volumeHovered ? 'w-14 opacity-100' : 'w-0 opacity-0',
          )}
        >
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={effectiveVolume}
            onChange={(e) => {
              const nextVol = Number.parseFloat(e.target.value)
              setVolume(nextVol)
              setMuted(nextVol <= 0.01)
            }}
            aria-label="Volume"
            style={{
              background: `linear-gradient(to right, var(--accent) 0%, var(--accent) ${volumePct}%, color-mix(in srgb, var(--fg) 22%, transparent) ${volumePct}%, color-mix(in srgb, var(--fg) 22%, transparent) 100%)`,
            }}
            className={cn(
              'h-1 w-14 cursor-pointer appearance-none rounded-full outline-none',
              '[&::-webkit-slider-thumb]:size-2.5 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-[var(--accent)]',
              '[&::-moz-range-thumb]:size-2.5 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-[var(--accent)]',
            )}
          />
        </div>
      </div>

      {/* Fullscreen */}
      <button
        type="button"
        onClick={toggleFullscreen}
        aria-label={fullscreenLabel || (onFullscreenOverride ? 'Open full screen in Zenko Browser' : 'Toggle fullscreen')}
        title={fullscreenLabel || (onFullscreenOverride ? 'Open full screen in Zenko Browser' : 'Toggle fullscreen')}
        className="inline-flex size-6 shrink-0 items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:text-[var(--fg)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent)]"
      >
        <Maximize2 className="size-3.5" />
      </button>
    </div>
  )

  return (
    <div
      ref={containerRef}
      data-slot="zenko-video-player"
      data-playing={playing ? 'true' : 'false'}
      onClick={(e) => {
        e.stopPropagation()
        togglePlay()
      }}
      onKeyDown={(e) => {
        if (e.key === ' ' || e.key === 'Enter') {
          e.preventDefault()
          e.stopPropagation()
          togglePlay()
        }
      }}
      tabIndex={0}
      role="region"
      aria-label="Zenko Video Player"
      className={cn(
        'relative flex size-full select-none flex-col overflow-hidden bg-transparent outline-none',
        className,
      )}
    >
      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden">
        {src ? (
          <video
            ref={videoRef}
            src={src}
            poster={poster}
            loop={loop}
            muted={muted}
            playsInline
            preload="metadata"
            onLoadedMetadata={(e) => {
              const d = e.currentTarget.duration
              if (Number.isFinite(d) && d > 0) setDuration(d)
            }}
            onLoadedData={() => {
              onLoadedData?.()
            }}
            onError={() => {
              onError?.()
            }}
            onTimeUpdate={(e) => {
              setCurrentTime(e.currentTarget.currentTime)
            }}
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onEnded={() => {
              if (!loop) setPlaying(false)
            }}
            className={cn('size-full cursor-pointer object-contain', videoClassName)}
          />
        ) : (
          <div className="size-full cursor-pointer">{demoSlot}</div>
        )}

        {/* Centered translucent play affordance when paused */}
        {!playing ? (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation()
              togglePlay()
            }}
            aria-label="Play video"
            className="pointer-events-auto absolute top-1/2 left-1/2 z-10 inline-flex size-11 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--bg)]/80 text-[var(--fg)] shadow-sm backdrop-blur-md transition-all duration-150 hover:scale-105 hover:border-[var(--accent)]/70 hover:text-[var(--accent)]"
          >
            <Play className="size-4.5 translate-x-[1px] fill-current" />
          </button>
        ) : null}

        {playerStyle !== 'cinema_dock' ? controlsBar : null}
      </div>

      {playerStyle === 'cinema_dock' ? controlsBar : null}
    </div>
  )
}
