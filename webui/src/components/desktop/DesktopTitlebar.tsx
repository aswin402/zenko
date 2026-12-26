import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from 'react'
import { Copy, GripHorizontal, Minus, Plus, Square, X } from 'lucide-react'
import { ZenkoFoxLogo } from '@/components/beui/ZenkoFoxLogo'
import { resolveComponentChrome } from '@/lib/chrome'
import {
  APP_ZOOM_MAX,
  APP_ZOOM_MIN,
  APP_ZOOM_STEP,
  clampAppZoom,
  desktopClose,
  desktopIsMaximized,
  desktopMinimize,
  desktopStartDragging,
  desktopStartResizeDragging,
  desktopToggleMaximize,
  isZenkoDesktop,
  subscribeDesktopResized,
  syncDesktopMaximizedAttr,
  type ResizeDirection,
} from '@/lib/desktop'
import type { ComponentSlots, UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'

export type DesktopTitlebarLayoutMode = NonNullable<
  ComponentSlots['desktop_titlebar']
>['layout_mode']
export type DesktopTitlebarStyle = NonNullable<ComponentSlots['desktop_titlebar']>['style']
export type DesktopTitlebarControlsStyle = NonNullable<
  ComponentSlots['desktop_titlebar']
>['controls_style']
export type DesktopTitlebarControlsSide = NonNullable<
  ComponentSlots['desktop_titlebar']
>['controls_side']
export type DesktopTitlebarZoomStyle = NonNullable<
  ComponentSlots['desktop_titlebar']
>['zoom_style']
export type DesktopWindowBorderStyle = NonNullable<
  ComponentSlots['desktop_titlebar']
>['window_border_style']

export interface ResolvedDesktopTitlebarConfig {
  layoutMode: NonNullable<DesktopTitlebarLayoutMode>
  style: NonNullable<DesktopTitlebarStyle>
  controlsStyle: NonNullable<DesktopTitlebarControlsStyle>
  controlsSide: NonNullable<DesktopTitlebarControlsSide>
  zoomStyle: NonNullable<DesktopTitlebarZoomStyle>
  windowBorderStyle: NonNullable<DesktopWindowBorderStyle>
  heightPx: number
  showLogo: boolean
  showTitle: boolean
  showActiveContext: boolean
  showZoomControls: boolean
  showInBrowser: boolean
}

const VALID_LAYOUT_MODES: Readonly<Record<string, NonNullable<DesktopTitlebarLayoutMode>>> = {
  pinned: 'pinned',
  auto_hide: 'auto_hide',
  sidebar_integrated: 'sidebar_integrated',
}

const VALID_ZOOM_STYLES: Readonly<Record<string, NonNullable<DesktopTitlebarZoomStyle>>> = {
  bordered_pill: 'bordered_pill',
  borderless: 'borderless',
  soft_surface: 'soft_surface',
  minimal_ghost: 'minimal_ghost',
  segmented: 'segmented',
}

const VALID_WINDOW_BORDER_STYLES: Readonly<Record<string, NonNullable<DesktopWindowBorderStyle>>> = {
  transparent: 'transparent',
  theme_subtle: 'theme_subtle',
  theme_crisp: 'theme_crisp',
  theme_accent: 'theme_accent',
}

interface ZoomStyleSpec {
  container: string
  stepBtn: string
  valueBtn: string
}

const ZOOM_STYLE_SPECS: Readonly<Record<NonNullable<DesktopTitlebarZoomStyle>, ZoomStyleSpec>> = {
  bordered_pill: {
    container:
      'flex shrink-0 items-center gap-0.5 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/85 px-1 py-0.5 text-[var(--muted)]',
    stepBtn:
      'flex h-4 w-4 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35',
    valueBtn:
      'cursor-pointer px-1 font-mono text-[10px] leading-none transition-colors hover:text-[var(--fg)]',
  },
  borderless: {
    container:
      'flex shrink-0 items-center gap-0.5 bg-transparent px-0.5 py-0.5 text-[var(--muted)]',
    stepBtn:
      'flex h-4 w-4 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] transition-colors hover:bg-[var(--card)]/75 hover:text-[var(--fg)] disabled:opacity-35',
    valueBtn:
      'cursor-pointer px-1 font-mono text-[10.5px] leading-none transition-colors hover:text-[var(--fg)]',
  },
  soft_surface: {
    container:
      'flex shrink-0 items-center gap-0.5 rounded-full bg-[var(--card)]/75 px-1 py-0.5 text-[var(--muted)]',
    stepBtn:
      'flex h-4 w-4 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-35',
    valueBtn:
      'cursor-pointer px-1 font-mono text-[10px] leading-none transition-colors hover:text-[var(--fg)]',
  },
  minimal_ghost: {
    container:
      'group/zoom flex shrink-0 items-center gap-0.5 rounded-full px-1 py-0.5 text-[var(--muted)]/85 transition-colors hover:bg-[var(--card)]/55',
    stepBtn:
      'flex h-4 w-4 cursor-pointer items-center justify-center rounded-full opacity-0 transition-opacity duration-150 group-hover/zoom:opacity-100 hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-25',
    valueBtn:
      'cursor-pointer px-0.5 font-mono text-[10px] leading-none transition-colors hover:text-[var(--fg)]',
  },
  segmented: {
    container:
      'flex shrink-0 items-center divide-x divide-[var(--border)]/75 overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]/85 bg-[var(--surface)]/85 text-[var(--muted)]',
    stepBtn:
      'flex h-5 w-5 cursor-pointer items-center justify-center transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35',
    valueBtn:
      'flex h-5 cursor-pointer items-center px-1.5 font-mono text-[10px] leading-none transition-colors hover:bg-[var(--card)]/60 hover:text-[var(--fg)]',
  },
}

export function resolveDesktopTitlebarConfig(
  slot?: ComponentSlots['desktop_titlebar'],
): ResolvedDesktopTitlebarConfig {
  const heightRaw = Number(slot?.height_px ?? 34)
  const heightPx = Number.isFinite(heightRaw)
    ? Math.min(46, Math.max(28, Math.round(heightRaw)))
    : 34
  const legacyBrand = slot?.show_brand !== false
  return {
    layoutMode: VALID_LAYOUT_MODES[slot?.layout_mode || 'pinned'] || 'pinned',
    style: slot?.style || 'minimal',
    controlsStyle: slot?.controls_style || 'minimal_icons',
    controlsSide: slot?.controls_side === 'left' ? 'left' : 'right',
    zoomStyle: VALID_ZOOM_STYLES[slot?.zoom_style || 'bordered_pill'] || 'bordered_pill',
    windowBorderStyle:
      VALID_WINDOW_BORDER_STYLES[slot?.window_border_style || 'transparent'] || 'transparent',
    heightPx,
    showLogo: slot?.show_logo === undefined ? legacyBrand : slot.show_logo,
    showTitle: slot?.show_title === undefined ? legacyBrand : slot.show_title,
    showActiveContext: slot?.show_active_context !== false,
    showZoomControls: slot?.show_zoom_controls !== false,
    showInBrowser: Boolean(slot?.show_in_browser),
  }
}

export function shouldShowSidebarWindowControls(
  ui: UiCustomization,
  inlinePreview = false,
): boolean {
  const cfg = resolveDesktopTitlebarConfig(ui.components?.desktop_titlebar)
  if (cfg.layoutMode !== 'sidebar_integrated') return false
  return inlinePreview || isZenkoDesktop() || cfg.showInBrowser
}

const BAR_SURFACE_CLASS: Record<NonNullable<DesktopTitlebarStyle>, string> = {
  minimal: 'bg-[var(--bg)] border-b border-[var(--border)]/65',
  surface_bar: 'bg-[var(--surface)] border-b border-[var(--border)]',
  glass_bar:
    'bg-[color-mix(in_srgb,var(--surface)_88%,transparent)] border-b border-[var(--border)]/75',
  accent_line:
    'bg-[var(--bg)] border-b border-[color-mix(in_srgb,var(--accent)_42%,var(--border))]',
}

interface ControlClassSpec {
  base: string
  close: string
  compactBase: string
  compactClose: string
  iconSize: number
  compactIconSize: number
}

const CONTROL_STYLE_SPECS: Record<NonNullable<DesktopTitlebarControlsStyle>, ControlClassSpec> = {
  minimal_icons: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] hover:text-[var(--accent)]',
    compactBase:
      'h-[22px] w-[22px] rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    compactClose:
      'h-[22px] w-[22px] rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] hover:text-[var(--accent)]',
    iconSize: 13,
    compactIconSize: 11,
  },
  soft_pills: {
    base: 'h-6 w-8 rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-8 rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    compactBase:
      'h-[20px] w-[22px] rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    compactClose:
      'h-[20px] w-[22px] rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 12,
    compactIconSize: 10,
  },
  bordered_keys: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] hover:text-[var(--accent)]',
    compactBase:
      'h-[21px] w-[21px] rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
    compactClose:
      'h-[21px] w-[21px] rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] hover:text-[var(--accent)]',
    iconSize: 12,
    compactIconSize: 10,
  },
  accent_close: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] bg-[color-mix(in_srgb,var(--accent)_18%,var(--surface))] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    compactBase:
      'h-[22px] w-[22px] rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    compactClose:
      'h-[22px] w-[22px] rounded-[var(--radius-sm)] bg-[color-mix(in_srgb,var(--accent)_18%,var(--surface))] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 13,
    compactIconSize: 11,
  },
  macos_dots: {
    base: 'h-3.5 w-3.5 rounded-full border border-[var(--border-strong)] bg-[var(--card)] text-transparent hover:border-[var(--fg)]/60 hover:bg-[var(--fg)]/25 hover:text-[var(--fg)]',
    close:
      'h-3.5 w-3.5 rounded-full border border-[color-mix(in_srgb,var(--accent)_65%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_78%,var(--card))] text-transparent hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    compactBase:
      'h-3 w-3 rounded-full border border-[var(--border-strong)] bg-[var(--card)] text-transparent hover:border-[var(--fg)]/60 hover:bg-[var(--fg)]/25 hover:text-[var(--fg)]',
    compactClose:
      'h-3 w-3 rounded-full border border-[color-mix(in_srgb,var(--accent)_65%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_78%,var(--card))] text-transparent hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 8,
    compactIconSize: 7,
  },
}

const RESIZE_EDGE_SPECS: ReadonlyArray<{ dir: ResizeDirection; className: string }> = [
  { dir: 'North', className: 'top-0 left-2 right-2 h-[4px] cursor-ns-resize' },
  { dir: 'South', className: 'bottom-0 left-2 right-2 h-[4px] cursor-ns-resize' },
  { dir: 'West', className: 'top-2 bottom-2 left-0 w-[4px] cursor-ew-resize' },
  { dir: 'East', className: 'top-2 bottom-2 right-0 w-[4px] cursor-ew-resize' },
  { dir: 'NorthWest', className: 'top-0 left-0 h-3.5 w-3.5 cursor-nwse-resize' },
  { dir: 'NorthEast', className: 'top-0 right-0 h-3.5 w-3.5 cursor-nesw-resize' },
  { dir: 'SouthWest', className: 'bottom-0 left-0 h-3.5 w-3.5 cursor-nesw-resize' },
  { dir: 'SouthEast', className: 'bottom-0 right-0 h-3.5 w-3.5 cursor-nwse-resize' },
]

const CONTROL_ORDER_BY_SIDE: Readonly<
  Record<NonNullable<DesktopTitlebarControlsSide>, ReadonlyArray<'minimize' | 'maximize' | 'close'>>
> = {
  left: ['close', 'minimize', 'maximize'],
  right: ['minimize', 'maximize', 'close'],
}

const AUTO_HIDE_LEAVE_MS = 280

function useDesktopMaximized(desktop: boolean) {
  const [maximized, setMaximized] = useState(false)
  useEffect(() => {
    if (!desktop) return
    desktopIsMaximized()
      .then((max) => {
        const isMax = Boolean(max)
        syncDesktopMaximizedAttr(isMax)
        setMaximized(isMax)
      })
      .catch(() => {})
    return subscribeDesktopResized(setMaximized)
  }, [desktop])
  return [maximized, setMaximized] as const
}

function handleDragSurfaceMouseDown(
  e: MouseEvent<HTMLElement>,
  enabled: boolean,
  onToggleMax: () => void,
) {
  if (!enabled || e.button !== 0) return
  const target = e.target as HTMLElement | null
  if (target?.closest('[data-no-window-drag="true"]')) return
  if (e.detail === 2) {
    onToggleMax()
    return
  }
  void desktopStartDragging()
}

export function DesktopWindowControls({
  controlsStyle,
  controlsSide,
  maximized,
  onToggleMaximize,
  compact = false,
  inlinePreview = false,
  className,
}: {
  controlsStyle: NonNullable<DesktopTitlebarControlsStyle>
  controlsSide: NonNullable<DesktopTitlebarControlsSide>
  maximized: boolean
  onToggleMaximize: () => void
  compact?: boolean
  inlinePreview?: boolean
  className?: string
}) {
  const spec = CONTROL_STYLE_SPECS[controlsStyle] || CONTROL_STYLE_SPECS.minimal_icons
  const isDots = controlsStyle === 'macos_dots'
  const iconSize = compact ? spec.compactIconSize : spec.iconSize
  const ordered = CONTROL_ORDER_BY_SIDE[controlsSide] || CONTROL_ORDER_BY_SIDE.right

  const actions: Readonly<
    Record<'minimize' | 'maximize' | 'close', { label: string; run: () => void }>
  > = {
    minimize: {
      label: 'Minimize',
      run: () => {
        if (!inlinePreview) void desktopMinimize()
      },
    },
    maximize: {
      label: maximized ? 'Restore' : 'Maximize',
      run: onToggleMaximize,
    },
    close: {
      label: 'Close',
      run: () => {
        if (!inlinePreview) void desktopClose()
      },
    },
  }

  return (
    <div
      data-no-window-drag="true"
      className={cn(
        'flex shrink-0 items-center',
        isDots ? (compact ? 'gap-1.5' : 'gap-2 px-1') : compact ? 'gap-0.5' : 'gap-1',
        className,
      )}
    >
      {ordered.map((kind) => {
        const isClose = kind === 'close'
        const btnClass = compact
          ? isClose
            ? spec.compactClose
            : spec.compactBase
          : isClose
            ? spec.close
            : spec.base
        const action = actions[kind]
        return (
          <button
            key={kind}
            type="button"
            data-no-window-drag="true"
            title={action.label}
            aria-label={action.label}
            onClick={action.run}
            className={cn(
              'flex shrink-0 cursor-pointer items-center justify-center transition-colors duration-150',
              btnClass,
            )}
          >
            {kind === 'minimize' && <Minus style={{ width: iconSize, height: iconSize }} />}
            {kind === 'maximize' &&
              (maximized ? (
                <Copy
                  style={{ width: Math.max(7, iconSize - 1), height: Math.max(7, iconSize - 1) }}
                />
              ) : (
                <Square
                  style={{ width: Math.max(7, iconSize - 2), height: Math.max(7, iconSize - 2) }}
                />
              ))}
            {kind === 'close' && <X style={{ width: iconSize, height: iconSize }} />}
          </button>
        )
      })}
    </div>
  )
}

/**
 * Minimal window control strip integrated directly into the top of the Left Menubar
 * whenever `desktop_titlebar.layout_mode === 'sidebar_integrated'`.
 */
export function DesktopSidebarControlsBar({
  ui,
  collapsed = false,
  inlinePreview = false,
  className,
}: {
  ui: UiCustomization
  collapsed?: boolean
  inlinePreview?: boolean
  className?: string
}) {
  const cfg = resolveDesktopTitlebarConfig(ui.components?.desktop_titlebar)
  const visible = !collapsed && shouldShowSidebarWindowControls(ui, inlinePreview)
  const desktop = !inlinePreview && isZenkoDesktop()
  const [maximized, setMaximized] = useDesktopMaximized(desktop && visible)

  // Keep the collapsed/minimized left menubar rail uncluttered — hide window buttons while closed.
  if (!visible) return null

  const toggleMax = () => {
    if (inlinePreview) {
      setMaximized((prev) => !prev)
    } else {
      void desktopToggleMaximize().then(setMaximized)
    }
  }

  const isLeft = cfg.controlsSide === 'left'

  return (
    <div
      data-slot="zenko-sidebar-window-controls"
      data-tauri-drag-region={!inlinePreview ? '' : undefined}
      onMouseDown={(e) => handleDragSurfaceMouseDown(e, desktop, toggleMax)}
      className={cn(
        'flex w-full shrink-0 items-center justify-between gap-2 px-3 pb-1.5 pt-1 select-none',
        className,
      )}
    >
      {isLeft ? (
        <>
          <DesktopWindowControls
            controlsStyle={cfg.controlsStyle}
            controlsSide="left"
            maximized={maximized}
            onToggleMaximize={toggleMax}
            compact
            inlinePreview={inlinePreview}
          />
          <span
            aria-hidden="true"
            title="Drag window"
            className="flex flex-1 cursor-grab items-center justify-end text-[var(--muted)]/45 active:cursor-grabbing"
          >
            <GripHorizontal className="size-3.5" />
          </span>
        </>
      ) : (
        <>
          <span
            aria-hidden="true"
            title="Drag window"
            className="flex flex-1 cursor-grab items-center justify-start text-[var(--muted)]/45 active:cursor-grabbing"
          >
            <GripHorizontal className="size-3.5" />
          </span>
          <DesktopWindowControls
            controlsStyle={cfg.controlsStyle}
            controlsSide="right"
            maximized={maximized}
            onToggleMaximize={toggleMax}
            compact
            inlinePreview={inlinePreview}
          />
        </>
      )}
    </div>
  )
}

interface DesktopTitlebarProps {
  ui: UiCustomization
  contextLabel?: string
  onChangeAppZoom?: (nextPercent: number) => void
  /** True when the Left Menubar is currently rendered on screen (used by `sidebar_integrated` mode). */
  sidebarVisible?: boolean
  /** Renders a self-contained interactive studio preview without calling native OS window APIs. */
  inlinePreview?: boolean
}

export function DesktopTitlebar({
  ui,
  contextLabel = 'Zenko Workspace',
  onChangeAppZoom,
  sidebarVisible = true,
  inlinePreview = false,
}: DesktopTitlebarProps) {
  const cfg = resolveDesktopTitlebarConfig(ui.components?.desktop_titlebar)
  const desktop = !inlinePreview && isZenkoDesktop()
  const active = inlinePreview || desktop || cfg.showInBrowser
  const [maximized, setMaximized] = useDesktopMaximized(desktop)
  const [autoHideRevealed, setAutoHideRevealed] = useState(inlinePreview)
  const hideTimerRef = useRef<number | null>(null)
  const appZoom = clampAppZoom(ui.layout?.app_zoom_percent)

  // Effective layout behavior:
  // - pinned: occupies normal top flow and exposes `--zenko-topbar-offset` so fixed docks never overlap.
  // - auto_hide: zero layout offset; smoothly slides down over canvas when hovering top edge.
  // - sidebar_integrated: hides the full top bar completely (never shows an auto-hide top bar).
  const effectiveMode: 'pinned' | 'auto_hide' | 'hidden' = !active
    ? 'hidden'
    : cfg.layoutMode === 'pinned'
      ? 'pinned'
      : cfg.layoutMode === 'auto_hide'
        ? 'auto_hide'
        : 'hidden'
  void sidebarVisible

  useLayoutEffect(() => {
    if (inlinePreview || typeof document === 'undefined') return
    const offset = effectiveMode === 'pinned' ? `${cfg.heightPx}px` : '0px'
    document.documentElement.style.setProperty('--zenko-topbar-offset', offset)
    document.documentElement.dataset.zenkoWindowBorder = cfg.windowBorderStyle
    return () => {
      document.documentElement.style.setProperty('--zenko-topbar-offset', '0px')
    }
  }, [inlinePreview, effectiveMode, cfg.heightPx, cfg.windowBorderStyle])

  const clearHideTimer = useCallback(() => {
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current)
      hideTimerRef.current = null
    }
  }, [])

  const revealAutoHide = useCallback(() => {
    clearHideTimer()
    setAutoHideRevealed(true)
  }, [clearHideTimer])

  const scheduleAutoHide = useCallback(() => {
    clearHideTimer()
    hideTimerRef.current = window.setTimeout(() => {
      setAutoHideRevealed(false)
      hideTimerRef.current = null
    }, AUTO_HIDE_LEAVE_MS)
  }, [clearHideTimer])

  useEffect(() => () => clearHideTimer(), [clearHideTimer])

  useEffect(() => {
    if (inlinePreview) {
      setAutoHideRevealed(true)
    } else if (effectiveMode === 'auto_hide') {
      setAutoHideRevealed(false)
    }
  }, [inlinePreview, effectiveMode])

  const resizeStrips =
    desktop && !maximized
      ? RESIZE_EDGE_SPECS.map((edge) => (
          <div
            key={edge.dir}
            aria-hidden="true"
            onMouseDown={(e) => {
              if (e.button !== 0) return
              e.preventDefault()
              void desktopStartResizeDragging(edge.dir)
            }}
            className={cn('fixed z-[460]', edge.className)}
          />
        ))
      : null

  if (effectiveMode === 'hidden') {
    return <>{resizeStrips}</>
  }

  const barChrome = resolveComponentChrome(ui.components?.chat_page, 'desktop_titlebar')
  const zoomChrome = resolveComponentChrome(ui.components?.chat_page, 'desktop_zoom_pill')
  const surfaceClass = BAR_SURFACE_CLASS[cfg.style] || BAR_SURFACE_CLASS.minimal

  const toggleMax = () => {
    if (inlinePreview) {
      setMaximized((prev) => !prev)
    } else {
      void desktopToggleMaximize().then(setMaximized)
    }
  }

  const adjustZoom = (delta: number) => {
    onChangeAppZoom?.(clampAppZoom(appZoom + delta))
  }

  const brandBlock =
    cfg.showLogo || cfg.showTitle ? (
      <div className="flex shrink-0 items-center gap-2 select-none">
        {cfg.showLogo ? (
          <ZenkoFoxLogo size={Math.max(15, Math.min(20, cfg.heightPx - 16))} />
        ) : null}
        {cfg.showTitle ? (
          <span className="font-mono text-[11.5px] font-semibold tracking-tight text-[var(--fg)]">
            Zenko
          </span>
        ) : null}
      </div>
    ) : null

  const zoomSpec = ZOOM_STYLE_SPECS[cfg.zoomStyle] || ZOOM_STYLE_SPECS.bordered_pill
  const zoomBlock = cfg.showZoomControls ? (
    <div
      data-no-window-drag="true"
      data-zoom-style={cfg.zoomStyle}
      className={cn(zoomSpec.container, zoomChrome)}
    >
      <button
        type="button"
        title="Zoom out (Ctrl+-)"
        aria-label="Zoom out"
        disabled={appZoom <= APP_ZOOM_MIN}
        onClick={() => adjustZoom(-APP_ZOOM_STEP)}
        className={zoomSpec.stepBtn}
      >
        <Minus className="h-2.5 w-2.5" />
      </button>
      <button
        type="button"
        title="Reset app zoom to 100% (Ctrl+0)"
        onClick={() => onChangeAppZoom?.(100)}
        className={cn(
          zoomSpec.valueBtn,
          appZoom !== 100 ? 'font-medium text-[var(--accent)]' : 'text-[var(--muted)]',
        )}
      >
        {appZoom}%
      </button>
      <button
        type="button"
        title="Zoom in (Ctrl+=)"
        aria-label="Zoom in"
        disabled={appZoom >= APP_ZOOM_MAX}
        onClick={() => adjustZoom(APP_ZOOM_STEP)}
        className={zoomSpec.stepBtn}
      >
        <Plus className="h-2.5 w-2.5" />
      </button>
    </div>
  ) : null

  const controlsBlock = (
    <DesktopWindowControls
      controlsStyle={cfg.controlsStyle}
      controlsSide={cfg.controlsSide}
      maximized={maximized}
      onToggleMaximize={toggleMax}
      inlinePreview={inlinePreview}
    />
  )

  const headerBar = (
    <header
      data-slot="zenko-desktop-titlebar"
      data-layout-mode={effectiveMode}
      data-tauri-drag-region={!inlinePreview ? '' : undefined}
      onMouseDown={(e) => handleDragSurfaceMouseDown(e, desktop, toggleMax)}
      onMouseEnter={effectiveMode === 'auto_hide' && !inlinePreview ? revealAutoHide : undefined}
      onMouseLeave={effectiveMode === 'auto_hide' && !inlinePreview ? scheduleAutoHide : undefined}
      style={{
        height: `${cfg.heightPx}px`,
        ...(effectiveMode === 'auto_hide' && !inlinePreview
          ? {
              transform: autoHideRevealed ? 'translate3d(0, 0, 0)' : 'translate3d(0, -104%, 0)',
              opacity: autoHideRevealed ? 1 : 0,
            }
          : null),
      }}
      className={cn(
        'flex w-full shrink-0 items-center justify-between gap-2 px-3 select-none',
        effectiveMode === 'auto_hide' && !inlinePreview
          ? 'fixed top-0 left-0 right-0 z-[440] shadow-[0_10px_28px_rgba(0,0,0,0.42)] transition-[transform,opacity] duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] will-change-transform'
          : 'relative z-[420] transition-colors',
        effectiveMode === 'auto_hide' && !inlinePreview && !autoHideRevealed && 'pointer-events-none',
        surfaceClass,
        barChrome,
      )}
    >
      <div className="flex min-w-0 items-center gap-2.5">
        {cfg.controlsSide === 'left' ? controlsBlock : brandBlock}
        {cfg.controlsSide === 'left' && brandBlock}
      </div>

      {cfg.showActiveContext ? (
        <div className="pointer-events-none flex min-w-0 flex-1 items-center justify-center px-2">
          <span className="truncate font-mono text-[11px] text-[var(--muted)]">
            {contextLabel}
          </span>
        </div>
      ) : (
        <div className="flex-1" />
      )}

      <div className="flex shrink-0 items-center gap-2">
        {zoomBlock}
        {cfg.controlsSide === 'right' ? controlsBlock : null}
      </div>
    </header>
  )

  return (
    <>
      {effectiveMode === 'auto_hide' && !inlinePreview ? (
        <div
          aria-hidden="true"
          data-slot="zenko-titlebar-hover-sensor"
          onMouseEnter={revealAutoHide}
          className="fixed top-0 left-0 right-0 z-[435] h-[6px]"
        />
      ) : null}
      {headerBar}
      {resizeStrips}
    </>
  )
}
