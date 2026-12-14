'use client'

import { useId, type CSSProperties, type ReactNode } from 'react'
import { BoardUiComposerLoader } from '@/components/boardui/BoardUiKit'
import { ComposerBeam } from '@/components/ui/ComposerBeam'
import type { ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'

export type ComposerRimLoaderStyle =
  | 'none'
  | 'boardui_composer_loader'
  | 'libraries_border_beam'
  | 'conic_sweep'
  | 'dual_comet'
  | 'pulse_halo'
  | 'dashed_marching'
  | 'shimmer_top_bar'

export type ComposerRimColorTone =
  | 'theme_accent'
  | 'iridescent'
  | 'vermilion_ember'
  | 'ocean'
  | 'sunset'
  | 'emerald'
  | 'mono'
  | 'custom'

export interface RimLoaderPalette {
  colors: [string, string, string, string]
  primary: string
  secondary: string
  beamVariant: 'theme_accent' | 'colorful' | 'mono' | 'ocean' | 'sunset'
}

const RIM_PALETTE_TABLE: Readonly<Record<Exclude<ComposerRimColorTone, 'custom'>, RimLoaderPalette>> = {
  theme_accent: {
    colors: [
      'var(--accent)',
      'color-mix(in srgb, var(--accent) 72%, var(--fg))',
      'color-mix(in srgb, var(--accent) 88%, var(--primary))',
      'var(--accent)',
    ],
    primary: 'var(--accent)',
    secondary: 'color-mix(in srgb, var(--accent) 55%, var(--fg))',
    beamVariant: 'theme_accent',
  },
  iridescent: {
    colors: ['#5eead4', '#46baec', '#e633a4', '#00faa7'],
    primary: '#46baec',
    secondary: '#e633a4',
    beamVariant: 'colorful',
  },
  vermilion_ember: {
    colors: ['#f97316', '#ea5829', '#ef4444', '#fbbf24'],
    primary: '#ea5829',
    secondary: '#fbbf24',
    beamVariant: 'sunset',
  },
  ocean: {
    colors: ['#22d3ee', '#38bdf8', '#6366f1', '#2dd4bf'],
    primary: '#38bdf8',
    secondary: '#6366f1',
    beamVariant: 'ocean',
  },
  sunset: {
    colors: ['#fbbf24', '#fb7185', '#f97316', '#e879f9'],
    primary: '#f97316',
    secondary: '#fb7185',
    beamVariant: 'sunset',
  },
  emerald: {
    colors: ['#34d399', '#10b981', '#2dd4bf', '#a7f3d0'],
    primary: '#10b981',
    secondary: '#2dd4bf',
    beamVariant: 'ocean',
  },
  mono: {
    colors: [
      'var(--muted)',
      'var(--fg)',
      'color-mix(in srgb, var(--fg) 72%, var(--muted))',
      'var(--muted)',
    ],
    primary: 'var(--fg)',
    secondary: 'var(--muted)',
    beamVariant: 'mono',
  },
}

const SPEED_SECONDS_TABLE: Readonly<Record<'fast' | 'normal' | 'calm', number>> = {
  fast: 2.2,
  normal: 4.0,
  calm: 6.5,
}

function isHexColor(v: string | undefined): v is string {
  return Boolean(v && /^#[0-9a-fA-F]{6}$/.test(v.trim()))
}

export function resolveRimLoaderPalette(
  chatSlot?: ComponentSlots['chat_page'],
): RimLoaderPalette {
  const tone = (chatSlot?.composer_loader_color_tone || 'theme_accent') as ComposerRimColorTone
  if (tone === 'custom') {
    const p = isHexColor(chatSlot?.composer_loader_color_primary)
      ? chatSlot!.composer_loader_color_primary!.trim()
      : 'var(--accent)'
    const s = isHexColor(chatSlot?.composer_loader_color_secondary)
      ? chatSlot!.composer_loader_color_secondary!.trim()
      : 'color-mix(in srgb, var(--accent) 55%, var(--fg))'
    return {
      colors: [p, s, p, s],
      primary: p,
      secondary: s,
      beamVariant: 'colorful',
    }
  }
  return RIM_PALETTE_TABLE[tone] || RIM_PALETTE_TABLE.theme_accent
}

export interface ComposerRimLoaderProps {
  children: ReactNode
  chatSlot?: ComponentSlots['chat_page']
  active: boolean
  themeMode?: 'dark' | 'light'
  radius?: number
  className?: string
}

/**
 * Standalone Active Rim Loader wrapping the Prompt Composer while Zenko works.
 * Supports 8 distinct animated rim effects, 8 color palettes (including custom
 * primary/secondary hex pickers), cadence control, glow strength, and its own
 * independent per-component border/radius/background chrome.
 */
export function ComposerRimLoader({
  children,
  chatSlot,
  active,
  themeMode = 'dark',
  radius = 20,
  className,
}: ComposerRimLoaderProps) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, '')
  const style = (chatSlot?.composer_loader_style || 'none') as ComposerRimLoaderStyle
  const speedKey = (chatSlot?.composer_loader_speed || 'normal') as 'fast' | 'normal' | 'calm'
  const speedSec = SPEED_SECONDS_TABLE[speedKey] ?? 4.0
  const strength = Math.max(0.2, Math.min(1, Number(chatSlot?.composer_loader_strength ?? 0.75)))
  const useGradient = chatSlot?.composer_loader_gradient !== false
  const useGlow = chatSlot?.composer_loader_glow !== false
  const rawPalette = resolveRimLoaderPalette(chatSlot)
  const flatColor = rawPalette.colors[0]
  const palette: RimLoaderPalette = useGradient
    ? rawPalette
    : {
        ...rawPalette,
        colors: [flatColor, flatColor, flatColor, flatColor],
        secondary: rawPalette.primary,
        beamVariant: 'mono',
      }
  const rimChrome = resolveComponentChrome(chatSlot, 'composer_rim_loader')

  if (style === 'none') {
    return rimChrome ? (
      <div data-slot="composer-rim-loader" data-rim-style="none" className={cn(rimChrome, className)}>
        {children}
      </div>
    ) : (
      <>{children}</>
    )
  }

  if (style === 'boardui_composer_loader') {
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="boardui_composer_loader"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', rimChrome, className)}
      >
        <BoardUiComposerLoader
          active={active}
          colors={palette.colors}
          speed={speedSec}
          intensity={strength}
          bloom={useGlow ? 14 : 0}
          bloomStrength={useGlow ? 0.3 : 0}
          glow={useGlow}
          surface={active}
          radius={radius}
        >
          {children}
        </BoardUiComposerLoader>
      </div>
    )
  }

  if (style === 'libraries_border_beam') {
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="libraries_border_beam"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', rimChrome, className)}
      >
        <ComposerBeam
          animation={useGlow ? 'border_beam_md' : 'border_beam_line'}
          trigger={active ? 'always' : 'while_working'}
          colorVariant={useGradient ? palette.beamVariant : 'mono'}
          strength={useGlow ? strength : Math.min(strength, 0.55)}
          isWorking={active}
          themeMode={themeMode}
        >
          {children}
        </ComposerBeam>
      </div>
    )
  }

  if (style === 'conic_sweep') {
    const [c0, c1, c2, c3] = palette.colors
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="conic_sweep"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', active && 'p-[1.5px]', rimChrome, className)}
        style={{ borderRadius: `${radius}px` }}
      >
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 overflow-hidden"
          style={{ borderRadius: `${radius}px` }}
        >
          <span
            className={cn(
              'pointer-events-none absolute -inset-[80%] transition-opacity duration-300',
              active ? 'zenko-rim-spin' : 'opacity-0',
            )}
            style={
              {
                opacity: active ? strength : 0,
                animationDuration: `${speedSec}s`,
                background: useGradient
                  ? `conic-gradient(from 0deg, transparent 0deg, ${c0} 60deg, ${c1} 125deg, transparent 190deg, ${c2} 255deg, ${c3} 320deg, transparent 360deg)`
                  : `conic-gradient(from 0deg, transparent 0deg, ${palette.primary} 95deg, transparent 170deg, transparent 360deg)`,
              } as CSSProperties
            }
          />
        </span>
        <div
          className={cn('relative z-10', active ? 'bg-[var(--bg)]' : 'bg-transparent')}
          style={{ borderRadius: `${Math.max(2, radius - 2)}px` }}
        >
          {children}
        </div>
      </div>
    )
  }

  if (style === 'dual_comet') {
    const gradId = `zrim-dual-${uid}`
    const [c0, c1, c2, c3] = palette.colors
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="dual_comet"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', rimChrome, className)}
        style={{ borderRadius: `${radius}px` }}
      >
        <svg
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-20 size-full overflow-visible transition-opacity duration-300"
          style={{ opacity: active ? strength : 0 }}
        >
          <defs>
            <linearGradient id={gradId} x1="0%" y1="0%" x2="100%" y2="0%">
              <stop offset="0%" stopColor={c0} />
              <stop offset="35%" stopColor={c1} />
              <stop offset="70%" stopColor={c2} />
              <stop offset="100%" stopColor={c3} />
            </linearGradient>
          </defs>
          <rect
            x="1"
            y="1"
            width="calc(100% - 2px)"
            height="calc(100% - 2px)"
            rx={radius}
            fill="none"
            stroke={useGradient ? `url(#${gradId})` : palette.primary}
            strokeWidth="2.25"
            strokeLinecap="round"
            pathLength={100}
            strokeDasharray="18 32"
            className={active ? 'zenko-rim-dash' : undefined}
            style={{
              animationDuration: `${speedSec}s`,
              filter: useGlow ? `drop-shadow(0 0 6px ${palette.primary})` : undefined,
            }}
          />
        </svg>
        <div className="relative z-10">{children}</div>
      </div>
    )
  }

  if (style === 'pulse_halo') {
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="pulse_halo"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', rimChrome, className)}
        style={{ borderRadius: `${radius}px` }}
      >
        <span
          aria-hidden="true"
          className={cn(
            'pointer-events-none absolute -inset-[2px] z-0 transition-opacity duration-300',
            active && 'zenko-rim-breathe',
          )}
          style={{
            borderRadius: `${radius + 2}px`,
            opacity: active ? strength : 0,
            animationDuration: `${speedSec}s`,
            boxShadow: useGlow
              ? `0 0 0 1.5px ${palette.primary}, 0 0 22px -4px ${palette.primary}, 0 0 34px -10px ${palette.secondary}`
              : `0 0 0 1.5px ${palette.primary}`,
          }}
        />
        <div className="relative z-10">{children}</div>
      </div>
    )
  }

  if (style === 'dashed_marching') {
    const gradId = `zrim-march-${uid}`
    const [c0, c1, c2, c3] = palette.colors
    return (
      <div
        data-slot="composer-rim-loader"
        data-rim-style="dashed_marching"
        data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
        data-rim-gradient={useGradient ? 'on' : 'off'}
        data-rim-glow={useGlow ? 'on' : 'off'}
        className={cn('relative', rimChrome, className)}
        style={{ borderRadius: `${radius}px` }}
      >
        <svg
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 z-20 size-full overflow-visible transition-opacity duration-300"
          style={{ opacity: active ? strength : 0 }}
        >
          <defs>
            <linearGradient id={gradId} x1="0%" y1="0%" x2="100%" y2="0%">
              <stop offset="0%" stopColor={c0} />
              <stop offset="40%" stopColor={c1} />
              <stop offset="75%" stopColor={c2} />
              <stop offset="100%" stopColor={c3} />
            </linearGradient>
          </defs>
          <rect
            x="1"
            y="1"
            width="calc(100% - 2px)"
            height="calc(100% - 2px)"
            rx={radius}
            fill="none"
            stroke={useGradient ? `url(#${gradId})` : palette.primary}
            strokeWidth="1.6"
            strokeLinecap="round"
            pathLength={100}
            strokeDasharray="3.2 2.8"
            className={active ? 'zenko-rim-march' : undefined}
            style={{ animationDuration: `${speedSec * 1.4}s` }}
          />
        </svg>
        <div className="relative z-10">{children}</div>
      </div>
    )
  }

  // shimmer_top_bar
  const [c0, c1, c2, c3] = palette.colors
  return (
    <div
      data-slot="composer-rim-loader"
      data-rim-style="shimmer_top_bar"
      data-rim-tone={chatSlot?.composer_loader_color_tone || 'theme_accent'}
      data-rim-gradient={useGradient ? 'on' : 'off'}
      data-rim-glow={useGlow ? 'on' : 'off'}
      className={cn('relative', rimChrome, className)}
      style={{ borderRadius: `${radius}px` }}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-3 top-0 z-20 h-[2.5px] overflow-hidden rounded-full transition-opacity duration-300"
        style={{ opacity: active ? strength : 0 }}
      >
        <span
          className={cn('block h-full w-[42%] rounded-full', active && 'zenko-rim-laser')}
          style={{
            animationDuration: `${Math.max(1.2, speedSec * 0.55)}s`,
            background: useGradient
              ? `linear-gradient(90deg, transparent 0%, ${c0} 25%, ${c1} 55%, ${c2} 80%, ${c3} 95%, transparent 100%)`
              : palette.primary,
            boxShadow: useGlow ? `0 0 12px ${palette.primary}` : undefined,
          }}
        />
      </span>
      <div className="relative z-10">{children}</div>
    </div>
  )
}
