'use client'

/**
 * BoardUI Components (`Chip` & `ComposerLoader`) integrated cleanly into Zenko.
 *
 * `ComposerLoader` implements the exact SVG perimeter-normalized multi-layer
 * dash refraction + inward bloom architecture from boardui.com/components/composer-loader,
 * adapted with zero external template dependencies and theme-harmonized defaults.
 */
import { useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { X } from 'lucide-react'
import { cn } from '@/lib/utils'

/* ----------------------------------------------------------------------------
 * 1. BoardUI Chip
 * -------------------------------------------------------------------------- */

export type BoardUiChipTone = 'neutral' | 'accent' | 'subtle'

export function BoardUiChip({
  label,
  icon,
  tone = 'neutral',
  selected = false,
  onClick,
  onRemove,
  className,
}: {
  label: string
  icon?: ReactNode
  tone?: BoardUiChipTone
  selected?: boolean
  onClick?: () => void
  onRemove?: () => void
  className?: string
}) {
  const toneStyles: Record<BoardUiChipTone, string> = {
    neutral: selected
      ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
      : 'border-[var(--border)] bg-[var(--card)] text-[var(--fg)]/90 hover:border-[var(--border-strong)]',
    accent:
      'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] text-[var(--accent)]',
    subtle:
      'border-[var(--border)]/70 bg-[var(--surface)]/80 text-[var(--muted)] hover:text-[var(--fg)]',
  }

  const interactive = Boolean(onClick)

  return (
    <span
      data-slot="boardui-chip"
      data-selected={selected ? 'true' : undefined}
      onClick={onClick}
      role={interactive ? 'button' : undefined}
      tabIndex={interactive ? 0 : undefined}
      onKeyDown={
        interactive
          ? (e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault()
                onClick?.()
              }
            }
          : undefined
      }
      className={cn(
        'inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-[12px] font-medium shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] transition-all duration-150 select-none',
        interactive && 'cursor-pointer active:scale-[0.97]',
        toneStyles[tone],
        className,
      )}
    >
      {icon ? (
        <span className="inline-flex shrink-0 items-center text-current opacity-80 [&>svg]:size-3.5">
          {icon}
        </span>
      ) : null}
      <span className="truncate">{label}</span>
      {onRemove ? (
        <button
          type="button"
          aria-label={`Remove ${label}`}
          onClick={(e) => {
            e.stopPropagation()
            onRemove()
          }}
          className="-mr-0.5 inline-flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-full text-current opacity-65 transition-opacity hover:bg-[var(--fg)]/10 hover:opacity-100"
        >
          <X className="size-3" />
        </button>
      ) : null}
    </span>
  )
}

/* ----------------------------------------------------------------------------
 * 2. BoardUI ComposerLoader (exact perimeter-normalized SVG light band + bloom)
 * -------------------------------------------------------------------------- */

export interface BoardUiComposerLoaderProps {
  children: ReactNode
  /** Show the light. Fades in/out — flip it while awaiting a response. */
  active?: boolean
  /** Four gradient colors, spread across the pill left -> right. */
  colors?: [string, string, string, string]
  /** Seconds per full lap. */
  speed?: number
  /** Overall light opacity. */
  intensity?: number
  /** How far the bloom bleeds inward from the rim, px. */
  bloom?: number
  /** Bloom layer opacity. */
  bloomStrength?: number
  /** How much of the perimeter the band occupies, degrees (of 360). */
  arc?: number
  /** Reverse the travel direction. */
  reverse?: boolean
  /** Corner radius, px. Defaults to a soft composer pill radius. */
  radius?: number
  /** Width of the crisp line, px; the tight glow scales with it. */
  line?: number
  /** Draw the wide bloom alone, no line or tight glow. */
  bloomOnly?: boolean
  /** Enable blurred tight neon glow halo around the line (true by default). */
  glow?: boolean
  /** Paint the pill surface behind the light. */
  surface?: boolean
  /** Fade the band's two ends instead of cutting them, 0–1. */
  taper?: number
  /** How the light composites over what's beneath. */
  blend?: CSSProperties['mixBlendMode']
  /** Moves the band forward along the lap, 0–1. */
  offset?: number
  className?: string
}

const DEFAULT_COLORS: [string, string, string, string] = [
  '#5eead4',
  '#46baec',
  '#e633a4',
  '#00faa7',
]

function isHex6(v: string): boolean {
  return v.startsWith('#') && v.length === 7 && /^#[0-9a-fA-F]{6}$/.test(v)
}

function hexTriplet(hex: string): [number, number, number] {
  return [
    parseInt(hex.slice(1, 3), 16) || 0,
    parseInt(hex.slice(3, 5), 16) || 0,
    parseInt(hex.slice(5, 7), 16) || 0,
  ]
}

function blendMidStop(c1: string, c2: string): string {
  if (isHex6(c1) && isHex6(c2)) {
    const t1 = hexTriplet(c1)
    const t2 = hexTriplet(c2)
    return `rgb(${t1.map((v, i) => Math.round((v + t2[i]) / 2)).join(',')})`
  }
  return `color-mix(in srgb, ${c1} 50%, ${c2})`
}

export function BoardUiComposerLoader({
  children,
  active = true,
  colors = DEFAULT_COLORS,
  speed = 4.5,
  intensity = 0.72,
  bloom = 14,
  bloomStrength = 0.3,
  arc = 120,
  reverse = false,
  radius = 20,
  line = 2.5,
  bloomOnly = false,
  glow = true,
  surface = false,
  taper = 0,
  blend,
  offset = 0,
  className,
}: BoardUiComposerLoaderProps) {
  const gradientId = `bui-cl-${useId().replace(/[^a-zA-Z0-9]/g, '')}`
  const clipRef = useRef<HTMLSpanElement>(null)
  const [box, setBox] = useState({ w: 640, h: 84 })

  useEffect(() => {
    const el = clipRef.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const update = () =>
      setBox({ w: Math.max(1, el.clientWidth), h: Math.max(1, el.clientHeight) })
    update()
    const observer = new ResizeObserver(update)
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  const [c0, c1, c2, c3] = colors
  const mid = blendMidStop(c1, c2)

  const band = (arc / 360) * 100
  const rx = radius ?? box.h / 2
  const cornerRadius = radius ?? 9999
  const direction = reverse ? 'reverse' : 'normal'

  const cornerR = Math.min(rx, box.w / 2, box.h / 2)
  const perimeter = Math.max(1, 2 * (box.w + box.h) - 8 * cornerR + 2 * Math.PI * cornerR)
  const pxUnits = (px: number) => (px * 100) / perimeter
  const dashPhase = (len: number, backPx: number) =>
    (reverse ? pxUnits(backPx) : len - band + pxUnits(backPx)) - offset * 100

  const TAPER_STEPS = 10
  const CRISP_BLUR = taper > 0 ? Math.max(0.5, line * 0.8) : 0.5

  const stroke = (
    width: number,
    blur: number,
    opacity: number,
    dashLen: number,
    backPx: number,
  ) => {
    const copies = taper > 0 ? TAPER_STEPS : 1
    return Array.from({ length: copies }, (_, index) => {
      const len = dashLen * (1 - (taper * index) / copies)
      const phase = dashPhase(dashLen, backPx) - (dashLen - len) / 2
      return (
        <rect
          key={index}
          x={0}
          y={0}
          width={box.w}
          height={box.h}
          rx={cornerR}
          pathLength={100}
          fill="none"
          stroke={`url(#${gradientId})`}
          strokeWidth={width}
          strokeLinecap="round"
          strokeDasharray={`${len} ${100 - len}`}
          className="bui-composer-loader-rect"
          filter={
            blur > 0 ? `url(#${gradientId}-b${String(blur).replace('.', '_')})` : undefined
          }
          style={{
            opacity: opacity / copies,
            animation: `bui-composer-loader-dash ${speed}s linear ${(phase * speed) / 100}s infinite ${direction}`,
          }}
        />
      )
    })
  }

  const blurFilter = (r: number) => (
    <filter
      key={r}
      id={`${gradientId}-b${String(r).replace('.', '_')}`}
      x="-50%"
      y="-50%"
      width="200%"
      height="200%"
    >
      <feGaussianBlur stdDeviation={r} />
    </filter>
  )

  return (
    <div data-slot="boardui-composer-loader" data-active={active ? 'true' : 'false'} className={cn('relative w-full', className)}>
      {surface ? (
        <span
          aria-hidden="true"
          className="absolute inset-0 bg-[var(--card)] shadow-xs"
          style={{ borderRadius: cornerRadius }}
        />
      ) : null}

      <span
        ref={clipRef}
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 z-10 overflow-hidden"
        style={{
          borderRadius: cornerRadius,
          opacity: active ? 1 : 0,
          transition: 'opacity 450ms ease',
          mixBlendMode: blend,
        }}
      >
        <svg
          width="100%"
          height="100%"
          viewBox={`0 0 ${box.w} ${box.h}`}
          preserveAspectRatio="none"
          style={{ opacity: intensity }}
        >
          <defs>
            <linearGradient id={gradientId} x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" stopColor={c0} />
              <stop offset="30%" stopColor={c1} />
              <stop offset="50%" stopColor={mid} />
              <stop offset="70%" stopColor={c2} />
              <stop offset="100%" stopColor={c3} />
            </linearGradient>
            {[14, 6, CRISP_BLUR].map(blurFilter)}
          </defs>
          {bloom > 0 && glow && stroke(bloom * 2, 14, bloomStrength, band * 0.9, bloom + 16)}
          {!bloomOnly && glow && stroke(line * 3.2, 6, 0.8, band * 0.95, 10)}
          {!bloomOnly && stroke(line, glow ? CRISP_BLUR : 0, 1, band, 0)}
        </svg>
      </span>

      <div className="relative z-[1] w-full">{children}</div>
    </div>
  )
}
