import { memo, useEffect, useRef } from 'react'

export type ReactBitsSkinId =
  | 'rb_gradient_ascii'
  | 'rb_topography'
  | 'rb_light_tunnel'
  | 'rb_scanner'
  | 'rb_antigravity'
  | 'rb_pixel_blast'
  | 'rb_color_bends'
  | 'rb_particles'
  | 'rb_pixel_snow'
  | 'rb_lightning'
  | 'rb_galaxy'
  | 'rb_dither'
  | 'rb_letter_glitch'

const SPEED_MULT: Readonly<Record<string, number>> = {
  calm: 0.42,
  slow: 0.72,
  normal: 1.15,
  paused: 0,
}

const ASCII_RAMP = ' .:-=+*#%@'
const GLITCH_CHARS = '01ABCDEFXZ/<>+-=:;.*#'
const BAYER_4X4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
]

interface ThemeRgb {
  accent: [number, number, number]
  fg: [number, number, number]
  muted: [number, number, number]
  surface: [number, number, number]
  bg: [number, number, number]
}

function parseColorToRgb(raw: string, fallback: [number, number, number]): [number, number, number] {
  const s = raw.trim()
  if (s.startsWith('#')) {
    const hex = s.slice(1)
    if (hex.length === 3) {
      return [
        parseInt(hex[0] + hex[0], 16) || fallback[0],
        parseInt(hex[1] + hex[1], 16) || fallback[1],
        parseInt(hex[2] + hex[2], 16) || fallback[2],
      ]
    }
    if (hex.length >= 6) {
      return [
        parseInt(hex.slice(0, 2), 16) || fallback[0],
        parseInt(hex.slice(2, 4), 16) || fallback[1],
        parseInt(hex.slice(4, 6), 16) || fallback[2],
      ]
    }
  }
  const rgbMatch = s.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i)
  if (rgbMatch) {
    return [Number(rgbMatch[1]) || 0, Number(rgbMatch[2]) || 0, Number(rgbMatch[3]) || 0]
  }
  return fallback
}

function readThemePalette(el: HTMLElement): ThemeRgb {
  const cs = window.getComputedStyle(el)
  return {
    accent: parseColorToRgb(cs.getPropertyValue('--accent'), [234, 88, 41]),
    fg: parseColorToRgb(cs.getPropertyValue('--fg'), [245, 245, 246]),
    muted: parseColorToRgb(cs.getPropertyValue('--muted'), [156, 163, 175]),
    surface: parseColorToRgb(cs.getPropertyValue('--surface'), [20, 20, 23]),
    bg: parseColorToRgb(cs.getPropertyValue('--bg'), [10, 10, 11]),
  }
}

function rgba(rgb: [number, number, number], alpha: number): string {
  return `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${Math.max(0, Math.min(1, alpha)).toFixed(3)})`
}

function hash2d(x: number, y: number): number {
  const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123
  return n - Math.floor(n)
}

function smoothField(x: number, y: number, t: number): number {
  return (
    Math.sin(x * 1.4 + t * 0.7) * Math.cos(y * 1.2 - t * 0.5) * 0.5 +
    Math.sin((x + y) * 0.85 - t * 0.45) * 0.3 +
    Math.cos((x * 1.7 - y * 1.1) + t * 0.35) * 0.2
  )
}

type SkinDrawFn = (
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  t: number,
  pal: ThemeRgb,
) => void

const DRAW_SKIN: Readonly<Record<ReactBitsSkinId, SkinDrawFn>> = {
  rb_gradient_ascii(ctx, w, h, t, pal) {
    const cellW = 13
    const cellH = 18
    const cols = Math.ceil(w / cellW)
    const rows = Math.ceil(h / cellH)
    ctx.font = '11px ui-monospace, SFMono-Regular, Menlo, monospace'
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    for (let r = 0; r < rows; r++) {
      const ny = (r / Math.max(1, rows)) * 3.2
      for (let c = 0; c < cols; c++) {
        const nx = (c / Math.max(1, cols)) * 4.2
        const v = smoothField(nx, ny, t) * 0.5 + 0.5
        const idx = Math.min(ASCII_RAMP.length - 1, Math.max(0, Math.floor(v * ASCII_RAMP.length)))
        const ch = ASCII_RAMP[idx]
        if (ch === ' ') continue
        const isWarm = v > 0.66
        ctx.fillStyle = isWarm
          ? rgba(pal.accent, 0.14 + (v - 0.5) * 0.52)
          : rgba(pal.fg, 0.06 + v * 0.22)
        ctx.fillText(ch, c * cellW + cellW * 0.5, r * cellH + cellH * 0.5)
      }
    }
  },

  rb_topography(ctx, w, h, t, pal) {
    const levels = 9
    const stepX = Math.max(12, Math.floor(w / 56))
    for (let lv = 0; lv < levels; lv++) {
      const baseY = ((lv + 0.8) / (levels + 0.6)) * h
      const isAccent = lv % 3 === 1
      ctx.beginPath()
      ctx.strokeStyle = isAccent ? rgba(pal.accent, 0.32) : rgba(pal.fg, 0.14)
      ctx.lineWidth = isAccent ? 1.25 : 0.9
      for (let x = -stepX; x <= w + stepX; x += stepX) {
        const nx = x / Math.max(1, w)
        const wave =
          Math.sin(nx * 5.2 + lv * 0.65 + t * 0.42) * (h * 0.045) +
          Math.cos(nx * 2.6 - lv * 0.9 - t * 0.28) * (h * 0.032) +
          Math.sin(nx * 9.5 + t * 0.22 + lv) * (h * 0.012)
        const y = baseY + wave
        if (x === -stepX) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      }
      ctx.stroke()
    }
    // Concentric topographic summit rings
    for (let k = 0; k < 2; k++) {
      const cx = w * (k === 0 ? 0.24 : 0.78) + Math.sin(t * 0.25 + k * 2) * 18
      const cy = h * (k === 0 ? 0.34 : 0.64) + Math.cos(t * 0.21 + k) * 14
      for (let ring = 1; ring <= 4; ring++) {
        const rx = ring * 34 + Math.sin(t * 0.5 + ring) * 4
        const ry = rx * 0.62
        ctx.beginPath()
        ctx.ellipse(cx, cy, rx, ry, k === 0 ? -0.25 : 0.22, 0, Math.PI * 2)
        ctx.strokeStyle = ring === 2 ? rgba(pal.accent, 0.26) : rgba(pal.fg, 0.09)
        ctx.lineWidth = 0.9
        ctx.stroke()
      }
    }
  },

  rb_light_tunnel(ctx, w, h, t, pal) {
    const cx = w * 0.5
    const cy = h * 0.48
    const maxR = Math.hypot(w, h) * 0.62
    const rings = 14
    // Soft center vanishing bloom
    const glow = ctx.createRadialGradient(cx, cy, 4, cx, cy, maxR * 0.48)
    glow.addColorStop(0, rgba(pal.accent, 0.22))
    glow.addColorStop(0.55, rgba(pal.accent, 0.05))
    glow.addColorStop(1, rgba(pal.accent, 0))
    ctx.fillStyle = glow
    ctx.fillRect(0, 0, w, h)

    for (let i = 0; i < rings; i++) {
      const progress = ((i / rings) + (t * 0.14)) % 1
      const eased = progress * progress
      const rx = 18 + eased * maxR
      const ry = rx * (h / Math.max(1, w)) * 0.92
      const alpha = Math.sin(progress * Math.PI) * 0.44
      ctx.beginPath()
      ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2)
      ctx.strokeStyle = i % 3 === 0 ? rgba(pal.accent, alpha) : rgba(pal.fg, alpha * 0.55)
      ctx.lineWidth = 0.8 + eased * 1.6
      ctx.stroke()
    }
    // Subtle radial perspective rays
    for (let r = 0; r < 12; r++) {
      const ang = (r / 12) * Math.PI * 2 + t * 0.04
      ctx.beginPath()
      ctx.moveTo(cx + Math.cos(ang) * 28, cy + Math.sin(ang) * 20)
      ctx.lineTo(cx + Math.cos(ang) * maxR, cy + Math.sin(ang) * maxR)
      ctx.strokeStyle = rgba(pal.fg, 0.055)
      ctx.lineWidth = 0.75
      ctx.stroke()
    }
  },

  rb_scanner(ctx, w, h, t, pal) {
    // Architectural micro grid
    const gap = 36
    ctx.strokeStyle = rgba(pal.fg, 0.05)
    ctx.lineWidth = 0.75
    ctx.beginPath()
    for (let x = gap; x < w; x += gap) {
      ctx.moveTo(x, 0)
      ctx.lineTo(x, h)
    }
    for (let y = gap; y < h; y += gap) {
      ctx.moveTo(0, y)
      ctx.lineTo(w, y)
    }
    ctx.stroke()

    // Sweeping horizontal optical beam
    const sweepY = ((Math.sin(t * 0.55) * 0.5 + 0.5) * 0.86 + 0.07) * h
    const gradH = ctx.createLinearGradient(0, sweepY - 64, 0, sweepY + 24)
    gradH.addColorStop(0, rgba(pal.accent, 0))
    gradH.addColorStop(0.72, rgba(pal.accent, 0.14))
    gradH.addColorStop(0.84, rgba(pal.accent, 0.5))
    gradH.addColorStop(1, rgba(pal.accent, 0))
    ctx.fillStyle = gradH
    ctx.fillRect(0, sweepY - 64, w, 88)

    ctx.beginPath()
    ctx.moveTo(0, sweepY)
    ctx.lineTo(w, sweepY)
    ctx.strokeStyle = rgba(pal.accent, 0.65)
    ctx.lineWidth = 1.2
    ctx.stroke()

    // Secondary vertical precision beam
    const sweepX = ((Math.cos(t * 0.34) * 0.5 + 0.5) * 0.86 + 0.07) * w
    const gradV = ctx.createLinearGradient(sweepX - 42, 0, sweepX + 16, 0)
    gradV.addColorStop(0, rgba(pal.fg, 0))
    gradV.addColorStop(0.75, rgba(pal.fg, 0.09))
    gradV.addColorStop(1, rgba(pal.fg, 0))
    ctx.fillStyle = gradV
    ctx.fillRect(sweepX - 42, 0, 58, h)

    // Crosshair reticle pulse
    ctx.beginPath()
    ctx.arc(sweepX, sweepY, 10 + Math.sin(t * 2.2) * 2.5, 0, Math.PI * 2)
    ctx.strokeStyle = rgba(pal.accent, 0.48)
    ctx.lineWidth = 1
    ctx.stroke()
  },

  rb_antigravity(ctx, w, h, t, pal) {
    const count = 34
    for (let i = 0; i < count; i++) {
      const seedA = hash2d(i, 1.3)
      const seedB = hash2d(i, 4.7)
      const seedC = hash2d(i, 9.1)
      const speed = 14 + seedC * 22
      const x = ((seedA * w + Math.sin(t * (0.4 + seedB * 0.5) + i) * 26) % w + w) % w
      const rawY = h - ((seedB * h + t * speed) % (h + 48)) + 24
      const size = 3.5 + seedC * 8.5
      const rot = t * (0.35 + seedA * 0.45) * (i % 2 === 0 ? 1 : -1) + i
      const isAccent = i % 4 === 0
      const alpha = Math.sin((rawY / Math.max(1, h)) * Math.PI) * (isAccent ? 0.42 : 0.22)
      if (alpha <= 0.01) continue

      ctx.save()
      ctx.translate(x, rawY)
      ctx.rotate(rot)
      ctx.strokeStyle = isAccent ? rgba(pal.accent, alpha) : rgba(pal.fg, alpha)
      ctx.fillStyle = isAccent ? rgba(pal.accent, alpha * 0.22) : rgba(pal.fg, alpha * 0.14)
      ctx.lineWidth = 1
      if (i % 3 === 0) {
        ctx.beginPath()
        ctx.arc(0, 0, size * 0.55, 0, Math.PI * 2)
        ctx.fill()
        ctx.stroke()
      } else if (i % 3 === 1) {
        ctx.strokeRect(-size * 0.5, -size * 0.5, size, size)
      } else {
        ctx.beginPath()
        ctx.moveTo(0, -size * 0.65)
        ctx.lineTo(size * 0.6, size * 0.5)
        ctx.lineTo(-size * 0.6, size * 0.5)
        ctx.closePath()
        ctx.stroke()
      }
      ctx.restore()
    }
  },

  rb_pixel_blast(ctx, w, h, t, pal) {
    const cell = 20
    const cols = Math.ceil(w / cell)
    const rows = Math.ceil(h / cell)
    const cx = w * 0.5 + Math.sin(t * 0.35) * (w * 0.14)
    const cy = h * 0.48 + Math.cos(t * 0.28) * (h * 0.12)
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const px = c * cell + cell * 0.5
        const py = r * cell + cell * 0.5
        const dist = Math.hypot(px - cx, py - cy)
        const wave = Math.sin(dist * 0.032 - t * 2.1) * 0.5 + 0.5
        const pulse = Math.pow(wave, 3.2)
        if (pulse < 0.22) continue
        const s = 3 + pulse * (cell * 0.48)
        const isCore = pulse > 0.72
        ctx.fillStyle = isCore
          ? rgba(pal.accent, pulse * 0.38)
          : rgba(pal.fg, pulse * 0.15)
        ctx.fillRect(px - s * 0.5, py - s * 0.5, s, s)
      }
    }
  },

  rb_color_bends(ctx, w, h, t, pal) {
    const ribbons = 5
    for (let i = 0; i < ribbons; i++) {
      const yMid = h * (0.2 + i * 0.15)
      const amp = h * (0.09 + (i % 3) * 0.035)
      const grad = ctx.createLinearGradient(0, yMid - amp, w, yMid + amp)
      const isAccent = i % 2 === 0
      grad.addColorStop(0, rgba(isAccent ? pal.accent : pal.fg, 0))
      grad.addColorStop(0.35, rgba(isAccent ? pal.accent : pal.fg, isAccent ? 0.2 : 0.1))
      grad.addColorStop(0.68, rgba(pal.accent, isAccent ? 0.24 : 0.14))
      grad.addColorStop(1, rgba(pal.fg, 0))

      ctx.beginPath()
      const step = Math.max(18, Math.floor(w / 42))
      for (let x = -step; x <= w + step; x += step) {
        const nx = x / Math.max(1, w)
        const y =
          yMid +
          Math.sin(nx * 3.8 + t * (0.45 + i * 0.08) + i * 1.1) * amp +
          Math.cos(nx * 1.9 - t * 0.3 + i) * (amp * 0.45)
        if (x === -step) ctx.moveTo(x, y)
        else ctx.lineTo(x, y)
      }
      ctx.lineWidth = 34 + i * 10
      ctx.strokeStyle = grad
      ctx.lineCap = 'round'
      ctx.stroke()
    }
  },

  rb_particles(ctx, w, h, t, pal) {
    const count = 42
    const pts: Array<{ x: number; y: number; r: number; accent: boolean }> = []
    for (let i = 0; i < count; i++) {
      const sx = hash2d(i, 2.1)
      const sy = hash2d(i, 7.9)
      const vx = (hash2d(i, 3.7) - 0.5) * 16
      const vy = (hash2d(i, 8.3) - 0.5) * 14
      const x = ((sx * w + t * vx + Math.sin(t * 0.35 + i) * 10) % w + w) % w
      const y = ((sy * h + t * vy + Math.cos(t * 0.3 + i) * 10) % h + h) % h
      pts.push({ x, y, r: 1.2 + hash2d(i, 5.5) * 2.1, accent: i % 5 === 0 })
    }
    const maxDist = Math.min(130, Math.max(85, w * 0.12))
    for (let i = 0; i < pts.length; i++) {
      const a = pts[i]
      for (let j = i + 1; j < pts.length; j++) {
        const b = pts[j]
        const d = Math.hypot(a.x - b.x, a.y - b.y)
        if (d < maxDist) {
          const alpha = (1 - d / maxDist) * 0.16
          ctx.beginPath()
          ctx.moveTo(a.x, a.y)
          ctx.lineTo(b.x, b.y)
          ctx.strokeStyle = a.accent || b.accent ? rgba(pal.accent, alpha * 1.4) : rgba(pal.fg, alpha)
          ctx.lineWidth = 0.8
          ctx.stroke()
        }
      }
    }
    for (const p of pts) {
      ctx.beginPath()
      ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2)
      ctx.fillStyle = p.accent ? rgba(pal.accent, 0.58) : rgba(pal.fg, 0.34)
      ctx.fill()
    }
  },

  rb_pixel_snow(ctx, w, h, t, pal) {
    const count = 64
    for (let i = 0; i < count; i++) {
      const sx = hash2d(i, 1.9)
      const sy = hash2d(i, 6.2)
      const depth = 0.4 + hash2d(i, 4.4) * 0.9
      const size = Math.max(2, Math.round(depth * 4))
      const x = ((sx * w + Math.sin(t * (0.5 + depth * 0.4) + i) * 24 + t * 6 * depth) % w + w) % w
      const y = ((sy * h + t * (22 + depth * 28)) % h + h) % h
      const isAccent = i % 9 === 0
      ctx.fillStyle = isAccent ? rgba(pal.accent, 0.45 * depth) : rgba(pal.fg, 0.26 * depth)
      ctx.fillRect(Math.round(x / 2) * 2, Math.round(y / 2) * 2, size, size)
    }
  },

  rb_lightning(ctx, w, h, t, pal) {
    const bolts = 3
    for (let b = 0; b < bolts; b++) {
      const phase = Math.floor(t * 3.5 + b * 2.1)
      const flicker = 0.32 + 0.68 * Math.pow(Math.sin(t * 2.4 + b * 2.1) * 0.5 + 0.5, 2)
      const startX = w * (0.2 + b * 0.3 + (hash2d(phase, b) - 0.5) * 0.14)
      const segments = 12
      let curX = startX
      let curY = 0
      const stepY = h / segments

      // Soft ambient glow bolt
      ctx.beginPath()
      ctx.moveTo(curX, curY)
      const pts: Array<[number, number]> = [[curX, curY]]
      for (let s = 1; s <= segments; s++) {
        const jitter = (hash2d(phase * 13 + s, b * 7.3) - 0.5) * (w * 0.085)
        curX = Math.max(12, Math.min(w - 12, curX + jitter))
        curY = s * stepY
        pts.push([curX, curY])
        ctx.lineTo(curX, curY)
      }
      ctx.strokeStyle = rgba(pal.accent, 0.14 * flicker)
      ctx.lineWidth = 7
      ctx.lineCap = 'round'
      ctx.lineJoin = 'round'
      ctx.stroke()

      // Crisp inner plasma core
      ctx.beginPath()
      pts.forEach(([px, py], idx) => (idx === 0 ? ctx.moveTo(px, py) : ctx.lineTo(px, py)))
      ctx.strokeStyle = b === 1 ? rgba(pal.accent, 0.55 * flicker) : rgba(pal.fg, 0.32 * flicker)
      ctx.lineWidth = 1.2
      ctx.stroke()
    }
  },

  rb_galaxy(ctx, w, h, t, pal) {
    const cx = w * 0.5
    const cy = h * 0.48
    const maxR = Math.min(w, h) * 0.58

    const core = ctx.createRadialGradient(cx, cy, 2, cx, cy, maxR * 0.55)
    core.addColorStop(0, rgba(pal.accent, 0.28))
    core.addColorStop(0.42, rgba(pal.accent, 0.08))
    core.addColorStop(1, rgba(pal.accent, 0))
    ctx.fillStyle = core
    ctx.fillRect(0, 0, w, h)

    const arms = 3
    const stars = 120
    for (let i = 0; i < stars; i++) {
      const arm = i % arms
      const frac = (i / stars)
      const radius = 14 + Math.pow(frac, 0.85) * maxR
      const spiralAngle =
        (arm / arms) * Math.PI * 2 +
        frac * 4.6 +
        t * (0.14 - frac * 0.06) +
        (hash2d(i, 3.1) - 0.5) * 0.48
      const x = cx + Math.cos(spiralAngle) * radius * (w / Math.max(1, h) > 1.2 ? 1.18 : 1)
      const y = cy + Math.sin(spiralAngle) * radius * 0.72
      const twinkle = 0.55 + 0.45 * Math.sin(t * 1.8 + i * 1.7)
      const r = 0.8 + (1 - frac) * 1.6
      const isWarm = i % 3 === 0
      ctx.beginPath()
      ctx.arc(x, y, r, 0, Math.PI * 2)
      ctx.fillStyle = isWarm
        ? rgba(pal.accent, (0.25 + (1 - frac) * 0.45) * twinkle)
        : rgba(pal.fg, (0.18 + (1 - frac) * 0.36) * twinkle)
      ctx.fill()
    }
  },

  rb_dither(ctx, w, h, t, pal) {
    const pxSize = 6
    const cols = Math.ceil(w / pxSize)
    const rows = Math.ceil(h / pxSize)
    for (let r = 0; r < rows; r++) {
      const ny = (r / Math.max(1, rows)) * 3.0
      for (let c = 0; c < cols; c++) {
        const nx = (c / Math.max(1, cols)) * 4.0
        const val = smoothField(nx, ny, t * 0.85) * 0.5 + 0.5
        const threshold = (BAYER_4X4[r & 3][c & 3] + 0.5) / 16
        if (val > threshold + 0.12) {
          const hot = val > 0.72
          ctx.fillStyle = hot ? rgba(pal.accent, 0.24) : rgba(pal.fg, 0.11)
          ctx.fillRect(c * pxSize, r * pxSize, pxSize - 1, pxSize - 1)
        }
      }
    }
  },

  rb_letter_glitch(ctx, w, h, t, pal) {
    const cellW = 18
    const cellH = 22
    const cols = Math.ceil(w / cellW)
    const rows = Math.ceil(h / cellH)
    const tick = Math.floor(t * 2.2)
    ctx.font = '11px ui-monospace, SFMono-Regular, Menlo, monospace'
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const base = hash2d(c * 1.3, r * 2.7)
        if (base < 0.55) continue
        const stepBucket = Math.floor((tick + base * 17) / 3)
        const charIdx = Math.floor(hash2d(c + stepBucket, r * 3.1) * GLITCH_CHARS.length)
        const ch = GLITCH_CHARS[charIdx] || '0'
        const spark = hash2d(c + tick, r + tick) > 0.94
        ctx.fillStyle = spark ? rgba(pal.accent, 0.52) : rgba(pal.fg, 0.12 + (base - 0.55) * 0.22)
        ctx.fillText(ch, c * cellW + cellW * 0.5, r * cellH + cellH * 0.5)
      }
    }
  },
}

export const ReactBitsSkinsCanvas = memo(function ReactBitsSkinsCanvas({
  skin,
  speedKey,
  opacity,
}: {
  skin: ReactBitsSkinId
  speedKey: string
  opacity: number
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || typeof window === 'undefined') return
    const ctx = canvas.getContext('2d')
    if (!ctx) return

    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false
    const mult = reducedMotion ? 0 : (SPEED_MULT[speedKey] ?? 0.72)

    let width = 0
    let height = 0
    let rafId = 0
    let palette = readThemePalette(canvas)
    let startTs = performance.now()
    let lastDrawTs = 0

    const resize = () => {
      const parent = canvas.parentElement
      const rect = parent ? parent.getBoundingClientRect() : { width: 640, height: 360 }
      width = Math.max(120, Math.round(rect.width))
      height = Math.max(120, Math.round(rect.height))
      const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
      canvas.width = Math.round(width * dpr)
      canvas.height = Math.round(height * dpr)
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      palette = readThemePalette(canvas)
    }

    resize()

    const drawFrame = (ts: number) => {
      const elapsed = ((ts - startTs) / 1000) * mult
      ctx.clearRect(0, 0, width, height)
      const fn = DRAW_SKIN[skin]
      if (fn) fn(ctx, width, height, elapsed, palette)
    }

    drawFrame(startTs)

    const loop = (ts: number) => {
      if (!document.hidden && ts - lastDrawTs >= 33) {
        lastDrawTs = ts
        if (Math.floor(ts / 1500) !== Math.floor((ts - 33) / 1500)) {
          palette = readThemePalette(canvas)
        }
        drawFrame(ts)
      }
      rafId = window.requestAnimationFrame(loop)
    }

    if (mult > 0) {
      rafId = window.requestAnimationFrame(loop)
    }

    const ro =
      typeof ResizeObserver !== 'undefined'
        ? new ResizeObserver(() => {
            resize()
            drawFrame(performance.now())
          })
        : null
    if (ro && canvas.parentElement) ro.observe(canvas.parentElement)

    return () => {
      if (rafId) window.cancelAnimationFrame(rafId)
      ro?.disconnect()
    }
  }, [skin, speedKey])

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      data-slot="reactbits-skin-canvas"
      data-rb-skin={skin}
      className="h-full w-full block"
      style={{ opacity }}
    />
  )
})
