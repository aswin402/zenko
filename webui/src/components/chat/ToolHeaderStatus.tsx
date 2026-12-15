/**
 * Independent Trailing Tool Header Output & Status Indicator (`chatcn_tool_status`).
 *
 * Decouples the right-side execution status glyph + latency readout (`412ms ✓`,
 * React Bits StatusMark circular morph, React Bits CallChip fill-wipe pill,
 * ChatCN RunStatus, tinted pill, status dot, duration-only, or hidden) from the
 * clickable Tool Header row style so users can freely mix any header with any
 * trailing output style and customize its border, radius, and background independently.
 */
import { memo, type ReactNode } from 'react'
import { Check, CircleX } from 'lucide-react'
import { cn } from '@/lib/utils'
import type { ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import {
  ReactBitsCallChip,
  ReactBitsStatusMark,
  type ReactBitsTaskStatus,
} from '@/components/reactbits/ReactBitsMicroKit'

export type ToolStatusStyleKey =
  | 'duration_check'
  | 'reactbits_status_mark'
  | 'reactbits_call_chip'
  | 'chatcn_run_status'
  | 'chatcn_run_status_plain'
  | 'status_pill'
  | 'dot_duration'
  | 'duration_only'
  | 'hidden'

const LEGACY_RUN_STATUS_TOOL_VARIANTS = new Set([
  'inline_run_status',
  'inline_aui_run_status',
  'beui_aui_run_status',
])

export function resolveEffectiveToolStatusStyle(
  chatSlot?: ComponentSlots['chat_page'],
  rawToolVariant?: string,
): ToolStatusStyleKey {
  const configured = chatSlot?.chatcn_tool_status_style
  if (configured && configured !== 'duration_check') {
    return configured
  }
  if (rawToolVariant && LEGACY_RUN_STATUS_TOOL_VARIANTS.has(rawToolVariant)) {
    return 'chatcn_run_status'
  }
  return configured || 'duration_check'
}

function formatStatusDuration(ms?: number): string {
  if (ms === undefined || !Number.isFinite(ms) || ms < 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)}s`
}

interface StatusRenderCtx {
  status: ReactBitsTaskStatus
  durationMs?: number
  durLabel: string
  showDuration: boolean
  chromeClass: string
}

const TOOL_STATUS_RENDERERS: Readonly<
  Record<Exclude<ToolStatusStyleKey, 'hidden'>, (ctx: StatusRenderCtx) => ReactNode>
> = {
  duration_check: ({ status, durLabel, chromeClass }) => {
    const isRun = status === 'running'
    const isErr = status === 'error'
    return (
      <span
        data-slot="tool-header-status"
        data-status-style="duration_check"
        data-status={status}
        className={cn('inline-flex shrink-0 items-center gap-1.5', chromeClass)}
      >
        {durLabel ? (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/70">
            {durLabel}
          </span>
        ) : null}
        {isRun ? (
          <span className="size-1.5 rounded-full bg-[var(--accent)] animate-pulse" />
        ) : isErr ? (
          <CircleX aria-hidden="true" className="size-3.5 text-[var(--destructive)]" />
        ) : (
          <Check aria-hidden="true" className="size-3.5 text-[var(--accent)]/85" />
        )}
      </span>
    )
  },

  reactbits_status_mark: ({ status, durLabel, chromeClass }) => (
    <span
      data-slot="tool-header-status"
      data-status-style="reactbits_status_mark"
      data-status={status}
      className={cn('inline-flex shrink-0 items-center gap-1.5', chromeClass)}
    >
      {durLabel ? (
        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
          {durLabel}
        </span>
      ) : null}
      <ReactBitsStatusMark status={status} size={17} />
    </span>
  ),

  reactbits_call_chip: ({ status, durationMs, showDuration, chromeClass }) => (
    <span
      data-slot="tool-header-status"
      data-status-style="reactbits_call_chip"
      data-status={status}
      className="inline-flex shrink-0 items-center"
    >
      <ReactBitsCallChip
        mode="pill"
        status={status}
        durationMs={durationMs}
        showDuration={showDuration}
        className={chromeClass}
      />
    </span>
  ),

  chatcn_run_status: ({ status, durationMs, showDuration, chromeClass }) => (
    <span
      data-slot="tool-header-status"
      data-status-style="chatcn_run_status"
      data-status={status}
      className="inline-flex shrink-0 items-center"
    >
      <RunStatus
        status={status === 'running' ? 'running' : status === 'error' ? 'failed' : 'done'}
        label={status === 'running' ? 'Working' : undefined}
        durationMs={durationMs}
        showElapsed={showDuration}
        variant="badge"
        className={cn('h-5 text-[11px]', chromeClass)}
      />
    </span>
  ),

  chatcn_run_status_plain: ({ status, durationMs, showDuration, chromeClass }) => (
    <span
      data-slot="tool-header-status"
      data-status-style="chatcn_run_status_plain"
      data-status={status}
      className="inline-flex shrink-0 items-center"
    >
      <RunStatus
        status={status === 'running' ? 'running' : status === 'error' ? 'failed' : 'done'}
        label={status === 'running' ? 'Working' : undefined}
        durationMs={durationMs}
        showElapsed={showDuration}
        variant="plain"
        className={cn('h-5 text-[11px]', chromeClass)}
      />
    </span>
  ),

  status_pill: ({ status, durLabel, chromeClass }) => {
    const isRun = status === 'running'
    const isErr = status === 'error'
    return (
      <span
        data-slot="tool-header-status"
        data-status-style="status_pill"
        data-status={status}
        className={cn(
          'inline-flex h-5 shrink-0 items-center gap-1.5 rounded-full border px-2 font-mono text-[10.5px] tabular-nums',
          isErr
            ? 'border-[var(--destructive)]/40 bg-[var(--destructive)]/10 text-[var(--destructive)]'
            : isRun
              ? 'border-[var(--accent)]/40 bg-[var(--accent)]/10 text-[var(--accent)]'
              : 'border-[var(--border)] bg-[var(--surface)]/80 text-[var(--muted)]',
          chromeClass,
        )}
      >
        {isRun ? (
          <span className="size-1.5 rounded-full bg-[var(--accent)] animate-pulse" />
        ) : isErr ? (
          <CircleX aria-hidden="true" className="size-3 text-[var(--destructive)]" />
        ) : (
          <Check aria-hidden="true" className="size-3 text-[var(--accent)]" />
        )}
        <span>{durLabel || (isRun ? 'Working' : isErr ? 'Failed' : 'Done')}</span>
      </span>
    )
  },

  dot_duration: ({ status, durLabel, chromeClass }) => {
    const isRun = status === 'running'
    const isErr = status === 'error'
    return (
      <span
        data-slot="tool-header-status"
        data-status-style="dot_duration"
        data-status={status}
        className={cn('inline-flex shrink-0 items-center gap-1.5', chromeClass)}
      >
        {durLabel ? (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/70">
            {durLabel}
          </span>
        ) : null}
        <span
          aria-hidden="true"
          className={cn(
            'size-2 shrink-0 rounded-full',
            isRun
              ? 'animate-pulse bg-[var(--accent)] shadow-[0_0_6px_var(--accent)]'
              : isErr
                ? 'bg-[var(--destructive)] shadow-[0_0_6px_var(--destructive)]'
                : 'bg-[var(--accent)]/85',
          )}
        />
      </span>
    )
  },

  duration_only: ({ status, durLabel, chromeClass }) =>
    durLabel ? (
      <span
        data-slot="tool-header-status"
        data-status-style="duration_only"
        data-status={status}
        className={cn(
          'inline-flex shrink-0 items-center font-mono text-[11px] tabular-nums text-[var(--muted)]/65',
          chromeClass,
        )}
      >
        {durLabel}
      </span>
    ) : null,
}

export const ToolHeaderStatusIndicator = memo(function ToolHeaderStatusIndicator({
  status,
  durationMs,
  chatSlot,
  rawToolVariant,
  showDurationsOverride,
  className,
}: {
  status: ReactBitsTaskStatus
  durationMs?: number
  chatSlot?: ComponentSlots['chat_page']
  rawToolVariant?: string
  showDurationsOverride?: boolean
  className?: string
}) {
  const effectiveStyle = resolveEffectiveToolStatusStyle(chatSlot, rawToolVariant)
  if (effectiveStyle === 'hidden') return null

  const showDuration =
    showDurationsOverride !== undefined
      ? showDurationsOverride
      : chatSlot?.chatcn_tool_status_show_duration !== false &&
        chatSlot?.agent_tree_show_durations !== false

  const durLabel = showDuration ? formatStatusDuration(durationMs) : ''
  const padIfStyled =
    effectiveStyle === 'duration_check' ||
    effectiveStyle === 'reactbits_status_mark' ||
    effectiveStyle === 'dot_duration' ||
    effectiveStyle === 'duration_only'
      ? 'px-1.5 py-0.5'
      : undefined
  const chromeClass = cn(
    resolveComponentChrome(chatSlot, 'tool_status', { padIfStyled }),
    className,
  )

  const renderer =
    TOOL_STATUS_RENDERERS[effectiveStyle] ?? TOOL_STATUS_RENDERERS.duration_check

  return (
    <>
      {renderer({
        status,
        durationMs,
        durLabel,
        showDuration,
        chromeClass,
      })}
    </>
  )
})
