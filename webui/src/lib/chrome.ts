import type { CSSProperties } from 'react'
import type {
  AgentFlowPillar,
  ArtifactDisplayStyle,
  ArtifactKindKey,
  ComponentSlots,
  SurfaceChromeOverride,
  TimestampFormat,
} from './types'
import { cn } from './utils'

const CHROME_STYLE_EL_ID = 'zenko-component-chrome-rules'

const BORDER_PRESET_SPECS: Readonly<
  Record<string, { width: string; style: string; color: string; sides?: 'left' | 'top' | 'all' }>
> = {
  none: { width: '0px', style: 'none', color: 'transparent', sides: 'all' },
  ultra_thin: { width: '0.5px', style: 'solid', color: 'var(--border)', sides: 'all' },
  hairline: { width: '1px', style: 'solid', color: 'var(--border)', sides: 'all' },
  crisp: { width: '1.5px', style: 'solid', color: 'var(--border-strong)', sides: 'all' },
  bold: { width: '2px', style: 'solid', color: 'var(--border-strong)', sides: 'all' },
  accent_edge: {
    width: '1px',
    style: 'solid',
    color: 'color-mix(in srgb, var(--accent) 52%, var(--border))',
    sides: 'all',
  },
  accent_left: { width: '2px', style: 'solid', color: 'var(--accent)', sides: 'left' },
  accent_focus: {
    width: '1px',
    style: 'solid',
    color: 'color-mix(in srgb, var(--accent) 58%, var(--border))',
    sides: 'all',
  },
  top_rule: { width: '1px', style: 'solid', color: 'var(--border)', sides: 'top' },
  dashed: { width: '1px', style: 'dashed', color: 'var(--border-strong)', sides: 'all' },
  dotted: { width: '1px', style: 'dotted', color: 'var(--border-strong)', sides: 'all' },
}

const BG_PRESET_COLORS: Readonly<Record<string, { color: string; glass?: boolean; fg?: string }>> = {
  transparent: { color: 'transparent' },
  canvas: { color: 'var(--bg)' },
  canvas_match: { color: 'var(--bg)' },
  surface: { color: 'var(--surface)' },
  surface_tint: { color: 'color-mix(in srgb, var(--surface) 72%, transparent)' },
  card: { color: 'var(--card)' },
  card_solid: { color: 'var(--card)' },
  glass: { color: 'color-mix(in srgb, var(--card) 72%, transparent)', glass: true },
  accent_tint: { color: 'color-mix(in srgb, var(--accent) 12%, var(--card))' },
  accent_wash: { color: 'color-mix(in srgb, var(--accent) 12%, var(--card))' },
  tinted: { color: 'color-mix(in srgb, var(--accent) 12%, var(--card))' },
  accent_solid: { color: 'var(--accent)', fg: 'var(--primary-fg)' },
}

const RADIUS_PRESET_PX: Readonly<Record<string, number>> = {
  none: 0,
  sharp: 4,
  subtle: 8,
  rounded: 12,
  soft: 16,
  pill: 9999,
}

export function sanitizeChromeKey(key: string): string {
  let out = ''
  for (let i = 0; i < key.length; i++) {
    const ch = key[i]
    const ok =
      (ch >= 'a' && ch <= 'z') ||
      (ch >= 'A' && ch <= 'Z') ||
      (ch >= '0' && ch <= '9') ||
      ch === '_' ||
      ch === '-'
    out += ok ? ch : '_'
  }
  return out || 'component'
}

export function sanitizeChromeColor(raw?: string | null): string | null {
  if (!raw) return null
  const trimmed = String(raw).trim()
  if (!trimmed || trimmed === 'inherit' || trimmed === 'default' || trimmed.length > 96) {
    return null
  }
  const lower = trimmed.toLowerCase()
  if (lower.includes('url(') || lower.includes('expression(') || lower.includes(';') || lower.includes('{') || lower.includes('}')) {
    return null
  }
  for (let i = 0; i < trimmed.length; i++) {
    const c = trimmed.charCodeAt(i)
    const ok =
      (c >= 48 && c <= 57) ||
      (c >= 65 && c <= 90) ||
      (c >= 97 && c <= 122) ||
      c === 35 || // #
      c === 40 || // (
      c === 41 || // )
      c === 37 || // %
      c === 44 || // ,
      c === 46 || // .
      c === 32 || // space
      c === 45 || // -
      c === 95 || // _
      c === 47 // /
    if (!ok) return null
  }
  return trimmed
}

export function getComponentChrome(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: string,
): SurfaceChromeOverride {
  const entry = chatSlot?.component_chrome?.[key]
  return {
    border: entry?.border || 'inherit',
    radius: entry?.radius || 'inherit',
    bg: entry?.bg || 'inherit',
    border_width_px: typeof entry?.border_width_px === 'number' ? entry.border_width_px : undefined,
    border_color: entry?.border_color || undefined,
    radius_px: typeof entry?.radius_px === 'number' ? entry.radius_px : undefined,
    bg_color: entry?.bg_color || undefined,
    bg_opacity: typeof entry?.bg_opacity === 'number' ? entry.bg_opacity : undefined,
  }
}

export function hasCustomChrome(chrome: SurfaceChromeOverride | undefined): boolean {
  if (!chrome) return false
  return (
    Boolean(chrome.border && chrome.border !== 'inherit') ||
    Boolean(chrome.radius && chrome.radius !== 'inherit') ||
    Boolean(chrome.bg && chrome.bg !== 'inherit') ||
    chrome.border_width_px !== undefined ||
    Boolean(sanitizeChromeColor(chrome.border_color)) ||
    chrome.radius_px !== undefined ||
    Boolean(sanitizeChromeColor(chrome.bg_color)) ||
    chrome.bg_opacity !== undefined
  )
}

const DOCKED_TOP_CHROME_KEYS: ReadonlySet<string> = new Set(['composer_drawer'])

function buildChromeDeclarations(chrome: SurfaceChromeOverride, rawKey?: string): string[] {
  const decls: string[] = []
  const dockedTop = Boolean(rawKey && DOCKED_TOP_CHROME_KEYS.has(rawKey))

  // 1. Border (supports preset, exact px width, style, and custom color)
  const borderPreset = chrome.border && chrome.border !== 'inherit' ? chrome.border : undefined
  const spec = borderPreset ? BORDER_PRESET_SPECS[borderPreset] : undefined
  const customBorderColor = sanitizeChromeColor(chrome.border_color)
  const hasWidth = typeof chrome.border_width_px === 'number' && Number.isFinite(chrome.border_width_px)

  if (borderPreset === 'none' || (hasWidth && (chrome.border_width_px as number) <= 0)) {
    decls.push('border: 0px none transparent !important')
    decls.push('box-shadow: none !important')
  } else if (spec || hasWidth || customBorderColor) {
    const w = hasWidth
      ? `${Math.max(0, Math.min(6, chrome.border_width_px as number))}px`
      : spec?.width || '1px'
    const st = spec?.style && spec.style !== 'none' ? spec.style : 'solid'
    const col = customBorderColor || spec?.color || 'var(--border)'
    if (spec?.sides === 'left') {
      decls.push('border-top: 0px none transparent !important')
      decls.push('border-right: 0px none transparent !important')
      decls.push('border-bottom: 0px none transparent !important')
      decls.push(`border-left: ${w} ${st} ${col} !important`)
    } else if (spec?.sides === 'top') {
      decls.push('border-left: 0px none transparent !important')
      decls.push('border-right: 0px none transparent !important')
      decls.push('border-bottom: 0px none transparent !important')
      decls.push(`border-top: ${w} ${st} ${col} !important`)
    } else if (dockedTop) {
      decls.push(`border-top: ${w} ${st} ${col} !important`)
      decls.push(`border-left: ${w} ${st} ${col} !important`)
      decls.push(`border-right: ${w} ${st} ${col} !important`)
      decls.push('border-bottom: 0px none transparent !important')
    } else {
      decls.push(`border: ${w} ${st} ${col} !important`)
    }
    decls.push('box-shadow: none !important')
  }

  // 2. Corner Radius (exact slider px takes priority over named preset)
  const hasRadiusPx = typeof chrome.radius_px === 'number' && Number.isFinite(chrome.radius_px)
  const radiusPreset = chrome.radius && chrome.radius !== 'inherit' ? RADIUS_PRESET_PX[chrome.radius] : undefined
  if (hasRadiusPx || radiusPreset !== undefined) {
    const rawPx = hasRadiusPx ? (chrome.radius_px as number) : (radiusPreset as number)
    if (dockedTop) {
      const topPx = rawPx >= 999 ? 24 : Math.max(0, Math.min(28, Math.round(rawPx)))
      decls.push(`border-top-left-radius: ${topPx}px !important`)
      decls.push(`border-top-right-radius: ${topPx}px !important`)
      decls.push('border-bottom-left-radius: 0px !important')
      decls.push('border-bottom-right-radius: 0px !important')
    } else {
      const cssRadius = rawPx >= 999 ? '9999px' : `${Math.max(0, Math.min(48, Math.round(rawPx)))}px`
      decls.push(`border-radius: ${cssRadius} !important`)
    }
  }

  // 3. Background (preset, transparent, custom color, and opacity slider 0..100%)
  const bgPresetKey = chrome.bg && chrome.bg !== 'inherit' ? chrome.bg : undefined
  const bgPreset = bgPresetKey ? BG_PRESET_COLORS[bgPresetKey] : undefined
  const customBgColor = sanitizeChromeColor(chrome.bg_color)
  const hasOpacity = typeof chrome.bg_opacity === 'number' && Number.isFinite(chrome.bg_opacity)

  if (bgPresetKey === 'transparent' || customBgColor === 'transparent' || (hasOpacity && (chrome.bg_opacity as number) <= 0)) {
    decls.push('background-color: transparent !important')
    decls.push('background-image: none !important')
    if (dockedTop) {
      decls.push('backdrop-filter: none !important')
      decls.push('-webkit-backdrop-filter: none !important')
    }
  } else if (bgPreset || customBgColor || hasOpacity) {
    const baseColor =
      customBgColor ||
      (bgPreset?.glass && hasOpacity ? 'var(--card)' : bgPreset?.color) ||
      (dockedTop ? 'var(--card)' : 'var(--surface)')
    const op = hasOpacity ? Math.max(0, Math.min(100, Math.round(chrome.bg_opacity as number))) : 100
    const resolvedBg =
      op < 100 ? `color-mix(in srgb, ${baseColor} ${op}%, transparent)` : baseColor
    decls.push(`background-color: ${resolvedBg} !important`)
    decls.push('background-image: none !important')
    if (bgPreset?.glass) {
      decls.push('backdrop-filter: blur(12px) !important')
      decls.push('-webkit-backdrop-filter: blur(12px) !important')
    } else if (dockedTop && bgPresetKey && bgPresetKey !== 'surface_tint') {
      decls.push('backdrop-filter: none !important')
      decls.push('-webkit-backdrop-filter: none !important')
    }
    if (bgPreset?.fg && !customBgColor) {
      decls.push(`color: ${bgPreset.fg} !important`)
    }
  }

  return decls
}

function hexNibble(code: number): number {
  if (code >= 48 && code <= 57) return code - 48
  if (code >= 65 && code <= 70) return code - 55
  if (code >= 97 && code <= 102) return code - 87
  return -1
}

function parseHexRgb(raw: string | null | undefined): [number, number, number] | null {
  if (!raw || raw[0] !== '#') return null
  const hex = raw.slice(1)
  if (hex.length === 3 || hex.length === 4) {
    const r = hexNibble(hex.charCodeAt(0))
    const g = hexNibble(hex.charCodeAt(1))
    const b = hexNibble(hex.charCodeAt(2))
    if (r < 0 || g < 0 || b < 0) return null
    return [r * 17, g * 17, b * 17]
  }
  if (hex.length === 6 || hex.length === 8) {
    const r1 = hexNibble(hex.charCodeAt(0))
    const r2 = hexNibble(hex.charCodeAt(1))
    const g1 = hexNibble(hex.charCodeAt(2))
    const g2 = hexNibble(hex.charCodeAt(3))
    const b1 = hexNibble(hex.charCodeAt(4))
    const b2 = hexNibble(hex.charCodeAt(5))
    if (r1 < 0 || r2 < 0 || g1 < 0 || g2 < 0 || b1 < 0 || b2 < 0) return null
    return [r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2]
  }
  return null
}

function classifyNeutralTone(raw: string | null | undefined): 'dark_neutral' | 'light_neutral' | 'chromatic' | null {
  const rgb = parseHexRgb(raw)
  if (!rgb) return null
  const [r, g, b] = rgb
  const spread = Math.max(r, g, b) - Math.min(r, g, b)
  const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255
  if (spread <= 28 && lum < 0.24) return 'dark_neutral'
  if (spread <= 28 && lum > 0.76) return 'light_neutral'
  return 'chromatic'
}

function buildModeAdaptiveOverrides(chrome: SurfaceChromeOverride): { light: string[]; dark: string[] } {
  const light: string[] = []
  const dark: string[] = []

  const customBgColor = sanitizeChromeColor(chrome.bg_color)
  const hasOpacity = typeof chrome.bg_opacity === 'number' && Number.isFinite(chrome.bg_opacity)
  const op = hasOpacity ? Math.max(0, Math.min(100, Math.round(chrome.bg_opacity as number))) : 100
  const bgTone = classifyNeutralTone(customBgColor)

  if (bgTone === 'dark_neutral' && op > 0) {
    const lightBg = op < 100 ? `color-mix(in srgb, var(--surface) ${op}%, transparent)` : 'var(--surface)'
    light.push(`background-color: ${lightBg} !important`)
    light.push('color: var(--fg) !important')
  } else if (bgTone === 'light_neutral' && op > 0) {
    const darkBg = op < 100 ? `color-mix(in srgb, var(--surface) ${op}%, transparent)` : 'var(--surface)'
    dark.push(`background-color: ${darkBg} !important`)
    dark.push('color: var(--fg) !important')
  }

  const customBorderColor = sanitizeChromeColor(chrome.border_color)
  const borderTone = classifyNeutralTone(customBorderColor)
  if (borderTone === 'dark_neutral') {
    light.push('border-color: var(--border) !important')
  } else if (borderTone === 'light_neutral') {
    dark.push('border-color: var(--border) !important')
  }

  return { light, dark }
}

export function buildComponentChromeCss(
  map: Record<string, SurfaceChromeOverride> | undefined,
): string {
  if (!map) return ''
  const rules: string[] = []
  for (const [rawKey, entry] of Object.entries(map)) {
    if (!entry || !hasCustomChrome(entry)) continue
    const decls = buildChromeDeclarations(entry, rawKey)
    if (decls.length === 0) continue
    const cls = `zchrome-${sanitizeChromeKey(rawKey)}`
    rules.push(`.${cls} { ${decls.join('; ')}; }`)
    // Automatically keep dark-neutral / light-neutral custom fills legible when user toggles Light ↔ Dark mode
    const adaptive = buildModeAdaptiveOverrides(entry)
    if (adaptive.light.length > 0) {
      rules.push(`:root[data-mode="light"] .${cls} { ${adaptive.light.join('; ')}; }`)
    }
    if (adaptive.dark.length > 0) {
      rules.push(`:root[data-mode="dark"] .${cls} { ${adaptive.dark.join('; ')}; }`)
    }
  }
  return rules.join('\n')
}

export function syncComponentChromeStyleTag(
  map: Record<string, SurfaceChromeOverride> | undefined,
): void {
  if (typeof document === 'undefined') return
  const css = buildComponentChromeCss(map)
  let el = document.getElementById(CHROME_STYLE_EL_ID) as HTMLStyleElement | null
  if (!css) {
    if (el) el.textContent = ''
    return
  }
  if (!el) {
    el = document.createElement('style')
    el.id = CHROME_STYLE_EL_ID
    document.head.appendChild(el)
  }
  if (el.textContent !== css) {
    el.textContent = css
  }
}

export function resolveComponentChromeStyle(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: string,
): CSSProperties | undefined {
  const chrome = getComponentChrome(chatSlot, key)
  if (!hasCustomChrome(chrome)) return undefined
  const style: CSSProperties = {}
  const borderPreset = chrome.border && chrome.border !== 'inherit' ? chrome.border : undefined
  const spec = borderPreset ? BORDER_PRESET_SPECS[borderPreset] : undefined
  const isLightMode =
    typeof document !== 'undefined' && document.documentElement.dataset.mode === 'light'
  const rawCustomBorderColor = sanitizeChromeColor(chrome.border_color)
  const borderTone = classifyNeutralTone(rawCustomBorderColor)
  const customBorderColor =
    (isLightMode && borderTone === 'dark_neutral') || (!isLightMode && borderTone === 'light_neutral')
      ? 'var(--border)'
      : rawCustomBorderColor
  const hasWidth = typeof chrome.border_width_px === 'number' && Number.isFinite(chrome.border_width_px)
  if (borderPreset === 'none' || (hasWidth && (chrome.border_width_px as number) <= 0)) {
    style.border = '0px none transparent'
    style.boxShadow = 'none'
  } else if (spec || hasWidth || customBorderColor) {
    const w = hasWidth
      ? `${Math.max(0, Math.min(6, chrome.border_width_px as number))}px`
      : spec?.width || '1px'
    const st = spec?.style && spec.style !== 'none' ? spec.style : 'solid'
    const col = customBorderColor || spec?.color || 'var(--border)'
    style.border = `${w} ${st} ${col}`
    style.boxShadow = 'none'
  }
  const hasRadiusPx = typeof chrome.radius_px === 'number' && Number.isFinite(chrome.radius_px)
  const radiusPreset = chrome.radius && chrome.radius !== 'inherit' ? RADIUS_PRESET_PX[chrome.radius] : undefined
  if (hasRadiusPx) {
    const px = chrome.radius_px as number
    style.borderRadius = px >= 999 ? '9999px' : `${Math.max(0, Math.min(48, Math.round(px)))}px`
  } else if (radiusPreset !== undefined) {
    style.borderRadius = `${radiusPreset}px`
  }
  const bgPresetKey = chrome.bg && chrome.bg !== 'inherit' ? chrome.bg : undefined
  const bgPreset = bgPresetKey ? BG_PRESET_COLORS[bgPresetKey] : undefined
  const rawCustomBgColor = sanitizeChromeColor(chrome.bg_color)
  const bgTone = classifyNeutralTone(rawCustomBgColor)
  const customBgColor =
    (isLightMode && bgTone === 'dark_neutral') || (!isLightMode && bgTone === 'light_neutral')
      ? 'var(--surface)'
      : rawCustomBgColor
  const hasOpacity = typeof chrome.bg_opacity === 'number' && Number.isFinite(chrome.bg_opacity)
  if (bgPresetKey === 'transparent' || customBgColor === 'transparent' || (hasOpacity && (chrome.bg_opacity as number) <= 0)) {
    style.backgroundColor = 'transparent'
    style.backgroundImage = 'none'
  } else if (bgPreset || customBgColor || hasOpacity) {
    const baseColor = customBgColor || bgPreset?.color || 'var(--surface)'
    const op = hasOpacity ? Math.max(0, Math.min(100, Math.round(chrome.bg_opacity as number))) : 100
    style.backgroundColor =
      op < 100 ? `color-mix(in srgb, ${baseColor} ${op}%, transparent)` : baseColor
    style.backgroundImage = 'none'
  }
  return style
}

export function resolveBorderClass(border?: string | null): string {
  if (!border || border === 'inherit') return ''
  const MAP: Record<string, string> = {
    hairline: '!border !border-solid !border-[var(--border)]',
    crisp: '!border-[1.5px] !border-solid !border-[var(--border-strong)]',
    bold: '!border-2 !border-solid !border-[var(--border-strong)]',
    accent_edge: '!border !border-solid !border-[color-mix(in_srgb,var(--accent)_48%,var(--border))]',
    accent_left: '!border-y-0 !border-r-0 !border-l-2 !border-solid !border-l-[var(--accent)] !rounded-l-none',
    accent_focus:
      '!border !border-solid !border-[var(--border)] !border-t-[color-mix(in_srgb,var(--accent)_58%,var(--border))]',
    top_rule: '!border-x-0 !border-b-0 !border-t !border-solid !border-t-[var(--border)] !rounded-none',
    dashed: '!border !border-dashed !border-[var(--border-strong)]',
    dotted: '!border !border-dotted !border-[var(--border-strong)]',
    none: '!border-0 !shadow-none',
  }
  return MAP[border] || ''
}

export function resolveRadiusClass(radius?: string | null): string {
  if (!radius || radius === 'inherit') return ''
  const MAP: Record<string, string> = {
    none: '!rounded-none',
    sharp: '!rounded-[4px]',
    subtle: '!rounded-[8px]',
    rounded: '!rounded-[12px]',
    soft: '!rounded-[16px]',
    pill: '!rounded-full',
  }
  return MAP[radius] || ''
}

export function resolveBgClass(bg?: string | null): string {
  if (!bg || bg === 'inherit') return ''
  const MAP: Record<string, string> = {
    transparent: '!bg-transparent',
    canvas: '!bg-[var(--bg)]',
    canvas_match: '!bg-[var(--bg)]',
    surface: '!bg-[var(--surface)]',
    surface_tint: '!bg-[color-mix(in_srgb,var(--surface)_72%,transparent)]',
    card: '!bg-[var(--card)]',
    card_solid: '!bg-[var(--card)]',
    glass: '!bg-[color-mix(in_srgb,var(--card)_72%,transparent)] backdrop-blur-md',
    accent_tint: '!bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))]',
    accent_wash: '!bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))]',
    tinted: '!bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))]',
    accent_solid: '!bg-[var(--accent)] !text-[var(--primary-fg)]',
  }
  return MAP[bg] || ''
}

export function resolveComponentChrome(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: string,
  options?: { padIfStyled?: string; radiusClass?: string },
): string {
  const chrome = getComponentChrome(chatSlot, key)
  if (!hasCustomChrome(chrome)) return ''
  const scopedCls = `zchrome-${sanitizeChromeKey(key)}`
  // Top-docked shells (e.g. ComposerActionDrawer) rely solely on their scoped CSS rule
  // so top-only borders, top-only corner radii, and flush bottom seams never collide with
  // all-sides Tailwind !border / !rounded-* utilities.
  if (DOCKED_TOP_CHROME_KEYS.has(key)) {
    return scopedCls
  }
  const borderCls = resolveBorderClass(chrome.border)
  const radiusCls = chrome.radius_px !== undefined ? '' : resolveRadiusClass(chrome.radius)
  const bgCls =
    chrome.bg_color || chrome.bg_opacity !== undefined ? '' : resolveBgClass(chrome.bg)
  const hasVisualBox =
    Boolean(borderCls && chrome.border !== 'none') ||
    (chrome.border_width_px !== undefined && chrome.border_width_px > 0) ||
    Boolean(sanitizeChromeColor(chrome.border_color)) ||
    Boolean(bgCls && chrome.bg !== 'transparent') ||
    Boolean(sanitizeChromeColor(chrome.bg_color)) ||
    (chrome.bg_opacity !== undefined && chrome.bg_opacity > 0)

  return cn(
    scopedCls,
    radiusCls || options?.radiusClass,
    hasVisualBox ? options?.padIfStyled : undefined,
    borderCls,
    bgCls,
  )
}

export function resolveArtifactDisplayStyle(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: ArtifactKindKey,
): ArtifactDisplayStyle {
  const explicit = chatSlot?.artifact_styles?.[key]
  if (explicit === 'rich' || explicit === 'compact' || explicit === 'raw' || explicit === 'hidden') {
    return explicit
  }
  const legacy = chatSlot?.rich_blocks_style
  if (legacy === 'raw_code') return 'raw'
  if (legacy === 'compact_cards') return 'compact'
  return 'rich'
}

export const PILLAR_FLOW_MODES: Record<AgentFlowPillar, readonly string[]> = {
  chain: [
    'interleaved_chain',
    'tui_stream',
    'step_cards',
    'uistacks_agent_thread',
    'compact_rail',
    'live_summary_bar',
    'chatcn_trace_group',
  ],
  parallel_cards: ['split_two_cards', 'grouped_legacy'],
  unified_thinking: ['unified_thinking'],
}

export const PILLAR_DEFAULT_MODE: Record<
  AgentFlowPillar,
  NonNullable<ComponentSlots['chat_page']['execution_flow_mode']>
> = {
  chain: 'interleaved_chain',
  parallel_cards: 'split_two_cards',
  unified_thinking: 'unified_thinking',
}

export function derivePillarFromFlowMode(mode?: string | null): AgentFlowPillar {
  if (mode === 'unified_thinking') return 'unified_thinking'
  if (mode === 'split_two_cards' || mode === 'grouped_legacy') return 'parallel_cards'
  return 'chain'
}

export function deriveAgentFlowPillar(
  chatSlot: ComponentSlots['chat_page'] | undefined,
): AgentFlowPillar {
  if (chatSlot?.execution_flow_mode === 'unified_thinking') return 'unified_thinking'
  if (chatSlot?.agent_flow_pillar === 'unified_thinking') return 'unified_thinking'
  if (
    chatSlot?.execution_flow_mode === 'split_two_cards' ||
    chatSlot?.execution_flow_mode === 'grouped_legacy'
  ) {
    return 'parallel_cards'
  }
  if (chatSlot?.agent_flow_pillar === 'parallel_cards') return 'parallel_cards'
  return 'chain'
}

export function formatTurnTimestamp(
  iso: string | undefined | null,
  format: TimestampFormat = 'time_12h',
): string {
  if (!iso) return ''
  const date = new Date(iso)
  if (Number.isNaN(date.getTime())) return ''

  if (format === 'relative') {
    const diffSec = Math.max(0, Math.floor((Date.now() - date.getTime()) / 1000))
    if (diffSec < 45) return 'just now'
    if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`
    if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`
    return `${Math.floor(diffSec / 86400)}d ago`
  }

  if (format === 'time_24h') {
    return date.toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
      hour12: false,
    })
  }

  return date.toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
    hour12: true,
  })
}
