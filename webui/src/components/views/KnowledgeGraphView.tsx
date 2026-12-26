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
  ArrowLeft,
  Check,
  ChevronDown,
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
  resolveDomainHex,
  type GraphCanvasHandle,
  type GraphDisplayConfig,
  type GraphForceConfig,
  type GraphLabelMode,
  type GraphLayoutMode,
  type GraphSizeMetric,
  type GraphVisualStyle,
} from '@/components/graph/GraphCanvas'

interface GraphSelectOption {
  value: string
  label: string
}

const SIZE_METRIC_OPTIONS: readonly GraphSelectOption[] = [
  { value: 'centrality', label: 'Centrality' },
  { value: 'utility', label: 'Outcome Utility' },
  { value: 'degree', label: 'Link Degree' },
]

/** Strictly 60/30/10 theme-matched toggle switch replacing native browser checkboxes in Knowledge Graph. */
function GraphToggleRow({
  label,
  checked,
  onToggle,
}: {
  label: string
  checked: boolean
  onToggle: () => void
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={onToggle}
      className="group flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[11.5px] text-[var(--fg)] transition-colors hover:bg-[var(--card)]/75"
    >
      <span className={cn('transition-colors', checked ? 'text-[var(--fg)]' : 'text-[var(--muted)]')}>
        {label}
      </span>
      <span
        aria-hidden="true"
        className={cn(
          'relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full border transition-colors duration-150',
          checked
            ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_24%,var(--surface))]'
            : 'border-[var(--border)] bg-[var(--bg)] group-hover:border-[var(--border-strong)]',
        )}
      >
        <span
          className={cn(
            'inline-block h-3 w-3 rounded-full transition-transform duration-150',
            checked
              ? 'translate-x-[15px] bg-[var(--accent)] shadow-[0_0_8px_color-mix(in_srgb,var(--accent)_45%,transparent)]'
              : 'translate-x-[2px] bg-[var(--muted)]/70',
          )}
        />
      </span>
    </button>
  )
}

/** Strictly 60/30/10 theme-matched custom select dropdown replacing native OS `<select>` menus. */
function GraphThemedSelect({
  value,
  options,
  placeholder = 'Select…',
  onChange,
  className,
  align = 'left',
}: {
  value: string
  options: readonly GraphSelectOption[]
  placeholder?: string
  onChange: (nextValue: string) => void
  className?: string
  align?: 'left' | 'right'
}) {
  const [open, setOpen] = useState(false)
  const containerRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const onPointerDown = (ev: MouseEvent) => {
      if (!containerRef.current?.contains(ev.target as Node)) setOpen(false)
    }
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape') setOpen(false)
    }
    document.addEventListener('mousedown', onPointerDown)
    document.addEventListener('keydown', onKeyDown)
    return () => {
      document.removeEventListener('mousedown', onPointerDown)
      document.removeEventListener('keydown', onKeyDown)
    }
  }, [open])

  const selectedLabel = options.find((opt) => opt.value === value)?.label ?? placeholder

  return (
    <div ref={containerRef} className={cn('relative', className)}>
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={cn(
          'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg border bg-[var(--card)] px-2.5 py-1.5 text-[11px] text-[var(--fg)] transition-colors',
          open
            ? 'border-[var(--accent)]/70 bg-[var(--surface)]'
            : 'border-[var(--border)] hover:border-[var(--border-strong)] hover:bg-[var(--surface)]/90',
        )}
      >
        <span className={cn('truncate', !value && 'text-[var(--muted)]')}>{selectedLabel}</span>
        <ChevronDown
          size={12}
          className={cn(
            'shrink-0 text-[var(--muted)] transition-transform duration-150',
            open && 'rotate-180 text-[var(--accent)]',
          )}
        />
      </button>
      {open ? (
        <div
          role="listbox"
          className={cn(
            'zenko-thin-scroll absolute top-full z-50 mt-1.5 max-h-56 min-w-full overflow-y-auto rounded-xl border border-[var(--border)] bg-[var(--surface)] p-1 shadow-[0_14px_34px_rgba(0,0,0,0.48)]',
            align === 'right' ? 'right-0' : 'left-0',
          )}
        >
          {options.map((opt) => {
            const active = opt.value === value
            return (
              <button
                key={opt.value || '__empty__'}
                type="button"
                role="option"
                aria-selected={active}
                onClick={() => {
                  onChange(opt.value)
                  setOpen(false)
                }}
                className={cn(
                  'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-[11.5px] transition-colors',
                  active
                    ? 'bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-medium text-[var(--accent)]'
                    : 'text-[var(--fg)] hover:bg-[var(--card)]',
                )}
              >
                <span className="truncate">{opt.label}</span>
                {active ? <Check size={12} className="shrink-0 text-[var(--accent)]" /> : null}
              </button>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

const DEFAULT_FORCES: GraphForceConfig = {
  centerForce: 0.35,
  repelForce: 280,
  linkForce: 0.14,
  linkDistance: 108,
  clusterForce: 0.22,
  frozen: false,
}

const DEFAULT_DISPLAY: GraphDisplayConfig = {
  graphStyle: 'universe',
  labelMode: 'hover_connected',
  showArrows: true,
  showLabels: true,
  showCommunityHulls: true,
  highlightSurprising: true,
  labelZoomThreshold: 0.72,
  sizeMetric: 'centrality',
  showGlow: true,
  showParticles: true,
  curvedLinks: false,
  showSpaceField: true,
}

const CONCEPT_KINDS = ['feature', 'module', 'pattern', 'config', 'decision', 'component'] as const
const RELATION_KINDS = [
  'related_to',
  'implements',
  'derived_from',
  'cites',
  'applies_to',
  'extends',
  'derives',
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

function ShapeBadge({ shape, color }: { shape: string; color?: string }) {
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
  return (
    <span
      className="font-mono text-[11px] leading-none"
      style={{ color: color || 'var(--accent)' }}
    >
      {glyph}
    </span>
  )
}

const SLOT_TO_GRAPH_LAYOUT: Record<
  NonNullable<ComponentSlots['knowledge_graph']>['default_layout'],
  GraphLayoutMode
> = {
  force: 'force',
  radial: 'radial',
  cluster: 'clusters',
  clusters: 'clusters',
}

const SLOT_TO_SIZE_METRIC: Record<
  NonNullable<ComponentSlots['knowledge_graph']>['size_metric'],
  GraphSizeMetric
> = {
  degree: 'degree',
  pagerank: 'centrality',
  centrality: 'centrality',
  uniform: 'utility',
}

export function KnowledgeGraphView({
  themeKey,
  graphSlot,
  toast,
  onBackToChat,
}: {
  themeKey: string
  graphSlot?: ComponentSlots['knowledge_graph']
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
  onBackToChat?: () => void
}) {
  const canvasRef = useRef<GraphCanvasHandle>(null)
  const [legendOpen, setLegendOpen] = useState(false)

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
    graphStyle: (graphSlot?.graph_style as GraphVisualStyle) || DEFAULT_DISPLAY.graphStyle,
    labelMode: (graphSlot?.label_mode as GraphLabelMode) || DEFAULT_DISPLAY.labelMode,
    showCommunityHulls: graphSlot?.show_community_hulls ?? DEFAULT_DISPLAY.showCommunityHulls,
    showArrows: graphSlot?.show_arrows ?? DEFAULT_DISPLAY.showArrows,
    showLabels: graphSlot?.show_labels ?? DEFAULT_DISPLAY.showLabels,
    showGlow: graphSlot?.show_glow ?? DEFAULT_DISPLAY.showGlow,
    showParticles: graphSlot?.show_particles ?? DEFAULT_DISPLAY.showParticles,
    curvedLinks: graphSlot?.curved_links ?? DEFAULT_DISPLAY.curvedLinks,
    showSpaceField: graphSlot?.show_space_field ?? DEFAULT_DISPLAY.showSpaceField,
    sizeMetric: graphSlot?.size_metric
      ? SLOT_TO_SIZE_METRIC[graphSlot.size_metric] || DEFAULT_DISPLAY.sizeMetric
      : DEFAULT_DISPLAY.sizeMetric,
  }))

  useEffect(() => {
    if (!graphSlot) return
    setLayoutMode(SLOT_TO_GRAPH_LAYOUT[graphSlot.default_layout] || 'force')
    setDisplay((prev) => ({
      ...prev,
      graphStyle: (graphSlot.graph_style as GraphVisualStyle) || prev.graphStyle,
      labelMode: (graphSlot.label_mode as GraphLabelMode) || prev.labelMode,
      showCommunityHulls: graphSlot.show_community_hulls,
      showArrows: graphSlot.show_arrows,
      showLabels: graphSlot.show_labels,
      showGlow: graphSlot.show_glow ?? prev.showGlow,
      showParticles: graphSlot.show_particles ?? prev.showParticles,
      curvedLinks: graphSlot.curved_links ?? prev.curvedLinks,
      showSpaceField: graphSlot.show_space_field ?? prev.showSpaceField,
      sizeMetric: SLOT_TO_SIZE_METRIC[graphSlot.size_metric] || prev.sizeMetric,
    }))
  }, [
    graphSlot?.graph_style,
    graphSlot?.label_mode,
    graphSlot?.default_layout,
    graphSlot?.size_metric,
    graphSlot?.show_community_hulls,
    graphSlot?.show_arrows,
    graphSlot?.show_labels,
    graphSlot?.show_glow,
    graphSlot?.show_particles,
    graphSlot?.curved_links,
    graphSlot?.show_space_field,
  ])

  // Obsidian Global vs Local Graph Mode
  const [scopeMode, setScopeMode] = useState<'global' | 'local'>('global')
  const [localCenterId, setLocalCenterId] = useState<string | null>(null)
  const [localDepth, setLocalDepth] = useState<1 | 2 | 3>(1)

  // Minimal floating popover & on-demand Inspector (closed by default so canvas breathes!)
  const [leftOpen, setLeftOpen] = useState(false)
  const [leftTab, setLeftTab] = useState<'controls' | 'insights'>('controls')
  const [inspectorOpen, setInspectorOpen] = useState(false)
  const [hoveredEdge, setHoveredEdge] = useState<KnowledgeGraphEdge | null>(null)
  const [searchQuery, setSearchQuery] = useState('')
  const [searchOpen, setSearchOpen] = useState(false)
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null)
  const [spotlightNodeIds, setSpotlightNodeIds] = useState<Set<string>>(() => new Set())
  const isLightTheme =
    typeof document !== 'undefined' && document.documentElement.dataset.mode === 'light'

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

  const hudStyle = graphSlot?.hud_style || 'floating_cards'
  const hudPillClass =
    hudStyle === 'bordered_panel'
      ? 'rounded-[var(--radius-sm)] border-[var(--border-strong)] bg-[var(--surface)] shadow-none'
      : hudStyle === 'minimal_strip' || hudStyle === 'compact_strip'
        ? 'rounded-full border-[var(--border)]/60 bg-[var(--bg)]/80 shadow-none backdrop-blur-sm'
        : 'rounded-full border-[var(--border)]/80 bg-[var(--surface)]/82 shadow-sm backdrop-blur-md'

  return (
    <div
      data-graph-hud={hudStyle}
      data-fullscreen-page="knowledge_graph"
      className="relative h-full min-h-0 w-full flex-1 overflow-hidden bg-[var(--bg)] text-[var(--fg)]"
    >
      {/* Full-Bleed Cosmic 60 FPS Canvas Viewport */}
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
          if (!n) setInspectorOpen(false)
          setSpotlightNodeIds(new Set())
        }}
        onHoverEdgeChange={setHoveredEdge}
        onDoubleClickNode={enterLocalGraph}
      />

      {/* Top-Left Ultra-Minimal Navigation, Expanding Search & Display Trigger */}
      <div
        data-slot="graph-hud-top-left"
        className="pointer-events-none absolute left-4 top-4 z-20 flex items-center gap-1.5"
      >
        {onBackToChat && (
          <button
            type="button"
            onClick={onBackToChat}
            title="Back to Chat"
            aria-label="Back to Chat"
            className={cn(
              'pointer-events-auto flex h-8 w-8 cursor-pointer items-center justify-center border text-[var(--muted)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]',
              hudPillClass,
            )}
          >
            <ArrowLeft size={13.5} />
          </button>
        )}

        {/* Expanding Search Pill */}
        <div className="pointer-events-auto relative">
          <Search
            size={12.5}
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--muted)]"
          />
          <input
            type="text"
            value={searchQuery}
            onFocus={() => setSearchOpen(true)}
            onBlur={() => window.setTimeout(() => setSearchOpen(false), 160)}
            onChange={(e) => {
              setSearchQuery(e.target.value)
              setSearchOpen(true)
            }}
            placeholder="Search graph…"
            aria-label="Search knowledge graph"
            className={cn(
              'h-8 w-40 border pl-8 pr-6 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/80 transition-[width,border-color] duration-200 focus:w-60 focus:border-[var(--accent)] focus:outline-none',
              hudPillClass,
            )}
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => {
                setSearchQuery('')
                setSearchOpen(false)
              }}
              aria-label="Clear search"
              className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X size={11.5} />
            </button>
          )}
          {searchOpen && searchResults.length > 0 && (
            <div className="absolute left-0 top-10 z-40 max-h-72 w-80 overflow-y-auto rounded-2xl border border-[var(--border)]/85 bg-[var(--surface)]/95 p-1.5 shadow-2xl backdrop-blur-md">
              {searchResults.map((n) => {
                const domColor = resolveDomainHex(n.domain, isLightTheme)
                return (
                  <button
                    key={n.id}
                    type="button"
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() => focusAndSelect(n.id)}
                    className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span
                          className="h-2 w-2 shrink-0 rounded-full"
                          style={{ backgroundColor: domColor }}
                        />
                        <ShapeBadge shape={n.shape} color={domColor} />
                        <span className="truncate text-[12px] font-medium text-[var(--fg)]">
                          {n.label}
                        </span>
                      </div>
                      <div className="truncate pl-3.5 font-mono text-[10px] text-[var(--muted)]">
                        {n.id}
                      </div>
                    </div>
                    <span className="shrink-0 rounded-full border border-[var(--border)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                      {n.domain.replace('_', ' ')}
                    </span>
                  </button>
                )
              })}
            </div>
          )}
        </div>

        {/* Display, Scope & Filters Popover Trigger */}
        <button
          type="button"
          onClick={() => setLeftOpen((v) => !v)}
          className={cn(
            'pointer-events-auto flex h-8 cursor-pointer items-center gap-1.5 border px-2.5 text-[11.5px] font-medium transition-colors',
            hudPillClass,
            leftOpen
              ? 'border-[var(--accent)]/60 bg-[var(--accent)]/14 text-[var(--accent)]'
              : 'text-[var(--muted)] hover:text-[var(--fg)]',
          )}
          title="Display, Scope, Layout, Filters & Insights"
        >
          <SlidersHorizontal size={12.5} />
          <span className="hidden sm:inline">Display</span>
        </button>

        {/* Active Local-Scope Chip (only appears when focused on local neighborhood) */}
        {scopeMode === 'local' && (
          <div className="pointer-events-auto flex h-8 items-center gap-1 rounded-full border border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_12%,var(--surface))] px-2.5 font-mono text-[10.5px] text-[var(--accent)] backdrop-blur-md">
            <span>Local · {localDepth}h</span>
            <button
              type="button"
              onClick={() => {
                setScopeMode('global')
                window.setTimeout(() => canvasRef.current?.fitView(), 120)
              }}
              aria-label="Return to global graph"
              className="ml-0.5 cursor-pointer opacity-75 hover:opacity-100"
            >
              <X size={11} />
            </button>
          </div>
        )}
      </div>

      {/* Top-Center Minimal Graph Visual Style Switcher (Zero Overlap) */}
      <div
        data-slot="graph-style-switcher"
        className={cn(
          'pointer-events-auto absolute left-1/2 top-4 z-20 hidden -translate-x-1/2 items-center border p-0.5 text-[11px] lg:flex',
          hudPillClass,
        )}
      >
        {(
          [
            ['universe', 'Universe'],
            ['flowchart', 'Flowchart'],
            ['obsidian', 'Obsidian'],
            ['neural_circuit', 'Circuit'],
          ] as const
        ).map(([styleId, label]) => (
          <button
            key={styleId}
            type="button"
            onClick={() => {
              setDisplay((d) => ({ ...d, graphStyle: styleId }))
              window.setTimeout(() => canvasRef.current?.fitView(), 180)
            }}
            className={cn(
              'cursor-pointer rounded-full px-2.5 py-1 transition-colors',
              display.graphStyle === styleId
                ? 'bg-[var(--accent)] font-medium text-[var(--primary-fg)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            {label}
          </button>
        ))}
      </div>

      {/* Top-Right Compact Stats + Add Concept (Clear of Right Dock) */}
      <div
        data-slot="graph-hud-top-right"
        className="pointer-events-none absolute right-20 top-4 z-20 flex items-center gap-1.5"
      >
        {snapshot && (
          <div
            title={`${visibleNodes.length} nodes · ${visibleEdges.length} edges · ${snapshot.god_nodes.length} hubs`}
            className={cn(
              'pointer-events-auto hidden h-8 items-center gap-1.5 border px-2.5 font-mono text-[10.5px] text-[var(--muted)] tabular-nums md:flex',
              hudPillClass,
            )}
          >
            <span>{visibleNodes.length}</span>
            <span className="opacity-35">/</span>
            <span>{visibleEdges.length}</span>
            {snapshot.god_nodes.length > 0 && (
              <>
                <span className="opacity-35">·</span>
                <span className="text-[var(--accent)]">{snapshot.god_nodes.length}h</span>
              </>
            )}
          </div>
        )}

        <button
          type="button"
          onClick={() => setConceptModalOpen(true)}
          className={cn(
            'pointer-events-auto flex h-8 cursor-pointer items-center gap-1 border border-[var(--accent)]/45 px-2.5 text-[11.5px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
            hudPillClass,
          )}
        >
          <Plus size={12.5} />
          <span className="hidden sm:inline">Concept</span>
        </button>

        <button
          type="button"
          onClick={() => void fetchGraph()}
          disabled={loading}
          title="Refresh unified graph"
          aria-label="Refresh unified graph"
          className={cn(
            'pointer-events-auto flex h-8 w-8 cursor-pointer items-center justify-center border text-[var(--muted)] transition-colors hover:text-[var(--fg)] disabled:opacity-40',
            hudPillClass,
          )}
        >
          <RefreshCw size={12.5} className={loading ? 'animate-spin' : ''} />
        </button>
      </div>

      {/* Active Shortest Path Floating Banner */}
      {pathResult?.found && (
        <div className="absolute left-1/2 top-14 z-20 flex max-w-xl -translate-x-1/2 items-center gap-2 rounded-full border border-[var(--accent)]/60 bg-[var(--surface)]/92 px-3.5 py-1.5 text-[11.5px] shadow-xl backdrop-blur-md">
          <Route size={13.5} className="shrink-0 text-[var(--accent)]" />
          <span className="shrink-0 font-medium">
            Path ({pathResult.hops} hop{pathResult.hops === 1 ? '' : 's'}):
          </span>
          <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
            {pathResult.node_ids.map((id) => nodeMap.get(id)?.label ?? id).join(' → ')}
          </span>
          <button
            type="button"
            onClick={() => {
              setPathResult(null)
              setPathTargetId('')
            }}
            className="ml-1 shrink-0 cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
          >
            <X size={13} />
          </button>
        </div>
      )}

      {/* Floating Glass Display, Filters & Insights Popover (Closed by default) */}
      {leftOpen && (
        <aside className="absolute left-3.5 top-14 z-30 flex max-h-[calc(100%-5rem)] w-80 flex-col overflow-hidden rounded-2xl border border-[var(--border)]/85 bg-[var(--surface)]/94 shadow-2xl backdrop-blur-md">
          <div className="flex items-center justify-between border-b border-[var(--border)] px-2 py-1.5">
            <div className="grid flex-1 grid-cols-2 gap-1">
              <button
                type="button"
                onClick={() => setLeftTab('controls')}
                className={cn(
                  'cursor-pointer rounded-lg py-1.5 text-[11.5px] font-medium transition-colors',
                  leftTab === 'controls'
                    ? 'bg-[var(--card)] text-[var(--fg)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Display &amp; Filters
              </button>
              <button
                type="button"
                onClick={() => setLeftTab('insights')}
                className={cn(
                  'cursor-pointer rounded-lg py-1.5 text-[11.5px] font-medium transition-colors',
                  leftTab === 'insights'
                    ? 'bg-[var(--card)] text-[var(--accent)] shadow-xs'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                Insights &amp; Forces
              </button>
            </div>
            <button
              type="button"
              onClick={() => setLeftOpen(false)}
              className="ml-1.5 cursor-pointer rounded-lg p-1.5 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Close panel"
            >
              <X size={13} />
            </button>
          </div>

          <div className="flex-1 space-y-4 overflow-y-auto p-3.5 text-[11.5px]">
            {leftTab === 'controls' ? (
              <>
                {/* Scope & Layout inside Display Popover */}
                <section className="space-y-1.5 border-b border-[var(--border)]/65 pb-3">
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Scope &amp; Layout
                  </span>
                  <div className="grid grid-cols-2 gap-1 pt-0.5">
                    <button
                      type="button"
                      onClick={() => {
                        setScopeMode('global')
                        window.setTimeout(() => canvasRef.current?.fitView(), 120)
                      }}
                      className={cn(
                        'cursor-pointer rounded-lg border px-2 py-1 text-[11px] transition-colors',
                        scopeMode === 'global'
                          ? 'border-[var(--accent)] bg-[var(--accent)]/14 font-medium text-[var(--accent)]'
                          : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      Global Graph
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        const center =
                          selectedNodeId || snapshot?.god_nodes[0] || snapshot?.nodes[0]?.id || null
                        if (center) {
                          setLocalCenterId(center)
                          setSelectedNodeId(center)
                          setScopeMode('local')
                          window.setTimeout(() => canvasRef.current?.fitView(), 120)
                        }
                      }}
                      className={cn(
                        'cursor-pointer rounded-lg border px-2 py-1 text-[11px] transition-colors',
                        scopeMode === 'local'
                          ? 'border-[var(--accent)] bg-[var(--accent)]/14 font-medium text-[var(--accent)]'
                          : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      Local ({localDepth}h)
                    </button>
                  </div>
                  {scopeMode === 'local' && (
                    <div className="flex items-center justify-between pt-0.5">
                      <span className="text-[11px] text-[var(--muted)]">Local Hop Depth</span>
                      <div className="flex items-center gap-1">
                        {([1, 2, 3] as const).map((d) => (
                          <button
                            key={d}
                            type="button"
                            onClick={() => setLocalDepth(d)}
                            className={cn(
                              'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[10px]',
                              localDepth === d
                                ? 'border-[var(--accent)] bg-[var(--accent)]/14 text-[var(--accent)]'
                                : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
                            )}
                          >
                            {d}h
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  <div className="grid grid-cols-3 gap-1 pt-1">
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
                          'cursor-pointer rounded-lg border px-2 py-1 text-[11px] transition-colors',
                          layoutMode === m
                            ? 'border-[var(--accent)] bg-[var(--accent)]/14 font-medium text-[var(--accent)]'
                            : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </section>

                {/* Cosmic Visual Style Toggles */}
                <section className="space-y-1.5">
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Graph Style &amp; Name Visibility
                  </span>
                  <div className="grid grid-cols-2 gap-1 pt-0.5 pb-1.5">
                    {(
                      [
                        ['universe', 'Universe'],
                        ['flowchart', 'Flowchart'],
                        ['obsidian', 'Obsidian'],
                        ['neural_circuit', 'Circuit'],
                      ] as const
                    ).map(([styleId, label]) => (
                      <button
                        key={styleId}
                        type="button"
                        onClick={() => setDisplay((d) => ({ ...d, graphStyle: styleId }))}
                        className={cn(
                          'cursor-pointer rounded-lg border px-2 py-1 text-[11px] transition-colors',
                          display.graphStyle === styleId
                            ? 'border-[var(--accent)] bg-[var(--accent)]/14 font-medium text-[var(--accent)]'
                            : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <div className="grid grid-cols-2 gap-1 pb-2">
                    {(
                      [
                        ['hover_connected', 'Hover Names'],
                        ['hubs_only', 'Hubs + Hover'],
                        ['always', 'All Names'],
                        ['none', 'No Names'],
                      ] as const
                    ).map(([lm, label]) => (
                      <button
                        key={lm}
                        type="button"
                        onClick={() =>
                          setDisplay((d) => ({
                            ...d,
                            labelMode: lm,
                            showLabels: lm !== 'none',
                          }))
                        }
                        className={cn(
                          'cursor-pointer rounded-lg border px-2 py-1 text-[11px] transition-colors',
                          display.labelMode === lm
                            ? 'border-[var(--accent)] bg-[var(--accent)]/14 font-medium text-[var(--accent)]'
                            : 'border-[var(--border)]/70 text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        {label}
                      </button>
                    ))}
                  </div>

                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Visual Atmosphere
                  </span>
                  <div className="space-y-0.5 pt-0.5">
                    {(
                      [
                        ['Node Glow & Halos', display.showGlow, () => setDisplay((d) => ({ ...d, showGlow: !d.showGlow }))],
                        ['Flowing Relation Pulses', display.showParticles, () => setDisplay((d) => ({ ...d, showParticles: !d.showParticles }))],
                        ['Curved Connections', display.curvedLinks, () => setDisplay((d) => ({ ...d, curvedLinks: !d.curvedLinks }))],
                        ['Cosmic Starfield', display.showSpaceField, () => setDisplay((d) => ({ ...d, showSpaceField: !d.showSpaceField }))],
                        ['Community Nebulae', display.showCommunityHulls, () => setDisplay((d) => ({ ...d, showCommunityHulls: !d.showCommunityHulls }))],
                        ['Directional Arrows', display.showArrows, () => setDisplay((d) => ({ ...d, showArrows: !d.showArrows }))],
                        ['Node Labels', display.showLabels, () => setDisplay((d) => ({ ...d, showLabels: !d.showLabels }))],
                        ['Accent Surprising Bridges', display.highlightSurprising, () => setDisplay((d) => ({ ...d, highlightSurprising: !d.highlightSurprising }))],
                      ] as const
                    ).map(([label, checked, toggle]) => (
                      <GraphToggleRow key={label} label={label} checked={checked} onToggle={toggle} />
                    ))}
                  </div>
                  <div className="flex items-center justify-between gap-2 pt-1.5">
                    <span className="text-[11px] text-[var(--muted)]">Size Nodes By</span>
                    <GraphThemedSelect
                      value={display.sizeMetric}
                      options={SIZE_METRIC_OPTIONS}
                      align="right"
                      className="w-[144px]"
                      onChange={(next) =>
                        setDisplay((d) => ({
                          ...d,
                          sizeMetric: next as GraphSizeMetric,
                        }))
                      }
                    />
                  </div>
                </section>

                {/* Domains Filter */}
                <section className="space-y-2 border-t border-[var(--border)] pt-3">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      Entity Domains
                    </span>
                    <div className="flex gap-2 font-mono text-[10px]">
                      <button
                        type="button"
                        onClick={() =>
                          setEnabledDomains(new Set((snapshot?.domains ?? []).map((d) => d.id)))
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
                      const domHex = resolveDomainHex(dom.id, isLightTheme)
                      return (
                        <button
                          key={dom.id}
                          type="button"
                          onClick={() => toggleDomain(dom.id)}
                          className={cn(
                            'flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] transition-colors',
                            active
                              ? 'border-[var(--border)] bg-[var(--card)] text-[var(--fg)]'
                              : 'border-[var(--border)]/50 bg-transparent text-[var(--muted)] opacity-50 hover:opacity-90',
                          )}
                        >
                          <span
                            className="h-2 w-2 rounded-full"
                            style={{ backgroundColor: domHex }}
                          />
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
                            'flex cursor-pointer flex-col items-start rounded-lg border px-2 py-1.5 transition-colors',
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

                  <div className="space-y-0.5 pt-1">
                    {(
                      [
                        ['Include Code Subsystems', includeCode, () => setIncludeCode((v) => !v)],
                        ['Infer Cross-Domain Bridges', includeInferred, () => setIncludeInferred((v) => !v)],
                        ['Show Orphan Nodes', showOrphans, () => setShowOrphans((v) => !v)],
                        ['Surprising Bridges Only', surprisingOnly, () => setSurprisingOnly((v) => !v)],
                      ] as const
                    ).map(([label, checked, toggle]) => (
                      <GraphToggleRow key={label} label={label} checked={checked} onToggle={toggle} />
                    ))}
                  </div>
                </section>
              </>
            ) : (
              /* Insights & Physics Tab */
              <div className="space-y-4">
                {activeCommunityId !== null && (
                  <div className="flex items-center justify-between rounded-xl border border-[var(--accent)]/60 bg-[var(--accent)]/10 px-2.5 py-1.5 text-[11px] text-[var(--accent)]">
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
                        const domHex = resolveDomainHex(n.domain, isLightTheme)
                        return (
                          <button
                            key={uri}
                            type="button"
                            onClick={() => focusAndSelect(uri)}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5 text-left transition-colors hover:border-[var(--accent)]/60"
                          >
                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5">
                                <span
                                  className="h-2 w-2 shrink-0 rounded-full"
                                  style={{ backgroundColor: domHex }}
                                />
                                <span className="truncate font-medium text-[var(--fg)]">
                                  {n.label}
                                </span>
                              </div>
                              <div className="pl-3.5 font-mono text-[9.5px] text-[var(--muted)]">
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
                    {(snapshot?.communities ?? []).slice(0, 10).map((c) => {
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
                            'flex w-full cursor-pointer flex-col gap-0.5 rounded-xl border px-2.5 py-1.5 text-left transition-colors',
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
                            {c.internal_edges} internal · {Math.round(c.cohesion * 100)}% cohesion
                          </div>
                        </button>
                      )
                    })}
                  </div>
                </section>

                {/* Surprising Bridges */}
                <section className="space-y-1.5 border-t border-[var(--border)] pt-3">
                  <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    <Sparkles size={11} className="text-[var(--accent)]" />
                    <span>Surprising Bridges ({snapshot?.surprising_bridges.length ?? 0})</span>
                  </div>
                  {(snapshot?.surprising_bridges ?? []).length === 0 ? (
                    <p className="text-[11px] text-[var(--muted)]">
                      Enable inferred bridges or link across domains to reveal cross-cluster paths.
                    </p>
                  ) : (
                    <div className="space-y-1.5">
                      {(snapshot?.surprising_bridges ?? []).slice(0, 8).map((br, i) => (
                        <button
                          key={`${br.from}-${br.to}-${i}`}
                          type="button"
                          onClick={() => {
                            setSpotlightNodeIds(new Set([br.from, br.to]))
                            setSelectedNodeId(br.from)
                            canvasRef.current?.focusNode(br.from)
                          }}
                          className="flex w-full cursor-pointer flex-col gap-0.5 rounded-xl border border-[var(--border)] bg-[var(--card)] p-2 text-left transition-colors hover:border-[var(--accent)]/60"
                        >
                          <span className="font-mono text-[9.5px] uppercase text-[var(--accent)]">
                            {br.confidence} · C#{br.from_community}↔C#{br.to_community}
                          </span>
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

                {/* Physics Forces */}
                <section className="space-y-2.5 border-t border-[var(--border)] pt-3">
                  <div className="flex items-center justify-between">
                    <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                      Physics Forces
                    </span>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setForces((f) => ({ ...f, frozen: !f.frozen }))}
                        className="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]"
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
                        className="cursor-pointer rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--accent)]"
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
              </div>
            )}
          </div>
        </aside>
      )}

      {/* Bottom-Left Floating Quick Entity Card (or Hovered Edge Readout) */}
      {selectedNode && !inspectorOpen ? (
        <div className="absolute bottom-4 left-3.5 z-20 w-80 max-w-[calc(100%-2rem)] rounded-2xl border border-[var(--border)]/85 bg-[var(--surface)]/92 p-3.5 shadow-2xl backdrop-blur-md">
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-1.5">
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                  style={{ backgroundColor: resolveDomainHex(selectedNode.domain, isLightTheme) }}
                />
                <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  {selectedNode.domain.replace('_', ' ')}
                </span>
                {selectedNode.is_god_node && (
                  <span className="rounded-full bg-[var(--accent)]/15 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-[var(--accent)]">
                    HUB
                  </span>
                )}
              </div>
              <h2 className="mt-1 truncate text-[13.5px] font-semibold text-[var(--fg)]">
                {selectedNode.label}
              </h2>
            </div>
            <button
              type="button"
              onClick={() => setSelectedNodeId(null)}
              className="cursor-pointer rounded-lg p-1 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <X size={13} />
            </button>
          </div>

          {selectedNode.summary_l0 && (
            <p className="mt-1.5 line-clamp-2 text-[11.5px] leading-relaxed text-[var(--muted)]">
              {selectedNode.summary_l0}
            </p>
          )}

          <div className="mt-2.5 flex items-center justify-between gap-2 border-t border-[var(--border)]/70 pt-2.5">
            <span className="font-mono text-[10px] text-[var(--muted)] tabular-nums">
              {selectedNode.degree} links · {selectedNode.utility_score.toFixed(1)}x · C#{selectedNode.community_id}
            </span>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => enterLocalGraph(selectedNode)}
                className="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/60"
              >
                <Focus size={11} className="text-[var(--accent)]" />
                Local
              </button>
              <button
                type="button"
                onClick={() => setInspectorOpen(true)}
                className="cursor-pointer rounded-full bg-[var(--accent)] px-2.5 py-1 text-[10.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
              >
                Inspect →
              </button>
            </div>
          </div>
        </div>
      ) : hoveredEdge && !selectedNode ? (
        <div className="pointer-events-none absolute bottom-4 left-3.5 z-20 max-w-sm rounded-2xl border border-[var(--border)]/80 bg-[var(--surface)]/90 px-3.5 py-2.5 shadow-xl backdrop-blur-md">
          <div className="flex items-center gap-1.5 font-mono text-[9.5px] uppercase tracking-wider">
            <span className="text-[var(--accent)]">{hoveredEdge.kind.replace(/_/g, ' ')}</span>
            <span className="text-[var(--muted)]">· {hoveredEdge.confidence}</span>
          </div>
          <div className="mt-0.5 truncate text-[12px] font-medium text-[var(--fg)]">
            {nodeMap.get(hoveredEdge.from)?.label ?? hoveredEdge.from} →{' '}
            {nodeMap.get(hoveredEdge.to)?.label ?? hoveredEdge.to}
          </div>
          {hoveredEdge.reason && (
            <p className="mt-0.5 line-clamp-1 text-[11px] text-[var(--muted)]">
              {hoveredEdge.reason}
            </p>
          )}
        </div>
      ) : null}

      {/* Bottom-Left: Quick Selected Card, Hovered Edge, or Minimal Collapsible Domains Legend */}
      {!selectedNode && !hoveredEdge && (snapshot?.domains ?? []).length > 0 && (
        <div
          data-slot="graph-legend-dock"
          className="absolute bottom-4 left-4 z-20 flex flex-col items-start gap-2"
        >
          {legendOpen && (
            <div className="flex max-w-xs flex-wrap items-center gap-1 rounded-2xl border border-[var(--border)]/80 bg-[var(--surface)]/92 p-2 shadow-xl backdrop-blur-md">
              {(snapshot?.domains ?? [])
                .filter((d) => d.count > 0)
                .map((dom) => {
                  const active = enabledDomains.has(dom.id)
                  const hex = resolveDomainHex(dom.id, isLightTheme)
                  return (
                    <button
                      key={dom.id}
                      type="button"
                      onClick={() => toggleDomain(dom.id)}
                      className={cn(
                        'flex cursor-pointer items-center gap-1.5 rounded-full px-2 py-0.5 text-[10.5px] transition-all',
                        active
                          ? 'text-[var(--fg)] hover:bg-[var(--card)]'
                          : 'text-[var(--muted)] opacity-40 hover:opacity-80',
                      )}
                      title={`${active ? 'Hide' : 'Show'} ${dom.label} (${dom.count})`}
                    >
                      <span
                        className="h-2 w-2 rounded-full"
                        style={{
                          backgroundColor: hex,
                          boxShadow: active && display.showGlow ? `0 0 6px ${hex}` : undefined,
                        }}
                      />
                      <span>{dom.label}</span>
                      <span className="font-mono text-[9.5px] text-[var(--muted)] tabular-nums">
                        {dom.count}
                      </span>
                    </button>
                  )
                })}
            </div>
          )}
          <button
            type="button"
            data-slot="graph-legend-toggle"
            onClick={() => setLegendOpen((v) => !v)}
            className={cn(
              'flex h-8 cursor-pointer items-center gap-2 border px-2.5 text-[11px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
              hudPillClass,
              legendOpen && 'border-[var(--accent)]/55 text-[var(--fg)]',
            )}
          >
            <span className="flex items-center -space-x-1">
              {(snapshot?.domains ?? [])
                .filter((d) => d.count > 0 && enabledDomains.has(d.id))
                .slice(0, 5)
                .map((dom) => (
                  <span
                    key={dom.id}
                    className="h-2 w-2 rounded-full ring-1 ring-[var(--bg)]"
                    style={{ backgroundColor: resolveDomainHex(dom.id, isLightTheme) }}
                  />
                ))}
            </span>
            <span className="font-mono text-[10.5px]">
              Domains · {(snapshot?.domains ?? []).filter((d) => d.count > 0).length}
            </span>
          </button>
        </div>
      )}

      {/* Bottom-Right Minimal Canvas Zoom & Export Controls (Clear of Right Dock) */}
      {!inspectorOpen && (
        <div
          data-slot="graph-zoom-dock"
          className={cn(
            'pointer-events-auto absolute bottom-4 right-20 z-20 flex items-center gap-0.5 border p-1',
            hudPillClass,
          )}
        >
          <button
            type="button"
            onClick={() => canvasRef.current?.zoomBy(0.84)}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            title="Zoom out"
          >
            <ZoomOut size={12.5} />
          </button>
          <button
            type="button"
            onClick={() => canvasRef.current?.fitView()}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            title="Fit graph to screen"
          >
            <Maximize2 size={12} />
          </button>
          <button
            type="button"
            onClick={() => canvasRef.current?.zoomBy(1.18)}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            title="Zoom in"
          >
            <ZoomIn size={12.5} />
          </button>
          <div className="mx-0.5 h-3.5 w-px bg-[var(--border)]/75" />
          <button
            type="button"
            onClick={() => canvasRef.current?.reheat()}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)]"
            title="Re-settle layout"
          >
            <Compass size={12.5} />
          </button>
          <button
            type="button"
            onClick={downloadGraphReport}
            disabled={!reportMd}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-40"
            title="Download GRAPH_REPORT.md"
          >
            <FileText size={12} />
          </button>
          <button
            type="button"
            onClick={() => canvasRef.current?.exportPng()}
            className="flex h-6.5 w-6.5 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            title="Export PNG snapshot"
          >
            <Download size={12} />
          </button>
        </div>
      )}

      {/* On-Demand Right Slide-Over Full Node Inspector */}
      {selectedNode && inspectorOpen && (
        <aside className="absolute inset-y-3.5 right-20 z-30 flex w-88 max-w-[calc(100%-6rem)] flex-col overflow-hidden rounded-2xl border border-[var(--border)]/85 bg-[var(--surface)]/95 shadow-2xl backdrop-blur-md">
          <div className="flex items-start justify-between gap-2 border-b border-[var(--border)] p-3.5">
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-1.5">
                <span
                  className="h-2.5 w-2.5 shrink-0 rounded-full"
                  style={{ backgroundColor: resolveDomainHex(selectedNode.domain, isLightTheme) }}
                />
                <ShapeBadge
                  shape={selectedNode.shape}
                  color={resolveDomainHex(selectedNode.domain, isLightTheme)}
                />
                <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--accent)]">
                  {selectedNode.domain.replace('_', ' ')}
                </span>
                <span className="rounded-full border border-[var(--border)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
                  {selectedNode.subtype}
                </span>
                {selectedNode.is_god_node && (
                  <span className="rounded-full bg-[var(--accent)]/15 px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--accent)]">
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
              onClick={() => setInspectorOpen(false)}
              className="cursor-pointer rounded-lg p-1 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
              title="Close Inspector"
            >
              <X size={14} />
            </button>
          </div>

          <div className="flex-1 space-y-3.5 overflow-y-auto p-3.5 text-[12px]">
            {/* Metrics & Quick Actions */}
            <div className="grid grid-cols-3 gap-1.5 font-mono text-[10.5px]">
              <div className="rounded-xl border border-[var(--border)] bg-[var(--card)] p-2">
                <div className="text-[9.5px] text-[var(--muted)]">DEGREE</div>
                <div className="mt-0.5 font-semibold tabular-nums">
                  {selectedNode.degree} ({selectedNode.in_degree}↓/{selectedNode.out_degree}↑)
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border)] bg-[var(--card)] p-2">
                <div className="text-[9.5px] text-[var(--muted)]">UTILITY</div>
                <div className="mt-0.5 font-semibold text-[var(--accent)] tabular-nums">
                  {selectedNode.utility_score.toFixed(2)}x
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border)] bg-[var(--card)] p-2">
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
                className="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] hover:border-[var(--accent)]/60"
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
                className="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] hover:border-[var(--accent)]/60"
              >
                <Layers size={12} />
                Isolate C#{selectedNode.community_id}
              </button>
            </div>

            {/* Shortest Path Picker */}
            <div className="space-y-1.5 rounded-xl border border-[var(--border)] bg-[var(--card)] p-2.5">
              <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                <Route size={11} className="text-[var(--accent)]" />
                <span>Shortest Path To...</span>
              </div>
              <GraphThemedSelect
                value={pathTargetId}
                placeholder="Select destination node..."
                options={[
                  { value: '', label: 'Select destination node...' },
                  ...(snapshot?.nodes ?? [])
                    .filter((n) => n.id !== selectedNode.id)
                    .slice(0, 120)
                    .map((n) => ({ value: n.id, label: `[${n.domain}] ${n.label}` })),
                ]}
                onChange={(next) => void runShortestPath(next)}
              />
            </div>

            {/* MegaMemory Why-It-Exists Rationale */}
            {selectedNode.why_exists && (
              <div className="rounded-xl border border-[var(--accent)]/40 bg-[var(--accent)]/8 p-2.5">
                <div className="font-mono text-[9.5px] uppercase tracking-wider text-[var(--accent)]">
                  Why It Exists
                </div>
                <p className="mt-1 text-[11.5px] leading-relaxed text-[var(--fg)]">
                  {selectedNode.why_exists}
                </p>
              </div>
            )}

            {/* Progressive L0 / L1 / L2 Reader */}
            <div className="space-y-1.5 rounded-xl border border-[var(--border)] bg-[var(--card)] p-2.5">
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
                        'cursor-pointer rounded-md px-1.5 py-0.5 font-mono text-[10px] uppercase',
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
                    className="flex items-center justify-between gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5"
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
                    className="flex items-center justify-between gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--card)] px-2.5 py-1.5"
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
            <div className="space-y-1.5 rounded-xl border border-[var(--border)] bg-[var(--card)] p-2.5">
              <div className="flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                <Link2 size={11} className="text-[var(--accent)]" />
                <span>Add Explicit Link (EXTRACTED)</span>
              </div>
              <GraphThemedSelect
                value={linkTargetUri}
                placeholder="Target entity..."
                options={[
                  { value: '', label: 'Target entity...' },
                  ...(snapshot?.nodes ?? [])
                    .filter((n) => n.id !== selectedNode.id)
                    .slice(0, 120)
                    .map((n) => ({ value: n.id, label: `[${n.domain}] ${n.label}` })),
                ]}
                onChange={setLinkTargetUri}
              />
              <div className="flex gap-1.5">
                <GraphThemedSelect
                  value={linkKind}
                  options={RELATION_KINDS.map((rk) => ({ value: rk, label: rk }))}
                  className="w-[120px] shrink-0 font-mono"
                  onChange={setLinkKind}
                />
                <input
                  type="text"
                  value={linkReason}
                  onChange={(e) => setLinkReason(e.target.value)}
                  placeholder="Reason..."
                  className="min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11px] text-[var(--fg)]"
                />
              </div>
              <button
                type="button"
                onClick={() => void handleCreateLink()}
                disabled={!linkTargetUri}
                className="w-full cursor-pointer rounded-lg bg-[var(--accent)] py-1.5 text-[11px] font-medium text-[var(--primary-fg)] disabled:opacity-40"
              >
                Persist Link
              </button>
            </div>
          </div>
        </aside>
      )}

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
                <GraphThemedSelect
                  value={conceptKind}
                  options={CONCEPT_KINDS.map((k) => ({ value: k, label: k }))}
                  align="right"
                  className="w-[126px] shrink-0 font-mono"
                  onChange={setConceptKind}
                />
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
              <GraphThemedSelect
                value={conceptParent}
                placeholder="Optional parent node (hierarchy)..."
                options={[
                  { value: '', label: 'Optional parent node (hierarchy)...' },
                  ...(snapshot?.nodes ?? [])
                    .slice(0, 100)
                    .map((n) => ({ value: n.id, label: `[${n.domain}] ${n.label}` })),
                ]}
                onChange={setConceptParent}
              />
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
