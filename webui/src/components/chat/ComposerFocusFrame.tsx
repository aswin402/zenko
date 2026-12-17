'use client'

import { useId, useMemo, useState, type CSSProperties, type ReactNode } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import {
  ComposerRimLoader,
  type ComposerRimColorTone,
  type ComposerRimLoaderStyle,
} from '@/components/chat/ComposerRimLoader'
import { resolveComponentChrome } from '@/lib/chrome'
import type { ComponentSlots, SurfaceChromeOverride } from '@/lib/types'
import { cn } from '@/lib/utils'

export type ComposerFocusStyleKey =
  | 'accent_border'
  | 'glow_halo'
  | 'breathe_ring'
  | 'lift_elevate'
  | 'sweep_border'
  | 'conic_orbit'
  | 'top_accent_bar'
  | 'corner_brackets'
  | 'boardui_composer_loader'
  | 'libraries_border_beam'
  | 'conic_sweep'
  | 'dual_comet'
  | 'pulse_halo'
  | 'dashed_marching'
  | 'shimmer_top_bar'
  | 'none'

export const RIM_FOCUS_STYLES: ReadonlySet<ComposerFocusStyleKey> = new Set([
  'boardui_composer_loader',
  'libraries_border_beam',
  'conic_sweep',
  'dual_comet',
  'pulse_halo',
  'dashed_marching',
  'shimmer_top_bar',
])

export type ComposerFocusIntensity = 'subtle' | 'balanced' | 'vivid'

const COMPOSER_FOCUS_COLOR_TOKENS: Readonly<Record<string, string>> = {
  theme_accent: 'var(--accent)',
  border_strong: 'var(--border-strong)',
  foreground: 'var(--fg)',
  iridescent: '#46baec',
  vermilion_ember: '#ea5829',
  ocean: '#38bdf8',
  sunset: '#f97316',
  emerald: '#10b981',
  mono: 'var(--fg)',
}

const INTENSITY_SCALE: Readonly<Record<ComposerFocusIntensity, number>> = {
  subtle: 0.6,
  balanced: 1,
  vivid: 1.6,
}

const INTENSITY_RIM_STRENGTH: Readonly<Record<ComposerFocusIntensity, number>> = {
  subtle: 0.48,
  balanced: 0.78,
  vivid: 1.0,
}

const FOCUS_ORBIT_DURATION_SEC: Readonly<Record<'fast' | 'normal' | 'calm', number>> = {
  fast: 1.6,
  normal: 2.6,
  calm: 4.2,
}

const VARIANT_RADIUS_PX: Readonly<Record<string, number>> = {
  default: 16,
  floating: 16,
  minimal: 22,
  hero: 22,
  fabrickit_textarea: 18,
  breeze_glow_prompt: 20,
  mvpblocks_v0_chat: 16,
  beui_prompt_input: 24,
  uistacks_docked: 14,
  tweenly_ai_input: 28,
  easyui_prompt_input: 10,
  motion_brew_prompt: 22,
  beui_pro_input: 12,
}

const CHROME_RADIUS_PRESET_PX: Readonly<Record<string, number>> = {
  sharp: 0,
  subtle: 6,
  soft: 12,
  rounded: 16,
  pill: 28,
}

export function resolveComposerFocusColor(chatSlot?: ComponentSlots['chat_page']): string {
  const tone = chatSlot?.composer_focus_color || 'theme_accent'
  if (tone === 'custom' && chatSlot?.composer_focus_custom_color?.trim()) {
    return chatSlot.composer_focus_custom_color.trim()
  }
  return COMPOSER_FOCUS_COLOR_TOKENS[tone] ?? 'var(--accent)'
}

export function resolveComposerShellRadiusPx(
  rawVariant: string,
  chrome?: SurfaceChromeOverride,
): number {
  if (typeof chrome?.radius_px === 'number' && Number.isFinite(chrome.radius_px)) {
    return chrome.radius_px >= 999 ? 28 : Math.max(0, Math.min(48, Math.round(chrome.radius_px)))
  }
  if (chrome?.radius && chrome.radius !== 'inherit' && CHROME_RADIUS_PRESET_PX[chrome.radius] !== undefined) {
    return CHROME_RADIUS_PRESET_PX[chrome.radius]
  }
  return VARIANT_RADIUS_PX[rawVariant] ?? 16
}

export interface ComposerFocusFrameProps {
  chatSlot?: ComponentSlots['chat_page']
  rawComposerVariant: string
  /** Active color mode forwarded to rim-based focus effects (e.g. BorderBeam). */
  themeMode?: 'dark' | 'light'
  /** Optional Studio preview force-focus state so focus animations are live without clicking. */
  previewFocused?: boolean
  /** Suppress animated rim focus overlay while an Active Rim Loader already owns the working rim. */
  suppressRim?: boolean
  /** When true (docked Todo drawer attached above), flattens the top border radius seam cleanly. */
  dockedTopAttached?: boolean
  className?: string
  children: ReactNode
}

/**
 * Dedicated, non-clipped focus border & animation overlay wrapping the Prompt Composer.
 *
 * Supports both classic focus effects and all Active Rim Loader animations (BoardUI Orbit,
 * Libraries.dev BorderBeam, Conic Prism Sweep, Dual Comets, Breathing Rim Halo, Marching Dashes,
 * Top Rim Laser Bar) via direct ComposerRimLoader reuse.
 */
export function ComposerFocusFrame({
  chatSlot,
  rawComposerVariant,
  themeMode = 'dark',
  previewFocused = false,
  suppressRim = false,
  dockedTopAttached = false,
  className,
  children,
}: ComposerFocusFrameProps) {
  const [domFocused, setDomFocused] = useState(false)
  const uid = useId().replace(/[^a-zA-Z0-9]/g, '')
  const reducedMotion = useReducedMotion() === true

  const focusStyle = (chatSlot?.composer_focus_style || 'accent_border') as ComposerFocusStyleKey
  const focusColorKey = chatSlot?.composer_focus_color || 'theme_accent'
  const focusColor = resolveComposerFocusColor(chatSlot)
  const widthPx = Math.max(1, Math.min(3, Number(chatSlot?.composer_focus_width_px ?? 1.5)))
  const intensity = (chatSlot?.composer_focus_intensity || 'balanced') as ComposerFocusIntensity
  const focusSpeed = (chatSlot?.composer_focus_speed || 'normal') as 'fast' | 'normal' | 'calm'
  const useGradient = chatSlot?.composer_focus_gradient !== false
  const useGlow = chatSlot?.composer_focus_glow !== false
  const glowScale = useGlow ? (INTENSITY_SCALE[intensity] ?? 1) : 0
  const focusFrameChrome = resolveComponentChrome(chatSlot, 'composer_focus_effect')

  const isActive = previewFocused || domFocused
  const isRimFocus = RIM_FOCUS_STYLES.has(focusStyle)
  const baseRadiusPx = resolveComposerShellRadiusPx(
    rawComposerVariant,
    chatSlot?.component_chrome?.prompt_input,
  )
  const isBottomFlat = rawComposerVariant === 'uistacks_docked'
  const topRadiusPx = dockedTopAttached ? 0 : baseRadiusPx
  const bottomRadiusPx = isBottomFlat ? 0 : baseRadiusPx
  const borderRadiusCss = `${topRadiusPx}px ${topRadiusPx}px ${bottomRadiusPx}px ${bottomRadiusPx}px`

  const derivedRimSlot = useMemo<ComponentSlots['chat_page'] | undefined>(() => {
    if (!isRimFocus) return undefined
    const rimTone = focusColorKey as ComposerRimColorTone
    const rimStyle = focusStyle as ComposerRimLoaderStyle
    return {
      ...(chatSlot ?? ({} as ComponentSlots['chat_page'])),
      composer_loader_style: rimStyle,
      composer_loader_color_tone: rimTone as ComponentSlots['chat_page']['composer_loader_color_tone'],
      composer_loader_color_primary: chatSlot?.composer_focus_custom_color,
      composer_loader_color_secondary: chatSlot?.composer_focus_secondary_color,
      composer_loader_speed: focusSpeed,
      composer_loader_gradient: useGradient,
      composer_loader_glow: useGlow,
      composer_loader_strength: INTENSITY_RIM_STRENGTH[intensity] ?? 0.78,
    }
  }, [
    chatSlot,
    focusColorKey,
    focusSpeed,
    focusStyle,
    intensity,
    isRimFocus,
    useGlow,
    useGradient,
  ])

  const focusVars = {
    '--zenko-composer-focus-color': focusColor,
    '--zenko-composer-focus-w': `${widthPx}px`,
    '--zenko-composer-focus-glow-scale': String(glowScale),
    borderRadius: borderRadiusCss,
  } as CSSProperties

  const haloAlpha = intensity === 'subtle' ? 20 : intensity === 'vivid' ? 42 : 30
  const borderAlpha = intensity === 'subtle' ? 72 : intensity === 'vivid' ? 100 : 90
  const strongBorderColor = `color-mix(in srgb, ${focusColor} ${borderAlpha}%, transparent)`
  const haloGlowColor = `color-mix(in srgb, ${focusColor} ${haloAlpha}%, transparent)`
  const secondaryStop =
    focusColorKey === 'custom' && chatSlot?.composer_focus_secondary_color?.trim()
      ? chatSlot.composer_focus_secondary_color.trim()
      : 'var(--fg)'

  const renderOverlay = () => {
    if (focusStyle === 'none') return null
    if (isRimFocus && !reducedMotion) return null

    if (focusStyle === 'conic_orbit') {
      const gradId = `zfocus-orbit-${uid}`
      const orbitDur = FOCUS_ORBIT_DURATION_SEC[focusSpeed] ?? 2.6
      return (
        <span
          aria-hidden="true"
          data-slot="composer-focus-layer"
          data-focus-variant="conic_orbit"
          data-active={isActive ? 'true' : 'false'}
          className="pointer-events-none absolute inset-0 z-20 transition-opacity duration-200"
          style={{
            borderRadius: borderRadiusCss,
            opacity: isActive ? 1 : 0,
            boxShadow: isActive
              ? useGlow
                ? `inset 0 0 0 1px color-mix(in srgb, ${focusColor} 28%, transparent), 0 0 ${Math.round(14 * glowScale)}px 0px ${haloGlowColor}`
                : `inset 0 0 0 1px color-mix(in srgb, ${focusColor} 32%, transparent)`
              : 'none',
          }}
        >
          <svg
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 size-full overflow-visible"
          >
            <defs>
              <linearGradient id={gradId} x1="0%" y1="0%" x2="100%" y2="0%">
                <stop offset="0%" stopColor={focusColor} stopOpacity="0.15" />
                <stop offset="50%" stopColor={focusColor} stopOpacity="1" />
                <stop
                  offset="100%"
                  stopColor={useGradient ? secondaryStop : focusColor}
                  stopOpacity="0.85"
                />
              </linearGradient>
            </defs>
            <rect
              x={widthPx / 2}
              y={widthPx / 2}
              width={`calc(100% - ${widthPx}px)`}
              height={`calc(100% - ${widthPx}px)`}
              rx={Math.max(2, Math.min(topRadiusPx || baseRadiusPx, bottomRadiusPx || baseRadiusPx))}
              fill="none"
              stroke={`url(#${gradId})`}
              strokeWidth={Math.max(1.5, widthPx)}
              strokeLinecap="round"
              pathLength={100}
              strokeDasharray={reducedMotion ? '100 0' : '28 72'}
              className={isActive && !reducedMotion ? 'zenko-rim-dash' : undefined}
              style={{
                animationDuration: `${orbitDur}s`,
                filter: useGlow ? `drop-shadow(0 0 ${Math.round(5 * glowScale)}px ${focusColor})` : undefined,
              }}
            />
          </svg>
        </span>
      )
    }

    if (focusStyle === 'top_accent_bar') {
      return (
        <motion.span
          aria-hidden="true"
          data-slot="composer-focus-layer"
          data-focus-variant="top_accent_bar"
          data-active={isActive ? 'true' : 'false'}
          initial={false}
          animate={{
            opacity: isActive ? 1 : 0,
            scaleX: isActive ? 1 : 0.08,
          }}
          transition={
            reducedMotion ? { duration: 0.1 } : { duration: 0.26, ease: [0.22, 1, 0.36, 1] }
          }
          className="pointer-events-none absolute top-0 right-4 left-4 z-20 origin-center rounded-full"
          style={{
            height: `${Math.max(2, widthPx)}px`,
            background: useGradient
              ? `linear-gradient(90deg, transparent 0%, ${focusColor} 20%, color-mix(in srgb, ${secondaryStop} 42%, ${focusColor}) 50%, ${focusColor} 80%, transparent 100%)`
              : `linear-gradient(90deg, transparent 0%, ${focusColor} 18%, ${focusColor} 82%, transparent 100%)`,
            boxShadow: useGlow
              ? `0 0 ${Math.round(12 * glowScale)}px ${Math.round(1.5 * glowScale)}px ${haloGlowColor}`
              : undefined,
          }}
        />
      )
    }

    if (focusStyle === 'corner_brackets') {
      const len = 14
      const w = Math.max(1.5, widthPx)
      return (
        <motion.span
          aria-hidden="true"
          data-slot="composer-focus-layer"
          data-focus-variant="corner_brackets"
          data-active={isActive ? 'true' : 'false'}
          initial={false}
          animate={{
            opacity: isActive ? 1 : 0,
            scale: isActive ? 1 : 1.018,
          }}
          transition={
            reducedMotion ? { duration: 0.1 } : { duration: 0.2, ease: [0.22, 1, 0.36, 1] }
          }
          className="pointer-events-none absolute -inset-[2px] z-20"
          style={{
            background: [
              `linear-gradient(${focusColor}, ${focusColor}) top left / ${len}px ${w}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) top left / ${w}px ${len}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) top right / ${len}px ${w}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) top right / ${w}px ${len}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) bottom left / ${len}px ${w}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) bottom left / ${w}px ${len}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) bottom right / ${len}px ${w}px no-repeat`,
              `linear-gradient(${focusColor}, ${focusColor}) bottom right / ${w}px ${len}px no-repeat`,
            ].join(', '),
            filter: useGlow ? `drop-shadow(0 0 ${Math.round(5 * glowScale)}px ${haloGlowColor})` : undefined,
          }}
        />
      )
    }

    const activeBoxShadow =
      focusStyle === 'accent_border' || !useGlow
        ? focusStyle === 'lift_elevate'
          ? `0 0 0 ${widthPx}px ${strongBorderColor}, 0 18px 38px -14px var(--composer-shadow-color-bot)`
          : `0 0 0 ${widthPx}px ${strongBorderColor}`
        : focusStyle === 'glow_halo'
          ? `0 0 0 ${widthPx}px ${strongBorderColor}, 0 0 ${Math.round(18 * glowScale)}px ${Math.round(3 * glowScale)}px ${haloGlowColor}`
          : focusStyle === 'lift_elevate'
            ? `0 0 0 ${widthPx}px ${strongBorderColor}, 0 18px 38px -14px var(--composer-shadow-color-bot), 0 0 ${Math.round(14 * glowScale)}px ${Math.round(2 * glowScale)}px ${haloGlowColor}`
            : `0 0 0 ${widthPx}px ${strongBorderColor}, 0 0 ${Math.round(12 * glowScale)}px ${Math.round(2 * glowScale)}px ${haloGlowColor}`

    const animClass =
      isActive && !reducedMotion
        ? focusStyle === 'breathe_ring'
          ? 'zenko-focus-layer-breathe'
          : focusStyle === 'sweep_border'
            ? 'zenko-focus-layer-sweep'
            : undefined
        : undefined

    return (
      <span
        aria-hidden="true"
        data-slot="composer-focus-layer"
        data-focus-variant={focusStyle}
        data-active={isActive ? 'true' : 'false'}
        className={cn(
          'pointer-events-none absolute inset-0 z-20 transition-[opacity,box-shadow] duration-200',
          animClass,
        )}
        style={{
          ...focusVars,
          opacity: isActive ? 1 : 0,
          boxShadow: isActive ? activeBoxShadow : 'none',
        }}
      />
    )
  }

  return (
    <div
      data-slot="composer-focus-frame"
      data-composer-focus-style={focusStyle}
      data-composer-focus-color={focusColorKey}
      data-composer-focus-intensity={intensity}
      data-focused={isActive ? 'true' : undefined}
      data-preview-focused={previewFocused ? 'true' : undefined}
      onFocusCapture={() => setDomFocused(true)}
      onBlurCapture={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          setDomFocused(false)
        }
      }}
      style={{
        ...focusVars,
        transform:
          focusStyle === 'lift_elevate' && isActive && !reducedMotion
            ? 'translateY(-2.5px)'
            : undefined,
      }}
      className={cn(
        'relative w-full min-w-0 transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]',
        focusFrameChrome,
        className,
      )}
    >
      {isRimFocus && !reducedMotion && derivedRimSlot ? (
        <ComposerRimLoader
          chatSlot={derivedRimSlot}
          active={isActive && !suppressRim}
          themeMode={themeMode}
          radius={baseRadiusPx}
          overlayOnly
          strokeWidth={widthPx}
        >
          {children}
        </ComposerRimLoader>
      ) : (
        children
      )}
      {renderOverlay()}
    </div>
  )
}
