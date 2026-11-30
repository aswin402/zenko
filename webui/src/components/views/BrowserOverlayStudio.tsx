import type { ReactNode } from 'react'
import { BorderBeam, type BorderBeamColorVariant, type BorderBeamSize } from 'border-beam'
import type {
  BrowserBeamColorDescriptor,
  BrowserBeamStyleDescriptor,
  BrowserCursorStyleDescriptor,
  BrowserMenuPositionDescriptor,
  BrowserOverlayConfig,
} from '@/lib/types'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { cn } from '@/lib/utils'

const VALID_BEAM_SIZES = new Set<BorderBeamSize>([
  'md',
  'sm',
  'line',
  'pulse-inner',
  'pulse-outside',
])

const VALID_BEAM_COLORS = new Set<BorderBeamColorVariant>([
  'colorful',
  'mono',
  'ocean',
  'sunset',
  'forest',
  'candy',
  'ice',
  'gold',
])

function resolveBeamSize(style: string): BorderBeamSize {
  if (VALID_BEAM_SIZES.has(style as BorderBeamSize)) return style as BorderBeamSize
  if (style === 'orbit') return 'md'
  if (style === 'corners') return 'pulse-inner'
  return 'md'
}

function resolveBeamColor(colorVariant: string): {
  variant: BorderBeamColorVariant
  isThemeAccent: boolean
} {
  if (colorVariant === 'theme_accent') {
    return { variant: 'sunset', isThemeAccent: true }
  }
  if (VALID_BEAM_COLORS.has(colorVariant as BorderBeamColorVariant)) {
    return { variant: colorVariant as BorderBeamColorVariant, isThemeAccent: false }
  }
  return { variant: 'mono', isThemeAccent: true }
}

/**
 * Reusable `<BorderBeam>` wrapper (Libraries.dev `border-beam`) for live browser mission control
 * and interactive overlay preview cards.
 */
export function BrowserBeamFrame({
  overlay,
  active,
  borderRadius = 10,
  children,
}: {
  overlay: BrowserOverlayConfig
  active: boolean
  borderRadius?: number
  children: ReactNode
}) {
  const isOn = Boolean(active && overlay.beam_enabled && overlay.beam_style !== 'none')
  if (!isOn) return <>{children}</>
  const size = resolveBeamSize(overlay.beam_style)
  const { variant, isThemeAccent } = resolveBeamColor(overlay.beam_color_variant)
  const strength = Math.max(0.1, Math.min(1, Number(overlay.beam_strength) || 0.75))

  return (
    <BorderBeam
      size={size}
      colorVariant={variant}
      strength={strength}
      active={isOn}
      theme="dark"
      borderRadius={borderRadius}
      staticColors={isThemeAccent}
      className="block w-full"
    >
      {children}
    </BorderBeam>
  )
}

/**
 * Authentic inline SVG preview of `ful1e5/Bibata_Cursor` Modern (rounded) and Original (sharp)
 * pointer silhouettes in Classic, Ice, Amber, and Zenko Theme Accent palettes.
 */
export function BibataCursorPreview({
  preset,
  size = 22,
}: {
  preset: Pick<BrowserCursorStyleDescriptor, 'shape' | 'body' | 'outline'>
  size?: number
}) {
  const body = preset.body === 'theme_accent' ? 'var(--accent)' : preset.body
  const arrowPath =
    preset.shape === 'original'
      ? 'M6 4 L6 25.5 L12.2 20.2 L16.2 28.2 L19.4 26.6 L15.5 18.8 L23.5 18.4 Z'
      : 'M6.8 5.2 C6.8 4.1 8.1 3.5 8.9 4.2 L23.6 16.9 C24.5 17.7 24.0 19.2 22.8 19.3 L15.9 19.8 L19.2 26.2 C19.6 27.0 19.3 28.0 18.5 28.4 L16.6 29.3 C15.8 29.7 14.8 29.4 14.4 28.6 L11.2 22.1 L8.5 25.1 C7.7 26.0 6.8 25.5 6.8 24.3 Z'

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className="shrink-0 drop-shadow-[0_2px_4px_rgba(0,0,0,0.45)]"
    >
      <path
        d={arrowPath}
        fill={body}
        stroke={preset.outline}
        strokeWidth="2.1"
        strokeLinejoin={preset.shape === 'original' ? 'miter' : 'round'}
      />
    </svg>
  )
}

export function BrowserOverlayStudio({
  overlay,
  onChange,
  beamStyles,
  beamColors,
  cursorStyles,
  menuPositions,
}: {
  overlay: BrowserOverlayConfig
  onChange: (next: BrowserOverlayConfig) => void
  beamStyles: BrowserBeamStyleDescriptor[]
  beamColors: BrowserBeamColorDescriptor[]
  cursorStyles: BrowserCursorStyleDescriptor[]
  menuPositions: BrowserMenuPositionDescriptor[]
}) {
  const activeCursor =
    cursorStyles.find((c) => c.id === overlay.cursor_style) ||
    cursorStyles[0] || {
      id: 'bibata_modern_classic',
      label: 'Bibata Modern Classic',
      shape: 'modern',
      body: '#000000',
      outline: '#ffffff',
      accent: '#000000',
    }

  const menuPosClass =
    overlay.floating_menu_position === 'bottom-right'
      ? 'bottom-2 right-2'
      : overlay.floating_menu_position === 'top-right'
        ? 'top-9 right-2'
        : overlay.floating_menu_position === 'bottom-left'
          ? 'bottom-2 left-2'
          : 'bottom-2 left-1/2 -translate-x-1/2'

  return (
    <div className="flex flex-col gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col">
          <span className="text-[12px] font-medium text-[var(--text)]">
            Agent Visual Overlay, Border Beam &amp; Bibata Cursor
          </span>
          <span className="text-[10.5px] text-[var(--muted)]">
            Customize the live Border Beam, Bibata AI pointer, Floating Menu, and Page-Agent HUD shown while Zenko controls the browser.
          </span>
        </div>
      </div>

      {/* Live Preview Mini Zenko Browser wrapped in real Libraries.dev <BorderBeam> */}
      <BrowserBeamFrame overlay={overlay} active={true} borderRadius={10}>
        <div className="relative h-[132px] w-full overflow-hidden rounded-[10px] border border-[var(--border)] bg-[var(--bg)]">
          {/* Simulated minimal theme-matched Zenko Browser Top Bar */}
          <div className="flex h-7 items-center justify-between border-b border-[var(--border)] bg-[var(--bg)] px-2.5 text-[10px]">
            <div className="flex items-center gap-1.5 text-[var(--muted)]">
              <span className="inline-block h-2 w-2 rounded-full bg-[var(--accent)]" />
              <span>‹</span>
              <span>›</span>
              <span>↻</span>
              <span className="font-mono text-[9px]">&lt;/&gt;</span>
            </div>
            <div className="truncate font-mono text-[10px] text-[var(--text)]">
              Zenko Browser <span className="text-[var(--muted)]">· Zenko Active</span>
            </div>
            <div className="flex items-center gap-1.5 text-[var(--muted)]">
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[9px] text-[var(--text)]">
                Take Over
              </span>
              <span>—</span>
              <span>□</span>
              <span>×</span>
            </div>
          </div>

          {/* Simulated Viewport Canvas with Page-Agent target + Bibata Cursor + Floating Menu */}
          <div className="relative h-[104px] w-full bg-[var(--surface)]/40 p-3">
            <div className="inline-flex items-center gap-2 rounded-[var(--radius-xs)] border border-[var(--accent)]/70 bg-[var(--bg)] px-2.5 py-1 text-[10.5px] text-[var(--text)]">
              {overlay.page_agent_hud && (
                <span className="rounded bg-[var(--accent)] px-1 py-0.5 font-mono text-[9px] font-bold text-[var(--bg)]">
                  @e3
                </span>
              )}
              <span>Search YouTube...</span>
            </div>

            {overlay.cursor_enabled && (
              <div className="pointer-events-none absolute left-[128px] top-[26px] flex items-start gap-1">
                <BibataCursorPreview
                  preset={activeCursor}
                  size={Math.max(18, Math.min(34, overlay.cursor_size_px))}
                />
                {overlay.page_agent_hud && (
                  <span className="mt-3 rounded-full border border-[var(--accent)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9px] text-[var(--text)]">
                    Click &ldquo;Search&rdquo;
                  </span>
                )}
              </div>
            )}

            {overlay.floating_menu_enabled && (
              <div
                className={cn(
                  'absolute flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg)]/95 px-2.5 py-1 text-[9.5px] shadow-md',
                  menuPosClass,
                )}
              >
                <span className="inline-block h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                <span className="font-mono text-[var(--text)]">Zenko · Live</span>
                <span className="h-2.5 w-px bg-[var(--border)]" />
                <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[var(--text)]">
                  Pause
                </span>
                <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[var(--text)]">
                  Page Agent
                </span>
              </div>
            )}
          </div>
        </div>
      </BrowserBeamFrame>

      {/* Border Beam Style + Color + Floating Menu Position */}
      <div className="grid grid-cols-3 gap-2.5">
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Border Beam Style</span>
          <ZenkoSelect
            ariaLabel="Browser Border Beam Style"
            value={overlay.beam_style}
            onChange={(v) => onChange({ ...overlay, beam_style: v })}
            options={beamStyles.map((s) => ({ value: s.id, label: s.label, hint: s.family }))}
          />
        </div>
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Beam Color Variant</span>
          <ZenkoSelect
            ariaLabel="Browser Beam Color Variant"
            value={overlay.beam_color_variant}
            onChange={(v) => onChange({ ...overlay, beam_color_variant: v })}
            options={beamColors.map((c) => ({ value: c.id, label: c.label }))}
          />
        </div>
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Floating Menu Position</span>
          <ZenkoSelect
            ariaLabel="Floating Menu Position"
            value={overlay.floating_menu_position}
            onChange={(v) => onChange({ ...overlay, floating_menu_position: v })}
            options={menuPositions.map((p) => ({ value: p.id, label: p.label }))}
          />
        </div>
      </div>

      {/* Beam Strength & Bibata Cursor Size Sliders */}
      <div className="grid grid-cols-2 gap-3 text-[11px] text-[var(--muted)]">
        <label className="flex flex-col gap-1">
          <div className="flex items-center justify-between">
            <span>Beam Glow Strength</span>
            <span className="font-mono text-[var(--text)]">
              {Math.round(overlay.beam_strength * 100)}%
            </span>
          </div>
          <input
            type="range"
            min={0.1}
            max={1}
            step={0.05}
            value={overlay.beam_strength}
            onChange={(e) =>
              onChange({ ...overlay, beam_strength: Number.parseFloat(e.target.value) || 0.75 })
            }
            className="w-full accent-[var(--accent)]"
          />
        </label>
        <label className="flex flex-col gap-1">
          <div className="flex items-center justify-between">
            <span>Bibata Cursor Size</span>
            <span className="font-mono text-[var(--text)]">{overlay.cursor_size_px}px</span>
          </div>
          <input
            type="range"
            min={18}
            max={48}
            step={2}
            value={overlay.cursor_size_px}
            onChange={(e) =>
              onChange({ ...overlay, cursor_size_px: Number.parseInt(e.target.value, 10) || 26 })
            }
            className="w-full accent-[var(--accent)]"
          />
        </label>
      </div>

      {/* Bibata Cursor Preset Picker (ful1e5/Bibata_Cursor) */}
      <div className="flex flex-col gap-1.5">
        <span className="text-[11px] text-[var(--muted)]">
          Bibata AI Cursor Style (ful1e5/Bibata_Cursor)
        </span>
        <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
          {cursorStyles.map((preset) => {
            const selected = overlay.cursor_style === preset.id
            return (
              <button
                key={preset.id}
                type="button"
                onClick={() => onChange({ ...overlay, cursor_style: preset.id })}
                className={cn(
                  'flex items-center gap-2 rounded-[var(--radius-xs)] border px-2 py-1.5 text-left text-[10.5px] transition-colors',
                  selected
                    ? 'border-[var(--accent)] bg-[var(--surface)] text-[var(--text)]'
                    : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:border-[var(--accent)]/60 hover:text-[var(--text)]',
                )}
              >
                <BibataCursorPreview preset={preset} size={18} />
                <span className="truncate">{preset.label.replace('Bibata ', '')}</span>
              </button>
            )
          })}
        </div>
      </div>

      {/* Overlay Feature Toggles */}
      <div className="flex flex-wrap items-center gap-4 pt-0.5 text-[11.5px] text-[var(--muted)]">
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            checked={overlay.beam_enabled}
            onChange={(e) => onChange({ ...overlay, beam_enabled: e.target.checked })}
            className="accent-[var(--accent)]"
          />
          <span>Border Beam active</span>
        </label>
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            checked={overlay.cursor_enabled}
            onChange={(e) => onChange({ ...overlay, cursor_enabled: e.target.checked })}
            className="accent-[var(--accent)]"
          />
          <span>Bibata AI cursor</span>
        </label>
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            checked={overlay.floating_menu_enabled}
            onChange={(e) => onChange({ ...overlay, floating_menu_enabled: e.target.checked })}
            className="accent-[var(--accent)]"
          />
          <span>Floating control menu</span>
        </label>
        <label className="flex cursor-pointer items-center gap-2">
          <input
            type="checkbox"
            checked={overlay.page_agent_hud}
            onChange={(e) => onChange({ ...overlay, page_agent_hud: e.target.checked })}
            className="accent-[var(--accent)]"
          />
          <span>Page-Agent HUD &amp; cursor tags</span>
        </label>
      </div>
    </div>
  )
}
