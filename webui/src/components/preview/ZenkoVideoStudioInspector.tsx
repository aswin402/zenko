/**
 * Zero-Dependency FilmCraft/EffectCraft-Grade Video Studio Inspector for Zenko's Preview Sidebar
 * & Fullscreen Stage.
 * Features:
 * - SMPTE Timecode (`HH:MM:SS:FF`) with selectable `24 / 25 / 30 / 60 fps` frame-accurate stepping (`-1f` / `+1f`, `,` / `.`)
 * - NLE J/K/L Shuttle (`J` step-back/slower, `K` pause, `L` play/accelerate `1x -> 1.5x -> 2x`) & `Space` Play/Pause
 * - Precision draggable timeline with A/B Loop In/Out markers (`I` / `O` / `X`), hover timecode pill & playback speed (`0.25x..2x`)
 * - Safe-Zone & Framing Guides SVG overlay (`Action/Title 90%/80%`, `9:16 Vertical`, `1:1 Square`, `Rule of Thirds`)
 * - Live Canvas2D Video Scopes HUD (`RGB Histogram`, `RGB Parade`, `Rec.709 CbCr Vectorscope`) reusing Zenko's image scope engine
 * - 1-click lossless current-frame PNG Snapshot & Fullscreen in ZBrowser
 * Strictly adheres to Zenko's 60/30/10 CSS theme tokens with zero extra npm dependencies.
 */

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from 'react'
import {
  Activity,
  Check,
  ChevronLeft,
  ChevronRight,
  Focus,
  Image as ImageIcon,
  LayoutGrid,
  Loader2,
  Maximize2,
  Pause,
  Play,
  RefreshCw,
  Scissors,
  Sparkles,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { ZSTUDIO_API } from '@/lib/zcraft-links'
import { analyzeRgbaBuffer, drawScopeCanvas, renderMonitorOverlayCanvas } from './image/analysis'
import {
  INSPECTOR_MAX_ANALYSIS_DIM,
  MONITOR_OVERLAY_DESCRIPTORS,
  SCOPE_MODE_DESCRIPTORS,
  type ImageAnalysisSummary,
  type MonitorOverlayMode,
  type ZStudioPresetDescriptor,
} from './image/types'
import { drawMiniAudioStripCanvas } from './media/audioAnalysis'
import {
  STUDIO_FPS_PRESETS,
  STUDIO_PLAYBACK_SPEEDS,
  VIDEO_SAFE_ZONE_DESCRIPTORS,
  VIDEO_TRIM_EXPORT_DESCRIPTORS,
  formatMediaBytes,
  formatSmpteTimecode,
  readCssThemeToken,
  type SceneCutMarker,
  type VideoSafeZoneMode,
  type VideoScopeHudMode,
  type VideoTrimExportFormat,
} from './media/types'

export interface ZenkoVideoStudioInspectorProps {
  src: string
  title: string
  filePath?: string
  fileBytes?: number
  onOpenResultPath?: (hubPath: string) => void
  onOpenFullscreenBrowser?: () => void
  className?: string
}

const GUIDE_OVERLAY_SVG: Readonly<Record<VideoSafeZoneMode, () => ReactNode>> = {
  none: () => null,
  action_title: () => (
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="pointer-events-none absolute inset-0 size-full">
      <rect x="5" y="5" width="90" height="90" fill="none" stroke="var(--fg)" strokeOpacity="0.42" strokeWidth="0.35" strokeDasharray="1.5 1.2" />
      <rect x="10" y="10" width="80" height="80" fill="none" stroke="var(--accent)" strokeOpacity="0.72" strokeWidth="0.4" />
      <line x1="48" y1="50" x2="52" y2="50" stroke="var(--accent)" strokeOpacity="0.75" strokeWidth="0.35" />
      <line x1="50" y1="48" x2="50" y2="52" stroke="var(--accent)" strokeOpacity="0.75" strokeWidth="0.35" />
    </svg>
  ),
  vertical_9x16: () => (
    <svg viewBox="0 0 160 90" preserveAspectRatio="xMidYMid meet" className="pointer-events-none absolute inset-0 size-full">
      <rect x="0" y="0" width="54.6875" height="90" fill="var(--bg)" fillOpacity="0.58" />
      <rect x="105.3125" y="0" width="54.6875" height="90" fill="var(--bg)" fillOpacity="0.58" />
      <rect x="54.6875" y="0.5" width="50.625" height="89" fill="none" stroke="var(--accent)" strokeWidth="0.8" />
    </svg>
  ),
  square_1x1: () => (
    <svg viewBox="0 0 160 90" preserveAspectRatio="xMidYMid meet" className="pointer-events-none absolute inset-0 size-full">
      <rect x="0" y="0" width="35" height="90" fill="var(--bg)" fillOpacity="0.55" />
      <rect x="125" y="0" width="35" height="90" fill="var(--bg)" fillOpacity="0.55" />
      <rect x="35" y="0.5" width="90" height="89" fill="none" stroke="var(--accent)" strokeWidth="0.8" />
    </svg>
  ),
  rule_of_thirds: () => (
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="pointer-events-none absolute inset-0 size-full">
      <line x1="33.33" y1="0" x2="33.33" y2="100" stroke="var(--fg)" strokeOpacity="0.38" strokeWidth="0.35" />
      <line x1="66.66" y1="0" x2="66.66" y2="100" stroke="var(--fg)" strokeOpacity="0.38" strokeWidth="0.35" />
      <line x1="0" y1="33.33" x2="100" y2="33.33" stroke="var(--fg)" strokeOpacity="0.38" strokeWidth="0.35" />
      <line x1="0" y1="66.66" x2="100" y2="66.66" stroke="var(--fg)" strokeOpacity="0.38" strokeWidth="0.35" />
    </svg>
  ),
}

export function ZenkoVideoStudioInspector({
  src,
  title,
  filePath,
  fileBytes,
  onOpenResultPath,
  onOpenFullscreenBrowser,
  className,
}: ZenkoVideoStudioInspectorProps) {
  const rootRef = useRef<HTMLDivElement>(null)
  const videoRef = useRef<HTMLVideoElement>(null)
  const scrubRef = useRef<HTMLDivElement>(null)
  const scopeCanvasRef = useRef<HTMLCanvasElement>(null)
  const monitorCanvasRef = useRef<HTMLCanvasElement>(null)
  const audioStripCanvasRef = useRef<HTMLCanvasElement>(null)
  const offscreenCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const audioCtxRef = useRef<AudioContext | null>(null)
  const analyserLRef = useRef<AnalyserNode | null>(null)
  const analyserRRef = useRef<AnalyserNode | null>(null)
  const audioPeakHoldRef = useRef<number>(0)

  const [playing, setPlaying] = useState(false)
  const [currentTime, setCurrentTime] = useState(0)
  const [duration, setDuration] = useState(0)
  const [videoDims, setVideoDims] = useState<{ w: number; h: number } | null>(null)
  const [fps, setFps] = useState<number>(24)
  const [playbackRate, setPlaybackRate] = useState<number>(1)
  const [muted, setMuted] = useState(false)
  const [volume, setVolume] = useState(1)
  const [safeZone, setSafeZone] = useState<VideoSafeZoneMode>('none')
  const [monitorOverlay, setMonitorOverlay] = useState<MonitorOverlayMode>('off')
  const [scopeMode, setScopeMode] = useState<VideoScopeHudMode>('off')
  const [scopeSummary, setScopeSummary] = useState<ImageAnalysisSummary | null>(null)
  const [loopIn, setLoopIn] = useState<number | null>(null)
  const [loopOut, setLoopOut] = useState<number | null>(null)
  const [loopEnabled, setLoopEnabled] = useState(false)
  const [hoverSec, setHoverSec] = useState<number | null>(null)
  const [scrubbing, setScrubbing] = useState(false)
  const [snapshotToast, setSnapshotToast] = useState(false)

  // FilmCraft Scene-Cut Markers + Interactive Trim / Interchange Export State
  const [sceneCuts, setSceneCuts] = useState<SceneCutMarker[]>([])
  const [detectingCuts, setDetectingCuts] = useState(false)
  const [showTrimPopover, setShowTrimPopover] = useState(false)
  const [trimFormat, setTrimFormat] = useState<VideoTrimExportFormat>('mp4')
  const [trimStabilize, setTrimStabilize] = useState(false)
  const [trimPreset, setTrimPreset] = useState('')
  const [presets, setPresets] = useState<ZStudioPresetDescriptor[]>([])
  const [trimBusy, setTrimBusy] = useState(false)
  const [trimStatus, setTrimStatus] = useState<string | null>(null)

  // Reset state cleanly on media switch
  useEffect(() => {
    setPlaying(false)
    setCurrentTime(0)
    setDuration(0)
    setVideoDims(null)
    setLoopIn(null)
    setLoopOut(null)
    setLoopEnabled(false)
    setScopeSummary(null)
    setMonitorOverlay('off')
    setSceneCuts([])
    setShowTrimPopover(false)
    setTrimStatus(null)
    audioPeakHoldRef.current = 0
  }, [src])

  // Close Web Audio graph cleanly on unmount
  useEffect(() => {
    return () => {
      if (audioCtxRef.current && audioCtxRef.current.state !== 'closed') {
        void audioCtxRef.current.close().catch(() => {})
      }
    }
  }, [])

  // Lazily fetch declarative LUT presets when Trim/Export popover opens
  useEffect(() => {
    if (!showTrimPopover || presets.length > 0) return
    const controller = new AbortController()
    void fetch(ZSTUDIO_API.presets, { signal: controller.signal })
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { presets?: ZStudioPresetDescriptor[] } | null) => {
        if (data?.presets) setPresets(data.presets)
      })
      .catch(() => {})
    return () => controller.abort()
  }, [showTrimPopover, presets.length])

  const ensureVideoAudioStrip = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    if (!audioCtxRef.current) {
      const AudioCtx =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext
      if (!AudioCtx) return
      try {
        const ctx = new AudioCtx()
        const srcNode = ctx.createMediaElementSource(v)
        const splitter = ctx.createChannelSplitter(2)
        const aL = ctx.createAnalyser()
        const aR = ctx.createAnalyser()
        aL.fftSize = 256
        aR.fftSize = 256
        srcNode.connect(ctx.destination)
        srcNode.connect(splitter)
        splitter.connect(aL, 0)
        splitter.connect(aR, 1)
        audioCtxRef.current = ctx
        analyserLRef.current = aL
        analyserRRef.current = aR
      } catch {
        // Cross-origin or unsupported Web Audio capture degrades gracefully
      }
    } else if (audioCtxRef.current.state === 'suspended') {
      void audioCtxRef.current.resume().catch(() => {})
    }
  }, [])

  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    v.muted = muted
    v.volume = volume
    v.playbackRate = playbackRate
  }, [muted, volume, playbackRate])

  const seekTo = useCallback(
    (nextSec: number) => {
      const clamped = Math.max(0, Math.min(duration || 0, nextSec))
      setCurrentTime(clamped)
      const v = videoRef.current
      if (v) v.currentTime = clamped
    },
    [duration],
  )

  const stepFrames = useCallback(
    (deltaFrames: number) => {
      const v = videoRef.current
      if (!v) return
      if (!v.paused) v.pause()
      const step = deltaFrames / Math.max(1, fps)
      seekTo(v.currentTime + step)
    },
    [fps, seekTo],
  )

  const togglePlay = useCallback(() => {
    const v = videoRef.current
    if (!v) return
    if (v.paused || v.ended) {
      ensureVideoAudioStrip()
      if (loopEnabled && loopIn !== null && loopOut !== null && v.currentTime >= loopOut) {
        v.currentTime = loopIn
      }
      v.muted = muted
      v.volume = volume
      v.playbackRate = playbackRate
      void v.play().catch(() => setPlaying(false))
    } else {
      v.pause()
    }
  }, [ensureVideoAudioStrip, loopEnabled, loopIn, loopOut, muted, playbackRate, volume])

  // Live Canvas2D Scope Analysis & Monitor Overlays directly from the active `<video>` frame
  const sampleVideoFrameTools = useCallback(() => {
    const v = videoRef.current
    if (!v || v.videoWidth === 0 || v.videoHeight === 0 || v.readyState < 2) return

    if (monitorOverlay !== 'off' && monitorCanvasRef.current) {
      renderMonitorOverlayCanvas(
        v,
        monitorCanvasRef.current,
        monitorOverlay,
        readCssThemeToken('--accent', '#ea5829'),
        720,
      )
    }

    if (scopeMode === 'off') return
    const outCanvas = scopeCanvasRef.current
    if (!outCanvas) return

    const scale = Math.min(1, INSPECTOR_MAX_ANALYSIS_DIM / Math.max(v.videoWidth, v.videoHeight))
    const sw = Math.max(16, Math.round(v.videoWidth * scale))
    const sh = Math.max(16, Math.round(v.videoHeight * scale))
    if (!offscreenCanvasRef.current) {
      offscreenCanvasRef.current = document.createElement('canvas')
    }
    const off = offscreenCanvasRef.current
    if (off.width !== sw || off.height !== sh) {
      off.width = sw
      off.height = sh
    }
    const ctx = off.getContext('2d', { willReadFrequently: true })
    if (!ctx) return
    try {
      ctx.drawImage(v, 0, 0, sw, sh)
      const data = ctx.getImageData(0, 0, sw, sh).data
      const summary = analyzeRgbaBuffer(v.videoWidth, v.videoHeight, sw, sh, data)
      setScopeSummary(summary)
      drawScopeCanvas(
        outCanvas,
        summary,
        scopeMode,
        readCssThemeToken('--accent', '#ea5829'),
        readCssThemeToken('--fg', '#f5f5f6'),
        readCssThemeToken('--border', '#27272a'),
      )
    } catch {
      // Cross-origin tainted frame guard
    }
  }, [monitorOverlay, scopeMode])

  // Frame-exact sync via feature-detected `requestVideoFrameCallback` (fallback to rAF)
  useEffect(() => {
    const v = videoRef.current
    if (!v) return
    sampleVideoFrameTools()
    if (!playing) return

    if (typeof v.requestVideoFrameCallback === 'function') {
      let handle = 0
      let active = true
      const onFrame: VideoFrameRequestCallback = (_now, meta) => {
        if (!active) return
        if (loopEnabled && loopIn !== null && loopOut !== null && loopOut > loopIn) {
          if (meta.mediaTime >= loopOut || meta.mediaTime < loopIn - 0.1) {
            v.currentTime = loopIn
          }
        }
        setCurrentTime(meta.mediaTime)
        sampleVideoFrameTools()
        handle = v.requestVideoFrameCallback(onFrame)
      }
      handle = v.requestVideoFrameCallback(onFrame)
      return () => {
        active = false
        v.cancelVideoFrameCallback(handle)
      }
    }

    let raf = 0
    const tick = () => {
      setCurrentTime(v.currentTime)
      sampleVideoFrameTools()
      raf = window.requestAnimationFrame(tick)
    }
    raf = window.requestAnimationFrame(tick)
    return () => window.cancelAnimationFrame(raf)
  }, [playing, loopEnabled, loopIn, loopOut, sampleVideoFrameTools])

  // Re-sample monitor overlay / scopes when paused and scrubbing or switching modes
  useEffect(() => {
    if (!playing) sampleVideoFrameTools()
  }, [playing, currentTime, monitorOverlay, scopeMode, sampleVideoFrameTools])

  // Live Stereo Audio Strip meter animation loop
  useEffect(() => {
    let raf = 0
    const bufL = new Uint8Array(128)
    const bufR = new Uint8Array(128)
    const rmsOf = (buf: Uint8Array) => {
      let sq = 0
      for (let i = 0; i < buf.length; i += 1) {
        const d = (buf[i] - 128) / 128
        sq += d * d
      }
      return Math.sqrt(sq / buf.length)
    }
    const tick = () => {
      const c = audioStripCanvasRef.current
      if (c) {
        if (playing && !muted && analyserLRef.current && analyserRRef.current) {
          analyserLRef.current.getByteTimeDomainData(bufL)
          analyserRRef.current.getByteTimeDomainData(bufR)
          const l = rmsOf(bufL)
          const r = rmsOf(bufR)
          audioPeakHoldRef.current = Math.max(l, r, audioPeakHoldRef.current * 0.94)
          drawMiniAudioStripCanvas(c, l, r, audioPeakHoldRef.current)
        } else {
          audioPeakHoldRef.current *= 0.85
          drawMiniAudioStripCanvas(c, 0, 0, audioPeakHoldRef.current)
        }
      }
      if (playing || audioPeakHoldRef.current > 0.01) {
        raf = window.requestAnimationFrame(tick)
      }
    }
    raf = window.requestAnimationFrame(tick)
    return () => window.cancelAnimationFrame(raf)
  }, [playing, muted])

  // Detect FilmCraft Scene Cuts via GET /api/zstudio/video-cuts
  const handleDetectSceneCuts = useCallback(async () => {
    if (!filePath || detectingCuts) return
    setDetectingCuts(true)
    try {
      const qs = new URLSearchParams({ path: filePath }).toString()
      const resp = await fetch(`${ZSTUDIO_API.videoCuts}?${qs}`)
      if (!resp.ok) return
      const data = (await resp.json()) as {
        report?: { cuts?: SceneCutMarker[]; fps?: number }
        probe?: { video?: { fps?: number } }
      }
      if (data.report?.cuts) setSceneCuts(data.report.cuts)
      const detectedFps = data.probe?.video?.fps || data.report?.fps
      if (detectedFps && detectedFps >= 12 && detectedFps <= 120) {
        setFps(Math.round(detectedFps))
      }
    } catch {
      // ignore
    } finally {
      setDetectingCuts(false)
    }
  }, [detectingCuts, filePath])

  const jumpToAdjacentCut = useCallback(
    (dir: -1 | 1) => {
      if (sceneCuts.length === 0) return
      if (dir < 0) {
        const prev = [...sceneCuts].reverse().find((c) => c.time_sec < currentTime - 0.15)
        seekTo(prev ? prev.time_sec : 0)
      } else {
        const next = sceneCuts.find((c) => c.time_sec > currentTime + 0.15)
        if (next) seekTo(next.time_sec)
      }
    },
    [currentTime, sceneCuts, seekTo],
  )

  // Execute interactive Trim / Grade / Stabilize / EDL / FCPXML / OTIO export
  const handleRunVideoTrim = useCallback(async () => {
    if (!filePath || trimBusy) return
    setTrimBusy(true)
    setTrimStatus(null)
    try {
      const startSec = loopIn ?? 0
      const endSec = loopOut !== null && loopOut > startSec + 0.05 ? loopOut : duration > 0 ? duration : undefined
      const resp = await fetch(ZSTUDIO_API.videoTrim, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          path: filePath,
          start_sec: startSec,
          end_sec: endSec,
          speed: playbackRate !== 1 ? playbackRate : null,
          grade_preset: trimPreset || null,
          stabilize: trimStabilize,
          export_format: trimFormat,
        }),
      })
      const data = (await resp.json().catch(() => null)) as { hub_path?: string; error?: string } | null
      if (!resp.ok || !data?.hub_path) {
        setTrimStatus(data?.error || 'Export failed')
        return
      }
      setTrimStatus(`Saved ${data.hub_path}`)
      onOpenResultPath?.(data.hub_path)
    } catch {
      setTrimStatus('Export failed')
    } finally {
      setTrimBusy(false)
    }
  }, [duration, filePath, loopIn, loopOut, onOpenResultPath, playbackRate, trimBusy, trimFormat, trimPreset, trimStabilize])

  // Snapshot current exact frame as PNG download
  const captureFrameSnapshot = useCallback(() => {
    const v = videoRef.current
    if (!v || v.videoWidth === 0 || v.videoHeight === 0) return
    const c = document.createElement('canvas')
    c.width = v.videoWidth
    c.height = v.videoHeight
    const ctx = c.getContext('2d')
    if (!ctx) return
    try {
      ctx.drawImage(v, 0, 0, c.width, c.height)
      const url = c.toDataURL('image/png')
      const a = document.createElement('a')
      const stem = title.replace(/\.[^.]+$/, '') || 'frame'
      const tc = formatSmpteTimecode(v.currentTime, fps).replace(/:/g, '-')
      a.href = url
      a.download = `${stem}_${tc}.png`
      a.click()
      setSnapshotToast(true)
      window.setTimeout(() => setSnapshotToast(false), 1400)
    } catch {
      // ignore
    }
  }, [fps, title])

  // Keyboard shortcuts scoped cleanly when inspector is focused/hovered
  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return
      const key = e.key.toLowerCase()
      if (key === ' ' || key === 'k') {
        e.preventDefault()
        if (key === 'k') {
          videoRef.current?.pause()
        } else {
          togglePlay()
        }
      } else if (key === ',') {
        e.preventDefault()
        stepFrames(-1)
      } else if (key === '.') {
        e.preventDefault()
        stepFrames(1)
      } else if (key === 'j') {
        e.preventDefault()
        stepFrames(-Math.max(1, Math.round(fps * 0.5)))
      } else if (key === 'l') {
        e.preventDefault()
        const v = videoRef.current
        if (!v) return
        if (v.paused) {
          setPlaybackRate(1)
          togglePlay()
        } else {
          setPlaybackRate((r) => (r < 1.5 ? 1.5 : r < 2 ? 2 : 1))
        }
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
      } else if (key === '[') {
        e.preventDefault()
        jumpToAdjacentCut(-1)
      } else if (key === ']') {
        e.preventDefault()
        jumpToAdjacentCut(1)
      }
    },
    [currentTime, fps, jumpToAdjacentCut, loopIn, loopOut, stepFrames, togglePlay],
  )

  // Pointer scrubbing on timeline bar
  const fracFromPointer = useCallback((clientX: number): number => {
    const el = scrubRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    return Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)))
  }, [])

  const onScrubPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId)
    setScrubbing(true)
    const f = fracFromPointer(e.clientX)
    seekTo(f * duration)
  }

  const onScrubPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const f = fracFromPointer(e.clientX)
    setHoverSec(f * duration)
    if (scrubbing) {
      seekTo(f * duration)
    }
  }

  const onScrubPointerUp = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (scrubbing) {
      e.currentTarget.releasePointerCapture(e.pointerId)
      setScrubbing(false)
    }
  }

  const progressPct = duration > 0 ? Math.min(100, Math.max(0, (currentTime / duration) * 100)) : 0
  const loopInPct = loopIn !== null && duration > 0 ? (loopIn / duration) * 100 : null
  const loopOutPct = loopOut !== null && duration > 0 ? (loopOut / duration) * 100 : null
  const sizeLabel = formatMediaBytes(fileBytes)
  const aspectLabel = useMemo(() => {
    if (!videoDims || !videoDims.h) return null
    const ratio = videoDims.w / videoDims.h
    if (Math.abs(ratio - 16 / 9) < 0.05) return '16:9'
    if (Math.abs(ratio - 9 / 16) < 0.05) return '9:16'
    if (Math.abs(ratio - 1) < 0.04) return '1:1'
    if (Math.abs(ratio - 4 / 3) < 0.05) return '4:3'
    return `${ratio.toFixed(2)}:1`
  }, [videoDims])

  const cycleFps = () => {
    const idx = STUDIO_FPS_PRESETS.indexOf(fps)
    setFps(STUDIO_FPS_PRESETS[(idx + 1) % STUDIO_FPS_PRESETS.length])
  }

  const cycleSpeed = () => {
    const idx = STUDIO_PLAYBACK_SPEEDS.indexOf(playbackRate)
    setPlaybackRate(STUDIO_PLAYBACK_SPEEDS[(idx + 1) % STUDIO_PLAYBACK_SPEEDS.length])
  }

  const cycleSafeZone = () => {
    const idx = VIDEO_SAFE_ZONE_DESCRIPTORS.findIndex((d) => d.id === safeZone)
    setSafeZone(VIDEO_SAFE_ZONE_DESCRIPTORS[(idx + 1) % VIDEO_SAFE_ZONE_DESCRIPTORS.length].id)
  }

  const cycleMonitorOverlay = () => {
    const idx = MONITOR_OVERLAY_DESCRIPTORS.findIndex((d) => d.id === monitorOverlay)
    setMonitorOverlay(MONITOR_OVERLAY_DESCRIPTORS[(idx + 1) % MONITOR_OVERLAY_DESCRIPTORS.length].id)
  }

  const activeGuideDesc =
    VIDEO_SAFE_ZONE_DESCRIPTORS.find((d) => d.id === safeZone) ?? VIDEO_SAFE_ZONE_DESCRIPTORS[0]
  const activeMonitorDesc =
    MONITOR_OVERLAY_DESCRIPTORS.find((d) => d.id === monitorOverlay) ?? MONITOR_OVERLAY_DESCRIPTORS[0]
  const GuideSvg = GUIDE_OVERLAY_SVG[safeZone]

  return (
    <div
      ref={rootRef}
      tabIndex={0}
      onKeyDown={handleKeyDown}
      className={cn(
        'flex h-full min-h-0 w-full flex-col bg-[var(--bg)] text-[var(--fg)] outline-none',
        className,
      )}
    >
      {/* Top Studio Controls Bar */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1.5">
        <div className="flex items-center gap-1.5">
          <span className="rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[11px] tabular-nums text-[var(--fg)]">
            {formatSmpteTimecode(currentTime, fps)}
            <span className="text-[var(--muted)]"> / {formatSmpteTimecode(duration, fps)}</span>
          </span>
          <button
            type="button"
            onClick={cycleFps}
            title="Cycle SMPTE timebase FPS (24 / 25 / 30 / 60)"
            className="rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
          >
            {fps}fps
          </button>
          <button
            type="button"
            onClick={cycleSpeed}
            title="Cycle playback speed (0.25x..2x)"
            className={cn(
              'rounded-md border px-1.5 py-0.5 font-mono text-[10.5px] transition-colors',
              playbackRate !== 1
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {playbackRate}×
          </button>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={cycleSafeZone}
            title={`Safe Zone & Crop Guide: ${activeGuideDesc.label}`}
            className={cn(
              'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
              safeZone !== 'none'
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <LayoutGrid className="size-3" />
            <span>{activeGuideDesc.shortLabel}</span>
          </button>

          <button
            type="button"
            onClick={cycleMonitorOverlay}
            title={`Monitor Overlay: ${activeMonitorDesc.label}`}
            className={cn(
              'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
              monitorOverlay !== 'off'
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <Focus className="size-3" />
            <span>{activeMonitorDesc.shortLabel}</span>
          </button>

          <button
            type="button"
            onClick={() => setScopeMode((m) => (m === 'off' ? 'waveform' : 'off'))}
            title="Toggle Live Video Scopes HUD (Histogram / Luma Waveform / RGB Parade / CbCr Vectorscope)"
            className={cn(
              'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
              scopeMode !== 'off'
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <Activity className="size-3" />
            <span>Scopes</span>
          </button>

          {filePath ? (
            <>
              <button
                type="button"
                disabled={detectingCuts}
                onClick={() => void handleDetectSceneCuts()}
                title="Detect Scene Cuts on timeline ([ / ] to jump between cuts)"
                className={cn(
                  'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
                  sceneCuts.length > 0
                    ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {detectingCuts ? <Loader2 className="size-3 animate-spin" /> : <Sparkles className="size-3" />}
                <span>{sceneCuts.length > 0 ? `${sceneCuts.length} Cuts` : 'Cuts'}</span>
              </button>

              <div className="relative">
                <button
                  type="button"
                  onClick={() => setShowTrimPopover((v) => !v)}
                  title="Trim active In/Out range or export EDL / FCPXML / OTIO"
                  className={cn(
                    'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
                    showTrimPopover
                      ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <Scissors className="size-3" />
                  <span>Trim</span>
                </button>

                {showTrimPopover ? (
                  <div className="absolute top-7 right-0 z-30 w-[230px] space-y-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-2.5 shadow-2xl">
                    <div className="flex items-center justify-between font-mono text-[10px] text-[var(--muted)] uppercase">
                      <span>Trim &amp; Export</span>
                      <span>
                        {formatSmpteTimecode(loopIn ?? 0, fps)} –{' '}
                        {formatSmpteTimecode(loopOut ?? duration, fps)}
                      </span>
                    </div>
                    <div className="grid grid-cols-2 gap-1">
                      {VIDEO_TRIM_EXPORT_DESCRIPTORS.map((d) => (
                        <button
                          key={d.id}
                          type="button"
                          onClick={() => setTrimFormat(d.id)}
                          className={cn(
                            'flex items-center justify-between rounded-md border px-2 py-1 text-[10.5px] font-medium transition-colors',
                            trimFormat === d.id
                              ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                              : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                          )}
                        >
                          <span>{d.label}</span>
                          {trimFormat === d.id ? <Check className="size-3" /> : null}
                        </button>
                      ))}
                    </div>

                    {trimFormat === 'mp4' || trimFormat === 'webm' ? (
                      <div className="space-y-1.5 pt-0.5">
                        <select
                          value={trimPreset}
                          onChange={(e) => setTrimPreset(e.target.value)}
                          className="w-full rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[10.5px] text-[var(--fg)] outline-none"
                        >
                          <option value="">Grade: Original</option>
                          {presets.map((p) => (
                            <option key={p.id} value={p.id}>
                              Grade: {p.label}
                            </option>
                          ))}
                        </select>
                        <label className="flex cursor-pointer items-center gap-1.5 text-[10.5px] text-[var(--muted)]">
                          <input
                            type="checkbox"
                            checked={trimStabilize}
                            onChange={(e) => setTrimStabilize(e.target.checked)}
                            className="accent-[var(--accent)]"
                          />
                          <span>Warp Stabilize (AutoScale)</span>
                        </label>
                      </div>
                    ) : null}

                    {trimStatus ? (
                      <div className="truncate font-mono text-[9.5px] text-[var(--muted)]">{trimStatus}</div>
                    ) : null}
                    <button
                      type="button"
                      disabled={trimBusy}
                      onClick={() => void handleRunVideoTrim()}
                      className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
                    >
                      {trimBusy ? <Loader2 className="size-3 animate-spin" /> : <Scissors className="size-3" />}
                      <span>{trimBusy ? 'Exporting…' : `Export ${trimFormat.toUpperCase()}`}</span>
                    </button>
                  </div>
                ) : null}
              </div>
            </>
          ) : null}

          <button
            type="button"
            onClick={captureFrameSnapshot}
            title="Snapshot current exact frame as PNG"
            className="inline-flex h-6 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 text-[10.5px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
          >
            <ImageIcon className="size-3" />
            <span>{snapshotToast ? 'Saved' : 'Snap'}</span>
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

      {/* Main Video Stage + Optional Safe-Zone Overlay & Live Scopes HUD */}
      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-[var(--bg)] p-3">
        <div
          onClick={togglePlay}
          className="relative flex max-h-full max-w-full cursor-pointer items-center justify-center overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/45 shadow-sm"
        >
          <video
            ref={videoRef}
            src={src}
            crossOrigin="anonymous"
            playsInline
            preload="metadata"
            onLoadedMetadata={(e) => {
              const v = e.currentTarget
              setDuration(Number.isFinite(v.duration) ? v.duration : 0)
              setVideoDims({ w: v.videoWidth, h: v.videoHeight })
            }}
            onLoadedData={sampleVideoFrameTools}
            onSeeked={sampleVideoFrameTools}
            onPlay={() => setPlaying(true)}
            onPause={() => setPlaying(false)}
            onEnded={() => setPlaying(false)}
            onTimeUpdate={(e) => {
              const v = e.currentTarget
              if (loopEnabled && loopIn !== null && loopOut !== null && loopOut > loopIn) {
                if (v.currentTime >= loopOut || v.currentTime < loopIn - 0.1) {
                  v.currentTime = loopIn
                }
              }
              setCurrentTime(v.currentTime)
            }}
            className={cn(
              'max-h-[68vh] max-w-full object-contain',
              monitorOverlay !== 'off' && 'opacity-0',
            )}
          />
          {monitorOverlay !== 'off' ? (
            <canvas
              ref={monitorCanvasRef}
              className="pointer-events-none absolute inset-0 h-full w-full object-contain"
            />
          ) : null}
          <GuideSvg />
        </div>

        {/* Floating 60/30/10 Live Video Scopes HUD */}
        {scopeMode !== 'off' ? (
          <div className="absolute right-3 bottom-3 z-20 flex w-[268px] flex-col gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 p-2 shadow-lg backdrop-blur-md">
            <div className="flex items-center justify-between gap-1">
              <div className="flex items-center gap-0.5 rounded-md border border-[var(--border)] bg-[var(--bg)] p-0.5">
                {SCOPE_MODE_DESCRIPTORS.map((d) => (
                  <button
                    key={d.id}
                    type="button"
                    onClick={() => setScopeMode(d.id)}
                    className={cn(
                      'rounded px-1.5 py-0.5 text-[10px] font-medium transition-colors',
                      scopeMode === d.id
                        ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                        : 'text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {d.shortLabel}
                  </button>
                ))}
              </div>
              <button
                type="button"
                onClick={() => setScopeMode('off')}
                aria-label="Close scopes"
                className="inline-flex size-5 items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X className="size-3" />
              </button>
            </div>
            <canvas
              ref={scopeCanvasRef}
              width={252}
              height={118}
              className="h-[118px] w-full rounded-lg border border-[var(--border)] bg-[var(--bg)]"
            />
            {scopeSummary ? (
              <div className="flex items-center justify-between font-mono text-[10px] text-[var(--muted)]">
                <span>Blk {scopeSummary.clippedBlacksPct.toFixed(1)}%</span>
                <span>Wht {scopeSummary.clippedWhitesPct.toFixed(1)}%</span>
                <span>{scopeSummary.dynamicRangeStops.toFixed(1)} EV</span>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>

      {/* Bottom Precision Timeline, A/B Loop, Frame Step & Transport Dock */}
      <div className="shrink-0 space-y-2 border-t border-[var(--border)] bg-[var(--surface)]/85 px-3 py-2.5">
        {/* Precision Draggable Scrubber with A/B Loop Region & Hover Timecode */}
        <div
          ref={scrubRef}
          onPointerDown={onScrubPointerDown}
          onPointerMove={onScrubPointerMove}
          onPointerUp={onScrubPointerUp}
          onPointerLeave={() => setHoverSec(null)}
          className="group relative flex h-5 cursor-pointer items-center select-none"
        >
          {hoverSec !== null ? (
            <div
              style={{
                left: `${duration > 0 ? Math.min(94, Math.max(6, (hoverSec / duration) * 100)) : 0}%`,
              }}
              className="pointer-events-none absolute -top-6 -translate-x-1/2 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] tabular-nums text-[var(--fg)] shadow-sm"
            >
              {formatSmpteTimecode(hoverSec, fps)}
            </div>
          ) : null}
          <div className="relative h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg)] ring-1 ring-[var(--border)]">
            {loopInPct !== null && loopOutPct !== null && loopOutPct > loopInPct ? (
              <div
                style={{ left: `${loopInPct}%`, width: `${loopOutPct - loopInPct}%` }}
                className={cn(
                  'absolute inset-y-0 bg-[var(--accent)]',
                  loopEnabled ? 'opacity-35' : 'opacity-15',
                )}
              />
            ) : null}
            <div
              style={{ width: `${progressPct}%` }}
              className="absolute inset-y-0 left-0 bg-[var(--accent)]"
            />
            {/* Clickable FilmCraft Scene Cut Markers on Timeline */}
            {duration > 0 &&
              sceneCuts.map((cut, idx) => {
                const pct = Math.max(0, Math.min(100, (cut.time_sec / duration) * 100))
                return (
                  <button
                    key={`${cut.frame_index}-${idx}`}
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation()
                      seekTo(cut.time_sec)
                    }}
                    title={`Cut #${idx + 1} · ${formatSmpteTimecode(cut.time_sec, fps)} (score ${cut.score.toFixed(2)})`}
                    style={{ left: `${pct}%` }}
                    className="absolute inset-y-0 z-10 w-[2px] -translate-x-1/2 bg-[var(--fg)] transition-colors hover:bg-[var(--accent)]"
                  />
                )
              })}
          </div>
          <div
            style={{ left: `${progressPct}%` }}
            className="pointer-events-none absolute size-3 -translate-x-1/2 rounded-full border border-[var(--bg)] bg-[var(--accent)] shadow-sm transition-transform group-hover:scale-125"
          />
        </div>

        {/* Transport & Telemetry Row */}
        <div className="flex flex-wrap items-center justify-between gap-2">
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
              onClick={() => stepFrames(-1)}
              title="Step back 1 frame (,)"
              className="inline-flex h-6 items-center rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <ChevronLeft className="size-3" />
              <span>1f</span>
            </button>
            <button
              type="button"
              onClick={() => stepFrames(1)}
              title="Step forward 1 frame (.)"
              className="inline-flex h-6 items-center rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <span>1f</span>
              <ChevronRight className="size-3" />
            </button>

            <div className="mx-1 h-4 w-px bg-[var(--border)]" />

            {/* A/B Loop Controls */}
            <button
              type="button"
              onClick={() => setLoopIn(currentTime)}
              title="Set Loop In marker (I)"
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
              title="Set Loop Out marker (O)"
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
              title="Toggle A/B Loop playback"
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
                title="Clear A/B markers (X)"
                className="inline-flex size-6 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X className="size-3" />
              </button>
            ) : null}
          </div>

          <div className="flex items-center gap-2">
            {/* Live Video Stereo Audio Strip */}
            <canvas
              ref={audioStripCanvasRef}
              width={64}
              height={16}
              title="Live Stereo Audio Level"
              className="hidden h-4 w-16 rounded-sm sm:block"
            />

            {/* Compact Volume */}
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
                aria-label="Volume"
                className="h-1 w-14 cursor-pointer accent-[var(--accent)]"
              />
            </div>

            {/* Video Telemetry Strip */}
            <div className="hidden items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)] sm:flex">
              {videoDims ? (
                <span>
                  {videoDims.w}×{videoDims.h}
                </span>
              ) : null}
              {aspectLabel ? <span>· {aspectLabel}</span> : null}
              {sizeLabel ? <span>· {sizeLabel}</span> : null}
            </div>
          </div>
        </div>
      </div>
    </div>
  )
}
