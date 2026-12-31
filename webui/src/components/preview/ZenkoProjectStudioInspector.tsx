/**
 * Interactive WebUI Authoring Studio for `.zstudio.json` projects (Photo Darkroom,
 * 3D Material Studio, Multi-Scene Motion Timeline & Keyframes, NLE Clips, and Canvas Nodes).
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens with zero hardcoded colors or regexes.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Code,
  Download,
  Eye,
  Film,
  Layers,
  Loader2,
  Palette,
  Play,
  Plus,
  Redo2,
  Save,
  Sliders,
  Sparkles,
  Trash2,
  Undo2,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { ZSTUDIO_API } from '@/lib/zcraft-links'
import {
  DEFAULT_LIVE_DARKROOM_PARAMS,
  LIVE_DARKROOM_SLIDERS,
  buildPhotoOpsFromDarkroom,
  parseDarkroomFromPhotoOps,
  type LiveDarkroomParams,
  type ZStudioPresetDescriptor,
} from './image/types'
import { ZenkoModel3DViewer } from './ZenkoModel3DViewer'
import type { MaterialStudioCatalog } from './model3d/types'

interface ProjectInspectSummary {
  name: string
  kind: 'canvas' | 'motion' | 'photo' | 'nle' | 'material'
  revision: number
  theme?: string | null
  title?: string | null
  width?: number | null
  height?: number | null
  fps?: number | null
  scene_count: number
  node_ids: string[]
  photo_op_count?: number | null
  source_path?: string | null
  undo_depth: number
  redo_depth: number
}

interface KeyframeStopData {
  t: number
  value: number
  easing?: string
}

interface MotionTrackData {
  target_id: string
  property: string
  from?: number
  to?: number
  start_sec?: number
  end_sec?: number
  easing?: string
  keyframes?: KeyframeStopData[]
}

interface MotionSceneData {
  duration_sec?: number
  entrance?: string
  transition_in?: string
  transition_sec?: number
  tracks?: MotionTrackData[]
  captions?: Array<{ text: string; start_sec: number; end_sec: number }>
}

interface NleClipData {
  path: string
  label?: string | null
  in_sec?: number | null
  out_sec?: number | null
  speed?: number
  transition?: string
  transition_sec?: number
}

interface MaterialSpecData {
  title?: string | null
  theme?: string | null
  preset?: string | null
  photo_path?: string | null
  primitive?: string | null
  seed?: number
  uv_scale?: number
  normal_scale?: number
  roughness_scale?: number
  metallic_scale?: number
  pack_preset?: string | null
  bit_depth_16?: boolean
  size?: number | null
  submesh_overrides?: Array<Record<string, unknown>>
}

interface LoadedProjectResponse {
  ok: boolean
  path: string
  hub_path?: string
  summary: ProjectInspectSummary
  file: {
    schema_version: number
    name: string
    revision: number
    project: {
      kind: 'canvas' | 'motion' | 'photo' | 'nle' | 'material'
      spec: Record<string, unknown>
    }
    undo_depth: number
    redo_depth: number
  }
}

const MOTION_PROPERTIES: readonly string[] = [
  'opacity',
  'x',
  'y',
  'scale',
  'rotation_deg',
  'progress',
]

const MOTION_EASINGS: readonly string[] = [
  'ease_out',
  'ease_in_out',
  'linear',
  'ease_in',
  'spring',
  'bounce',
]

const TRANSITION_KINDS: readonly string[] = [
  'cut',
  'crossfade',
  'fade_black',
  'wipe_left',
  'wipe_up',
  'slide_left',
  'iris',
]

const RENDER_FORMATS_BY_KIND: Readonly<Record<string, readonly { id: string; label: string }[]>> = {
  canvas: [
    { id: 'png', label: 'PNG' },
    { id: 'svg', label: 'SVG' },
    { id: 'webp', label: 'WebP' },
    { id: 'pdf', label: 'PDF' },
  ],
  photo: [
    { id: 'png', label: 'PNG' },
  ],
  material: [
    { id: 'glb', label: 'GLB + Maps' },
  ],
  motion: [
    { id: 'mp4', label: 'MP4 Video' },
    { id: 'webm', label: 'WebM' },
    { id: 'gif', label: 'GIF' },
  ],
  nle: [
    { id: 'mp4', label: 'MP4 Video' },
    { id: 'otio', label: 'OTIO' },
    { id: 'edl', label: 'EDL' },
    { id: 'fcpxml', label: 'FCPXML' },
  ],
}

export function ZenkoProjectStudioInspector({
  filePath,
  title,
  onOpenResultPath,
  onOpenFullscreenBrowser,
}: {
  filePath: string
  title: string
  onOpenResultPath?: (hubPath: string) => void
  onOpenFullscreenBrowser?: () => void
}) {
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [data, setData] = useState<LoadedProjectResponse | null>(null)
  const [showSource, setShowSource] = useState(false)
  const [busy, setBusy] = useState(false)
  const [rendering, setRendering] = useState(false)
  const [renderFormat, setRenderFormat] = useState('png')
  const [statusMsg, setStatusMsg] = useState<string | null>(null)
  const [lastExportPath, setLastExportPath] = useState<string | null>(null)

  // Live preview blob URL (PNG for canvas/photo/motion, GLB for material)
  const [previewUrl, setPreviewUrl] = useState<string | null>(null)
  const previewUrlRef = useRef<string | null>(null)
  const [previewBusy, setPreviewBusy] = useState(false)

  // Photo darkroom editor state
  const [photoParams, setPhotoParams] = useState<LiveDarkroomParams>(DEFAULT_LIVE_DARKROOM_PARAMS)
  const [lutPresets, setLutPresets] = useState<ZStudioPresetDescriptor[]>([])

  // Material editor state
  const [matCatalog, setMatCatalog] = useState<MaterialStudioCatalog | null>(null)
  const [matDraft, setMatDraft] = useState<MaterialSpecData>({})

  // Motion editor state
  const [motionTimeSec, setMotionTimeSec] = useState(0)
  const [motionDurationSec, setMotionDurationSec] = useState(3)
  const [selectedSceneIdx, setSelectedSceneIdx] = useState(0)
  const [selectedTrackIdx, setSelectedTrackIdx] = useState(0)

  // Canvas node editor state
  const [canvasTitle, setCanvasTitle] = useState('')
  const [canvasTheme, setCanvasTheme] = useState('')
  const [selectedNodeId, setSelectedNodeId] = useState('')
  const [nodeTextDraft, setNodeTextDraft] = useState('')
  const [nodeColorDraft, setNodeColorDraft] = useState('')
  const [nodeOpacityDraft, setNodeOpacityDraft] = useState('1')

  const revokePreviewUrl = useCallback(() => {
    if (previewUrlRef.current) {
      URL.revokeObjectURL(previewUrlRef.current)
      previewUrlRef.current = null
    }
    setPreviewUrl(null)
  }, [])

  useEffect(() => revokePreviewUrl, [revokePreviewUrl])

  const hydrateDraftsFromLoaded = useCallback((loaded: LoadedProjectResponse) => {
    const { kind, spec } = loaded.file.project
    const fmts = RENDER_FORMATS_BY_KIND[kind] ?? RENDER_FORMATS_BY_KIND.canvas
    setRenderFormat(fmts[0]?.id ?? 'png')

    if (kind === 'photo') {
      const ops = Array.isArray(spec.ops) ? (spec.ops as Record<string, unknown>[]) : []
      setPhotoParams(parseDarkroomFromPhotoOps(ops, Boolean(spec.bit_depth_16)))
    } else if (kind === 'material') {
      setMatDraft(spec as MaterialSpecData)
    } else if (kind === 'motion') {
      const scenes = Array.isArray(spec.scenes) ? (spec.scenes as MotionSceneData[]) : []
      const total = scenes.reduce((acc, s) => acc + (Number(s.duration_sec) || 3), 0)
      setMotionDurationSec(Math.max(0.5, total))
      setSelectedSceneIdx((prev) => Math.min(prev, Math.max(0, scenes.length - 1)))
    } else if (kind === 'canvas') {
      setCanvasTitle(typeof spec.title === 'string' ? spec.title : '')
      setCanvasTheme(typeof spec.theme === 'string' ? spec.theme : '')
      if (loaded.summary.node_ids.length > 0) {
        setSelectedNodeId((prev) =>
          prev && loaded.summary.node_ids.includes(prev) ? prev : loaded.summary.node_ids[0],
        )
      }
    }
  }, [])

  const loadProject = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const resp = await fetch(`${ZSTUDIO_API.projectGet}?path=${encodeURIComponent(filePath)}`)
      const json = (await resp.json().catch(() => null)) as (LoadedProjectResponse & { error?: string }) | null
      if (!resp.ok || !json?.ok) {
        setError(json?.error || `Failed to load project (HTTP ${resp.status})`)
        return
      }
      setData(json)
      hydrateDraftsFromLoaded(json)
    } catch {
      setError('Failed to reach ZStudio Project API')
    } finally {
      setLoading(false)
    }
  }, [filePath, hydrateDraftsFromLoaded])

  useEffect(() => {
    void loadProject()
  }, [loadProject])

  // Lazy-fetch catalogs for Photo LUTs / Material Presets
  useEffect(() => {
    const kind = data?.file.project.kind
    if (kind === 'photo' && lutPresets.length === 0) {
      void fetch(ZSTUDIO_API.presets)
        .then((r) => (r.ok ? r.json() : null))
        .then((d: { presets?: ZStudioPresetDescriptor[] } | null) => {
          if (d?.presets) setLutPresets(d.presets)
        })
        .catch(() => {})
    }
    if (kind === 'material' && !matCatalog) {
      void fetch(ZSTUDIO_API.materialPresets)
        .then((r) => (r.ok ? r.json() : null))
        .then((d: MaterialStudioCatalog | null) => {
          if (d && Array.isArray(d.presets)) setMatCatalog(d)
        })
        .catch(() => {})
    }
  }, [data?.file.project.kind, lutPresets.length, matCatalog])

  // Build active live preview payload reflecting in-flight edits before save
  const livePreviewPayload = useMemo(() => {
    if (!data) return null
    const { kind, spec } = data.file.project
    if (kind === 'photo') {
      return {
        kind: 'photo',
        spec: {
          ...spec,
          bit_depth_16: photoParams.bit_depth === 16,
          ops: buildPhotoOpsFromDarkroom(photoParams),
        },
      }
    }
    if (kind === 'material') {
      return {
        kind: 'material',
        spec: {
          ...spec,
          ...matDraft,
        },
      }
    }
    return data.file.project
  }, [data, photoParams, matDraft])

  // Debounced live preview fetcher (`POST /api/zstudio/project/preview`)
  useEffect(() => {
    if (!livePreviewPayload || showSource) return
    if (livePreviewPayload.kind === 'nle') return
    const controller = new AbortController()
    const timer = window.setTimeout(() => {
      setPreviewBusy(true)
      void fetch(ZSTUDIO_API.projectPreview, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          payload: livePreviewPayload,
          time_sec: livePreviewPayload.kind === 'motion' ? motionTimeSec : undefined,
        }),
        signal: controller.signal,
      })
        .then(async (resp) => {
          if (!resp.ok) return null
          const durHdr = resp.headers.get('x-zstudio-duration-sec')
          if (durHdr) {
            const parsedDur = Number.parseFloat(durHdr)
            if (Number.isFinite(parsedDur) && parsedDur > 0) setMotionDurationSec(parsedDur)
          }
          return resp.blob()
        })
        .then((blob) => {
          if (!blob || controller.signal.aborted) return
          const next = URL.createObjectURL(blob)
          if (previewUrlRef.current) URL.revokeObjectURL(previewUrlRef.current)
          previewUrlRef.current = next
          setPreviewUrl(next)
        })
        .catch(() => {})
        .finally(() => {
          if (!controller.signal.aborted) setPreviewBusy(false)
        })
    }, 180)
    return () => {
      window.clearTimeout(timer)
      controller.abort()
    }
  }, [livePreviewPayload, motionTimeSec, showSource])

  const commitPatches = useCallback(
    async (patches: Record<string, unknown>[], okMessage: string) => {
      if (busy || patches.length === 0) return
      setBusy(true)
      setStatusMsg(null)
      try {
        const resp = await fetch(ZSTUDIO_API.projectSave, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ path: filePath, patches }),
        })
        const json = (await resp.json().catch(() => null)) as (LoadedProjectResponse & { error?: string }) | null
        if (!resp.ok || !json?.ok) {
          setStatusMsg(json?.error || 'Patch failed')
          return
        }
        setData(json)
        hydrateDraftsFromLoaded(json)
        setStatusMsg(okMessage)
      } catch {
        setStatusMsg('Network error saving project')
      } finally {
        setBusy(false)
      }
    },
    [busy, filePath, hydrateDraftsFromLoaded],
  )

  const handleHistory = useCallback(
    async (op: 'undo' | 'redo') => {
      if (busy) return
      setBusy(true)
      setStatusMsg(null)
      try {
        const resp = await fetch(ZSTUDIO_API.projectHistory, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ path: filePath, op }),
        })
        const json = (await resp.json().catch(() => null)) as (LoadedProjectResponse & { error?: string }) | null
        if (!resp.ok || !json?.ok) {
          setStatusMsg(json?.error || `${op} failed`)
          return
        }
        setData(json)
        hydrateDraftsFromLoaded(json)
        setStatusMsg(op === 'undo' ? `Undid → rev #${json.file.revision}` : `Redid → rev #${json.file.revision}`)
      } catch {
        setStatusMsg(`Failed to ${op}`)
      } finally {
        setBusy(false)
      }
    },
    [busy, filePath, hydrateDraftsFromLoaded],
  )

  const handleRenderExport = useCallback(async () => {
    if (rendering) return
    setRendering(true)
    setStatusMsg(null)
    setLastExportPath(null)
    try {
      const resp = await fetch(ZSTUDIO_API.projectRender, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ path: filePath, format: renderFormat }),
      })
      const json = (await resp.json().catch(() => null)) as {
        ok?: boolean
        hub_path?: string
        filename?: string
        error?: string
      } | null
      if (!resp.ok || !json?.ok || !json.hub_path) {
        setStatusMsg(json?.error || 'Export failed')
        return
      }
      setLastExportPath(json.hub_path)
      setStatusMsg(`Exported ${json.filename || json.hub_path}`)
    } catch {
      setStatusMsg('Export failed')
    } finally {
      setRendering(false)
    }
  }, [filePath, renderFormat, rendering])

  if (loading) {
    return (
      <div className="flex h-full items-center justify-center gap-2 bg-[var(--bg)] text-xs text-[var(--muted)]">
        <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
        <span>Loading ZStudio project…</span>
      </div>
    )
  }

  if (error || !data) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 bg-[var(--bg)] p-6 text-center">
        <Layers className="size-6 text-[var(--muted)]" />
        <p className="text-xs font-medium text-[var(--fg)]">Could not open ZStudio Project</p>
        <p className="max-w-xs text-[11px] text-[var(--muted)]">{error || 'Invalid .zstudio.json file'}</p>
      </div>
    )
  }

  const kind = data.file.project.kind
  const spec = data.file.project.spec
  const renderFormats = RENDER_FORMATS_BY_KIND[kind] ?? RENDER_FORMATS_BY_KIND.canvas

  // Motion scene & track handles
  const motionScenes: MotionSceneData[] =
    kind === 'motion' && Array.isArray(spec.scenes) ? (spec.scenes as MotionSceneData[]) : []
  const activeScene = motionScenes[selectedSceneIdx]
  const activeTracks: MotionTrackData[] = Array.isArray(activeScene?.tracks) ? activeScene.tracks! : []
  const activeTrack = activeTracks[selectedTrackIdx]

  // NLE clips handle
  const nleClips: NleClipData[] =
    kind === 'nle' && Array.isArray(spec.clips) ? (spec.clips as NleClipData[]) : []

  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-[var(--bg)] text-[var(--fg)]">
      {/* Unified 60/30/10 Project Studio Header */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)]/92 px-3 py-1.5">
        <div className="flex min-w-0 items-center gap-2">
          <span className="inline-flex items-center gap-1 rounded-md border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-1.5 py-0.5 font-mono text-[10px] font-semibold uppercase text-[var(--accent)]">
            <Sparkles className="size-2.5" />
            <span>{kind}</span>
          </span>
          <span className="truncate text-[12px] font-semibold">{data.file.name || title}</span>
          <span className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
            rev #{data.file.revision}
          </span>
          {previewBusy && <Loader2 className="size-3 animate-spin text-[var(--accent)]" />}
        </div>

        <div className="flex flex-wrap items-center gap-1">
          <button
            type="button"
            disabled={busy || data.file.undo_depth === 0}
            onClick={() => void handleHistory('undo')}
            title={`Undo (${data.file.undo_depth} available)`}
            className="inline-flex h-6 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 disabled:opacity-40"
          >
            <Undo2 className="size-3" />
            <span>{data.file.undo_depth}</span>
          </button>
          <button
            type="button"
            disabled={busy || data.file.redo_depth === 0}
            onClick={() => void handleHistory('redo')}
            title={`Redo (${data.file.redo_depth} available)`}
            className="inline-flex h-6 items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50 disabled:opacity-40"
          >
            <Redo2 className="size-3" />
            <span>{data.file.redo_depth}</span>
          </button>

          <button
            type="button"
            onClick={() => setShowSource((v) => !v)}
            title={showSource ? 'Back to visual studio' : 'Inspect raw .zstudio.json'}
            className={cn(
              'inline-flex h-6 items-center gap-1 rounded-md border px-2 text-[10.5px] font-medium transition-colors',
              showSource
                ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {showSource ? <Eye className="size-3" /> : <Code className="size-3" />}
            <span>{showSource ? 'Studio' : 'JSON'}</span>
          </button>

          {renderFormats.length > 1 && (
            <select
              value={renderFormat}
              onChange={(e) => setRenderFormat(e.target.value)}
              className="h-6 rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 font-mono text-[10px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
            >
              {renderFormats.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label}
                </option>
              ))}
            </select>
          )}

          <button
            type="button"
            disabled={rendering}
            onClick={() => void handleRenderExport()}
            className="inline-flex h-6 items-center gap-1 rounded-md bg-[var(--accent)] px-2 text-[10.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            {rendering ? <Loader2 className="size-3 animate-spin" /> : <Download className="size-3" />}
            <span>{rendering ? 'Rendering…' : 'Render'}</span>
          </button>
        </div>
      </div>

      {/* Status Toast Strip */}
      {statusMsg && (
        <div className="flex shrink-0 items-center justify-between border-b border-[var(--border)] bg-[var(--surface)]/60 px-3 py-1 font-mono text-[10.5px] text-[var(--muted)]">
          <span className="truncate">{statusMsg}</span>
          {lastExportPath && onOpenResultPath && (
            <button
              type="button"
              onClick={() => onOpenResultPath(lastExportPath)}
              className="shrink-0 font-semibold text-[var(--accent)] hover:underline"
            >
              Open Export
            </button>
          )}
        </div>
      )}

      {/* Main Studio Body */}
      {showSource ? (
        <div className="min-h-0 flex-1 overflow-auto p-3">
          <pre className="rounded-lg border border-[var(--border)] bg-[var(--surface)]/60 p-3 font-mono text-[11px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]">
            {JSON.stringify(data.file, null, 2)}
          </pre>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* Left / Center Live Stage */}
          <div className="relative flex min-h-[220px] flex-1 flex-col items-center justify-center overflow-hidden bg-[var(--bg)]">
            {kind === 'material' ? (
              previewUrl ? (
                <ZenkoModel3DViewer
                  key={previewUrl}
                  src={previewUrl}
                  ext="glb"
                  title={matDraft.title || data.file.name}
                  onOpenResultPath={onOpenResultPath}
                  onOpenFullscreenBrowser={onOpenFullscreenBrowser}
                />
              ) : (
                <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                  <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                  <span>Cooking PBR material…</span>
                </div>
              )
            ) : kind === 'nle' ? (
              <div className="flex h-full w-full flex-col overflow-auto p-4">
                <div className="mb-3 flex items-center justify-between">
                  <div className="flex items-center gap-1.5 text-xs font-semibold">
                    <Film className="size-4 text-[var(--accent)]" />
                    <span>Multitrack NLE Timeline ({nleClips.length} clips)</span>
                  </div>
                </div>
                <div className="space-y-2">
                  {nleClips.map((clip, idx) => (
                    <div
                      key={`${clip.path}-${idx}`}
                      className="rounded-lg border border-[var(--border)] bg-[var(--surface)]/75 p-2.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-mono text-[11px] font-medium">
                          #{idx + 1} · {clip.label || clip.path}
                        </span>
                        <button
                          type="button"
                          disabled={busy || nleClips.length <= 1}
                          onClick={() =>
                            void commitPatches(
                              [{ op: 'nle_edit', edit: { op: 'ripple_delete', clip_idx: idx } }],
                              `Removed clip #${idx + 1}`,
                            )
                          }
                          className="rounded p-1 text-[var(--muted)] hover:text-[var(--accent)] disabled:opacity-30"
                          title="Ripple delete clip"
                        >
                          <Trash2 className="size-3.5" />
                        </button>
                      </div>
                      <div className="mt-2 grid grid-cols-3 gap-2 font-mono text-[10px]">
                        <label className="space-y-0.5">
                          <span className="text-[var(--muted)]">In (s)</span>
                          <input
                            type="number"
                            step={0.1}
                            min={0}
                            defaultValue={clip.in_sec ?? 0}
                            onBlur={(e) => {
                              const v = Number(e.target.value)
                              if (Number.isFinite(v)) {
                                void commitPatches(
                                  [{ op: 'nle_edit', edit: { op: 'trim_in', clip_idx: idx, in_sec: v } }],
                                  `Trimmed clip #${idx + 1} in=${v}s`,
                                )
                              }
                            }}
                            className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--fg)]"
                          />
                        </label>
                        <label className="space-y-0.5">
                          <span className="text-[var(--muted)]">Speed ×</span>
                          <input
                            type="number"
                            step={0.25}
                            min={0.25}
                            max={4}
                            defaultValue={clip.speed ?? 1}
                            onBlur={(e) => {
                              const v = Number(e.target.value)
                              if (Number.isFinite(v)) {
                                void commitPatches(
                                  [{ op: 'nle_edit', edit: { op: 'speed_ramp', clip_idx: idx, speed: v } }],
                                  `Set clip #${idx + 1} speed=${v}×`,
                                )
                              }
                            }}
                            className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--fg)]"
                          />
                        </label>
                        <label className="space-y-0.5">
                          <span className="text-[var(--muted)]">Transition</span>
                          <select
                            defaultValue={clip.transition || 'cut'}
                            onChange={(e) =>
                              void commitPatches(
                                [
                                  {
                                    op: 'nle_edit',
                                    edit: {
                                      op: 'set_transition',
                                      clip_idx: idx,
                                      transition: e.target.value,
                                      transition_sec: clip.transition_sec ?? 0.5,
                                    },
                                  },
                                ],
                                `Set clip #${idx + 1} transition=${e.target.value}`,
                              )
                            }
                            className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-0.5 text-[var(--fg)]"
                          >
                            {TRANSITION_KINDS.map((tr) => (
                              <option key={tr} value={tr}>
                                {tr}
                              </option>
                            ))}
                          </select>
                        </label>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <>
                <div className="flex min-h-0 flex-1 w-full items-center justify-center p-3">
                  {previewUrl ? (
                    <img
                      src={previewUrl}
                      alt={data.file.name}
                      className="max-h-full max-w-full rounded-lg border border-[var(--border)] object-contain shadow-lg"
                    />
                  ) : (
                    <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                      <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                      <span>Rendering live preview…</span>
                    </div>
                  )}
                </div>
                {kind === 'motion' && (
                  <div className="flex w-full shrink-0 items-center gap-2 border-t border-[var(--border)] bg-[var(--surface)]/85 px-3 py-1.5">
                    <Play className="size-3.5 text-[var(--accent)]" />
                    <input
                      type="range"
                      min={0}
                      max={motionDurationSec}
                      step={0.05}
                      value={Math.min(motionTimeSec, motionDurationSec)}
                      onChange={(e) => setMotionTimeSec(Number(e.target.value))}
                      className="h-1 flex-1 cursor-pointer accent-[var(--accent)]"
                    />
                    <span className="font-mono text-[10px] text-[var(--muted)] tabular-nums">
                      {motionTimeSec.toFixed(2)}s / {motionDurationSec.toFixed(2)}s
                    </span>
                  </div>
                )}
              </>
            )}
          </div>

          {/* Right Authoring Controls Panel */}
          {kind !== 'nle' && (
            <div className="flex w-full shrink-0 flex-col border-t border-[var(--border)] bg-[var(--surface)]/92 md:w-64 md:border-t-0 md:border-l">
              <div className="flex items-center gap-1.5 border-b border-[var(--border)] px-3 py-2 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
                {kind === 'material' ? (
                  <Palette className="size-3 text-[var(--accent)]" />
                ) : (
                  <Sliders className="size-3 text-[var(--accent)]" />
                )}
                <span>{kind} Inspector</span>
              </div>

              <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-3">
                {/* PHOTO DARKROOM CONTROLS */}
                {kind === 'photo' && (
                  <>
                    <div>
                      <div className="mb-1 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                        LUT Preset
                      </div>
                      <select
                        value={photoParams.preset}
                        onChange={(e) => setPhotoParams((p) => ({ ...p, preset: e.target.value }))}
                        className="w-full rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
                      >
                        <option value="">None (Neutral)</option>
                        {lutPresets.map((pr) => (
                          <option key={pr.id} value={pr.id}>
                            {pr.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    {LIVE_DARKROOM_SLIDERS.map((s) => {
                      const val = photoParams[s.key]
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
                            onDoubleClick={() => setPhotoParams((p) => ({ ...p, [s.key]: 0 }))}
                            onChange={(e) =>
                              setPhotoParams((p) => ({ ...p, [s.key]: Number(e.target.value) }))
                            }
                            className="h-1 w-full cursor-pointer accent-[var(--accent)]"
                          />
                        </div>
                      )
                    })}
                    <div className="flex gap-1.5">
                      <button
                        type="button"
                        onClick={() => setPhotoParams((p) => ({ ...p, auto_levels: !p.auto_levels }))}
                        className={cn(
                          'flex-1 rounded-md border py-1 text-[10px] font-medium',
                          photoParams.auto_levels
                            ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                            : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                        )}
                      >
                        Auto Levels
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          setPhotoParams((p) => ({ ...p, bit_depth: p.bit_depth === 16 ? 8 : 16 }))
                        }
                        className={cn(
                          'flex-1 rounded-md border py-1 font-mono text-[10px]',
                          photoParams.bit_depth === 16
                            ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                            : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                        )}
                      >
                        {photoParams.bit_depth}-bit
                      </button>
                    </div>
                  </>
                )}

                {/* 3D MATERIAL STUDIO CONTROLS */}
                {kind === 'material' && (
                  <>
                    <div>
                      <div className="mb-1 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                        Preset
                      </div>
                      <select
                        value={matDraft.preset || ''}
                        onChange={(e) => setMatDraft((d) => ({ ...d, preset: e.target.value }))}
                        className="w-full rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                      >
                        {(matCatalog?.presets ?? []).map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <div className="mb-1 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                        Primitive
                      </div>
                      <select
                        value={matDraft.primitive || 'material_ball'}
                        onChange={(e) => setMatDraft((d) => ({ ...d, primitive: e.target.value }))}
                        className="w-full rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                      >
                        {(matCatalog?.primitives ?? []).map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    {(
                      [
                        ['uv_scale', 'UV Scale', 0.5, 6, 0.25, 1.5],
                        ['normal_scale', 'Normal Strength', 0, 3, 0.1, 1],
                        ['roughness_scale', 'Roughness Mult', 0.2, 2, 0.05, 1],
                        ['metallic_scale', 'Metallic Mult', 0, 2, 0.05, 1],
                      ] as const
                    ).map(([k, label, min, max, step, def]) => {
                      const val = Number(matDraft[k] ?? def)
                      return (
                        <div key={k}>
                          <div className="flex items-center justify-between font-mono text-[10px]">
                            <span className="text-[var(--muted)]">{label}</span>
                            <span className="text-[var(--fg)]">{val.toFixed(2)}</span>
                          </div>
                          <input
                            type="range"
                            min={min}
                            max={max}
                            step={step}
                            value={val}
                            onChange={(e) => setMatDraft((d) => ({ ...d, [k]: Number(e.target.value) }))}
                            className="h-1 w-full cursor-pointer accent-[var(--accent)]"
                          />
                        </div>
                      )
                    })}
                  </>
                )}

                {/* MOTION SCENES + KEYFRAME TRACKS EDITOR */}
                {kind === 'motion' && activeScene && (
                  <>
                    <div>
                      <div className="mb-1 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                        Scene ({selectedSceneIdx + 1}/{motionScenes.length})
                      </div>
                      <div className="flex flex-wrap gap-1">
                        {motionScenes.map((_, i) => (
                          <button
                            key={i}
                            type="button"
                            onClick={() => {
                              setSelectedSceneIdx(i)
                              setSelectedTrackIdx(0)
                            }}
                            className={cn(
                              'rounded border px-2 py-0.5 font-mono text-[10px]',
                              selectedSceneIdx === i
                                ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--accent)]'
                                : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                            )}
                          >
                            S{i + 1}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="grid grid-cols-2 gap-1.5 font-mono text-[10px]">
                      <label className="space-y-0.5">
                        <span className="text-[var(--muted)]">Duration (s)</span>
                        <input
                          type="number"
                          step={0.25}
                          min={0.25}
                          max={30}
                          key={`dur-${selectedSceneIdx}-${data.file.revision}`}
                          defaultValue={activeScene.duration_sec ?? 3}
                          onBlur={(e) => {
                            const v = Number(e.target.value)
                            if (Number.isFinite(v) && v >= 0.25) {
                              void commitPatches(
                                [{ op: 'update_scene', scene_idx: selectedSceneIdx, duration_sec: v }],
                                `Updated scene ${selectedSceneIdx + 1} duration`,
                              )
                            }
                          }}
                          className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-1 text-[var(--fg)]"
                        />
                      </label>
                      <label className="space-y-0.5">
                        <span className="text-[var(--muted)]">Transition</span>
                        <select
                          key={`tr-${selectedSceneIdx}-${data.file.revision}`}
                          defaultValue={activeScene.transition_in || 'crossfade'}
                          onChange={(e) =>
                            void commitPatches(
                              [
                                {
                                  op: 'update_scene',
                                  scene_idx: selectedSceneIdx,
                                  transition_in: e.target.value,
                                },
                              ],
                              `Updated transition`,
                            )
                          }
                          className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-1 text-[var(--fg)]"
                        >
                          {TRANSITION_KINDS.map((t) => (
                            <option key={t} value={t}>
                              {t}
                            </option>
                          ))}
                        </select>
                      </label>
                    </div>

                    {/* Animation Tracks & Keyframes */}
                    <div className="border-t border-[var(--border)] pt-2">
                      <div className="mb-1.5 flex items-center justify-between">
                        <span className="font-mono text-[9.5px] uppercase text-[var(--muted)]">
                          Tracks ({activeTracks.length})
                        </span>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => {
                            const firstId = data.summary.node_ids[0] || 'title'
                            void commitPatches(
                              [
                                {
                                  op: 'add_track',
                                  scene_idx: selectedSceneIdx,
                                  track: {
                                    target_id: firstId,
                                    property: 'opacity',
                                    from: 0,
                                    to: 1,
                                    start_sec: 0,
                                    end_sec: 0.8,
                                    easing: 'ease_out',
                                  },
                                },
                              ],
                              `Added track on ${firstId}`,
                            )
                          }}
                          className="inline-flex items-center gap-0.5 font-mono text-[9.5px] text-[var(--accent)] hover:underline"
                        >
                          <Plus className="size-2.5" />
                          <span>Add</span>
                        </button>
                      </div>

                      <div className="space-y-1">
                        {activeTracks.map((tr, idx) => (
                          <div
                            key={`${tr.target_id}-${tr.property}-${idx}`}
                            className={cn(
                              'flex items-center justify-between rounded border px-2 py-1 text-[10.5px]',
                              selectedTrackIdx === idx
                                ? 'border-[var(--accent)] bg-[var(--accent)]/12 text-[var(--fg)]'
                                : 'border-[var(--border)] bg-[var(--bg)]/60 text-[var(--muted)]',
                            )}
                          >
                            <button
                              type="button"
                              onClick={() => setSelectedTrackIdx(idx)}
                              className="min-w-0 flex-1 truncate text-left font-mono"
                            >
                              {tr.target_id}.{tr.property}
                            </button>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() =>
                                void commitPatches(
                                  [
                                    {
                                      op: 'remove_track_at',
                                      scene_idx: selectedSceneIdx,
                                      track_idx: idx,
                                    },
                                  ],
                                  `Removed track #${idx + 1}`,
                                )
                              }
                              className="ml-1 text-[var(--muted)] hover:text-[var(--accent)]"
                              title="Remove track"
                            >
                              <Trash2 className="size-3" />
                            </button>
                          </div>
                        ))}
                      </div>

                      {activeTrack && (
                        <div className="mt-2 space-y-1.5 rounded-md border border-[var(--border)] bg-[var(--bg)]/55 p-2 font-mono text-[10px]">
                          <div className="grid grid-cols-2 gap-1.5">
                            <select
                              key={`tprop-${selectedSceneIdx}-${selectedTrackIdx}-${data.file.revision}`}
                              defaultValue={activeTrack.property}
                              onChange={(e) =>
                                void commitPatches(
                                  [
                                    {
                                      op: 'replace_track',
                                      scene_idx: selectedSceneIdx,
                                      track_idx: selectedTrackIdx,
                                      track: { ...activeTrack, property: e.target.value },
                                    },
                                  ],
                                  `Updated track property`,
                                )
                              }
                              className="rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-0.5 text-[var(--fg)]"
                            >
                              {MOTION_PROPERTIES.map((p) => (
                                <option key={p} value={p}>
                                  {p}
                                </option>
                              ))}
                            </select>
                            <select
                              key={`tease-${selectedSceneIdx}-${selectedTrackIdx}-${data.file.revision}`}
                              defaultValue={activeTrack.easing || 'ease_out'}
                              onChange={(e) =>
                                void commitPatches(
                                  [
                                    {
                                      op: 'replace_track',
                                      scene_idx: selectedSceneIdx,
                                      track_idx: selectedTrackIdx,
                                      track: { ...activeTrack, easing: e.target.value },
                                    },
                                  ],
                                  `Updated track easing`,
                                )
                              }
                              className="rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-0.5 text-[var(--fg)]"
                            >
                              {MOTION_EASINGS.map((es) => (
                                <option key={es} value={es}>
                                  {es}
                                </option>
                              ))}
                            </select>
                          </div>
                          <div className="grid grid-cols-2 gap-1.5">
                            <label className="space-y-0.5">
                              <span className="text-[var(--muted)]">From</span>
                              <input
                                type="number"
                                step={0.1}
                                key={`tfrom-${selectedSceneIdx}-${selectedTrackIdx}-${data.file.revision}`}
                                defaultValue={activeTrack.from ?? 0}
                                onBlur={(e) => {
                                  const v = Number(e.target.value)
                                  if (Number.isFinite(v)) {
                                    void commitPatches(
                                      [
                                        {
                                          op: 'replace_track',
                                          scene_idx: selectedSceneIdx,
                                          track_idx: selectedTrackIdx,
                                          track: { ...activeTrack, from: v },
                                        },
                                      ],
                                      `Updated track from=${v}`,
                                    )
                                  }
                                }}
                                className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--fg)]"
                              />
                            </label>
                            <label className="space-y-0.5">
                              <span className="text-[var(--muted)]">To</span>
                              <input
                                type="number"
                                step={0.1}
                                key={`tto-${selectedSceneIdx}-${selectedTrackIdx}-${data.file.revision}`}
                                defaultValue={activeTrack.to ?? 1}
                                onBlur={(e) => {
                                  const v = Number(e.target.value)
                                  if (Number.isFinite(v)) {
                                    void commitPatches(
                                      [
                                        {
                                          op: 'replace_track',
                                          scene_idx: selectedSceneIdx,
                                          track_idx: selectedTrackIdx,
                                          track: { ...activeTrack, to: v },
                                        },
                                      ],
                                      `Updated track to=${v}`,
                                    )
                                  }
                                }}
                                className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 text-[var(--fg)]"
                              />
                            </label>
                          </div>
                        </div>
                      )}
                    </div>
                  </>
                )}

                {/* CANVAS NODE & METADATA CONTROLS */}
                {kind === 'canvas' && (
                  <>
                    <label className="block space-y-1 font-mono text-[10px]">
                      <span className="text-[var(--muted)]">Title</span>
                      <input
                        type="text"
                        value={canvasTitle}
                        onChange={(e) => setCanvasTitle(e.target.value)}
                        className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                      />
                    </label>
                    <label className="block space-y-1 font-mono text-[10px]">
                      <span className="text-[var(--muted)]">Theme</span>
                      <input
                        type="text"
                        value={canvasTheme}
                        onChange={(e) => setCanvasTheme(e.target.value)}
                        placeholder="obsidian_vermilion"
                        className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                      />
                    </label>
                    {data.summary.node_ids.length > 0 && (
                      <div className="space-y-1.5 border-t border-[var(--border)] pt-2 font-mono text-[10px]">
                        <span className="text-[var(--muted)]">Patch Named Node</span>
                        <select
                          value={selectedNodeId}
                          onChange={(e) => setSelectedNodeId(e.target.value)}
                          className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                        >
                          {data.summary.node_ids.map((id) => (
                            <option key={id} value={id}>
                              #{id}
                            </option>
                          ))}
                        </select>
                        <input
                          type="text"
                          value={nodeTextDraft}
                          onChange={(e) => setNodeTextDraft(e.target.value)}
                          placeholder="New text (optional)"
                          className="w-full rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)]"
                        />
                        <div className="grid grid-cols-2 gap-1.5">
                          <input
                            type="text"
                            value={nodeColorDraft}
                            onChange={(e) => setNodeColorDraft(e.target.value)}
                            placeholder="#ea5829"
                            className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[10.5px] text-[var(--fg)]"
                          />
                          <input
                            type="number"
                            min={0}
                            max={1}
                            step={0.1}
                            value={nodeOpacityDraft}
                            onChange={(e) => setNodeOpacityDraft(e.target.value)}
                            className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[10.5px] text-[var(--fg)]"
                          />
                        </div>
                      </div>
                    )}
                  </>
                )}
              </div>

              {/* Save Back to .zstudio.json Footer */}
              {(kind === 'photo' || kind === 'material' || kind === 'canvas') && (
                <div className="border-t border-[var(--border)] p-2.5">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      if (kind === 'photo') {
                        const ops = buildPhotoOpsFromDarkroom(photoParams)
                        const patches: Record<string, unknown>[] = [
                          {
                            op: 'set_photo_source',
                            source_path: String(spec.source_path || ''),
                            bit_depth_16: photoParams.bit_depth === 16,
                          },
                          { op: 'clear_photo_ops' },
                          ...ops.map((photo_op) => ({ op: 'add_photo_op', photo_op })),
                        ]
                        void commitPatches(patches, 'Saved darkroom edits to .zstudio.json')
                      } else if (kind === 'material') {
                        void commitPatches(
                          [{ op: 'set_material_spec', spec: { ...spec, ...matDraft } }],
                          'Saved material settings to .zstudio.json',
                        )
                      } else if (kind === 'canvas') {
                        const patches: Record<string, unknown>[] = []
                        if (canvasTitle.trim()) patches.push({ op: 'set_title', title: canvasTitle.trim() })
                        if (canvasTheme.trim()) patches.push({ op: 'set_theme', theme: canvasTheme.trim() })
                        if (selectedNodeId && (nodeTextDraft.trim() || nodeColorDraft.trim())) {
                          const nodePatch: Record<string, unknown> = {
                            op: 'set_node',
                            target_id: selectedNodeId,
                          }
                          if (nodeTextDraft.trim()) nodePatch.text = nodeTextDraft.trim()
                          if (nodeColorDraft.trim()) nodePatch.color = nodeColorDraft.trim()
                          const opNum = Number(nodeOpacityDraft)
                          if (Number.isFinite(opNum) && opNum >= 0 && opNum <= 1) {
                            nodePatch.opacity = opNum
                          }
                          patches.push(nodePatch)
                        }
                        if (patches.length > 0) {
                          void commitPatches(patches, 'Saved canvas patches to .zstudio.json')
                        }
                      }
                    }}
                    className="inline-flex w-full items-center justify-center gap-1.5 rounded-md bg-[var(--accent)] px-2.5 py-1.5 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
                  >
                    {busy ? <Loader2 className="size-3 animate-spin" /> : <Save className="size-3" />}
                    <span>{busy ? 'Saving…' : 'Save .zstudio.json'}</span>
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  )
}
