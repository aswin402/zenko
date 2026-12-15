/**
 * React Bits Micro Kit (`@react-bits/StatusMark-TS-TW`, `@react-bits/CallChip-TS-TW`,
 * `@react-bits/ContextMeter-TS-TW`) adapted to Zenko's strict 60/30/10 theme tokens.
 *
 * Zero hardcoded hex colors — every fill, border, tick, arc, and semantic tone
 * inherits live CSS variables (`--bg`, `--surface`, `--card`, `--border`, `--fg`,
 * `--muted`, `--accent`, `--warning`, `--destructive`) across dark & light modes.
 */
import { memo, useEffect, useState, type ReactNode } from 'react'
import { RotateCw } from 'lucide-react'
import { cn } from '@/lib/utils'

export type ReactBitsTaskStatus = 'idle' | 'running' | 'done' | 'error'

function formatChipMs(ms?: number): string {
  if (ms === undefined || !Number.isFinite(ms) || ms < 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)}s`
}

function formatCompactTokens(n: number): string {
  const v = Math.max(0, n)
  if (v < 1000) return `${Math.round(v)}`
  if (v < 1_000_000) {
    const k = v / 1000
    return `${k < 100 ? Number(k.toFixed(1)) : Math.round(k)}k`
  }
  const m = v / 1_000_000
  return `${m < 100 ? Number(m.toFixed(1)) : Math.round(m)}M`
}

/**
 * `@react-bits/StatusMark-TS-TW` — Compact circular SVG status glyph morphing
 * smoothly in place: idle dashed ring -> spinning circular progress arc ->
 * path-drawn circular check on done / animated cross on error.
 */
export const ReactBitsStatusMark = memo(function ReactBitsStatusMark({
  status,
  size = 18,
  className,
}: {
  status: ReactBitsTaskStatus
  size?: number
  className?: string
}) {
  const r = 6.5
  const circ = 2 * Math.PI * r

  return (
    <span
      data-slot="reactbits-status-mark"
      data-status={status}
      aria-label={`Status: ${status}`}
      className={cn('relative inline-flex shrink-0 items-center justify-center', className)}
      style={{ width: size, height: size }}
    >
      <svg
        width={size}
        height={size}
        viewBox="0 0 18 18"
        fill="none"
        aria-hidden="true"
        className="overflow-visible"
      >
        {status === 'idle' ? (
          <circle
            cx="9"
            cy="9"
            r={r}
            stroke="var(--border-strong)"
            strokeWidth="1.5"
            strokeDasharray="2.6 2.4"
            opacity="0.75"
          />
        ) : null}

        {status === 'running' ? (
          <>
            <circle
              cx="9"
              cy="9"
              r={r}
              stroke="var(--border-strong)"
              strokeWidth="1.6"
              opacity="0.35"
            />
            <circle
              cx="9"
              cy="9"
              r={r}
              stroke="var(--accent)"
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeDasharray={`${(circ * 0.34).toFixed(2)} ${(circ * 0.66).toFixed(2)}`}
              className="zenko-rb-status-arc"
            />
          </>
        ) : null}

        {status === 'done' ? (
          <g className="zenko-rb-status-ring">
            <circle
              cx="9"
              cy="9"
              r={r}
              fill="color-mix(in srgb, var(--accent) 16%, transparent)"
              stroke="var(--accent)"
              strokeWidth="1.5"
            />
            <path
              d="M6.1 9.2L8.1 11.2L12.1 7.1"
              stroke="var(--accent)"
              strokeWidth="1.65"
              strokeLinecap="round"
              strokeLinejoin="round"
              className="zenko-rb-status-check"
            />
          </g>
        ) : null}

        {status === 'error' ? (
          <g className="zenko-rb-status-ring">
            <circle
              cx="9"
              cy="9"
              r={r}
              fill="color-mix(in srgb, var(--destructive) 16%, transparent)"
              stroke="var(--destructive)"
              strokeWidth="1.5"
            />
            <path
              d="M6.6 6.6L11.4 11.4M11.4 6.6L6.6 11.4"
              stroke="var(--destructive)"
              strokeWidth="1.65"
              strokeLinecap="round"
              className="zenko-rb-status-check"
            />
          </g>
        ) : null}
      </svg>
    </span>
  )
})

/**
 * `@react-bits/CallChip-TS-TW` — Inline tool-call chip whose translucent
 * background fill wipes horizontally across as a live millisecond timer ticks,
 * resolving into a crisp accent wash on completion or a destructive shake on error.
 *
 * Supports:
 * - `mode="row"`: full clickable tool-header row chip (Tool Header variant).
 * - `mode="pill"`: compact trailing status chip (Tool Header Output & Status variant).
 */
export const ReactBitsCallChip = memo(function ReactBitsCallChip({
  status,
  label,
  target,
  durationMs,
  showDuration = true,
  mode = 'row',
  icon,
  trailing,
  onClick,
  onRetry,
  expanded,
  className,
}: {
  status: ReactBitsTaskStatus
  label?: string
  target?: string
  durationMs?: number
  showDuration?: boolean
  mode?: 'row' | 'pill'
  icon?: ReactNode
  trailing?: ReactNode
  onClick?: () => void
  onRetry?: () => void
  expanded?: boolean
  className?: string
}) {
  const [liveMs, setLiveMs] = useState<number>(durationMs ?? 0)

  useEffect(() => {
    if (status !== 'running') {
      if (durationMs !== undefined) setLiveMs(durationMs)
      return
    }
    const started = Date.now() - (durationMs ?? 0)
    const id = window.setInterval(() => {
      setLiveMs(Date.now() - started)
    }, 120)
    return () => window.clearInterval(id)
  }, [status, durationMs])

  const effectiveMs = status === 'running' ? (liveMs || durationMs || 420) : durationMs
  const durText = showDuration ? formatChipMs(effectiveMs) : ''
  const isRun = status === 'running'
  const isDone = status === 'done'
  const isErr = status === 'error'

  const washBg = isErr
    ? 'color-mix(in srgb, var(--destructive) 12%, transparent)'
    : isDone
      ? 'color-mix(in srgb, var(--accent) 11%, transparent)'
      : 'color-mix(in srgb, var(--accent) 14%, transparent)'

  const borderTone = isErr
    ? 'border-[var(--destructive)]/45'
    : isRun
      ? 'border-[var(--accent)]/45'
      : 'border-[var(--border)]/80 hover:border-[var(--border-strong)]'

  if (mode === 'pill') {
    const stateLabel = isRun ? 'Running' : isErr ? 'Failed' : 'Done'
    return (
      <span
        data-slot="reactbits-call-chip"
        data-mode="pill"
        data-status={status}
        className={cn(
          'relative inline-flex h-[22px] shrink-0 items-center gap-1.5 overflow-hidden rounded-full border bg-[var(--surface)]/80 px-2 font-mono text-[10.5px] leading-none tabular-nums transition-colors',
          borderTone,
          isErr && 'zenko-rb-callchip-shake text-[var(--destructive)]',
          !isErr && 'text-[var(--fg)]/85',
          className,
        )}
      >
        <span
          aria-hidden="true"
          className={cn(
            'pointer-events-none absolute inset-0',
            isRun && 'zenko-rb-callchip-wipe',
          )}
          style={{
            background: washBg,
            opacity: isRun ? 1 : isDone || isErr ? 0.72 : 0,
          }}
        />
        <span className="relative z-10 inline-flex items-center gap-1.5">
          <ReactBitsStatusMark status={status} size={13} />
          {durText ? (
            <span className={cn(isErr ? 'text-[var(--destructive)]' : 'text-[var(--muted)]')}>
              {durText}
            </span>
          ) : (
            <span>{stateLabel}</span>
          )}
        </span>
      </span>
    )
  }

  return (
    <div
      data-slot="reactbits-call-chip"
      data-mode="row"
      data-status={status}
      className={cn(
        'relative flex w-full min-w-0 items-center overflow-hidden rounded-[var(--radius-sm)] border bg-[var(--surface)]/65 transition-colors',
        borderTone,
        isErr && 'zenko-rb-callchip-shake',
        className,
      )}
    >
      {/* Translucent horizontal fill-wipe synchronized with running / done / error wash */}
      <span
        aria-hidden="true"
        className={cn(
          'pointer-events-none absolute inset-0',
          isRun && 'zenko-rb-callchip-wipe',
        )}
        style={{
          background: isRun
            ? `linear-gradient(90deg, ${washBg} 0%, color-mix(in srgb, var(--accent) 22%, transparent) 85%, transparent 100%)`
            : washBg,
          opacity: isRun ? 1 : isDone || isErr ? 0.52 : 0,
        }}
      />

      <button
        type="button"
        onClick={onClick}
        aria-expanded={expanded}
        className="relative z-10 flex w-full min-w-0 cursor-pointer items-center gap-2 px-2.5 py-1.5 text-left text-[12.5px] leading-5 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        {icon ? (
          <span className="flex shrink-0 items-center text-[var(--accent)]">{icon}</span>
        ) : (
          <ReactBitsStatusMark status={status} size={16} />
        )}

        {label ? (
          <span className="shrink-0 font-medium text-[var(--fg)]/90">
            {isRun ? `${label}…` : label}
          </span>
        ) : null}

        {target ? (
          <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--muted)]">
            {target}
          </span>
        ) : null}

        <span className="ml-auto inline-flex shrink-0 items-center gap-1.5">
          {trailing !== undefined ? (
            trailing
          ) : (
            <>
              {durText ? (
                <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
                  {durText}
                </span>
              ) : null}
              <ReactBitsStatusMark status={status} size={15} />
            </>
          )}
        </span>
      </button>

      {isErr && onRetry ? (
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation()
            onRetry()
          }}
          aria-label="Retry tool call"
          className="relative z-10 mr-1.5 inline-flex h-5 shrink-0 cursor-pointer items-center gap-1 rounded border border-[var(--destructive)]/40 bg-[var(--card)]/90 px-1.5 font-mono text-[10px] text-[var(--destructive)] transition-colors hover:bg-[var(--destructive)]/12"
        >
          <RotateCw className="size-2.5" />
          <span>Retry</span>
        </button>
      ) : null}
    </div>
  )
})

export interface ReactBitsContextSegment {
  key: string
  label: string
  tokens: number
}

const INSTRUMENT_TICKS = [0, 1, 2, 3, 4, 5, 6, 7] as const
const RULER_NOTCHES = Array.from({ length: 20 }, (_, i) => i)
const RB_SEGMENT_TONES = [
  'var(--accent)',
  'color-mix(in srgb, var(--accent) 68%, var(--fg))',
  'color-mix(in srgb, var(--fg) 46%, var(--surface))',
  'color-mix(in srgb, var(--muted) 72%, var(--surface))',
] as const

/**
 * `@react-bits/ContextMeter-TS-TW` — Precision micro-instrument trigger gauge
 * combining a circular micro-arc, 8-tick graduated occupancy bar, and tabular `%`.
 */
export const ReactBitsContextMeterTrigger = memo(function ReactBitsContextMeterTrigger({
  used,
  limit,
  pct,
  warn,
  critical,
  className,
}: {
  used: number
  limit: number
  pct: number
  warn: boolean
  critical: boolean
  className?: string
}) {
  const clampedPct = Math.max(0, Math.min(100, pct))
  const litTicks = Math.round((clampedPct / 100) * INSTRUMENT_TICKS.length)
  const tone = critical
    ? 'var(--destructive)'
    : warn
      ? 'var(--warning)'
      : 'var(--accent)'

  return (
    <button
      type="button"
      data-slot="reactbits-context-meter-trigger"
      data-variant="reactbits_context_meter"
      aria-label={`Context ${clampedPct}% used (${formatCompactTokens(used)} of ${formatCompactTokens(limit)} tokens)`}
      className={cn(
        'chatcn-focus inline-flex h-7 shrink-0 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2.5 font-mono text-[11px] tabular-nums text-[var(--fg)] transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--card)] data-[state=open]:border-[var(--accent)]/55',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="inline-flex h-3 items-end gap-[2px]"
      >
        {INSTRUMENT_TICKS.map((tick) => {
          const active = tick < litTicks
          const barHeight = 5 + Math.round((tick / (INSTRUMENT_TICKS.length - 1)) * 6)
          return (
            <span
              key={tick}
              className="w-[2px] rounded-full transition-colors"
              style={{
                height: `${barHeight}px`,
                backgroundColor: active
                  ? tone
                  : 'color-mix(in srgb, var(--border-strong) 70%, transparent)',
                opacity: active ? 0.95 : 0.45,
              }}
            />
          )
        })}
      </span>
      <span
        className={cn(
          'font-medium leading-none',
          critical ? 'text-[var(--destructive)]' : 'text-[var(--fg)]',
        )}
      >
        {clampedPct}%
      </span>
    </button>
  )
})

/**
 * `@react-bits/ContextMeter-TS-TW` — Instrument-grade portaled context breakdown
 * menu featuring pressure badge, 20-notch graduated ruler bar, per-tier shares &
 * remaining headroom footer.
 */
export const ReactBitsContextMeterMenu = memo(function ReactBitsContextMeterMenu({
  used,
  limit,
  pct,
  segments,
  model,
  className,
}: {
  used: number
  limit: number
  pct: number
  segments: readonly ReactBitsContextSegment[]
  model?: string
  className?: string
}) {
  const safeLimit = Math.max(1, limit)
  const clampedPct = Math.max(0, Math.min(100, pct))
  const remaining = Math.max(0, safeLimit - used)
  const warn = clampedPct >= 75 && clampedPct < 90
  const critical = clampedPct >= 90
  const pressureLabel = critical ? 'CRITICAL' : warn ? 'ELEVATED' : 'NOMINAL'
  const pressureTone = critical
    ? 'var(--destructive)'
    : warn
      ? 'var(--warning)'
      : 'var(--accent)'

  return (
    <div
      data-slot="reactbits-context-meter-menu"
      className={cn('p-3 text-xs text-[var(--fg)]', className)}
    >
      {/* Instrument header */}
      <div className="flex items-center justify-between gap-2">
        <span className="font-mono text-[10px] font-medium uppercase tracking-[0.12em] text-[var(--muted)]">
          Context Meter
        </span>
        <span
          className="inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 font-mono text-[9.5px] font-medium tracking-wider"
          style={{
            borderColor: `color-mix(in srgb, ${pressureTone} 40%, transparent)`,
            backgroundColor: `color-mix(in srgb, ${pressureTone} 10%, transparent)`,
            color: pressureTone,
          }}
        >
          <span
            className="size-1.5 rounded-full"
            style={{ backgroundColor: pressureTone }}
          />
          {pressureLabel}
        </span>
      </div>

      {/* Primary tabular readout */}
      <div className="mt-1.5 flex items-baseline justify-between gap-2">
        <span className="font-mono text-[18px] font-semibold leading-none tabular-nums text-[var(--fg)]">
          {clampedPct}%
        </span>
        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
          {formatCompactTokens(used)} / {formatCompactTokens(safeLimit)} tok
        </span>
      </div>

      {/* Graduated instrument ruler track with segmented occupancy */}
      <div className="mt-2.5">
        <div className="relative flex h-2.5 w-full overflow-hidden rounded-[4px] border border-[var(--border)]/80 bg-[var(--bg)]/80">
          {segments.map((seg, i) => {
            const widthPct = Math.min(100, (seg.tokens / safeLimit) * 100)
            return (
              <span
                key={seg.key}
                className="h-full transition-[width] duration-300"
                style={{
                  width: `${widthPct}%`,
                  backgroundColor: RB_SEGMENT_TONES[i % RB_SEGMENT_TONES.length],
                }}
              />
            )
          })}
          {/* Crisp 20-notch hairline ruler overlay */}
          <span
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 flex justify-between px-[3px]"
          >
            {RULER_NOTCHES.map((n) => (
              <span
                key={n}
                className={cn(
                  'w-px self-end',
                  n % 5 === 0 ? 'h-full opacity-35' : 'h-1/2 opacity-20',
                )}
                style={{ backgroundColor: 'var(--bg)' }}
              />
            ))}
          </span>
        </div>
        <div className="mt-1 flex justify-between font-mono text-[9px] tabular-nums text-[var(--muted)]/65">
          <span>0%</span>
          <span>50%</span>
          <span>100%</span>
        </div>
      </div>

      {/* Per-tier occupancy rows */}
      {segments.length > 0 ? (
        <ul className="mt-2.5 space-y-1.5 border-t border-[var(--border)]/65 pt-2.5">
          {segments.map((seg, i) => {
            const sharePct = Math.round((seg.tokens / safeLimit) * 100)
            return (
              <li key={seg.key} className="flex items-center gap-2 text-[11.5px]">
                <span
                  className="h-2 w-1.5 shrink-0 rounded-[2px]"
                  style={{ backgroundColor: RB_SEGMENT_TONES[i % RB_SEGMENT_TONES.length] }}
                />
                <span className="min-w-0 flex-1 truncate text-[var(--fg)]/88">
                  {seg.label}
                </span>
                <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]/75">
                  {sharePct}%
                </span>
                <span className="w-12 text-right font-mono text-[11px] tabular-nums text-[var(--fg)]">
                  {formatCompactTokens(seg.tokens)}
                </span>
              </li>
            )
          })}
        </ul>
      ) : null}

      {/* Headroom & model footer */}
      <div className="mt-2.5 flex items-center justify-between gap-2 border-t border-[var(--border)]/65 pt-2 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
        <span>Free {formatCompactTokens(remaining)}</span>
        {model ? <span className="truncate text-[var(--fg)]/75">{model}</span> : null}
      </div>
    </div>
  )
})
