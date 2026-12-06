/**
 * Full-Screen Right-Dock Knowledge Graph Workbench (Obsidian + MegaMemory + Graphify).
 *
 * Shows the complete live unified graph across all Zenko entities (Skills, Memories,
 * MegaMemory Concepts, Project Brain ADRs, Hub Wiki, Workflows, Research Vault,
 * OKF Knowledge, Mounted Resources, Live Codebase Subsystems, Chats & Host Env)
 * with Global/Local depth filtering, live Obsidian force sliders, Leiden/Louvain
 * community clustering, God Nodes & Surprising Connections insights, BFS shortest path,
 * L0/L1/L2 progressive inspection, and inline Concept/Link editing.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Compass,
  Copy,
  Download,
  FileText,
  Flame,
  Focus,
  GitBranch,
  Layers,
  Link2,
  Maximize2,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Route,
  Search,
  Share2,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-react'
import { api } from '@/lib/api'
import { fuzzyMatch } from '@/lib/fuzzy'
import type {
  ComponentSlots,
  ContextNodeView,
  GraphEdgeConfidence,
  KnowledgeGraphEdge,
  KnowledgeGraphNode,
  KnowledgeGraphPathResult,
  KnowledgeGraphSnapshot,
  KnowledgeNodeDomain,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  GraphCanvas,
  type GraphCanvasHandle,
  type GraphDisplayConfig,
  type GraphForceConfig,
  type GraphLayoutMode,
  type GraphSizeMetric,
} from '@/components/graph/GraphCanvas'

const DEFAULT_FORCES: GraphForceConfig = {
  centerForce: 0.35,
  repelForce: 280,
  linkForce: 0.14,
  linkDistance: 108,
  clusterForce: 0.22,
  frozen: false,
}

const DEFAULT_DISPLAY: GraphDisplayConfig = {
  showArrows: true,
  showLabels: true,
  showCommunityHulls: true,
  highlightSurprising: true,
  labelZoomThreshold: 0.72,
  sizeMetric: 'centrality',
}

const CONCEPT_KINDS = ['feature', 'module', 'pattern', 'config', 'decision', 'component'] as const
const RELATION_KINDS = [
  'related_to',
  'implements',
  'derived_from',
  'cites',
  'applies_to',
  'supersedes',
  'contradicts',
] as const

const DEFAULT_ACTIVE_DOMAINS: KnowledgeNodeDomain[] = [
  'skill',
  'concept',
  'memory',
  'brain',
  'workflow',
  'code_subsystem',
  'research',
  'knowledge',
  'resource',
  'wiki',
]

function ShapeBadge({ shape }: { shape: string }) {
  const glyph =
    shape === 'hexagon'
      ? '⬡'
      : shape === 'diamond'
        ? '◇'
        : shape === 'octagon'
          ? '⯄'
          : shape === 'triangle'
            ? '△'
            : shape === 'double_ring'
              ? '◎'
              : shape === 'rounded_rect' || shape === 'square'
                ? '▢'
                : shape === 'pentagon'
                  ? '⬠'
                  : '○'
  return <span className="font-mono text-[11px] leading-none text-[var(--accent)]">{glyph}</span>
}

const SLOT_TO_GRAPH_LAYOUT: Record<
  NonNullable<ComponentSlots['knowledge_graph']>['default_layout'],
  GraphLayoutMode
> = {
  force: 'force',
  radial: 'radial',
  cluster: 'clusters',
}

const SLOT_TO_SIZE_METRIC: Record<
  NonNullable<ComponentSlots['knowledge_graph']>['size_metric'],
  GraphSizeMetric
> = {
  degree: 'degree',
  pagerank: 'centrality',
  uniform: 'utility',
}

export function KnowledgeGraphView({
  themeKey,
  graphSlot,
  toast,
}: {
  themeKey: string
  graphSlot?: ComponentSlots['knowledge_graph']
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const canvasRef = useRef<GraphCanvasHandle>(null)

  const [snapshot, setSnapshot] = useState<KnowledgeGraphSnapshot | null>(null)
  const [reportMd, setReportMd] = useState<string>('')
  const [loading, setLoading] = useState(false)
  const [includeCode, setIncludeCode] = useState(true)
  const [includeInferred, setIncludeInferred] = useState(true)
  const [showOrphans, setShowOrphans] = useState(true)
  const [surprisingOnly, setSurprisingOnly] = useState(false)

  // Filters & view modes
  const [enabledDomains, setEnabledDomains] = useState<Set<KnowledgeNodeDomain>>(
    () => new Set(DEFAULT_ACTIVE_DOMAINS),
  )
  const [enabledConfidences, setEnabledConfidences] = useState<Set<GraphEdgeConfidence>>(
    () => new Set<GraphEdgeConfidence>(['extracted', 'inferred', 'ambiguous']),
  )
  const [activeCommunityId, setActiveCommunityId] = useState<number | null>(null)
  const [layoutMode, setLayoutMode] = useState<GraphLayoutMode>(
    () => SLOT_TO_GRAPH_LAYOUT[graphSlot?.default_layout || 'force'] || 'force',
  )
  const [forces, setForces] = useState<GraphForceConfig>(DEFAULT_FORCES)
  const [display, setDisplay] = useState<GraphDisplayConfig>(() => ({
    ...DEFAULT_DISPLAY,
    showCommunityHulls: graphSlot?.show_community_hulls ?? DEFAULT_DISPLAY.showCommunityHulls,
    showArrows: graphSlot?.show_arrows ?? DEFAULT_DISPLAY.showArrows,
    showLabels: graphSlot?.show_labels ?? DEFAULT_DISPLAY.showLabels,
    sizeMetric: graphSlot?.size_metric
      ? SLOT_TO_SIZE_METRIC[graphSlot.size_metric] || DEFAULT_DISPLAY.sizeMetric
      : DEFAULT_DISPLAY.sizeMetric,
  }))

  useEffect(() => {
    if (!graphSlot) return
    setLayoutMode(SLOT_TO_GRAPH_LAYOUT[graphSlot.default_layout] || 'force')
    setDisplay((prev) => ({
      ...prev,
      showCommunityHulls: graphSlot.show_community_hulls,
      showArrows: graphSlot.show_arrows,
      showLabels: graphSlot.show_labels,
      sizeMetric: SLOT_TO_SIZE_METRIC[graphSlot.size_metric] || prev.sizeMetric,
    }))
  }, [
    graphSlot?.default_layout,
    graphSlot?.size_metric,
    graphSlot?.show_community_hulls,
    graphSlot?.show_arrows,
    graphSlot?.show_labels,
  ])

  // Obsidian Global vs Local Graph Mode
  const [scopeMode, setScopeMode] = useState<'global' | 'local'>('global')
  const [localCenterId, setLocalCenterId] = useState<string | null>(null)
  const [localDepth, setLocalDepth] = useState<1 | 2 | 3>(1)

  // Drawers & Modals
  const [leftOpen, setLeftOpen] = useState(true)
  const [leftTab, setLeftTab] = useState<'controls' | 'insights'>('controls')
  const [searchQuery, setSearchQuery] = useState('')
  const [searchOpen, setSearchOpen] = useState(false)
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null)
  const [spotlightNodeIds, setSpotlightNodeIds] = useState<Set<string>>(() => new Set())

  // Progressive L0/L1/L2 Inspector state
  const [inspectTier, setInspectTier] = useState<'l0' | 'l1' | 'l2'>('l1')
  const [inspectBody, setInspectBody] = useState<string>('')
  const [inspectLoading, setInspectLoading] = useState(false)

  // Shortest Path Finder state
  const [pathTargetId, setPathTargetId] = useState<string>('')
  const [pathResult, setPathResult] = useState<KnowledgeGraphPathResult | null>(null)

  // Inline Link creator & MegaMemory Concept creator
  const [linkTargetUri, setLinkTargetUri] = useState('')
  const [linkKind, setLinkKind] = useState<string>('related_to')
  const [linkReason, setLinkReason] = useState('')
  const [conceptModalOpen, setConceptModalOpen] = useState(false)
  const [conceptTitle, setConceptTitle] = useState('')
  const [conceptKind, setConceptKind] = useState<string>('module')
  const [conceptSummary, setConceptSummary] = useState('')
  const [conceptWhy, setConceptWhy] = useState('')
  const [conceptParent, setConceptParent] = useState('')

  const fetchGraph = useCallback(async () => {
    setLoading(true)
    try {
      const qs = new URLSearchParams({
        include_code: String(includeCode),
        include_inferred: String(includeInferred),
        include_orphans: 'true',
        limit: '280',
      })
      const res = await api<{ graph: KnowledgeGraphSnapshot; report_md: string }>(
        `/api/graph?${qs.toString()}`,
      )
      setSnapshot(res.graph)
      setReportMd(res.report_md || '')
      window.setTimeout(() => canvasRef.current?.fitView(), 320)
    } catch (e: any) {
      toast(e?.message || 'Failed to load Knowledge Graph', 'error')
    } finally {
      setLoading(false)
    }
  }, [includeCode, includeInferred, toast])

  useEffect(() => {
    void fetchGraph()
  }, [fetchGraph])

  // Compute visible subgraph respecting Domain filters, Confidence filters, Community isolation, Orphans, and Local Graph Depth
  const { visibleNodes, visibleEdges, nodeMap } = useMemo(() => {
    if (!snapshot) {
      return {
        visibleNodes: [] as KnowledgeGraphNode[],
        visibleEdges: [] as KnowledgeGraphEdge[],
        nodeMap: new Map<string, KnowledgeGraphNode>(),
      }
    }
    const allMap = new Map<string, KnowledgeGraphNode>()
    for (const n of snapshot.nodes) allMap.set(n.id, n)

    // Filter edges by confidence & surprising toggle first
    let candEdges = snapshot.edges.filter((e) => {
      if (!enabledConfidences.has(e.confidence)) return false
      if (surprisingOnly && !e.is_surprising) return false
      return true
    })

    // Filter nodes by domain, community, orphans
    let allowedIds = new Set<string>()
    for (const n of snapshot.nodes) {
      if (!enabledDomains.has(n.domain)) continue
      if (activeCommunityId !== null && n.community_id !== activeCommunityId) continue
      allowedIds.add(n.id)
    }

    candEdges = candEdges.filter((e) => allowedIds.has(e.from) && allowedIds.has(e.to))

    // Apply Obsidian Local Graph N-hop BFS when scopeMode === 'local'
    if (scopeMode === 'local' && localCenterId && allMap.has(localCenterId)) {
      const adj = new Map<string, string[]>()
      for (const e of candEdges) {
        if (!adj.has(e.from)) adj.set(e.from, [])
        if (!adj.has(e.to)) adj.set(e.to, [])
        adj.get(e.from)!.push(e.to)
        adj.get(e.to)!.push(e.from)
      }
      const localSet = new Set<string>([localCenterId])
      const queue: Array<[string, number]> = [[localCenterId, 0]]
      while (queue.length > 0) {
        const [cur, d] = queue.shift()!
        if (d >= localDepth) continue
        for (const nxt of adj.get(cur) || []) {
          if (!localSet.has(nxt)) {
            localSet.add(nxt)
            queue.push([nxt, d + 1])
          }
        }
      }
      allowedIds = localSet
      candEdges = candEdges.filter((e) => localSet.has(e.from) && localSet.has(e.to))
    }

    if (!showOrphans || surprisingOnly) {
      const linked = new Set<string>()
      for (const e of candEdges) {
        linked.add(e.from)
        linked.add(e.to)
      }
      if (localCenterId) linked.add(localCenterId)
      if (selectedNodeId) linked.add(selectedNodeId)
      allowedIds = new Set(Array.from(allowedIds).filter((id) => linked.has(id)))
    }

    const vNodes = snapshot.nodes.filter((n) => allowedIds.has(n.id))
    return { visibleNodes: vNodes, visibleEdges: candEdges, nodeMap: allMap }
  }, [
    snapshot,
    enabledDomains,
    enabledConfidences,
    activeCommunityId,
    showOrphans,
    surprisingOnly,
    scopeMode,
    localCenterId,
    localDepth,
    selectedNodeId,
  ])

  const selectedNode = useMemo(
    () => (selectedNodeId ? nodeMap.get(selectedNodeId) ?? null : null),
    [selectedNodeId, nodeMap],
  )

  // Progressive L0 / L1 / L2 reader when selected node or tier changes
  useEffect(() => {
    if (!selectedNode) {
      setInspectBody('')
      return
    }
    if (inspectTier === 'l0' || !selectedNode.id.startsWith('zenko://')) {
      setInspectBody(selectedNode.summary_l0)
      return
    }
    let cancelled = false
    setInspectLoading(true)
    const qs = new URLSearchParams({ uri: selectedNode.id, tier: inspectTier })
    api<ContextNodeView>(`/api/context/browse?${qs.toString()}`)
      .then((view) => {
        if (!cancelled) setInspectBody(view.body || selectedNode.summary_l0)
      })
      .catch(() => {
        if (!cancelled) setInspectBody(selectedNode.summary_l0)
      })
      .finally(() => {
        if (!cancelled) setInspectLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [selectedNode, inspectTier])

  const selectedConnections = useMemo(() => {
    if (!selectedNode || !snapshot) return { inbound: [], outbound: [] }
    return {
      outbound: snapshot.edges.filter((e) => e.from === selectedNode.id),
      inbound: snapshot.edges.filter((e) => e.to === selectedNode.id),
    }
  }, [selectedNode, snapshot])

  // Fuzzy search matches across all nodes
  const searchResults = useMemo(() => {
    const q = searchQuery.trim()
    if (!q || !snapshot) return []
    return snapshot.nodes
      .map((n) => {
        const scoreA = fuzzyMatch(q, n.label)?.score ?? -1
        const scoreB = fuzzyMatch(q, n.id)?.score ?? -1
        const scoreC = fuzzyMatch(q, n.summary_l0)?.score ?? -1
        const score = Math.max(scoreA * 1.4, scoreB, scoreC * 0.7)
        return { node: n, score }
      })
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 12)
      .map((x) => x.node)
  }, [searchQuery, snapshot])

  const pathNodeIds = useMemo(
    () => new Set(pathResult?.found ? pathResult.node_ids : []),
    [pathResult],
  )
  const pathEdgeKeys = useMemo(() => {
    const s = new Set<string>()
    if (pathResult?.found) {
      for (const e of pathResult.edges) {
        s.add(`${e.from}|${e.to}`)
      }
    }
    return s
  }, [pathResult])

  const focusAndSelect = useCallback((nodeId: string) => {
    setSelectedNodeId(nodeId)
    setSpotlightNodeIds(new Set())
    setSearchOpen(false)
    window.setTimeout(() => canvasRef.current?.focusNode(nodeId), 40)
  }, [])

  const enterLocalGraph = useCallback((node: KnowledgeGraphNode) => {
    setLocalCenterId(node.id)
    setSelectedNodeId(node.id)
    setScopeMode('local')
    setSpotlightNodeIds(new Set())
    window.setTimeout(() => canvasRef.current?.fitView(), 160)
  }, [])

  const runShortestPath = async (toId: string) => {
    if (!selectedNode || !toId) return
    setPathTargetId(toId)
    try {
      const qs = new URLSearchParams({
        from: selectedNode.id,
        to: toId,
        include_code: String(includeCode),
      })
      const res = await api<KnowledgeGraphPathResult>(`/api/graph/path?${qs.toString()}`)
      setPathResult(res)
      if (!res.found) {
        toast('No connection path found between those two nodes', 'info')
      } else {
        toast(`Found ${res.hops}-hop shortest path`, 'success')
      }
    } catch (e: any) {
      toast(e?.message || 'Shortest path query failed', 'error')
    }
  }

  const handleCreateLink = async () => {
    if (!selectedNode || !linkTargetUri.trim()) return
    try {
      await api('/api/graph/link', {
        method: 'POST',
        body: JSON.stringify({
          from_uri: selectedNode.id,
          to_uri: linkTargetUri.trim(),
          kind: linkKind,
          reason: linkReason.trim() || 'Linked from Knowledge Graph UI',
        }),
      })
      toast('Relation link created', 'success')
      setLinkTargetUri('')
      setLinkReason('')
      await fetchGraph()
    } catch (e: any) {
      toast(e?.message || 'Failed to create link', 'error')
    }
  }

  const handleDeleteLink = async (edge: KnowledgeGraphEdge) => {
    try {
      await api('/api/graph/link', {
        method: 'DELETE',
        body: JSON.stringify({
          from_uri: edge.from,
          to_uri: edge.to,
          kind: edge.kind,
        }),
      })
      toast('Persisted relation removed', 'info')
      await fetchGraph()
    } catch (e: any) {
      toast(e?.message || 'Failed to remove link', 'error')
    }
  }

  const handleCreateConcept = async () => {
    if (!conceptTitle.trim() || !conceptSummary.trim()) {
      toast('Title and summary are required', 'error')
      return
    }
    try {
      const res = await api<{ uri: string }>('/api/graph/concepts', {
        method: 'POST',
        body: JSON.stringify({
          title: conceptTitle.trim(),
          concept_kind: conceptKind,
          summary: conceptSummary.trim(),
          why_exists: conceptWhy.trim() || undefined,
          parent_uri: conceptParent.trim() || undefined,
        }),
      })
      toast(`Concept created at ${res.uri}`, 'success')
      setConceptModalOpen(false)
      setConceptTitle('')
      setConceptSummary('')
      setConceptWhy('')
      setConceptParent('')
      await fetchGraph()
      focusAndSelect(res.uri)
    } catch (e: any) {
      toast(e?.message || 'Failed to create concept', 'error')
    }
  }

  const downloadGraphReport = () => {
    if (!reportMd) return
    const blob = new Blob([reportMd], { type: 'text/markdown;charset=utf-8' })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = 'GRAPH_REPORT.md'
    a.click()
    toast('Downloaded GRAPH_REPORT.md', 'success')
  }

  const toggleDomain = (d: KnowledgeNodeDomain) => {
    setEnabledDomains((prev) => {
      const next = new Set(prev)
      if (next.has(d)) next.delete(d)
      else next.add(d)
      return next
    })
  }

  const toggleConfidence = (c: GraphEdgeConfidence) => {
    setEnabledConfidences((prev) => {
      const next = new Set(prev)
      if (next.has(c)) next.delete(c)
      else next.add(c)
      return next
    })
  }

  return (
    <div className="relative flex h-full min-h-0 flex-1 flex-col overflow-hidden bg-[var(--bg)] text-[var(--fg)] pr-16">
      {/* Top Workbench Header */}
      <header className="z-20 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)]/92 px-4 py-2.5 backdrop-blur-sm">
        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => setLeftOpen((v) => !v)}
            className={cn(
              'flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg border transition-colors',
              leftOpen
                ? 'border-[var(--accent)]/60 bg-[var(--accent)]/12 text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted)] hover:text-[var(--fg)]',
            )}
            title="Toggle Graph Controls & Insights"
          >
            <SlidersHorizontal size={14} />
          </button>
          <div className="flex items-center gap-2">
            <Share2 size={15} className="text-[var(--accent)]" />
            <h1 className="text-[13.5px] font-semibold tracking-tight">Knowledge Graph</h1>
          </div>
          {snapshot && (
            <div className="hidden items-center gap-1.5 font-mono text-[10.5px] text-[var(--muted)] md:flex">
              <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 tabular-nums">
                {visibleNodes.length}/{snapshot.node_count} nodes
              </span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 tabular-nums">
                {visibleEdges.length} edges
              </span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 tabular-nums">
                {snapshot.community_count} clusters
              </span>
              {snapshot.god_nodes.length > 0 && (
                <span className="rounded-full border border-[var(--accent)]/45 bg-[var(--accent)]/10 px-2 py-0.5 text-[var(--accent)] tabular-nums">
                  {snapshot.god_nodes.length} hubs
                </span>
              )}
            </div>
          )}
        </div>

        {/* Center Search + Scope + Layout controls */}
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative">
            <Search
              size={13}
              className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--muted)]"
            />
            <input
              type="text"
              value={searchQuery}
              onFocus={() => setSearchOpen(true)}
              onChange={(e) => {
                setSearchQuery(e.target.value)
                setSearchOpen(true)
              }}
              placeholder="Find skill, memory, concept, crate..."
              className="h-8 w-52 rounded-lg border border-[var(--border)] bg-[var(--card)] pl-8 pr-7 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none sm:w-64"
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => {
                  setSearchQuery('')
                  setSearchOpen(false)
                }}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={12} />
              </button>
            )}
            {searchOpen && searchResults.length > 0 && (
              <div className="absolute left-0 top-9 z-40 max-h-72 w-80 overflow-y-auto rounded-xl border border-[var(--border)] bg-[var(--card)] p-1.5 shadow-[0_14px_38px_rgba(0,0,0,0.48)]">
                {searchResults.map((n) => (
                  <button
                    key={n.id}
                    type="button"
                    onClick={() => focusAndSelect(n.id)}
                    className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--surface)]"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <ShapeBadge shape={n.shape} />
                        <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                          {n.label}
                        </span>
                      </div>
                      <div className="truncate font-mono text-[10px] text-[var(--muted)]">
                        {n.id}
                      </div>
                    </div>
                    <span className="shrink-0 rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                      {n.domain.replace('_', ' ')}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>

          {/* Global vs Local Depth Toggle */}
          <div className="flex items-center rounded-lg border border-[var(--border)] bg-[var(--card)] p-0.5 text-[11px]">
            <button
              type="button"
              onClick={() => {
                setScopeMode('global')
                window.setTimeout(() => canvasRef.current?.fitView(), 120)
              }}
              className={cn(
                'cursor-pointer rounded-md px-2 py-1 transition-colors',
                scopeMode === 'global'
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)] font-medium'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              Global
            </button>
            <button
              type="button"
              onClick={() => {
                const center = selectedNodeId || snapshot?.god_nodes[0] || snapshot?.nodes[0]?.id || null
                if (center) {
                  setLocalCenterId(center)
                  setSelectedNodeId(center)
                  setScopeMode('local')
                  window.setTimeout(() => canvasRef.current?.fitView(), 120)
                }
              }}
              className={cn(
                'cursor-pointer rounded-md px-2 py-1 transition-colors',
                scopeMode === 'local'
                  ? 'bg-[var(--accent)] text-[var(--primary-fg)] font-medium'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              Local
            </button>
            {scopeMode === 'local' && (
              <div className="ml-1 flex items-center gap-0.5 border-l border-[var(--border)] pl-1">
                {([1, 2, 3] as const).map((d) => (
                  <button
                    key={d}
                    type="button"
                    onClick={() => setLocalDepth(d)}
                    className={cn(
                      'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px]',
                      localDepth === d
                        ? 'bg-[var(--surface)] text-[var(--accent)] font-semibold'
                        : 'text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                    title={`Local depth: ${d} hop(s)`}
                  >
                    {d}h
                  </button>
                ))}
              </div>
            )}
          </div>

          {/* Layout Mode */}
          <div className="hidden items-center rounded-lg border border-[var(--border)] bg-[var(--card)] p-0.5 text-[11px] lg:flex">
            {(
              [
                ['force', 'Force'],
                ['clusters', 'Clusters'],
                ['radial', 'Radial'],
              ] as const
            ).map(([m, label]) => (
              <button
                key={m}
                type="button"
                onClick={() => setLayoutMode(m)}
                className={cn(
                  'cursor-pointer rounded-md px-2 py-1 transition-colors',
                  layoutMode === m
                    ? 'bg-[var(--surface)] text-[var(--accent)] font-medium'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {label}
              </button>
            ))}
          </div>

          {/* Actions */}
          <button
            type="button"
            onClick={() => setConceptModalOpen(true)}
            className="flex h-8 cursor-pointer items-center gap-1 rounded-lg border border-[var(--accent)]/60 bg-[var(--accent)]/12 px-2.5 text-[11.5px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]"
          >
            <Plus size={13} />
            <span>Concept</span>
          </button>
          <button
            type="button"
            onClick={downloadGraphReport}
            disabled={!reportMd}
            className="flex h-8 cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
            title="Download Graphify GRAPH_REPORT.md"
          >
            <FileText size={13} />
            <span className="hidden sm:inline">Report</span>
          </button>
          <button
            type="button"
            onClick={() => void fetchGraph()}
            disabled={loading}
            className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
            title="Refresh unified graph"
          >
            <RefreshCw size={13} className={loading ? 'animate-spin' : ''} />
          </button>
        </div>
      </header>

      {/* Main Graph Viewport + Floating Obsidian Controls + Right Inspector */}
      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        {/* Left Collapsible Obsidian Controls & Graphify Insights Panel */}
        {leftOpen && (
          <aside className="z-10 flex w-72 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--surface)]/95 backdrop-blur-sm">
            <div className="grid grid-cols-2 border-b border-[var(--border)] p-1.5">
              <button
                type="button"
                onClick={() => setLeftTab('controls')}
                className={cn(
                  'cursor-pointer rounded-md py-1.5 text-[11.5px] font-medium transition-colors',
                  leftTab === 'controls'
                    ? 'bg-[var(--card)] text-[var(--fg)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Filters &amp; Forces
              </button>
              <button
                type="button"
                onClick={() => setLeftTab('insights')}
                className={cn(
                  'cursor-pointer rounded-md py-1.5 text-[11.5px] font-medium transition-colors',
                  leftTab === 'insights'
                    ? 'bg-[var(--card)] text-[var(--accent)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Graphify Insights
              </button>
            </div>

            <div className="flex-1 space-y-4 overflow-y-auto p-3 text-[11.5px]">
              {leftTab === 'controls' ? (
                <>
                  {/* Domains Filter */}
                  <section className="space-y-2">
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Entity Domains
                      </span>
                      <div className="flex gap-1.5 font-mono text-[10px]">
                        <button
                          type="button"
                          onClick={() =>
                            setEnabledDomains(
                              new Set((snapshot?.domains ?? []).map((d) => d.id)),
                            )
                          }
                          className="cursor-pointer text-[var(--muted)] hover:text-[var(--accent)]"
                        >
                          All
                        </button>
                        <button
                          type="button"
                          onClick={() => setEnabledDomains(new Set(DEFAULT_ACTIVE_DOMAINS))}
                          className="cursor-pointer text-[var(--muted)] hover:text-[var(--accent)]"
                        >
                          Core
                        </button>
                      </div>
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {(snapshot?.domains ?? []).map((dom) => {
                        const active = enabledDomains.has(dom.id)
                        return (
                          <button
                            key={dom.id}
                            type="button"
                            onClick={() => toggleDomain(dom.id)}
                            className={cn(
                              'flex cursor-pointer items-center gap-1.5 rounded-md border px-2 py-1 text-[11px] transition-colors',
                              active
                                ? 'border-[var(--accent)]/60 bg-[var(--card)] text-[var(--fg)]'
                                : 'border-[var(--border)] bg-transparent text-[var(--muted)] opacity-60 hover:opacity-100',
                            )}
                          >
                            <ShapeBadge shape={dom.shape} />
                            <span>{dom.label}</span>
                            <span className="font-mono text-[10px] text-[var(--muted)] tabular-nums">
                              {dom.count}
                            </span>
                          </button>
                        )
                      })}
                    </div>
                  </section>

                  {/* Epistemic Edge Confidence (Graphify) */}
                  <section className="space-y-2 border-t border-[var(--border)] pt-3">
                    <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      Edge Provenance
                    </span>
                    <div className="grid grid-cols-3 gap-1.5">
                      {(
                        [
                          ['extracted', 'Extracted', snapshot?.extracted_edges ?? 0],
                          ['inferred', 'Inferred', snapshot?.inferred_edges ?? 0],
                          ['ambiguous', 'Ambiguous', snapshot?.ambiguous_edges ?? 0],
                        ] as const
                      ).map(([cid, label, count]) => {
                        const on = enabledConfidences.has(cid)
                        return (
                          <button
                            key={cid}
                            type="button"
                            onClick={() => toggleConfidence(cid)}
                            className={cn(
                              'flex cursor-pointer flex-col items-start rounded-md border px-2 py-1.5 transition-colors',
                              on
                                ? 'border-[var(--accent)]/55 bg-[var(--card)] text-[var(--fg)]'
                                : 'border-[var(--border)] text-[var(--muted)] opacity-55',
                            )}
                          >
                            <span className="text-[10.5px] font-medium">{label}</span>
                            <span className="font-mono text-[10px] text-[var(--muted)] tabular-nums">
                              {count}
                            </span>
                          </button>
                        )
                      })}
                    </div>

                    <div className="space-y-1.5 pt-1">
                      {[
                        ['Include Code Subsystems', includeCode, () => setIncludeCode((v) => !v)],
                        ['Infer Cross-Domain Bridges', includeInferred, () => setIncludeInferred((v) => !v)],
                        ['Show Orphan Nodes', showOrphans, () => setShowOrphans((v) => !v)],
                        ['Surprising Bridges Only', surprisingOnly, () => setSurprisingOnly((v) => !v)],
                      ].map(([label, checked, toggle]) => (
                        <label
                          key={label as string}
                          className="flex cursor-pointer items-center justify-between rounded-md px-1 py-0.5 text-[11.5px] text-[var(--fg)] hover:bg-[var(--card)]/70"
                        >
                          <span>{label as string}</span>
                          <input
                            type="checkbox"
                            checked={checked as boolean}
                            onChange={toggle as () => void}
                            className="accent-[var(--accent)]"
                          />
                        </label>
                      ))}
                    </div>
                  </section>

                  {/* Display Toggles */}
                  <section className="space-y-2 border-t border-[var(--border)] pt-3">
                    <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      Display
                    </span>
                    <div className="space-y-1.5">
                      {[
                        ['Directional Arrows', display.showArrows, () => setDisplay((d) => ({ ...d, showArrows: !d.showArrows }))],
                        ['Node Labels', display.showLabels, () => setDisplay((d) => ({ ...d, showLabels: !d.showLabels }))],
                        ['Community Hulls', display.showCommunityHulls, () => setDisplay((d) => ({ ...d, showCommunityHulls: !d.showCommunityHulls }))],
                        ['Accent Surprising Bridges', display.highlightSurprising, () => setDisplay((d) => ({ ...d, highlightSurprising: !d.highlightSurprising }))],
                      ].map(([label, checked, toggle]) => (
                        <label
                          key={label as string}
                          className="flex cursor-pointer items-center justify-between rounded-md px-1 py-0.5 text-[11.5px] hover:bg-[var(--card)]/70"
                        >
                          <span>{label as string}</span>
                          <input
                            type="checkbox"
                            checked={checked as boolean}
                            onChange={toggle as () => void}
                            className="accent-[var(--accent)]"
                          />
                        </label>
                      ))}
                    </div>
                    <div className="flex items-center justify-between pt-1">
                      <span className="text-[11px] text-[var(--muted)]">Size By</span>
                      <select
                        value={display.sizeMetric}
                        onChange={(e) =>
                          setDisplay((d) => ({
                            ...d,
                            sizeMetric: e.target.value as GraphSizeMetric,
                          }))
                        }
                        className="rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-1 text-[11px] text-[var(--fg)]"
                      >
                        <option value="centrality">Centrality</option>
                        <option value="utility">Outcome Utility</option>
                        <option value="degree">Link Degree</option>
                      </select>
                    </div>
                  </section>

                  {/* Obsidian Forces Sliders */}
                  <section className="space-y-2.5 border-t border-[var(--border)] pt-3">
                    <div className="flex items-center justify-between">
                      <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                        Physics Forces
                      </span>
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => setForces((f) => ({ ...f, frozen: !f.frozen }))}
                          className="flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]"
                        >
                          {forces.frozen ? <Play size={10} /> : <Pause size={10} />}
                          {forces.frozen ? 'Resume' : 'Freeze'}
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setForces(DEFAULT_FORCES)
                            canvasRef.current?.reheat()
                          }}
                          className="cursor-pointer rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--accent)]"
                        >
                          Reset
                        </button>
                      </div>
                    </div>

                    {(
                      [
                        ['Center Force', 'centerForce', 0, 1, 0.05],
                        ['Repel Force', 'repelForce', 60, 750, 15],
                        ['Link Force', 'linkForce', 0.02, 0.4, 0.02],
                        ['Link Distance', 'linkDistance', 45, 220, 5],
                        ['Cluster Pull', 'clusterForce', 0, 0.5, 0.02],
                      ] as const
                    ).map(([label, key, min, max, step]) => (
                      <div key={key} className="space-y-0.5">
                        <div className="flex justify-between font-mono text-[10px] text-[var(--muted)]">
                          <span>{label}</span>
                          <span className="tabular-nums">{forces[key]}</span>
                        </div>
                        <input
                          type="range"
                          min={min}
                          max={max}
                          step={step}
                          value={forces[key]}
                          onChange={(e) =>
                            setForces((f) => ({ ...f, [key]: Number(e.target.value) }))
                          }
                          className="h-1.5 w-full cursor-pointer accent-[var(--accent)]"
                        />
                      </div>
                    ))}
                  </section>
                </>
              ) : (
                /* Graphify Insights Tab: God Nodes, Modularity Communities, Surprising Connections */
                <div className="space-y-4">
                  {/* Active Community Isolation Pill */}
                  {activeCommunityId !== null && (
                    <div className="flex items-center justify-between rounded-lg border border-[var(--accent)]/60 bg-[var(--accent)]/10 px-2.5 py-1.5 text-[11px] text-[var(--accent)]">
                      <span>Filtered to Community #{activeCommunityId}</span>
                      <button
                        type="button"
                        onClick={() => setActiveCommunityId(null)}
                        className="cursor-pointer hover:underline"
                      >
                        Clear
                      </button>
                    </div>
                  )}

                  {/* God Nodes */}
                  <section className="space-y-1.5">
                    <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      <Flame size={11} className="text-[var(--accent)]" />
                      <span>God Nodes ({snapshot?.god_nodes.length ?? 0})</span>
                    </div>
                    {(snapshot?.god_nodes ?? []).length === 0 ? (
                      <p className="text-[11px] text-[var(--muted)]">
                        No high-degree hubs yet. Add links or concepts to form hubs.
                      </p>
                    ) : (
                      <div className="space-y-1">
                        {(snapshot?.god_nodes ?? []).map((uri) => {
                          const n = nodeMap.get(uri)
                          if (!n) return null
                          return (
                            <button
                              key={uri}
                              type="button"
                              onClick={() => focusAndSelect(uri)}
                              className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent)]/60"
                            >
                              <div className="min-w-0">
                                <div className="flex items-center gap-1.5">
                                  <ShapeBadge shape={n.shape} />
                                  <span className="truncate font-medium text-[var(--fg)]">
                                    {n.label}
                                  </span>
                                </div>
                                <div className="font-mono text-[9.5px] text-[var(--muted)]">
                                  {n.domain.replace('_', ' ')} · C#{n.community_id}
                                </div>
                              </div>
                              <span className="shrink-0 font-mono text-[10px] text-[var(--accent)] tabular-nums">
                                deg {n.degree}
                              </span>
                            </button>
                          )
                        })}
                      </div>
                    )}
                  </section>

                  {/* Modularity Communities */}
                  <section className="space-y-1.5 border-t border-[var(--border)] pt-3">
                    <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      <Layers size={11} className="text-[var(--accent)]" />
                      <span>Communities ({snapshot?.communities.length ?? 0})</span>
                    </div>
                    <div className="space-y-1">
                      {(snapshot?.communities ?? []).slice(0, 14).map((c) => {
                        const active = activeCommunityId === c.id
                        return (
                          <button
                            key={c.id}
                            type="button"
                            onClick={() => {
                              setActiveCommunityId(active ? null : c.id)
                              window.setTimeout(() => canvasRef.current?.fitView(), 140)
                            }}
                            className={cn(
                              'flex w-full cursor-pointer flex-col gap-0.5 rounded-lg border px-2.5 py-1.5 text-left transition-colors',
                              active
                                ? 'border-[var(--accent)] bg-[var(--accent)]/12'
                                : 'border-[var(--border)] bg-[var(--card)] hover:border-[var(--accent)]/50',
                            )}
                          >
                            <div className="flex items-center justify-between gap-2">
                              <span className="truncate font-medium text-[var(--fg)]">
                                #{c.id} {c.label}
                              </span>
                              <span className="shrink-0 font-mono text-[10px] text-[var(--muted)] tabular-nums">
                                {c.node_count}n
                              </span>
                            </div>
                            <div className="font-mono text-[9.5px] text-[var(--muted)]">
                              {c.internal_edges} internal edges · {Math.round(c.cohesion * 100)}% cohesion
                            </div>
                          </button>
                        )
                      })}
                    </div>
                  </section>

                  {/* Surprising Cross-Domain Bridges */}
                  <section className="space-y-1.5 border-t border-[var(--border)] pt-3">
                    <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      <Sparkles size={11} className="text-[var(--accent)]" />
                      <span>Surprising Bridges ({snapshot?.surprising_bridges.length ?? 0})</span>
                    </div>
                    {(snapshot?.surprising_bridges ?? []).length === 0 ? (
                      <p className="text-[11px] text-[var(--muted)]">
                        Enable inferred bridges or link nodes across domains to uncover hidden cross-cluster bridges.
                      </p>
                    ) : (
                      <div className="space-y-1.5">
                        {(snapshot?.surprising_bridges ?? []).map((br, i) => (
                          <button
                            key={`${br.from}-${br.to}-${i}`}
                            type="button"
                            onClick={() => {
                              setSpotlightNodeIds(new Set([br.from, br.to]))
                              setSelectedNodeId(br.from)
                              canvasRef.current?.focusNode(br.from)
                            }}
                            className="flex w-full cursor-pointer flex-col gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] p-2 text-left transition-colors hover:border-[var(--accent)]/60"
                          >
                            <div className="flex items-center justify-between gap-1">
                              <span className="font-mono text-[9.5px] uppercase text-[var(--accent)]">
                                {br.confidence} · C#{br.from_community}↔C#{br.to_community}
                              </span>
                            </div>
                            <div className="text-[11.5px] font-medium leading-tight text-[var(--fg)]">
                              {br.from_label} → {br.to_label}
                            </div>
                            <div className="line-clamp-2 text-[10.5px] text-[var(--muted)]">
                              {br.reason}
                            </div>
                          </button>
                        ))}
                      </div>
                    )}
                  </section>
                </div>
              )}
            </div>
          </aside>
        )}

        {/* Center 60 FPS Canvas Viewport */}
        <main className="relative min-w-0 flex-1">
          <GraphCanvas
            ref={canvasRef}
            nodes={visibleNodes}
            edges={visibleEdges}
            communities={snapshot?.communities ?? []}
            layoutMode={layoutMode}
            forces={forces}
            display={display}
            selectedNodeId={selectedNodeId}
            spotlightNodeIds={spotlightNodeIds}
            pathNodeIds={pathNodeIds}
            pathEdgeKeys={pathEdgeKeys}
            themeKey={themeKey}
            onSelectNode={(n) => {
              setSelectedNodeId(n ? n.id : null)
              setSpotlightNodeIds(new Set())
            }}
            onDoubleClickNode={enterLocalGraph}
          />

          {/* Active Shortest Path Banner */}
          {pathResult?.found && (
            <div className="absolute left-4 top-3 z-20 flex items-center gap-2 rounded-xl border border-[var(--accent)]/60 bg-[var(--card)]/96 px-3 py-2 text-[11.5px] shadow-lg">
              <Route size={14} className="text-[var(--accent)]" />
              <span className="font-medium">
                Shortest Path ({pathResult.hops} hop{pathResult.hops === 1 ? '' : 's'}):
              </span>
              <span className="max-w-md truncate font-mono text-[10.5px] text-[var(--muted)]">
                {pathResult.node_ids
                  .map((id) => nodeMap.get(id)?.label ?? id)
                  .join(' → ')}
              </span>
              <button
                type="button"
                onClick={() => {
                  setPathResult(null)
                  setPathTargetId('')
                }}
                className="ml-1 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={13} />
              </button>
            </div>
          )}

          {/* Bottom-Left Floating Viewport Controls */}
          <div className="absolute bottom-4 left-4 z-20 flex items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 p-1 shadow-md">
            <button
              type="button"
              onClick={() => canvasRef.current?.zoomBy(0.84)}
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Zoom out"
            >
              <ZoomOut size={13.5} />
            </button>
            <button
              type="button"
              onClick={() => canvasRef.current?.fitView()}
              className="flex h-7 cursor-pointer items-center gap-1 rounded-lg px-2 font-mono text-[10.5px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Fit graph to screen"
            >
              <Maximize2 size={12} />
              Fit
            </button>
            <button
              type="button"
              onClick={() => canvasRef.current?.zoomBy(1.18)}
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Zoom in"
            >
              <ZoomIn size={13.5} />
            </button>
            <div className="mx-0.5 h-4 w-px bg-[var(--border)]" />
            <button
              type="button"
              onClick={() => canvasRef.current?.reheat()}
              className="flex h-7 cursor-pointer items-center gap-1 rounded-lg px-2 font-mono text-[10.5px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--accent)]"
              title="Re-run physics layout"
            >
              <Compass size={12} />
              Settle
            </button>
            <button
              type="button"
              onClick={() => canvasRef.current?.exportPng()}
              className="flex h-7 cursor-pointer items-center gap-1 rounded-lg px-2 font-mono text-[10.5px] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Export canvas PNG"
            >
              <Download size={12} />
              PNG
            </button>
          </div>
        </main>

        {/* Right Slide-Over Node Inspector */}
        {selectedNode && (
          <aside className="z-20 flex w-88 shrink-0 flex-col border-l border-[var(--border)] bg-[var(--surface)]/96 backdrop-blur-sm">
            <div className="flex items-start justify-between gap-2 border-b border-[var(--border)] p-3.5">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-1.5">
                  <ShapeBadge shape={selectedNode.shape} />
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--accent)]">
                    {selectedNode.domain.replace('_', ' ')}
                  </span>
                  <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                    {selectedNode.subtype}
                  </span>
                  {selectedNode.is_god_node && (
                    <span className="rounded bg-[var(--accent)]/15 px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
                      GOD NODE
                    </span>
                  )}
                </div>
                <h2 className="mt-1 break-words text-[14px] font-semibold text-[var(--fg)]">
                  {selectedNode.label}
                </h2>
                <div className="mt-0.5 flex items-center gap-1 font-mono text-[10px] text-[var(--muted)]">
                  <span className="truncate">{selectedNode.id}</span>
                  <button
                    type="button"
                    onClick={() => {
                      void navigator.clipboard.writeText(selectedNode.id)
                      toast('Copied URI', 'info')
                    }}
                    className="shrink-0 cursor-pointer hover:text-[var(--fg)]"
                    title="Copy URI"
                  >
                    <Copy size={11} />
                  </button>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setSelectedNodeId(null)}
                className="cursor-pointer rounded-md p-1 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                <X size={14} />
              </button>
            </div>

            <div className="flex-1 space-y-3.5 overflow-y-auto p-3.5 text-[12px]">
              {/* Metrics & Quick Actions */}
              <div className="grid grid-cols-3 gap-1.5 font-mono text-[10.5px]">
                <div className="rounded-lg border border-[var(--border)] bg-[var(--card)] p-2">
                  <div className="text-[9.5px] text-[var(--muted)]">DEGREE</div>
                  <div className="mt-0.5 font-semibold tabular-nums">
                    {selectedNode.degree} ({selectedNode.in_degree}↓/{selectedNode.out_degree}↑)
                  </div>
                </div>
                <div className="rounded-lg border border-[var(--border)] bg-[var(--card)] p-2">
                  <div className="text-[9.5px] text-[var(--muted)]">UTILITY</div>
                  <div className="mt-0.5 font-semibold text-[var(--accent)] tabular-nums">
                    {selectedNode.utility_score.toFixed(2)}x
                  </div>
                </div>
                <div className="rounded-lg border border-[var(--border)] bg-[var(--card)] p-2">
                  <div className="text-[9.5px] text-[var(--muted)]">CLUSTER</div>
                  <div className="mt-0.5 font-semibold tabular-nums">
                    C#{selectedNode.community_id}
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  onClick={() => enterLocalGraph(selectedNode)}
                  className="flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] hover:border-[var(--accent)]/60"
                >
                  <Focus size={12} className="text-[var(--accent)]" />
                  Local Graph
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setActiveCommunityId(selectedNode.community_id)
                    window.setTimeout(() => canvasRef.current?.fitView(), 120)
                  }}
                  className="flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] hover:border-[var(--accent)]/60"
                >
                  <Layers size={12} />
                  Isolate C#{selectedNode.community_id}
                </button>
              </div>

              {/* Shortest Path Picker */}
              <div className="space-y-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] p-2.5">
                <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <Route size={11} className="text-[var(--accent)]" />
                  <span>Shortest Path To...</span>
                </div>
                <div className="flex gap-1.5">
                  <select
                    value={pathTargetId}
                    onChange={(e) => void runShortestPath(e.target.value)}
                    className="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11px] text-[var(--fg)]"
                  >
                    <option value="">Select destination node...</option>
                    {(snapshot?.nodes ?? [])
                      .filter((n) => n.id !== selectedNode.id)
                      .slice(0, 120)
                      .map((n) => (
                        <option key={n.id} value={n.id}>
                          [{n.domain}] {n.label}
                        </option>
                      ))}
                  </select>
                </div>
              </div>

              {/* MegaMemory Why-It-Exists Rationale */}
              {selectedNode.why_exists && (
                <div className="rounded-lg border border-[var(--accent)]/40 bg-[var(--accent)]/8 p-2.5">
                  <div className="font-mono text-[9.5px] uppercase tracking-wider text-[var(--accent)]">
                    Why It Exists
                  </div>
                  <p className="mt-1 text-[11.5px] leading-relaxed text-[var(--fg)]">
                    {selectedNode.why_exists}
                  </p>
                </div>
              )}

              {/* Progressive L0 / L1 / L2 Reader */}
              <div className="space-y-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] p-2.5">
                <div className="flex items-center justify-between">
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Context Tier
                  </span>
                  <div className="flex gap-1">
                    {(['l0', 'l1', 'l2'] as const).map((t) => (
                      <button
                        key={t}
                        type="button"
                        onClick={() => setInspectTier(t)}
                        className={cn(
                          'cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] uppercase',
                          inspectTier === t
                            ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                            : 'bg-[var(--surface)] text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        {t}
                      </button>
                    ))}
                  </div>
                </div>
                <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words font-mono text-[10.5px] leading-relaxed text-[var(--fg)]/90">
                  {inspectLoading ? 'Loading tier...' : inspectBody || selectedNode.summary_l0}
                </pre>
              </div>

              {/* Connections (Outbound + Inbound) */}
              <div className="space-y-2">
                <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <GitBranch size={11} className="text-[var(--accent)]" />
                  <span>
                    Connections ({selectedConnections.outbound.length + selectedConnections.inbound.length})
                  </span>
                </div>
                {selectedConnections.outbound.map((e) => {
                  const target = nodeMap.get(e.to)
                  return (
                    <div
                      key={e.id}
                      className="flex items-center justify-between gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5"
                    >
                      <button
                        type="button"
                        onClick={() => focusAndSelect(e.to)}
                        className="min-w-0 flex-1 cursor-pointer text-left"
                      >
                        <div className="flex items-center gap-1.5 font-mono text-[9.5px]">
                          <span className="text-[var(--accent)]">→ {e.kind}</span>
                          <span className="uppercase text-[var(--muted)]">[{e.confidence}]</span>
                        </div>
                        <div className="truncate text-[11.5px] font-medium text-[var(--fg)] hover:text-[var(--accent)]">
                          {target?.label ?? e.to}
                        </div>
                      </button>
                      {e.persisted && (
                        <button
                          type="button"
                          onClick={() => void handleDeleteLink(e)}
                          className="cursor-pointer p-1 text-[var(--muted)] hover:text-[var(--accent)]"
                          title="Remove persisted link"
                        >
                          <Trash2 size={11.5} />
                        </button>
                      )}
                    </div>
                  )
                })}
                {selectedConnections.inbound.map((e) => {
                  const src = nodeMap.get(e.from)
                  return (
                    <div
                      key={e.id}
                      className="flex items-center justify-between gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5"
                    >
                      <button
                        type="button"
                        onClick={() => focusAndSelect(e.from)}
                        className="min-w-0 flex-1 cursor-pointer text-left"
                      >
                        <div className="flex items-center gap-1.5 font-mono text-[9.5px]">
                          <span className="text-[var(--muted)]">← {e.kind}</span>
                          <span className="uppercase text-[var(--muted)]">[{e.confidence}]</span>
                        </div>
                        <div className="truncate text-[11.5px] font-medium text-[var(--fg)] hover:text-[var(--accent)]">
                          {src?.label ?? e.from}
                        </div>
                      </button>
                      {e.persisted && (
                        <button
                          type="button"
                          onClick={() => void handleDeleteLink(e)}
                          className="cursor-pointer p-1 text-[var(--muted)] hover:text-[var(--accent)]"
                          title="Remove persisted link"
                        >
                          <Trash2 size={11.5} />
                        </button>
                      )}
                    </div>
                  )
                })}
              </div>

              {/* Inline Add Link Form */}
              <div className="space-y-1.5 rounded-lg border border-[var(--border)] bg-[var(--card)] p-2.5">
                <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <Link2 size={11} className="text-[var(--accent)]" />
                  <span>Add Explicit Link (EXTRACTED)</span>
                </div>
                <select
                  value={linkTargetUri}
                  onChange={(e) => setLinkTargetUri(e.target.value)}
                  className="w-full rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11px] text-[var(--fg)]"
                >
                  <option value="">Target entity...</option>
                  {(snapshot?.nodes ?? [])
                    .filter((n) => n.id !== selectedNode.id)
                    .slice(0, 120)
                    .map((n) => (
                      <option key={n.id} value={n.id}>
                        [{n.domain}] {n.label}
                      </option>
                    ))}
                </select>
                <div className="flex gap-1.5">
                  <select
                    value={linkKind}
                    onChange={(e) => setLinkKind(e.target.value)}
                    className="rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)]"
                  >
                    {RELATION_KINDS.map((rk) => (
                      <option key={rk} value={rk}>
                        {rk}
                      </option>
                    ))}
                  </select>
                  <input
                    type="text"
                    value={linkReason}
                    onChange={(e) => setLinkReason(e.target.value)}
                    placeholder="Reason..."
                    className="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11px] text-[var(--fg)]"
                  />
                </div>
                <button
                  type="button"
                  onClick={() => void handleCreateLink()}
                  disabled={!linkTargetUri}
                  className="w-full cursor-pointer rounded-md bg-[var(--accent)] py-1 text-[11px] font-medium text-[var(--primary-fg)] disabled:opacity-40"
                >
                  Persist Link
                </button>
              </div>
            </div>
          </aside>
        )}
      </div>

      {/* MegaMemory Typed Concept Creation Modal */}
      {conceptModalOpen && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-xs"
          onClick={() => setConceptModalOpen(false)}
        >
          <div
            className="w-full max-w-md space-y-3 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-5 shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <Sparkles size={15} className="text-[var(--accent)]" />
                <h3 className="text-[14px] font-semibold">New Knowledge Concept</h3>
              </div>
              <button
                type="button"
                onClick={() => setConceptModalOpen(false)}
                className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={15} />
              </button>
            </div>
            <p className="text-[11.5px] text-[var(--muted)]">
              Record a durable architectural concept, decision, or pattern. Both AI (`knowledge_graph`) and this graph see it immediately.
            </p>
            <div className="space-y-2.5 text-[12px]">
              <div className="flex gap-2">
                <input
                  type="text"
                  value={conceptTitle}
                  onChange={(e) => setConceptTitle(e.target.value)}
                  placeholder="Concept title (e.g. OAuth2 PKCE Flow)"
                  className="min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--card)] px-3 py-2 text-[var(--fg)]"
                />
                <select
                  value={conceptKind}
                  onChange={(e) => setConceptKind(e.target.value)}
                  className="rounded-lg border border-[var(--border)] bg-[var(--card)] px-2.5 py-2 font-mono text-[11px] text-[var(--fg)]"
                >
                  {CONCEPT_KINDS.map((k) => (
                    <option key={k} value={k}>
                      {k}
                    </option>
                  ))}
                </select>
              </div>
              <textarea
                rows={3}
                value={conceptSummary}
                onChange={(e) => setConceptSummary(e.target.value)}
                placeholder="Concise summary of what this concept is and how it works..."
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--card)] px-3 py-2 text-[var(--fg)]"
              />
              <input
                type="text"
                value={conceptWhy}
                onChange={(e) => setConceptWhy(e.target.value)}
                placeholder="Why it exists (optional rationale / tradeoff)"
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--card)] px-3 py-2 text-[var(--fg)]"
              />
              <select
                value={conceptParent}
                onChange={(e) => setConceptParent(e.target.value)}
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--card)] px-3 py-2 text-[11.5px] text-[var(--fg)]"
              >
                <option value="">Optional parent node (hierarchy)...</option>
                {(snapshot?.nodes ?? []).slice(0, 100).map((n) => (
                  <option key={n.id} value={n.id}>
                    [{n.domain}] {n.label}
                  </option>
                ))}
              </select>
            </div>
            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => setConceptModalOpen(false)}
                className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--card)] px-3.5 py-1.5 text-[12px] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleCreateConcept()}
                className="cursor-pointer rounded-lg bg-[var(--accent)] px-4 py-1.5 text-[12px] font-medium text-[var(--primary-fg)]"
              >
                Save to Graph
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
