import { useEffect, useState, type MouseEvent } from 'react'
import { Copy, Minus, Plus, Square, X } from 'lucide-react'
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
  type ResizeDirection,
} from '@/lib/desktop'
import type { ComponentSlots, UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'

export type DesktopTitlebarStyle = NonNullable<ComponentSlots['desktop_titlebar']>['style']
export type DesktopTitlebarControlsStyle = NonNullable<
  ComponentSlots['desktop_titlebar']
>['controls_style']
export type DesktopTitlebarControlsSide = NonNullable<
  ComponentSlots['desktop_titlebar']
>['controls_side']

export interface ResolvedDesktopTitlebarConfig {
  style: NonNullable<DesktopTitlebarStyle>
  controlsStyle: NonNullable<DesktopTitlebarControlsStyle>
  controlsSide: NonNullable<DesktopTitlebarControlsSide>
  heightPx: number
  showBrand: boolean
  showActiveContext: boolean
  showZoomControls: boolean
  showInBrowser: boolean
}

export function resolveDesktopTitlebarConfig(
  slot?: ComponentSlots['desktop_titlebar'],
): ResolvedDesktopTitlebarConfig {
  const heightRaw = Number(slot?.height_px ?? 34)
  const heightPx = Number.isFinite(heightRaw)
    ? Math.min(46, Math.max(28, Math.round(heightRaw)))
    : 34
  return {
    style: slot?.style || 'minimal',
    controlsStyle: slot?.controls_style || 'minimal_icons',
    controlsSide: slot?.controls_side === 'left' ? 'left' : 'right',
    heightPx,
    showBrand: slot?.show_brand !== false,
    showActiveContext: slot?.show_active_context !== false,
    showZoomControls: slot?.show_zoom_controls !== false,
    showInBrowser: Boolean(slot?.show_in_browser),
  }
}

const BAR_SURFACE_CLASS: Record<NonNullable<DesktopTitlebarStyle>, string> = {
  minimal: 'bg-[var(--bg)] border-b border-[var(--border)]/65',
  surface_bar: 'bg-[var(--surface)] border-b border-[var(--border)]',
  glass_bar:
    'bg-[color-mix(in_srgb,var(--surface)_78%,transparent)] backdrop-blur-md border-b border-[var(--border)]/75',
  accent_line:
    'bg-[var(--bg)] border-b border-[color-mix(in_srgb,var(--accent)_42%,var(--border))]',
}

interface ControlClassSpec {
  base: string
  close: string
  iconSize: number
}

const CONTROL_STYLE_SPECS: Record<NonNullable<DesktopTitlebarControlsStyle>, ControlClassSpec> = {
  minimal_icons: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] hover:text-[var(--accent)]',
    iconSize: 13,
  },
  soft_pills: {
    base: 'h-6 w-8 rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-8 rounded-full bg-[var(--card)]/70 text-[var(--muted)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 12,
  },
  bordered_keys: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] hover:border-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] hover:text-[var(--accent)]',
    iconSize: 12,
  },
  accent_close: {
    base: 'h-6 w-7 rounded-[var(--radius-sm)] text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
    close:
      'h-6 w-7 rounded-[var(--radius-sm)] bg-[color-mix(in_srgb,var(--accent)_18%,var(--surface))] text-[var(--accent)] hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 13,
  },
  macos_dots: {
    base: 'h-3.5 w-3.5 rounded-full border border-[var(--border-strong)] bg-[var(--card)] text-transparent hover:border-[var(--fg)]/60 hover:bg-[var(--fg)]/25 hover:text-[var(--fg)]',
    close:
      'h-3.5 w-3.5 rounded-full border border-[color-mix(in_srgb,var(--accent)_65%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_78%,var(--card))] text-transparent hover:bg-[var(--accent)] hover:text-[var(--primary-fg)]',
    iconSize: 8,
  },
}

const RESIZE_EDGE_SPECS: ReadonlyArray<{ dir: ResizeDirection; className: string }> = [
  { dir: 'North', className: 'top-0 left-2 right-2 h-[4px] cursor-ns-resize' },
  { dir: 'South', className: 'bottom-0 left-2 right-2 h-[4px] cursor-ns-resize' },
  { dir: 'West', className: 'top-2 bottom-2 left-0 w-[4px] cursor-ew-resize' },
  { dir: 'East', className: 'top-2 bottom-2 right-0 w-[4px] cursor-ew-resize' },
  { dir: 'NorthWest', className: 'top-0 left-0 h-2.5 w-2.5 cursor-nwse-resize' },
  { dir: 'NorthEast', className: 'top-0 right-0 h-2.5 w-2.5 cursor-nesw-resize' },
  { dir: 'SouthWest', className: 'bottom-0 left-0 h-2.5 w-2.5 cursor-nesw-resize' },
  { dir: 'SouthEast', className: 'bottom-0 right-0 h-2.5 w-2.5 cursor-nwse-resize' },
]

interface DesktopTitlebarProps {
  ui: UiCustomization
  contextLabel?: string
  onChangeAppZoom?: (nextPercent: number) => void
  /** Renders a self-contained interactive studio preview without calling native OS window APIs. */
  inlinePreview?: boolean
}

export function DesktopTitlebar({
  ui,
  contextLabel = 'Zenko Workspace',
  onChangeAppZoom,
  inlinePreview = false,
}: DesktopTitlebarProps) {
  const cfg = resolveDesktopTitlebarConfig(ui.components?.desktop_titlebar)
  const desktop = !inlinePreview && isZenkoDesktop()
  const [maximized, setMaximized] = useState(false)
  const appZoom = clampAppZoom(ui.layout?.app_zoom_percent)

  useEffect(() => {
    if (!desktop) return
    desktopIsMaximized().then(setMaximized).catch(() => {})
    return subscribeDesktopResized(setMaximized)
  }, [desktop])

  if (!inlinePreview && !desktop && !cfg.showInBrowser) {
    return null
  }

  const barChrome = resolveComponentChrome(ui.components?.chat_page, 'desktop_titlebar')
  const zoomChrome = resolveComponentChrome(ui.components?.chat_page, 'desktop_zoom_pill')
  const controlSpec = CONTROL_STYLE_SPECS[cfg.controlsStyle] || CONTROL_STYLE_SPECS.minimal_icons
  const surfaceClass = BAR_SURFACE_CLASS[cfg.style] || BAR_SURFACE_CLASS.minimal
  const isDots = cfg.controlsStyle === 'macos_dots'

  const handleDragMouseDown = (e: MouseEvent<HTMLDivElement>) => {
    if (inlinePreview || !desktop || e.button !== 0) return
    const target = e.target as HTMLElement | null
    if (target?.closest('[data-no-window-drag="true"]')) return
    if (e.detail === 2) {
      void desktopToggleMaximize().then(setMaximized)
      return
    }
    void desktopStartDragging()
  }

  const adjustZoom = (delta: number) => {
    onChangeAppZoom?.(clampAppZoom(appZoom + delta))
  }

  const brandBlock = cfg.showBrand ? (
    <div className="flex shrink-0 items-center gap-2 select-none">
      <ZenkoFoxLogo size={Math.max(15, Math.min(20, cfg.heightPx - 16))} />
      <span className="font-mono text-[11.5px] font-semibold tracking-tight text-[var(--fg)]">
        Zenko
      </span>
    </div>
  ) : null

  const zoomBlock = cfg.showZoomControls ? (
    <div
      data-no-window-drag="true"
      className={cn(
        'flex shrink-0 items-center gap-0.5 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/85 px-1 py-0.5 text-[var(--muted)]',
        zoomChrome,
      )}
    >
      <button
        type="button"
        title="Zoom out (Ctrl+-)"
        aria-label="Zoom out"
        disabled={appZoom <= APP_ZOOM_MIN}
        onClick={() => adjustZoom(-APP_ZOOM_STEP)}
        className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35"
      >
        <Minus className="h-2.5 w-2.5" />
      </button>
      <button
        type="button"
        title="Reset app zoom to 100% (Ctrl+0)"
        onClick={() => onChangeAppZoom?.(100)}
        className={cn(
          'cursor-pointer px-1 font-mono text-[10px] leading-none transition-colors hover:text-[var(--fg)]',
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
        className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-full transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-35"
      >
        <Plus className="h-2.5 w-2.5" />
      </button>
    </div>
  ) : null

  const renderControlBtn = (
    key: 'minimize' | 'maximize' | 'close',
    label: string,
    onClick: () => void,
  ) => {
    const isClose = key === 'close'
    const iconSize = controlSpec.iconSize
    return (
      <button
        key={key}
        type="button"
        data-no-window-drag="true"
        title={label}
        aria-label={label}
        onClick={onClick}
        className={cn(
          'flex shrink-0 cursor-pointer items-center justify-center transition-colors duration-150',
          isClose ? controlSpec.close : controlSpec.base,
        )}
      >
        {key === 'minimize' && <Minus style={{ width: iconSize, height: iconSize }} />}
        {key === 'maximize' &&
          (maximized ? (
            <Copy style={{ width: Math.max(8, iconSize - 1), height: Math.max(8, iconSize - 1) }} />
          ) : (
            <Square style={{ width: Math.max(8, iconSize - 2), height: Math.max(8, iconSize - 2) }} />
          ))}
        {key === 'close' && <X style={{ width: iconSize, height: iconSize }} />}
      </button>
    )
  }

  const orderedControls: Array<'minimize' | 'maximize' | 'close'> =
    cfg.controlsSide === 'left' ? ['close', 'minimize', 'maximize'] : ['minimize', 'maximize', 'close']

  const controlsBlock = (
    <div
      data-no-window-drag="true"
      className={cn(
        'flex shrink-0 items-center',
        isDots ? 'gap-2 px-1' : 'gap-1',
      )}
    >
      {orderedControls.map((kind) => {
        if (kind === 'minimize') {
          return renderControlBtn('minimize', 'Minimize', () => {
            if (!inlinePreview) void desktopMinimize()
          })
        }
        if (kind === 'maximize') {
          return renderControlBtn('maximize', maximized ? 'Restore' : 'Maximize', () => {
            if (inlinePreview) {
              setMaximized((prev) => !prev)
            } else {
              void desktopToggleMaximize().then(setMaximized)
            }
          })
        }
        return renderControlBtn('close', 'Close', () => {
          if (!inlinePreview) void desktopClose()
        })
      })}
    </div>
  )

  return (
    <>
      <header
        data-slot="zenko-desktop-titlebar"
        data-tauri-drag-region={!inlinePreview ? '' : undefined}
        onMouseDown={handleDragMouseDown}
        style={{ height: `${cfg.heightPx}px` }}
        className={cn(
          'relative z-[420] flex w-full shrink-0 items-center justify-between gap-2 px-3 select-none transition-colors',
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

      {/* Frameless Linux edge/corner resize strips (disabled when maximized or in inline Studio preview) */}
      {desktop && !maximized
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
        : null}
    </>
  )
}
