/**
 * Dedicated Zero-Chrome Full-Screen Preview Stage designed to open directly inside
 * standalone **ZBrowser** (`/?zenko_preview=fullscreen&kind=...&path=...&title=...&ext=...`).
 * Inherits Zenko's active 60/30/10 theme via `/api/bootstrap?lite=1` without loading Chat/Graph/Sidebar overhead.
 */
import { useCallback, useEffect, useState } from 'react'
import {
  Code,
  Download,
  Eye,
  Globe,
  Loader2,
  Maximize2,
  Shrink,
  Table2,
} from 'lucide-react'
import { applyUiCustomization, normalizeUiCustomization } from '@/lib/api'
import type { UiProfile } from '@/lib/types'
import {
  MAX_RAW_PREVIEW_BYTES,
  PREVIEW_MAX_PAGE,
  ZCRAFT_PREVIEWABLE_EXTS,
  baseNameFromPath,
  buildZCraftDownloadUrl,
  buildZCraftInlineMediaUrl,
  buildZCraftInspectUrl,
  buildZCraftPreviewUrl,
  extFromPath,
  getPreviewDpiForExt,
} from '@/lib/zcraft-links'
import { ZCraftFileIcon, getZCraftFormatDescriptor } from '@/components/chat/ZCraftFileIcon'
import { ZenkoModel3DViewer } from '@/components/preview/ZenkoModel3DViewer'
import { ZenkoImageSvgInspector } from '@/components/preview/ZenkoImageSvgInspector'
import { ZenkoVideoStudioInspector } from '@/components/preview/ZenkoVideoStudioInspector'
import { ZenkoAudioStudioInspector } from '@/components/preview/ZenkoAudioStudioInspector'
import { ZenkoProjectStudioInspector } from '@/components/preview/ZenkoProjectStudioInspector'
import {
  classifyFilePreviewKind,
  normalizeSafeWebsiteUrl,
  type GlobalPreviewKind,
} from '@/components/preview/types'
import { Markdown } from '@/components/ui/chatcn/markdown'
import { cn } from '@/lib/utils'

interface FullscreenInspectSnapshot {
  page_count?: number
  markdown?: string
  is_binary?: boolean
  binary_label?: string
  bytes?: number
  blend_info?: {
    version?: string | null
    total_blocks?: number
    counts?: {
      objects?: number
      meshes?: number
      materials?: number
      images?: number
      actions?: number
    }
    companion_3d_path?: string | null
  } | null
  sheets?: Array<{ name: string }>
  active_sheet?: string | null
  range_slice?: {
    headers?: string[]
    rows?: string[][]
  } | null
}

function parseFullscreenParams(): {
  kind: GlobalPreviewKind
  path: string
  url: string
  title: string
  ext: string
  demo?: 'torus_knot'
} {
  const sp = new URLSearchParams(window.location.search)
  const path = (sp.get('path') || '').trim()
  const url = (sp.get('url') || '').trim()
  const demoRaw = (sp.get('demo') || '').trim()
  const demo = demoRaw === 'torus_knot' ? 'torus_knot' : undefined
  const ext = (sp.get('ext') || (path ? extFromPath(path) : demo ? 'glb' : 'web')).toLowerCase()
  const rawKind = (sp.get('kind') || '').trim() as GlobalPreviewKind
  const kind: GlobalPreviewKind =
    rawKind &&
    ([
      'document',
      'sheet',
      'markdown',
      'code',
      'image',
      'video',
      'audio',
      'model3d',
      'zstudio_project',
      'website',
    ] as const).includes(rawKind as never)
      ? rawKind
      : url
        ? 'website'
        : demo
          ? 'model3d'
          : classifyFilePreviewKind(ext, path)
  const title =
    (sp.get('title') || '').trim() ||
    (path ? baseNameFromPath(path) : '') ||
    (demo ? 'Studio-Sculpt.glb' : url || 'Zenko Preview')

  return { kind, path, url, title, ext, demo }
}

export function FullscreenPreviewStage() {
  const [params] = useState(parseFullscreenParams)
  const [isNativeFullscreen, setIsNativeFullscreen] = useState(false)
  const [viewMode, setViewMode] = useState<'preview' | 'source'>('preview')
  const [inspectData, setInspectData] = useState<FullscreenInspectSnapshot | null>(null)
  const [activeSheet, setActiveSheet] = useState<string | null>(null)
  const [rawText, setRawText] = useState('')
  const [loading, setLoading] = useState(false)

  // Hydrate Zenko's active 60/30/10 theme immediately
  useEffect(() => {
    document.title = `${params.title} · ZBrowser`
    void fetch('/api/bootstrap?lite=1')
      .then((r) => (r.ok ? r.json() : null))
      .then((data: { active_profile?: UiProfile } | null) => {
        if (data?.active_profile?.config) {
          applyUiCustomization(normalizeUiCustomization(data.active_profile.config))
        }
      })
      .catch(() => {})
  }, [params.title])

  // Redirect website previews cleanly to the real page inside ZBrowser
  useEffect(() => {
    if (params.kind !== 'website') return
    const safe = normalizeSafeWebsiteUrl(params.url)
    if (safe) {
      window.location.replace(safe)
    }
  }, [params.kind, params.url])

  // Track native OS fullscreen state + `F` shortcut
  const toggleNativeFullscreen = useCallback(() => {
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => {})
    } else if (typeof document.documentElement.requestFullscreen === 'function') {
      void document.documentElement.requestFullscreen().catch(() => {})
    }
  }, [])

  useEffect(() => {
    const syncFs = () => setIsNativeFullscreen(Boolean(document.fullscreenElement))
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName
      if (tag === 'INPUT' || tag === 'TEXTAREA') return
      if ((e.key === 'f' || e.key === 'F') && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault()
        toggleNativeFullscreen()
      }
    }
    document.addEventListener('fullscreenchange', syncFs)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      document.removeEventListener('fullscreenchange', syncFs)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [toggleNativeFullscreen])

  // Load inspect/text payload for document, sheet, markdown, or code
  useEffect(() => {
    if (!params.path) return
    if (params.kind === 'document' || params.kind === 'sheet') {
      setLoading(true)
      const controller = new AbortController()
      void fetch(buildZCraftInspectUrl(params.path), { signal: controller.signal })
        .then((r) => (r.ok ? r.json() : null))
        .then((data: FullscreenInspectSnapshot | null) => {
          if (data) {
            setInspectData(data)
            if (data.active_sheet) setActiveSheet(data.active_sheet)
            if (data.markdown) setRawText(data.markdown)
          }
        })
        .catch(() => {})
        .finally(() => setLoading(false))
      return () => controller.abort()
    }
    if (params.kind === 'markdown' || params.kind === 'code') {
      setLoading(true)
      const controller = new AbortController()
      void fetch(buildZCraftDownloadUrl(params.path), { signal: controller.signal })
        .then((r) => (r.ok ? r.text() : ''))
        .then((txt) => setRawText(txt.slice(0, MAX_RAW_PREVIEW_BYTES)))
        .catch(() => {})
        .finally(() => setLoading(false))
      return () => controller.abort()
    }
  }, [params.kind, params.path])

  const handleSelectSheet = async (sheetName: string) => {
    setActiveSheet(sheetName)
    if (!params.path) return
    setLoading(true)
    try {
      const r = await fetch(buildZCraftInspectUrl(params.path, { sheet: sheetName, rangeOnly: true }))
      if (r.ok) {
        const data = (await r.json()) as FullscreenInspectSnapshot
        setInspectData((prev) => ({
          ...(prev ?? {}),
          active_sheet: data.active_sheet ?? sheetName,
          range_slice: data.range_slice ?? prev?.range_slice,
        }))
      }
    } finally {
      setLoading(false)
    }
  }

  const desc = getZCraftFormatDescriptor(params.ext)
  const downloadUrl = params.path ? buildZCraftDownloadUrl(params.path) : ''
  const mediaUrl = params.path ? buildZCraftInlineMediaUrl(params.path) : ''
  const canRaster = Boolean(params.path && ZCRAFT_PREVIEWABLE_EXTS.has(params.ext))
  const totalPages = Math.min(PREVIEW_MAX_PAGE, Math.max(1, inspectData?.page_count ?? 1))
  const showSourceToggle =
    params.kind === 'document' || params.kind === 'markdown' || params.kind === 'code'

  return (
    <div
      data-slot="zenko-fullscreen-preview-stage"
      className="flex h-screen w-screen flex-col overflow-hidden bg-[var(--bg)] text-[var(--fg)]"
    >
      {/* Minimal 60/30/10 Fullscreen Top Chrome */}
      <header className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-[var(--border)] bg-[var(--surface)]/92 px-4">
        <div className="flex min-w-0 items-center gap-2.5">
          <ZCraftFileIcon ext={params.ext} size="sm" className="!size-6 shrink-0" />
          <span className="truncate text-[13px] font-semibold text-[var(--fg)]">{params.title}</span>
          <span className="hidden rounded-md border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] sm:inline-flex">
            {desc.label}
          </span>
          <span className="hidden items-center gap-1 rounded-md border border-[var(--accent)]/35 bg-[var(--accent)]/10 px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent)] md:inline-flex">
            <Globe className="size-2.5" />
            <span>ZBrowser</span>
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          {showSourceToggle ? (
            <div className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/80 p-0.5">
              <button
                type="button"
                onClick={() => setViewMode('preview')}
                className={cn(
                  'inline-flex h-6 items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-colors',
                  viewMode === 'preview'
                    ? 'bg-[var(--surface)] text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <Eye className="size-3" />
                <span>Preview</span>
              </button>
              <button
                type="button"
                onClick={() => setViewMode('source')}
                className={cn(
                  'inline-flex h-6 items-center gap-1 rounded-md px-2 text-[11px] font-medium transition-colors',
                  viewMode === 'source'
                    ? 'bg-[var(--surface)] text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <Code className="size-3" />
                <span>Source</span>
              </button>
            </div>
          ) : null}

          {downloadUrl ? (
            <a
              href={downloadUrl}
              download={params.title}
              className="inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
            >
              <Download className="size-3.5 text-[var(--muted)]" />
              <span>Download</span>
            </a>
          ) : null}

          <button
            type="button"
            onClick={toggleNativeFullscreen}
            title={isNativeFullscreen ? 'Exit Full Screen (F)' : 'Enter Full Screen (F)'}
            className="inline-flex h-7 items-center gap-1.5 rounded-lg bg-[var(--accent)] px-2.5 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
          >
            {isNativeFullscreen ? <Shrink className="size-3.5" /> : <Maximize2 className="size-3.5" />}
            <span>{isNativeFullscreen ? 'Exit' : 'Full Screen'}</span>
          </button>
        </div>
      </header>

      {/* Main 100% Full-Screen Stage */}
      <main className="min-h-0 flex-1 overflow-auto bg-[var(--bg)]">
        {params.kind === 'zstudio_project' ? (
          params.path ? (
            <ZenkoProjectStudioInspector filePath={params.path} title={params.title} />
          ) : (
            <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
              ZStudio project path unavailable.
            </div>
          )
        ) : params.kind === 'model3d' ? (
          <ZenkoModel3DViewer
            src={mediaUrl || undefined}
            ext={params.ext}
            title={params.title}
            demoPreset={params.demo}
          />
        ) : params.kind === 'video' ? (
          mediaUrl ? (
            <ZenkoVideoStudioInspector
              src={mediaUrl}
              title={params.title}
              filePath={params.path || undefined}
            />
          ) : (
            <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
              Video source unavailable.
            </div>
          )
        ) : params.kind === 'audio' ? (
          mediaUrl ? (
            <ZenkoAudioStudioInspector src={mediaUrl} title={params.title} ext={params.ext} />
          ) : (
            <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
              Audio source unavailable.
            </div>
          )
        ) : params.kind === 'image' ? (
          mediaUrl ? (
            <ZenkoImageSvgInspector
              src={mediaUrl}
              ext={params.ext}
              title={params.title}
              filePath={params.path || undefined}
            />
          ) : (
            <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
              Image source unavailable.
            </div>
          )
        ) : viewMode === 'source' ? (
          <div className="mx-auto w-full max-w-5xl p-6">
            {loading && !rawText ? (
              <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                <span>Loading source…</span>
              </div>
            ) : (
              <pre className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/65 p-5 font-mono text-[12.5px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]">
                {rawText || 'Source unavailable.'}
              </pre>
            )}
          </div>
        ) : params.kind === 'sheet' ? (
          <div className="flex h-full flex-col">
            {inspectData?.sheets && inspectData.sheets.length > 1 ? (
              <div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b border-[var(--border)] bg-[var(--surface)]/60 px-4 py-2">
                {inspectData.sheets.map((sh) => {
                  const selected = (activeSheet || inspectData.active_sheet) === sh.name
                  return (
                    <button
                      key={sh.name}
                      type="button"
                      onClick={() => void handleSelectSheet(sh.name)}
                      className={cn(
                        'inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1 text-xs font-medium transition-colors',
                        selected
                          ? 'border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)]'
                          : 'text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      <Table2 className="size-3.5 text-[var(--accent)]" />
                      <span>{sh.name}</span>
                    </button>
                  )
                })}
              </div>
            ) : null}
            <div className="min-h-0 flex-1 overflow-auto p-5">
              {loading && !inspectData ? (
                <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                  <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                  <span>Loading spreadsheet…</span>
                </div>
              ) : inspectData?.range_slice?.rows?.length ? (
                <div className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/35">
                  <table className="w-full border-collapse text-left font-mono text-[12px]">
                    {inspectData.range_slice.headers?.length ? (
                      <thead>
                        <tr className="border-b border-[var(--border)] bg-[var(--surface)]">
                          <th className="w-10 border-r border-[var(--border)] px-2.5 py-2 text-center text-[10.5px] text-[var(--muted)]">
                            #
                          </th>
                          {inspectData.range_slice.headers.map((col, i) => (
                            <th
                              key={`${col}-${i}`}
                              className="border-r border-[var(--border)]/70 px-3 py-2 font-semibold text-[var(--fg)] last:border-r-0"
                            >
                              {col}
                            </th>
                          ))}
                        </tr>
                      </thead>
                    ) : null}
                    <tbody>
                      {inspectData.range_slice.rows.map((row, rIdx) => (
                        <tr key={rIdx} className="border-b border-[var(--border)]/45 last:border-b-0">
                          <td className="border-r border-[var(--border)] bg-[var(--surface)]/45 px-2.5 py-1.5 text-center text-[10.5px] text-[var(--muted)]">
                            {rIdx + 1}
                          </td>
                          {row.map((cell, cIdx) => (
                            <td
                              key={cIdx}
                              className="border-r border-[var(--border)]/35 px-3 py-1.5 text-[var(--fg)] last:border-r-0"
                            >
                              {cell}
                            </td>
                          ))}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <div className="text-xs text-[var(--muted)]">No visible spreadsheet rows.</div>
              )}
            </div>
          </div>
        ) : params.kind === 'markdown' ? (
          <div className="mx-auto w-full max-w-4xl px-8 py-8">
            {loading && !rawText ? (
              <div className="flex items-center gap-2 text-xs text-[var(--muted)]">
                <Loader2 className="size-4 animate-spin text-[var(--accent)]" />
                <span>Loading Markdown…</span>
              </div>
            ) : (
              <Markdown>{rawText}</Markdown>
            )}
          </div>
        ) : params.kind === 'code' ? (
          params.ext === 'html' && rawText ? (
            <iframe
              title={params.title}
              srcDoc={rawText}
              sandbox="allow-scripts"
              className="h-full w-full border-0 bg-white"
            />
          ) : (
            <div className="mx-auto w-full max-w-5xl p-6">
              <pre className="overflow-x-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/65 p-5 font-mono text-[12.5px] leading-relaxed text-[var(--fg)]">
                {rawText || (loading ? 'Loading…' : 'Empty file.')}
              </pre>
            </div>
          )
        ) : inspectData?.blend_info?.companion_3d_path ? (
          <ZenkoModel3DViewer
            src={buildZCraftInlineMediaUrl(inspectData.blend_info.companion_3d_path)}
            ext={extFromPath(inspectData.blend_info.companion_3d_path)}
            title={params.title}
          />
        ) : inspectData?.is_binary ? (
          <div className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
            <ZCraftFileIcon ext={params.ext} iconStyle="theme_accent" size="md" />
            <div className="text-sm font-semibold text-[var(--fg)]">{params.title}</div>
            <div className="font-mono text-xs text-[var(--muted)]">
              {inspectData.binary_label || 'Binary File'}
              {inspectData.blend_info?.version ? ` · Blender ${inspectData.blend_info.version}` : ''}
              {inspectData.blend_info?.counts?.meshes
                ? ` · ${inspectData.blend_info.counts.meshes} meshes`
                : ''}
            </div>
          </div>
        ) : canRaster ? (
          <div className="mx-auto flex w-full max-w-5xl flex-col gap-5 px-6 py-6">
            {Array.from({ length: totalPages }, (_, idx) => idx + 1).map((pageNum) => (
              <div
                key={pageNum}
                className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]/40 shadow-md"
              >
                <img
                  src={buildZCraftPreviewUrl(params.path, pageNum, Math.max(120, getPreviewDpiForExt(params.ext)))}
                  alt={`${params.title} page ${pageNum}`}
                  loading={pageNum <= 4 ? 'eager' : 'lazy'}
                  className="block h-auto w-full object-contain"
                />
                <span className="pointer-events-none absolute right-3 bottom-3 rounded-md border border-[var(--border)] bg-[var(--bg)]/85 px-2 py-0.5 font-mono text-[11px] text-[var(--fg)] backdrop-blur-md">
                  {params.ext === 'pptx' ? 'Slide' : 'Page'} {pageNum} / {totalPages}
                </span>
              </div>
            ))}
          </div>
        ) : (
          <div className="flex h-full items-center justify-center text-xs text-[var(--muted)]">
            Preview unavailable for {params.title}.
          </div>
        )}
      </main>
    </div>
  )
}
