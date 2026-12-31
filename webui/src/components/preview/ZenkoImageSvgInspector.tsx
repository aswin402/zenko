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
  Box,
  Check,
  Code,
  Columns2,
  Copy,
  Download,
  Eye,
  EyeOff,
  Focus,
  Grid2x2,
  LayoutGrid,
  ListTree,
  Loader2,
  Maximize2,
  Pipette,
  RotateCcw,
  SlidersHorizontal,
  Sparkles,
  Sun,
  ZoomIn,
  ZoomOut,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { ZSTUDIO_API, sanitizeProjectSlug } from '@/lib/zcraft-links'
import {
  analyzeImageElement,
  drawScopeCanvas,
  extractNormalFieldFromImage,
  parseSvgForInspection,
  renderChannelCanvas,
  renderMonitorOverlayCanvas,
  renderNormalLitFromField,
  rgbaToSampledPixel,
  type NormalFieldCache,
} from './image/analysis'
import {
  BACKDROP_DESCRIPTORS,
  buildPhotoOpsFromDarkroom,
  CHANNEL_DESCRIPTORS,
  DEFAULT_LIVE_DARKROOM_PARAMS,
  DEFAULT_NORMAL_LIT_SETTINGS,
  INSPECTOR_LOUPE_CELLS,
  INSPECTOR_MAX_SWATCHES,
  INSPECTOR_MAX_ZOOM,
  INSPECTOR_MIN_ZOOM,
  INSPECTOR_PIXELATED_THRESHOLD,
  INSPECTOR_ZOOM_STEP,
  LIVE_DARKROOM_SLIDERS,
  MONITOR_OVERLAY_DESCRIPTORS,
  SCOPE_MODE_DESCRIPTORS,
  SVG_VIEW_DESCRIPTORS,
  isDarkroomModified,
  type BackdropMode,
  type ChannelFilter,
  type ImageAnalysisSummary,
  type ImageCompareCandidate,
  type LiveDarkroomParams,
  type MonitorOverlayMode,
  type NormalLitSettings,
  type ParsedSvgInspection,
  type SampledPixelColor,
  type ScopeMode,
  type SvgViewMode,
  type ZStudioPresetDescriptor,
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
  filePath,
  fileBytes,
  compareCandidates = [],
  onOpenResultPath,
  onOpenFullscreenBrowser,
}: {
  src: string
  ext: string
  title: string
  filePath?: string
  fileBytes?: number
  compareCandidates?: ImageCompareCandidate[]
  onOpenResultPath?: (hubPath: string) => void
  onOpenFullscreenBrowser?: () => void
}) {
  const isSvg = ext.toLowerCase() === 'svg'

  const stageRef = useRef<HTMLDivElement | null>(null)
  const imgRef = useRef<HTMLImageElement | null>(null)
  const channelCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const monitorCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const normalLitCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const normalFieldCacheRef = useRef<NormalFieldCache | null>(null)
  const draggingNormalLightRef = useRef(false)
  const readbackCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const loupeCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const scopeCanvasRef = useRef<HTMLCanvasElement | null>(null)
  const svgContainerRef = useRef<HTMLDivElement | null>(null)
  const gradedUrlRef = useRef<string | null>(null)

  const [panZoom, setPanZoom] = useState<PanZoomState>(DEFAULT_PAN_ZOOM)
  const [imgLoaded, setImgLoaded] = useState(false)
  const [imgError, setImgError] = useState(false)
  const [analysis, setAnalysis] = useState<ImageAnalysisSummary | null>(null)

  // Tools & modes
  const [backdrop, setBackdrop] = useState<BackdropMode>(isSvg ? 'checker' : 'theme')
  const [channel, setChannel] = useState<ChannelFilter>('rgb')
  const [monitorOverlay, setMonitorOverlay] = useState<MonitorOverlayMode>('off')
  const [tile2x2, setTile2x2] = useState(false)
  const [showTileSeams, setShowTileSeams] = useState(true)
  const [normalLitOn, setNormalLitOn] = useState(false)
  const [normalLit, setNormalLit] = useState<NormalLitSettings>({ ...DEFAULT_NORMAL_LIT_SETTINGS })
  const [extractingPbr, setExtractingPbr] = useState(false)
  const [eyedropperOn, setEyedropperOn] = useState(false)
  const [sampledPixel, setSampledPixel] = useState<SampledPixelColor | null>(null)
  const [loupeScreenPos, setLoupeScreenPos] = useState<{ x: number; y: number } | null>(null)
  const [savedSwatches, setSavedSwatches] = useState<SampledPixelColor[]>([])
  const [copiedToken, setCopiedToken] = useState<string | null>(null)

  // Live Interactive Rust Darkroom & LUT Preview state
  const [showDarkroom, setShowDarkroom] = useState(false)
  const [darkroomParams, setDarkroomParams] = useState<LiveDarkroomParams>(DEFAULT_LIVE_DARKROOM_PARAMS)
  const [bypassGrade, setBypassGrade] = useState(false)
  const [presets, setPresets] = useState<ZStudioPresetDescriptor[]>([])
  const [gradedPreviewUrl, setGradedPreviewUrl] = useState<string | null>(null)
  const [gradingBusy, setGradingBusy] = useState(false)
  const [savingGrade, setSavingGrade] = useState(false)
  const [savingProject, setSavingProject] = useState(false)
  const [gradeStatus, setGradeStatus] = useState<string | null>(null)

  // Scopes HUD
  const [showScopes, setShowScopes] = useState(false)
  const [scopeMode, setScopeMode] = useState<ScopeMode>('histogram')

  // Before / After Split-Wipe Comparison
  const [compareOn, setCompareOn] = useState(false)
  const [compareSrcId, setCompareSrcId] = useState<string>('')
  const [splitPct, setSplitPct] = useState(50)
  const draggingSplitRef = useRef(false)

  // Popover toggles
  const [openMenu, setOpenMenu] = useState<'backdrop' | 'channel' | 'monitor' | 'compare' | null>(null)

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
    setMonitorOverlay('off')
    setTile2x2(false)
    setNormalLitOn(false)
    setNormalLit({ ...DEFAULT_NORMAL_LIT_SETTINGS })
    normalFieldCacheRef.current = null
    setSampledPixel(null)
    setLoupeScreenPos(null)
    setOpenMenu(null)
    setBackdrop(isSvg ? 'checker' : 'theme')
    setSvgViewMode('rendered')
    setHiddenSvgLayers(new Set())
    setHighlightSvgLayer(null)
    setDarkroomParams(DEFAULT_LIVE_DARKROOM_PARAMS)
    setBypassGrade(false)
    setGradeStatus(null)
    if (gradedUrlRef.current) {
      URL.revokeObjectURL(gradedUrlRef.current)
      gradedUrlRef.current = null
    }
    setGradedPreviewUrl(null)
    readbackCanvasRef.current = null
  }, [src, isSvg])

  // Revoke any active graded preview Blob URL on unmount
  useEffect(() => {
    return () => {
      if (gradedUrlRef.current) {
        URL.revokeObjectURL(gradedUrlRef.current)
        gradedUrlRef.current = null
      }
    }
  }, [])

  // Fetch declarative LUT / Color Grade presets lazily when Live Darkroom opens
  useEffect(() => {
    if (!showDarkroom || presets.length > 0) return
    const controller = new AbortController()
    void fetch(ZSTUDIO_API.presets, { signal: controller.signal })
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { presets?: ZStudioPresetDescriptor[] } | null) => {
        if (data?.presets) setPresets(data.presets)
      })
      .catch(() => {})
    return () => controller.abort()
  }, [showDarkroom, presets.length])

  // Debounced live 32-bit float darkroom preview via POST /api/zstudio/photo-grade
  const darkroomModified = useMemo(() => isDarkroomModified(darkroomParams), [darkroomParams])
  useEffect(() => {
    if (isSvg || !filePath || !darkroomModified) {
      if (gradedUrlRef.current) {
        URL.revokeObjectURL(gradedUrlRef.current)
        gradedUrlRef.current = null
      }
      setGradedPreviewUrl(null)
      setGradingBusy(false)
      return
    }
    const controller = new AbortController()
    const timer = window.setTimeout(() => {
      setGradingBusy(true)
      void fetch(ZSTUDIO_API.photoGrade, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          path: filePath,
          ...darkroomParams,
          preset: darkroomParams.preset || null,
          save: false,
        }),
        signal: controller.signal,
      })
        .then(async (r) => {
          if (!r.ok) return null
          return r.blob()
        })
        .then((blob) => {
          if (!blob || controller.signal.aborted) return
          const nextUrl = URL.createObjectURL(blob)
          if (gradedUrlRef.current) URL.revokeObjectURL(gradedUrlRef.current)
          gradedUrlRef.current = nextUrl
          setGradedPreviewUrl(nextUrl)
        })
        .catch(() => {})
        .finally(() => {
          if (!controller.signal.aborted) setGradingBusy(false)
        })
    }, 150)

    return () => {
      window.clearTimeout(timer)
      controller.abort()
    }
  }, [isSvg, filePath, darkroomModified, darkroomParams])

  const handleSaveGradedPhoto = useCallback(async () => {
    if (!filePath || savingGrade || !darkroomModified) return
    setSavingGrade(true)
    setGradeStatus(null)
    try {
      const resp = await fetch(ZSTUDIO_API.photoGrade, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          path: filePath,
          ...darkroomParams,
          preset: darkroomParams.preset || null,
          save: true,
        }),
      })
      const data = (await resp.json().catch(() => null)) as { hub_path?: string; error?: string } | null
      if (!resp.ok || !data?.hub_path) {
        setGradeStatus(data?.error || 'Save failed')
        return
      }
      setGradeStatus(`Saved ${data.hub_path}`)
      onOpenResultPath?.(data.hub_path)
    } catch {
      setGradeStatus('Save failed')
    } finally {
      setSavingGrade(false)
    }
  }, [darkroomModified, darkroomParams, filePath, onOpenResultPath, savingGrade])

  const handleSaveDarkroomProject = useCallback(async () => {
    if (!filePath || savingProject) return
    setSavingProject(true)
    setGradeStatus(null)
    try {
      const stem = title.includes('.') ? title.slice(0, title.lastIndexOf('.')) : title || 'photo_grade'
      const slug = sanitizeProjectSlug(`${stem}_darkroom`, 'photo_darkroom')
      const resp = await fetch(ZSTUDIO_API.projectSave, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          name: slug,
          payload: {
            kind: 'photo',
            spec: {
              source_path: filePath,
              title: `${title} Darkroom`,
              bit_depth_16: darkroomParams.bit_depth === 16,
              ops: buildPhotoOpsFromDarkroom(darkroomParams),
            },
          },
        }),
      })
      const data = (await resp.json().catch(() => null)) as { ok?: boolean; hub_path?: string; error?: string } | null
      if (!resp.ok || !data?.ok || !data.hub_path) {
        setGradeStatus(data?.error || 'Failed to save .zstudio.json')
        return
      }
      setGradeStatus(`Saved ${data.hub_path}`)
      onOpenResultPath?.(data.hub_path)
    } catch {
      setGradeStatus('Failed to save .zstudio.json')
    } finally {
      setSavingProject(false)
    }
  }, [darkroomParams, filePath, onOpenResultPath, savingProject, title])

  const handleExtractPbrTo3D = useCallback(async () => {
    if (!filePath || extractingPbr) return
    setExtractingPbr(true)
    setGradeStatus(null)
    try {
      const resp = await fetch(ZSTUDIO_API.materialPreviewGlb, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          photo_path: filePath,
          primitive: 'material_ball',
          size: 512,
          delight_strength: 0.55,
          make_seamless: true,
          pack_preset: 'gltf_orm',
          save: true,
        }),
      })
      const data = (await resp.json().catch(() => null)) as {
        ok?: boolean
        glb_path?: string
        files?: Array<{ filename: string }>
        error?: string
      } | null
      if (!resp.ok || !data?.ok || !data.glb_path) {
        setGradeStatus(data?.error || 'Photo-to-PBR failed')
        return
      }
      setGradeStatus(`Extracted ${data.files?.length ?? 4} PBR files`)
      onOpenResultPath?.(data.glb_path)
    } catch {
      setGradeStatus('Photo-to-PBR failed')
    } finally {
      setExtractingPbr(false)
    }
  }, [extractingPbr, filePath, onOpenResultPath])

  const effectiveDisplaySrc = !bypassGrade && gradedPreviewUrl ? gradedPreviewUrl : src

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

  // Re-render isolated channel preview canvas whenever channel filter or graded frame changes
  useEffect(() => {
    if (channel === 'rgb' || !imgLoaded || !imgRef.current || !channelCanvasRef.current) return
    renderChannelCanvas(imgRef.current, channelCanvasRef.current, channel)
  }, [channel, imgLoaded, effectiveDisplaySrc])

  // Re-render Pro Monitor Overlay (False Color IRE / Zebra 95% / Focus Peaking) whenever mode or graded frame changes
  useEffect(() => {
    if (monitorOverlay === 'off' || !imgLoaded || !imgRef.current || !monitorCanvasRef.current) return
    const accent = readThemeVar('--accent', '#ea5829')
    renderMonitorOverlayCanvas(imgRef.current, monitorCanvasRef.current, monitorOverlay, accent)
  }, [monitorOverlay, imgLoaded, effectiveDisplaySrc])

  // Re-render Interactive Normal-Map / Height-to-Normal Lit Preview at 60fps
  useEffect(() => {
    if (!normalLitOn || isSvg || !imgLoaded || !imgRef.current || !normalLitCanvasRef.current) return
    const cacheKey = `${effectiveDisplaySrc}|${normalLit.source}|${normalLit.strength.toFixed(2)}`
    let field = normalFieldCacheRef.current
    if (!field || field.key !== cacheKey) {
      field = extractNormalFieldFromImage(
        imgRef.current,
        normalLit.source,
        normalLit.strength,
        cacheKey,
      )
      normalFieldCacheRef.current = field
    }
    if (!field) return
    renderNormalLitFromField(
      field,
      normalLitCanvasRef.current,
      normalLit.lightX,
      normalLit.lightY,
      normalLit.roughness,
      normalLit.directxY,
    )
  }, [normalLitOn, isSvg, imgLoaded, effectiveDisplaySrc, normalLit])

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
        case 'm':
          if (!isSvg) {
            setMonitorOverlay((prev) => {
              const idx = MONITOR_OVERLAY_DESCRIPTORS.findIndex((d) => d.id === prev)
              return MONITOR_OVERLAY_DESCRIPTORS[(idx + 1) % MONITOR_OVERLAY_DESCRIPTORS.length].id
            })
          }
          break
        case 'g':
          if (!isSvg && filePath) {
            setShowDarkroom((v) => !v)
          }
          break
        case 't':
          if (!isSvg) {
            setTile2x2((v) => {
              const next = !v
              if (next) {
                setNormalLitOn(false)
                setCompareOn(false)
              }
              return next
            })
          }
          break
        case 'n':
          if (!isSvg) {
            setNormalLitOn((v) => {
              const next = !v
              if (next) {
                setTile2x2(false)
                setChannel('rgb')
                setMonitorOverlay('off')
              }
              return next
            })
          }
          break
        case '\\':
          if (!isSvg && darkroomModified) {
            setBypassGrade((v) => !v)
          }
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
  }, [darkroomModified, filePath, isSvg, resetView, zoomAtPoint])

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

  const updateNormalLightFromClient = useCallback((clientX: number, clientY: number) => {
    const stage = stageRef.current
    if (!stage) return
    const rect = stage.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return
    const nx = ((clientX - rect.left) / rect.width) * 2 - 1
    const ny = ((clientY - rect.top) / rect.height) * 2 - 1
    setNormalLit((prev) => ({
      ...prev,
      lightX: Math.max(-1.4, Math.min(1.4, nx * 1.35)),
      lightY: Math.max(-1.4, Math.min(1.4, ny * 1.35)),
    }))
  }, [])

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
      if (normalLitOn && e.button === 0 && !e.shiftKey) {
        e.currentTarget.setPointerCapture(e.pointerId)
        draggingNormalLightRef.current = true
        updateNormalLightFromClient(e.clientX, e.clientY)
        return
      }
      if (e.button !== 0 && !(normalLitOn && e.button === 1)) return
      e.currentTarget.setPointerCapture(e.pointerId)
      dragPanRef.current = {
        active: true,
        startX: e.clientX,
        startY: e.clientY,
        origTx: panZoom.tx,
        origTy: panZoom.ty,
      }
    },
    [
      copyTextWithFlash,
      eyedropperOn,
      normalLitOn,
      panZoom.tx,
      panZoom.ty,
      sampledPixel,
      svgViewMode,
      updateNormalLightFromClient,
    ],
  )

  const handleStagePointerMove = useCallback(
    (e: ReactPointerEvent<HTMLDivElement>) => {
      if (draggingSplitRef.current && stageRef.current) {
        const rect = stageRef.current.getBoundingClientRect()
        const pct = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100
        setSplitPct(Math.max(4, Math.min(96, pct)))
        return
      }
      if (draggingNormalLightRef.current) {
        updateNormalLightFromClient(e.clientX, e.clientY)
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
    [eyedropperOn, sampleAtPointer, updateNormalLightFromClient],
  )

  const handleStagePointerUp = useCallback((e: ReactPointerEvent<HTMLDivElement>) => {
    draggingSplitRef.current = false
    if (draggingNormalLightRef.current) {
      draggingNormalLightRef.current = false
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId)
      }
    }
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
            <div className="flex items-center gap-1">
              {/* 2×2 Seamless Texture Tiling Check */}
              <button
                type="button"
                onClick={() => {
                  setTile2x2((v) => {
                    const next = !v
                    if (next) {
                      setNormalLitOn(false)
                      setCompareOn(false)
                    }
                    return next
                  })
                }}
                title="2×2 Seamless Texture Tiling Check (T)"
                className={cn(
                  'inline-flex h-7 items-center gap-1 rounded-lg border px-2 font-mono text-[10.5px] font-medium transition-colors',
                  tile2x2
                    ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <Grid2x2 className="size-3" />
                <span className="hidden lg:inline">2×2</span>
              </button>

              {/* Interactive Tangent Normal-Map / Height-to-Normal Relighting Preview */}
              <button
                type="button"
                onClick={() => {
                  setNormalLitOn((v) => {
                    const next = !v
                    if (next) {
                      setTile2x2(false)
                      setChannel('rgb')
                      setMonitorOverlay('off')
                    }
                    return next
                  })
                }}
                title="Interactive Normal-Map Lit Preview (N · drag to move directional light)"
                className={cn(
                  'inline-flex h-7 items-center gap-1 rounded-lg border px-2 font-mono text-[10.5px] font-medium transition-colors',
                  normalLitOn
                    ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <Sun className="size-3" />
                <span className="hidden lg:inline">Lit</span>
              </button>

              {/* Pro Exposure / Focus Monitor Overlay (False Color / Zebra 95% / Focus Peaking) */}
              <div className="relative">
                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === 'monitor' ? null : 'monitor'))}
                  title="Monitor Overlay: False Color IRE / Zebra 95% / Focus Peaking (M)"
                  className={cn(
                    'inline-flex h-7 items-center gap-1 rounded-lg border px-2 font-mono text-[10.5px] font-medium transition-colors',
                    monitorOverlay !== 'off'
                      ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <Focus className="size-3" />
                  <span>{MONITOR_OVERLAY_DESCRIPTORS.find((d) => d.id === monitorOverlay)?.shortLabel}</span>
                </button>
                {openMenu === 'monitor' ? (
                  <div className="absolute top-8 right-0 z-30 min-w-[186px] rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 shadow-xl">
                    {MONITOR_OVERLAY_DESCRIPTORS.map((desc) => (
                      <button
                        key={desc.id}
                        type="button"
                        onClick={() => {
                          setMonitorOverlay(desc.id)
                          if (desc.id !== 'off') setChannel('rgb')
                          setOpenMenu(null)
                        }}
                        className={cn(
                          'flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-[11.5px] transition-colors',
                          monitorOverlay === desc.id
                            ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
                            : 'text-[var(--fg)] hover:bg-[var(--bg)]/70',
                        )}
                      >
                        <span>{desc.label}</span>
                        {monitorOverlay === desc.id ? <Check className="size-3" /> : null}
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>

              {/* Live 32-Bit Darkroom + LUT Preview Toggle */}
              {filePath ? (
                <>
                  <button
                    type="button"
                    onClick={() => setShowDarkroom((v) => !v)}
                    title="Live 32-bit Rust Darkroom & LUT Preview (G)"
                    className={cn(
                      'inline-flex h-7 items-center gap-1 rounded-lg border px-2 text-[11px] font-medium transition-colors',
                      showDarkroom || darkroomModified
                        ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                        : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    {gradingBusy ? (
                      <Loader2 className="size-3 animate-spin" />
                    ) : (
                      <Sparkles className="size-3" />
                    )}
                    <span className="hidden sm:inline">Grade</span>
                  </button>
                  {darkroomModified ? (
                    <button
                      type="button"
                      onClick={() => setBypassGrade((v) => !v)}
                      title="Toggle LUT / Grade Bypass (\)"
                      className={cn(
                        'inline-flex h-7 items-center rounded-lg border px-1.5 font-mono text-[10px] font-medium transition-colors',
                        bypassGrade
                          ? 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]'
                          : 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]',
                      )}
                    >
                      {bypassGrade ? 'Orig' : 'LUT'}
                    </button>
                  ) : null}
                </>
              ) : null}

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
                          if (ch.id !== 'rgb') setMonitorOverlay('off')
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
              eyedropperOn || normalLitOn ? 'cursor-crosshair' : 'cursor-grab active:cursor-grabbing',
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
                src={effectiveDisplaySrc}
                alt={title}
                crossOrigin="anonymous"
                draggable={false}
                onLoad={handleImageLoad}
                onError={() => setImgError(true)}
                style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                className={cn(
                  'block max-h-[76vh] max-w-full rounded-lg border border-[var(--border)]/70 object-contain shadow-md',
                  (channel !== 'rgb' ||
                    monitorOverlay !== 'off' ||
                    tile2x2 ||
                    normalLitOn ||
                    useInteractiveSvgDom) &&
                    'pointer-events-none invisible',
                )}
              />

              {/* 2×2 Seamless Texture Tiling Check Stage */}
              {tile2x2 && !isSvg ? (
                <div className="pointer-events-none absolute inset-0 grid grid-cols-2 grid-rows-2 overflow-hidden rounded-lg border border-[var(--border)]/70 shadow-md">
                  {[0, 1, 2, 3].map((idx) => (
                    <img
                      key={idx}
                      src={effectiveDisplaySrc}
                      alt={`${title} tile ${idx + 1}`}
                      draggable={false}
                      style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                      className="h-full w-full object-fill"
                    />
                  ))}
                  {showTileSeams ? (
                    <>
                      <div className="pointer-events-none absolute top-0 bottom-0 left-1/2 w-px -translate-x-1/2 border-l border-dashed border-[var(--accent)]/60" />
                      <div className="pointer-events-none absolute right-0 left-0 top-1/2 h-px -translate-y-1/2 border-t border-dashed border-[var(--accent)]/60" />
                    </>
                  ) : null}
                </div>
              ) : null}

              {/* Interactive Normal-Map / Height-to-Normal Lit Preview Canvas */}
              {normalLitOn && !isSvg ? (
                <canvas
                  ref={normalLitCanvasRef}
                  style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                  className="pointer-events-none absolute inset-0 h-full w-full rounded-lg border border-[var(--border)]/70 object-contain shadow-md"
                />
              ) : null}

              {/* Isolated channel canvas overlay (R / G / B / Luma) */}
              {channel !== 'rgb' && !isSvg ? (
                <canvas
                  ref={channelCanvasRef}
                  style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                  className="pointer-events-none absolute inset-0 h-full w-full rounded-lg border border-[var(--border)]/70 object-contain shadow-md"
                />
              ) : null}

              {/* Pro Studio Monitor Overlay (False Color IRE / Zebra 95% / Focus Peaking) */}
              {monitorOverlay !== 'off' && !isSvg ? (
                <canvas
                  ref={monitorCanvasRef}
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
                  {darkroomModified && gradedPreviewUrl && !bypassGrade ? (
                    <img
                      src={src}
                      alt={`${title} original`}
                      draggable={false}
                      style={{ imageRendering: pixelated ? 'pixelated' : 'auto' }}
                      className="h-full w-full object-contain"
                    />
                  ) : activeCompareCandidate ? (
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
                  {darkroomModified && gradedPreviewUrl && !bypassGrade
                    ? 'Before · Original'
                    : activeCompareCandidate
                      ? `Before · ${activeCompareCandidate.title}`
                      : isSvg
                        ? 'Wireframe'
                        : 'Luma'}
                </div>
                <div className="pointer-events-none absolute top-2.5 right-2.5 z-10 rounded-md border border-[var(--border)] bg-[var(--bg)]/85 px-2 py-0.5 font-mono text-[10px] text-[var(--accent)] backdrop-blur-md">
                  {darkroomModified && gradedPreviewUrl && !bypassGrade
                    ? 'After · 32f Grade'
                    : `After · ${title}`}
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

            {/* Floating 2×2 Seamless Tile Controls Pill */}
            {tile2x2 && !isSvg ? (
              <div
                onPointerDown={(e) => e.stopPropagation()}
                className="absolute top-3 left-1/2 z-20 flex -translate-x-1/2 items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/92 px-3 py-1 font-mono text-[10px] text-[var(--fg)] shadow-lg backdrop-blur-md"
              >
                <span className="text-[var(--accent)]">2×2 Tile</span>
                <button
                  type="button"
                  onClick={() => setShowTileSeams((v) => !v)}
                  className={cn(
                    'rounded-full border px-2 py-0.5 text-[9.5px] transition-colors',
                    showTileSeams
                      ? 'border-[var(--accent)]/60 bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                  )}
                >
                  Seam Guides {showTileSeams ? 'On' : 'Off'}
                </button>
              </div>
            ) : null}

            {/* Floating Interactive Normal-Map Lit Controls + Light Reticle */}
            {normalLitOn && !isSvg ? (
              <>
                <div
                  style={{
                    left: `${50 + (normalLit.lightX / 1.35) * 44}%`,
                    top: `${50 + (normalLit.lightY / 1.35) * 44}%`,
                  }}
                  className="pointer-events-none absolute z-20 size-5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-[var(--accent)] bg-[var(--accent)]/25 shadow-[0_0_12px_var(--accent)]"
                />
                <div
                  onPointerDown={(e) => e.stopPropagation()}
                  className="absolute top-3 left-1/2 z-20 flex -translate-x-1/2 flex-wrap items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/94 px-2.5 py-1 font-mono text-[10px] text-[var(--fg)] shadow-xl backdrop-blur-md"
                >
                  <button
                    type="button"
                    onClick={() =>
                      setNormalLit((p) => ({
                        ...p,
                        source: p.source === 'normal_map' ? 'height_map' : 'normal_map',
                      }))
                    }
                    className="rounded-md border border-[var(--accent)]/50 bg-[var(--accent)]/15 px-1.5 py-0.5 text-[var(--accent)]"
                    title="Switch between direct Tangent Normal Map and Height-to-Normal Scharr derivation"
                  >
                    {normalLit.source === 'normal_map' ? 'Normal' : 'Height→Nrm'}
                  </button>
                  <button
                    type="button"
                    onClick={() => setNormalLit((p) => ({ ...p, directxY: !p.directxY }))}
                    className="rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--muted)] hover:text-[var(--fg)]"
                    title="Toggle OpenGL (Y+) vs DirectX (Y-) green channel convention"
                  >
                    {normalLit.directxY ? 'DX Y-' : 'GL Y+'}
                  </button>
                  <label className="inline-flex items-center gap-1 text-[var(--muted)]">
                    <span>Rough</span>
                    <input
                      type="range"
                      min={0.08}
                      max={0.9}
                      step={0.02}
                      value={normalLit.roughness}
                      onChange={(e) =>
                        setNormalLit((p) => ({ ...p, roughness: Number(e.target.value) }))
                      }
                      className="w-16 accent-[var(--accent)]"
                    />
                  </label>
                  <button
                    type="button"
                    onClick={() => setNormalLit({ ...DEFAULT_NORMAL_LIT_SETTINGS })}
                    className="text-[var(--muted)] hover:text-[var(--fg)]"
                    title="Reset light direction & roughness"
                  >
                    Reset
                  </button>
                </div>
              </>
            ) : null}

            {/* Copied Color Toast */}
            {copiedToken ? (
              <div className="pointer-events-none absolute top-3 left-1/2 z-30 -translate-x-1/2 rounded-lg border border-[var(--accent)]/60 bg-[var(--surface)]/95 px-2.5 py-1 font-mono text-[11px] text-[var(--fg)] shadow-lg backdrop-blur-md">
                Copied <span className="text-[var(--accent)]">{copiedToken.length > 28 ? 'SVG' : copiedToken}</span>
              </div>
            ) : null}
          </div>
        )}

        {/* Collapsible Live 32-Bit Darkroom & LUT Preview Drawer */}
        {!isSvg && showDarkroom && filePath ? (
          <div className="z-20 flex w-[238px] shrink-0 flex-col border-l border-[var(--border)] bg-[var(--surface)]/95">
            <div className="flex items-center justify-between border-b border-[var(--border)] px-3 py-2">
              <div className="flex items-center gap-1.5 font-mono text-[10px] font-semibold tracking-wider text-[var(--muted)] uppercase">
                <Sparkles className="size-3 text-[var(--accent)]" />
                <span>32f Darkroom</span>
              </div>
              <button
                type="button"
                onClick={() => {
                  setDarkroomParams(DEFAULT_LIVE_DARKROOM_PARAMS)
                  setBypassGrade(false)
                  setGradeStatus(null)
                }}
                title="Reset all darkroom controls"
                className="font-mono text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
              >
                Reset
              </button>
            </div>

            <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-2.5">
              {/* Declarative LUT / Color Grade Preset Selector */}
              <div className="space-y-1">
                <div className="flex items-center justify-between font-mono text-[10px] text-[var(--muted)] uppercase">
                  <span>LUT Preset</span>
                  {darkroomParams.preset ? (
                    <button
                      type="button"
                      onClick={() => setBypassGrade((v) => !v)}
                      className="text-[var(--accent)] hover:underline"
                    >
                      {bypassGrade ? 'Show LUT' : 'Bypass'}
                    </button>
                  ) : null}
                </div>
                <select
                  value={darkroomParams.preset}
                  onChange={(e) =>
                    setDarkroomParams((p) => ({ ...p, preset: e.target.value }))
                  }
                  className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
                >
                  <option value="">None (Neutral)</option>
                  {presets.map((pr) => (
                    <option key={pr.id} value={pr.id}>
                      {pr.label}
                    </option>
                  ))}
                </select>
                {darkroomParams.preset ? (
                  <div className="pt-0.5">
                    <div className="flex items-center justify-between font-mono text-[9.5px] text-[var(--muted)]">
                      <span>Strength</span>
                      <span>{Math.round(darkroomParams.lut_strength * 100)}%</span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={1.5}
                      step={0.05}
                      value={darkroomParams.lut_strength}
                      onChange={(e) =>
                        setDarkroomParams((p) => ({ ...p, lut_strength: Number(e.target.value) }))
                      }
                      className="w-full accent-[var(--accent)]"
                    />
                  </div>
                ) : null}
              </div>

              {/* Declarative 32-bit Linear Sliders */}
              <div className="space-y-2">
                {LIVE_DARKROOM_SLIDERS.map((s) => {
                  const val = darkroomParams[s.key]
                  return (
                    <div key={s.key} className="space-y-0.5">
                      <div className="flex items-center justify-between font-mono text-[10px]">
                        <span className="text-[var(--muted)]">{s.label}</span>
                        <span className={cn(Math.abs(val) > 1e-3 ? 'text-[var(--accent)]' : 'text-[var(--fg)]')}>
                          {s.format(val)}
                        </span>
                      </div>
                      <input
                        type="range"
                        min={s.min}
                        max={s.max}
                        step={s.step}
                        value={val}
                        onDoubleClick={() => setDarkroomParams((p) => ({ ...p, [s.key]: 0 }))}
                        onChange={(e) =>
                          setDarkroomParams((p) => ({ ...p, [s.key]: Number(e.target.value) }))
                        }
                        className="w-full accent-[var(--accent)]"
                      />
                    </div>
                  )
                })}
              </div>

              {/* Quick Zero-ML Darkroom Toggles */}
              <div className="flex items-center gap-1.5 pt-1">
                <button
                  type="button"
                  onClick={() => setDarkroomParams((p) => ({ ...p, auto_levels: !p.auto_levels }))}
                  className={cn(
                    'flex-1 rounded-lg border px-2 py-1 text-[10.5px] font-medium transition-colors',
                    darkroomParams.auto_levels
                      ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  Auto Levels
                </button>
                <button
                  type="button"
                  onClick={() => setDarkroomParams((p) => ({ ...p, remove_bg: !p.remove_bg }))}
                  className={cn(
                    'flex-1 rounded-lg border px-2 py-1 text-[10.5px] font-medium transition-colors',
                    darkroomParams.remove_bg
                      ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  Cutout
                </button>
              </div>
            </div>

            {/* Save to Vault Footer */}
            <div className="space-y-1.5 border-t border-[var(--border)] p-2.5">
              <div className="flex items-center justify-between gap-1.5 pb-0.5">
                <span className="font-mono text-[9.5px] text-[var(--muted)]">Bit Depth</span>
                <button
                  type="button"
                  onClick={() =>
                    setDarkroomParams((p) => ({ ...p, bit_depth: p.bit_depth === 16 ? 8 : 16 }))
                  }
                  className={cn(
                    'rounded border px-1.5 py-0.5 font-mono text-[9.5px] transition-colors',
                    darkroomParams.bit_depth === 16
                      ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                  )}
                >
                  {darkroomParams.bit_depth}-bit PNG
                </button>
              </div>
              {gradeStatus ? (
                <div className="truncate font-mono text-[9.5px] text-[var(--muted)]">{gradeStatus}</div>
              ) : null}
              <div className="grid grid-cols-2 gap-1.5">
                <button
                  type="button"
                  disabled={!darkroomModified || savingGrade}
                  onClick={() => void handleSaveGradedPhoto()}
                  className={cn(
                    'inline-flex items-center justify-center gap-1 rounded-lg px-2 py-1.5 text-[10.5px] font-medium transition-opacity',
                    darkroomModified
                      ? 'bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
                      : 'cursor-not-allowed border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] opacity-50',
                  )}
                >
                  {savingGrade ? <Loader2 className="size-3 animate-spin" /> : <Download className="size-3" />}
                  <span>{savingGrade ? 'Saving…' : 'Save PNG'}</span>
                </button>
                <button
                  type="button"
                  disabled={savingProject}
                  onClick={() => void handleSaveDarkroomProject()}
                  title="Save non-destructive darkroom stack as editable .zstudio.json project"
                  className="inline-flex items-center justify-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5 text-[10.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)] disabled:opacity-50"
                >
                  {savingProject ? <Loader2 className="size-3 animate-spin" /> : <Sparkles className="size-3" />}
                  <span>.zstudio.json</span>
                </button>
              </div>
              <button
                type="button"
                disabled={extractingPbr}
                onClick={() => void handleExtractPbrTo3D()}
                title="1-Click Photo-to-PBR: delight, make seamless, derive Normal/Roughness/AO & open 3D Material Ball"
                className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--accent)] disabled:opacity-50"
              >
                {extractingPbr ? <Loader2 className="size-3 animate-spin" /> : <Box className="size-3" />}
                <span>{extractingPbr ? 'Extracting PBR…' : 'Extract PBR → 3D Ball'}</span>
              </button>
            </div>
          </div>
        ) : null}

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
              Wheel zoom · I pick · H scopes · C split{isSvg ? ' · W wire · L layers' : ' · T tile · N lit · M monitor · G grade'}
            </span>
          )}
        </div>
      </div>
    </div>
  )
}
