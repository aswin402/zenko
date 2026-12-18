'use client'

import { createContext, useContext, type ButtonHTMLAttributes, type ReactNode } from 'react'
import type { ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'

export type DrawerButtonShape = 'inherit' | 'pill' | 'rounded' | 'subtle' | 'sharp'
export type DrawerButtonStyle = 'inherit' | 'filled' | 'soft_tint' | 'outline' | 'ghost'
export type DrawerButtonSize = 'inherit' | 'compact' | 'balanced' | 'comfortable'
export type DrawerPillTone = 'primary' | 'subtle' | 'ghost'

export interface DrawerButtonConfig {
  readonly shape: DrawerButtonShape
  readonly style: DrawerButtonStyle
  readonly size: DrawerButtonSize
}

export const DEFAULT_DRAWER_BUTTON_CONFIG: DrawerButtonConfig = {
  shape: 'inherit',
  style: 'inherit',
  size: 'inherit',
}

const SHAPE_CLASS: Readonly<Record<DrawerButtonShape, string>> = {
  inherit: 'z-btn-shape',
  pill: 'rounded-full',
  rounded: 'rounded-[8px]',
  subtle: 'rounded-[5px]',
  sharp: 'rounded-[2px]',
}

const SIZE_CLASS: Readonly<Record<DrawerButtonSize, { normal: string; compact: string; icon: string }>> = {
  inherit: {
    normal: 'h-[var(--z-drawer-btn-h)] px-[var(--z-drawer-btn-px)] text-[length:var(--z-drawer-btn-text)]',
    compact:
      'h-[var(--z-drawer-btn-compact-h)] px-[var(--z-drawer-btn-compact-px)] text-[length:var(--z-drawer-btn-compact-text)]',
    icon: 'h-[var(--z-drawer-btn-icon)] w-[var(--z-drawer-btn-icon)]',
  },
  compact: { normal: 'h-6 px-2 text-[11px]', compact: 'h-5.5 px-1.5 text-[10.5px]', icon: 'size-5.5' },
  balanced: { normal: 'h-7 px-2.5 text-[11.5px]', compact: 'h-6 px-2 text-[11px]', icon: 'size-6' },
  comfortable: { normal: 'h-8 px-3 text-[12px]', compact: 'h-6.5 px-2.5 text-[11.5px]', icon: 'size-7' },
}

const TONE_BY_STYLE: Readonly<Record<DrawerButtonStyle, Readonly<Record<DrawerPillTone, string>>>> = {
  inherit: {
    primary: 'border z-btn-primary z-btn-motion',
    subtle: 'border z-btn-secondary z-btn-motion disabled:opacity-45',
    ghost: 'border border-transparent z-btn-ghost z-btn-motion disabled:opacity-45',
  },
  filled: {
    primary:
      'border border-[var(--primary)] bg-[var(--primary)] text-[var(--primary-fg)] hover:opacity-90 z-btn-motion disabled:border-[var(--border)] disabled:bg-[var(--surface)] disabled:text-[var(--muted)] disabled:opacity-70 disabled:hover:opacity-70',
    subtle:
      'border border-[var(--border)] bg-[var(--surface)]/75 text-[var(--fg)] hover:border-[color-mix(in_srgb,var(--accent)_55%,transparent)] hover:bg-[var(--surface)] z-btn-motion disabled:opacity-45',
    ghost:
      'border border-transparent bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/80 hover:text-[var(--fg)] z-btn-motion disabled:opacity-45',
  },
  soft_tint: {
    primary:
      'border border-[color-mix(in_srgb,var(--primary)_45%,transparent)] bg-[color-mix(in_srgb,var(--primary)_14%,transparent)] text-[var(--primary)] hover:bg-[color-mix(in_srgb,var(--primary)_20%,transparent)] z-btn-motion disabled:border-[var(--border)] disabled:bg-[var(--surface)]/60 disabled:text-[var(--muted)] disabled:opacity-70',
    subtle:
      'border border-[var(--border)]/75 bg-[var(--surface)]/55 text-[var(--fg)] hover:border-[var(--border-strong)] hover:bg-[var(--surface)] z-btn-motion disabled:opacity-45',
    ghost:
      'border border-transparent bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/70 hover:text-[var(--fg)] z-btn-motion disabled:opacity-45',
  },
  outline: {
    primary:
      'border border-[var(--primary)] bg-transparent text-[var(--primary)] hover:bg-[color-mix(in_srgb,var(--primary)_10%,transparent)] z-btn-motion disabled:border-[var(--border)] disabled:text-[var(--muted)] disabled:opacity-70',
    subtle:
      'border border-[var(--border-strong)] bg-transparent text-[var(--fg)] hover:border-[color-mix(in_srgb,var(--accent)_60%,transparent)] z-btn-motion disabled:opacity-45',
    ghost:
      'border border-[var(--border)]/55 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)] z-btn-motion disabled:opacity-45',
  },
  ghost: {
    primary:
      'border border-transparent bg-transparent text-[var(--primary)] hover:bg-[color-mix(in_srgb,var(--primary)_12%,transparent)] z-btn-motion disabled:text-[var(--muted)] disabled:opacity-70',
    subtle:
      'border border-transparent bg-transparent text-[var(--fg)] hover:bg-[var(--surface)]/85 z-btn-motion disabled:opacity-45',
    ghost:
      'border border-transparent bg-transparent text-[var(--muted)] hover:bg-[var(--surface)]/75 hover:text-[var(--fg)] z-btn-motion disabled:opacity-45',
  },
}

const VALID_SHAPES: ReadonlySet<string> = new Set<DrawerButtonShape>(['inherit', 'pill', 'rounded', 'subtle', 'sharp'])
const VALID_STYLES: ReadonlySet<string> = new Set<DrawerButtonStyle>(['inherit', 'filled', 'soft_tint', 'outline', 'ghost'])
const VALID_SIZES: ReadonlySet<string> = new Set<DrawerButtonSize>(['inherit', 'compact', 'balanced', 'comfortable'])

export function resolveDrawerButtonConfig(
  chatSlot?: ComponentSlots['chat_page'],
): DrawerButtonConfig {
  const rawShape = chatSlot?.composer_drawer_button_shape
  const rawStyle = chatSlot?.composer_drawer_button_style
  const rawSize = chatSlot?.composer_drawer_button_size
  return {
    shape: (rawShape && VALID_SHAPES.has(rawShape) ? rawShape : 'inherit') as DrawerButtonShape,
    style: (rawStyle && VALID_STYLES.has(rawStyle) ? rawStyle : 'inherit') as DrawerButtonStyle,
    size: (rawSize && VALID_SIZES.has(rawSize) ? rawSize : 'inherit') as DrawerButtonSize,
  }
}

export const DrawerButtonStyleContext = createContext<DrawerButtonConfig>(
  DEFAULT_DRAWER_BUTTON_CONFIG,
)

export function useDrawerButtonStyle(): DrawerButtonConfig {
  return useContext(DrawerButtonStyleContext)
}

export function resolveDrawerShapeClass(shape: DrawerButtonShape): string {
  return SHAPE_CLASS[shape]
}

export function resolveDrawerToneClass(
  style: DrawerButtonStyle,
  tone: DrawerPillTone,
): string {
  return TONE_BY_STYLE[style][tone]
}

export function resolveDrawerSizeClass(
  size: DrawerButtonSize,
  compact = false,
): string {
  return compact ? SIZE_CLASS[size].compact : SIZE_CLASS[size].normal
}

export function DrawerPillButton({
  tone = 'subtle',
  compact = false,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  tone?: DrawerPillTone
  compact?: boolean
}) {
  const cfg = useDrawerButtonStyle()
  return (
    <button
      type="button"
      data-drawer-btn-shape={cfg.shape}
      data-drawer-btn-style={cfg.style}
      data-drawer-btn-size={cfg.size}
      className={cn(
        'inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 font-medium whitespace-nowrap select-none transition-colors disabled:cursor-not-allowed',
        SHAPE_CLASS[cfg.shape],
        resolveDrawerSizeClass(cfg.size, compact),
        TONE_BY_STYLE[cfg.style][tone],
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  )
}

export function DrawerIconButton({
  accentHover = false,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  accentHover?: boolean
}) {
  const cfg = useDrawerButtonStyle()
  return (
    <button
      type="button"
      className={cn(
        'grid shrink-0 cursor-pointer place-items-center text-[var(--muted)] transition-colors hover:bg-[var(--surface)] disabled:cursor-not-allowed disabled:opacity-40',
        SHAPE_CLASS[cfg.shape],
        SIZE_CLASS[cfg.size].icon,
        accentHover ? 'hover:text-[var(--accent)]' : 'hover:text-[var(--fg)]',
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  )
}

export function DrawerMetaChip({
  accent = false,
  className,
  children,
}: {
  accent?: boolean
  className?: string
  children: ReactNode
}) {
  const cfg = useDrawerButtonStyle()
  return (
    <span
      className={cn(
        'inline-flex shrink-0 items-center gap-1 border px-2 py-0.5 font-mono text-[10px] leading-none tabular-nums',
        SHAPE_CLASS[cfg.shape],
        accent
          ? 'border-[color-mix(in_srgb,var(--accent)_40%,transparent)] bg-[color-mix(in_srgb,var(--accent)_10%,transparent)] text-[var(--accent)]'
          : 'border-[var(--border)]/75 bg-[var(--surface)]/65 text-[var(--muted)]',
        className,
      )}
    >
      {children}
    </span>
  )
}

export function DrawerChoicePill({
  selected,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  selected?: boolean
}) {
  const cfg = useDrawerButtonStyle()
  const activeCls =
    cfg.style === 'filled'
      ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] font-medium text-[var(--fg)]'
      : cfg.style === 'outline'
        ? 'border-[var(--accent)] bg-transparent font-medium text-[var(--accent)]'
        : 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)] bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] font-medium text-[var(--fg)]'
  return (
    <button
      type="button"
      aria-pressed={selected}
      className={cn(
        'inline-flex cursor-pointer items-center gap-1.5 border px-2.5 py-1 text-[11.5px] transition-colors select-none',
        SHAPE_CLASS[cfg.shape],
        selected
          ? activeCls
          : 'border-[var(--border)] bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  )
}
