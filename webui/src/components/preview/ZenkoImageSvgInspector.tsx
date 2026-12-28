/**
 * Zero-dependency Interactive Image & SVG Studio Inspector for Zenko's Right Preview Sidebar.
 * Features:
 * - Smooth wheel zoom-to-cursor, drag pan, double-click Fit/100%, pixel-grid rendering >= 300%
 * - Before / After Split-Wipe comparison (compares any two open image tabs or Rendered vs Wireframe)
 * - 9x9 Magnifier Loupe + real-time Hex / RGB / OkLCh Eyedropper with 1-click copy & swatch tray
 * - Live Canvas2D RGB Histogram, RGB Parade & Rec.709 CbCr Vectorscope HUD (with skin-tone I-line)
 * - SVG Wireframe, Live Bounding-Box Overlay, Raw Source viewer, Palette extractor & Layer Tree
 * - Channel isolation (RGB / R / G / B / Luma) & 4 backdrops (Theme / Transparency Grid / Dark / Light)
 * Strictly adheres to Zenko's 60/30/10 theme tokens with zero extra npm dependencies.
 */

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
  type WheelEvent as ReactWheelEvent,
} from 'react'
import {
  Activity,
  Check,
  Code,
  Columns2,
  Copy,
  Eye,
  EyeOff,
  LayoutGrid,
  ListTree,
  Loader2,
  Maximize2,
  Pipette,
  RotateCcw,
  SlidersHorizontal,
  ZoomIn,
  ZoomOut,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import {
  analyzeImageElement,
  drawScopeCanvas,
  parseSvgForInspection,
  renderChannelCanvas,
  rgbaToSampledPixel,
} from './image/analysis'
import {
  BACKDROP_DESCRIPTORS,
  CHANNEL_DESCRIPTORS,
  INSPECTOR_LOUPE_CELLS,
  INSPECTOR_MAX_SWATCHES,
  INSPECTOR_MAX_ZOOM,
  INSPECTOR_MIN_ZOOM,
  INSPECTOR_PIXELATED_THRESHOLD,
  INSPECTOR_ZOOM_STEP,
  SCOPE_MODE_DESCRIPTORS,
  SVG_VIEW_DESCRIPTORS,
  type BackdropMode,
  type ChannelFilter,
  type ImageAnalysisSummary,
  type ImageCompareCandidate,
  type ParsedSvgInspection,
  type SampledPixelColor,
  type ScopeMode,
  type SvgViewMode,
} from './image/types'

interface PanZoomState {
  zoom: number
  tx: number
  ty: number
}

const DEFAULT_PAN_ZOOM: PanZoomState = { zoom: 1, tx: 0, ty: 0 }

const BACKDROP_STYLE_MAP: Readonly<Record<BackdropMode, CSSProperties>> = {
  theme: { backgroundColor: 'var(--bg)' },
  checker: {
    backgroundColor: 'var(--surface)',
    backgroundImage:
      'linear-gradient(45deg, color-mix(in srgb, var(--fg) 8%, transparent) 25%, transparent 25%), linear-gradient(-45deg, color-mix(in srgb, var(--fg) 8%, transparent) 25%, transparent 25%), linear-gradient(45deg, transparent 75%, color-mix(in srgb, var(--fg) 8%, transparent) 75%), linear-gradient(-45deg, transparent 75%, color-mix(in srgb, var(--fg) 8%, transparent) 75%)',
    backgroundSize: '18px 18px',
    backgroundPosition: '0 0, 0 9px, 9px -9px, -9px 0',
  },
  dark: { backgroundColor: '#09090b' },
  light: { backgroundColor: '#f4f4f5' },
}

function readThemeVar(name: string, fallback: string): string {
  if (typeof window === 'undefined') return fallback
  const val = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return val || fallback
}

function formatBytesCompact(bytes?: number): string | null {
  if (!bytes || bytes <= 0) return null
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function ZenkoImageSvgInspector({
  src,
  ext,
  title,
  fileBytes,
  compareCandidates = [],
  onOpenFullscreenBrowser,
}: {
  src: string
  ext: string
  title: string
  fileBytes?: number
  compareCandidates?: ImageCompareCandidate[]
  onOpenFullscreenBrowser?: () => void
}) {
  const isSvg = ext.toLowerCase() === 'svg'

  const stageRef = useRef<HTMLDivElement | null>(null)
  const imgRef = useRef<HTMLImageElement | null>(null)
  const channelCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const readbackCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const loupeCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const scopeCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const svgContainerRef = useRef<HTMLDivElement | null>(null)

  const [panZoom, setPanZoom] = useState<PanZoomState>(DEFAULT_PAN_ZOOM)
  const [imgLoaded, setImgLoaded] = useState(false)
  const [imgError, setImgError] = useState(false)
  const [analysis, setAnalysis] = useState<ImageAnalysisSummary | null>(null)

  // Tools & modes
  const [backdrop, setBackdrop] = useState<BackdropMode>(isSvg ? 'checker' : 'theme')
  const [channel, setChannel] = useState<ChannelFilter>('rgb')
  const [eyedropperOn, setEyedropperOn] = useState(false)
  const [sampledPixel, setSampledPixel] = useState<SampledPixelColor | null>(null)
  const [loupeScreenPos, setLoupeScreenPos] = useState<{ x: number; y: number } | null>(null)
  const [savedSwatches, setSavedSwatches] = useState<SampledPixelColor[]>([])
  const [copiedToken, setCopiedToken] = useState<string | null>(null)

  // Scopes HUD
  const [showScopes, setShowScopes] = useState(false)
  const [scopeMode, setScopeMode] = useState<ScopeMode>('histogram')

  // Before / After Split-Wipe Comparison
  const [compareOn, setCompareOn] = useState(false)
  const [compareSrcId, setCompareSrcId] = useState<string>('')
  const [splitPct, setSplitPct] = useState(50)
  const draggingSplitRef = useRef(false)

  // Popover toggles
  const [openMenu, setOpenMenu] = useState<'backdrop' | 'channel' | 'compare' | null>(null)

  // SVG Inspector State
  const [svgRawText, setSvgRawText] = useState<string>('')
  const [svgInspection, setSvgInspection] = useState<ParsedSvgInspection | null>(null)
  const [svgViewMode, setSvgViewMode] = useState<SvgViewMode>('rendered')
  const [showSvgDrawer, setShowSvgDrawer] = useState(false)
  const [hiddenSvgLayers, setHiddenSvgLayers] = useState<Set<number>>(() => new Set())
  const [highlightSvgLayer, setHighlightSvgLayer] = useState<number | null>(null)

  // Drag pan tracking
  const dragPanRef = useRef<{ active: boolean; startX: number; startY: number; origTx: number; origTy: number }>({
    active: false,
    startX: 0,
    startY: 0,
    origTx: 0,
    origTy: 0,
  })
  const copiedTimerRef = useRef<number | null>(null)

  const copyTextWithFlash = useCallback((text: string) => {
    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      void navigator.clipboard.writeText(text).catch(() => {})
    }
    setCopiedToken(text)
    if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
    copiedTimerRef.current = window.setTimeout(() => setCopiedToken(null), 1500)
  }, [])

  useEffect(() => {
    return () => {
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current)
    }
  }, [])

  // Reset per-image state when `src` changes
  useEffect(() => {
    setPanZoom(DEFAULT_PAN_ZOOM)
    setImgLoaded(false)
    setImgError(false)
    setAnalysis(null)
    setChannel('rgb')
    setSampledPixel(null)
    setLoupeScreenPos(null)
    setOpenMenu(null)
    setBackdrop(isSvg ? 'checker' : 'theme')
    setSvgViewMode('rendered')
    setHiddenSvgLayers(new Set())
    setHighlightSvgLayer(null)
    readbackCanvasRef.current = null
  }, [src, isSvg])

  // Auto-select first open comparison candidate when available
  useEffect(() => {
    if (compareCandidates.length > 0 && !compareCandidates.some((c) => c.id === compareSrcId)) {
      setCompareSrcId(compareCandidates[0].id)
    } else if (compareCandidates.length === 0 && compareSrcId) {
      setCompareSrcId('')
    }
  }, [compareCandidates, compareSrcId])

  const activeCompareCandidate = useMemo(
    () => compareCandidates.find((c) => c.id === compareSrcId) ?? compareCandidates[0] ?? null,
    [compareCandidates, compareSrcId],
  )

  // Fetch & parse raw SVG markup when inspecting `.svg`
  useEffect(() => {
    if (!isSvg || !src) {
      setSvgRawText('')
      setSvgInspection(null)
      return
    }
    const controller = new AbortController()
    let alive = true
    void fetch(src, { signal: controller.signal })
      .then((resp) => (resp.ok ? resp.text() : ''))
      .then((txt) => {
        if (!alive) return
        setSvgRawText(txt)
        setSvgInspection(parseSvgForInspection(txt))
      })
      .catch(() => {})
    return () => {
      alive = false
      controller.abort()
    }
  }, [isSvg, src])

  // Rebuild readback canvas lazily when eyedropper is toggled on
  const ensureReadbackCanvas = useCallback((): HTMLCanvasElement | null => {
    if (readbackCanvasRef.current) return readbackCanvasRef.current
    const img = imgRef.current
    if (!img || !img.naturalWidth || !img.naturalHeight) return null
    const c = document.createElement('canvas')
    c.width = img.naturalWidth
    c.height = img.naturalHeight
    const ctx = c.getContext('2d', { willReadFrequently: true })
    if (!ctx) return null
    try {
      ctx.drawImage(img, 0, 0)
      // Probe 1 pixel to confirm non-tainted canvas
      ctx.getImageData(0, 0, 1, 1)
      readbackCanvasRef.current = c
      return c
    } catch {
      return null
    }
  }, [])

  // Handle image load -> run fast downsampled scope analysis
  const handleImageLoad = useCallback(() => {
    setImgLoaded(true)
    setImgError(false)
    readbackCanvasRef.current = null
    const img = imgRef.current
    if (!img) return
    const summary = analyzeImageElement(img)
    if (summary) setAnalysis(summary)
  }, [])

  // Re-render isolated channel preview canvas whenever channel filter changes
  useEffect(() => {
    if (channel === 'rgb' || !imgLoaded || !imgRef.current || !channelCanvasRef.current) return
    renderChannelCanvas(imgRef.current, channelCanvasRef.current, channel)
  }, [channel, imgLoaded])

  // Re-draw live scopes canvas when scopes HUD opens, mode changes, or analysis completes
  useEffect(() => {
    if (!showScopes || !analysis || !scopeCanvasRef.current) return
    const accent = readThemeVar('--accent', '#ea5829')
    const fg = readThemeVar('--fg', '#f5f5f6')
    const border = readThemeVar('--border', '#2c2c33')
    drawScopeCanvas(scopeCanvasRef.current, analysis, scopeMode, accent, fg, border)
  }, [showScopes, analysis, scopeMode])

  // Apply SVG layer visibility, highlight outline, and live `getBBox()` bounding boxes
  useEffect(() => {
    const host = svgContainerRef.current
    if (!host || !isSvg || !svgInspection || svgViewMode === 'source') return
    const svgEl = host.querySelector('svg')
    if (!svgEl) return

    // Toggle per-layer visibility & active highlight
    const tagged = svgEl.querySelectorAll<SVGElement>('[data-z-layer]')
    tagged.forEach((el) => {
      const idx = Number(el.getAttribute('data-z-layer'))
      el.style.visibility = hiddenSvgLayers.has(idx) ? 'hidden' : ''
      if (highlightSvgLayer === idx) {
        el.style.outline = '1.5px solid var(--accent)'
        el.style.outlineOffset = '1px'
      } else {
        el.style.outline = ''
        el.style.outlineOffset = ''
      }
    })

    // Remove previous bounds overlay if present
    svgEl.querySelectorAll('[data-z-bounds-overlay]').forEach((n) => n.remove())

    // Inject live SVG bounding boxes when in `bounds` mode
    if (svgViewMode === 'bounds') {
      const ns = 'http://www.w3.org/2000/svg'
      const overlay = document.createElementNS(ns, 'g')
      overlay.setAttribute('data-z-bounds-overlay', '1')
      overlay.setAttribute('pointer-events', 'none')

      const vb = svgEl.viewBox.baseVal
      const strokeW = Math.max(0.75, ((vb?.width || 400) / 360) * 1.1)

      let count = 0
      tagged.forEach((el) => {
        if (count >= 90) return
        const idx = Number(el.getAttribute('data-z-layer'))
        if (hiddenSvgLayers.has(idx)) return
        const tag = el.tagName.toLowerCase()
        if (tag === 'g') return
        const graphics = el as unknown as SVGGraphicsElement
        if (typeof graphics.getBBox !== 'function') return
        try {
          const box = graphics.getBBox()
          if (box.width <= 0.1 && box.height <= 0.1) return
          const rect = document.createElementNS(ns, 'rect')
          rect.setAttribute('x', String(box.x))
          rect.setAttribute('y', String(box.y))
          rect.setAttribute('width', String(box.width))
          rect.setAttribute('height', String(box.height))
          rect.setAttribute('fill', 'none')
          rect.setAttribute('stroke', 'var(--accent)')
          rect.setAttribute('stroke-width', String(strokeW))
          rect.setAttribute('stroke-dasharray', `${strokeW * 3} ${strokeW * 2}`)
          rect.setAttribute('opacity', highlightSvgLayer === idx ? '1' : '0.68')
          overlay.appendChild(rect)
          count += 1
        } catch {
          // Some non-rendered SVG elements throw on getBBox()
        }
      })
      svgEl.appendChild(overlay)
    }
  }, [isSvg, svgInspection, svgViewMode, hiddenSvgLayers, highlightSvgLayer])

  // Zoom centered around a viewport point
  const zoomAtPoint = useCallback((factor: number, clientX?: number, clientY?: number) => {
    const stage = stageRef.current
    if (!stage) return
    const rect = stage.getBoundingClientRect()
    const px = clientX !== undefined ? clientX - rect.left - rect.width * 0.5 : 0
    const py = clientY !== undefined ? clientY - rect.top - rect.height * 0.5 : 0

    setPanZoom((prev) => {
      const nextZoom = Math.max(
        INSPECTOR_MIN_ZOOM,
        Math.min(INSPECTOR_MAX_ZOOM, prev.zoom * factor),
      )
      const ratio = nextZoom / prev.zoom
      return {
        zoom: nextZoom,
        tx: px - (px - prev.tx) * ratio,
        ty: py - (py - prev.ty) * ratio,
      }
    })
  }, [])

  const resetView = useCallback(() => {
    setPanZoom(DEFAULT_PAN_ZOOM)
  }, [])

  // Keyboard shortcuts when stage is hovered/focused
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
      if (!stageRef.current) return
      switch (e.key.toLowerCase()) {
        case '+':
        case '=':
          e.preventDefault()
          zoomAtPoint(INSPECTOR_ZOOM_STEP)
          break
        case '-':
          e.preventDefault()
          zoomAtPoint(1 / INSPECTOR_ZOOM_STEP)
          break
        case '0':
          e.preventDefault()
          resetView()
          break
        case '1':
          e.preventDefault()
          setPanZoom({ zoom: 1, tx: 0, ty: 0 })
          break
        case 'i':
          setEyedropperOn((v) => !v)
          break
        case 'h':
          setShowScopes((v) => !v)
          break
        case 'c':
          setCompareOn((v) => !v)
          break
        case 'w':
          if (isSvg) {
            setSvgViewMode((m) => (m === 'wireframe' ? 'rendered' : 'wireframe'))
          }
          break
        case 'l':
          if (isSvg) {
            setShowSvgDrawer((v) => !v)
          }
          break
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [isSvg, resetView, zoomAtPoint])

  // Sample exact pixel color + paint 9x9 magnifier loupe
  const sampleAtPointer = useCallback(
    (clientX: number, clientY: number) => {
      const stage = stageRef.current
      const img = imgRef.current
      if (!stage || !img || !imgLoaded) return

      const imgRect = img.getBoundingClientRect()
      if (
        clientX < imgRect.left ||
        clientX > imgRect.right ||
        clientY < imgRect.top ||
        clientY > imgRect.bottom
      ) {
        setSampledPixel(null)
        setLoupeScreenPos(null)
        return
      }

      const rb = ensureReadbackCanvas()
      if (!rb) return
      const ctx = rb.getContext('2d', { willReadFrequently: true })
      if (!ctx) return

      const u = (clientX - imgRect.left) / Math.max(1, imgRect.width)
      const v = (clientY - imgRect.top) / Math.max(1, imgRect.height)
      const px = Math.max(0, Math.min(rb.width - 1, Math.floor(u * rb.width)))
      const py = Math.max(0, Math.min(rb.height - 1, Math.floor(v * rb.height)))

      const half = Math.floor(INSPECTOR_LOUPE_CELLS / 2)
      const data = ctx.getImageData(px, py, 1, 1).data
      const sampled = rgbaToSampledPixel(px, py, data[0], data[1], data[2], data[3])
      setSampledPixel(sampled)

      const stageRect = stage.getBoundingClientRect()
      setLoupeScreenPos({
        x: clientX - stageRect.left,
        y: clientY - stageRect.top,
      })

      // Paint crisp 9x9 pixel loupe canvas
      const loupe = loupeCanvasRef.current
      if (loupe) {
        const lctx = loupe.getContext('2d')
        if (lctx) {
          const size = loupe.width
          const cell = size / INSPECTOR_LOUPE_CELLS
          lctx.clearRect(0, 0, size, size)
          lctx.imageSmoothingEnabled = false
          for (let dy = -half; dy <= half; dy += 1) {
            for (let dx = -half; dx <= half; dx += 1) {
              const sx = px + dx
              const sy = py + dy
              if (sx < 0 || sy < 0 || sx >= rb.width || sy >= rb.height) {
                lctx.fillStyle = '#09090b'
              } else {
                const p = ctx.getImageData(sx, sy, 1, 1).data
                lctx.fillStyle = `rgba(${p[0]}, ${p[1]}, ${p[2]}, ${p[3] / 255})`
              }
              lctx.fillRect((dx + half) * cell, (dy + half) * cell, Math.ceil(cell), Math.ceil(cell))
            }
          }
          // Subtle pixel grid + accent center crosshair box
          lctx.strokeStyle = 'rgba(255,255,255,0.16)'
          lctx.lineWidth = 1
          for (let i = 1; i < INSPECTOR_LOUPE_CELLS; i += 1) {
            const pos = Math.round(i * cell) + 0.5
            lctx.beginPath()
            lctx.moveTo(pos, 0)
            lctx.lineTo(pos, size)
            lctx.moveTo(0, pos)
            lctx.lineTo(size, pos)
            lctx.stroke()
          }
          lctx.strokeStyle = readThemeVar('--accent', '#ea5829')
          lctx.lineWidth = 2
          lctx.strokeRect(half * cell + 1, half * cell + 1, cell - 2, cell - 2)
        }
      }
    },
    [ensureReadbackCanvas, imgLoaded],
  )

  const handleWheel = useCallback(
    (e: ReactWheelEvent<HTMLDivElement>) => {
      if (svgViewMode === 'source') return
      e.preventDefault()
      const factor = e.deltaY < 0 ? 1.14 : 1 / 1.14
      zoomAtPoint(factor, e.clientX, e.clientY)
    },
    [svgViewMode, zoomAtPoint],
  )

  const handleStagePointerDown = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>) => {
      if (svgViewMode === 'source' || draggingSplitRef.current) return
      setOpenMenu(null)
      if (eyedropperOn && sampledPixel) {
        const token = e.shiftKey ? sampledPixel.oklchStr : sampledPixel.hex
        copyTextWithFlash(token)
        setSavedSwatches((prev) => {
          const deduped = prev.filter((s) => s.hex !== sampledPixel.hex)
          return [sampledPixel, ...deduped].slice(0, INSPECTOR_MAX_SWATCHES)
        })
        return
      }
      if (e.button !== 0) return
      e.currentTarget.setPointerCapture(e.pointerId)
      dragPanRef.current = {
        active: true,
        startX: e.clientX,
        startY: e.clientY,
        origTx: panZoom.tx,
        origTy: panZoom.ty,
      }
    },
    [copyTextWithFlash, eyedropperOn, panZoom.tx, panZoom.ty, sampledPixel, svgViewMode],
  )

  const handleStagePointerMove = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>) => {
      if (draggingSplitRef.current && stageRef.current) {
        const rect = stageRef.current.getBoundingClientRect()
        const pct = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100
        setSplitPct(Math.max(4, Math.min(96, pct)))
        return
      }
      if (dragPanRef.current.active) {
        const dx = e.clientX - dragPanRef.current.startX
        const dy = e.clientY - dragPanRef.current.startY
        setPanZoom((prev) => ({
          ...prev,
          tx: dragPanRef.current.origTx + dx,
          ty: dragPanRef.current.origTy + dy,
        }))
        return
      }
      if (eyedropperOn) {
        sampleAtPointer(e.clientX, e.clientY)
      }
    },
    [eyedropperOn, sampleAtPointer],
  )

  const handleStagePointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    draggingSplitRef.current = false
    if (dragPanRef.current.active) {
      dragPanRef.current.active = false
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId)
      }
    }
  }, [])

  const handleDoubleClick = useCallback(() => {
    if (svgViewMode === 'source' || eyedropperOn) return
    setPanZoom((prev) => (Math.abs(prev.zoom - 1) > 0.08 ? DEFAULT_PAN_ZOOM : { zoom: 2.5, tx: 0, ty: 0 }))
  }, [eyedropperOn, svgViewMode])

  const toggleSvgLayerVisibility = useCallback((idx: number) => {
    setHiddenSvgLayers((prev) => {
      const next = new Set(prev)
      if (next.has(idx)) next.delete(idx)
      else next.add(idx)
      return next
    })
  }, [])

  const zoomPct = Math.round(panZoom.zoom * 100)
  const pixelated = panZoom.zoom >= INSPECTOR_PIXELATED_THRESHOLD
  const sizeLabel = formatBytesCompact(fileBytes)
  const useInteractiveSvgDom = isSvg && !!svgInspection && svgViewMode !== 'source' && !eyedropperOn && !compareOn

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden bg-[var(--bg)] select-none">
      {/* Compact Top Studio Inspector Bar */}
      <div className="z-20 flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-[var(--border)] bg-[var(--surface)]/85 px-2.5 py-1.5 backdrop-blur-md">
        {/* Zoom & Inspection Tools */}
        <div className="flex items-center gap-1">
          <div className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 p-0.5">
            <button
              type="button"
              onClick={() => zoomAtPoint(1 / INSPECTOR_ZOOM_STEP)}
              title="Zoom out (-)"
              className="inline-flex size-6 items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
            >
              <ZoomOut className="size-3.5" />
            </button>
            <button
              type="button"
              onClick={resetView}
              title="Reset zoom & pan (0)"
              className="min-w-[42px] rounded-md px-1 text-center font-mono text-[10.5px] font-medium text-[var(--fg)] tabular-nums transition-colors hover:bg-[var(--surface)]"
            >
              {zoomPct}%
            </button>
            <button
              type="button"
              onClick={() => zoomAtPoint(INSPECTOR_ZOOM_STEP)}
              title="Zoom in (+)"
              className="inline-flex size-6 items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
            >
              <ZoomIn className="size-3.5" />
            </button>
          </div>

          <button
            type="button"
            onClick={resetView}
            title="Fit to viewport (0)"
            className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            <RotateCcw className="size-3.5" />
          </button>

          {/* Eyedropper + 9x9 Loupe */}
          <button
            type="button"
            onClick={() => {
              setEyedropperOn((v) => !v)
              if (svgViewMode === 'source') setSvgViewMode('rendered')
            }}
            title="Eyedropper & 9×9 Loupe (I) · Click copies Hex, Shift+Click copies OkLCh"
            className={cn(
              'inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors',
              eyedropperOn
                ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <Pipette className="size-3.5" />
            <span className="hidden sm:inline">Pick</span>
          </button>

          {/* Before / After Split-Wipe */}
          <div className="relative">
            <button
              type="button"
              onClick={() => {
                setCompareOn((v) => !v)
                if (svgViewMode === 'source') setSvgViewMode('rendered')
              }}
              title="Before / After Split-Wipe Comparison (C)"
              className={cn(
                'inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors',
                compareOn
                  ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              <Columns2 className="size-3.5" />
              <span className="hidden sm:inline">Split</span>
            </button>
            {compareOn && compareCandidates.length > 1 ? (
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === 'compare' ? null : 'compare'))}
                title="Choose comparison image"
                className="ml-0.5 inline-flex h-7 items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 px-1.5 text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <span className="max-w-[78px] truncate">{activeCompareCandidate?.title}</span>
              </button>
            ) : null}
            {openMenu === 'compare' && compareCandidates.length > 0 ? (
              <div className="absolute top-8 left-0 z-30 min-w-[180px] rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 shadow-xl">
                <div className="px-2 py-1 font-mono text-[10px] text-[var(--muted)] uppercase">
                  Before Image
                </div>
                {compareCandidates.map((cand) => (
                  <button
                    key={cand.id}
                    type="button"
                    onClick={() => {
                      setCompareSrcId(cand.id)
                      setOpenMenu(null)
                    }}
                    className={cn(
                      'flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[11.5px] transition-colors',
                      cand.id === activeCompareCandidate?.id
                        ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                        : 'text-[var(--fg)] hover:bg-[var(--bg)]/70',
                    )}
                  >
                    <span className="truncate">{cand.title}</span>
                    {cand.id === activeCompareCandidate?.id ? <Check className="size-3 shrink-0" /> : null}
                  </button>
                ))}
              </div>
            ) : null}
          </div>

          {/* Live Scopes HUD */}
          <button
            type="button"
            onClick={() => setShowScopes((v) => !v)}
            title="Live Histogram / RGB Parade / Vectorscope (H)"
            className={cn(
              'inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors',
              showScopes
                ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <Activity className="size-3.5" />
            <span className="hidden sm:inline">Scopes</span>
          </button>
        </div>

        {/* Right Group: SVG Modes / Channel / Backdrop / Fullscreen */}
        <div className="flex items-center gap-1">
          {isSvg ? (
            <>
              <div className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 p-0.5">
                {SVG_VIEW_DESCRIPTORS.map((desc) => (
                  <button
                    key={desc.id}
                    type="button"
                    onClick={() => {
                      setSvgViewMode(desc.id)
                      if (desc.id === 'source') {
                        setEyedropperOn(false)
                        setCompareOn(false)
                      }
                    }}
                    className={cn(
                      'rounded-md px-1.5 py-0.5 text-[10.5px] font-medium transition-colors',
                      svgViewMode === desc.id
                        ? 'bg-[var(--accent)] text-white'
                        : 'text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {desc.label}
                  </button>
                ))}
              </div>
              <button
                type="button"
                onClick={() => setShowSvgDrawer((v) => !v)}
                title="SVG Layers & Color Palette Inspector (L)"
                className={cn(
                  'inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors',
                  showSvgDrawer
                    ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <ListTree className="size-3.5" />
                {svgInspection ? (
                  <span className="font-mono text-[10px] tabular-nums">{svgInspection.layers.length}</span>
                ) : null}
              </button>
            </>
          ) : (
            <div className="relative">
              <button
                type="button"
                onClick={() => setOpenMenu((m) => (m === 'channel' ? null : 'channel'))}
                title="Channel isolation (RGB / R / G / B / Luma)"
                className={cn(
                  'inline-flex h-7 items-center gap-1 rounded-lg border px-2 font-mono text-[10.5px] font-medium transition-colors',
                  channel !== 'rgb'
                    ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <SlidersHorizontal className="size-3" />
                <span>{CHANNEL_DESCRIPTORS.find((c) => c.id === channel)?.label}</span>
              </button>
              {openMenu === 'channel' ? (
                <div className="absolute top-8 right-0 z-30 flex items-center gap-0.5 rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 shadow-xl">
                  {CHANNEL_DESCRIPTORS.map((ch) => (
                    <button
                      key={ch.id}
                      type="button"
                      onClick={() => {
                        setChannel(ch.id)
                        setOpenMenu(null)
                      }}
                      className={cn(
                        'rounded-md px-2 py-1 font-mono text-[11px] font-medium transition-colors',
                        channel === ch.id
                          ? 'bg-[var(--accent)] text-white'
                          : 'text-[var(--muted)] hover:bg-[var(--bg)] hover:text-[var(--fg)]',
                      )}
                    >
                      {ch.label}
                    </button>
                  ))}
                </div>
              ) : null}
            </div>
          )}

          {/* Backdrop Switcher */}
          <div className="relative">
            <button
              type="button"
              onClick={() => setOpenMenu((m) => (m === 'backdrop' ? null : 'backdrop'))}
              title="Canvas backdrop (Theme / Checkerboard / Dark / Light)"
              className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 px-2 text-[10.5px] font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              <LayoutGrid className="size-3.5" />
              <span className="hidden md:inline">
                {BACKDROP_DESCRIPTORS.find((b) => b.id === backdrop)?.shortLabel}
              </span>
            </button>
            {openMenu === 'backdrop' ? (
              <div className="absolute top-8 right-0 z-30 min-w-[140px] rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 shadow-xl">
                {BACKDROP_DESCRIPTORS.map((b) => (
                  <button
                    key={b.id}
                    type="button"
                    onClick={() => {
                      setBackdrop(b.id)
                      setOpenMenu(null)
                    }}
                    className={cn(
                      'flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-[11.5px] transition-colors',
                      backdrop === b.id
                        ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                        : 'text-[var(--fg)] hover:bg-[var(--bg)]/70',
                    )}
                  >
                    <span>{b.label}</span>
                    {backdrop === b.id ? <Check className="size-3" /> : null}
                  </button>
                ))}
              </div>
            ) : null}
          </div>

          {onOpenFullscreenBrowser ? (
            <button
              type="button"
              onClick={onOpenFullscreenBrowser}
              title="Open full screen in ZBrowser"
              className="inline-flex size-7 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
            >
              <Maximize2 className="size-3.5" />
            </button>
          ) : null}
        </div>
      </div>

      {/* Main Workspace Area: Interactive Stage + Optional SVG Layer Drawer */}
      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        {svgViewMode === 'source' && isSvg ? (
          <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-[var(--bg)]">
            <div className="flex shrink-0 items-center justify-between border-b border-[var(--border)] bg-[var(--surface)]/50 px-3 py-1.5 text-[11px] text-[var(--muted)]">
              <span className="inline-flex items-center gap-1.5 font-mono">
                <Code className="size-3.5 text-[var(--accent)]" />
                <span>SVG Source · {svgRawText.length.toLocaleString()} bytes</span>
              </span>
              <button
                type="button"
                onClick={() => copyTextWithFlash(svgRawText)}
                className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/60"
              >
                {copiedToken === svgRawText ? (
                  <Check className="size-3 text-[var(--accent)]" />
                ) : (
                  <Copy className="size-3" />
                )}
                <span>{copiedToken === svgRawText ? 'Copied' : 'Copy SVG'}</span>
              </button>
            </div>
            <pre className="min-h-0 flex-1 overflow-auto p-4 font-mono text-[11.5px] leading-relaxed whitespace-pre-wrap text-[var(--fg)] select-text">
              {svgRawText || 'Loading SVG source…'}
            </pre>
          </div>
        ) : (
          <div
            ref={stageRef}
            onWheel={handleWheel}
            onPointerDown={handleStagePointerDown}
            onPointerMove={handleStagePointerMove}
            onPointerUp={handleStagePointerUp}
            onPointerLeave={() => {
              setLoupeScreenPos(null)
              setSampledPixel(null)
            }}
            onDoubleClick={handleDoubleClick}
            style={BACKDROP_STYLE_MAP[backdrop]}
            className={cn(
              'relative flex min-h-0 flex-1 items-center justify-center overflow-hidden',
              eyedropperOn ? 'cursor-crosshair' : 'cursor-grab active:cursor-grabbing',
            )}
          >
            {/* Scoped wireframe CSS rule for inline SVG DOM inspection */}
            {isSvg && svgViewMode === 'wireframe' ? (
              <style>{`
                .zenko-svg-wireframe svg path,
                .zenko-svg-wireframe svg rect,
                .zenko-svg-wireframe svg circle,
                .zenko-svg-wireframe svg ellipse,
                .zenko-svg-wireframe svg polygon,
                .zenko-svg-wireframe svg polyline,
                .zenko-svg-wireframe svg line {
                  fill: none !important;
                  stroke: var(--accent) !important;
                  stroke-width: 1.15px !important;
                  vector-effect: non-scaling-stroke !important;
                  opacity: 0.95 !important;
                }
                .zenko-svg-wireframe svg text {
                  fill: var(--accent) !important;
                  opacity: 0.8 !important;
                }
              `}</style>
            ) : null}

            {!imgLoaded && !imgError ? (
              <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                <Loader2 className="size-5 animate-spin text-[var(--accent)]" />
              </div>
            ) : null}

            {imgError ? (
              <div className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/85 px-4 py-3 text-xs text-[var(--muted)]">
                Failed to load image preview for {title}.
              </div>
            ) : null}

            {/* GPU-promoted pan/zoom stage */}
            <div
              style={{
                transform: `translate3d(${panZoom.tx}px, ${panZoom.ty}px, 0) scale(${panZoom.zoom})`,
                transformOrigin: 'center center',
              }}
              className="relative flex max-h-[88%] max-w-[90%] items-center justify-center will-change-transform"
            >
              {/* Underlying <img> stays mounted for natural dimensions, scopes, and eyedropper readback */}
              <img
                ref={imgRef}
                src={src}
                alt={title}
                crossOrigin="anonymous"
                draggable={false}
                onLoad={handleImageLoad}
                onError={() => setImgError(true)}
                style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                className={cn(
                  'block max-h-[76vh] max-w-full rounded-lg border border-[var(--border)]/70 object-contain shadow-md',
                  (channel !== 'rgb' || useInteractiveSvgDom) && 'pointer-events-none invisible',
                )}
              />

              {/* Isolated channel canvas overlay (R / G / B / Luma) */}
              {channel !== 'rgb' && !isSvg ? (
                <canvas
                  ref={channelCanvasRef}
                  style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                  className="pointer-events-none absolute inset-0 h-full w-full rounded-lg border border-[var(--border)]/70 object-contain shadow-md"
                />
              ) : null}

              {/* Interactive SVG DOM overlay (Render / Wireframe / Bounds / Layer Toggles) */}
              {useInteractiveSvgDom && svgInspection ? (
                <div
                  ref={svgContainerRef}
                  className={cn(
                    'absolute inset-0 flex items-center justify-center overflow-hidden rounded-lg border border-[var(--border)]/70 shadow-md',
                    svgViewMode === 'wireframe' && 'zenko-svg-wireframe',
                  )}
                  // Sanitized via DOMParser with all <script> tags stripped
                  dangerouslySetInnerHTML={{ __html: svgInspection.annotatedSvg }}
                />
              ) : null}

              {/* Before / After Split-Wipe Comparison Layer */}
              {compareOn ? (
                <div
                  style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
                  className="pointer-events-none absolute inset-0 overflow-hidden rounded-lg"
                >
                  {activeCompareCandidate ? (
                    <img
                      src={activeCompareCandidate.src}
                      alt={activeCompareCandidate.title}
                      draggable={false}
                      style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                      className="h-full w-full object-contain"
                    />
                  ) : isSvg && svgInspection ? (
                    <div
                      className="zenko-svg-wireframe flex h-full w-full items-center justify-center bg-[var(--bg)]/85"
                      dangerouslySetInnerHTML={{ __html: svgInspection.annotatedSvg }}
                    />
                  ) : (
                    <img
                      src={src}
                      alt={`${title} luminance`}
                      draggable={false}
                      style={{
                        filter: 'grayscale(100%)',
                        imageRendering: pixelated ? 'pixelated' : 'auto',
                      }}
                      className="h-full w-full object-contain"
                    />
                  )}
                </div>
              ) : null}
            </div>

            {/* Draggable Full-Height Split-Wipe Handle */}
            {compareOn ? (
              <>
                <div
                  style={{ left: `${splitPct}%` }}
                  onPointerDown={(e) => {
                    e.stopPropagation()
                    draggingSplitRef.current = true
                    stageRef.current?.setPointerCapture(e.pointerId)
                  }}
                  className="absolute top-0 bottom-0 z-20 -ml-3 flex w-6 cursor-ew-resize items-center justify-center"
                >
                  <div className="h-full w-[1.5px] bg-[var(--accent)] shadow-[0_0_8px_var(--accent)]" />
                  <div className="absolute flex h-7 w-5 items-center justify-center rounded-full border border-[var(--accent)] bg-[var(--bg)]/95 text-[var(--accent)] shadow-lg">
                    <Columns2 className="size-3" />
                  </div>
                </div>
                <div className="pointer-events-none absolute top-2.5 left-2.5 z-10 rounded-md border border-[var(--border)] bg-[var(--bg)]/85 px-2 py-0.5 font-mono text-[10px] text-[var(--fg)] backdrop-blur-md">
                  {activeCompareCandidate
                    ? `Before · ${activeCompareCandidate.title}`
                    : isSvg
                      ? 'Wireframe'
                      : 'Luma'}
                </div>
                <div className="pointer-events-none absolute top-2.5 right-2.5 z-10 rounded-md border border-[var(--border)] bg-[var(--bg)]/85 px-2 py-0.5 font-mono text-[10px] text-[var(--accent)] backdrop-blur-md">
                  After · {title}
                </div>
              </>
            ) : null}

            {/* Floating 9x9 Magnifier Loupe + Hex/RGB/OkLCh Readout */}
            {eyedropperOn && sampledPixel && loupeScreenPos ? (
              <div
                style={{
                  left: Math.max(12, Math.min((stageRef.current?.clientWidth || 320) - 210, loupeScreenPos.x + 18)),
                  top: Math.max(12, Math.min((stageRef.current?.clientHeight || 320) - 120, loupeScreenPos.y - 54)),
                }}
                className="pointer-events-none absolute z-30 flex items-center gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 p-2 shadow-2xl backdrop-blur-md"
              >
                <canvas
                  ref={loupeCanvasRef}
                  width={72}
                  height={72}
                  className="size-[72px] shrink-0 rounded-lg border border-[var(--border)]"
                />
                <div className="min-w-[116px] space-y-1 font-mono text-[10px]">
                  <div className="flex items-center gap-1.5">
                    <span
                      style={{ backgroundColor: sampledPixel.hex }}
                      className="inline-block size-3.5 rounded-sm border border-[var(--border)]"
                    />
                    <span className="font-semibold text-[var(--fg)]">{sampledPixel.hex}</span>
                  </div>
                  <div className="text-[var(--muted)]">{sampledPixel.rgbStr}</div>
                  <div className="text-[var(--accent)]">{sampledPixel.oklchStr}</div>
                  <div className="text-[9.5px] text-[var(--muted)] tabular-nums">
                    ({sampledPixel.x}, {sampledPixel.y}) · L {(sampledPixel.luma * 100).toFixed(0)}%
                  </div>
                </div>
              </div>
            ) : null}

            {/* Floating Live Scopes HUD (Histogram | RGB Parade | Vectorscope) */}
            {showScopes && analysis ? (
              <div
                onPointerDown={(e) => e.stopPropagation()}
                className="absolute bottom-3 left-3 z-20 w-[276px] rounded-xl border border-[var(--border)] bg-[var(--surface)]/92 p-2.5 shadow-2xl backdrop-blur-xl"
              >
                <div className="mb-1.5 flex items-center justify-between gap-2">
                  <div className="inline-flex items-center rounded-md border border-[var(--border)] bg-[var(--bg)]/80 p-0.5">
                    {SCOPE_MODE_DESCRIPTORS.map((desc) => (
                      <button
                        key={desc.id}
                        type="button"
                        onClick={() => setScopeMode(desc.id)}
                        className={cn(
                          'rounded px-1.5 py-0.5 font-mono text-[10px] font-medium transition-colors',
                          scopeMode === desc.id
                            ? 'bg-[var(--accent)] text-white'
                            : 'text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        {desc.shortLabel}
                      </button>
                    ))}
                  </div>
                  <span className="font-mono text-[10px] text-[var(--muted)] tabular-nums">
                    {analysis.dynamicRangeStops.toFixed(1)} EV
                  </span>
                </div>
                <canvas
                  ref={scopeCanvasRef}
                  className="block h-[104px] w-full rounded-lg border border-[var(--border)]/70 bg-[var(--bg)]/85"
                />
                <div className="mt-1.5 flex items-center justify-between font-mono text-[9.5px] text-[var(--muted)] tabular-nums">
                  <span>
                    Blk <strong className="text-[var(--fg)]">{analysis.clippedBlacksPct}%</strong>
                  </span>
                  <span>
                    Wht <strong className="text-[var(--fg)]">{analysis.clippedWhitesPct}%</strong>
                  </span>
                  <span>
                    Chroma <strong className="text-[var(--fg)]">{analysis.meanChroma}</strong>
                  </span>
                </div>
              </div>
            ) : null}

            {/* Copied Color Toast */}
            {copiedToken ? (
              <div className="pointer-events-none absolute top-3 left-1/2 z-30 -translate-x-1/2 rounded-lg border border-[var(--accent)]/60 bg-[var(--surface)]/95 px-2.5 py-1 font-mono text-[11px] text-[var(--fg)] shadow-lg backdrop-blur-md">
                Copied <span className="text-[var(--accent)]">{copiedToken.length > 28 ? 'SVG' : copiedToken}</span>
              </div>
            ) : null}
          </div>
        )}

        {/* Collapsible SVG Layers & Color Palette Drawer */}
        {isSvg && showSvgDrawer && svgInspection ? (
          <div className="z-20 flex w-[224px] shrink-0 flex-col border-l border-[var(--border)] bg-[var(--surface)]/95">
            <div className="border-b border-[var(--border)] px-3 py-2">
              <div className="font-mono text-[10px] font-semibold tracking-wider text-[var(--muted)] uppercase">
                SVG Inspector
              </div>
              <div className="mt-1.5 grid grid-cols-2 gap-1 font-mono text-[10px] text-[var(--muted)] tabular-nums">
                <span>Paths: <strong className="text-[var(--fg)]">{svgInspection.pathCount}</strong></span>
                <span>Nodes: <strong className="text-[var(--fg)]">{svgInspection.totalElements}</strong></span>
                <span>Grads: <strong className="text-[var(--fg)]">{svgInspection.gradientCount}</strong></span>
                <span>Fx/Mask: <strong className="text-[var(--fg)]">{svgInspection.filterCount + svgInspection.clipOrMaskCount}</strong></span>
              </div>
              {svgInspection.viewBox ? (
                <div className="mt-1 truncate font-mono text-[9.5px] text-[var(--muted)]">
                  viewBox: {svgInspection.viewBox}
                </div>
              ) : null}
            </div>

            {svgInspection.palette.length > 0 ? (
              <div className="border-b border-[var(--border)] px-3 py-2">
                <div className="mb-1.5 font-mono text-[9.5px] text-[var(--muted)] uppercase">
                  Palette ({svgInspection.palette.length})
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {svgInspection.palette.map((col) => (
                    <button
                      key={col}
                      type="button"
                      onClick={() => copyTextWithFlash(col)}
                      title={`Copy ${col}`}
                      style={{ backgroundColor: col }}
                      className="size-5 rounded-md border border-[var(--border)] transition-transform hover:scale-110"
                    />
                  ))}
                </div>
              </div>
            ) : null}

            <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
              <div className="px-1.5 py-1 font-mono text-[9.5px] text-[var(--muted)] uppercase">
                Layers ({svgInspection.layers.length})
              </div>
              {svgInspection.layers.map((layer) => {
                const isHidden = hiddenSvgLayers.has(layer.index)
                const isHighlighted = highlightSvgLayer === layer.index
                return (
                  <div
                    key={layer.index}
                    onMouseEnter={() => setHighlightSvgLayer(layer.index)}
                    onMouseLeave={() => setHighlightSvgLayer(null)}
                    style={{ paddingLeft: `${6 + layer.depth * 10}px` }}
                    className={cn(
                      'flex items-center justify-between gap-1 rounded-md py-1 pr-1.5 text-[11px] transition-colors',
                      isHighlighted ? 'bg-[var(--accent)]/15 text-[var(--fg)]' : 'text-[var(--muted)] hover:bg-[var(--bg)]/60',
                      isHidden && 'opacity-45',
                    )}
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      {layer.fill ? (
                        <span
                          style={{ backgroundColor: layer.fill }}
                          className="inline-block size-2.5 shrink-0 rounded-sm border border-[var(--border)]"
                        />
                      ) : (
                        <span className="inline-block size-2.5 shrink-0 rounded-sm border border-[var(--border)]" />
                      )}
                      <span className="truncate font-mono text-[10.5px] text-[var(--fg)]">
                        {layer.label}
                      </span>
                    </div>
                    <button
                      type="button"
                      onClick={() => toggleSvgLayerVisibility(layer.index)}
                      title={isHidden ? 'Show layer' : 'Hide layer'}
                      className="inline-flex size-5 shrink-0 items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)]"
                    >
                      {isHidden ? <EyeOff className="size-3" /> : <Eye className="size-3" />}
                    </button>
                  </div>
                )
              })}
            </div>
          </div>
        ) : null}
      </div>

      {/* Slim Bottom Telemetry & Sampled Swatches Footer */}
      <div className="z-20 flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border)] bg-[var(--surface)]/80 px-3 py-1 font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
        <div className="flex items-center gap-2.5 truncate">
          {analysis ? (
            <span>
              {analysis.naturalWidth} × {analysis.naturalHeight} px
            </span>
          ) : null}
          <span className="uppercase">{ext}</span>
          {sizeLabel ? <span>{sizeLabel}</span> : null}
          {pixelated ? <span className="text-[var(--accent)]">Pixel Grid</span> : null}
        </div>

        <div className="flex items-center gap-1.5">
          {savedSwatches.length > 0 ? (
            <div className="flex items-center gap-1">
              {savedSwatches.map((sw) => (
                <button
                  key={sw.hex}
                  type="button"
                  onClick={() => copyTextWithFlash(sw.hex)}
                  title={`${sw.hex} · ${sw.oklchStr} (click to copy)`}
                  style={{ backgroundColor: sw.hex }}
                  className="size-3.5 rounded-sm border border-[var(--border)] transition-transform hover:scale-125"
                />
              ))}
            </div>
          ) : (
            <span className="hidden truncate text-[10px] sm:inline">
              Wheel zoom · Drag pan · I pick · H scopes · C split{isSvg ? ' · W wire · L layers' : ''}
            </span>
          )}
        </div>
      </div>
    </div>
  )
}
