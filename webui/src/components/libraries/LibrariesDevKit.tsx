'use client'

/**
 * Libraries.dev ThinkingOrb (9 hand-tuned states) & MetalFx / MetalText / MetalBadge
 * zero-dependency React/SVG/CSS implementations respecting Zenko's global theme tokens
 * and reduced-motion preferences with zero WebGL context loss risks.
 */
import { useRef, useState, type CSSProperties, type ReactNode } from 'react'
import { useReducedMotion } from 'motion/react'
import { cn } from '@/lib/utils'

/* ----------------------------------------------------------------------------
 * 1. Libraries.dev ThinkingOrb (9 states, tuned for 20px inline & 64px avatar)
 * -------------------------------------------------------------------------- */

export type ThinkingOrbState =
  | 'working'
  | 'searching'
  | 'solving'
  | 'listening'
  | 'connecting'
  | 'weaving'
  | 'composing'
  | 'breathing'
  | 'shaping'

export const THINKING_ORB_STATES: readonly ThinkingOrbState[] = [
  'working',
  'searching',
  'solving',
  'listening',
  'connecting',
  'weaving',
  'composing',
  'breathing',
  'shaping',
]

export function LibrariesThinkingOrb({
  state = 'working',
  size = 20,
  speed = 1,
  paused = false,
  color,
  baseColor,
  className,
}: {
  state?: ThinkingOrbState
  size?: number
  speed?: number
  dark?: boolean
  paused?: boolean
  color?: string
  baseColor?: string
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  const accent = color || 'var(--accent)'
  const dim = baseColor || 'color-mix(in srgb, var(--accent) 28%, var(--border))'
  const dur = (base: number) => `${(base / Math.max(0.25, speed)).toFixed(2)}s`
  const anim = (name: string, base: number, timing = 'linear') =>
    paused || reduce ? undefined : `${name} ${dur(base)} ${timing} infinite`

  const isSmall = size <= 28
  const sw = isSmall ? 2.4 : 1.8

  return (
    <span
      data-slot="libraries-thinking-orb"
      data-state={state}
      role="status"
      aria-label={`Agent ${state}`}
      className={cn('inline-flex shrink-0 items-center justify-center', className)}
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} viewBox="0 0 64 64" fill="none" aria-hidden="true">
        {state === 'working' ? (
          <>
            <circle cx="32" cy="32" r="22" stroke={dim} strokeWidth={sw} />
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 1.8) }}>
              <path
                d="M32 10 A22 22 0 0 1 54 32"
                stroke={accent}
                strokeWidth={sw + 0.8}
                strokeLinecap="round"
              />
              <circle cx="54" cy="32" r={isSmall ? 4.2 : 3.2} fill={accent} />
            </g>
            <circle
              cx="32"
              cy="32"
              r={isSmall ? 8 : 6.5}
              fill={accent}
              fillOpacity="0.88"
              style={{ transformOrigin: '32px 32px', animation: anim('pulse', 1.6, 'ease-in-out') }}
            />
          </>
        ) : state === 'searching' ? (
          <>
            <circle cx="32" cy="32" r="24" stroke={dim} strokeWidth={sw} />
            <circle cx="32" cy="32" r="14" stroke={dim} strokeWidth={sw * 0.8} strokeDasharray="3 4" />
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 2.1) }}>
              <line x1="32" y1="32" x2="32" y2="8" stroke={accent} strokeWidth={sw + 0.6} strokeLinecap="round" />
              <path d="M32 32 L32 8 A24 24 0 0 1 51 18 Z" fill={accent} fillOpacity="0.22" />
            </g>
            <circle cx="32" cy="32" r="4" fill={accent} />
          </>
        ) : state === 'solving' ? (
          <>
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 4.2) }}>
              <polygon points="32,8 53,20 53,44 32,56 11,44 11,20" stroke={dim} strokeWidth={sw} />
              <circle cx="32" cy="8" r="3.6" fill={accent} />
              <circle cx="53" cy="44" r="3.6" fill={accent} />
              <circle cx="11" cy="44" r="3.6" fill={accent} />
            </g>
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 2.8) }}>
              <polygon points="32,18 44,39 20,39" stroke={accent} strokeWidth={sw} fill={accent} fillOpacity="0.16" />
            </g>
          </>
        ) : state === 'listening' ? (
          <>
            <circle cx="32" cy="32" r="24" stroke={dim} strokeWidth={sw} />
            {[18, 25, 32, 39, 46].map((x, idx) => {
              const h = idx === 2 ? 26 : idx === 1 || idx === 3 ? 18 : 11
              return (
                <rect
                  key={x}
                  x={x - 2.2}
                  y={32 - h / 2}
                  width="4.4"
                  height={h}
                  rx="2.2"
                  fill={accent}
                  style={{
                    transformOrigin: `${x}px 32px`,
                    animation: anim('pulse', 1.1 + idx * 0.14, 'ease-in-out'),
                  }}
                />
              )
            })}
          </>
        ) : state === 'connecting' ? (
          <>
            <line x1="16" y1="32" x2="48" y2="32" stroke={dim} strokeWidth={sw} strokeDasharray="4 4" />
            <circle cx="16" cy="32" r="7" fill={accent} fillOpacity="0.88" />
            <circle cx="48" cy="32" r="7" fill={accent} fillOpacity="0.88" />
            <circle
              cx="32"
              cy="32"
              r="4.5"
              fill={accent}
              style={{ transformOrigin: '32px 32px', animation: anim('ping', 1.5, 'ease-out') }}
            />
          </>
        ) : state === 'weaving' ? (
          <>
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 3.4) }}>
              <ellipse cx="32" cy="32" rx="23" ry="11" stroke={accent} strokeWidth={sw} />
              <ellipse
                cx="32"
                cy="32"
                rx="23"
                ry="11"
                stroke={accent}
                strokeOpacity="0.65"
                strokeWidth={sw}
                transform="rotate(60 32 32)"
              />
              <ellipse
                cx="32"
                cy="32"
                rx="23"
                ry="11"
                stroke={dim}
                strokeWidth={sw}
                transform="rotate(120 32 32)"
              />
            </g>
            <circle cx="32" cy="32" r="4.5" fill={accent} />
          </>
        ) : state === 'composing' ? (
          <>
            <circle cx="32" cy="32" r="22" stroke={dim} strokeWidth={sw} />
            <path
              d="M19 42 Q26 24 32 32 T45 22"
              stroke={accent}
              strokeWidth={sw + 0.8}
              strokeLinecap="round"
              fill="none"
              style={{ animation: anim('pulse', 1.4, 'ease-in-out') }}
            />
            <circle cx="45" cy="22" r="4" fill={accent} />
          </>
        ) : state === 'shaping' ? (
          <>
            <g style={{ transformOrigin: '32px 32px', animation: anim('spin', 5) }}>
              <rect
                x="15"
                y="15"
                width="34"
                height="34"
                rx="10"
                stroke={accent}
                strokeWidth={sw}
                fill={accent}
                fillOpacity="0.16"
              />
            </g>
            <circle
              cx="32"
              cy="32"
              r="9"
              stroke={dim}
              strokeWidth={sw}
              style={{ transformOrigin: '32px 32px', animation: anim('pulse', 2, 'ease-in-out') }}
            />
          </>
        ) : (
          /* breathing */
          <>
            <circle
              cx="32"
              cy="32"
              r="22"
              fill={accent}
              fillOpacity="0.14"
              stroke={dim}
              strokeWidth={sw}
              style={{ transformOrigin: '32px 32px', animation: anim('pulse', 2.4, 'ease-in-out') }}
            />
            <circle
              cx="32"
              cy="32"
              r="11"
              fill={accent}
              fillOpacity="0.88"
              style={{ transformOrigin: '32px 32px', animation: anim('pulse', 2.4, 'ease-in-out') }}
            />
          </>
        )}
      </svg>
    </span>
  )
}

/* ----------------------------------------------------------------------------
 * 2. Libraries.dev MetalFx, MetalText & MetalBadge
 * -------------------------------------------------------------------------- */

export type MetalPreset = 'chromatic' | 'silver' | 'gold'

const METAL_RING_GRADIENTS: Readonly<Record<MetalPreset, string>> = {
  chromatic:
    'conic-gradient(from var(--metal-angle, 40deg), rgba(255,255,255,0.85), var(--accent), rgba(147,197,253,0.9), rgba(244,114,182,0.85), rgba(255,255,255,0.85))',
  silver:
    'conic-gradient(from var(--metal-angle, 40deg), rgba(255,255,255,0.92), rgba(148,163,184,0.6), rgba(241,245,249,0.95), rgba(100,116,139,0.55), rgba(255,255,255,0.92))',
  gold:
    'conic-gradient(from var(--metal-angle, 40deg), rgba(254,243,199,0.95), rgba(245,158,11,0.88), rgba(253,230,138,0.95), rgba(180,83,9,0.72), rgba(254,243,199,0.95))',
}

export function LibrariesMetalFx({
  preset = 'chromatic',
  variant = 'button',
  strength = 1,
  innerShadow = true,
  disableGlow = false,
  paused = false,
  className,
  children,
}: {
  preset?: MetalPreset
  variant?: 'button' | 'circle'
  strength?: number
  theme?: 'light' | 'dark'
  innerShadow?: boolean
  disableGlow?: boolean
  paused?: boolean
  className?: string
  children: ReactNode
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [angle, setAngle] = useState(42)
  const [tilt, setTilt] = useState({ x: 0, y: 0 })
  const reduce = useReducedMotion() ?? false

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (paused || reduce || !ref.current) return
    const rect = ref.current.getBoundingClientRect()
    const dx = e.clientX - (rect.left + rect.width / 2)
    const dy = e.clientY - (rect.top + rect.height / 2)
    const deg = (Math.atan2(dy, dx) * 180) / Math.PI + 90
    setAngle(Math.round(deg))
    setTilt({
      x: Math.max(-1, Math.min(1, dx / Math.max(1, rect.width / 2))),
      y: Math.max(-1, Math.min(1, dy / Math.max(1, rect.height / 2))),
    })
  }

  const handlePointerLeave = () => {
    setTilt({ x: 0, y: 0 })
  }

  const isCircle = variant === 'circle'
  const clamped = Math.max(0.15, Math.min(1, strength))

  return (
    <div
      ref={ref}
      data-slot="libraries-metal-fx"
      data-preset={preset}
      data-variant={variant}
      onPointerMove={handlePointerMove}
      onPointerLeave={handlePointerLeave}
      style={
        {
          '--metal-angle': `${angle}deg`,
          background: METAL_RING_GRADIENTS[preset],
          padding: '1.5px',
          transform:
            !reduce && (tilt.x !== 0 || tilt.y !== 0)
              ? `perspective(240px) rotateX(${(-tilt.y * 5).toFixed(1)}deg) rotateY(${(tilt.x * 5).toFixed(1)}deg)`
              : undefined,
          boxShadow: disableGlow
            ? undefined
            : `0 0 ${Math.round(14 * clamped)}px color-mix(in srgb, var(--accent) ${Math.round(28 * clamped)}%, transparent)`,
        } as CSSProperties
      }
      className={cn(
        'relative inline-flex items-center justify-center transition-transform duration-150',
        isCircle ? 'rounded-full' : 'rounded-[11px]',
        className,
      )}
    >
      <div
        className={cn(
          'relative inline-flex items-center justify-center overflow-hidden bg-[var(--card)]',
          isCircle ? 'rounded-full' : 'rounded-[9.5px]',
          innerShadow && 'shadow-[inset_0_1px_1px_rgba(255,255,255,0.28)]',
        )}
      >
        {children}
      </div>
    </div>
  )
}

export function LibrariesMetalText({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <span
      data-slot="libraries-metal-text"
      className={cn(
        'bg-gradient-to-b from-[var(--fg)] via-[var(--fg)]/80 to-[var(--muted)] bg-clip-text font-semibold tracking-tight text-transparent',
        className,
      )}
    >
      {children}
    </span>
  )
}

export function LibrariesMetalBadge({
  preset = 'chromatic',
  children,
  className,
}: {
  preset?: MetalPreset
  children: ReactNode
  className?: string
}) {
  return (
    <LibrariesMetalFx preset={preset} variant="button" strength={0.65} className="rounded-full!">
      <span
        data-slot="libraries-metal-badge"
        className={cn(
          'inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium tracking-wide text-[var(--fg)]',
          className,
        )}
      >
        {children}
      </span>
    </LibrariesMetalFx>
  )
}
