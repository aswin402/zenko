/**
 * Centralized declarative variant-class lookup tables shared between live Chat Page
 * components and Appearance Studio previews (zero duplicated styling, strict 60/30/10
 * global theme token inheritance).
 */

export const READ_ALOUD_VARIANT_CLASS: Readonly<Record<string, string>> = {
  icon_button: '',
  pill_player:
    'rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2.5 py-0.5 text-[11.5px]',
  waveform_mini:
    'rounded-full border border-[color-mix(in_srgb,var(--accent)_34%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_8%,var(--surface))] px-2.5 py-0.5',
  minimal_label: 'border-0 bg-transparent px-1 text-[11.5px] opacity-85 hover:opacity-100',
}

export const PROMPT_ATTACH_VARIANT_CLASS: Readonly<Record<string, string>> = {
  ghost_icon: '',
  accent_soft:
    'rounded-full border border-[color-mix(in_srgb,var(--accent)_35%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_20%,transparent)]',
  soft_square:
    'rounded-chatcn-sm border border-[var(--border)] bg-[var(--surface)]/85 text-[var(--fg)]/85 hover:bg-[var(--card)]',
  outline_circle:
    'rounded-full border border-[var(--border-strong)] bg-transparent text-[var(--fg)]/85 hover:border-[var(--accent)]/60 hover:text-[var(--fg)]',
}

export const PROMPT_PERMISSION_VARIANT_CLASS: Readonly<Record<string, string>> = {
  chatcn_dropdown: '',
  compact_pill:
    'rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2.5 py-1 text-[12px]',
  outline_chip:
    'rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-transparent px-2 py-0.5 font-mono text-[11.5px]',
  accent_badge:
    'rounded-full border border-[color-mix(in_srgb,var(--accent)_40%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_11%,var(--surface))] px-2.5 py-1 text-[var(--accent)]',
  glass_chip:
    'rounded-full border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2.5 py-1 text-[12px] backdrop-blur-md hover:border-[var(--accent)]/45',
  soft_pill:
    'rounded-full border border-transparent bg-[var(--card)]/90 px-2.5 py-1 text-[12px] hover:bg-[var(--card)]',
  minimal_dot:
    'rounded-full border border-transparent bg-transparent px-2 py-0.5 text-[12px] hover:bg-[var(--card)]/55',
  icon_circle:
    'h-7 min-w-7 rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/80 px-2 hover:border-[var(--accent)]/55',
}

export const MATH_VARIANT_CLASS: Readonly<Record<string, string>> = {
  clean_block: '',
  card_framed:
    'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]/90 px-4 py-3',
  accent_rail:
    'rounded-r-[var(--radius-sm)] border-0 border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/55 pl-4 py-2.5',
  centered_paper:
    'rounded-[var(--radius-lg)] border border-[var(--border)]/70 bg-[color-mix(in_srgb,var(--surface)_78%,var(--bg))] px-6 py-5 text-center',
}

export const MERMAID_VARIANT_CLASS: Readonly<Record<string, string>> = {
  card_toolbar: '',
  clean_canvas: 'border-0! bg-transparent! shadow-none!',
  blueprint_grid:
    'rounded-[var(--radius)] border border-[var(--border)] [background-image:radial-gradient(color-mix(in_srgb,var(--border-strong)_65%,transparent)_1px,transparent_1px)] [background-size:18px_18px]',
  compact_frame:
    'rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--surface)]/80 p-1.5',
}

export const JSON_VIEWER_VARIANT_CLASS: Readonly<Record<string, string>> = {
  tree_card: '',
  compact_mono:
    'rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/90 text-[11.5px] leading-tight',
  accent_gutter:
    'rounded-r-[var(--radius)] border border-[var(--border)] border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/85',
  borderless_tree: 'border-0! bg-transparent! shadow-none! px-0!',
}

export const ANSI_OUTPUT_VARIANT_CLASS: Readonly<Record<string, string>> = {
  terminal_card: '',
  minimal_console:
    'rounded-[var(--radius-sm)] border border-[var(--border)]/65 bg-[var(--bg)]/70 shadow-none!',
  accent_header:
    'rounded-[var(--radius)] border border-[var(--border)] border-t-2 border-t-[var(--accent)] bg-[var(--card)]/90',
  framed_log:
    'rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[color-mix(in_srgb,var(--bg)_92%,var(--surface))] shadow-[inset_0_1px_0_color-mix(in_srgb,var(--fg)_6%,transparent)]',
}

export const SUBAGENT_VARIANT_CLASS: Readonly<Record<string, string>> = {
  card: '',
  compact_row:
    'rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--surface)]/60 py-1 text-[12px]',
  timeline_rail:
    'rounded-r-[var(--radius)] border-0 border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/45 pl-3',
  status_pill:
    'rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-3 py-1',
}

export const HANDOFF_VARIANT_CLASS: Readonly<Record<string, string>> = {
  card_banner: '',
  arrow_pill:
    'rounded-full border border-[color-mix(in_srgb,var(--accent)_32%,var(--border))] bg-[var(--surface)]/85 px-3 py-1',
  timeline_step:
    'rounded-r-[var(--radius-sm)] border-0 border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/50 pl-3',
  minimal_inline:
    'rounded-none border-0 border-y border-y-[var(--border)]/75 bg-transparent px-1 py-1.5 shadow-none!',
}
