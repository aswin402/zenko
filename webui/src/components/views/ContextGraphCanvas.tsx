/**
 * Interactive Apache ECharts `zenko://` Context & Outcome Graph Canvas.
 * Strictly inherits live 60/30/10 CSS theme tokens (`readZenkoChartPalette()`),
 * sizes nodes by outcome utility + relation degree, and lets users click any node
 * to inspect its progressive L0/L1/L2 content directly inside MemoryView.
 */
import { useCallback, useEffect, useMemo, useState } from 'react'
import type { EChartsCoreOption } from 'echarts/core'
import { RefreshCw, Share2, X } from 'lucide-react'
import { api, escapeHtml } from '@/lib/api'
import type { ContextOutcomeRecord, ContextRelation } from '@/lib/types'
import { ZenkoChart, hexWithAlpha, readZenkoChartPalette } from '@/components/charts/ZenkoChart'

const GRAPH_ROOT_FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'memories', label: 'Memories' },
  { id: 'skills', label: 'Skills' },
  { id: 'workflows', label: 'Workflows' },
  { id: 'brain', label: 'Brain' },
  { id: 'research', label: 'Research' },
  { id: 'sessions', label: 'Sessions' },
  { id: 'host', label: 'Host' },
] as const

type GraphRootFilter = (typeof GRAPH_ROOT_FILTERS)[number]['id']

function uriRoot(uri: string): string {
  const rest = uri.startsWith('zenko://') ? uri.slice('zenko://'.length) : uri
  const slash = rest.indexOf('/')
  return (slash >= 0 ? rest.slice(0, slash) : rest).toLowerCase()
}

function shortNodeLabel(uri: string): string {
  const clean = uri.startsWith('zenko://') ? uri.slice('zenko://'.length) : uri
  if (clean.length <= 26) return clean
  const parts = clean.split('/')
  if (parts.length >= 2) {
    const tail = parts[parts.length - 1]
    return `${parts[0]}/${tail.length > 16 ? `${tail.slice(0, 14)}..` : tail}`
  }
  return `${clean.slice(0, 24)}..`
}

export function ContextGraphCanvas({
  activeUri,
  onSelectUri,
  onClose,
  toast,
}: {
  activeUri?: string | null
  onSelectUri: (uri: string) => void
  onClose?: () => void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [relations, setRelations] = useState<ContextRelation[]>([])
  const [outcomes, setOutcomes] = useState<ContextOutcomeRecord[]>([])
  const [rootFilter, setRootFilter] = useState<GraphRootFilter>('all')
  const [loading, setLoading] = useState(false)

  const refresh = useCallback(async () => {
    setLoading(true)
    try {
      const [relRes, outRes] = await Promise.all([
        api<{ relations: ContextRelation[] }>('/api/context/relations?limit=120'),
        api<{ outcomes: ContextOutcomeRecord[] }>('/api/context/outcomes?limit=60'),
      ])
      setRelations(relRes.relations ?? [])
      setOutcomes(outRes.outcomes ?? [])
    } catch (e: any) {
      toast(e?.message || 'Failed to load context graph', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const graphStats = useMemo(() => {
    const outcomeMap = new Map<string, ContextOutcomeRecord>()
    for (const o of outcomes) {
      outcomeMap.set(o.uri, o)
    }
    const filteredEdges = relations.filter((r) => {
      if (rootFilter === 'all') return true
      return uriRoot(r.from_uri) === rootFilter || uriRoot(r.to_uri) === rootFilter
    })

    const degreeMap = new Map<string, number>()
    for (const e of filteredEdges) {
      degreeMap.set(e.from_uri, (degreeMap.get(e.from_uri) ?? 0) + 1)
      degreeMap.set(e.to_uri, (degreeMap.get(e.to_uri) ?? 0) + 1)
    }
    for (const o of outcomes) {
      if (rootFilter === 'all' || uriRoot(o.uri) === rootFilter) {
        if (!degreeMap.has(o.uri)) {
          degreeMap.set(o.uri, 0)
        }
      }
    }

    const sortedUris = Array.from(degreeMap.entries())
      .sort((a, b) => {
        const scoreA = a[1] * 2 + (outcomeMap.get(a[0])?.utility_score ?? 1.0)
        const scoreB = b[1] * 2 + (outcomeMap.get(b[0])?.utility_score ?? 1.0)
        return scoreB - scoreA
      })
      .slice(0, 84)
      .map(([uri]) => uri)
    const allowedSet = new Set(sortedUris)
    const edges = filteredEdges.filter(
      (e) => allowedSet.has(e.from_uri) && allowedSet.has(e.to_uri),
    )

    return { uris: sortedUris, edges, outcomeMap, degreeMap }
  }, [relations, outcomes, rootFilter])

  const option = useMemo<EChartsCoreOption>(() => {
    const p = readZenkoChartPalette()
    const nodes = graphStats.uris.map((uri) => {
      const out = graphStats.outcomeMap.get(uri)
      const deg = graphStats.degreeMap.get(uri) ?? 0
      const util = out?.utility_score ?? 1.0
      const isFocused = Boolean(activeUri && uri === activeUri)
      const isAccentHighlight = isFocused || util >= 1.1 || (out && out.turns_with_friction >= 2 && util < 0.85)
      const symbolSize = Math.round(
        Math.min(40, Math.max(14, 12 + util * 8 + Math.min(deg * 2.5, 12))),
      )
      return {
        id: uri,
        name: shortNodeLabel(uri),
        value: util,
        symbolSize,
        uri,
        root: uriRoot(uri),
        recalls: out?.recalls ?? 0,
        succeeded: out?.turns_succeeded ?? 0,
        friction: out?.turns_with_friction ?? 0,
        degree: deg,
        itemStyle: {
          color: isFocused
            ? p.accent
            : isAccentHighlight
              ? hexWithAlpha(p.accent, 0.28)
              : p.card,
          borderColor: isAccentHighlight ? p.accent : p.border,
          borderWidth: isFocused ? 2.5 : isAccentHighlight ? 1.8 : 1.2,
        },
        label: {
          show: deg >= 1 || isFocused || graphStats.uris.length <= 24,
          color: isFocused ? p.fg : p.muted,
          fontFamily: p.fontMono,
          fontSize: 10,
          position: 'bottom' as const,
        },
      }
    })

    const links = graphStats.edges.map((e) => ({
      source: e.from_uri,
      target: e.to_uri,
      value: e.weight,
      kind: e.kind,
      reason: e.reason,
      lineStyle: {
        color: e.weight >= 1.2 ? hexWithAlpha(p.accent, 0.65) : hexWithAlpha(p.fg, 0.24),
        width: Math.max(1, Math.min(3, e.weight * 1.4)),
        curveness: 0.14,
      },
    }))

    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'item',
        backgroundColor: p.card,
        borderColor: p.border,
        borderWidth: 1,
        textStyle: {
          color: p.fg,
          fontFamily: p.fontMono,
          fontSize: 11,
        },
        formatter: (params: any) => {
          if (params?.dataType === 'edge' && params.data) {
            const d = params.data
            const reasonLine = d.reason ? `<br/><span style="color:${p.muted}">${escapeHtml(String(d.reason))}</span>` : ''
            return `<div><strong>${escapeHtml(String(d.kind))}</strong> (w=${Number(d.value ?? 1).toFixed(2)})<br/>${escapeHtml(String(d.source))} → ${escapeHtml(String(d.target))}${reasonLine}</div>`
          }
          if (params?.data?.uri) {
            const d = params.data
            return `<div><strong>${escapeHtml(String(d.uri))}</strong><br/>utility: ${Number(d.value ?? 1).toFixed(2)}x · links: ${Number(d.degree ?? 0)}<br/><span style="color:${p.muted}">recalls: ${Number(d.recalls ?? 0)} (${Number(d.succeeded ?? 0)} ok / ${Number(d.friction ?? 0)} fric) · click to inspect</span></div>`
          }
          return ''
        },
      },
      series: [
        {
          type: 'graph',
          layout: 'force',
          roam: true,
          draggable: true,
          edgeSymbol: ['none', 'arrow'],
          edgeSymbolSize: [4, 7],
          force: {
            repulsion: 185,
            edgeLength: [55, 130],
            gravity: 0.12,
          },
          emphasis: {
            focus: 'adjacency',
            lineStyle: {
              width: 2.5,
              color: p.accent,
            },
          },
          data: nodes,
          links,
        },
      ],
    }
  }, [graphStats, activeUri])

  const handleChartClick = useCallback(
    (params: Record<string, unknown>) => {
      if (params.dataType === 'node' && params.data && typeof params.data === 'object') {
        const uri = (params.data as { uri?: unknown }).uri
        if (typeof uri === 'string' && uri.trim().length > 0) {
          onSelectUri(uri)
        }
      }
    },
    [onSelectUri],
  )

  return (
    <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <Share2 size={13} className="text-[var(--accent)]" />
          <strong className="text-[12px] text-[var(--fg)]">
            Interactive `zenko://` Context &amp; Outcome Graph
          </strong>
          <span className="font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
            {graphStats.uris.length} nodes · {graphStats.edges.length} edges
          </span>
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {GRAPH_ROOT_FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => setRootFilter(f.id)}
              className={
                rootFilter === f.id
                  ? 'rounded border border-[var(--accent)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent)]'
                  : 'rounded border border-[var(--border)] bg-transparent px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]'
              }
            >
              {f.label}
            </button>
          ))}
          <button
            type="button"
            disabled={loading}
            onClick={() => void refresh()}
            className="z-btn z-btn-ghost z-btn-sm"
            title="Reload graph"
          >
            <RefreshCw size={11.5} className={loading ? 'animate-spin' : ''} />
          </button>
          {onClose && (
            <button
              type="button"
              onClick={onClose}
              className="z-btn z-btn-ghost z-btn-sm"
              title="Close graph"
            >
              <X size={11.5} />
            </button>
          )}
        </div>
      </div>

      {graphStats.uris.length === 0 ? (
        <p className="py-6 text-center text-[11.5px] text-[var(--muted)]">
          No cross-store links or outcome records in this filter yet. Links are minted automatically across turns, workflows, and `memory_tool(link)`.
        </p>
      ) : (
        <ZenkoChart
          option={option}
          height={310}
          onChartClick={handleChartClick}
          className="rounded border border-[var(--border)]/60 bg-[var(--surface)]/40"
        />
      )}

      <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10px] text-[var(--muted)]">
        <span>Drag or scroll to pan/zoom · Click any node to open L0/L1/L2 progressive inspector</span>
        <span>Node size = outcome utility + link degree · Highlight = focal / high-utility hub</span>
      </div>
    </div>
  )
}
