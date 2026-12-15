/**
 * High-performance 60 FPS Cosmic HTML5 Canvas Force-Directed Knowledge Graph Engine.
 *
 * Synthesizes Zenko's Graphify communities, MegaMemory rationale, and Obsidian local/global depth
 * with luminous domain colors (dark/light harmonized), radial constellation nebulas, smooth
 * source-to-target gradient connections, flowing pulse particles, edge hover inspection, and
 * Zenko's signature geometric node shapes.
 */
import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
} from 'react'
import type {
  KnowledgeGraphCommunity,
  KnowledgeGraphEdge,
  KnowledgeGraphNode,
  KnowledgeNodeDomain,
} from '@/lib/types'

export type GraphLayoutMode = 'force' | 'clusters' | 'radial'
export type GraphSizeMetric = 'centrality' | 'utility' | 'degree'
export type GraphVisualStyle = 'universe' | 'flowchart' | 'obsidian' | 'neural_circuit'
export type GraphLabelMode = 'hover_connected' | 'hubs_only' | 'always' | 'none'

const FLOWCHART_DOMAIN_TIER: Record<string, number> = {
  brain: 0,
  wiki: 0,
  workflow: 1,
  skill: 1,
  concept: 2,
  knowledge: 2,
  memory: 3,
  research: 3,
  code_subsystem: 4,
  resource: 4,
  session: 5,
  host: 5,
}

export interface GraphForceConfig {
  centerForce: number
  repelForce: number
  linkForce: number
  linkDistance: number
  clusterForce: number
  frozen: boolean
}

export interface GraphDisplayConfig {
  graphStyle: GraphVisualStyle
  labelMode: GraphLabelMode
  showArrows: boolean
  showLabels: boolean
  showCommunityHulls: boolean
  highlightSurprising: boolean
  labelZoomThreshold: number
  sizeMetric: GraphSizeMetric
  showGlow: boolean
  showParticles: boolean
  curvedLinks: boolean
  showSpaceField: boolean
}

export interface GraphCanvasHandle {
  fitView: () => void
  zoomBy: (factor: number) => void
  focusNode: (nodeId: string) => void
  reheat: () => void
  exportPng: (filename?: string) => void
}

export interface DomainVisualSpec {
  darkHex: string
  lightHex: string
  shortLabel: string
}

/**
 * Single declarative domain color registry shared across GraphCanvas, Legend, Search, and Inspector.
 * Harmonized dark & light palettes preserve clear semantic differentiation without harsh neon clutter.
 */
export const ZENKO_DOMAIN_COLORS: Record<KnowledgeNodeDomain, DomainVisualSpec> = {
  brain: { darkHex: '#ff9f43', lightHex: '#d97706', shortLabel: 'Brain' },
  skill: { darkHex: '#22d3ee', lightHex: '#0891b2', shortLabel: 'Skills' },
  concept: { darkHex: '#818cf8', lightHex: '#4f46e5', shortLabel: 'Concepts' },
  memory: { darkHex: '#facc15', lightHex: '#ca8a04', shortLabel: 'Memory' },
  code_subsystem: { darkHex: '#34d399', lightHex: '#059669', shortLabel: 'Code' },
  workflow: { darkHex: '#f472b6', lightHex: '#db2777', shortLabel: 'Workflow' },
  research: { darkHex: '#a78bfa', lightHex: '#7c3aed', shortLabel: 'Research' },
  knowledge: { darkHex: '#38bdf8', lightHex: '#0284c7', shortLabel: 'Knowledge' },
  wiki: { darkHex: '#fb7185', lightHex: '#e11d48', shortLabel: 'Wiki' },
  resource: { darkHex: '#4ade80', lightHex: '#16a34a', shortLabel: 'Resource' },
  session: { darkHex: '#94a3b8', lightHex: '#475569', shortLabel: 'Session' },
  host: { darkHex: '#cbd5e1', lightHex: '#64748b', shortLabel: 'Host' },
}

export function resolveDomainHex(domain: KnowledgeNodeDomain | string, isLight: boolean): string {
  const spec = ZENKO_DOMAIN_COLORS[domain as KnowledgeNodeDomain] ?? ZENKO_DOMAIN_COLORS.concept
  return isLight ? spec.lightHex : spec.darkHex
}

interface SimNode {
  data: KnowledgeGraphNode
  x: number
  y: number
  vx: number
  vy: number
  radius: number
  pinned: boolean
}

interface SimEdge {
  data: KnowledgeGraphEdge
  src: number
  dst: number
}

interface LivePalette {
  mode: 'dark' | 'light'
  bg: string
  surface: string
  card: string
  border: string
  fg: string
  muted: string
  accent: string
  primaryFg: string
  fontSans: string
  fontMono: string
}

interface SpaceStar {
  x: number
  y: number
  radius: number
  alpha: number
  depth: number
}

function stableHash(value: string): number {
  let h = 2166136261
  for (let i = 0; i < value.length; i += 1) {
    h ^= value.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}

const SPACE_STARS: SpaceStar[] = Array.from({ length: 144 }, (_, index) => {
  const h1 = stableHash(`zenko-star:${index}`)
  const h2 = stableHash(`zenko-star:${index}:y`)
  const depth = (index % 3) + 1
  return {
    x: (h1 % 10000) / 10000,
    y: (h2 % 10000) / 10000,
    radius: depth === 3 ? 1.05 : depth === 2 ? 0.72 : 0.45,
    alpha: depth === 3 ? 0.4 : depth === 2 ? 0.22 : 0.12,
    depth,
  }
})

function parseHexRgb(hex: string): [number, number, number] | null {
  const raw = hex.trim()
  if (!raw.startsWith('#') || (raw.length !== 7 && raw.length !== 4)) return null
  const full =
    raw.length === 4 ? `#${raw[1]}${raw[1]}${raw[2]}${raw[2]}${raw[3]}${raw[3]}` : raw
  const r = parseInt(full.slice(1, 3), 16)
  const g = parseInt(full.slice(3, 5), 16)
  const b = parseInt(full.slice(5, 7), 16)
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return null
  return [r, g, b]
}

function relativeLuminance(hex: string): number {
  const rgb = parseHexRgb(hex)
  if (!rgb) return 0.05
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4)
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function mixHex(a: string, b: string, ratio: number): string {
  const ra = parseHexRgb(a)
  const rb = parseHexRgb(b)
  if (!ra || !rb) return a
  const t = Math.min(1, Math.max(0, ratio))
  const r = Math.round(ra[0] + (rb[0] - ra[0]) * t)
  const g = Math.round(ra[1] + (rb[1] - ra[1]) * t)
  const bl = Math.round(ra[2] + (rb[2] - ra[2]) * t)
  return `rgb(${r}, ${g}, ${bl})`
}

function colorAlpha(hexOrCss: string, alpha: number): string {
  const rgb = parseHexRgb(hexOrCss)
  if (!rgb) return hexOrCss
  return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${alpha})`
}

function readLivePalette(): LivePalette {
  const cs = getComputedStyle(document.documentElement)
  const get = (v: string, fb: string) => cs.getPropertyValue(v).trim() || fb
  const bg = get('--bg', '#0a0a0b')
  const mode: 'dark' | 'light' = relativeLuminance(bg) > 0.42 ? 'light' : 'dark'
  return {
    mode,
    bg,
    surface: get('--surface', '#0f0f11'),
    card: get('--card', '#141417'),
    border: get('--border', '#222227'),
    fg: get('--fg', '#f5f5f6'),
    muted: get('--muted', '#8a8a93'),
    accent: get('--accent', '#ea5829'),
    primaryFg: get('--primary-fg', '#ffffff'),
    fontSans: get('--font-sans', 'ui-sans-serif, system-ui, sans-serif'),
    fontMono: get('--font-mono', 'ui-monospace, monospace'),
  }
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false)
  )
}

function computeNodeRadius(node: KnowledgeGraphNode, metric: GraphSizeMetric): number {
  const base =
    metric === 'utility'
      ? 5.2 + Math.min(10.5, Math.max(0, (node.utility_score - 0.6) * 9))
      : metric === 'degree'
        ? 4.6 + Math.min(11.5, Math.sqrt(node.degree + 1) * 2.55)
        : 4.8 + Math.min(11.5, Math.sqrt(node.centrality + 1) * 2.2)
  return node.is_god_node ? Math.max(base + 2.2, 10.5) : base
}

function distanceToSegment(
  px: number,
  py: number,
  ax: number,
  ay: number,
  bx: number,
  by: number,
): number {
  const dx = bx - ax
  const dy = by - ay
  const len2 = dx * dx + dy * dy
  if (len2 === 0) return Math.hypot(px - ax, py - ay)
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len2))
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy))
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const rr = Math.min(r, w * 0.5, h * 0.5)
  ctx.beginPath()
  ctx.moveTo(x + rr, y)
  ctx.arcTo(x + w, y, x + w, y + h, rr)
  ctx.arcTo(x + w, y + h, x, y + h, rr)
  ctx.arcTo(x, y + h, x, y, rr)
  ctx.arcTo(x, y, x + w, y, rr)
  ctx.closePath()
}

function drawPolygon(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  r: number,
  sides: number,
  rotation = -Math.PI / 2,
) {
  ctx.beginPath()
  for (let i = 0; i < sides; i += 1) {
    const a = rotation + (i * Math.PI * 2) / sides
    const px = x + Math.cos(a) * r
    const py = y + Math.sin(a) * r
    if (i === 0) ctx.moveTo(px, py)
    else ctx.lineTo(px, py)
  }
  ctx.closePath()
}

function drawNodeGlyph(
  ctx: CanvasRenderingContext2D,
  shape: string,
  x: number,
  y: number,
  r: number,
) {
  switch (shape) {
    case 'hexagon':
      drawPolygon(ctx, x, y, r * 1.08, 6, 0)
      break
    case 'diamond':
      drawPolygon(ctx, x, y, r * 1.15, 4, 0)
      break
    case 'octagon':
      drawPolygon(ctx, x, y, r * 1.06, 8, Math.PI / 8)
      break
    case 'triangle':
      drawPolygon(ctx, x, y, r * 1.18, 3, -Math.PI / 2)
      break
    case 'pentagon':
      drawPolygon(ctx, x, y, r * 1.08, 5, -Math.PI / 2)
      break
    case 'square':
    case 'rounded_rect': {
      const s = r * 1.72
      const rr = shape === 'rounded_rect' ? Math.min(5, r * 0.45) : 2
      ctx.beginPath()
      ctx.roundRect(x - s / 2, y - s / 2, s, s, rr)
      ctx.closePath()
      break
    }
    case 'pill': {
      const w = r * 2.25
      const h = r * 1.4
      ctx.beginPath()
      ctx.roundRect(x - w / 2, y - h / 2, w, h, h / 2)
      ctx.closePath()
      break
    }
    default:
      ctx.beginPath()
      ctx.arc(x, y, r, 0, Math.PI * 2)
      ctx.closePath()
      break
  }
}

export const GraphCanvas = forwardRef<
  GraphCanvasHandle,
  {
    nodes: KnowledgeGraphNode[]
    edges: KnowledgeGraphEdge[]
    communities: KnowledgeGraphCommunity[]
    layoutMode: GraphLayoutMode
    forces: GraphForceConfig
    display: GraphDisplayConfig
    selectedNodeId: string | null
    spotlightNodeIds: Set<string>
    pathNodeIds: Set<string>
    pathEdgeKeys: Set<string>
    themeKey: string
    onSelectNode: (node: KnowledgeGraphNode | null) => void
    onDoubleClickNode: (node: KnowledgeGraphNode) => void
    onHoverEdgeChange?: (edge: KnowledgeGraphEdge | null) => void
  }
>(function GraphCanvas(
  {
    nodes,
    edges,
    communities,
    layoutMode,
    forces,
    display,
    selectedNodeId,
    spotlightNodeIds,
    pathNodeIds,
    pathEdgeKeys,
    themeKey,
    onSelectNode,
    onDoubleClickNode,
    onHoverEdgeChange,
  },
  ref,
) {
  const containerRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)

  const simNodesRef = useRef<SimNode[]>([])
  const simEdgesRef = useRef<SimEdge[]>([])
  const adjacencyRef = useRef<Map<string, Set<string>>>(new Map())
  const alphaRef = useRef<number>(1.0)
  const cameraRef = useRef({ x: 0, y: 0, k: 0.92 })
  const sizeRef = useRef({ w: 960, h: 640 })
  const paletteRef = useRef<LivePalette>(readLivePalette())
  const hoverNodeIdRef = useRef<string | null>(null)
  const hoverEdgeIdRef = useRef<string | null>(null)
  const hoverAnimRef = useRef<{ focusId: string | null; progress: number }>({
    focusId: null,
    progress: 0,
  })
  const dragRef = useRef<{
    mode: 'none' | 'pan' | 'node'
    nodeIdx: number
    startX: number
    startY: number
    moved: boolean
  }>({ mode: 'none', nodeIdx: -1, startX: 0, startY: 0, moved: false })

  const [hoveredTip, setHoveredTip] = useState<{
    node: KnowledgeGraphNode
    x: number
    y: number
    r: number
  } | null>(null)

  const propsRef = useRef({
    communities,
    layoutMode,
    forces,
    display,
    selectedNodeId,
    spotlightNodeIds,
    pathNodeIds,
    pathEdgeKeys,
  })
  propsRef.current = {
    communities,
    layoutMode,
    forces,
    display,
    selectedNodeId,
    spotlightNodeIds,
    pathNodeIds,
    pathEdgeKeys,
  }

  useEffect(() => {
    const id = window.requestAnimationFrame(() => {
      paletteRef.current = readLivePalette()
    })
    return () => window.cancelAnimationFrame(id)
  }, [themeKey])

  useEffect(() => {
    const prevPos = new Map<string, { x: number; y: number }>()
    for (const sn of simNodesRef.current) {
      prevPos.set(sn.data.id, { x: sn.x, y: sn.y })
    }

    const commCount = Math.max(1, communities.length)
    const commIndexMap = new Map<number, number>()
    communities.forEach((c, idx) => commIndexMap.set(c.id, idx))

    const simNodes: SimNode[] = nodes.map((n, idx) => {
      const existing = prevPos.get(n.id)
      const ci = commIndexMap.get(n.community_id) ?? 0
      const commAngle = (ci / commCount) * Math.PI * 2
      const commRingR = commCount <= 1 ? 0 : Math.min(280, 120 + commCount * 16)
      const localAngle = idx * 2.399963229728653
      const localR = 24 + Math.sqrt((idx % 24) + 1) * 18

      let x = existing?.x ?? Math.cos(commAngle) * commRingR + Math.cos(localAngle) * localR
      let y = existing?.y ?? Math.sin(commAngle) * commRingR + Math.sin(localAngle) * localR

      if (layoutMode === 'radial') {
        const ring = n.is_god_node ? 80 : n.degree >= 2 ? 210 : 340
        const a = (idx / Math.max(1, nodes.length)) * Math.PI * 2
        x = Math.cos(a) * ring
        y = Math.sin(a) * ring
      }

      return {
        data: n,
        x,
        y,
        vx: 0,
        vy: 0,
        radius: computeNodeRadius(n, display.sizeMetric),
        pinned: false,
      }
    })

    const idxById = new Map<string, number>()
    simNodes.forEach((sn, i) => idxById.set(sn.data.id, i))

    const simEdges: SimEdge[] = []
    const adj = new Map<string, Set<string>>()
    for (const e of edges) {
      const s = idxById.get(e.from)
      const d = idxById.get(e.to)
      if (s === undefined || d === undefined || s === d) continue
      simEdges.push({ data: e, src: s, dst: d })
      if (!adj.has(e.from)) adj.set(e.from, new Set())
      if (!adj.has(e.to)) adj.set(e.to, new Set())
      adj.get(e.from)!.add(e.to)
      adj.get(e.to)!.add(e.from)
    }

    simNodesRef.current = simNodes
    simEdgesRef.current = simEdges
    adjacencyRef.current = adj
    alphaRef.current = 1.0
  }, [nodes, edges, communities, layoutMode, display.sizeMetric, display.graphStyle])

  useEffect(() => {
    alphaRef.current = Math.max(alphaRef.current, 0.55)
  }, [
    forces.centerForce,
    forces.repelForce,
    forces.linkForce,
    forces.linkDistance,
    forces.clusterForce,
  ])

  const fitView = () => {
    const sn = simNodesRef.current
    const { w, h } = sizeRef.current
    if (!sn.length) {
      cameraRef.current = { x: w * 0.5, y: h * 0.5, k: 1 }
      return
    }
    let minX = Infinity,
      maxX = -Infinity,
      minY = Infinity,
      maxY = -Infinity
    for (const n of sn) {
      minX = Math.min(minX, n.x - 42)
      maxX = Math.max(maxX, n.x + 42)
      minY = Math.min(minY, n.y - 42)
      maxY = Math.max(maxY, n.y + 42)
    }
    const bw = Math.max(120, maxX - minX)
    const bh = Math.max(120, maxY - minY)
    const k = Math.min(Math.max(Math.min((w - 130) / bw, (h - 130) / bh), 0.25), 1.65)
    cameraRef.current = {
      x: w * 0.5 - ((minX + maxX) * 0.5) * k,
      y: h * 0.5 - ((minY + maxY) * 0.5) * k,
      k,
    }
  }

  useImperativeHandle(ref, () => ({
    fitView,
    zoomBy: (factor: number) => {
      const { w, h } = sizeRef.current
      const cam = cameraRef.current
      const nextK = Math.min(Math.max(cam.k * factor, 0.2), 3.6)
      const cx = w * 0.5
      const cy = h * 0.5
      cam.x = cx - ((cx - cam.x) * nextK) / cam.k
      cam.y = cy - ((cy - cam.y) * nextK) / cam.k
      cam.k = nextK
    },
    focusNode: (nodeId: string) => {
      const target = simNodesRef.current.find((n) => n.data.id === nodeId)
      if (!target) return
      const { w, h } = sizeRef.current
      const k = Math.max(cameraRef.current.k, 1.25)
      cameraRef.current = {
        x: w * 0.5 - target.x * k,
        y: h * 0.5 - target.y * k,
        k,
      }
    },
    reheat: () => {
      alphaRef.current = 1.0
    },
    exportPng: (filename = 'zenko-knowledge-graph.png') => {
      const canvas = canvasRef.current
      if (!canvas) return
      const a = document.createElement('a')
      a.href = canvas.toDataURL('image/png')
      a.download = filename
      a.click()
    },
  }))

  useEffect(() => {
    const container = containerRef.current
    const canvas = canvasRef.current
    if (!container || !canvas) return

    const syncSize = () => {
      const rect = container.getBoundingClientRect()
      const w = Math.max(320, rect.width)
      const h = Math.max(260, rect.height)
      const firstInit = sizeRef.current.w === 960 && cameraRef.current.x === 0
      sizeRef.current = { w, h }
      const dpr = Math.min(window.devicePixelRatio || 1, 2)
      canvas.width = Math.round(w * dpr)
      canvas.height = Math.round(h * dpr)
      canvas.style.width = `${w}px`
      canvas.style.height = `${h}px`
      if (firstInit) {
        cameraRef.current = { x: w * 0.5, y: h * 0.5, k: 0.9 }
      }
    }
    syncSize()
    const ro = new ResizeObserver(syncSize)
    ro.observe(container)

    let rafId = 0
    let frameTick = 0

    const stepPhysics = () => {
      const { forces: f, layoutMode: mode, communities: comms } = propsRef.current
      const sn = simNodesRef.current
      const se = simEdgesRef.current
      if (f.frozen || alphaRef.current < 0.008 || sn.length === 0) return

      const alpha = alphaRef.current
      const n = sn.length
      const repel = f.repelForce * 16

      const commCenters = new Map<number, { x: number; y: number }>()
      const commCount = Math.max(1, comms.length)
      if (mode === 'clusters') {
        const ringR = commCount <= 1 ? 0 : Math.min(340, 140 + commCount * 22)
        comms.forEach((c, idx) => {
          const a = (idx / commCount) * Math.PI * 2
          commCenters.set(c.id, { x: Math.cos(a) * ringR, y: Math.sin(a) * ringR })
        })
      } else {
        const acc = new Map<number, { sx: number; sy: number; c: number }>()
        for (const node of sn) {
          const entry = acc.get(node.data.community_id) ?? { sx: 0, sy: 0, c: 0 }
          entry.sx += node.x
          entry.sy += node.y
          entry.c += 1
          acc.set(node.data.community_id, entry)
        }
        acc.forEach((v, cid) => {
          commCenters.set(cid, { x: v.sx / v.c, y: v.sy / v.c })
        })
      }

      for (let i = 0; i < n; i += 1) {
        const a = sn[i]
        for (let j = i + 1; j < n; j += 1) {
          const b = sn[j]
          let dx = b.x - a.x
          let dy = b.y - a.y
          let dist2 = dx * dx + dy * dy
          if (dist2 < 1) {
            dx = (i % 2 === 0 ? 1 : -1) * 0.7
            dy = (j % 2 === 0 ? 1 : -1) * 0.7
            dist2 = 1
          }
          const minSep = a.radius + b.radius + 16
          const dist = Math.sqrt(dist2)
          let force = (repel / dist2) * alpha
          if (dist < minSep) force += (minSep - dist) * 0.35
          const fx = (dx / dist) * Math.min(force, 22)
          const fy = (dy / dist) * Math.min(force, 22)
          if (!a.pinned) {
            a.vx -= fx
            a.vy -= fy
          }
          if (!b.pinned) {
            b.vx += fx
            b.vy += fy
          }
        }
      }

      for (const edge of se) {
        const a = sn[edge.src]
        const b = sn[edge.dst]
        const dx = b.x - a.x
        const dy = b.y - a.y
        const dist = Math.sqrt(dx * dx + dy * dy) || 1
        const targetDist =
          edge.data.confidence === 'extracted' ? f.linkDistance : f.linkDistance * 1.32
        const diff = dist - targetDist
        const k = f.linkForce * (edge.data.confidence === 'extracted' ? 1.0 : 0.45) * alpha
        const fx = (dx / dist) * diff * k
        const fy = (dy / dist) * diff * k
        if (!a.pinned) {
          a.vx += fx
          a.vy += fy
        }
        if (!b.pinned) {
          b.vx -= fx
          b.vy -= fy
        }
      }

      const centerK = f.centerForce * 0.045 * alpha
      const clusterK =
        (mode === 'clusters' ? Math.max(f.clusterForce, 0.22) : f.clusterForce) * 0.06 * alpha
      const isFlowchart = propsRef.current.display.graphStyle === 'flowchart'
      for (const node of sn) {
        if (node.pinned) continue
        if (isFlowchart) {
          const tier = FLOWCHART_DOMAIN_TIER[node.data.domain] ?? 2
          const targetX = (tier - 2.5) * 195
          node.vx += (targetX - node.x) * 0.095 * alpha
          node.vy -= node.y * (centerK * 0.65)
        } else if (mode === 'radial') {
          const targetR = node.data.is_god_node ? 85 : node.data.degree >= 2 ? 220 : 350
          const dist = Math.sqrt(node.x * node.x + node.y * node.y) || 1
          const delta = (targetR - dist) * 0.08 * alpha
          node.vx += (node.x / dist) * delta
          node.vy += (node.y / dist) * delta
        } else {
          node.vx -= node.x * centerK
          node.vy -= node.y * centerK
          const cc = commCenters.get(node.data.community_id)
          if (cc && clusterK > 0) {
            node.vx += (cc.x - node.x) * clusterK
            node.vy += (cc.y - node.y) * clusterK
          }
        }
        node.vx *= 0.78
        node.vy *= 0.78
        node.x += Math.max(-28, Math.min(28, node.vx))
        node.y += Math.max(-28, Math.min(28, node.vy))
      }

      alphaRef.current *= 0.986
    }

    const render = () => {
      const ctx = canvas.getContext('2d')
      if (!ctx) return
      const { w, h } = sizeRef.current
      const dpr = Math.min(window.devicePixelRatio || 1, 2)
      const p = paletteRef.current
      const isLight = p.mode === 'light'
      const cam = cameraRef.current
      const {
        display: disp,
        selectedNodeId: selId,
        spotlightNodeIds: spotIds,
        pathNodeIds: pNodes,
        pathEdgeKeys: pEdges,
        communities: comms,
      } = propsRef.current
      const sn = simNodesRef.current
      const se = simEdgesRef.current
      const hoverId = hoverNodeIdRef.current
      const hoverEdgeId = hoverEdgeIdRef.current
      const focusId = hoverId || selId
      const hasPath = pNodes.size > 0
      const hasSpotlight = spotIds.size > 0
      const now = performance.now()
      const reducedMotion = prefersReducedMotion()
      const particlesOn = disp.showParticles && !reducedMotion
      const graphStyle: GraphVisualStyle = disp.graphStyle || 'universe'
      const labelMode: GraphLabelMode =
        !disp.showLabels ? 'none' : disp.labelMode || 'hover_connected'
      const isUniverse = graphStyle === 'universe'
      const isFlowchart = graphStyle === 'flowchart'
      const isObsidian = graphStyle === 'obsidian'
      const isCircuit = graphStyle === 'neural_circuit'

      // Smooth 60 FPS hover-reveal progress (0 -> 1) driving animated neighbor pulses & pill labels
      const ha = hoverAnimRef.current
      if (focusId !== ha.focusId) {
        ha.focusId = focusId
        ha.progress = focusId ? (reducedMotion ? 1 : 0.15) : 0
      } else if (focusId && ha.progress < 1) {
        ha.progress = Math.min(1, ha.progress + 0.14)
      }
      const hoverEase = 1 - Math.pow(1 - ha.progress, 3)

      let activeNeighborSet: Set<string> | null = null
      if (focusId) {
        activeNeighborSet = new Set<string>([focusId])
        adjacencyRef.current.get(focusId)?.forEach((nid) => activeNeighborSet!.add(nid))
      }

      ctx.save()
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)

      // 1. Style-Specific Backdrop Canvas
      if (isObsidian) {
        ctx.fillStyle = p.bg
        ctx.fillRect(0, 0, w, h)
      } else if (isFlowchart) {
        ctx.fillStyle = p.bg
        ctx.fillRect(0, 0, w, h)
        // Architectural dot-grid canvas
        const dotStep = Math.max(16, 28 * Math.min(Math.max(cam.k, 0.55), 1.6))
        const ox = ((cam.x % dotStep) + dotStep) % dotStep
        const oy = ((cam.y % dotStep) + dotStep) % dotStep
        ctx.fillStyle = colorAlpha(p.border, isLight ? 0.85 : 0.72)
        for (let gx = ox; gx < w; gx += dotStep) {
          for (let gy = oy; gy < h; gy += dotStep) {
            ctx.fillRect(gx, gy, 1.35, 1.35)
          }
        }
      } else if (isCircuit) {
        ctx.fillStyle = isLight ? p.bg : mixHex(p.bg, '#030709', 0.35)
        ctx.fillRect(0, 0, w, h)
        // Precision engineering blueprint coordinate grid
        const gridStep = Math.max(20, 36 * Math.min(Math.max(cam.k, 0.55), 1.5))
        const ox = ((cam.x % gridStep) + gridStep) % gridStep
        const oy = ((cam.y % gridStep) + gridStep) % gridStep
        ctx.strokeStyle = colorAlpha(p.border, isLight ? 0.45 : 0.36)
        ctx.lineWidth = 0.75
        ctx.beginPath()
        for (let gx = ox; gx < w; gx += gridStep) {
          ctx.moveTo(gx, 0)
          ctx.lineTo(gx, h)
        }
        for (let gy = oy; gy < h; gy += gridStep) {
          ctx.moveTo(0, gy)
          ctx.lineTo(w, gy)
        }
        ctx.stroke()
      } else {
        // Cosmic Universe Deep-Field Nebula Backdrop
        const deepBase = isLight ? p.bg : mixHex(p.bg, '#05060b', 0.45)
        const coreNebula = isLight
          ? mixHex(p.card, p.accent, 0.04)
          : mixHex(p.bg, p.accent, 0.08)
        const outerVoid = isLight ? mixHex(p.bg, p.surface, 0.65) : mixHex(p.bg, '#020205', 0.55)
        const bgGrad = ctx.createRadialGradient(
          w * 0.5,
          h * 0.46,
          16,
          w * 0.5,
          h * 0.46,
          Math.max(w, h) * 0.88,
        )
        bgGrad.addColorStop(0, coreNebula)
        bgGrad.addColorStop(0.55, deepBase)
        bgGrad.addColorStop(1, outerVoid)
        ctx.fillStyle = bgGrad
        ctx.fillRect(0, 0, w, h)
      }

      // 2. Ambient Twinkling Parallax Depth Starfield (Cosmic Universe)
      if (isUniverse && disp.showSpaceField) {
        const starColor = isLight ? p.muted : '#cbd5e1'
        const starMult = isLight ? 0.42 : 1.0
        for (let si = 0; si < SPACE_STARS.length; si += 1) {
          const star = SPACE_STARS[si]
          const parallax = star.depth * 0.035
          const sx = (((star.x * w + cam.x * parallax) % w) + w) % w
          const sy = (((star.y * h + cam.y * parallax) % h) + h) % h
          const twinkle = reducedMotion ? 1 : 0.68 + 0.32 * Math.sin(now * 0.0018 + si * 1.7)
          ctx.beginPath()
          ctx.arc(sx, sy, star.radius, 0, Math.PI * 2)
          ctx.fillStyle = colorAlpha(starColor, star.alpha * starMult * twinkle)
          ctx.fill()
        }
      }

      ctx.translate(cam.x, cam.y)
      ctx.scale(cam.k, cam.k)

      // 2b. Concentric Galactic Orbital Rings (Cosmic Universe)
      if (isUniverse) {
        ctx.save()
        ctx.setLineDash([4 / Math.max(cam.k, 0.4), 7 / Math.max(cam.k, 0.4)])
        ctx.lineWidth = 0.8 / Math.max(cam.k, 0.45)
        for (const ringR of [115, 225, 345, 475]) {
          ctx.beginPath()
          ctx.arc(0, 0, ringR, 0, Math.PI * 2)
          ctx.strokeStyle = colorAlpha(p.accent, isLight ? 0.1 : 0.085)
          ctx.stroke()
        }
        ctx.restore()
      }

      // 3. Soft Constellation Nebula Washes behind Leiden/Louvain Communities
      if (disp.showCommunityHulls && comms.length > 0 && sn.length > 0) {
        const byComm = new Map<number, SimNode[]>()
        for (const node of sn) {
          const arr = byComm.get(node.data.community_id) ?? []
          arr.push(node)
          byComm.set(node.data.community_id, arr)
        }
        const commLabelMap = new Map<number, string>()
        for (const c of comms) commLabelMap.set(c.id, c.label)

        byComm.forEach((members, cid) => {
          if (members.length < 2) return
          let cx = 0
          let cy = 0
          const domainCounts = new Map<string, number>()
          for (const m of members) {
            cx += m.x
            cy += m.y
            domainCounts.set(m.data.domain, (domainCounts.get(m.data.domain) ?? 0) + 1)
          }
          cx /= members.length
          cy /= members.length
          let maxR = 32
          for (const m of members) {
            const d = Math.hypot(m.x - cx, m.y - cy) + m.radius + 26
            if (d > maxR) maxR = d
          }
          let topDomain = members[0].data.domain
          let topCount = 0
          domainCounts.forEach((count, dom) => {
            if (count > topCount) {
              topCount = count
              topDomain = dom as KnowledgeNodeDomain
            }
          })
          const commHex = resolveDomainHex(topDomain, isLight)

          ctx.save()
          const halo = ctx.createRadialGradient(cx, cy, maxR * 0.05, cx, cy, maxR * 1.15)
          halo.addColorStop(0, colorAlpha(commHex, isLight ? 0.055 : 0.075))
          halo.addColorStop(0.58, colorAlpha(commHex, isLight ? 0.018 : 0.024))
          halo.addColorStop(1, colorAlpha(commHex, 0))
          ctx.beginPath()
          ctx.arc(cx, cy, maxR * 1.15, 0, Math.PI * 2)
          ctx.fillStyle = halo
          ctx.fill()

          if (labelMode === 'always' && cam.k < 0.82) {
            const label = commLabelMap.get(cid) ?? `Cluster #${cid}`
            ctx.font = `600 ${Math.max(9.5, 10.5 / Math.sqrt(cam.k))}px ${p.fontMono}`
            ctx.fillStyle = colorAlpha(commHex, 0.72)
            ctx.textAlign = 'center'
            ctx.fillText(`${label} · ${members.length}`, cx, cy + maxR + 10 / cam.k)
          }
          ctx.restore()
        })
      }

      // 4. Source-to-Target Gradient Connections + Flowing Pulse Particles
      for (let edgeIndex = 0; edgeIndex < se.length; edgeIndex += 1) {
        const edge = se[edgeIndex]
        const a = sn[edge.src]
        const b = sn[edge.dst]
        const eKey1 = `${edge.data.from}|${edge.data.to}`
        const eKey2 = `${edge.data.to}|${edge.data.from}`
        const onPath = hasPath && (pEdges.has(eKey1) || pEdges.has(eKey2))
        const edgeIsHovered = hoverEdgeId === edge.data.id
        const onFocus =
          activeNeighborSet !== null &&
          (edge.data.from === focusId || edge.data.to === focusId)
        const onSpot =
          hasSpotlight && spotIds.has(edge.data.from) && spotIds.has(edge.data.to)
        const isSurprisingAccent = disp.highlightSurprising && edge.data.is_surprising

        const dimmed =
          (hasPath && !onPath) ||
          (!hasPath && hasSpotlight && !onSpot) ||
          (!hasPath && !hasSpotlight && activeNeighborSet !== null && !onFocus && !edgeIsHovered)

        const srcHex = resolveDomainHex(a.data.domain, isLight)
        const dstHex = resolveDomainHex(b.data.domain, isLight)
        const connected = onPath || onFocus || onSpot || edgeIsHovered

        const baseAlpha = dimmed
          ? 0.045
          : onPath
            ? 0.96
            : connected
              ? 0.82
              : isSurprisingAccent
                ? 0.52
                : edge.data.confidence === 'extracted'
                  ? isLight
                    ? 0.34
                    : 0.28
                  : edge.data.confidence === 'inferred'
                    ? isLight
                      ? 0.24
                      : 0.19
                    : 0.12

        let strokeStyle: string | CanvasGradient
        if (edgeIsHovered) {
          strokeStyle = p.fg
        } else if (onPath || isSurprisingAccent) {
          strokeStyle = colorAlpha(p.accent, baseAlpha)
        } else if (!dimmed && srcHex !== dstHex) {
          const grad = ctx.createLinearGradient(a.x, a.y, b.x, b.y)
          grad.addColorStop(0, colorAlpha(srcHex, connected ? 0.88 : baseAlpha))
          grad.addColorStop(1, colorAlpha(dstHex, connected ? 0.88 : baseAlpha))
          strokeStyle = grad
        } else {
          strokeStyle = colorAlpha(srcHex, baseAlpha)
        }

        const dx = b.x - a.x
        const dy = b.y - a.y
        const midX = (a.x + b.x) * 0.5 + (disp.curvedLinks ? dy * 0.11 : 0)
        const midY = (a.y + b.y) * 0.5 - (disp.curvedLinks ? dx * 0.11 : 0)

        ctx.save()
        if (edge.data.confidence === 'inferred') {
          ctx.setLineDash([5 / cam.k, 4 / cam.k])
        } else if (edge.data.confidence === 'ambiguous') {
          ctx.setLineDash([2 / cam.k, 3.5 / cam.k])
        }
        if (onPath || (onFocus && !reducedMotion)) {
          ctx.setLineDash([7 / cam.k, 4 / cam.k])
          ctx.lineDashOffset = -(frameTick * (onPath ? 0.8 : 0.55)) / cam.k
        }

        ctx.strokeStyle = strokeStyle
        ctx.lineWidth =
          (onPath ? 2.4 : edgeIsHovered ? 2.1 : connected ? 1.65 : dimmed ? 0.5 : isObsidian ? 0.75 : 0.92) /
          Math.max(cam.k, 0.45)

        ctx.beginPath()
        ctx.moveTo(a.x, a.y)
        if (isFlowchart) {
          const ctrlOffset = Math.max(36, Math.abs(dx) * 0.48)
          ctx.bezierCurveTo(a.x + ctrlOffset, a.y, b.x - ctrlOffset, b.y, b.x, b.y)
        } else if (isCircuit) {
          const elbowX = (a.x + b.x) * 0.5
          ctx.lineTo(elbowX, a.y)
          ctx.lineTo(elbowX, b.y)
          ctx.lineTo(b.x, b.y)
        } else if (disp.curvedLinks) {
          ctx.quadraticCurveTo(midX, midY, b.x, b.y)
        } else {
          ctx.lineTo(b.x, b.y)
        }
        ctx.stroke()

        // Solder-pad via dots on Neural Circuit corners
        if (isCircuit && !dimmed && (connected || cam.k > 0.72)) {
          const elbowX = (a.x + b.x) * 0.5
          ctx.setLineDash([])
          ctx.fillStyle = connected ? p.accent : colorAlpha(srcHex, 0.55)
          const viaR = (connected ? 2.1 : 1.4) / Math.max(Math.sqrt(cam.k), 0.7)
          ctx.beginPath()
          ctx.arc(elbowX, a.y, viaR, 0, Math.PI * 2)
          ctx.arc(elbowX, b.y, viaR, 0, Math.PI * 2)
          ctx.fill()
        }

        // Directional arrowhead on focused/hovered/path links (or all when showArrows enabled & zoomed)
        if (disp.showArrows && !dimmed && (connected || cam.k > 0.72)) {
          const dist = Math.hypot(dx, dy)
          if (dist > a.radius + b.radius + 8) {
            const ux = dx / dist
            const uy = dy / dist
            const tipX = b.x - ux * (b.radius + 3.5)
            const tipY = b.y - uy * (b.radius + 3.5)
            const headLen = Math.min(6.5, 5.2 / Math.sqrt(Math.max(cam.k, 0.4)))
            const angle = Math.atan2(uy, ux)
            ctx.setLineDash([])
            ctx.fillStyle = edgeIsHovered
              ? p.fg
              : onPath || isSurprisingAccent
                ? p.accent
                : colorAlpha(dstHex, connected ? 0.9 : 0.55)
            ctx.beginPath()
            ctx.moveTo(tipX, tipY)
            ctx.lineTo(
              tipX - headLen * Math.cos(angle - Math.PI / 6),
              tipY - headLen * Math.sin(angle - Math.PI / 6),
            )
            ctx.lineTo(
              tipX - headLen * Math.cos(angle + Math.PI / 6),
              tipY - headLen * Math.sin(angle + Math.PI / 6),
            )
            ctx.closePath()
            ctx.fill()
          }
        }

        // Subtle midpoint relation label when edge hovered or zoomed in on active neighborhood
        if (edgeIsHovered || (onFocus && cam.k >= 1.2)) {
          ctx.setLineDash([])
          ctx.font = `500 ${Math.max(8.5, 9 / Math.sqrt(Math.max(cam.k, 0.6)))}px ${p.fontMono}`
          ctx.fillStyle = edgeIsHovered ? p.fg : colorAlpha(p.muted, 0.92)
          ctx.textAlign = 'center'
          ctx.shadowColor = colorAlpha(p.bg, 0.95)
          ctx.shadowBlur = 4
          ctx.fillText(edge.data.kind, midX, midY - 4 / cam.k)
        }

        // Flowing Relation Pulse Particles gliding along connections (accelerated when hovering a node!)
        if (
          particlesOn &&
          !dimmed &&
          edgeIndex < 220 &&
          (connected || isSurprisingAccent || (!focusId && !isObsidian && edgeIndex % 2 === 0))
        ) {
          const speedMs = onPath ? 1300 : connected ? 1550 : 2800
          const pulse = (now / speedMs + (stableHash(`${a.data.id}:${b.data.id}`) % 1000) / 1000) % 1
          let px = a.x + dx * pulse
          let py = a.y + dy * pulse
          if (isFlowchart) {
            const cOff = Math.max(36, Math.abs(dx) * 0.48)
            const inv = 1 - pulse
            px =
              inv * inv * inv * a.x +
              3 * inv * inv * pulse * (a.x + cOff) +
              3 * inv * pulse * pulse * (b.x - cOff) +
              pulse * pulse * pulse * b.x
            py =
              inv * inv * inv * a.y +
              3 * inv * inv * pulse * a.y +
              3 * inv * pulse * pulse * b.y +
              pulse * pulse * pulse * b.y
          } else if (isCircuit) {
            const elbowX = (a.x + b.x) * 0.5
            if (pulse < 0.33) {
              const t = pulse / 0.33
              px = a.x + (elbowX - a.x) * t
              py = a.y
            } else if (pulse < 0.67) {
              const t = (pulse - 0.33) / 0.34
              px = elbowX
              py = a.y + (b.y - a.y) * t
            } else {
              const t = (pulse - 0.67) / 0.33
              px = elbowX + (b.x - elbowX) * t
              py = b.y
            }
          } else if (disp.curvedLinks) {
            const inv = 1 - pulse
            px = inv * inv * a.x + 2 * inv * pulse * midX + pulse * pulse * b.x
            py = inv * inv * a.y + 2 * inv * pulse * midY + pulse * pulse * b.y
          }
          ctx.setLineDash([])
          ctx.beginPath()
          ctx.arc(px, py, (connected || onPath ? 2.15 : 1.1) / Math.max(Math.sqrt(cam.k), 0.7), 0, Math.PI * 2)
          ctx.fillStyle = onPath || isSurprisingAccent ? p.accent : connected ? dstHex : srcHex
          ctx.globalAlpha = connected || onPath ? 0.96 : 0.45
          ctx.fill()
        }

        ctx.restore()
      }

      // 5. Style-Aware Nodes (Universe / Flowchart / Obsidian / Neural Circuit) + Animated Connected Hover Labels
      const pendingLabels: Array<{
        node: SimNode
        r: number
        nodeHex: string
        emphasized: boolean
        isNeighbor: boolean
        dimmed: boolean
        yOffset: number
      }> = []

      for (let nodeIdx = 0; nodeIdx < sn.length; nodeIdx += 1) {
        const node = sn[nodeIdx]
        const isSelected = node.data.id === selId
        const isHovered = node.data.id === hoverId
        const isOnPath = hasPath && pNodes.has(node.data.id)
        const isSpotlight = hasSpotlight && spotIds.has(node.data.id)
        const isNeighbor = activeNeighborSet !== null && activeNeighborSet.has(node.data.id)
        const isConnectedPeer = Boolean(focusId && isNeighbor && !isHovered && !isSelected)
        const dimmed =
          (hasPath && !isOnPath) ||
          (!hasPath && hasSpotlight && !isSpotlight) ||
          (!hasPath && !hasSpotlight && activeNeighborSet !== null && !isNeighbor)

        const nodeHex = resolveDomainHex(node.data.domain, isLight)
        const emphasized = isSelected || isHovered || isOnPath || isSpotlight
        const pulseWave =
          !reducedMotion && (emphasized || isConnectedPeer)
            ? Math.sin(now * 0.006 + nodeIdx * 0.9) * 1.15 * hoverEase
            : 0
        const r =
          node.radius +
          (emphasized ? 1.65 * hoverEase : isConnectedPeer ? 1.1 * hoverEase : 0) +
          Math.max(0, pulseWave * 0.45)

        ctx.save()
        ctx.globalAlpha = dimmed ? 0.13 : 0.95

        // 5a. Corona Glow Halo (Universe, Circuit, or active Flowchart/Obsidian hover)
        if (
          disp.showGlow &&
          !dimmed &&
          ((!isObsidian && (emphasized || node.data.is_god_node || isConnectedPeer)) ||
            (isObsidian && (emphasized || isConnectedPeer)))
        ) {
          const mult = isSelected || isOnPath ? 4.3 : isHovered ? 3.8 : isConnectedPeer ? 2.9 : node.data.is_god_node ? 2.8 : 2.1
          const glowR = r * mult + Math.max(0, pulseWave * 2)
          const glow = ctx.createRadialGradient(node.x, node.y, r * 0.2, node.x, node.y, glowR)
          const haloColor = isOnPath ? p.accent : nodeHex
          glow.addColorStop(0, colorAlpha(haloColor, emphasized ? 0.58 : isConnectedPeer ? 0.44 : 0.3))
          glow.addColorStop(0.48, colorAlpha(haloColor, 0.12))
          glow.addColorStop(1, colorAlpha(haloColor, 0))
          ctx.fillStyle = glow
          ctx.beginPath()
          ctx.arc(node.x, node.y, glowR, 0, Math.PI * 2)
          ctx.fill()
        }

        let labelOffsetY = r + 6 / cam.k

        if (isFlowchart) {
          // Sleek Flowchart Card Node (compact domain pill at rest, illuminated card on hover/connected!)
          const cardW = emphasized || isConnectedPeer ? 28 : 22
          const cardH = emphasized || isConnectedPeer ? 18 : 15
          const left = node.x - cardW * 0.5
          const top = node.y - cardH * 0.5
          labelOffsetY = cardH * 0.5 + 6 / cam.k

          if (emphasized || isConnectedPeer) {
            drawRoundedRectPath(ctx, left - 3 - pulseWave * 0.5, top - 3 - pulseWave * 0.5, cardW + 6 + pulseWave, cardH + 6 + pulseWave, 7)
            ctx.strokeStyle = colorAlpha(isOnPath ? p.accent : nodeHex, emphasized ? 0.72 : 0.48)
            ctx.lineWidth = 1.2 / Math.max(cam.k, 0.5)
            ctx.stroke()
          }

          drawRoundedRectPath(ctx, left, top, cardW, cardH, 5)
          ctx.fillStyle = p.card
          ctx.fill()
          ctx.strokeStyle = emphasized || isConnectedPeer ? (isOnPath ? p.accent : nodeHex) : colorAlpha(nodeHex, 0.55)
          ctx.lineWidth = (emphasized ? 1.6 : 1.05) / Math.max(cam.k, 0.5)
          ctx.stroke()

          // Domain accent rail on left edge of flowchart card
          drawRoundedRectPath(ctx, left + 1.5, top + 2.5, 3, cardH - 5, 1.5)
          ctx.fillStyle = isOnPath ? p.accent : nodeHex
          ctx.fill()

          // Mini domain glyph dot inside card
          ctx.beginPath()
          ctx.arc(node.x + 2, node.y, emphasized ? 3.2 : 2.6, 0, Math.PI * 2)
          ctx.fillStyle = isOnPath ? p.accent : nodeHex
          ctx.fill()
        } else if (isCircuit) {
          // Neural Circuit Octagonal IC Node with pulsing pin ring
          if (emphasized || isConnectedPeer) {
            drawPolygon(ctx, node.x, node.y, r + 4.5 + pulseWave * 0.8, 8, Math.PI / 8)
            ctx.strokeStyle = colorAlpha(isOnPath ? p.accent : nodeHex, emphasized ? 0.88 : 0.56)
            ctx.lineWidth = (emphasized ? 1.45 : 1.05) / Math.max(cam.k, 0.5)
            ctx.stroke()
          }
          drawPolygon(ctx, node.x, node.y, r + 0.8, 8, Math.PI / 8)
          ctx.fillStyle = p.card
          ctx.fill()
          ctx.strokeStyle = isOnPath ? p.accent : nodeHex
          ctx.lineWidth = (emphasized ? 1.8 : 1.2) / Math.max(cam.k, 0.5)
          ctx.stroke()
          ctx.beginPath()
          ctx.arc(node.x, node.y, Math.max(2.2, r * 0.42), 0, Math.PI * 2)
          ctx.fillStyle = isOnPath ? p.accent : nodeHex
          ctx.fill()
        } else {
          // Cosmic Universe OR Obsidian Minimal Node
          if (emphasized || isConnectedPeer || (isUniverse && node.data.is_god_node && !dimmed)) {
            const ringR = r + (emphasized ? 4.8 : isConnectedPeer ? 3.8 : 4.0) + pulseWave * 0.9
            ctx.beginPath()
            ctx.arc(node.x, node.y, ringR, 0, Math.PI * 2)
            ctx.strokeStyle = colorAlpha(
              isOnPath ? p.accent : nodeHex,
              emphasized ? 0.9 : isConnectedPeer ? 0.65 * hoverEase : 0.34,
            )
            ctx.lineWidth = (emphasized ? 1.55 : isConnectedPeer ? 1.15 : 0.95) / Math.max(cam.k, 0.5)
            ctx.stroke()
          }

          if (isObsidian) {
            ctx.beginPath()
            ctx.arc(node.x, node.y, r, 0, Math.PI * 2)
            ctx.closePath()
          } else {
            drawNodeGlyph(ctx, node.data.shape, node.x, node.y, r)
          }
          ctx.fillStyle = isOnPath ? p.accent : nodeHex
          ctx.fill()
          ctx.lineWidth = (emphasized ? 1.55 : 0.85) / Math.max(cam.k, 0.5)
          ctx.strokeStyle = emphasized ? p.fg : colorAlpha(p.bg, 0.85)
          ctx.stroke()

          // Bright Stellar Core on Universe hubs & hovered/connected nodes
          if (isUniverse && (node.data.is_god_node || emphasized || isConnectedPeer)) {
            ctx.beginPath()
            ctx.arc(node.x, node.y, Math.max(1.4, r * 0.34), 0, Math.PI * 2)
            ctx.fillStyle = isLight ? '#fffbeb' : '#ffffff'
            ctx.globalAlpha = (dimmed ? 0.13 : 1) * (emphasized ? 0.94 : 0.72)
            ctx.fill()
          }
        }

        // Determine if this node's name should be revealed according to `labelMode`
        const shouldShowLabel =
          labelMode === 'none'
            ? false
            : labelMode === 'hover_connected'
              ? emphasized || isConnectedPeer
              : labelMode === 'hubs_only'
                ? emphasized || isConnectedPeer || node.data.is_god_node
                : emphasized ||
                  isConnectedPeer ||
                  node.data.is_god_node ||
                  cam.k >= disp.labelZoomThreshold

        if (shouldShowLabel && !dimmed) {
          pendingLabels.push({
            node,
            r,
            nodeHex,
            emphasized,
            isNeighbor: isConnectedPeer,
            dimmed,
            yOffset: labelOffsetY,
          })
        }

        ctx.restore()
      }

      // 5e. Crisp Floating Pill Nameplates drawn ABOVE all nodes so connected names are always legible
      for (const item of pendingLabels) {
        const { node, nodeHex, emphasized, isNeighbor: isPeer, yOffset } = item
        const text =
          node.data.label.length > 30
            ? `${node.data.label.slice(0, 28)}…`
            : node.data.label
        const fontSize = Math.max(
          9.5,
          Math.min(13, (emphasized ? 11.5 : 10.4) / Math.sqrt(Math.max(cam.k, 0.45))),
        )
        const revealAlpha =
          labelMode === 'hover_connected' ? Math.max(0.2, hoverEase) : 1

        ctx.save()
        ctx.font = `${emphasized ? 600 : 500} ${fontSize}px ${p.fontSans}`
        const metrics = ctx.measureText(text)
        const padX = 6 / Math.sqrt(Math.max(cam.k, 0.5))
        const padY = 3 / Math.sqrt(Math.max(cam.k, 0.5))
        const dotGap = 5 / Math.sqrt(Math.max(cam.k, 0.5))
        const pillW = metrics.width + padX * 2 + dotGap + 3
        const pillH = fontSize + padY * 2
        const px = node.x - pillW * 0.5
        const py = node.y + yOffset - (1 - revealAlpha) * 3

        ctx.globalAlpha = (emphasized ? 0.98 : isPeer ? 0.92 : 0.86) * revealAlpha
        drawRoundedRectPath(ctx, px, py, pillW, pillH, pillH * 0.48)
        ctx.fillStyle = colorAlpha(p.card, isLight ? 0.94 : 0.92)
        ctx.fill()
        ctx.strokeStyle = colorAlpha(emphasized ? nodeHex : p.border, emphasized ? 0.78 : 0.85)
        ctx.lineWidth = (emphasized ? 1.1 : 0.8) / Math.max(cam.k, 0.5)
        ctx.stroke()

        // Tiny domain indicator dot inside nameplate
        ctx.beginPath()
        ctx.arc(px + padX + 1.5, py + pillH * 0.5, Math.max(2, 2.3 / Math.sqrt(Math.max(cam.k, 0.6))), 0, Math.PI * 2)
        ctx.fillStyle = nodeHex
        ctx.fill()

        ctx.fillStyle = emphasized ? p.fg : mixHex(p.fg, p.muted, 0.15)
        ctx.textAlign = 'left'
        ctx.textBaseline = 'middle'
        ctx.fillText(text, px + padX + dotGap + 2.5, py + pillH * 0.5 + 0.3)
        ctx.restore()
      }

      ctx.restore()
    }

    const loop = () => {
      frameTick += 1
      stepPhysics()
      render()
      rafId = window.requestAnimationFrame(loop)
    }
    rafId = window.requestAnimationFrame(loop)

    return () => {
      window.cancelAnimationFrame(rafId)
      ro.disconnect()
    }
  }, [])

  const screenToWorld = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current
    if (!canvas) return { wx: 0, wy: 0, sx: 0, sy: 0 }
    const rect = canvas.getBoundingClientRect()
    const sx = clientX - rect.left
    const sy = clientY - rect.top
    const cam = cameraRef.current
    return {
      wx: (sx - cam.x) / cam.k,
      wy: (sy - cam.y) / cam.k,
      sx,
      sy,
    }
  }

  const hitTestNode = (wx: number, wy: number): number => {
    const sn = simNodesRef.current
    const isFlow = propsRef.current.display.graphStyle === 'flowchart'
    for (let i = sn.length - 1; i >= 0; i -= 1) {
      const n = sn[i]
      if (isFlow) {
        const pad = 6 / cameraRef.current.k
        if (Math.abs(wx - n.x) <= 15 + pad && Math.abs(wy - n.y) <= 10 + pad) return i
        continue
      }
      const hitR = n.radius + 6 / cameraRef.current.k
      const dx = wx - n.x
      const dy = wy - n.y
      if (dx * dx + dy * dy <= hitR * hitR) return i
    }
    return -1
  }

  const hitTestEdge = (wx: number, wy: number): KnowledgeGraphEdge | null => {
    const sn = simNodesRef.current
    const se = simEdgesRef.current
    const threshold = 7 / Math.max(cameraRef.current.k, 0.35)
    let best: KnowledgeGraphEdge | null = null
    let bestDist = threshold
    for (const e of se) {
      const a = sn[e.src]
      const b = sn[e.dst]
      const d = distanceToSegment(wx, wy, a.x, a.y, b.x, b.y)
      if (d < bestDist) {
        bestDist = d
        best = e.data
      }
    }
    return best
  }

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault()
    const { sx, sy } = screenToWorld(e.clientX, e.clientY)
    const cam = cameraRef.current
    const factor = e.deltaY < 0 ? 1.12 : 0.89
    const nextK = Math.min(Math.max(cam.k * factor, 0.2), 3.6)
    cam.x = sx - ((sx - cam.x) * nextK) / cam.k
    cam.y = sy - ((sy - cam.y) * nextK) / cam.k
    cam.k = nextK
  }

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { wx, wy, sx, sy } = screenToWorld(e.clientX, e.clientY)
    const hitIdx = hitTestNode(wx, wy)
    e.currentTarget.setPointerCapture(e.pointerId)
    if (hitIdx >= 0) {
      simNodesRef.current[hitIdx].pinned = true
      dragRef.current = {
        mode: 'node',
        nodeIdx: hitIdx,
        startX: sx,
        startY: sy,
        moved: false,
      }
    } else {
      dragRef.current = {
        mode: 'pan',
        nodeIdx: -1,
        startX: sx,
        startY: sy,
        moved: false,
      }
    }
  }

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { wx, wy, sx, sy } = screenToWorld(e.clientX, e.clientY)
    const drag = dragRef.current
    if (drag.mode === 'pan') {
      const dx = sx - drag.startX
      const dy = sy - drag.startY
      if (Math.hypot(dx, dy) > 2) drag.moved = true
      cameraRef.current.x += dx
      cameraRef.current.y += dy
      drag.startX = sx
      drag.startY = sy
      return
    }
    if (drag.mode === 'node' && drag.nodeIdx >= 0) {
      const n = simNodesRef.current[drag.nodeIdx]
      if (n) {
        if (Math.hypot(sx - drag.startX, sy - drag.startY) > 2) drag.moved = true
        n.x = wx
        n.y = wy
        n.vx = 0
        n.vy = 0
        alphaRef.current = Math.max(alphaRef.current, 0.28)
      }
      return
    }

    const hitIdx = hitTestNode(wx, wy)
    if (hitIdx >= 0) {
      const n = simNodesRef.current[hitIdx]
      hoverNodeIdRef.current = n.data.id
      if (hoverEdgeIdRef.current !== null) {
        hoverEdgeIdRef.current = null
        onHoverEdgeChange?.(null)
      }
      const cam = cameraRef.current
      const nodeSx = n.x * cam.k + cam.x
      const nodeSy = n.y * cam.k + cam.y
      const nodeSr = Math.max(8, n.radius * cam.k)
      setHoveredTip({ node: n.data, x: nodeSx, y: nodeSy, r: nodeSr })
      return
    }

    if (hoverNodeIdRef.current !== null) {
      hoverNodeIdRef.current = null
      setHoveredTip(null)
    }

    const edge = hitTestEdge(wx, wy)
    const nextEdgeId = edge?.id ?? null
    if (nextEdgeId !== hoverEdgeIdRef.current) {
      hoverEdgeIdRef.current = nextEdgeId
      onHoverEdgeChange?.(edge)
    }
  }

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current
    if (drag.mode === 'node' && drag.nodeIdx >= 0) {
      const n = simNodesRef.current[drag.nodeIdx]
      if (n) {
        n.pinned = false
        if (!drag.moved) {
          onSelectNode(n.data)
        }
      }
    } else if (drag.mode === 'pan' && !drag.moved) {
      onSelectNode(null)
    }
    dragRef.current = { mode: 'none', nodeIdx: -1, startX: 0, startY: 0, moved: false }
    try {
      e.currentTarget.releasePointerCapture(e.pointerId)
    } catch {
      // ignore if already released
    }
  }

  const handleDoubleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const { wx, wy } = screenToWorld(e.clientX, e.clientY)
    const hitIdx = hitTestNode(wx, wy)
    if (hitIdx >= 0) {
      onDoubleClickNode(simNodesRef.current[hitIdx].data)
    }
  }

  const isLightMode = paletteRef.current.mode === 'light'

  return (
    <div ref={containerRef} className="relative h-full w-full select-none overflow-hidden">
      <canvas
        ref={canvasRef}
        onWheel={handleWheel}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerLeave={() => {
          hoverNodeIdRef.current = null
          hoverEdgeIdRef.current = null
          onHoverEdgeChange?.(null)
          setHoveredTip(null)
        }}
        onDoubleClick={handleDoubleClick}
        className="block h-full w-full cursor-grab active:cursor-grabbing"
      />

      {hoveredTip && (() => {
        const w = sizeRef.current.w || 960
        const cardHalfW = 132
        const placeAbove = hoveredTip.y - hoveredTip.r >= 134
        const clampedLeft = Math.max(cardHalfW + 12, Math.min(hoveredTip.x, w - cardHalfW - 12))
        // Above clears the node halo; below clears both the node AND its pill badge (~38px below center)
        const cardTop = placeAbove
          ? hoveredTip.y - hoveredTip.r - 14
          : hoveredTip.y + hoveredTip.r + 40
        return (
          <div
            data-slot="graph-hover-card"
            data-placement={placeAbove ? 'above' : 'below-badge'}
            className="pointer-events-none absolute z-20 w-[264px] rounded-xl border border-[var(--border)]/80 bg-[color-mix(in_srgb,var(--surface)_92%,transparent)] px-3 py-2 shadow-[0_10px_28px_rgba(0,0,0,0.34)] backdrop-blur-md"
            style={{
              left: clampedLeft,
              top: cardTop,
              transform: placeAbove ? 'translate(-50%, -100%)' : 'translate(-50%, 0)',
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex min-w-0 items-center gap-1.5">
                <span
                  className="h-1.5 w-1.5 shrink-0 rounded-full"
                  style={{ backgroundColor: resolveDomainHex(hoveredTip.node.domain, isLightMode) }}
                />
                <span className="truncate font-mono text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                  {hoveredTip.node.domain.replace('_', ' ')}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1 font-mono text-[9.5px] text-[var(--muted)]/85">
                <span>C#{hoveredTip.node.community_id}</span>
                {hoveredTip.node.is_god_node && (
                  <span className="rounded bg-[var(--accent)]/15 px-1 py-0.25 text-[8.5px] font-semibold text-[var(--accent)]">
                    HUB
                  </span>
                )}
              </div>
            </div>
            {hoveredTip.node.summary_l0 && (
              <div className="mt-1 line-clamp-2 text-[11px] leading-snug text-[var(--fg)]/85">
                {hoveredTip.node.summary_l0}
              </div>
            )}
            <div className="mt-1.5 flex items-center gap-2 font-mono text-[9.5px] text-[var(--muted)] tabular-nums">
              <span>{hoveredTip.node.degree} links</span>
              <span className="opacity-40">·</span>
              <span>{hoveredTip.node.utility_score.toFixed(2)}x util</span>
            </div>
          </div>
        )
      })()}
    </div>
  )
})
