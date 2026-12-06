/**
 * High-performance 60 FPS HTML5 Canvas Force-Directed Knowledge Graph Engine
 * (Obsidian Graph View + Graphify Communities + MegaMemory Hierarchy).
 *
 * Strictly governed by live 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--card`,
 * `--border`, `--fg`, `--muted`, `--accent`, `--primary-fg`) with zero hardcoded colors.
 * Distinct crisp geometric shapes differentiate entity domains cleanly without rainbow clutter.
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
} from '@/lib/types'

export type GraphLayoutMode = 'force' | 'clusters' | 'radial'
export type GraphSizeMetric = 'centrality' | 'utility' | 'degree'

export interface GraphForceConfig {
  centerForce: number
  repelForce: number
  linkForce: number
  linkDistance: number
  clusterForce: number
  frozen: boolean
}

export interface GraphDisplayConfig {
  showArrows: boolean
  showLabels: boolean
  showCommunityHulls: boolean
  highlightSurprising: boolean
  labelZoomThreshold: number
  sizeMetric: GraphSizeMetric
}

export interface GraphCanvasHandle {
  fitView: () => void
  zoomBy: (factor: number) => void
  focusNode: (nodeId: string) => void
  reheat: () => void
  exportPng: (filename?: string) => void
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

function readLivePalette(): LivePalette {
  const cs = getComputedStyle(document.documentElement)
  const get = (v: string, fb: string) => cs.getPropertyValue(v).trim() || fb
  return {
    bg: get('--bg', '#0a0a0b'),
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

function colorAlpha(hexOrCss: string, alpha: number): string {
  const raw = hexOrCss.trim()
  if (raw.startsWith('#') && (raw.length === 7 || raw.length === 4)) {
    const full =
      raw.length === 4
        ? `#${raw[1]}${raw[1]}${raw[2]}${raw[2]}${raw[3]}${raw[3]}`
        : raw
    const r = parseInt(full.slice(1, 3), 16)
    const g = parseInt(full.slice(3, 5), 16)
    const b = parseInt(full.slice(5, 7), 16)
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) {
      return `rgba(${r}, ${g}, ${b}, ${alpha})`
    }
  }
  return raw
}

function computeNodeRadius(node: KnowledgeGraphNode, metric: GraphSizeMetric): number {
  const base =
    metric === 'utility'
      ? 6 + Math.min(12, Math.max(0, (node.utility_score - 0.6) * 10))
      : metric === 'degree'
        ? 5.5 + Math.min(13, Math.sqrt(node.degree + 1) * 3.1)
        : 5.5 + Math.min(13, Math.sqrt(node.centrality + 1) * 2.5)
  return node.is_god_node ? Math.max(base + 2.5, 11.5) : base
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
  for (let i = 0; i < sides; i++) {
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
      drawPolygon(ctx, x, y, r * 1.08, 8, Math.PI / 8)
      break
    case 'triangle':
      drawPolygon(ctx, x, y, r * 1.2, 3, -Math.PI / 2)
      break
    case 'pentagon':
      drawPolygon(ctx, x, y, r * 1.1, 5, -Math.PI / 2)
      break
    case 'square':
    case 'rounded_rect': {
      const s = r * 1.75
      const rr = shape === 'rounded_rect' ? Math.min(5, r * 0.45) : 2
      ctx.beginPath()
      ctx.roundRect(x - s / 2, y - s / 2, s, s, rr)
      ctx.closePath()
      break
    }
    case 'pill': {
      const w = r * 2.35
      const h = r * 1.45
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
  } | null>(null)

  // Keep latest props available inside rAF loop cleanly via refs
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

  // Refresh palette whenever theme polarity or customization changes
  useEffect(() => {
    const id = window.requestAnimationFrame(() => {
      paletteRef.current = readLivePalette()
    })
    return () => window.cancelAnimationFrame(id)
  }, [themeKey])

  // Rebuild simulation graph when visible nodes/edges or layout mode change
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
      const localAngle = idx * 2.399963229728653 // Golden angle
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
  }, [nodes, edges, communities, layoutMode, display.sizeMetric])

  // Reheat gently when force parameters change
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
      minX = Math.min(minX, n.x - 40)
      maxX = Math.max(maxX, n.x + 40)
      minY = Math.min(minY, n.y - 40)
      maxY = Math.max(maxY, n.y + 40)
    }
    const bw = Math.max(120, maxX - minX)
    const bh = Math.max(120, maxY - minY)
    const k = Math.min(Math.max(Math.min((w - 110) / bw, (h - 110) / bh), 0.25), 1.65)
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

  // ResizeObserver & main 60fps simulation/render loop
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

      // Compute community target centroids for cluster/constellation pull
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

      // 1. Pairwise repulsion (capped cleanly for <= 500 nodes)
      for (let i = 0; i < n; i++) {
        const a = sn[i]
        for (let j = i + 1; j < n; j++) {
          const b = sn[j]
          let dx = b.x - a.x
          let dy = b.y - a.y
          let dist2 = dx * dx + dy * dy
          if (dist2 < 1) {
            dx = (i % 2 === 0 ? 1 : -1) * 0.7
            dy = (j % 2 === 0 ? 1 : -1) * 0.7
            dist2 = 1
          }
          const minSep = a.radius + b.radius + 14
          const dist = Math.sqrt(dist2)
          let force = (repel / dist2) * alpha
          if (dist < minSep) {
            force += (minSep - dist) * 0.35
          }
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

      // 2. Spring link attraction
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

      // 3. Center gravity + community cohesion / radial shell pull + velocity damping
      const centerK = f.centerForce * 0.045 * alpha
      const clusterK =
        (mode === 'clusters' ? Math.max(f.clusterForce, 0.22) : f.clusterForce) * 0.06 * alpha
      for (const node of sn) {
        if (node.pinned) continue
        if (mode === 'radial') {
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
      const focusId = hoverId || selId
      const hasPath = pNodes.size > 0
      const hasSpotlight = spotIds.size > 0

      let activeNeighborSet: Set<string> | null = null
      if (focusId) {
        activeNeighborSet = new Set<string>([focusId])
        adjacencyRef.current.get(focusId)?.forEach((nid) => activeNeighborSet!.add(nid))
      }

      ctx.save()
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)

      // 60% dominant background
      ctx.fillStyle = p.bg
      ctx.fillRect(0, 0, w, h)

      // Subtle Obsidian architectural dot grid aligned to camera
      const gridStep = 28 * cam.k
      if (gridStep >= 10) {
        const offX = ((cam.x % gridStep) + gridStep) % gridStep
        const offY = ((cam.y % gridStep) + gridStep) % gridStep
        ctx.fillStyle = colorAlpha(p.border, 0.55)
        for (let gx = offX; gx < w; gx += gridStep) {
          for (let gy = offY; gy < h; gy += gridStep) {
            ctx.fillRect(gx, gy, 1.2, 1.2)
          }
        }
      }

      ctx.translate(cam.x, cam.y)
      ctx.scale(cam.k, cam.k)

      // 1. Optional Community Constellation Hulls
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
          let cx = 0,
            cy = 0
          for (const m of members) {
            cx += m.x
            cy += m.y
          }
          cx /= members.length
          cy /= members.length
          let maxR = 26
          for (const m of members) {
            const d = Math.hypot(m.x - cx, m.y - cy) + m.radius + 22
            if (d > maxR) maxR = d
          }
          ctx.save()
          ctx.beginPath()
          ctx.arc(cx, cy, maxR, 0, Math.PI * 2)
          ctx.fillStyle = colorAlpha(p.surface, 0.34)
          ctx.fill()
          ctx.setLineDash([5 / cam.k, 5 / cam.k])
          ctx.strokeStyle = colorAlpha(p.border, 0.72)
          ctx.lineWidth = 1 / cam.k
          ctx.stroke()
          ctx.setLineDash([])
          if (cam.k >= 0.42) {
            const label = commLabelMap.get(cid) ?? `Cluster #${cid}`
            ctx.font = `600 ${Math.max(9.5, 11 / Math.sqrt(cam.k))}px ${p.fontMono}`
            ctx.fillStyle = colorAlpha(p.muted, 0.72)
            ctx.textAlign = 'center'
            ctx.fillText(label, cx, cy - maxR - 6 / cam.k)
          }
          ctx.restore()
        })
      }

      // 2. Edges layer (encoding EXTRACTED / INFERRED / AMBIGUOUS + Surprising + Shortest Path)
      for (const edge of se) {
        const a = sn[edge.src]
        const b = sn[edge.dst]
        const eKey1 = `${edge.data.from}|${edge.data.to}`
        const eKey2 = `${edge.data.to}|${edge.data.from}`
        const onPath = hasPath && (pEdges.has(eKey1) || pEdges.has(eKey2))
        const onFocus =
          activeNeighborSet !== null &&
          (edge.data.from === focusId || edge.data.to === focusId)
        const onSpot =
          hasSpotlight && spotIds.has(edge.data.from) && spotIds.has(edge.data.to)
        const isSurprisingAccent = disp.highlightSurprising && edge.data.is_surprising

        const dimmed =
          (hasPath && !onPath) ||
          (!hasPath && hasSpotlight && !onSpot) ||
          (!hasPath && !hasSpotlight && activeNeighborSet !== null && !onFocus)

        ctx.save()
        if (edge.data.confidence === 'inferred') {
          ctx.setLineDash([5 / cam.k, 4 / cam.k])
        } else if (edge.data.confidence === 'ambiguous') {
          ctx.setLineDash([2 / cam.k, 3.5 / cam.k])
        }
        if (onPath) {
          ctx.setLineDash([8 / cam.k, 4 / cam.k])
          ctx.lineDashOffset = -(frameTick * 0.65) / cam.k
        }

        const useAccent = onPath || onFocus || onSpot || isSurprisingAccent
        ctx.strokeStyle = useAccent
          ? colorAlpha(p.accent, dimmed ? 0.14 : onPath ? 0.95 : 0.78)
          : colorAlpha(
              p.fg,
              dimmed
                ? 0.055
                : edge.data.confidence === 'extracted'
                  ? 0.24
                  : edge.data.confidence === 'inferred'
                    ? 0.16
                    : 0.11,
            )
        ctx.lineWidth = (onPath ? 2.6 : onFocus || onSpot ? 1.85 : 1.05) / cam.k

        ctx.beginPath()
        ctx.moveTo(a.x, a.y)
        ctx.lineTo(b.x, b.y)
        ctx.stroke()

        // Optional directional arrowhead cleanly parked outside target node glyph
        if (disp.showArrows && !dimmed) {
          const dx = b.x - a.x
          const dy = b.y - a.y
          const dist = Math.hypot(dx, dy)
          if (dist > a.radius + b.radius + 8) {
            const ux = dx / dist
            const uy = dy / dist
            const tipX = b.x - ux * (b.radius + 3.5)
            const tipY = b.y - uy * (b.radius + 3.5)
            const headLen = Math.min(7.5, 6.5 / Math.sqrt(cam.k))
            const angle = Math.atan2(uy, ux)
            ctx.setLineDash([])
            ctx.fillStyle = ctx.strokeStyle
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
        ctx.restore()
      }

      // 3. Nodes layer (60/30/10 geometric shapes + God Node halos + crisp labels)
      for (const node of sn) {
        const isSelected = node.data.id === selId
        const isHovered = node.data.id === hoverId
        const isOnPath = hasPath && pNodes.has(node.data.id)
        const isSpotlight = hasSpotlight && spotIds.has(node.data.id)
        const isNeighbor = activeNeighborSet !== null && activeNeighborSet.has(node.data.id)
        const dimmed =
          (hasPath && !isOnPath) ||
          (!hasPath && hasSpotlight && !isSpotlight) ||
          (!hasPath && !hasSpotlight && activeNeighborSet !== null && !isNeighbor)

        ctx.save()
        ctx.globalAlpha = dimmed ? 0.14 : 1.0

        // God Node or Active outer halo ring
        if (node.data.is_god_node || isSelected || isHovered || isOnPath) {
          ctx.beginPath()
          ctx.arc(node.x, node.y, node.radius + 4.5, 0, Math.PI * 2)
          ctx.strokeStyle = colorAlpha(
            p.accent,
            isSelected || isOnPath ? 0.85 : isHovered ? 0.65 : 0.34,
          )
          ctx.lineWidth = (isSelected || isOnPath ? 1.8 : 1.1) / cam.k
          ctx.stroke()
        }

        // Primary geometric glyph
        drawNodeGlyph(ctx, node.data.shape, node.x, node.y, node.radius)
        if (isSelected || isOnPath) {
          ctx.fillStyle = p.accent
          ctx.fill()
          ctx.strokeStyle = p.primaryFg
          ctx.lineWidth = 1.6 / cam.k
          ctx.stroke()
        } else if (isHovered || isSpotlight || node.data.is_god_node) {
          ctx.fillStyle = p.card
          ctx.fill()
          ctx.strokeStyle = p.accent
          ctx.lineWidth = 1.75 / cam.k
          ctx.stroke()
        } else {
          ctx.fillStyle = p.card
          ctx.fill()
          ctx.strokeStyle = colorAlpha(p.fg, node.data.is_orphan ? 0.25 : 0.45)
          ctx.lineWidth = 1.2 / cam.k
          ctx.stroke()
        }

        // Double-ring inner stroke for live Code Subsystems
        if (node.data.shape === 'double_ring') {
          ctx.beginPath()
          ctx.arc(node.x, node.y, Math.max(2.5, node.radius * 0.54), 0, Math.PI * 2)
          ctx.strokeStyle =
            isSelected || isOnPath ? p.primaryFg : colorAlpha(p.accent, 0.7)
          ctx.lineWidth = 1.1 / cam.k
          ctx.stroke()
        }

        // Crisp zoom-adaptive label
        const showLabel =
          disp.showLabels &&
          (isSelected ||
            isHovered ||
            isOnPath ||
            isSpotlight ||
            node.data.is_god_node ||
            isNeighbor ||
            cam.k >= disp.labelZoomThreshold)
        if (showLabel) {
          const text =
            node.data.label.length > 26
              ? `${node.data.label.slice(0, 24)}…`
              : node.data.label
          const fontSize = Math.max(9.5, Math.min(13, 11 / Math.sqrt(cam.k)))
          ctx.font = `${isSelected || isHovered || node.data.is_god_node ? 600 : 400} ${fontSize}px ${p.fontSans}`
          ctx.textAlign = 'center'
          ctx.textBaseline = 'top'
          ctx.fillStyle = isSelected || isHovered || isOnPath ? p.fg : colorAlpha(p.fg, 0.84)
          ctx.fillText(text, node.x, node.y + node.radius + 5 / cam.k)
        }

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

  // Pointer & wheel interaction helpers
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
    for (let i = sn.length - 1; i >= 0; i--) {
      const n = sn[i]
      const hitR = n.radius + 6 / cameraRef.current.k
      const dx = wx - n.x
      const dy = wy - n.y
      if (dx * dx + dy * dy <= hitR * hitR) return i
    }
    return -1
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
      setHoveredTip({ node: n.data, x: sx, y: sy })
    } else if (hoverNodeIdRef.current !== null) {
      hoverNodeIdRef.current = null
      setHoveredTip(null)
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
      // ignore if capture already released
    }
  }

  const handleDoubleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const { wx, wy } = screenToWorld(e.clientX, e.clientY)
    const hitIdx = hitTestNode(wx, wy)
    if (hitIdx >= 0) {
      onDoubleClickNode(simNodesRef.current[hitIdx].data)
    }
  }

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
          setHoveredTip(null)
        }}
        onDoubleClick={handleDoubleClick}
        className="block h-full w-full cursor-grab active:cursor-grabbing"
      />

      {hoveredTip && (
        <div
          className="pointer-events-none absolute z-20 max-w-[280px] rounded-[10px] border border-[var(--border)] bg-[var(--card)]/96 px-3 py-2 shadow-[0_10px_28px_rgba(0,0,0,0.42)]"
          style={{
            left: Math.min(hoveredTip.x + 14, Math.max(12, sizeRef.current.w - 296)),
            top: Math.min(hoveredTip.y + 14, Math.max(12, sizeRef.current.h - 110)),
          }}
        >
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--accent)]">
              {hoveredTip.node.domain.replace('_', ' ')}
            </span>
            <span className="text-[10px] text-[var(--muted)]">·</span>
            <span className="font-mono text-[10px] text-[var(--muted)]">
              C#{hoveredTip.node.community_id}
            </span>
            {hoveredTip.node.is_god_node && (
              <span className="rounded bg-[var(--accent)]/15 px-1 py-0.5 font-mono text-[9px] text-[var(--accent)]">
                HUB
              </span>
            )}
          </div>
          <div className="mt-0.5 truncate text-[12.5px] font-semibold text-[var(--fg)]">
            {hoveredTip.node.label}
          </div>
          <div className="mt-0.5 line-clamp-2 text-[11px] leading-snug text-[var(--muted)]">
            {hoveredTip.node.summary_l0}
          </div>
          <div className="mt-1.5 flex items-center gap-2 font-mono text-[10px] text-[var(--muted)]">
            <span>deg {hoveredTip.node.degree}</span>
            <span>·</span>
            <span>util {hoveredTip.node.utility_score.toFixed(2)}x</span>
            <span>·</span>
            <span>double-click local</span>
          </div>
        </div>
      )}
    </div>
  )
})
