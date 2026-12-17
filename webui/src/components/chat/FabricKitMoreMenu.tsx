import { useState } from 'react'
import {
  Activity,
  Check,
  ChevronLeft,
  ChevronRight,
  Command,
  ListChecks,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Square,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import type { PermissionModeOption } from '@/components/ui/chatcn/permission-mode'
import type { PermissionMode as ZenkoPermissionMode, ZMode, ZModeDescriptor } from '@/lib/types'
import { cn } from '@/lib/utils'

export const ZENKO_PERMISSION_MODES: PermissionModeOption[] = [
  {
    id: 'autonomous',
    label: 'Autonomous',
    icon: <ShieldCheck className="size-3.5" />,
    description: 'Full freedom · asks only on dangerous shell commands',
  },
  {
    id: 'balanced',
    label: 'Balanced',
    icon: <SlidersHorizontal className="size-3.5" />,
    description: 'Auto-runs file edits & safe tools · asks on shell',
  },
  {
    id: 'strict',
    label: 'Strict',
    icon: <ShieldAlert className="size-3.5" />,
    description: 'Asks before writes and shell commands',
  },
  {
    id: 'plan',
    label: 'Plan',
    icon: <ListChecks className="size-3.5" />,
    description: 'Read-only exploration and structured planning',
  },
]

export type FabricKitMoreTriggerStyle =
  | 'corner_dots'
  | 'minimal_pill'
  | 'soft_circle'
  | 'vertical_dots'
  | 'accent_chip'
  | 'icon_sliders'
  | 'icon_sparkles'
  | 'icon_command'
  | 'ascii_dots'
  | 'ascii_menu'
  | 'ascii_caret'
  | 'kaomoji_spark'
  | 'kaomoji_wink'
  | 'kaomoji_fox'

export type FabricKitMoreMenuStyle = 'clean_stack' | 'compact_cards' | 'segmented_drawer'

const FALLBACK_MORE_ZMODES: ReadonlyArray<{ id: ZMode; label: string; tagline: string }> = [
  { id: 'lite', label: 'Lite', tagline: 'Full prose · minimal compression' },
  { id: 'balanced', label: 'Balanced', tagline: 'Default quality & token efficiency' },
  { id: 'high', label: 'High', tagline: 'Tight prose · strong token savings' },
  { id: 'ultra', label: 'Ultra', tagline: 'Maximum density · aggressive economy' },
]

const ICON_TRIGGER_BTN =
  'inline-flex size-7 cursor-pointer items-center justify-center rounded-lg border border-transparent text-[var(--muted)] transition-colors hover:border-[var(--border)]/75 hover:bg-[var(--card)]/75 hover:text-[var(--fg)] data-[state=open]:border-[var(--accent)]/45 data-[state=open]:text-[var(--accent)]'
const ASCII_TRIGGER_BTN =
  'inline-flex h-7 min-w-7 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)]/75 bg-[var(--surface)]/70 px-1.5 font-mono text-[11px] font-medium leading-none tracking-tight whitespace-nowrap text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)] data-[state=open]:border-[var(--accent)] data-[state=open]:text-[var(--accent)]'
const KAOMOJI_TRIGGER_BTN =
  'inline-flex h-7 min-w-7 cursor-pointer items-center justify-center rounded-full border border-[var(--border)]/75 bg-[var(--surface)]/75 px-2 font-mono text-[10.5px] leading-none whitespace-nowrap text-[var(--muted)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)] data-[state=open]:border-[var(--accent)] data-[state=open]:text-[var(--accent)]'

const TRIGGER_STYLE_CLASSES: Readonly<Record<FabricKitMoreTriggerStyle, string>> = {
  corner_dots:
    'inline-flex size-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)]/75 transition-colors hover:bg-[var(--card)]/75 hover:text-[var(--fg)] data-[state=open]:text-[var(--accent)]',
  minimal_pill:
    'inline-flex h-7 cursor-pointer items-center justify-center rounded-full border border-[var(--border)]/70 bg-[var(--surface)]/70 px-2 text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)] data-[state=open]:border-[var(--accent)] data-[state=open]:text-[var(--accent)]',
  soft_circle:
    'inline-flex size-7 cursor-pointer items-center justify-center rounded-full border border-[var(--border)]/80 bg-[var(--card)]/85 text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)] data-[state=open]:border-[var(--accent)] data-[state=open]:text-[var(--accent)]',
  vertical_dots:
    'inline-flex h-7 w-6 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)]/80 hover:text-[var(--fg)] data-[state=open]:text-[var(--accent)]',
  accent_chip:
    'inline-flex h-7 cursor-pointer items-center gap-1 rounded-full border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))] px-2.5 text-[11px] font-medium text-[var(--accent)] transition-colors hover:bg-[color-mix(in_srgb,var(--accent)_16%,var(--surface))]',
  icon_sliders: ICON_TRIGGER_BTN,
  icon_sparkles: ICON_TRIGGER_BTN,
  icon_command: ICON_TRIGGER_BTN,
  ascii_dots: ASCII_TRIGGER_BTN,
  ascii_menu: ASCII_TRIGGER_BTN,
  ascii_caret: ASCII_TRIGGER_BTN,
  kaomoji_spark: KAOMOJI_TRIGGER_BTN,
  kaomoji_wink: KAOMOJI_TRIGGER_BTN,
  kaomoji_fox: KAOMOJI_TRIGGER_BTN,
}

const TRIGGER_ICON_MAP: Readonly<Partial<Record<FabricKitMoreTriggerStyle, LucideIcon>>> = {
  icon_sliders: SlidersHorizontal,
  icon_sparkles: Sparkles,
  icon_command: Command,
}

const TRIGGER_TEXT_GLYPH_MAP: Readonly<Partial<Record<FabricKitMoreTriggerStyle, string>>> = {
  ascii_dots: '[::]',
  ascii_menu: '[≡]',
  ascii_caret: '^··',
  kaomoji_spark: '(･ω･)',
  kaomoji_wink: '(•‿•)',
  kaomoji_fox: 'ฅ^•ﻌ•^ฅ',
}

function renderTriggerGlyph(style: FabricKitMoreTriggerStyle) {
  const textGlyph = TRIGGER_TEXT_GLYPH_MAP[style]
  if (textGlyph) {
    return (
      <span aria-hidden="true" data-slot="fabrickit-more-glyph" className="leading-none">
        {textGlyph}
      </span>
    )
  }
  const IconComp = TRIGGER_ICON_MAP[style]
  if (IconComp) {
    return <IconComp className="size-3.5" aria-hidden="true" />
  }
  if (style === 'vertical_dots') {
    return (
      <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor" aria-hidden="true">
        <circle cx="7" cy="3" r="1.35" />
        <circle cx="7" cy="7" r="1.35" />
        <circle cx="7" cy="11" r="1.35" />
      </svg>
    )
  }
  if (style === 'minimal_pill' || style === 'soft_circle' || style === 'accent_chip') {
    return (
      <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor" aria-hidden="true">
        <circle cx="3" cy="7" r="1.3" />
        <circle cx="7" cy="7" r="1.3" />
        <circle cx="11" cy="7" r="1.3" />
      </svg>
    )
  }
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor" aria-hidden="true">
      <circle cx="10.8" cy="4.2" r="1.45" />
      <circle cx="5.2" cy="10.2" r="1.45" />
      <circle cx="10.8" cy="10.2" r="1.45" />
    </svg>
  )
}

export interface FabricKitMoreMenuProps {
  open: boolean
  onOpenChange: (next: boolean) => void
  permissionMode: ZenkoPermissionMode
  onChangePermission: (next: ZenkoPermissionMode) => void
  showPermission?: boolean
  zmodes?: readonly ZModeDescriptor[]
  zmode?: ZMode
  onSelectZMode?: (next: ZMode) => void
  showZMode?: boolean
  streamingEnabled?: boolean
  onToggleStreaming?: () => void
  isRunning?: boolean
  onStop?: () => void
  triggerStyle?: FabricKitMoreTriggerStyle
  menuStyle?: FabricKitMoreMenuStyle
  triggerChrome?: string
  menuChrome?: string
  menuAnimation?: string
  inlinePreview?: boolean
  previewMode?: 'both' | 'trigger' | 'menu'
}

export function FabricKitMoreMenu({
  open,
  onOpenChange,
  permissionMode,
  onChangePermission,
  showPermission = true,
  zmodes = [],
  zmode = 'balanced',
  onSelectZMode,
  showZMode = true,
  streamingEnabled = true,
  onToggleStreaming,
  isRunning = false,
  onStop,
  triggerStyle = 'corner_dots',
  menuStyle = 'clean_stack',
  triggerChrome,
  menuChrome,
  menuAnimation = 'transitions_dropdown',
  inlinePreview = false,
  previewMode = 'both',
}: FabricKitMoreMenuProps) {
  const [submenu, setSubmenu] = useState<'root' | 'permission' | 'zmode'>('root')

  const activePerm =
    ZENKO_PERMISSION_MODES.find((m) => m.id === permissionMode) || ZENKO_PERMISSION_MODES[0]
  const resolvedZmodes =
    zmodes.length > 0
      ? zmodes.map((z) => ({ id: z.id, label: z.label, tagline: z.tagline || '' }))
      : FALLBACK_MORE_ZMODES
  const activeZm = resolvedZmodes.find((z) => z.id === zmode) || resolvedZmodes[1] || resolvedZmodes[0]

  const triggerButton = (
    <button
      type="button"
      aria-label="More composer controls"
      data-slot="fabrickit-more-trigger"
      data-corner-grip="true"
      data-trigger-style={triggerStyle}
      data-state={open ? 'open' : 'closed'}
      className={cn(
        TRIGGER_STYLE_CLASSES[triggerStyle] || TRIGGER_STYLE_CLASSES.corner_dots,
        triggerChrome,
      )}
    >
      {renderTriggerGlyph(triggerStyle)}
      {triggerStyle === 'accent_chip' ? <span>More</span> : null}
    </button>
  )

  const menuBody = (
    <div
      data-slot="fabrickit-more-body"
      data-menu-style={menuStyle}
      className="flex flex-col gap-1"
    >
      {menuStyle === 'segmented_drawer' ? (
        <div className="flex flex-col gap-2.5 p-1" data-slot="fabrickit-more-root">
          <div className="flex items-center justify-between px-1">
            <span className="font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
              Mode Controls
            </span>
          </div>
          {showPermission ? (
            <div className="flex flex-col gap-1">
              <span className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]/80">
                Permission Mode
              </span>
              <div className="grid grid-cols-2 gap-1">
                {ZENKO_PERMISSION_MODES.map((m) => {
                  const selected = m.id === permissionMode
                  return (
                    <button
                      key={m.id}
                      type="button"
                      data-slot={`fabrickit-more-perm-${m.id}`}
                      onClick={() => {
                        onChangePermission(m.id as ZenkoPermissionMode)
                        if (!inlinePreview) onOpenChange(false)
                      }}
                      className={cn(
                        'flex cursor-pointer items-center gap-1.5 rounded-lg border px-2 py-1.5 text-left text-[11.5px] font-medium transition-colors',
                        selected
                          ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                          : 'border-[var(--border)]/70 bg-[var(--card)]/55 text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      <span className={cn('shrink-0', selected ? 'text-[var(--accent)]' : 'text-[var(--muted)]')}>
                        {m.icon}
                      </span>
                      <span className="truncate">{m.label}</span>
                    </button>
                  )
                })}
              </div>
            </div>
          ) : null}

          {showZMode ? (
            <div className="flex flex-col gap-1">
              <span className="px-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]/80">
                ZMode Efficiency
              </span>
              <div className="grid grid-cols-4 gap-1">
                {resolvedZmodes.map((zm) => {
                  const selected = zm.id === zmode
                  return (
                    <button
                      key={zm.id}
                      type="button"
                      data-slot={`fabrickit-more-zmode-${zm.id}`}
                      onClick={() => {
                        onSelectZMode?.(zm.id)
                        if (!inlinePreview) onOpenChange(false)
                      }}
                      className={cn(
                        'cursor-pointer rounded-lg border px-1.5 py-1 text-center font-mono text-[11px] font-medium transition-colors',
                        selected
                          ? 'border-[var(--accent)]/65 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--accent)]'
                          : 'border-[var(--border)]/70 bg-[var(--card)]/55 text-[var(--muted)] hover:text-[var(--fg)]',
                      )}
                    >
                      {zm.label}
                    </button>
                  )
                })}
              </div>
            </div>
          ) : null}

          {onToggleStreaming ? (
            <div className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border)]/70 bg-[var(--card)]/55 px-2.5 py-1.5">
              <span className="flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium text-[var(--fg)]">
                <Activity
                  className={cn(
                    'size-3.5 shrink-0',
                    streamingEnabled ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
                  )}
                />
                <span className="truncate">Streaming</span>
              </span>
              <button
                type="button"
                role="switch"
                aria-checked={streamingEnabled}
                aria-label="Toggle live streaming"
                data-slot="fabrickit-more-streaming-toggle"
                onClick={() => onToggleStreaming()}
                className={cn(
                  'relative inline-flex h-4.5 w-8 shrink-0 cursor-pointer items-center rounded-full border transition-colors',
                  streamingEnabled
                    ? 'border-[var(--accent)] bg-[var(--accent)]'
                    : 'border-[var(--border-strong)] bg-[var(--surface)]',
                )}
              >
                <span
                  className={cn(
                    'block size-3 rounded-full transition-transform',
                    streamingEnabled
                      ? 'translate-x-4 bg-[var(--accent-fg)]'
                      : 'translate-x-0.5 bg-[var(--muted)]',
                  )}
                />
              </button>
            </div>
          ) : null}

          {isRunning && onStop ? (
            <button
              type="button"
              onClick={() => {
                onStop()
                if (!inlinePreview) onOpenChange(false)
              }}
              className="mt-0.5 flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-lg bg-[var(--destructive)]/15 px-3 py-1.5 text-[12px] font-medium text-[var(--destructive)] transition-colors hover:bg-[var(--destructive)]/25"
            >
              <Square className="size-3 fill-current" />
              <span>Stop Run</span>
            </button>
          ) : null}
        </div>
      ) : submenu === 'root' ? (
        <div
          className={cn('flex flex-col', menuStyle === 'compact_cards' ? 'gap-1.5 p-0.5' : 'gap-0.5')}
          data-slot="fabrickit-more-root"
        >
          <div className="flex items-center justify-between px-2 py-1">
            <span className="font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
              More Controls
            </span>
          </div>

          {showPermission ? (
            <button
              type="button"
              data-slot="fabrickit-more-item-permission"
              onClick={() => setSubmenu('permission')}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2 text-left text-[12.5px] transition-colors',
                menuStyle === 'compact_cards'
                  ? 'rounded-xl border border-[var(--border)]/75 bg-[var(--card)]/75 px-3 py-2.5 hover:border-[var(--accent)]/45'
                  : 'rounded-lg px-2.5 py-2 hover:bg-[var(--card)]',
              )}
            >
              <span className="flex min-w-0 items-center gap-2">
                <span className="text-[var(--accent)]">{activePerm.icon}</span>
                <span className="min-w-0">
                  <span className="block font-medium text-[var(--fg)]">Permission Mode</span>
                  {menuStyle === 'compact_cards' ? (
                    <span className="block truncate text-[10.5px] text-[var(--muted)]">
                      {activePerm.description}
                    </span>
                  ) : null}
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                <span>{activePerm.label}</span>
                <ChevronRight className="size-3.5" />
              </span>
            </button>
          ) : null}

          {showZMode ? (
            <button
              type="button"
              data-slot="fabrickit-more-item-zmode"
              onClick={() => setSubmenu('zmode')}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2 text-left text-[12.5px] transition-colors',
                menuStyle === 'compact_cards'
                  ? 'rounded-xl border border-[var(--border)]/75 bg-[var(--card)]/75 px-3 py-2.5 hover:border-[var(--accent)]/45'
                  : 'rounded-lg px-2.5 py-2 hover:bg-[var(--card)]',
              )}
            >
              <span className="flex min-w-0 items-center gap-2">
                <Zap className="size-3.5 shrink-0 text-[var(--accent)]" />
                <span className="min-w-0">
                  <span className="block font-medium text-[var(--fg)]">ZMode</span>
                  {menuStyle === 'compact_cards' && activeZm?.tagline ? (
                    <span className="block truncate text-[10.5px] text-[var(--muted)]">
                      {activeZm.tagline}
                    </span>
                  ) : null}
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-1 font-mono text-[11px] text-[var(--muted)]">
                <span>{activeZm?.label || zmode}</span>
                <ChevronRight className="size-3.5" />
              </span>
            </button>
          ) : null}

          {onToggleStreaming ? (
            <button
              type="button"
              role="switch"
              aria-checked={streamingEnabled}
              data-slot="fabrickit-more-item-streaming"
              onClick={() => onToggleStreaming()}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2 text-left text-[12.5px] transition-colors',
                menuStyle === 'compact_cards'
                  ? 'rounded-xl border border-[var(--border)]/75 bg-[var(--card)]/75 px-3 py-2.5 hover:border-[var(--accent)]/45'
                  : 'rounded-lg px-2.5 py-2 hover:bg-[var(--card)]',
              )}
            >
              <span className="flex min-w-0 items-center gap-2">
                <Activity
                  className={cn(
                    'size-3.5 shrink-0',
                    streamingEnabled ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
                  )}
                />
                <span className="min-w-0">
                  <span className="block font-medium text-[var(--fg)]">Streaming</span>
                  {menuStyle === 'compact_cards' ? (
                    <span className="block truncate text-[10.5px] text-[var(--muted)]">
                      {streamingEnabled ? 'Live token streaming on' : 'Wait for full response'}
                    </span>
                  ) : null}
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-2">
                <span
                  className={cn(
                    'font-mono text-[10.5px] uppercase tracking-wider',
                    streamingEnabled ? 'text-[var(--accent)]' : 'text-[var(--muted)]',
                  )}
                >
                  {streamingEnabled ? 'On' : 'Off'}
                </span>
                <span
                  aria-hidden="true"
                  className={cn(
                    'relative inline-flex h-4 w-7 items-center rounded-full border transition-colors',
                    streamingEnabled
                      ? 'border-[var(--accent)] bg-[var(--accent)]'
                      : 'border-[var(--border-strong)] bg-[var(--surface)]',
                  )}
                >
                  <span
                    className={cn(
                      'block size-2.5 rounded-full transition-transform',
                      streamingEnabled
                        ? 'translate-x-3.5 bg-[var(--accent-fg)]'
                        : 'translate-x-0.5 bg-[var(--muted)]',
                    )}
                  />
                </span>
              </span>
            </button>
          ) : null}

          {isRunning && onStop ? (
            <div className="mt-1 border-t border-[var(--border)]/65 pt-1.5">
              <button
                type="button"
                onClick={() => {
                  onStop()
                  if (!inlinePreview) onOpenChange(false)
                }}
                className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-lg bg-[var(--destructive)]/15 px-3 py-1.5 text-[12px] font-medium text-[var(--destructive)] transition-colors hover:bg-[var(--destructive)]/25"
              >
                <Square className="size-3 fill-current" />
                <span>Stop Run</span>
              </button>
            </div>
          ) : null}
        </div>
      ) : submenu === 'permission' ? (
        <div className="flex flex-col gap-0.5" data-slot="fabrickit-more-sub-permission">
          <button
            type="button"
            onClick={() => setSubmenu('root')}
            className="mb-1 flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <ChevronLeft className="size-3.5" />
            <span>Permission Mode</span>
          </button>
          {ZENKO_PERMISSION_MODES.map((m) => {
            const selected = m.id === permissionMode
            return (
              <button
                key={m.id}
                type="button"
                onClick={() => {
                  onChangePermission(m.id as ZenkoPermissionMode)
                  setSubmenu('root')
                  if (!inlinePreview) onOpenChange(false)
                }}
                className={cn(
                  'flex w-full cursor-pointer items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
                  selected
                    ? 'bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                    : 'hover:bg-[var(--card)]',
                )}
              >
                <span className="flex min-w-0 items-start gap-2">
                  <span className={cn('mt-0.5 shrink-0', selected ? 'text-[var(--accent)]' : 'text-[var(--muted)]')}>
                    {m.icon}
                  </span>
                  <span className="min-w-0">
                    <span className="block text-[12px] font-medium text-[var(--fg)]">{m.label}</span>
                    <span className="block text-[10.5px] leading-snug text-[var(--muted)]">
                      {m.description}
                    </span>
                  </span>
                </span>
                {selected ? <Check className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" /> : null}
              </button>
            )
          })}
        </div>
      ) : (
        <div className="flex flex-col gap-0.5" data-slot="fabrickit-more-sub-zmode">
          <button
            type="button"
            onClick={() => setSubmenu('root')}
            className="mb-1 flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <ChevronLeft className="size-3.5" />
            <span>ZMode</span>
          </button>
          {resolvedZmodes.map((zm) => {
            const selected = zm.id === zmode
            return (
              <button
                key={zm.id}
                type="button"
                onClick={() => {
                  onSelectZMode?.(zm.id)
                  setSubmenu('root')
                  if (!inlinePreview) onOpenChange(false)
                }}
                className={cn(
                  'flex w-full cursor-pointer items-start justify-between gap-2 rounded-lg px-2.5 py-2 text-left transition-colors',
                  selected
                    ? 'bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--fg)]'
                    : 'hover:bg-[var(--card)]',
                )}
              >
                <span className="min-w-0">
                  <span className="block text-[12px] font-medium text-[var(--fg)]">{zm.label}</span>
                  {zm.tagline ? (
                    <span className="block text-[10.5px] leading-snug text-[var(--muted)]">
                      {zm.tagline}
                    </span>
                  ) : null}
                </span>
                {selected ? <Check className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" /> : null}
              </button>
            )
          })}
        </div>
      )}
    </div>
  )

  if (inlinePreview) {
    if (previewMode === 'trigger') {
      return (
        <div
          className="flex flex-col items-center gap-3"
          data-slot="fabrickit-more-trigger-preview"
        >
          <div className="flex items-center gap-2 rounded-2xl border border-[var(--border)]/70 bg-[var(--surface)]/75 px-3.5 py-2">
            <span className="font-mono text-[10.5px] text-[var(--muted)]">Composer right dock</span>
            <span className="h-3.5 w-px bg-[var(--border)]" aria-hidden="true" />
            {triggerButton}
          </div>
        </div>
      )
    }
    if (previewMode === 'menu') {
      return (
        <div
          className="flex flex-col items-center gap-2"
          data-slot="fabrickit-more-menu-preview"
        >
          <div
            data-slot="fabrickit-more-menu"
            data-menu-style={menuStyle}
            className={cn(
              'w-76 max-w-full rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[var(--fg)] shadow-chatcn-lg',
              menuChrome,
            )}
          >
            {menuBody}
          </div>
        </div>
      )
    }
    return (
      <div className="flex flex-col items-end gap-2.5" data-slot="fabrickit-more-preview">
        <div
          data-slot="fabrickit-more-menu"
          data-menu-style={menuStyle}
          className={cn(
            'w-76 max-w-full rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[var(--fg)] shadow-chatcn-lg',
            menuChrome,
          )}
        >
          {menuBody}
        </div>
        <div className="flex items-center gap-2 rounded-xl border border-[var(--border)]/65 bg-[var(--card)]/70 px-3 py-1.5">
          <span className="font-mono text-[10.5px] text-[var(--muted)]">Trigger preview:</span>
          {triggerButton}
        </div>
      </div>
    )
  }

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) setSubmenu('root')
      }}
    >
      <Tooltip content="More controls (Permission Mode & ZMode)">
        <PopoverTrigger asChild>{triggerButton}</PopoverTrigger>
      </Tooltip>
      <PopoverContent
        side="top"
        align="end"
        sideOffset={10}
        data-slot="fabrickit-more-menu"
        data-menu-style={menuStyle}
        data-composer-menu-anim={menuAnimation}
        className={cn(
          'w-76 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[var(--fg)] shadow-chatcn-lg',
          menuChrome,
        )}
      >
        {menuBody}
      </PopoverContent>
    </Popover>
  )
}
