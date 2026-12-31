/**
 * Decoupled Context Meter Trigger & Portaled Context Meter Menu for Zenko.
 *
 * Strictly separates:
 * - **Context Meter Trigger** (`triggerVariant`): pure trigger gauge button (zero conflicting built-in popovers).
 * - **Context Meter Menu** (`menuStyle`): portaled Radix Popover breakdown panel (`collisionPadding={12}`,
 *   `avoidCollisions={true}`, global `data-composer-menu-anim`), so changing Trigger NEVER mutates Menu
 *   and Menu NEVER clips inside the composer container or viewport edges.
 */
import { memo, type ReactNode } from 'react'
import { Gauge } from 'lucide-react'
import { cn } from '@/lib/utils'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { ContextMeterMenuBody } from '@/components/ui/chatcn/context-meter'
import SmoothUiContextMeter from '@/components/smoothui/ai-context-meter'
import { KokonutContextBreakdownPanel } from '@/components/kokonutui/ai-context-meter'
import { UiStacksContextMeter } from '@/components/uistacks'
import { BeuiProContextMeter } from '@/components/beui-pro'
import {
  ReactBitsContextMeterMenu,
  ReactBitsContextMeterTrigger,
} from '@/components/reactbits/ReactBitsMicroKit'
import { AnimatedNumber as OrbAnimatedNumber } from '@/components/orbui/animated-number'
import { ContextMeter as OrbContextMeter } from '@/components/orbui/context-meter'

export interface ContextMeterSegmentItem {
  key: string
  label: string
  tokens: number
}

export type ContextMeterMenuStyleKey =
  | 'detailed_breakdown'
  | 'compact_bars'
  | 'minimal_summary'
  | 'kokonut_dithered'
  | 'aui_breakdown'
  | 'ai_elements_panel'
  | 'beui_segmented'
  | 'reactbits_context_meter'
  | 'orbui_context_meter'

function formatCompactModelName(model?: string): string | undefined {
  if (!model) return undefined
  const trimmed = model.trim()
  if (!trimmed) return undefined
  const withoutProvider = trimmed.includes('::')
    ? trimmed.slice(trimmed.lastIndexOf('::') + 2)
    : trimmed
  const basename = withoutProvider.includes('/')
    ? withoutProvider.slice(withoutProvider.lastIndexOf('/') + 1)
    : withoutProvider
  return basename.endsWith('.gguf') ? basename.slice(0, -5) : basename
}

function formatCompactTok(n: number): string {
  const v = Math.max(0, n)
  if (v < 1000) return `${Math.round(v)}`
  if (v < 1_000_000) {
    const k = v / 1000
    return `${k < 100 ? Number(k.toFixed(1)) : Math.round(k)}k`
  }
  const m = v / 1_000_000
  return `${m < 100 ? Number(m.toFixed(1)) : Math.round(m)}M`
}

function PieSectorRing({ fraction, warn, critical }: { fraction: number; warn: boolean; critical: boolean }) {
  const clamped = Math.max(0, Math.min(1, fraction))
  const r = 6
  const circ = 2 * Math.PI * r
  const stroke = critical ? 'var(--destructive)' : warn ? 'var(--warning)' : 'var(--accent)'
  return (
    <svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" className="size-4 shrink-0 -rotate-90">
      <circle cx="8" cy="8" r={r} fill="none" stroke="var(--border-strong)" strokeWidth="2" opacity="0.45" />
      <circle
        cx="8"
        cy="8"
        r={r}
        fill="none"
        stroke={stroke}
        strokeWidth="2"
        strokeDasharray={circ}
        strokeDashoffset={circ * (1 - clamped)}
        strokeLinecap="round"
      />
    </svg>
  )
}

interface TriggerRenderCtx {
  used: number
  limit: number
  pct: number
  fraction: number
  warn: boolean
  critical: boolean
  segments: readonly ContextMeterSegmentItem[]
  triggerClassName?: string
}

const CONTEXT_METER_TRIGGER_RENDERERS: Readonly<Record<string, (c: TriggerRenderCtx) => ReactNode>> = {
  ring: ({ pct, fraction, warn, critical, triggerClassName }) => (
    <button
      type="button"
      data-slot="context-meter"
      data-variant="ring"
      aria-label={`Context ${pct}% used`}
      className={cn(
        'chatcn-focus inline-flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-chatcn-sm px-1.5 text-[12px] tabular-nums text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--fg)] data-[state=open]:bg-chatcn-fill data-[state=open]:text-[var(--fg)]',
        triggerClassName,
      )}
    >
      <PieSectorRing fraction={fraction} warn={warn} critical={critical} />
      <span className={cn(critical && 'font-medium text-[var(--destructive)]')}>{pct}%</span>
    </button>
  ),
  bar: ({ used, limit, pct, warn, critical, triggerClassName }) => (
    <button
      type="button"
      data-slot="context-meter"
      data-variant="bar"
      aria-label={`Context ${formatCompactTok(used)} of ${formatCompactTok(limit)} tokens`}
      className={cn(
        'chatcn-focus inline-flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-chatcn-sm px-1.5 text-[12px] tabular-nums text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--fg)] data-[state=open]:bg-chatcn-fill data-[state=open]:text-[var(--fg)]',
        triggerClassName,
      )}
    >
      <span aria-hidden="true" className="h-1.5 w-10 overflow-hidden rounded-full bg-[var(--border)]">
        <span
          className="block h-full rounded-full transition-[width]"
          style={{
            width: `${pct}%`,
            backgroundColor: critical ? 'var(--destructive)' : warn ? 'var(--warning)' : 'var(--accent)',
          }}
        />
      </span>
      <span className="font-mono text-[11px]">
        {formatCompactTok(used)} / {formatCompactTok(limit)}
      </span>
    </button>
  ),
  aui_context_display: ({ used, limit, pct, triggerClassName }) => (
    <button
      type="button"
      data-slot="aui-context-display"
      aria-label={`Context ${pct}% used`}
      className={cn(
        'inline-flex h-7 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2.5 font-mono text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]',
        triggerClassName,
      )}
    >
      <Gauge className="size-3.5 text-[var(--accent)]" />
      <span className="font-medium tabular-nums text-[var(--fg)]">{pct}%</span>
      <span className="h-1.5 w-8 overflow-hidden rounded-full bg-[var(--border)]">
        <span className="block h-full rounded-full bg-[var(--accent)]" style={{ width: `${pct}%` }} />
      </span>
      <span className="hidden tabular-nums opacity-80 sm:inline">
        {formatCompactTok(used)}/{formatCompactTok(limit)}
      </span>
    </button>
  ),
  smoothui_meter: ({ used, limit, triggerClassName }) => (
    <button
      type="button"
      aria-label="Open context breakdown"
      className="inline-flex cursor-pointer items-center border-0 bg-transparent p-0 outline-none"
    >
      <SmoothUiContextMeter
        used={used}
        limit={limit}
        chrome="bordered_filled"
        className={triggerClassName}
      />
    </button>
  ),
  kokonut_meter: ({ pct, fraction, warn, critical, triggerClassName }) => (
    <button
      type="button"
      data-slot="kokonut-context-trigger"
      aria-label={`Context ${pct}% used`}
      className={cn(
        'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/90 px-2.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55',
        triggerClassName,
      )}
    >
      <PieSectorRing fraction={fraction} warn={warn} critical={critical} />
      <span className="font-medium tabular-nums">{pct}%</span>
    </button>
  ),
  uistacks_meter: ({ used, limit, triggerClassName }) => (
    <button
      type="button"
      aria-label="Open context breakdown"
      className="inline-flex cursor-pointer items-center border-0 bg-transparent p-0 outline-none"
    >
      <UiStacksContextMeter used={used} limit={limit} className={triggerClassName} />
    </button>
  ),
  ai_elements_context: ({ fraction, triggerClassName }) => {
    const pctLabel = `${(Math.max(0, Math.min(1, fraction)) * 100).toFixed(1)}%`
    const r = 7.5
    const circ = 2 * Math.PI * r
    const offset = circ * (1 - Math.max(0, Math.min(1, fraction)))
    return (
      <button
        type="button"
        data-slot="ai-elements-context"
        aria-label={`Context ${pctLabel} used`}
        className={cn(
          'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2.5 text-[12px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
          triggerClassName,
        )}
      >
        <span className="font-mono text-[11px] tabular-nums">{pctLabel}</span>
        <svg width="18" height="18" viewBox="0 0 20 20" aria-hidden="true">
          <circle cx="10" cy="10" r={r} fill="none" stroke="var(--border-strong)" strokeWidth="2" opacity="0.45" />
          <circle
            cx="10"
            cy="10"
            r={r}
            fill="none"
            stroke="var(--accent)"
            strokeWidth="2"
            strokeDasharray={circ}
            strokeDashoffset={offset}
            strokeLinecap="round"
            transform="rotate(-90 10 10)"
          />
        </svg>
      </button>
    )
  },
  beui_meter: ({ pct, fraction, warn, critical, triggerClassName }) => (
    <button
      type="button"
      data-slot="beui-context-trigger"
      aria-label={`Context ${pct}% used`}
      className={cn(
        'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/90 px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50',
        triggerClassName,
      )}
    >
      <PieSectorRing fraction={fraction} warn={warn} critical={critical} />
      <span className="font-mono tabular-nums">{pct}%</span>
    </button>
  ),
  beui_pro_context_meter: ({ used, limit, segments, triggerClassName }) => (
    <button
      type="button"
      aria-label="Open context breakdown"
      className="inline-flex cursor-pointer items-center border-0 bg-transparent p-0 outline-none"
    >
      <BeuiProContextMeter
        used={used}
        limit={limit}
        segments={segments.map((s) => ({ id: s.key, label: s.label, tokens: s.tokens }))}
        className={triggerClassName}
      />
    </button>
  ),
  uiarc_usage_meter: ({ pct, triggerClassName }) => (
    <button
      type="button"
      data-slot="uiarc-context-trigger"
      aria-label={`Context ${pct}% used`}
      className={cn(
        'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2.5 font-mono text-[11px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55',
        triggerClassName,
      )}
    >
      <span className="size-2 rounded-full bg-[var(--accent)]" />
      <span className="tabular-nums">{pct}%</span>
    </button>
  ),
  reactbits_context_meter: ({ used, limit, pct, warn, critical, triggerClassName }) => (
    <ReactBitsContextMeterTrigger
      used={used}
      limit={limit}
      pct={pct}
      warn={warn}
      critical={critical}
      className={triggerClassName}
    />
  ),
  orbui_context_meter: ({ used, limit, pct, warn, critical, triggerClassName }) => {
    const ratio = Math.min(1, Math.max(0, used / Math.max(1, limit)))
    const circ = 2 * Math.PI * 16
    const dashOffset = circ * (1 - Math.max(ratio, 0.005))
    return (
      <button
        type="button"
        data-slot="orbui-context-trigger"
        data-variant="orbui_context_meter"
        aria-label={`Context ${pct}% used (${formatCompactTok(used)} / ${formatCompactTok(limit)})`}
        className={cn(
          'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-card-line bg-card px-2 text-[11.5px] font-medium text-fg transition-colors hover:border-[var(--accent)]/55',
          triggerClassName,
        )}
      >
        <svg viewBox="0 0 40 40" className="size-4 shrink-0 -rotate-90" aria-hidden="true">
          <circle cx="20" cy="20" r="16" fill="none" stroke="var(--meter-track)" strokeWidth="4.5" />
          <circle
            cx="20"
            cy="20"
            r="16"
            fill="none"
            strokeWidth="4.5"
            strokeLinecap="round"
            strokeDasharray={circ}
            strokeDashoffset={dashOffset}
            className={cn(
              '[transition:stroke_var(--motion-duration-slow)_var(--motion-ease-out),stroke-dashoffset_240ms_ease-out]',
              critical ? 'stroke-danger' : warn ? 'stroke-warning' : 'stroke-meter-fill',
            )}
          />
        </svg>
        <span className="inline-flex items-baseline font-mono text-[11px]">
          <OrbAnimatedNumber value={pct} />
          <span className="text-fg-muted">%</span>
        </span>
      </button>
    )
  },
}

interface MenuRenderCtx {
  used: number
  limit: number
  pct: number
  segments: readonly ContextMeterSegmentItem[]
  model?: string
}

const BEUI_SEG_TONES = [
  'var(--accent)',
  'color-mix(in srgb, var(--accent) 65%, var(--fg))',
  'color-mix(in srgb, var(--fg) 48%, var(--surface))',
  'color-mix(in srgb, var(--muted) 70%, var(--surface))',
]

const CONTEXT_METER_MENU_RENDERERS: Readonly<
  Record<ContextMeterMenuStyleKey, (c: MenuRenderCtx) => ReactNode>
> = {
  detailed_breakdown: ({ used, limit, segments, model }) => (
    <ContextMeterMenuBody
      limit={limit}
      used={used}
      segments={[...segments]}
      model={model}
      menuStyle="detailed_breakdown"
    />
  ),
  compact_bars: ({ used, limit, segments, model }) => (
    <ContextMeterMenuBody
      limit={limit}
      used={used}
      segments={[...segments]}
      model={model}
      menuStyle="compact_bars"
    />
  ),
  minimal_summary: ({ used, limit, segments, model }) => (
    <ContextMeterMenuBody
      limit={limit}
      used={used}
      segments={[...segments]}
      model={model}
      menuStyle="minimal_summary"
    />
  ),
  kokonut_dithered: ({ limit, segments, model }) => (
    <KokonutContextBreakdownPanel
      limit={limit}
      model={model}
      segments={segments.map((s) => ({ id: s.key, label: s.label, tokens: s.tokens }))}
    />
  ),
  aui_breakdown: ({ used, limit, pct, segments, model }) => (
    <div data-slot="aui-context-menu" className="p-3 text-xs">
      <div className="flex items-baseline justify-between border-b border-[var(--border)]/70 pb-2">
        <span className="font-medium text-[var(--fg)]">Context Display</span>
        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
          {formatCompactTok(used)} / {formatCompactTok(limit)} ({pct}%)
        </span>
      </div>
      <div className="mt-2.5 h-2 w-full overflow-hidden rounded-full bg-[var(--border)]/70">
        <div
          className="h-full rounded-full bg-[var(--accent)] transition-all"
          style={{ width: `${pct}%` }}
        />
      </div>
      {segments.length > 0 ? (
        <div className="mt-2.5 space-y-1.5">
          {segments.map((seg) => (
            <div key={seg.key} className="flex items-center justify-between text-[11.5px]">
              <span className="text-[var(--muted)]">{seg.label}</span>
              <span className="font-mono tabular-nums text-[var(--fg)]">
                {formatCompactTok(seg.tokens)}
              </span>
            </div>
          ))}
        </div>
      ) : null}
      {model ? (
        <div className="mt-2.5 border-t border-[var(--border)]/65 pt-2 font-mono text-[10.5px] text-[var(--muted)]">
          {model}
        </div>
      ) : null}
    </div>
  ),
  ai_elements_panel: ({ used, limit, pct, segments, model }) => {
    const pctLabel = `${Math.min(100, (used / Math.max(1, limit)) * 100).toFixed(1)}%`
    return (
      <div data-slot="ai-elements-context-menu" className="p-3 text-xs">
        <div className="flex items-center justify-between border-b border-[var(--border)]/70 pb-2">
          <span className="font-medium text-[var(--fg)]">{pctLabel} used</span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {formatCompactTok(used)} / {formatCompactTok(limit)}
          </span>
        </div>
        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-[var(--border)]/70">
          <div className="h-full rounded-full bg-[var(--accent)]" style={{ width: `${pct}%` }} />
        </div>
        {segments.length > 0 ? (
          <div className="mt-2.5 space-y-1.5">
            {segments.map((seg) => (
              <div key={seg.key} className="flex items-center justify-between text-[11.5px]">
                <span className="text-[var(--muted)]">{seg.label}</span>
                <span className="font-mono tabular-nums text-[var(--fg)]">
                  {formatCompactTok(seg.tokens)}
                </span>
              </div>
            ))}
          </div>
        ) : null}
        {model ? (
          <div className="mt-2.5 border-t border-[var(--border)]/65 pt-2 font-mono text-[10.5px] text-[var(--muted)]">
            {model}
          </div>
        ) : null}
      </div>
    )
  },
  beui_segmented: ({ used, limit, pct, segments }) => {
    const safeLimit = Math.max(1, limit)
    const free = Math.max(0, safeLimit - used)
    return (
      <div data-slot="beui-context-menu" className="p-3 text-xs">
        <div className="flex items-baseline justify-between gap-2">
          <span className="text-[12.5px] font-medium text-[var(--fg)]">{pct}% used</span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {formatCompactTok(used)} / {formatCompactTok(safeLimit)} tokens
          </span>
        </div>
        <div className="mt-2.5 flex h-2 w-full gap-0.5 overflow-hidden rounded-full bg-[var(--border)]/60">
          {segments.map((seg, i) => (
            <span
              key={seg.key}
              className="h-full first:rounded-l-full last:rounded-r-full"
              style={{
                width: `${Math.min(100, (seg.tokens / safeLimit) * 100)}%`,
                backgroundColor: BEUI_SEG_TONES[i % BEUI_SEG_TONES.length],
              }}
            />
          ))}
        </div>
        <ul className="mt-2.5 space-y-1.5">
          {segments.map((seg, i) => (
            <li key={seg.key} className="flex items-center gap-2 text-[11.5px]">
              <span
                className="size-2 shrink-0 rounded-full"
                style={{ backgroundColor: BEUI_SEG_TONES[i % BEUI_SEG_TONES.length] }}
              />
              <span className="truncate text-[var(--fg)]/88">{seg.label}</span>
              <span className="ml-auto font-mono tabular-nums text-[var(--muted)]">
                {formatCompactTok(seg.tokens)}
              </span>
            </li>
          ))}
          <li className="flex items-center gap-2 text-[11.5px] text-[var(--muted)]">
            <span className="size-2 shrink-0 rounded-full border border-[var(--border-strong)]" />
            <span>Free</span>
            <span className="ml-auto font-mono tabular-nums">{formatCompactTok(free)}</span>
          </li>
        </ul>
      </div>
    )
  },
  reactbits_context_meter: ({ used, limit, pct, segments, model }) => (
    <ReactBitsContextMeterMenu
      used={used}
      limit={limit}
      pct={pct}
      segments={segments}
      model={model}
    />
  ),
  orbui_context_meter: ({ used, limit, segments, model }) => (
    <div data-slot="orbui-context-meter-menu" className="flex flex-col gap-2.5 p-1">
      <OrbContextMeter
        used={used}
        total={limit}
        label={model ? `Context · ${model.split('/').pop()}` : 'Context'}
        className="w-full"
      />
      {segments.length > 0 ? (
        <ul className="space-y-1 px-1">
          {segments.map((seg, i) => (
            <li key={seg.key} className="flex items-center gap-2 text-[11.5px] text-fg">
              <span
                className="size-1.5 shrink-0 rounded-full"
                style={{ backgroundColor: BEUI_SEG_TONES[i % BEUI_SEG_TONES.length] }}
              />
              <span className="truncate text-fg-muted">{seg.label}</span>
              <span className="ml-auto font-mono text-[11px] tabular-nums text-fg">
                {formatCompactTok(seg.tokens)}
              </span>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  ),
}

export function ContextMeterMenuContent({
  used,
  limit,
  segments,
  model,
  menuStyle = 'detailed_breakdown',
}: {
  used: number
  limit: number
  segments: readonly ContextMeterSegmentItem[]
  model?: string
  menuStyle?: ContextMeterMenuStyleKey
}) {
  const safeLimit = Math.max(1, limit)
  const pct = Math.min(100, Math.round((used / safeLimit) * 100))
  const displayModel = formatCompactModelName(model)
  const renderer =
    CONTEXT_METER_MENU_RENDERERS[menuStyle] ?? CONTEXT_METER_MENU_RENDERERS.detailed_breakdown
  return (
    <div data-slot="context-meter-menu-body" data-menu-style={menuStyle}>
      {renderer({ used, limit: safeLimit, pct, segments, model: displayModel })}
    </div>
  )
}

export const ContextMeterControl = memo(function ContextMeterControl({
  used,
  limit,
  segments,
  model,
  triggerVariant = 'ring',
  menuStyle = 'detailed_breakdown',
  menuAnimation = 'transitions_dropdown',
  side = 'top',
  triggerClassName,
  menuClassName,
}: {
  used: number
  limit: number
  segments: readonly ContextMeterSegmentItem[]
  model?: string
  triggerVariant?: string
  menuStyle?: ContextMeterMenuStyleKey
  menuAnimation?: string
  side?: 'top' | 'bottom'
  triggerClassName?: string
  menuClassName?: string
}) {
  const safeLimit = Math.max(1, limit)
  const fraction = Math.max(0, Math.min(1, used / safeLimit))
  const pct = Math.min(100, Math.round(fraction * 100))
  const warn = fraction >= 0.8
  const critical = fraction >= 0.95

  const renderTrigger =
    CONTEXT_METER_TRIGGER_RENDERERS[triggerVariant] ?? CONTEXT_METER_TRIGGER_RENDERERS.ring

  return (
    <Popover>
      <PopoverTrigger asChild>
        {renderTrigger({
          used,
          limit: safeLimit,
          pct,
          fraction,
          warn,
          critical,
          segments,
          triggerClassName,
        })}
      </PopoverTrigger>
      <PopoverContent
        aria-label="Context window breakdown"
        side={side}
        align="end"
        sideOffset={8}
        collisionPadding={12}
        avoidCollisions={true}
        data-slot="context-meter-popover"
        data-composer-menu-anim={menuAnimation}
        className={cn(
          'w-72 max-h-[min(420px,var(--radix-popover-content-available-height))] overflow-y-auto p-0',
          menuClassName,
        )}
      >
        <ContextMeterMenuContent
          used={used}
          limit={safeLimit}
          segments={segments}
          model={model}
          menuStyle={menuStyle}
        />
      </PopoverContent>
    </Popover>
  )
})
