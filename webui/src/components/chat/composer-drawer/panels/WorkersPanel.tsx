'use client'

import { memo, useEffect, useState, type ReactNode } from 'react'
import { Clock, ExternalLink, Loader2, Square, Terminal } from 'lucide-react'
import {
  DrawerIconButton,
  DrawerMetaChip,
} from '@/components/chat/composer-drawer/primitives'
import {
  filterActiveDrawerWorkers,
  resolveWorkersDrawerVariant,
  type WorkersDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
import type { BackgroundJob, ComponentSlots, SubagentRecord } from '@/lib/types'
import { cn } from '@/lib/utils'

interface UnifiedWorkerItem {
  readonly id: string
  readonly kind: 'subagent' | 'job'
  readonly label: string
  readonly detail: string
  readonly startedAt: string
  readonly meta?: string
}

function formatElapsed(startedAt: string, nowMs: number): string {
  const startMs = Date.parse(startedAt)
  if (!Number.isFinite(startMs)) return 'live'
  const sec = Math.max(0, Math.floor((nowMs - startMs) / 1000))
  if (sec < 60) return `${sec}s`
  const mins = Math.floor(sec / 60)
  return `${mins}m ${sec % 60}s`
}

interface WorkersRenderProps {
  items: readonly UnifiedWorkerItem[]
  nowMs: number
  onInspectSubagent?: (id: string) => void
  onKillSubagent?: (id: string) => void
  onStopJob?: (id: string) => void
}

function WorkerStatusIcon({ kind }: { kind: UnifiedWorkerItem['kind'] }) {
  return kind === 'subagent' ? (
    <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
  ) : (
    <Terminal className="size-3.5 shrink-0 text-[var(--accent)]" />
  )
}

function WorkerRowsBody({
  items,
  nowMs,
  onInspectSubagent,
  onKillSubagent,
  onStopJob,
  divided = true,
}: WorkersRenderProps & { divided?: boolean }) {
  return (
    <div className={cn(divided ? 'divide-y divide-[var(--border)]/40' : 'flex flex-col gap-0.5')}>
      {items.map((w) => (
        <div
          key={w.id}
          className={cn(
            'flex h-[30px] items-center justify-between gap-2 text-[12px]',
            !divided &&
              '-mx-1.5 rounded-[var(--radius-sm)] px-1.5 transition-colors hover:bg-[var(--surface)]/65',
          )}
        >
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <WorkerStatusIcon kind={w.kind} />
            <span className="shrink-0 font-medium text-[var(--fg)]">{w.label}</span>
            <span className="min-w-0 truncate text-[var(--muted)]">{w.detail}</span>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
              {formatElapsed(w.startedAt, nowMs)}
            </span>
            {w.kind === 'subagent' && onInspectSubagent ? (
              <DrawerIconButton
                title="Open worker session"
                aria-label="Open worker session"
                onClick={() => onInspectSubagent(w.id)}
              >
                <ExternalLink className="size-3" />
              </DrawerIconButton>
            ) : null}
            {(w.kind === 'subagent' && onKillSubagent) || (w.kind === 'job' && onStopJob) ? (
              <DrawerIconButton
                accentHover
                title="Stop worker"
                aria-label="Stop worker"
                onClick={() =>
                  w.kind === 'subagent' ? onKillSubagent?.(w.id) : onStopJob?.(w.id)
                }
              >
                <Square className="size-2.5 fill-current" />
              </DrawerIconButton>
            ) : null}
          </div>
        </div>
      ))}
    </div>
  )
}

function WorkerCleanRowsBody(props: WorkersRenderProps) {
  return <WorkerRowsBody {...props} divided={false} />
}

function WorkerMonoBody({ items, nowMs, onInspectSubagent, onKillSubagent, onStopJob }: WorkersRenderProps) {
  return (
    <div className="flex flex-col gap-0.5 font-mono text-[11px]">
      {items.map((w) => (
        <div
          key={w.id}
          className="-mx-1.5 flex h-[26px] items-center justify-between gap-2 rounded-[var(--radius-sm)] px-1.5 transition-colors hover:bg-[var(--surface)]/65"
        >
          <div className="flex min-w-0 flex-1 items-center gap-1.5">
            <WorkerStatusIcon kind={w.kind} />
            <span className="shrink-0 font-medium text-[var(--fg)]">{w.label}</span>
            <span className="min-w-0 truncate text-[var(--muted)]">{w.detail}</span>
          </div>
          <div className="flex shrink-0 items-center gap-0.5">
            <span className="mr-1 text-[10px] tabular-nums text-[var(--muted)]">
              {formatElapsed(w.startedAt, nowMs)}
            </span>
            {w.kind === 'subagent' && onInspectSubagent ? (
              <DrawerIconButton
                title="Open worker session"
                aria-label="Open worker session"
                onClick={() => onInspectSubagent(w.id)}
              >
                <ExternalLink className="size-3" />
              </DrawerIconButton>
            ) : null}
            {(w.kind === 'subagent' && onKillSubagent) || (w.kind === 'job' && onStopJob) ? (
              <DrawerIconButton
                accentHover
                title="Stop worker"
                aria-label="Stop worker"
                onClick={() =>
                  w.kind === 'subagent' ? onKillSubagent?.(w.id) : onStopJob?.(w.id)
                }
              >
                <Square className="size-2.5 fill-current" />
              </DrawerIconButton>
            ) : null}
          </div>
        </div>
      ))}
    </div>
  )
}

function WorkerProgressBarsBody({ items, nowMs, onInspectSubagent, onKillSubagent, onStopJob }: WorkersRenderProps) {
  return (
    <div className="flex flex-col gap-2">
      {items.map((w) => (
        <div key={w.id} className="flex flex-col gap-1">
          <div className="flex items-center justify-between gap-2 text-[11.5px]">
            <div className="flex min-w-0 items-center gap-2">
              <WorkerStatusIcon kind={w.kind} />
              <span className="shrink-0 font-medium text-[var(--fg)]">{w.label}</span>
              <span className="min-w-0 truncate text-[var(--muted)]">{w.detail}</span>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              {w.meta ? <DrawerMetaChip>{w.meta}</DrawerMetaChip> : null}
              <DrawerMetaChip>
                <Clock className="size-2.5" />
                <span>{formatElapsed(w.startedAt, nowMs)}</span>
              </DrawerMetaChip>
              {w.kind === 'subagent' && onInspectSubagent ? (
                <DrawerIconButton
                  title="Open worker session"
                  aria-label="Open worker session"
                  onClick={() => onInspectSubagent(w.id)}
                >
                  <ExternalLink className="size-3" />
                </DrawerIconButton>
              ) : null}
              {(w.kind === 'subagent' && onKillSubagent) || (w.kind === 'job' && onStopJob) ? (
                <DrawerIconButton
                  accentHover
                  title="Stop worker"
                  aria-label="Stop worker"
                  onClick={() =>
                    w.kind === 'subagent' ? onKillSubagent?.(w.id) : onStopJob?.(w.id)
                  }
                >
                  <Square className="size-2.5 fill-current" />
                </DrawerIconButton>
              ) : null}
            </div>
          </div>
          <div className="h-[2px] w-full overflow-hidden rounded-full bg-[var(--border)]/55">
            <div className="h-full w-2/5 animate-pulse rounded-full bg-[var(--accent)]" />
          </div>
        </div>
      ))}
    </div>
  )
}

function WorkerTimelineRailBody(props: WorkersRenderProps) {
  return (
    <div className="border-l-2 border-[color-mix(in_srgb,var(--accent)_60%,transparent)] pl-3">
      <WorkerRowsBody {...props} divided={false} />
    </div>
  )
}

function WorkerCompactPillsBody({ items, nowMs, onInspectSubagent, onKillSubagent, onStopJob }: WorkersRenderProps) {
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      {items.map((w) => (
        <span
          key={w.id}
          className="inline-flex h-7 max-w-full items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-2.5 text-[11.5px] text-[var(--fg)]"
        >
          <Loader2 className="size-3 shrink-0 animate-spin text-[var(--accent)]" />
          <span className="truncate font-medium">{w.label}</span>
          <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {formatElapsed(w.startedAt, nowMs)}
          </span>
          {w.kind === 'subagent' && onInspectSubagent ? (
            <button
              type="button"
              title="Inspect worker"
              onClick={() => onInspectSubagent(w.id)}
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <ExternalLink className="size-3" />
            </button>
          ) : null}
          {(w.kind === 'subagent' && onKillSubagent) || (w.kind === 'job' && onStopJob) ? (
            <button
              type="button"
              title="Stop worker"
              onClick={() =>
                w.kind === 'subagent' ? onKillSubagent?.(w.id) : onStopJob?.(w.id)
              }
              className="cursor-pointer text-[var(--muted)] hover:text-[var(--accent)]"
            >
              <Square className="size-2.5 fill-current" />
            </button>
          ) : null}
        </span>
      ))}
    </div>
  )
}

const WORKERS_RENDERERS: Readonly<
  Record<WorkersDrawerVariant, (props: WorkersRenderProps) => ReactNode>
> = {
  drawer_worker_clean: WorkerCleanRowsBody,
  drawer_worker_mono: WorkerMonoBody,
  drawer_worker_rows: WorkerRowsBody,
  drawer_progress_bars: WorkerProgressBarsBody,
  drawer_timeline_rail: WorkerTimelineRailBody,
  drawer_compact_pills: WorkerCompactPillsBody,
}

export const WorkersPanel = memo(function WorkersPanel({
  subagents = [],
  backgroundJobs = [],
  chatSlot,
  onOpenSubagent,
  onKillSubagent,
  onStopJob,
}: {
  subagents?: readonly SubagentRecord[]
  backgroundJobs?: readonly BackgroundJob[]
  chatSlot?: ComponentSlots['chat_page']
  onOpenSubagent?: (id: string) => void
  onKillSubagent?: (id: string) => void
  onStopJob?: (id: string) => void
}) {
  const { activeSubagents, activeJobs } = filterActiveDrawerWorkers(subagents, backgroundJobs)
  const [nowMs, setNowMs] = useState(() => Date.now())

  useEffect(() => {
    if (activeSubagents.length === 0 && activeJobs.length === 0) return
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [activeJobs.length, activeSubagents.length])

  const items: UnifiedWorkerItem[] = [
    ...activeSubagents.map((sa) => ({
      id: sa.id,
      kind: 'subagent' as const,
      label: sa.role || 'Subagent',
      detail: sa.goal,
      startedAt: sa.started_at,
      meta: sa.tokens_used > 0 ? `${sa.tokens_used.toLocaleString()} tok` : undefined,
    })),
    ...activeJobs.map((j) => ({
      id: j.id,
      kind: 'job' as const,
      label: j.label || j.kind || 'Job',
      detail: j.command,
      startedAt: j.started_at,
      meta: j.pid ? `pid ${j.pid}` : undefined,
    })),
  ]

  if (items.length === 0) return null

  const variant = resolveWorkersDrawerVariant(
    chatSlot?.chatcn_subagent_variant || chatSlot?.chatcn_background_run_variant,
  )
  const Renderer = WORKERS_RENDERERS[variant]

  return (
    <div data-slot="drawer-workers-panel" data-workers-variant={variant} className="px-3.5 pb-2.5 pt-1">
      <Renderer
        items={items}
        nowMs={nowMs}
        onInspectSubagent={onOpenSubagent}
        onKillSubagent={onKillSubagent}
        onStopJob={onStopJob}
      />
    </div>
  )
})
