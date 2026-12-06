import { memo, type ReactNode } from 'react'
import { ArrowUp, CornerDownLeft, Send, Sparkles } from 'lucide-react'
import { resolveMonoFontStack, resolveUiFontStack } from '@/lib/fonts'
import type { UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { ZenkoIcon } from '@/components/beui/ZenkoIcon'
import { Loader, type LoaderVariant } from '@/components/motion/loader'
import { BibataCursorPreview, FALLBACK_BIBATA_PRESETS } from '@/components/views/BrowserOverlayStudio'

type ThumbRenderer = (value: string, ui: UiCustomization) => ReactNode

function MiniFrame({
  children,
  className,
  chatBg,
}: {
  children: ReactNode
  className?: string
  chatBg?: string
}) {
  return (
    <div
      data-chat-bg={chatBg}
      className={cn(
        'relative flex h-[48px] w-full items-center justify-center overflow-hidden rounded-lg border border-[var(--border)]/75 bg-[var(--bg)]/90 px-2.5 py-1.5',
        chatBg && 'zenko-chat-bg',
        className,
      )}
    >
      {children}
    </div>
  )
}

const BORDER_THUMB_CLASS: Record<string, string> = {
  inherit: 'border border-[var(--border)]/80 bg-[var(--card)]/70',
  hairline: 'border border-[var(--border)] bg-[var(--card)]/75',
  subtle: 'border border-[var(--border)]/45 bg-[var(--card)]/65',
  normal: 'border border-[var(--border)] bg-[var(--card)]/75',
  strong: 'border border-[var(--border-strong)] bg-[var(--card)]/85',
  crisp: 'border border-[var(--border-strong)] bg-[var(--card)]/85',
  accent_left: 'border border-[var(--border)]/50 border-l-[3px] border-l-[var(--accent)] bg-[var(--card)]/75',
  accent_rail: 'border-y-0 border-r-0 border-l-[3px] border-l-[var(--accent)] rounded-none bg-[var(--surface)]/75',
  accent_top: 'border border-[var(--border)]/50 border-t-[2.5px] border-t-[var(--accent)] bg-[var(--card)]/75',
  accent_focus: 'border border-[var(--accent)] ring-2 ring-[var(--accent)]/25 bg-[var(--card)]/80',
  dashed: 'border border-dashed border-[var(--border-strong)] bg-[var(--card)]/60',
  double_edge: 'border-x-0 border-y border-[var(--border-strong)] rounded-none bg-[var(--surface)]/70',
  none: 'border border-transparent bg-[var(--surface)]/75',
  borderless: 'border border-transparent bg-[var(--surface)]/75',
  minimal: 'border-x-0 border-y border-[var(--border)]/80 bg-[var(--surface)]/65',
  bordered: 'border border-[var(--border-strong)] bg-[var(--card)]',
}

const BG_THUMB_STYLE: Record<string, string> = {
  inherit: 'bg-[var(--surface)] border border-[var(--border)]/70',
  card: 'bg-[var(--card)] border border-[var(--border)]/80',
  card_solid: 'bg-[var(--card)] border border-[var(--border)]/85',
  surface: 'bg-[var(--surface)] border border-[var(--border)]/75',
  surface_solid: 'bg-[var(--surface)] border border-[var(--border)]/85',
  surface_tint: 'bg-[color-mix(in_srgb,var(--surface)_72%,transparent)] border border-[var(--border)]/60',
  surface_blur: 'bg-[color-mix(in_srgb,var(--surface)_68%,transparent)] backdrop-blur-sm border border-[var(--border)]/70',
  canvas: 'bg-[var(--bg)] border border-[var(--border)]/70',
  canvas_match: 'bg-[var(--bg)] border border-[var(--border)]/70',
  elevated: 'bg-[color-mix(in_srgb,var(--fg)_5%,var(--card))] shadow-[0_6px_14px_rgba(0,0,0,0.34)] border border-[var(--border)]/50',
  tinted: 'bg-[color-mix(in_srgb,var(--accent)_11%,var(--surface))] border border-[var(--accent)]/35',
  accent_tint: 'bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] border border-[var(--accent)]/40',
  accent_wash: 'bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))] border border-[var(--accent)]/30',
  glass: 'bg-[color-mix(in_srgb,var(--card)_58%,transparent)] backdrop-blur-md border border-[var(--border-strong)]/60',
  transparent: 'bg-transparent border border-dashed border-[var(--border)]/70',
}

const RADIUS_THUMB_CLASS: Record<string, string> = {
  inherit: 'rounded-[var(--radius-sm)]',
  sharp: 'rounded-[2px]',
  square: 'rounded-[2px]',
  rounded: 'rounded-[8px]',
  soft: 'rounded-[14px]',
  pill: 'rounded-full',
  circle: 'rounded-full !w-7 !h-7',
}

const EXECUTION_FLOW_THUMBS: Record<string, () => ReactNode> = {
  interleaved_chain: () => (
    <div className="flex w-full items-center gap-2">
      <div className="flex flex-col items-center gap-1">
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
        <span className="h-3.5 w-px bg-[var(--border-strong)]" />
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--fg)]/70" />
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div className="flex items-center gap-1.5">
          <span className="h-1.5 w-10 rounded-full bg-[var(--accent)]/70" />
          <span className="h-1.5 w-8 rounded-full bg-[var(--border-strong)]" />
        </div>
        <div className="flex items-center gap-1">
          <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1 py-px font-mono text-[8px] text-[var(--muted)]">
            read_file
          </span>
          <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1 py-px font-mono text-[8px] text-[var(--accent)]">
            ✓ 6 steps
          </span>
        </div>
      </div>
    </div>
  ),
  split_two_cards: () => (
    <div className="grid w-full grid-cols-2 gap-1.5">
      <div className="flex flex-col gap-1 rounded border border-[var(--border)] bg-[var(--card)] p-1.5">
        <div className="flex items-center gap-1">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
          <span className="font-mono text-[7.5px] uppercase text-[var(--fg)]/85">Think</span>
        </div>
        <span className="h-1 w-full rounded-full bg-[var(--muted)]/40" />
        <span className="h-1 w-3/4 rounded-full bg-[var(--muted)]/30" />
      </div>
      <div className="flex flex-col gap-1 rounded border border-[var(--border)] bg-[var(--card)] p-1.5">
        <div className="flex items-center gap-1">
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
          <span className="font-mono text-[7.5px] uppercase text-[var(--fg)]/85">Tools</span>
        </div>
        <span className="h-1 w-full rounded-full bg-[var(--accent)]/45" />
        <span className="h-1 w-2/3 rounded-full bg-[var(--muted)]/35" />
      </div>
    </div>
  ),
  live_summary_bar: () => (
    <div className="flex w-full items-center justify-between rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5">
      <span className="inline-flex items-center gap-1.5">
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
        <span className="font-mono text-[8.5px] text-[var(--fg)]/85">Completed 4 steps</span>
      </span>
      <span className="font-mono text-[8px] text-[var(--muted)]">Show ▾</span>
    </div>
  ),
  tui_stream: () => (
    <div className="flex w-full flex-col gap-0.5 font-mono text-[8px] leading-tight text-[var(--muted)]">
      <div>
        <span>├─ </span>
        <span className="text-[var(--accent)]">◈</span> thought (1.4s)
      </div>
      <div>
        <span>├─ </span>
        <span className="text-[var(--accent)]">✓</span> shell cargo test
      </div>
      <div>
        <span>└─ </span>
        <span className="text-[var(--fg)]/85">› ready</span>
      </div>
    </div>
  ),
  step_cards: () => (
    <div className="flex w-full flex-col gap-1">
      <div className="flex items-center gap-1.5 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-1">
        <span className="rounded bg-[var(--accent)]/18 px-1 font-mono text-[7.5px] font-semibold text-[var(--accent)]">
          01
        </span>
        <span className="h-1.5 flex-1 rounded-full bg-[var(--muted)]/45" />
      </div>
      <div className="flex items-center gap-1.5 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-1">
        <span className="rounded bg-[var(--accent)]/18 px-1 font-mono text-[7.5px] font-semibold text-[var(--accent)]">
          02
        </span>
        <span className="h-1.5 w-2/3 rounded-full bg-[var(--muted)]/40" />
      </div>
    </div>
  ),
  uistacks_agent_thread: () => (
    <div className="flex w-full items-center gap-2">
      <div className="flex flex-col items-center">
        <span className="grid size-3.5 place-items-center rounded-full border border-[var(--accent)]/60 bg-[var(--surface)] text-[7px] text-[var(--accent)]">
          1
        </span>
        <span className="h-2.5 w-px bg-[var(--border-strong)]" />
        <span className="grid size-3.5 place-items-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[7px] text-[var(--muted)]">
          2
        </span>
      </div>
      <div className="flex flex-1 flex-col gap-2">
        <span className="h-1.5 w-4/5 rounded-full bg-[var(--fg)]/60" />
        <span className="h-1.5 w-3/5 rounded-full bg-[var(--muted)]/45" />
      </div>
    </div>
  ),
  compact_rail: () => (
    <div className="flex w-full flex-col gap-1 border-l border-[var(--border-strong)] pl-2">
      <div className="flex items-center justify-between">
        <span className="h-1.5 w-14 rounded-full bg-[var(--fg)]/65" />
        <span className="font-mono text-[7.5px] text-[var(--muted)]">▾</span>
      </div>
      <div className="flex items-center justify-between">
        <span className="h-1.5 w-16 rounded-full bg-[var(--accent)]/65" />
        <span className="font-mono text-[7.5px] text-[var(--muted)]">▾</span>
      </div>
    </div>
  ),
  chatcn_trace_group: () => (
    <div className="flex w-full flex-col gap-1 rounded border border-[var(--border)] bg-[var(--surface)] p-1.5">
      <div className="flex items-center justify-between">
        <span className="font-mono text-[7.5px] font-semibold text-[var(--fg)]/85">Trace Group</span>
        <span className="rounded-full bg-[var(--accent)]/15 px-1 font-mono text-[7px] text-[var(--accent)]">
          3
        </span>
      </div>
      <div className="flex gap-1">
        <span className="h-1.5 flex-1 rounded bg-[var(--card)]" />
        <span className="h-1.5 flex-1 rounded bg-[var(--card)]" />
      </div>
    </div>
  ),
  grouped_legacy: () => (
    <div className="flex w-full flex-col gap-1">
      <div className="h-3 w-full rounded bg-[var(--surface)] px-1.5 font-mono text-[7.5px] leading-3 text-[var(--muted)]">
        Thinking...
      </div>
      <div className="h-3 w-4/5 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 font-mono text-[7.5px] leading-3 text-[var(--fg)]/75">
        Tools (3)
      </div>
    </div>
  ),
}

const RENDERERS: Record<string, ThumbRenderer> = {
  'components.chat_page.execution_flow_mode': (val) => (
    <MiniFrame>{(EXECUTION_FLOW_THUMBS[val] || EXECUTION_FLOW_THUMBS.interleaved_chain)()}</MiniFrame>
  ),

  'components.chat_page.split_cards_layout': (val) => (
    <MiniFrame>
      {val === 'side_by_side' ? (
        <div className="grid w-full grid-cols-2 gap-1.5">
          <div className="h-7 rounded border border-[var(--border)] bg-[var(--card)] p-1">
            <span className="block h-1 w-6 rounded-full bg-[var(--accent)]" />
          </div>
          <div className="h-7 rounded border border-[var(--border)] bg-[var(--card)] p-1">
            <span className="block h-1 w-6 rounded-full bg-[var(--fg)]/60" />
          </div>
        </div>
      ) : (
        <div className="flex w-full flex-col gap-1">
          <div className="h-3.5 w-full rounded border border-[var(--border)] bg-[var(--card)] px-1.5 flex items-center">
            <span className="h-1 w-8 rounded-full bg-[var(--accent)]" />
          </div>
          <div className="h-3.5 w-full rounded border border-[var(--border)] bg-[var(--card)] px-1.5 flex items-center">
            <span className="h-1 w-10 rounded-full bg-[var(--fg)]/55" />
          </div>
        </div>
      )}
    </MiniFrame>
  ),

  'layout.chat_layout': (val) => (
    <MiniFrame>
      <div className="flex w-full flex-col gap-1.5">
        <div className={cn('flex', val === 'uistacks_ai_column' ? 'justify-start' : 'justify-end')}>
          <span
            className={cn(
              'h-2.5 rounded-md border border-[var(--border)] bg-[var(--card)]',
              val === 'uistacks_ai_column' ? 'w-3/4' : 'w-1/2',
            )}
          />
        </div>
        <div
          className={cn(
            'flex flex-col gap-1',
            (val === 'bubble_split' || val === 'uistacks_ai_column' || val === 'chatcn_conversation') &&
              'rounded border border-[var(--border)]/80 bg-[var(--surface)] p-1',
            val === 'terminal_stream' && 'border-l-2 border-l-[var(--accent)] pl-1.5',
          )}
        >
          <span className="h-1.5 w-4/5 rounded-full bg-[var(--fg)]/65" />
          <span className="h-1 w-3/5 rounded-full bg-[var(--muted)]/45" />
        </div>
      </div>
    </MiniFrame>
  ),

  'components.chat_page.welcome_layout': (val) => (
    <MiniFrame>
      {val === 'centered_composer' ? (
        <div className="flex w-full flex-col items-center gap-1">
          <span className="h-2.5 w-2.5 rounded-md bg-[var(--accent)]" />
          <span className="h-1 w-12 rounded-full bg-[var(--fg)]/75" />
          <span className="h-3.5 w-4/5 rounded-md border border-[var(--accent)]/50 bg-[var(--card)]" />
        </div>
      ) : val === 'top_hero' ? (
        <div className="flex w-full flex-col items-center gap-1">
          <span className="h-3 w-3 rounded-full bg-[var(--accent)]" />
          <span className="h-1 w-14 rounded-full bg-[var(--fg)]/75" />
          <div className="grid w-full grid-cols-3 gap-1">
            <span className="h-2.5 rounded border border-[var(--border)] bg-[var(--card)]" />
            <span className="h-2.5 rounded border border-[var(--border)] bg-[var(--card)]" />
            <span className="h-2.5 rounded border border-[var(--border)] bg-[var(--card)]" />
          </div>
        </div>
      ) : val === 'compact_greeting' ? (
        <div className="flex w-full flex-col items-center gap-1">
          <div className="flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-full bg-[var(--accent)]" />
            <span className="h-1.5 w-14 rounded-full bg-[var(--fg)]/75" />
          </div>
          <div className="flex gap-1">
            <span className="h-2 w-7 rounded-full border border-[var(--border)] bg-[var(--card)]" />
            <span className="h-2 w-7 rounded-full border border-[var(--border)] bg-[var(--card)]" />
          </div>
        </div>
      ) : (
        <div className="font-mono text-[8.5px] text-[var(--muted)]/70">minimal blank</div>
      )}
    </MiniFrame>
  ),

  'components.chat_page.welcome_starter_style': (val) => (
    <MiniFrame>
      {val === 'minimal_chips' ? (
        <div className="flex flex-wrap justify-center gap-1">
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[8px] text-[var(--fg)]/80">
            Map
          </span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[8px] text-[var(--fg)]/80">
            Memory
          </span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[8px] text-[var(--fg)]/80">
            TODOs
          </span>
        </div>
      ) : val === 'hairline_cards' ? (
        <div className="grid w-full grid-cols-3 gap-1">
          {[0, 1, 2].map((i) => (
            <div key={i} className="flex h-7 flex-col justify-between rounded border border-[var(--border)] bg-[var(--card)] p-1">
              <span className="h-1.5 w-1.5 rounded bg-[var(--accent)]/70" />
              <span className="h-1 w-full rounded-full bg-[var(--muted)]/55" />
            </div>
          ))}
        </div>
      ) : val === 'prompt_list' ? (
        <div className="flex w-full flex-col divide-y divide-[var(--border)]/60 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5">
          <span className="py-0.5 font-mono text-[7.5px] text-[var(--fg)]/80">→ Map workspace</span>
          <span className="py-0.5 font-mono text-[7.5px] text-[var(--muted)]">→ Scan TODOs</span>
        </div>
      ) : (
        <span className="font-mono text-[8.5px] text-[var(--muted)]/60">hidden</span>
      )}
    </MiniFrame>
  ),

  'components.chat_page.chat_header_style': (val) => (
    <MiniFrame className="items-start pt-2">
      {val === 'hidden' ? (
        <span className="my-auto font-mono text-[8.5px] text-[var(--muted)]/65">no header bar</span>
      ) : val === 'floating_pill' ? (
        <div className="flex w-4/5 items-center justify-between rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 shadow-sm">
          <span className="h-1.5 w-12 rounded-full bg-[var(--fg)]/75" />
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
        </div>
      ) : (
        <div className="flex w-full items-center justify-between border-b border-[var(--border)] bg-[var(--surface)]/80 px-2 py-1">
          <span className="h-1.5 w-14 rounded-full bg-[var(--fg)]/75" />
          <div className="flex gap-1">
            <span className="h-2 w-2 rounded-sm bg-[var(--border-strong)]" />
            <span className="h-2 w-2 rounded-sm bg-[var(--accent)]/75" />
          </div>
        </div>
      )}
    </MiniFrame>
  ),

  'components.chat_page.content_width': (val) => {
    const pct = val === 'narrow' ? 'w-2/5' : val === 'balanced' ? 'w-3/5' : val === 'wide' ? 'w-4/5' : 'w-full'
    return (
      <MiniFrame>
        <div className={cn('flex h-7 flex-col justify-center gap-1 rounded border border-[var(--accent)]/40 bg-[var(--card)] px-1.5', pct)}>
          <span className="h-1 w-full rounded-full bg-[var(--fg)]/65" />
          <span className="h-1 w-2/3 rounded-full bg-[var(--muted)]/45" />
        </div>
      </MiniFrame>
    )
  },

  'components.chat_page.turn_spacing': (val) => {
    const gap = val === 'compact' ? 'gap-0.5' : val === 'airy' ? 'gap-2.5' : 'gap-1.5'
    return (
      <MiniFrame>
        <div className={cn('flex w-full flex-col', gap)}>
          <span className="h-1.5 w-3/4 rounded-full bg-[var(--fg)]/65" />
          <span className="h-1.5 w-1/2 self-end rounded-full bg-[var(--accent)]/70" />
          <span className="h-1.5 w-4/5 rounded-full bg-[var(--muted)]/55" />
        </div>
      </MiniFrame>
    )
  },

  'components.chat_page.prose_density': (val) => (
    <MiniFrame>
      <div className={cn('flex w-full flex-col', val === 'compact' ? 'gap-0.5' : val === 'editorial' ? 'gap-2' : 'gap-1')}>
        <span className="h-1 w-full rounded-full bg-[var(--fg)]/70" />
        <span className="h-1 w-11/12 rounded-full bg-[var(--fg)]/55" />
        <span className="h-1 w-3/4 rounded-full bg-[var(--muted)]/50" />
      </div>
    </MiniFrame>
  ),

  'components.chat_page.background': (val) => (
    <MiniFrame chatBg={val}>
      <span className="rounded bg-[var(--bg)]/80 px-1.5 py-0.5 font-mono text-[8px] text-[var(--muted)]">
        {val.replace(/_/g, ' ')}
      </span>
    </MiniFrame>
  ),

  'surface.bg_pattern': (val) => {
    const map: Record<string, string> = {
      clean: 'clean',
      dot_grid: 'dot_grid',
      tech_grid: 'fine_grid',
      ambient_glow: 'top_glow',
    }
    return (
      <MiniFrame chatBg={map[val] || 'clean'}>
        <span className="rounded bg-[var(--bg)]/80 px-1.5 py-0.5 font-mono text-[8px] text-[var(--muted)]">
          {val.replace(/_/g, ' ')}
        </span>
      </MiniFrame>
    )
  },

  'components.chat_page.user_bubble': (val) => (
    <MiniFrame>
      <span
        className={cn(
          'px-2.5 py-1 text-[9.5px] font-medium',
          val === 'solid_accent'
            ? 'rounded-lg bg-[var(--accent)] text-[var(--primary-fg)]'
            : val === 'accent_tint'
              ? 'rounded-lg border border-[var(--accent)]/40 bg-[var(--accent)]/12 text-[var(--fg)]'
              : val === 'pill'
                ? 'rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]'
                : val === 'minimal_border'
                  ? 'rounded-lg border border-[var(--border)] bg-transparent text-[var(--fg)]'
                  : val === 'borderless_minimal'
                    ? 'bg-transparent text-[var(--fg)]'
                    : val === 'background_only'
                      ? 'rounded-lg bg-[var(--card)] text-[var(--fg)]'
                      : 'rounded-lg border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]',
        )}
      >
        Audit workspace
      </span>
    </MiniFrame>
  ),

  'components.chat_page.model_badge_style': (val) => (
    <MiniFrame>
      {val === 'hidden' ? (
        <span className="font-mono text-[8.5px] text-[var(--muted)]/60">hidden</span>
      ) : (
        <span
          className={cn(
            'font-mono text-[9px]',
            val === 'bordered_chip' && 'rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 text-[var(--muted)]',
            val === 'border_only' && 'rounded border border-[var(--border)] bg-transparent px-1.5 py-0.5 text-[var(--muted)]',
            val === 'soft_fill' && 'rounded bg-[var(--card)] px-1.5 py-0.5 text-[var(--muted)]',
            val === 'accent_tint' && 'rounded border border-[var(--accent)]/40 bg-[var(--accent)]/12 px-1.5 py-0.5 text-[var(--accent)]',
            val === 'minimal_text' && 'text-[var(--muted)]',
          )}
        >
          claude-sonnet
        </span>
      )}
    </MiniFrame>
  ),

  'components.chat_page.chain_connector_style': (val) => (
    <MiniFrame>
      {val === 'tree_ascii' ? (
        <span className="font-mono text-[9px] text-[var(--muted)]">├─ ◈ └─ ✓</span>
      ) : val === 'step_nodes' ? (
        <div className="flex items-center gap-1.5 font-mono text-[8.5px] text-[var(--accent)]">
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-1">01</span>
          <span className="h-px w-3 bg-[var(--border-strong)]" />
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-1">02</span>
        </div>
      ) : val === 'dotted_rail' ? (
        <div className="flex flex-col gap-1 border-l-2 border-dotted border-[var(--accent)]/70 pl-2">
          <span className="h-1 w-14 rounded-full bg-[var(--fg)]/60" />
          <span className="h-1 w-10 rounded-full bg-[var(--muted)]/50" />
        </div>
      ) : val === 'solid_rail' ? (
        <div className="flex flex-col gap-1 border-l-2 border-[var(--accent)]/70 pl-2">
          <span className="h-1 w-14 rounded-full bg-[var(--fg)]/60" />
          <span className="h-1 w-10 rounded-full bg-[var(--muted)]/50" />
        </div>
      ) : (
        <div className="flex flex-col gap-1">
          <span className="h-1 w-14 rounded-full bg-[var(--fg)]/60" />
          <span className="h-1 w-10 rounded-full bg-[var(--muted)]/50" />
        </div>
      )}
    </MiniFrame>
  ),

  'components.chat_page.chain_padding_style': (val) => {
    const pad = val === 'compact' ? 'p-1' : val === 'spacious' ? 'p-2.5' : 'p-1.5'
    return (
      <MiniFrame>
        <div className={cn('w-4/5 rounded border border-[var(--border)] bg-[var(--surface)]', pad)}>
          <div className="h-2.5 w-full rounded-sm bg-[var(--accent)]/35" />
        </div>
      </MiniFrame>
    )
  },

  'components.composer.shell_variant': (val) => (
    <MiniFrame>
      <div
        className={cn(
          'flex w-full items-center justify-between px-2 py-1.5',
          val === 'pill_capsule'
            ? 'rounded-full border border-[var(--border)] bg-[var(--card)]'
            : val === 'minimal_bar'
              ? 'rounded-md border border-[var(--border)] bg-[var(--surface)]'
              : val === 'glass_dock'
                ? 'rounded-xl border border-[var(--border-strong)] bg-[color-mix(in_srgb,var(--card)_65%,transparent)] backdrop-blur-sm'
                : val === 'beui_pro_input'
                  ? 'rounded-xl border border-[var(--accent)]/45 bg-[var(--surface)] shadow-md'
                  : 'rounded-xl border border-[var(--border)] bg-[var(--surface)] shadow-sm',
        )}
      >
        <span className="h-1.5 w-14 rounded-full bg-[var(--muted)]/55" />
        <span className="h-3.5 w-3.5 rounded-md bg-[var(--accent)]" />
      </div>
    </MiniFrame>
  ),

  'components.composer.send_button_shape': (val) => (
    <MiniFrame>
      <span
        className={cn(
          'inline-flex items-center justify-center bg-[var(--accent)] text-[var(--primary-fg)]',
          val === 'circle'
            ? 'h-7 w-7 rounded-full'
            : val === 'pill_label'
              ? 'h-7 rounded-full px-3 text-[10px] font-semibold gap-1'
              : val === 'chatcn_send'
                ? 'h-7 rounded-lg px-2.5 text-[10px] font-semibold gap-1'
                : 'h-7 w-7 rounded-lg',
        )}
      >
        <ArrowUp size={12} />
        {(val === 'pill_label' || val === 'chatcn_send') && <span>Send</span>}
      </span>
    </MiniFrame>
  ),

  'components.composer.send_button_icon': (val) => {
    const Icon =
      val === 'send'
        ? Send
        : val === 'sparkles'
          ? Sparkles
          : val === 'corner_up'
            ? CornerDownLeft
            : ArrowUp
    return (
      <MiniFrame>
        <span className="inline-flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent)] text-[var(--primary-fg)]">
          <Icon size={13} />
        </span>
      </MiniFrame>
    )
  },

  'components.composer.action_pills': (val) => (
    <MiniFrame>
      <span
        className={cn(
          'rounded-full px-2.5 py-0.5 text-[9.5px] font-medium',
          val === 'outline'
            ? 'border border-[var(--border-strong)] bg-transparent text-[var(--fg)]'
            : val === 'ghost'
              ? 'text-[var(--muted)]'
              : val === 'solid_chip'
                ? 'border border-[var(--border)] bg-[var(--bg)] text-[var(--fg)] shadow-xs'
                : 'border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]',
        )}
      >
        Balanced
      </span>
    </MiniFrame>
  ),

  'components.left_menubar.frame_style': (val) => (
    <MiniFrame className="justify-start gap-2">
      <div
        className={cn(
          'flex h-full flex-col gap-1 bg-[var(--surface)] p-1',
          val === 'compact_rail'
            ? 'w-7 border-r border-[var(--border)]'
            : val === 'floating_card'
              ? 'w-12 rounded-md border border-[var(--border)] shadow-sm'
              : 'w-11 border-r border-[var(--border)]',
        )}
      >
        <span className="h-1.5 w-full rounded bg-[var(--accent)]/60" />
        <span className="h-1 w-4/5 rounded bg-[var(--muted)]/45" />
        <span className="h-1 w-3/5 rounded bg-[var(--muted)]/35" />
      </div>
      <div className="flex flex-1 flex-col gap-1">
        <span className="h-1.5 w-4/5 rounded-full bg-[var(--fg)]/40" />
        <span className="h-1 w-3/5 rounded-full bg-[var(--muted)]/30" />
      </div>
    </MiniFrame>
  ),

  'components.left_menubar.collapsed_rail_style': (val) => (
    <MiniFrame className="justify-start gap-2">
      {val === 'minimal_toggle' ? (
        <div className="flex items-center gap-1 self-start">
          <span className="h-4 w-4 rounded border border-[var(--border)] bg-[var(--card)]" />
          <span className="h-4 w-4 rounded border border-[var(--accent)]/50 bg-[var(--card)]" />
        </div>
      ) : (
        <div
          className={cn(
            'flex h-full w-6 flex-col items-center justify-center gap-1 bg-[var(--surface)]',
            val === 'floating_pill'
              ? 'rounded-lg border border-[var(--border)] shadow-sm'
              : 'border-r border-[var(--border)]',
          )}
        >
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--muted)]/55" />
          <span className="h-1.5 w-1.5 rounded-full bg-[var(--muted)]/40" />
        </div>
      )}
      <div className="flex flex-1 flex-col gap-1">
        <span className="h-1.5 w-4/5 rounded-full bg-[var(--fg)]/45" />
        <span className="h-1 w-2/3 rounded-full bg-[var(--muted)]/35" />
      </div>
    </MiniFrame>
  ),

  'components.left_menubar.session_item_style': (val) => (
    <MiniFrame>
      <div
        className={cn(
          'flex w-full items-center px-2 py-1 text-[9.5px] font-medium text-[var(--fg)]',
          val === 'left_accent_bar'
            ? 'border-l-2 border-l-[var(--accent)] bg-[var(--card)]/70'
            : val === 'bordered_card'
              ? 'rounded border border-[var(--accent)]/45 bg-[var(--card)]'
              : val === 'minimal_text'
                ? 'text-[var(--accent)]'
                : 'rounded bg-[var(--card)]',
        )}
      >
        Active chat
      </div>
    </MiniFrame>
  ),

  'components.right_menubar.dock_style': (val) => (
    <MiniFrame className="justify-end gap-2">
      <div className="flex flex-1 flex-col gap-1">
        <span className="h-1.5 w-4/5 rounded-full bg-[var(--fg)]/40" />
        <span className="h-1 w-3/5 rounded-full bg-[var(--muted)]/30" />
      </div>
      <div
        className={cn(
          'flex h-full w-6 flex-col items-center justify-center gap-1 bg-[var(--surface)]',
          val === 'glass_pill' || val === 'vengeance_glass_dock'
            ? 'rounded-full border border-[var(--border)] backdrop-blur-sm'
            : val === 'attached_rail'
              ? 'border-l border-[var(--border)]'
              : val === 'minimal_strip'
                ? 'bg-transparent'
                : 'rounded-lg border border-[var(--border)] shadow-sm',
        )}
      >
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--muted)]/55" />
        <span className="h-1.5 w-1.5 rounded-full bg-[var(--muted)]/40" />
      </div>
    </MiniFrame>
  ),

  'components.right_menubar.active_indicator': (val) => (
    <MiniFrame>
      <div className="relative flex h-7 w-7 items-center justify-center rounded-lg">
        {val === 'solid_accent' && (
          <span className="absolute inset-0 rounded-lg bg-[var(--accent)]" />
        )}
        {val === 'vermilion_pill' && (
          <span className="absolute inset-0 rounded-lg border border-[var(--accent)]/55 bg-[var(--accent)]/15" />
        )}
        {val === 'side_bar' && (
          <span className="absolute right-0 top-1 bottom-1 w-0.5 rounded-full bg-[var(--accent)]" />
        )}
        {val === 'dot_indicator' && (
          <span className="absolute bottom-0.5 h-1 w-1 rounded-full bg-[var(--accent)]" />
        )}
        <span
          className={cn(
            'relative z-10 h-2.5 w-2.5 rounded-sm',
            val === 'solid_accent' ? 'bg-[var(--primary-fg)]' : 'bg-[var(--accent)]',
          )}
        />
      </div>
    </MiniFrame>
  ),

  'components.knowledge_graph.default_layout': (val) => (
    <MiniFrame>
      <svg viewBox="0 0 120 38" className="h-9 w-full" aria-hidden="true">
        {val === 'radial' ? (
          <>
            <circle cx="60" cy="19" r="14" fill="none" stroke="var(--border-strong)" strokeDasharray="2 2" />
            <circle cx="60" cy="19" r="4" fill="var(--accent)" />
            <circle cx="46" cy="19" r="2.3" fill="var(--fg)" opacity="0.7" />
            <circle cx="74" cy="19" r="2.3" fill="var(--fg)" opacity="0.7" />
            <circle cx="60" cy="5" r="2.3" fill="var(--fg)" opacity="0.7" />
            <circle cx="60" cy="33" r="2.3" fill="var(--fg)" opacity="0.7" />
          </>
        ) : val === 'cluster' ? (
          <>
            <ellipse cx="34" cy="19" rx="18" ry="12" fill="var(--accent)" fillOpacity="0.09" stroke="var(--accent)" strokeOpacity="0.35" />
            <ellipse cx="86" cy="19" rx="18" ry="12" fill="var(--fg)" fillOpacity="0.05" stroke="var(--border-strong)" />
            <circle cx="28" cy="17" r="2.8" fill="var(--accent)" />
            <circle cx="40" cy="22" r="2.4" fill="var(--accent)" opacity="0.75" />
            <circle cx="80" cy="16" r="2.5" fill="var(--fg)" opacity="0.75" />
            <circle cx="92" cy="22" r="2.5" fill="var(--fg)" opacity="0.55" />
          </>
        ) : (
          <>
            <line x1="26" y1="24" x2="60" y2="14" stroke="var(--border-strong)" />
            <line x1="60" y1="14" x2="94" y2="25" stroke="var(--border-strong)" />
            <line x1="60" y1="14" x2="72" y2="30" stroke="var(--border-strong)" />
            <circle cx="26" cy="24" r="3" fill="var(--fg)" opacity="0.7" />
            <circle cx="60" cy="14" r="4" fill="var(--accent)" />
            <circle cx="94" cy="25" r="3" fill="var(--fg)" opacity="0.7" />
            <circle cx="72" cy="30" r="2.5" fill="var(--muted)" />
          </>
        )}
      </svg>
    </MiniFrame>
  ),

  'typography.ui_font': (val) => (
    <MiniFrame>
      <span
        className="truncate text-[14px] font-semibold tracking-tight text-[var(--fg)]"
        style={{ fontFamily: resolveUiFontStack(val) }}
      >
        Aa Bb Zenko 01
      </span>
    </MiniFrame>
  ),

  'typography.mono_font': (val) => (
    <MiniFrame>
      <span
        className="truncate text-[12.5px] text-[var(--fg)]"
        style={{ fontFamily: resolveMonoFontStack(val) }}
      >
        fn zenko() -&gt; 42
      </span>
    </MiniFrame>
  ),

  'icons.pack': (val, ui) => {
    const packIcons = { ...ui.icons, pack: val as UiCustomization['icons']['pack'] }
    return (
      <MiniFrame className="gap-2.5 text-[var(--fg)]/85">
        <ZenkoIcon slot="sparkle" icons={packIcons} size={15} className="text-[var(--accent)]" />
        <ZenkoIcon slot="chat" icons={packIcons} size={15} />
        <ZenkoIcon slot="terminal" icons={packIcons} size={15} />
        <ZenkoIcon slot="settings" icons={packIcons} size={15} />
      </MiniFrame>
    )
  },

  'motion.orb_style': (val, ui) => (
    <MiniFrame>
      {val === 'hidden' ? (
        <span className="font-mono text-[8.5px] text-[var(--muted)]/60">hidden</span>
      ) : (
        <AgentAvatar
          variant={val}
          frame={ui.components.chat_page.agent_avatar_frame || 'squircle'}
          icons={ui.icons}
          size={28}
        />
      )}
    </MiniFrame>
  ),

  'components.chat_page.agent_avatar_frame': (val, ui) => (
    <MiniFrame>
      <AgentAvatar
        variant={ui.motion.orb_style === 'hidden' ? 'liquid_halo' : ui.motion.orb_style}
        frame={val}
        icons={ui.icons}
        size={28}
      />
    </MiniFrame>
  ),

  'components.chat_page.user_avatar': (val, ui) => (
    <MiniFrame>
      {val === 'hidden' ? (
        <span className="font-mono text-[8.5px] text-[var(--muted)]/60">hidden</span>
      ) : (
        <UserAvatar
          variant={val}
          frame={ui.components.chat_page.user_avatar_frame || 'circle'}
          icons={ui.icons}
          size={28}
        />
      )}
    </MiniFrame>
  ),

  'components.chat_page.user_avatar_frame': (val, ui) => (
    <MiniFrame>
      <UserAvatar
        variant={
          ui.components.chat_page.user_avatar === 'hidden'
            ? 'icon_user'
            : ui.components.chat_page.user_avatar || 'icon_user'
        }
        frame={val}
        icons={ui.icons}
        size={28}
      />
    </MiniFrame>
  ),

  'components.chat_page.loader_variant': (val) => (
    <MiniFrame>
      <Loader variant={val as LoaderVariant} size={18} className="text-[var(--accent)]" label={val} />
    </MiniFrame>
  ),

  'components.browser.cursor_style': (val) => {
    const preset = FALLBACK_BIBATA_PRESETS.find((p) => p.id === val)
    return (
      <MiniFrame>
        {preset ? <BibataCursorPreview preset={preset} size={24} /> : <span className="font-mono text-[9px]">{val}</span>}
      </MiniFrame>
    )
  },

  'buttons.style': (val) => (
    <MiniFrame>
      <span
        className={cn(
          'rounded-md px-3 py-1 text-[10px] font-semibold',
          val === 'solid' || val === 'tactile3d' || val === 'glow' || val === 'shimmer'
            ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
            : val === 'soft'
              ? 'bg-[var(--accent)]/15 text-[var(--accent)]'
              : val === 'outline'
                ? 'border border-[var(--border-strong)] bg-transparent text-[var(--fg)]'
                : val === 'ghost'
                  ? 'text-[var(--fg)]'
                  : 'border border-[var(--border)] bg-[var(--card)]/75 text-[var(--fg)] backdrop-blur-sm',
        )}
      >
        Action
      </span>
    </MiniFrame>
  ),

  'surface.card_style': (val) => (
    <MiniFrame>
      <div
        className={cn(
          'h-7 w-4/5 px-2 flex items-center',
          val === 'minimal_top' && 'border-t border-[var(--border-strong)] bg-[var(--surface)]/55',
          val === 'minimal_bottom' && 'border-b border-[var(--border-strong)] bg-[var(--surface)]/55',
          val === 'borderless' && 'rounded-md bg-[var(--surface)]',
          val === 'ghost_hairline' && 'rounded-md border border-[var(--border)] bg-transparent',
          val === 'flat' && 'rounded-md bg-[var(--surface)]',
          val === 'bordered' && 'rounded-md border border-[var(--border-strong)] bg-[var(--card)]',
          val === 'elevated' && 'rounded-md bg-[var(--card)] shadow-[0_6px_14px_rgba(0,0,0,0.34)]',
          val === 'glass' && 'rounded-md border border-[var(--border)] bg-[color-mix(in_srgb,var(--card)_62%,transparent)] backdrop-blur-sm',
          val === 'spotlight' && 'rounded-md border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_8%,var(--card))]',
        )}
      >
        <span className="h-1.5 w-12 rounded-full bg-[var(--fg)]/60" />
      </div>
    </MiniFrame>
  ),

  'surface.tabs_variant': (val) => (
    <MiniFrame>
      <div className="flex items-center gap-1.5 text-[9px] font-medium">
        <span
          className={cn(
            'px-2 py-0.5',
            val === 'underline'
              ? 'border-b-2 border-[var(--accent)] text-[var(--fg)]'
              : val === 'segment'
                ? 'rounded bg-[var(--card)] text-[var(--fg)] shadow-xs'
                : 'rounded-full bg-[var(--accent)]/15 text-[var(--accent)]',
          )}
        >
          Overview
        </span>
        <span className="px-1.5 py-0.5 text-[var(--muted)]">Logs</span>
      </div>
    </MiniFrame>
  ),

  'surface.toast_position': (val) => {
    const pos: Record<string, string> = {
      top_left: 'items-start justify-start',
      top_center: 'items-start justify-center',
      top_right: 'items-start justify-end',
      bottom_left: 'items-end justify-start',
      bottom_center: 'items-end justify-center',
      bottom_right: 'items-end justify-end',
    }
    return (
      <MiniFrame className={cn('p-1.5', pos[val] || pos.top_center)}>
        <span className="h-2.5 w-10 rounded-full border border-[var(--accent)]/55 bg-[var(--card)]" />
      </MiniFrame>
    )
  },

  'components.dashboard.layout': (val) => (
    <MiniFrame>
      {val === 'bento_grid' ? (
        <div className="grid h-7 w-full grid-cols-3 gap-1">
          <span className="col-span-2 rounded border border-[var(--border)] bg-[var(--card)]" />
          <span className="rounded border border-[var(--accent)]/40 bg-[var(--card)]" />
        </div>
      ) : val === 'editorial_stack' ? (
        <div className="flex h-7 w-4/5 flex-col gap-1">
          <span className="h-3 rounded border border-[var(--border)] bg-[var(--card)]" />
          <span className="h-3 rounded border border-[var(--border)] bg-[var(--card)]" />
        </div>
      ) : (
        <div className="grid h-7 w-full grid-cols-4 gap-1">
          {[0, 1, 2, 3].map((i) => (
            <span key={i} className="rounded border border-[var(--border)] bg-[var(--card)]" />
          ))}
        </div>
      )}
    </MiniFrame>
  ),
}

/**
 * Renders a crisp, 60/30/10-compliant miniature visual preview for EVERY `ControlKind::Cards`
 * option inside Appearance Studio so users never choose blind text-only labels.
 */
export const StudioOptionThumbnail = memo(function StudioOptionThumbnail({
  path,
  value,
  ui,
}: {
  path: string
  value: string
  ui: UiCustomization
}) {
  const exact = RENDERERS[path]
  if (exact) return <>{exact(value, ui)}</>

  // Pattern-based declarative dispatch for shared families (borders, backgrounds, radii, densities, badges, elements)
  if (
    path.endsWith('_border') ||
    path.endsWith('_border_style') ||
    path.endsWith('border_contrast') ||
    path.endsWith('element_chrome') ||
    path.endsWith('_chrome')
  ) {
    const cls = BORDER_THUMB_CLASS[value] || BORDER_THUMB_CLASS.hairline
    return (
      <MiniFrame>
        <div className={cn('flex h-7 w-4/5 items-center justify-center rounded-md px-2', cls)}>
          <span className="h-1.5 w-10 rounded-full bg-[var(--fg)]/55" />
        </div>
      </MiniFrame>
    )
  }

  if (
    path.endsWith('_bg') ||
    path.endsWith('_bg_style') ||
    path.endsWith('_bg_fill') ||
    path.endsWith('card_style')
  ) {
    const cls = BG_THUMB_STYLE[value] || BG_THUMB_STYLE.surface
    return (
      <MiniFrame>
        <div className={cn('flex h-7 w-4/5 items-center justify-center rounded-md px-2', cls)}>
          <span className="h-1.5 w-10 rounded-full bg-[var(--fg)]/60" />
        </div>
      </MiniFrame>
    )
  }

  if (
    path.endsWith('_radius_style') ||
    path.endsWith('_radius') ||
    path.endsWith('_shape') ||
    path.endsWith('.shape')
  ) {
    const cls = RADIUS_THUMB_CLASS[value] || RADIUS_THUMB_CLASS.rounded
    return (
      <MiniFrame>
        <div
          className={cn(
            'flex h-7 w-16 items-center justify-center border border-[var(--accent)]/60 bg-[var(--card)]',
            cls,
          )}
        >
          <span className="h-1.5 w-6 rounded-full bg-[var(--accent)]" />
        </div>
      </MiniFrame>
    )
  }

  if (path.endsWith('.density') || path.endsWith('.size')) {
    const h = value === 'compact' ? 'h-4' : value === 'spacious' || value === 'comfortable' ? 'h-8' : 'h-6'
    return (
      <MiniFrame>
        <div className={cn('flex w-3/4 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--card)]', h)}>
          <span className="h-1.5 w-10 rounded-full bg-[var(--accent)]/75" />
        </div>
      </MiniFrame>
    )
  }

  // Universal clean component-chip micro-preview for specialized widget variant styles
  const isAccent = value.includes('accent') || value.includes('vermilion') || value.includes('solid') || value.includes('glow')
  const isMinimal = value.includes('minimal') || value.includes('hidden') || value.includes('ghost') || value.includes('none') || value.includes('raw')
  const isTerminal = value.includes('terminal') || value.includes('ascii') || value.includes('mono') || value.includes('code') || value.includes('diff')
  const isPill = value.includes('pill') || value.includes('chip') || value.includes('badge') || value.includes('ring')

  return (
    <MiniFrame>
      <div
        className={cn(
          'flex items-center justify-between gap-2 px-2.5 py-1 transition-colors',
          isPill ? 'rounded-full' : 'rounded-md w-full',
          isAccent
            ? 'border border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))]'
            : isMinimal
              ? 'border border-dashed border-[var(--border)] bg-transparent'
              : 'border border-[var(--border)] bg-[var(--card)]',
        )}
      >
        <span className="inline-flex min-w-0 items-center gap-1.5">
          <span
            className="h-1.5 w-1.5 shrink-0 rounded-full"
            style={{ backgroundColor: isMinimal ? 'var(--muted)' : 'var(--accent)' }}
          />
          <span className={cn('truncate text-[8.5px]', isTerminal ? 'font-mono text-[var(--fg)]/85' : 'text-[var(--fg)]/80')}>
            {value.replace(/_/g, ' ')}
          </span>
        </span>
        {!isPill && <span className="h-1 w-4 shrink-0 rounded-full bg-[var(--muted)]/45" />}
      </div>
    </MiniFrame>
  )
})
