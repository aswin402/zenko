import { useEffect, useState, type ReactNode } from 'react'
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

const AURA_PALETTE_CSS: Record<string, [string, string, string]> = {
  theme_accent: ['var(--accent)', 'var(--accent)', 'var(--fg)'],
  colorful: ['#ff3264', '#288cff', '#32c850'],
  mono: ['#e4e4e7', '#a1a1aa', '#f4f4f5'],
  ocean: ['#6450dc', '#3c78ff', '#328cdc'],
  sunset: ['#ff5032', '#ffa028', '#ff783c'],
  forest: ['#2ea05a', '#1ebe78', '#5ac850'],
  candy: ['#f046aa', '#ff5a8c', '#c850f0'],
  ice: ['#5ac8f0', '#3cafe6', '#82dcfa'],
  gold: ['#f0be3c', '#ffd25a', '#e1a528'],
}

export const FALLBACK_BIBATA_PRESETS: ReadonlyArray<BrowserCursorStyleDescriptor> = [
  { id: 'bibata_modern_classic', label: 'Bibata Modern Classic', shape: 'modern', body: '#000000', outline: '#ffffff', accent: '#000000' },
  { id: 'bibata_modern_ice', label: 'Bibata Modern Ice', shape: 'modern', body: '#ffffff', outline: '#000000', accent: '#ffffff' },
  { id: 'bibata_modern_amber', label: 'Bibata Modern Amber', shape: 'modern', body: '#ff8300', outline: '#ffffff', accent: '#001524' },
  { id: 'bibata_zenko', label: 'Bibata Modern Zenko', shape: 'modern', body: 'theme_accent', outline: '#ffffff', accent: '#0a0a0b' },
  { id: 'bibata_original_classic', label: 'Bibata Original Classic', shape: 'original', body: '#000000', outline: '#ffffff', accent: '#000000' },
  { id: 'bibata_original_ice', label: 'Bibata Original Ice', shape: 'original', body: '#ffffff', outline: '#000000', accent: '#ffffff' },
  { id: 'bibata_original_amber', label: 'Bibata Original Amber', shape: 'original', body: '#ff8300', outline: '#ffffff', accent: '#001524' },
]

function resolveBeamSize(style: string): BorderBeamSize {
  if (VALID_BEAM_SIZES.has(style as BorderBeamSize)) return style as BorderBeamSize
  return 'md'
}

function resolveBeamColor(colorVariant: string): BorderBeamColorVariant {
  if (VALID_BEAM_COLORS.has(colorVariant as BorderBeamColorVariant)) {
    return colorVariant as BorderBeamColorVariant
  }
  return 'mono'
}

/**
 * Reusable `<BorderBeam>` + Ambient Aura / Dual Orbit / Corner Brackets wrapper
 * (Libraries.dev `border-beam` + exact 1:1 CSS parity with live Zenko Browser `bridge.js`)
 * for Browser Mission Control, Settings, and Theme Studio live previews.
 */
export function BrowserBeamFrame({
  overlay,
  active,
  borderRadius = 10,
  themeMode = 'dark',
  children,
}: {
  overlay: BrowserOverlayConfig
  active: boolean
  borderRadius?: number
  themeMode?: 'dark' | 'light'
  children: ReactNode
}) {
  const isOn = Boolean(active && overlay.beam_enabled && overlay.beam_style !== 'none')
  if (!isOn) return <>{children}</>
  const strength = Math.max(0.1, Math.min(1, Number(overlay.beam_strength) || 0.75))
  const style = (overlay.beam_style || 'md').toLowerCase()
  const colorKey = (overlay.beam_color_variant || 'theme_accent').toLowerCase()
  const [c1, c2, c3] = AURA_PALETTE_CSS[colorKey] || AURA_PALETTE_CSS.theme_accent

  // Dedicated 1:1 GPU-animated previews for custom Zenko styles (`aura`, `orbit`, `corners`)
  // AND true `var(--accent)` rendering whenever `theme_accent` is chosen.
  const useCustomRenderer =
    style === 'aura' ||
    style === 'orbit' ||
    style === 'corners' ||
    colorKey === 'theme_accent'

  if (useCustomRenderer) {
    if (style === 'corners') {
      return (
        <div className="relative w-full" style={{ borderRadius: `${borderRadius}px` }}>
          {children}
          <div
            aria-hidden="true"
            className="zb-preview-anim pointer-events-none absolute inset-[5px]"
            style={{
              background: [
                `linear-gradient(${c1}, ${c1}) left top / 28px 3px no-repeat`,
                `linear-gradient(${c1}, ${c1}) left top / 3px 28px no-repeat`,
                `linear-gradient(${c2}, ${c2}) right top / 28px 3px no-repeat`,
                `linear-gradient(${c2}, ${c2}) right top / 3px 28px no-repeat`,
                `linear-gradient(${c3}, ${c3}) left bottom / 28px 3px no-repeat`,
                `linear-gradient(${c3}, ${c3}) left bottom / 3px 28px no-repeat`,
                `linear-gradient(${c1}, ${c1}) right bottom / 28px 3px no-repeat`,
                `linear-gradient(${c1}, ${c1}) right bottom / 3px 28px no-repeat`,
              ].join(','),
              filter: `drop-shadow(0 0 ${Math.round(6 + strength * 8)}px ${c1})`,
              opacity: strength,
              animation: 'zb-preview-breathe 1.9s ease-in-out infinite',
            }}
          />
        </div>
      )
    }

    if (style === 'line') {
      return (
        <div className="relative w-full overflow-hidden" style={{ borderRadius: `${borderRadius}px` }}>
          {children}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 bottom-0 h-[4px] overflow-hidden"
            style={{ opacity: strength }}
          >
            <div
              className="zb-preview-anim absolute inset-0 left-[-50%] w-[200%]"
              style={{
                background: `linear-gradient(90deg, transparent 0%, ${c1} 20%, ${c3} 50%, ${c2} 80%, transparent 100%)`,
                animation: 'zb-preview-slide 2.0s linear infinite',
              }}
            />
          </div>
          <div
            aria-hidden="true"
            className="zb-preview-anim pointer-events-none absolute inset-x-0 bottom-0 h-[20px]"
            style={{
              background: `linear-gradient(to top, ${c1}, transparent)`,
              opacity: strength * 0.45,
              animation: 'zb-preview-breathe 2.2s ease-in-out infinite',
            }}
          />
        </div>
      )
    }

    if (style === 'pulse-inner' || style === 'pulse-outside') {
      const blur = style === 'pulse-outside' ? 32 : 22
      const spread = style === 'pulse-outside' ? 6 : 3
      return (
        <div
          className="relative w-full"
          style={{
            borderRadius: `${borderRadius}px`,
            boxShadow:
              style === 'pulse-outside'
                ? `0 0 ${Math.round(14 + strength * 22)}px ${Math.round(1 + strength * 4)}px color-mix(in srgb, ${c1} ${Math.round(strength * 65)}%, transparent)`
                : undefined,
          }}
        >
          {children}
          <div
            aria-hidden="true"
            className="zb-preview-anim pointer-events-none absolute inset-0"
            style={{
              borderRadius: `${borderRadius}px`,
              border: `2.5px solid ${c1}`,
              boxShadow: `inset 0 0 ${blur}px ${spread}px color-mix(in srgb, ${c1} ${Math.round(strength * 55)}%, transparent)`,
              opacity: strength,
              animation: 'zb-preview-breathe 2.0s ease-in-out infinite',
            }}
          />
        </div>
      )
    }

    // Rotating GPU beam styles: `md`, `sm`, `orbit`, `aura`
    const padPx = style === 'sm' ? 2 : style === 'aura' ? 2.5 : 3
    const spinDur = style === 'orbit' ? '2.0s' : style === 'aura' ? '5.2s' : style === 'sm' ? '2.5s' : '3.0s'
    const conicBg =
      style === 'orbit'
        ? `conic-gradient(from 0deg, transparent 0deg, ${c1} 34deg, ${c3} 58deg, transparent 92deg, transparent 180deg, ${c2} 214deg, ${c3} 238deg, transparent 272deg, transparent 360deg)`
        : `conic-gradient(from 0deg, ${c1} 0deg, ${c2} 72deg, ${c3} 144deg, ${c1} 216deg, ${c2} 288deg, ${c1} 360deg)`

    return (
      <div
        className="relative w-full"
        style={{
          borderRadius: `${borderRadius + padPx}px`,
          padding: `${padPx}px`,
          boxShadow:
            style === 'aura'
              ? `0 0 ${Math.round(18 + strength * 24)}px color-mix(in srgb, ${c1} ${Math.round(strength * 58)}%, transparent)`
              : `0 0 ${Math.round(10 + strength * 14)}px color-mix(in srgb, ${c1} ${Math.round(strength * 32)}%, transparent)`,
        }}
      >
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 overflow-hidden"
          style={{ borderRadius: `${borderRadius + padPx}px`, opacity: strength }}
        >
          <div
            className="zb-preview-anim absolute left-1/2 top-1/2 h-[220%] w-[220%]"
            style={{
              background: conicBg,
              animation: `zb-preview-spin ${spinDur} linear infinite`,
            }}
          />
        </div>
        <div
          className="relative w-full overflow-hidden"
          style={{ borderRadius: `${borderRadius}px` }}
        >
          {children}
          {style === 'aura' && (
            <div
              aria-hidden="true"
              className="zb-preview-anim pointer-events-none absolute inset-0"
              style={{
                borderRadius: `${borderRadius}px`,
                boxShadow: `inset 0 0 ${Math.round(22 + strength * 26)}px ${Math.round(3 + strength * 5)}px color-mix(in srgb, ${c1} ${Math.round(strength * 52)}%, transparent)`,
                animation: 'zb-preview-breathe 3.0s ease-in-out infinite',
              }}
            />
          )}
        </div>
      </div>
    )
  }

  const size = resolveBeamSize(style)
  const variant = resolveBeamColor(colorKey)

  return (
    <BorderBeam
      key={`${size}-${variant}-${themeMode}-${strength.toFixed(2)}`}
      size={size}
      colorVariant={variant}
      strength={strength}
      active={isOn}
      theme={themeMode}
      borderRadius={borderRadius}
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

/**
 * Full interactive live preview of Zenko Browser: themed top bar (`minimal` | `compact` | `stealth`),
 * custom window controls (`minimal_glyphs` | `macos_dots` | `pill_icons`), Libraries.dev Border Beam
 * / Ambient Aura, live gliding `ful1e5/Bibata_Cursor`, Page-Agent HUD, and Floating Control Menu.
 */
export function ZenkoBrowserLivePreview({
  overlay,
  cursorStyles = FALLBACK_BIBATA_PRESETS,
  themeMode = 'dark',
  tall = false,
}: {
  overlay: BrowserOverlayConfig
  cursorStyles?: ReadonlyArray<BrowserCursorStyleDescriptor>
  themeMode?: 'dark' | 'light'
  tall?: boolean
}) {
  const [step, setStep] = useState(0)
  useEffect(() => {
    const id = window.setInterval(() => setStep((s) => (s + 1) % 2), 2300)
    return () => window.clearInterval(id)
  }, [])

  const activeCursor =
    cursorStyles.find((c) => c.id === overlay.cursor_style) ||
    FALLBACK_BIBATA_PRESETS[0]

  const chromeStyle = overlay.chrome_style || 'minimal'
  const winControls = overlay.window_controls || 'minimal_glyphs'
  const barHeightClass =
    chromeStyle === 'stealth' ? 'h-6 border-transparent' : chromeStyle === 'compact' ? 'h-6.5 border-[var(--border)]' : 'h-8 border-[var(--border)]'

  const menuPosClass =
    overlay.floating_menu_position === 'bottom-right'
      ? 'bottom-2.5 right-2.5'
      : overlay.floating_menu_position === 'top-right'
        ? 'top-2.5 right-2.5'
        : overlay.floating_menu_position === 'bottom-left'
          ? 'bottom-2.5 left-2.5'
          : 'bottom-2.5 left-1/2 -translate-x-1/2'

  const cursorPos = step === 0
    ? { left: tall ? 156 : 122, top: tall ? 38 : 26, label: 'Type "dance monkey"' }
    : { left: tall ? 305 : 230, top: tall ? 78 : 54, label: 'Click "Play Official"' }

  return (
    <BrowserBeamFrame overlay={overlay} active={true} borderRadius={10} themeMode={themeMode}>
      <div
        className={cn(
          'relative w-full overflow-hidden rounded-[10px] border border-[var(--border)] bg-[var(--bg)]',
          tall ? 'h-[214px]' : 'h-[144px]',
        )}
      >
        {/* Minimal Theme-Matched Zenko Browser Top Bar */}
        <div
          className={cn(
            'flex items-center justify-between border-b bg-[var(--bg)] px-2.5 text-[10px]',
            barHeightClass,
          )}
        >
          <div className="flex items-center gap-1.5 text-[var(--muted)]">
            <span className="inline-block h-2 w-2 rounded-full bg-[var(--accent)]" />
            <span>‹</span>
            <span>›</span>
            <span>↻</span>
            <span className="font-mono text-[9px]">&lt;/&gt;</span>
          </div>
          <div className="truncate font-mono text-[10px] text-[var(--fg)]">
            YouTube · Dance Monkey <span className="text-[var(--muted)]">· Zenko Active</span>
          </div>
          <div className="flex items-center gap-1.5 text-[var(--muted)]">
            <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[9px] text-[var(--fg)]">
              Take Over
            </span>
            {winControls === 'macos_dots' ? (
              <div className="flex items-center gap-1 pl-0.5">
                <span className="h-2.5 w-2.5 rounded-full border border-[var(--border)] bg-[var(--surface)]" />
                <span className="h-2.5 w-2.5 rounded-full border border-[var(--border)] bg-[var(--surface)]" />
                <span className="h-2.5 w-2.5 rounded-full bg-[var(--accent)]" />
              </div>
            ) : winControls === 'pill_icons' ? (
              <div className="flex items-center gap-1 text-[9px] text-[var(--fg)]">
                <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5">—</span>
                <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5">□</span>
                <span className="rounded-full border border-[var(--accent)] bg-[var(--accent)] px-1.5 text-[var(--bg)]">×</span>
              </div>
            ) : (
              <div className="flex items-center gap-1.5 pl-0.5">
                <span>—</span>
                <span>□</span>
                <span className="text-[var(--accent)]">×</span>
              </div>
            )}
          </div>
        </div>

        {/* Simulated Live Viewport with Page-Agent Targets + Animated Bibata Cursor + Floating Menu */}
        <div
          className={cn(
            'relative w-full bg-[var(--surface)]/40 p-3',
            tall ? 'h-[182px]' : 'h-[112px]',
          )}
        >
          <div className="flex flex-wrap items-center gap-2">
            <div
              className={cn(
                'inline-flex items-center gap-2 rounded-[var(--radius-xs)] border bg-[var(--bg)] px-2.5 py-1 text-[10.5px] text-[var(--fg)] transition-colors',
                step === 0 ? 'border-[var(--accent)]' : 'border-[var(--border)]',
              )}
            >
              {overlay.page_agent_hud && (
                <span className="rounded bg-[var(--accent)] px-1 py-0.5 font-mono text-[9px] font-bold text-[var(--bg)]">
                  @e5
                </span>
              )}
              <span>Search YouTube...</span>
            </div>
            <div
              className={cn(
                'inline-flex items-center gap-1.5 rounded-[var(--radius-xs)] border bg-[var(--bg)] px-2.5 py-1 text-[10.5px] text-[var(--fg)] transition-colors',
                step === 1 ? 'border-[var(--accent)]' : 'border-[var(--border)]',
              )}
            >
              {overlay.page_agent_hud && (
                <span className="rounded bg-[var(--accent)] px-1 py-0.5 font-mono text-[9px] font-bold text-[var(--bg)]">
                  @e22
                </span>
              )}
              <span>▶ Play Official Video</span>
            </div>
          </div>

          {tall && (
            <div className="mt-2.5 inline-flex items-center gap-2 rounded-md border border-[var(--border)]/70 bg-[var(--bg)]/80 px-2.5 py-1 font-mono text-[9.5px] text-[var(--muted)]">
              <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
              <span>Media[video]: PLAYING · muted=false · 0:19 / 3:56</span>
            </div>
          )}

          {overlay.cursor_enabled && (
            <div
              className="pointer-events-none absolute flex items-start gap-1 transition-all duration-500 ease-out"
              style={{ left: `${cursorPos.left}px`, top: `${cursorPos.top}px` }}
            >
              <span
                aria-hidden="true"
                className="absolute -left-1.5 -top-1.5 h-5 w-5 animate-ping rounded-full border border-[var(--accent)]/60"
              />
              <BibataCursorPreview
                preset={activeCursor}
                size={Math.max(18, Math.min(36, overlay.cursor_size_px))}
              />
              {overlay.page_agent_hud && (
                <span className="mt-3 whitespace-nowrap rounded-full border border-[var(--accent)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9px] text-[var(--fg)] shadow-sm">
                  {cursorPos.label}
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
              <span className="font-mono text-[var(--fg)]">Zenko · Live</span>
              <span className="h-2.5 w-px bg-[var(--border)]" />
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[var(--fg)]">
                Pause
              </span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[var(--fg)]">
                Page Agent
              </span>
            </div>
          )}
        </div>
      </div>
    </BrowserBeamFrame>
  )
}

export function BrowserOverlayStudio({
  overlay,
  onChange,
  beamStyles,
  beamColors,
  cursorStyles,
  menuPositions,
  chromeStyles,
  windowControlStyles,
}: {
  overlay: BrowserOverlayConfig
  onChange: (next: BrowserOverlayConfig) => void
  beamStyles: BrowserBeamStyleDescriptor[]
  beamColors: BrowserBeamColorDescriptor[]
  cursorStyles: BrowserCursorStyleDescriptor[]
  menuPositions: BrowserMenuPositionDescriptor[]
  chromeStyles?: BrowserMenuPositionDescriptor[]
  windowControlStyles?: BrowserMenuPositionDescriptor[]
}) {
  const effectiveChromeStyles =
    chromeStyles && chromeStyles.length > 0
      ? chromeStyles
      : [
          { id: 'minimal', label: 'Minimal Bar' },
          { id: 'compact', label: 'Compact Slim' },
          { id: 'stealth', label: 'Stealth Borderless' },
        ]
  const effectiveWinControls =
    windowControlStyles && windowControlStyles.length > 0
      ? windowControlStyles
      : [
          { id: 'minimal_glyphs', label: 'Minimal Glyphs' },
          { id: 'macos_dots', label: 'Monochrome Dots' },
          { id: 'pill_icons', label: 'Surface Pills' },
        ]

  return (
    <div className="flex flex-col gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-col">
          <span className="text-[12px] font-medium text-[var(--text)]">
            Zenko Browser Chrome, Border Beam / Aura &amp; Bibata Cursor
          </span>
          <span className="text-[10.5px] text-[var(--muted)]">
            Synced automatically with Theme Studio → Zenko Browser and pushed live into your browser window.
          </span>
        </div>
      </div>

      <ZenkoBrowserLivePreview overlay={overlay} cursorStyles={cursorStyles} />

      {/* Top Bar Style + Window Controls */}
      <div className="grid grid-cols-2 gap-2.5">
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Top Bar Style</span>
          <ZenkoSelect
            ariaLabel="Zenko Browser Top Bar Style"
            value={overlay.chrome_style || 'minimal'}
            onChange={(v) => onChange({ ...overlay, chrome_style: v })}
            options={effectiveChromeStyles.map((s) => ({ value: s.id, label: s.label }))}
          />
        </div>
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Window Controls</span>
          <ZenkoSelect
            ariaLabel="Zenko Browser Window Controls"
            value={overlay.window_controls || 'minimal_glyphs'}
            onChange={(v) => onChange({ ...overlay, window_controls: v })}
            options={effectiveWinControls.map((s) => ({ value: s.id, label: s.label }))}
          />
        </div>
      </div>

      {/* Border Beam / Aura Style + Color + Floating Menu Position */}
      <div className="grid grid-cols-3 gap-2.5">
        <div className="flex flex-col gap-1 text-[11px] text-[var(--muted)]">
          <span>Beam &amp; Aura Style</span>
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
            <span>Beam &amp; Aura Strength</span>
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
          <span>Border Beam / Aura active</span>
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
