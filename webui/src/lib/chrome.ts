import type {
  AgentFlowPillar,
  ArtifactDisplayStyle,
  ArtifactKindKey,
  ComponentSlots,
  SurfaceChromeOverride,
  TimestampFormat,
} from './types'
import { cn } from './utils'

const BORDER_CLASS_MAP: Record<string, string> = {
  inherit: '',
  hairline: '!border !border-solid !border-[var(--border)]',
  crisp: '!border !border-solid !border-[var(--border-strong)]',
  accent_edge: '!border !border-solid !border-[color-mix(in_srgb,var(--accent)_48%,var(--border))]',
  accent_left: '!border-y-0 !border-r-0 !border-l-2 !border-solid !border-l-[var(--accent)] !rounded-l-none',
  accent_focus:
    '!border !border-solid !border-[var(--border)] !border-t-[color-mix(in_srgb,var(--accent)_58%,var(--border))]',
  top_rule: '!border-x-0 !border-b-0 !border-t !border-solid !border-t-[var(--border)] !rounded-none',
  dashed: '!border !border-dashed !border-[var(--border-strong)]',
  none: '!border-0 !shadow-none',
}

const BG_CLASS_MAP: Record<string, string> = {
  inherit: '',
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

const RADIUS_CLASS_MAP: Record<string, string> = {
  inherit: '',
  none: '!rounded-none',
  sharp: '!rounded-[4px]',
  subtle: '!rounded-[8px]',
  rounded: '!rounded-[12px]',
  soft: '!rounded-[16px]',
  pill: '!rounded-full',
}

export function resolveBorderClass(border?: string | null): string {
  if (!border) return ''
  return BORDER_CLASS_MAP[border] || ''
}

export function resolveRadiusClass(radius?: string | null): string {
  if (!radius) return ''
  return RADIUS_CLASS_MAP[radius] || ''
}

export function resolveBgClass(bg?: string | null): string {
  if (!bg) return ''
  return BG_CLASS_MAP[bg] || ''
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
  }
}

export function hasCustomChrome(chrome: SurfaceChromeOverride | undefined): boolean {
  if (!chrome) return false
  return (
    Boolean(chrome.border && chrome.border !== 'inherit') ||
    Boolean(chrome.radius && chrome.radius !== 'inherit') ||
    Boolean(chrome.bg && chrome.bg !== 'inherit')
  )
}

export function resolveComponentChrome(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  key: string,
  options?: { padIfStyled?: string; radiusClass?: string },
): string {
  const chrome = getComponentChrome(chatSlot, key)
  const borderCls = resolveBorderClass(chrome.border)
  const radiusCls = resolveRadiusClass(chrome.radius)
  const bgCls = resolveBgClass(chrome.bg)
  if (!borderCls && !radiusCls && !bgCls) return ''
  return cn(
    radiusCls || options?.radiusClass,
    borderCls || bgCls ? options?.padIfStyled : undefined,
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
