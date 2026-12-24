import { type CSSProperties, useEffect } from 'react'
import {
  ZENKO_KITSUNE_RUNS,
  ZENKO_KITSUNE_VIEWBOX,
  resolveKitsuneCssVars,
} from '@/lib/zenko-logo-data'
import { cn } from '@/lib/utils'

const KITSUNE_DEFS_HOST_ID = 'zenko-kitsune-svg-defs'
const KITSUNE_SYMBOL_ID = 'zenko-kitsune-mark-symbol'
const SVG_NS = 'http://www.w3.org/2000/svg'

let defsMounted = false

function ensureKitsuneSymbolMounted(): boolean {
  if (typeof document === 'undefined') return false
  if (defsMounted && document.getElementById(KITSUNE_SYMBOL_ID)) return true
  if (document.getElementById(KITSUNE_SYMBOL_ID)) {
    defsMounted = true
    return true
  }

  const svg = document.createElementNS(SVG_NS, 'svg')
  svg.id = KITSUNE_DEFS_HOST_ID
  svg.setAttribute('aria-hidden', 'true')
  svg.setAttribute('width', '0')
  svg.setAttribute('height', '0')
  svg.style.position = 'absolute'
  svg.style.width = '0'
  svg.style.height = '0'
  svg.style.overflow = 'hidden'
  svg.style.pointerEvents = 'none'

  const defs = document.createElementNS(SVG_NS, 'defs')
  const symbol = document.createElementNS(SVG_NS, 'symbol')
  symbol.id = KITSUNE_SYMBOL_ID
  symbol.setAttribute('viewBox', ZENKO_KITSUNE_VIEWBOX)

  for (let i = 0; i < ZENKO_KITSUNE_RUNS.length; i++) {
    const [layer, d] = ZENKO_KITSUNE_RUNS[i]
    const path = document.createElementNS(SVG_NS, 'path')
    path.setAttribute('d', d)
    path.setAttribute('fill', `var(--zk-${layer})`)
    symbol.appendChild(path)
  }

  defs.appendChild(symbol)
  svg.appendChild(defs)
  document.body.appendChild(svg)
  defsMounted = true
  return true
}

interface ZenkoFoxLogoProps {
  className?: string
  size?: number
  status?: 'idle' | 'running' | 'waiting_approval' | 'error'
  variant?: string
  fillColor?: string
}

/**
 * Canonical Zenko nine-tailed Kitsune vector mark.
 * Automatically adapts its 8 tonal flame, shadow, and fur layers to the active theme's
 * dynamic `--accent` token (or `var(--destructive)` on error / explicit `fillColor` override)
 * using a singleton shared `<symbol>` so every instance renders with a single `<use>` node.
 */
export function ZenkoFoxLogo({
  className,
  size = 22,
  status = 'idle',
  variant = 'fox',
  fillColor,
}: ZenkoFoxLogoProps) {
  useEffect(() => {
    ensureKitsuneSymbolMounted()
  }, [])

  if (variant === 'hidden') return null

  const resolvedAccent =
    fillColor || (status === 'error' ? 'var(--destructive)' : 'var(--accent)')
  const cssVars = resolveKitsuneCssVars(resolvedAccent) as CSSProperties
  const canUseSymbol = typeof document !== 'undefined' && ensureKitsuneSymbolMounted()

  return (
    <svg
      width={size}
      height={size}
      viewBox={ZENKO_KITSUNE_VIEWBOX}
      fill="none"
      style={cssVars}
      className={cn(
        'shrink-0 transition-transform duration-200',
        status === 'running' && 'animate-pulse',
        className,
      )}
      aria-hidden="true"
    >
      {canUseSymbol ? (
        <use href={`#${KITSUNE_SYMBOL_ID}`} />
      ) : (
        ZENKO_KITSUNE_RUNS.map(([layer, d], idx) => (
          <path key={idx} d={d} fill={`var(--zk-${layer})`} />
        ))
      )}
    </svg>
  )
}
