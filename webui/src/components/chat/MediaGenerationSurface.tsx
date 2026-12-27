/**
 * Unified Progressive Media Generation Surface for Zenko Images, SVGs, Diagrams & Videos.
 * - Default image/SVG variant (`beui_dither`) renders directly through `@beui/image-generation`.
 * - Adds 4 additional image/SVG animation variants and 5 dedicated cinema/video variants.
 * - Strictly honors Zenko's 60/30/10 global theme tokens (`--bg`, `--surface`, `--fg`, `--muted`, `--border`, `--accent`)
 *   and `prefers-reduced-motion`, with zero layout shift from queued -> generating -> refining -> complete.
 */

import {
  Check,
  CircleAlert,
  Download,
  ExternalLink,
  Eye,
  Play,
  RotateCcw,
  Sparkles,
} from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import {
  BeuiDitherField,
  BeuiDitherMark,
  IMAGE_GEN_MEDIA_STATE,
  IMAGE_GEN_OVERLAY_OPACITY,
  ImageGeneration,
  type ImageGenerationStatus,
} from '@/components/beui-kit/components/agents/image-generation'
import { IconSwap } from '@/components/beui-kit/components/agents/icon-swap'
import { EASE_IN_OUT, EASE_OUT, SPRING_PRESS } from '@/components/beui-kit/lib/ease'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoVideoPlayer } from '@/components/ui/ZenkoVideoPlayer'
import { useZCraftPreview } from '@/components/chat/ZCraftPreviewContext'
import { buildZCraftTargetFromTool } from '@/components/chat/ZCraftArtifactCard'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'
import {
  MEDIA_GEN_VIDEO_PREVIEW_EXTS,
  resolveMediaGenOptions,
  type ImageGenAnimationVariant,
  type MediaBadgeVisibility,
  type MediaGenKind,
  type MediaGenSizePreset,
  type MediaGenerationDescriptor,
  type VideoGenAnimationVariant,
  type VideoPlayerStyle,
} from '@/lib/media-generation'
import type { ComponentSlots } from '@/lib/types'
import {
  baseNameFromPath,
  buildFullscreenPreviewUrl,
  buildZCraftDownloadUrl,
  buildZCraftInlineMediaUrl,
  extFromPath,
  openLocalZCraftPath,
  openUrlInZenkoBrowser,
} from '@/lib/zcraft-links'
import { cn } from '@/lib/utils'

export interface MediaGenerationSurfaceProps {
  mediaKind: MediaGenKind
  status?: ImageGenerationStatus
  imageVariant?: ImageGenAnimationVariant
  videoVariant?: VideoGenAnimationVariant
  size?: MediaGenSizePreset
  badgeVisibility?: MediaBadgeVisibility
  videoPlayerStyle?: VideoPlayerStyle
  interactive?: boolean
  showPrompt?: boolean
  showStatus?: boolean
  prompt?: string
  resolution?: string
  aspectRatio?: CSSProperties['aspectRatio']
  statusText?: string
  fps?: number
  chromeClass?: string
  className?: string
  children?: ReactNode
  onOpenPreview?: () => void
  onOpenDesktop?: () => void
  downloadUrl?: string
  downloadFilename?: string
  onRetry?: () => void
}

const SURFACE_BADGE_VISIBILITY_CLASS: Readonly<Record<MediaBadgeVisibility, string>> = {
  hover_only:
    'opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100',
  always: 'opacity-100',
  hidden: 'hidden',
}

const SIZE_CONTAINER_CLASS: Readonly<Record<MediaGenSizePreset, string>> = {
  compact: 'max-w-[270px]',
  balanced: 'max-w-[420px]',
  fluid: 'max-w-full',
}

const STATUS_LABELS: Readonly<Record<MediaGenKind, Record<ImageGenerationStatus, string>>> = {
  image: {
    queued: 'Queued image render',
    generating: 'Generating image',
    refining: 'Refining pixels',
    complete: 'Image ready',
    error: 'Image generation failed',
  },
  svg: {
    queued: 'Queued vector layout',
    generating: 'Composing SVG vector',
    refining: 'Aligning geometry & typography',
    complete: 'Vector SVG ready',
    error: 'SVG render failed',
  },
  video: {
    queued: 'Queued video timeline',
    generating: 'Rendering video frames',
    refining: 'Encoding & muxing stream',
    complete: 'Video ready',
    error: 'Video render failed',
  },
}

/** Deterministic live ticker driving smooth SMPTE timecode + asymptotic render progress while active. */
function useRenderTelemetry(active: boolean, fps: number, reduce: boolean) {
  const [elapsedMs, setElapsedMs] = useState(0)

  useEffect(() => {
    if (!active) {
      setElapsedMs(0)
      return
    }
    const start = performance.now()
    if (reduce) {
      setElapsedMs(1400)
      return
    }
    let raf = 0
    const tick = (now: number) => {
      setElapsedMs(now - start)
      raf = window.requestAnimationFrame(tick)
    }
    raf = window.requestAnimationFrame(tick)
    return () => window.cancelAnimationFrame(raf)
  }, [active, reduce])

  const totalSec = elapsedMs / 1000
  const mins = Math.floor(totalSec / 60)
  const secs = Math.floor(totalSec % 60)
  const frames = Math.floor((totalSec % 1) * Math.max(1, fps))
  const pad2 = (n: number) => String(n).padStart(2, '0')
  const timecode = `00:${pad2(mins)}:${pad2(secs)}:${pad2(frames)}`
  // Smooth asymptotic curve approaching 94% while rendering (never stalls harshly)
  const progressPct = active ? Math.min(94, Math.round((1 - Math.exp(-totalSec / 6.5)) * 96)) : 100
  const frameIndex = Math.max(1, Math.floor(totalSec * Math.max(1, fps)))
  return { elapsedMs, timecode, progressPct, frameIndex }
}

/* ============================================================================
 * Image / SVG Animation Overlays (4 Additional Variants beside @beui/image-generation)
 * ========================================================================== */

function DiffusionVeilOverlay({
  status,
  reduce,
  interactive,
}: {
  status: ImageGenerationStatus
  reduce: boolean
  interactive: boolean
}) {
  const [spot, setSpot] = useState({ x: 50, y: 50 })
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      onPointerMove={(e) => {
        if (!interactive || reduce) return
        const rect = e.currentTarget.getBoundingClientRect()
        if (rect.width > 0 && rect.height > 0) {
          setSpot({
            x: ((e.clientX - rect.left) / rect.width) * 100,
            y: ((e.clientY - rect.top) / rect.height) * 100,
          })
        }
      }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <motion.div
        animate={
          reduce
            ? undefined
            : {
                scale: [1, 1.14, 0.98, 1],
                rotate: [0, 8, -6, 0],
              }
        }
        transition={{ duration: 6.4, ease: EASE_IN_OUT, repeat: Number.POSITIVE_INFINITY }}
        className="absolute -inset-8"
        style={{
          background: `radial-gradient(circle at ${spot.x}% ${spot.y}%, color-mix(in srgb, var(--accent) 26%, transparent) 0%, color-mix(in srgb, var(--fg) 8%, transparent) 38%, transparent 72%)`,
        }}
      />
      <div
        className="absolute inset-0 opacity-35"
        style={{
          backgroundImage:
            'radial-gradient(color-mix(in srgb, var(--fg) 22%, transparent) 1px, transparent 1px)',
          backgroundSize: '12px 12px',
        }}
      />
      <motion.div
        animate={reduce ? undefined : { opacity: [0.35, 0.72, 0.35] }}
        transition={{ duration: 2.6, ease: EASE_IN_OUT, repeat: Number.POSITIVE_INFINITY }}
        className="absolute inset-0 backdrop-blur-[6px]"
      />
    </motion.div>
  )
}

function LaserScanlineOverlay({
  status,
  reduce,
  isSvg,
}: {
  status: ImageGenerationStatus
  reduce: boolean
  isSvg: boolean
}) {
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.38, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <div
        className="absolute inset-0 opacity-50"
        style={{
          backgroundImage:
            'linear-gradient(to right, color-mix(in srgb, var(--border) 65%, transparent) 1px, transparent 1px), linear-gradient(to bottom, color-mix(in srgb, var(--border) 65%, transparent) 1px, transparent 1px)',
          backgroundSize: '24px 24px',
        }}
      />
      {isSvg ? (
        <div className="pointer-events-none absolute inset-4 rounded-lg border border-dashed border-[var(--border)]/80" />
      ) : null}
      <motion.div
        animate={reduce ? undefined : { y: ['-15%', '115%'] }}
        transition={{
          duration: 2.2,
          ease: EASE_IN_OUT,
          repeat: Number.POSITIVE_INFINITY,
          repeatType: 'reverse',
        }}
        className="absolute inset-x-0 top-0 h-14"
        style={{
          background:
            'linear-gradient(to bottom, transparent 0%, color-mix(in srgb, var(--accent) 22%, transparent) 78%, var(--accent) 100%)',
        }}
      />
    </motion.div>
  )
}

function PixelMatrixOverlay({
  status,
  reduce,
}: {
  status: ImageGenerationStatus
  reduce: boolean
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx) return

    let raf = 0
    let w = 0
    let h = 0
    let fg = '#f5f5f6'
    let accent = '#ea5829'

    const resize = () => {
      const rect = canvas.getBoundingClientRect()
      w = rect.width || 240
      h = rect.height || 160
      const dpr = Math.min(window.devicePixelRatio || 1, 2)
      canvas.width = Math.round(w * dpr)
      canvas.height = Math.round(h * dpr)
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      const root = window.getComputedStyle(document.documentElement)
      fg = root.getPropertyValue('--fg').trim() || '#f5f5f6'
      accent = root.getPropertyValue('--accent').trim() || '#ea5829'
      if (reduce) draw(0)
    }

    const draw = (time: number) => {
      ctx.clearRect(0, 0, w, h)
      const tile = 16
      const cols = Math.ceil(w / tile)
      const rows = Math.ceil(h / tile)
      const phase = reduce ? 1.4 : time / 520

      for (let r = 0; r < rows; r++) {
        for (let c = 0; c < cols; c++) {
          // Deterministic diagonal harmonic wave across quantized blocks
          const wave = Math.sin(c * 0.48 + r * 0.36 - phase) * 0.5 + 0.5
          const hash = ((c * 37 + r * 17) % 11) / 11
          const strength = wave * 0.72 + hash * 0.28
          ctx.fillStyle = strength > 0.84 ? accent : fg
          ctx.globalAlpha = 0.05 + strength * 0.28
          ctx.fillRect(c * tile + 2, r * tile + 2, tile - 4, tile - 4)
        }
      }
      ctx.globalAlpha = 1
      if (!reduce) raf = window.requestAnimationFrame(draw)
    }

    const ro = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(resize)
    resize()
    ro?.observe(canvas)
    draw(0)
    return () => {
      if (raf) window.cancelAnimationFrame(raf)
      ro?.disconnect()
    }
  }, [reduce])

  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <canvas ref={canvasRef} className="absolute inset-0 size-full" />
    </motion.div>
  )
}

function AuroraShimmerOverlay({
  status,
  reduce,
}: {
  status: ImageGenerationStatus
  reduce: boolean
}) {
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <motion.div
        animate={reduce ? undefined : { x: ['-60%', '140%'] }}
        transition={{ duration: 2.1, ease: EASE_IN_OUT, repeat: Number.POSITIVE_INFINITY }}
        className="absolute inset-y-0 -left-1/2 w-2/3 -skew-x-12"
        style={{
          background:
            'linear-gradient(90deg, transparent 0%, color-mix(in srgb, var(--fg) 10%, transparent) 42%, color-mix(in srgb, var(--accent) 16%, transparent) 55%, transparent 100%)',
        }}
      />
    </motion.div>
  )
}

/* ============================================================================
 * Video / Motion Animation Overlays (5 Dedicated Video Generation Variants)
 * ========================================================================== */

interface VideoOverlayProps {
  status: ImageGenerationStatus
  reduce: boolean
  interactive: boolean
  timecode: string
  progressPct: number
  frameIndex: number
}

function CinemaDitherReelOverlay({
  status,
  reduce,
  interactive,
  timecode,
  progressPct,
}: VideoOverlayProps) {
  const sprockets = Array.from({ length: 12 })
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <BeuiDitherField
        interactive={interactive}
        reduce={reduce}
        status={status}
        accentCluster={true}
      />
      {/* Top & bottom cinema sprocket rails */}
      <div className="pointer-events-none absolute inset-x-0 top-0 flex items-center justify-between border-b border-[var(--border)]/60 bg-[var(--bg)]/65 px-2.5 py-1.5 backdrop-blur-[2px]">
        <div className="flex items-center gap-1.5">
          <span className="size-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
          <span className="font-mono text-[10px] tracking-wider text-[var(--fg)]/85 tabular-nums">
            {timecode}
          </span>
        </div>
        <div className="hidden items-center gap-1.5 sm:flex">
          {sprockets.slice(0, 6).map((_, i) => (
            <span
              key={i}
              className="h-1 w-2 rounded-[1px] bg-[var(--fg)]/20"
            />
          ))}
        </div>
      </div>

      {/* Bottom timeline scrubber */}
      <div className="pointer-events-none absolute inset-x-3 bottom-2.5 flex flex-col gap-1">
        <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--bg)]/70">
          <motion.div
            className="h-full rounded-full bg-[var(--accent)]"
            animate={{ width: `${progressPct}%` }}
            transition={{ duration: 0.25, ease: EASE_OUT }}
          />
        </div>
      </div>
    </motion.div>
  )
}

function FilmstripFramesOverlay({
  status,
  reduce,
  timecode,
  frameIndex,
  progressPct,
}: VideoOverlayProps) {
  const cells = [0, 1, 2, 3, 4, 5]
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 flex flex-col justify-between overflow-hidden bg-transparent p-3"
    >
      <div className="flex items-center justify-between font-mono text-[10px] text-[var(--muted)] tabular-nums">
        <span className="inline-flex items-center gap-1.5 text-[var(--fg)]">
          <Play className="size-3 text-[var(--accent)]" />
          F {String(frameIndex).padStart(3, '0')}
        </span>
        <span>{timecode}</span>
      </div>

      <div className="relative my-auto overflow-hidden py-2">
        <motion.div
          animate={reduce ? undefined : { x: ['0%', '-38%'] }}
          transition={{ duration: 4.5, ease: 'linear', repeat: Number.POSITIVE_INFINITY }}
          className="flex w-[160%] items-center gap-2"
        >
          {cells.map((idx) => (
            <div
              key={idx}
              className={cn(
                'relative h-16 flex-1 overflow-hidden rounded-lg border bg-[var(--surface)]',
                idx % 3 === 1 ? 'border-[var(--accent)]/60' : 'border-[var(--border)]',
              )}
            >
              <div className="absolute inset-x-2 top-2 h-1.5 w-1/2 rounded-full bg-[var(--fg)]/18" />
              <div className="absolute inset-x-2 top-5 h-1 w-2/3 rounded-full bg-[var(--fg)]/10" />
              <div className="absolute inset-x-2 bottom-2 h-1 w-1/3 rounded-full bg-[var(--accent)]/45" />
            </div>
          ))}
        </motion.div>
        {/* Center playhead needle */}
        <div className="pointer-events-none absolute inset-y-0 left-1/2 w-[1.5px] -translate-x-1/2 bg-[var(--accent)]" />
      </div>

      <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--surface)]">
        <div
          className="h-full rounded-full bg-[var(--accent)] transition-all duration-200"
          style={{ width: `${progressPct}%` }}
        />
      </div>
    </motion.div>
  )
}

function TimelineWaveformOverlay({
  status,
  reduce,
  timecode,
  progressPct,
}: VideoOverlayProps) {
  const bars = [26, 52, 38, 76, 62, 92, 46, 84, 58, 70, 34, 88, 54, 66, 42, 74, 48, 30]
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 flex flex-col justify-between overflow-hidden bg-transparent p-3.5"
    >
      <div className="flex items-center justify-between font-mono text-[10px] tabular-nums">
        <span className="rounded border border-[var(--border)] bg-[var(--bg)]/80 px-1.5 py-0.5 text-[var(--fg)]">
          {timecode}
        </span>
        <span className="text-[var(--muted)]">{progressPct}%</span>
      </div>

      <div className="my-auto flex h-16 items-end justify-center gap-1 px-2">
        {bars.map((heightPct, idx) => (
          <motion.span
            key={idx}
            animate={
              reduce
                ? undefined
                : {
                    scaleY: [0.35, 1, 0.5, 0.85, 0.35],
                  }
            }
            transition={{
              duration: 1.5 + (idx % 4) * 0.25,
              delay: idx * 0.06,
              ease: EASE_IN_OUT,
              repeat: Number.POSITIVE_INFINITY,
            }}
            style={{ height: `${heightPct}%`, transformOrigin: 'bottom' }}
            className={cn(
              'w-1.5 rounded-full',
              idx % 5 === 0 ? 'bg-[var(--accent)]' : 'bg-[var(--fg)]/32',
            )}
          />
        ))}
      </div>

      {/* Dual track lane (Video + Audio) */}
      <div className="flex flex-col gap-1">
        <div className="h-1.5 w-full overflow-hidden rounded-sm bg-[var(--bg)]/80">
          <div
            className="h-full bg-[var(--accent)] transition-all duration-200"
            style={{ width: `${progressPct}%` }}
          />
        </div>
        <div className="h-1 w-full overflow-hidden rounded-sm bg-[var(--bg)]/60">
          <div
            className="h-full bg-[var(--fg)]/35 transition-all duration-200"
            style={{ width: `${Math.min(100, progressPct + 6)}%` }}
          />
        </div>
      </div>
    </motion.div>
  )
}

function ShutterApertureOverlay({
  status,
  reduce,
  timecode,
  progressPct,
}: VideoOverlayProps) {
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 flex items-center justify-center overflow-hidden bg-transparent"
    >
      {/* Viewfinder corner reticles */}
      <span className="absolute top-3 left-3 size-3.5 border-t-2 border-l-2 border-[var(--fg)]/35" />
      <span className="absolute top-3 right-3 size-3.5 border-t-2 border-r-2 border-[var(--fg)]/35" />
      <span className="absolute bottom-3 left-3 size-3.5 border-b-2 border-l-2 border-[var(--fg)]/35" />
      <span className="absolute bottom-3 right-3 size-3.5 border-b-2 border-r-2 border-[var(--fg)]/35" />

      {/* Rotating shutter iris */}
      <div className="relative flex size-16 items-center justify-center">
        <motion.div
          animate={reduce ? undefined : { rotate: 360 }}
          transition={{ duration: 5.5, ease: 'linear', repeat: Number.POSITIVE_INFINITY }}
          className="absolute inset-0 rounded-full border border-dashed border-[var(--accent)]/70"
        />
        <motion.div
          animate={reduce ? undefined : { scale: [0.82, 1.06, 0.82] }}
          transition={{ duration: 2.2, ease: EASE_IN_OUT, repeat: Number.POSITIVE_INFINITY }}
          className="size-8 rounded-full border-2 border-[var(--fg)]/45 bg-[var(--accent)]/12"
        />
      </div>

      <div className="absolute bottom-3 left-6 right-6 flex items-center justify-between font-mono text-[10px] text-[var(--muted)] tabular-nums">
        <span className="inline-flex items-center gap-1.5 text-[var(--fg)]">
          <span className="size-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
          ENC
        </span>
        <span>
          {timecode} · {progressPct}%
        </span>
      </div>
    </motion.div>
  )
}

function ScanReelOverlay({
  status,
  reduce,
  timecode,
  progressPct,
}: VideoOverlayProps) {
  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      {/* Safe-zone broadcast guide */}
      <div className="absolute inset-4 rounded border border-[var(--border)]/65" />
      <div
        className="absolute inset-0 opacity-25"
        style={{
          backgroundImage:
            'repeating-linear-gradient(0deg, color-mix(in srgb, var(--fg) 18%, transparent) 0px, color-mix(in srgb, var(--fg) 18%, transparent) 1px, transparent 1px, transparent 4px)',
        }}
      />
      <motion.div
        animate={reduce ? undefined : { y: ['-10%', '110%'] }}
        transition={{ duration: 1.9, ease: 'linear', repeat: Number.POSITIVE_INFINITY }}
        className="absolute inset-x-0 top-0 h-10"
        style={{
          background:
            'linear-gradient(to bottom, transparent 0%, color-mix(in srgb, var(--accent) 28%, transparent) 85%, var(--accent) 100%)',
        }}
      />
      <div className="absolute right-3 bottom-2.5 left-3 flex items-center justify-between font-mono text-[10px] text-[var(--fg)]/85 tabular-nums">
        <span>{timecode}</span>
        <span>{progressPct}%</span>
      </div>
    </motion.div>
  )
}

/* ============================================================================
 * Declarative Variant Dispatch Tables (Zero if/else chains)
 * ========================================================================== */

const VIDEO_OVERLAY_RENDERERS: Readonly<
  Record<VideoGenAnimationVariant, (props: VideoOverlayProps) => ReactNode>
> = {
  beui_cinema_dither: (p) => <CinemaDitherReelOverlay {...p} />,
  filmstrip_frames: (p) => <FilmstripFramesOverlay {...p} />,
  timeline_waveform: (p) => <TimelineWaveformOverlay {...p} />,
  shutter_aperture: (p) => <ShutterApertureOverlay {...p} />,
  scan_reel: (p) => <ScanReelOverlay {...p} />,
}

const IMAGE_ALT_OVERLAY_RENDERERS: Readonly<
  Record<
    Exclude<ImageGenAnimationVariant, 'beui_dither'>,
    (props: {
      status: ImageGenerationStatus
      reduce: boolean
      interactive: boolean
      isSvg: boolean
    }) => ReactNode
  >
> = {
  diffusion_veil: ({ status, reduce, interactive }) => (
    <DiffusionVeilOverlay status={status} reduce={reduce} interactive={interactive} />
  ),
  laser_scanline: ({ status, reduce, isSvg }) => (
    <LaserScanlineOverlay status={status} reduce={reduce} isSvg={isSvg} />
  ),
  pixel_matrix: ({ status, reduce }) => <PixelMatrixOverlay status={status} reduce={reduce} />,
  aurora_shimmer: ({ status, reduce }) => <AuroraShimmerOverlay status={status} reduce={reduce} />,
}

/* ============================================================================
 * Public Unified Component
 * ========================================================================== */

export function MediaGenerationSurface({
  mediaKind,
  status = 'generating',
  imageVariant = 'beui_dither',
  videoVariant = 'beui_cinema_dither',
  size = 'balanced',
  badgeVisibility = 'hover_only',
  interactive = true,
  showPrompt = true,
  showStatus = true,
  prompt,
  resolution,
  aspectRatio,
  statusText,
  fps = 24,
  chromeClass,
  className,
  children,
  onOpenPreview,
  onOpenDesktop,
  downloadUrl,
  downloadFilename,
  onRetry,
}: MediaGenerationSurfaceProps) {
  const reduce = useReducedMotion() ?? false
  const active = status === 'queued' || status === 'generating' || status === 'refining'
  const resolvedAspect =
    aspectRatio ?? (mediaKind === 'video' ? '16 / 9' : mediaKind === 'svg' ? '16 / 10' : '1 / 1')
  const resolvedResolution =
    badgeVisibility !== 'hidden'
      ? (resolution ?? (mediaKind === 'video' ? '1280 × 720' : '1024 × 1024'))
      : ''
  const resolvedStatusText = statusText ?? STATUS_LABELS[mediaKind][status]
  const resolvedPrompt = showPrompt ? prompt : undefined
  const widthClass = SIZE_CONTAINER_CLASS[size] ?? SIZE_CONTAINER_CLASS.balanced

  const { timecode, progressPct, frameIndex } = useRenderTelemetry(
    active && mediaKind === 'video',
    fps,
    reduce,
  )

  const actionsSlot =
    status === 'complete' && (onOpenPreview || onOpenDesktop || downloadUrl) ? (
      <div className="absolute top-2.5 right-2.5 z-30 flex items-center gap-1 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100">
        {onOpenPreview ? (
          <ZenkoTooltip label="Open in Preview Sidebar" side="bottom">
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                onOpenPreview()
              }}
              aria-label="Open in Preview Sidebar"
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/85 text-[var(--fg)] backdrop-blur-sm transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
            >
              <Eye className="size-3.5" />
            </button>
          </ZenkoTooltip>
        ) : null}
        {onOpenDesktop ? (
          <ZenkoTooltip label="Open in desktop app" side="bottom">
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                onOpenDesktop()
              }}
              aria-label="Open in desktop app"
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/85 text-[var(--fg)] backdrop-blur-sm transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
            >
              <ExternalLink className="size-3.5" />
            </button>
          </ZenkoTooltip>
        ) : null}
        {downloadUrl ? (
          <ZenkoTooltip label={`Download ${downloadFilename || 'file'}`} side="bottom">
            <a
              href={downloadUrl}
              download={downloadFilename}
              onClick={(e) => e.stopPropagation()}
              aria-label={`Download ${downloadFilename || 'file'}`}
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/85 text-[var(--fg)] backdrop-blur-sm transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)]"
            >
              <Download className="size-3.5" />
            </a>
          </ZenkoTooltip>
        ) : null}
      </div>
    ) : null

  // Native official @beui/image-generation path when image/SVG uses `beui_dither`
  if (mediaKind !== 'video' && imageVariant === 'beui_dither') {
    return (
      <div
        data-slot="media-generation-surface"
        data-media-kind={mediaKind}
        data-variant={imageVariant}
        onClick={status === 'complete' ? onOpenPreview : undefined}
        className={cn(
          'w-full',
          widthClass,
          status === 'complete' && onOpenPreview && 'cursor-pointer',
          className,
        )}
      >
        <ImageGeneration
          status={status}
          prompt={resolvedPrompt}
          resolution={resolvedResolution}
          badgeVisibility={badgeVisibility}
          aspectRatio={resolvedAspect}
          size="fluid"
          interactive={interactive}
          statusText={resolvedStatusText}
          showStatus={showStatus}
          onRetry={onRetry}
          frameClassName={chromeClass}
          actionsSlot={actionsSlot}
        >
          {children}
        </ImageGeneration>
      </div>
    )
  }

  const mediaState = IMAGE_GEN_MEDIA_STATE[status]
  const activeOverlay =
    mediaKind === 'video'
      ? (VIDEO_OVERLAY_RENDERERS[videoVariant] ?? VIDEO_OVERLAY_RENDERERS.beui_cinema_dither)({
          status,
          reduce,
          interactive,
          timecode,
          progressPct,
          frameIndex,
        })
      : (
          IMAGE_ALT_OVERLAY_RENDERERS[
            imageVariant as Exclude<ImageGenAnimationVariant, 'beui_dither'>
          ] ?? IMAGE_ALT_OVERLAY_RENDERERS.diffusion_veil
        )({
          status,
          reduce,
          interactive,
          isSvg: mediaKind === 'svg',
        })

  const statusMark =
    status === 'complete' ? (
      <Check aria-hidden="true" className="size-3.5 text-[var(--accent)]" />
    ) : status === 'error' ? (
      <CircleAlert aria-hidden="true" className="size-3.5 text-[var(--accent)]" />
    ) : mediaKind === 'video' ? (
      <Play aria-hidden="true" className="size-3.5 animate-pulse text-[var(--accent)]" />
    ) : imageVariant === 'aurora_shimmer' ? (
      <Sparkles aria-hidden="true" className="size-3.5 animate-pulse text-[var(--accent)]" />
    ) : (
      <BeuiDitherMark status={status} reduce={reduce} />
    )

  return (
    <div
      data-slot="media-generation-surface"
      data-media-kind={mediaKind}
      data-variant={mediaKind === 'video' ? videoVariant : imageVariant}
      data-state={status}
      aria-busy={active}
      onClick={status === 'complete' && mediaKind !== 'video' ? onOpenPreview : undefined}
      className={cn(
        'w-full',
        widthClass,
        status === 'complete' && mediaKind !== 'video' && onOpenPreview && 'cursor-pointer',
        className,
      )}
    >
      <div
        role="img"
        aria-label={resolvedPrompt ? `${resolvedStatusText}: ${resolvedPrompt}` : resolvedStatusText}
        style={{ aspectRatio: resolvedAspect }}
        className={cn(
          'group relative isolate w-full overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface)]',
          chromeClass,
        )}
      >
        <motion.div
          aria-hidden={children ? undefined : true}
          initial={false}
          animate={
            reduce
              ? { opacity: mediaState.opacity }
              : {
                  filter: mediaState.filter,
                  opacity: mediaState.opacity,
                  scale: mediaState.scale,
                }
          }
          transition={reduce ? { duration: 0 } : { duration: 0.4, ease: EASE_OUT }}
          className="absolute inset-0 [&>*]:size-full [&_img]:size-full [&_img]:object-contain"
        >
          {children}
        </motion.div>

        <AnimatePresence initial={false}>
          {active ? (
            <motion.div
              key={`${mediaKind}-${mediaKind === 'video' ? videoVariant : imageVariant}`}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: reduce ? 0 : 0.25, ease: EASE_OUT }}
              className="absolute inset-0"
            >
              {activeOverlay}
            </motion.div>
          ) : null}
        </AnimatePresence>

        {resolvedResolution && badgeVisibility !== 'hidden' ? (
          <span
            className={cn(
              'pointer-events-none absolute top-2.5 left-2.5 z-20 rounded-full border border-[var(--border)]/80 bg-[var(--bg)]/82 px-2 py-0.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)] backdrop-blur-sm',
              SURFACE_BADGE_VISIBILITY_CLASS[badgeVisibility],
            )}
          >
            {resolvedResolution}
          </span>
        ) : null}

        {actionsSlot}
      </div>

      {showStatus || resolvedPrompt ? (
        <div className="mt-2.5 text-left">
          {showStatus ? (
            <div
              aria-live="polite"
              className={cn(
                'flex min-h-5 items-center gap-2 text-[13px] font-medium text-[var(--fg)]',
                status === 'error' && 'text-[var(--accent)]',
              )}
            >
              <IconSwap id={active ? 'active' : status}>{statusMark}</IconSwap>
              <AnimatePresence mode="popLayout" initial={false}>
                <motion.span
                  key={resolvedStatusText}
                  initial={reduce ? false : { opacity: 0, y: 4 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={reduce ? undefined : { opacity: 0, y: -4 }}
                  transition={{ duration: reduce ? 0 : 0.15, ease: EASE_OUT }}
                >
                  {resolvedStatusText}
                </motion.span>
              </AnimatePresence>
            </div>
          ) : null}
          {resolvedPrompt ? (
            <p className="mt-0.5 truncate text-[11.5px] text-[var(--muted)]">
              “{resolvedPrompt}”
            </p>
          ) : null}
        </div>
      ) : null}

      {status === 'error' && onRetry ? (
        <motion.button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            onRetry()
          }}
          whileTap={reduce ? undefined : { scale: 0.96 }}
          transition={SPRING_PRESS}
          className="mt-2.5 inline-flex min-h-8 items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 text-[12px] font-medium text-[var(--fg)] outline-none transition-colors hover:border-[var(--accent)]/60"
        >
          <RotateCcw aria-hidden="true" className="size-3.5" />
          Try again
        </motion.button>
      ) : null}
    </div>
  )
}

/* ============================================================================
 * Live Tool & Model Media Wrappers (Chat Flow + Activity Trace)
 * ========================================================================== */

function parseJsonSafe(raw: string | undefined): Record<string, unknown> {
  if (!raw) return {}
  try {
    const parsed = JSON.parse(raw)
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : {}
  } catch {
    return {}
  }
}

function resolveExternalMediaUrl(out: Record<string, unknown>): string | null {
  for (const key of ['image_url', 'video_url', 'media_url', 'data_url', 'url']) {
    const val = out[key]
    if (typeof val === 'string') {
      const t = val.trim()
      if (
        t.startsWith('https://') ||
        t.startsWith('http://') ||
        t.startsWith('/api/') ||
        t.startsWith('data:image/png;base64,') ||
        t.startsWith('data:image/jpeg;base64,') ||
        t.startsWith('data:image/webp;base64,') ||
        t.startsWith('data:image/gif;base64,')
      ) {
        return t
      }
    }
  }
  return null
}

/**
 * Progressive tool-bound media card: shows the user's configured Image/SVG/Video animation
 * while `tool.status === 'running'`, transitions cleanly through `refining`, and reveals the
 * rendered image/SVG/video inline with preview-sidebar & download actions when complete.
 */
export function MediaToolRenderCard({
  tool,
  args,
  descriptor,
  chatSlot,
  sizeOverride,
  onRetry,
  className,
}: {
  tool: NormalizedToolStep
  args: Record<string, unknown>
  descriptor: MediaGenerationDescriptor
  chatSlot?: ComponentSlots['chat_page']
  sizeOverride?: MediaGenSizePreset
  onRetry?: () => void
  className?: string
}) {
  const previewCtx = useZCraftPreview()
  const [refiningPhase, setRefiningPhase] = useState(false)
  const [mediaLoaded, setMediaLoaded] = useState(false)

  useEffect(() => {
    if (tool.status !== 'running') {
      setRefiningPhase(false)
      return
    }
    const timer = window.setTimeout(() => setRefiningPhase(true), 3200)
    return () => window.clearTimeout(timer)
  }, [tool.status])

  const out = parseJsonSafe(tool.content)
  const rawTarget = buildZCraftTargetFromTool(tool, args)
  const effectivePath = rawTarget.path || descriptor.outputPath || ''
  const target =
    effectivePath && effectivePath !== rawTarget.path
      ? {
          ...rawTarget,
          path: effectivePath,
          ext: extFromPath(effectivePath),
          filename: baseNameFromPath(effectivePath),
        }
      : rawTarget
  const hasLocalTarget = target.path.length > 0
  const externalUrl = hasLocalTarget ? null : resolveExternalMediaUrl(out)
  const inlineMediaUrl = hasLocalTarget ? buildZCraftInlineMediaUrl(target.path) : externalUrl
  const downloadUrl = hasLocalTarget ? buildZCraftDownloadUrl(target.path) : externalUrl ?? undefined

  const isVideoElement =
    MEDIA_GEN_VIDEO_PREVIEW_EXTS.has(target.ext) ||
    (descriptor.kind === 'video' &&
      target.ext !== 'gif' &&
      target.ext !== 'apng' &&
      target.ext !== 'svg')

  useEffect(() => {
    // Completed outputs without an inline image/video URL transition immediately to complete
    if (tool.status === 'ok' && !inlineMediaUrl) {
      setMediaLoaded(true)
    }
  }, [tool.status, inlineMediaUrl])

  const effectiveStatus: ImageGenerationStatus =
    tool.status === 'error'
      ? 'error'
      : tool.status === 'running'
        ? refiningPhase
          ? 'refining'
          : 'generating'
        : mediaLoaded || isVideoElement
          ? 'complete'
          : 'refining'

  const resolvedWidth = typeof out.width === 'number' && out.width > 0 ? out.width : undefined
  const resolvedHeight = typeof out.height === 'number' && out.height > 0 ? out.height : undefined
  const resolutionText =
    resolvedWidth && resolvedHeight
      ? descriptor.kind === 'video' && typeof out.fps === 'number'
        ? `${resolvedWidth} × ${resolvedHeight} · ${Math.round(out.fps)} FPS`
        : `${resolvedWidth} × ${resolvedHeight}`
      : descriptor.resolution
  const aspectRatio =
    resolvedWidth && resolvedHeight ? `${resolvedWidth} / ${resolvedHeight}` : descriptor.aspectRatio

  const opts = resolveMediaGenOptions(chatSlot, descriptor.kind)
  const size = sizeOverride ?? opts.size

  const errorSnippet =
    tool.status === 'error'
      ? typeof out.error === 'string' && out.error.trim().length > 0
        ? out.error.trim().slice(0, 110)
        : tool.content?.trim().slice(0, 110) || undefined
      : undefined

  return (
    <MediaGenerationSurface
      mediaKind={descriptor.kind}
      status={effectiveStatus}
      imageVariant={opts.imageVariant}
      videoVariant={opts.videoVariant}
      videoPlayerStyle={opts.videoPlayerStyle}
      size={size}
      badgeVisibility={opts.badgeVisibility}
      interactive={opts.interactive}
      showPrompt={opts.showPrompt}
      prompt={descriptor.prompt || target.filename}
      resolution={resolutionText}
      aspectRatio={aspectRatio}
      fps={descriptor.fps}
      statusText={errorSnippet}
      chromeClass={opts.chromeClass}
      className={className}
      onOpenPreview={hasLocalTarget ? () => previewCtx.openPreview(target) : undefined}
      onOpenDesktop={
        hasLocalTarget
          ? () => {
              void openLocalZCraftPath(target.path, 'file').then((res) => {
                if (!res.ok) previewCtx.openPreview(target)
              })
            }
          : undefined
      }
      downloadUrl={downloadUrl}
      downloadFilename={target.filename}
      onRetry={onRetry}
    >
      {tool.status === 'ok' && inlineMediaUrl ? (
        isVideoElement ? (
          <ZenkoVideoPlayer
            src={inlineMediaUrl}
            playerStyle={opts.videoPlayerStyle}
            defaultMuted={false}
            loop
            onFullscreenOverride={
              hasLocalTarget
                ? () => {
                    const fsUrl = buildFullscreenPreviewUrl({
                      kind: 'video',
                      path: target.path,
                      title: target.filename,
                      ext: target.ext,
                    })
                    if (fsUrl) void openUrlInZenkoBrowser(fsUrl)
                  }
                : undefined
            }
            onLoadedData={() => setMediaLoaded(true)}
            onError={() => setMediaLoaded(true)}
          />
        ) : (
          <img
            src={inlineMediaUrl}
            alt={descriptor.prompt || target.filename}
            loading="eager"
            decoding="async"
            onLoad={() => setMediaLoaded(true)}
            onError={() => setMediaLoaded(true)}
            className="size-full bg-transparent object-contain"
          />
        )
      ) : null}
    </MediaGenerationSurface>
  )
}

/**
 * Live placeholder animation shown when the active chat model itself is an image-generation
 * or video-generation model (e.g. Imagen, Flux, DALL-E, GPT-Image, Veo, Sora) while streaming.
 */
export function LiveModelMediaGenerationCard({
  mediaKind,
  modelName,
  chatSlot,
  className,
}: {
  mediaKind: MediaGenKind
  modelName?: string
  chatSlot?: ComponentSlots['chat_page']
  className?: string
}) {
  const [refining, setRefining] = useState(false)

  useEffect(() => {
    const timer = window.setTimeout(() => setRefining(true), 3500)
    return () => window.clearTimeout(timer)
  }, [])

  const opts = resolveMediaGenOptions(chatSlot, mediaKind)

  return (
    <MediaGenerationSurface
      mediaKind={mediaKind}
      status={refining ? 'refining' : 'generating'}
      imageVariant={opts.imageVariant}
      videoVariant={opts.videoVariant}
      videoPlayerStyle={opts.videoPlayerStyle}
      size={opts.size}
      badgeVisibility={opts.badgeVisibility}
      interactive={opts.interactive}
      showPrompt={opts.showPrompt}
      prompt={modelName ? `Model · ${modelName}` : undefined}
      resolution={mediaKind === 'video' ? '1280 × 720 · 24 FPS' : '1024 × 1024'}
      aspectRatio={mediaKind === 'video' ? '16 / 9' : '1 / 1'}
      chromeClass={opts.chromeClass}
      className={className}
    />
  )
}
