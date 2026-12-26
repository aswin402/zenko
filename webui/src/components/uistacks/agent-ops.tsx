import { useState } from 'react'
import { motion } from 'motion/react'
import {
  Activity,
  Bot,
  CalendarCheck,
  ChevronDown,
  ChevronUp,
  Circle,
  CircleX,
  Clock,
  Layers,
  ListChecks,
  LoaderCircle,
  PlayIcon,
  Plus,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Terminal,
  Trash2,
  Wrench,
  Zap,
} from 'lucide-react'
import { formatCompactTokens } from '@/lib/api'
import type {
  CronJob,
  McpServerStatus,
  RewindMode,
  SessionTask,
  SubagentRecord,
  WorkspaceCheckpoint,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { DrawnCheck, UISTACKS_SPRING, useUiStacksReduce } from './chat-primitives'

const FOCUS_RING =
  'outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60 focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg)]'

// ─── 15. Plan Card ────────────────────────────────────────────────────────────

export function UiStacksPlanCard({
  title = 'Execution Plan',
  tasks,
  defaultOpen = true,
  className,
}: {
  title?: string
  tasks: readonly SessionTask[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const reduce = useUiStacksReduce()
  if (tasks.length === 0) return null

  const doneCount = tasks.filter((t) => t.status === 'done').length
  const pct = Math.round((doneCount / tasks.length) * 100)

  return (
    <div
      data-uistacks="plan-card"
      className={cn(
        'w-full overflow-hidden rounded-[15px] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full cursor-pointer items-center justify-between gap-2.5 px-3.5 py-2.5 text-left hover:bg-[var(--card)]/40"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="grid size-6 shrink-0 place-items-center rounded-[8px] border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]">
            <ListChecks size={13} />
          </span>
          <span className="truncate text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-px font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {doneCount}/{tasks.length}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <span className="font-mono text-[10.5px] tabular-nums text-[var(--accent)]">{pct}%</span>
          <ChevronDown
            size={14}
            className={cn('text-[var(--muted)] transition-transform', open && 'rotate-180')}
          />
        </div>
      </button>

      <div className="h-[2px] w-full bg-[var(--border)]/70">
        <motion.div
          className="h-full bg-[var(--accent)]"
          initial={false}
          animate={{ width: `${pct}%` }}
          transition={reduce ? { duration: 0 } : UISTACKS_SPRING}
        />
      </div>

      {open && (
        <ol className="flex flex-col divide-y divide-[var(--border)]/50 px-3.5 py-1">
          {tasks.map((task, idx) => {
            const done = task.status === 'done'
            const active = task.status === 'in_progress'
            const failed = task.status === 'failed'
            return (
              <li key={task.id} className="flex items-start gap-2.5 py-2">
                <span
                  className={cn(
                    'mt-0.5 grid size-5 shrink-0 place-items-center rounded-full border font-mono text-[10px]',
                    done
                      ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                      : active
                        ? 'border-[var(--accent)] text-[var(--accent)]'
                        : failed
                          ? 'border-[var(--destructive)] text-[var(--destructive)]'
                          : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                  )}
                >
                  {done ? (
                    <DrawnCheck reduce={reduce} size={11} />
                  ) : active ? (
                    <LoaderCircle size={11} className="animate-spin" />
                  ) : (
                    idx + 1
                  )}
                </span>
                <div className="min-w-0 flex-1">
                  <p
                    className={cn(
                      'text-[12.5px] leading-snug [overflow-wrap:anywhere]',
                      done ? 'text-[var(--muted)] line-through' : 'font-medium text-[var(--fg)]',
                    )}
                  >
                    {task.title}
                  </p>
                  {task.active_label && active && (
                    <p className="mt-0.5 font-mono text-[10.5px] text-[var(--accent)]">
                      {task.active_label}
                    </p>
                  )}
                </div>
                <span className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--bg)] px-1.5 py-px font-mono text-[9.5px] uppercase text-[var(--muted)]">
                  {task.status.replace('_', ' ')}
                </span>
              </li>
            )
          })}
        </ol>
      )}
    </div>
  )
}

// ─── 16. Checks List ──────────────────────────────────────────────────────────

export function UiStacksChecksList({
  title = 'Verification Checks',
  tasks,
  className,
}: {
  title?: string
  tasks: readonly SessionTask[]
  className?: string
}) {
  const reduce = useUiStacksReduce()
  if (tasks.length === 0) return null
  const passed = tasks.filter((t) => t.status === 'done').length
  const failed = tasks.filter((t) => t.status === 'failed').length

  return (
    <div
      data-uistacks="checks-list"
      className={cn(
        'w-full rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3',
        className,
      )}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          {title}
        </span>
        <span className="font-mono text-[10.5px] tabular-nums text-[var(--fg)]">
          {passed}/{tasks.length} passed
          {failed > 0 ? ` · ${failed} failed` : ''}
        </span>
      </div>
      <ul className="flex flex-col gap-1.5">
        {tasks.map((t) => {
          const done = t.status === 'done'
          const running = t.status === 'in_progress'
          const err = t.status === 'failed'
          return (
            <li
              key={t.id}
              className="flex items-center gap-2 rounded-[9px] border border-[var(--border)]/70 bg-[var(--bg)]/60 px-2.5 py-1.5 text-[12px]"
            >
              {done ? (
                <span className="grid size-4 shrink-0 place-items-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)]">
                  <DrawnCheck reduce={reduce} size={10} />
                </span>
              ) : running ? (
                <LoaderCircle size={14} className="shrink-0 animate-spin text-[var(--accent)]" />
              ) : err ? (
                <CircleX size={14} className="shrink-0 text-[var(--destructive)]" />
              ) : (
                <Circle size={13} className="shrink-0 text-[var(--muted)]" />
              )}
              <span
                className={cn(
                  'min-w-0 flex-1 truncate',
                  done ? 'text-[var(--fg)]' : err ? 'text-[var(--destructive)]' : 'text-[var(--muted)]',
                )}
              >
                {t.title}
              </span>
              <span className="shrink-0 font-mono text-[10px] text-[var(--muted)]">
                {done ? 'pass' : running ? 'running' : err ? 'fail' : 'queued'}
              </span>
            </li>
          )
        })}
      </ul>
    </div>
  )
}

// ─── 17. Restore Points ───────────────────────────────────────────────────────

export function UiStacksRestorePoints({
  checkpoints,
  turnCheckpointId = null,
  rewindMode,
  onRewindModeChange,
  overwriteManual,
  onOverwriteManualChange,
  onInspect,
  selectedCpId,
  onRewind,
  rewinding = false,
  className,
}: {
  checkpoints: readonly WorkspaceCheckpoint[]
  turnCheckpointId?: string | null
  rewindMode: RewindMode
  onRewindModeChange: (m: RewindMode) => void
  overwriteManual: boolean
  onOverwriteManualChange: (next: boolean) => void
  onInspect?: (cpId: string) => void
  selectedCpId?: string | null
  onRewind: (cpId: string) => void
  rewinding?: boolean
  className?: string
}) {
  return (
    <div data-uistacks="restore-points" className={cn('flex flex-col gap-2.5', className)}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="inline-flex rounded-full border border-[var(--border)] bg-[var(--bg)] p-0.5">
          {(
            [
              ['code_and_conversation', 'Code + Chat'],
              ['code_only', 'Code'],
              ['conversation_only', 'Chat'],
            ] as const
          ).map(([m, label]) => (
            <button
              key={m}
              type="button"
              onClick={() => onRewindModeChange(m)}
              className={cn(
                'cursor-pointer rounded-full px-2.5 py-0.5 font-mono text-[10px] transition-colors',
                rewindMode === m
                  ? 'bg-[var(--accent)] font-semibold text-[var(--primary-fg)]'
                  : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {label}
            </button>
          ))}
        </div>

        <label className="inline-flex cursor-pointer items-center gap-1.5 font-mono text-[10px] text-[var(--muted)]">
          <input
            type="checkbox"
            checked={overwriteManual}
            onChange={(e) => onOverwriteManualChange(e.target.checked)}
            className="accent-[var(--accent)]"
          />
          Force overwrite
        </label>
      </div>

      <ol className="relative flex flex-col gap-1.5 border-l border-[var(--border)] pl-3">
        {checkpoints.map((cp) => {
          const isTurn = cp.id === turnCheckpointId
          const isSelected = cp.id === selectedCpId
          const label = cp.label.startsWith('Before: ') ? cp.label.slice(8) : cp.label
          return (
            <li
              key={cp.id}
              className={cn(
                'relative rounded-[11px] border p-2.5 transition-colors',
                isSelected || isTurn
                  ? 'border-[var(--accent)]/50 bg-[var(--card)]'
                  : 'border-[var(--border)]/80 bg-[var(--bg)]/65 hover:border-[var(--border-strong)]',
              )}
            >
              <span
                className="absolute -left-[17px] top-3.5 size-2 rounded-full border border-[var(--bg)]"
                style={{ backgroundColor: isTurn ? 'var(--accent)' : 'var(--muted)' }}
              />
              <div className="flex items-start justify-between gap-2">
                <button
                  type="button"
                  onClick={() => onInspect?.(cp.id)}
                  className="min-w-0 flex-1 cursor-pointer text-left"
                >
                  <p className="truncate text-[12px] font-medium text-[var(--fg)]">{label}</p>
                  <p className="mt-0.5 font-mono text-[10px] text-[var(--muted)]">
                    {cp.changed_files.length} file{cp.changed_files.length === 1 ? '' : 's'}
                    {isTurn ? ' · This turn' : ''}
                  </p>
                </button>
                <button
                  type="button"
                  disabled={rewinding}
                  onClick={() => onRewind(cp.id)}
                  className={cn(
                    'inline-flex h-6 shrink-0 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[10px] font-medium text-[var(--fg)] hover:border-[var(--accent)] hover:text-[var(--accent)] disabled:opacity-45',
                    FOCUS_RING,
                  )}
                >
                  <RotateCcw size={10.5} />
                  Restore
                </button>
              </div>
            </li>
          )
        })}
      </ol>
    </div>
  )
}

// ─── 18 & 19. Scheduled Task & Run Schedule (Cron Jobs UI) ────────────────────

export function UiStacksScheduledTask({
  job,
  onToggle,
  onRunNow,
  onDelete,
}: {
  job: CronJob
  onToggle: (job: CronJob) => void
  onRunNow: (id: string) => void
  onDelete: (id: string) => void
}) {
  return (
    <div data-uistacks="scheduled-task" className="group rounded-[15px] border border-[var(--border)] bg-[var(--surface)] p-4 transition-colors hover:border-[var(--border-strong)]">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <span
            className={cn(
              'grid size-9 shrink-0 place-items-center rounded-[11px] border',
              job.enabled
                ? 'border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted)]',
            )}
          >
            <CalendarCheck size={16} />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h4 className="truncate text-[14px] font-semibold text-[var(--fg)]">{job.name}</h4>
              <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] uppercase text-[var(--muted)]">
                {job.kind}
              </span>
              <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10.5px] text-[var(--accent)]">
                {job.cron_expr}
              </span>
              <span
                className={cn(
                  'inline-flex items-center gap-1 rounded-full px-2 py-0.5 font-mono text-[10px]',
                  job.enabled
                    ? 'bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)]'
                    : 'bg-[var(--card)] text-[var(--muted)]',
                )}
              >
                <span
                  className="size-1.5 rounded-full"
                  style={{ backgroundColor: job.enabled ? 'var(--accent)' : 'var(--muted)' }}
                />
                {job.enabled ? 'Scheduled' : 'Paused'}
              </span>
            </div>
            <p className="mt-1 line-clamp-2 text-[12.5px] leading-relaxed text-[var(--muted)]">
              {job.workflow_slug
                ? `zenko://workflows/${job.workflow_slug}`
                : job.script_path
                  ? `hub:scripts/${job.script_path}`
                  : job.prompt}
            </p>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => onToggle(job)}
            aria-label={job.enabled ? `Pause ${job.name}` : `Enable ${job.name}`}
            className={cn(
              'inline-flex h-7 cursor-pointer items-center rounded-full border px-2.5 font-mono text-[10.5px] font-medium transition-colors',
              FOCUS_RING,
              job.enabled
                ? 'border-[var(--border)] bg-[var(--card)] text-[var(--fg)] hover:border-[var(--accent)]/50'
                : 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]',
            )}
          >
            {job.enabled ? 'Pause' : 'Resume'}
          </button>
          <button
            type="button"
            onClick={() => onRunNow(job.id)}
            className={cn(
              'inline-flex h-7 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-3 text-[11.5px] font-medium text-[var(--primary-fg)] hover:opacity-92',
              FOCUS_RING,
            )}
          >
            <PlayIcon size={11} />
            Run
          </button>
          <button
            type="button"
            aria-label={`Delete ${job.name}`}
            onClick={() => onDelete(job.id)}
            className="grid size-7 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] hover:border-[var(--destructive)]/50 hover:text-[var(--destructive)]"
          >
            <Trash2 size={12.5} />
          </button>
        </div>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-[var(--border)]/65 pt-2.5 font-mono text-[10.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1">
          <Clock size={11} />
          Next: {job.next_run_at ? new Date(job.next_run_at).toLocaleString() : 'idle'}
        </span>
        {job.last_status && (
          <span className="inline-flex items-center gap-1 text-[var(--fg)]">
            <Activity size={11} className="text-[var(--accent)]" />
            Last: {job.last_status}
          </span>
        )}
      </div>
    </div>
  )
}

const WEEK_DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const

function parseActiveDays(schedule: string): boolean[] {
  const parts = schedule.trim().split(/\s+/)
  const dow = parts[4] || '*'
  if (dow === '*' || dow === '?') return WEEK_DAYS.map(() => true)
  if (dow.includes('1-5')) return [true, true, true, true, true, false, false]
  return WEEK_DAYS.map((_, idx) => dow.includes(String((idx + 1) % 7)))
}

export function UiStacksRunSchedule({
  job,
  onToggle,
  onRunNow,
  onDelete,
}: {
  job: CronJob
  onToggle: (job: CronJob) => void
  onRunNow: (id: string) => void
  onDelete: (id: string) => void
}) {
  const activeDays = parseActiveDays(job.cron_expr)
  return (
    <div data-uistacks="run-schedule" className="rounded-[15px] border border-[var(--border)] bg-[var(--surface)] p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <span
              className="size-2 shrink-0 rounded-full"
              style={{ backgroundColor: job.enabled ? 'var(--accent)' : 'var(--muted)' }}
            />
            <h4 className="truncate text-[13.5px] font-semibold text-[var(--fg)]">{job.name}</h4>
            <span className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-[var(--muted)]">
              {job.kind}
            </span>
            <code className="rounded bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--accent)]">
              {job.cron_expr}
            </code>
          </div>
          <p className="mt-1 truncate text-[12px] text-[var(--muted)]">
            {job.workflow_slug
              ? `zenko://workflows/${job.workflow_slug}`
              : job.script_path
                ? `hub:scripts/${job.script_path}`
                : job.prompt}
          </p>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => onToggle(job)}
            className="h-7 cursor-pointer rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 font-mono text-[10.5px] text-[var(--fg)]"
          >
            {job.enabled ? 'Active' : 'Paused'}
          </button>
          <button
            type="button"
            onClick={() => onRunNow(job.id)}
            className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 text-[11px] font-medium text-[var(--primary-fg)]"
          >
            <PlayIcon size={10.5} />
            Run now
          </button>
          <button
            type="button"
            aria-label={`Delete ${job.name}`}
            onClick={() => onDelete(job.id)}
            className="grid size-7 cursor-pointer place-items-center rounded-full border border-[var(--border)] text-[var(--muted)] hover:text-[var(--destructive)]"
          >
            <Trash2 size={12} />
          </button>
        </div>
      </div>

      <div className="mt-3 grid grid-cols-7 gap-1.5">
        {WEEK_DAYS.map((day, idx) => {
          const lit = job.enabled && activeDays[idx]
          return (
            <div
              key={day}
              className={cn(
                'flex flex-col items-center gap-1 rounded-[9px] border py-1.5 font-mono text-[10px]',
                lit
                  ? 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] text-[var(--fg)]'
                  : 'border-[var(--border)]/70 bg-[var(--bg)]/60 text-[var(--muted)]/70',
              )}
            >
              <span>{day}</span>
              <span
                className="h-1 w-4 rounded-full"
                style={{ backgroundColor: lit ? 'var(--accent)' : 'var(--border)' }}
              />
            </div>
          )
        })}
      </div>

      <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 font-mono text-[10px] text-[var(--muted)]">
        <span>Next run: {job.next_run_at ? new Date(job.next_run_at).toLocaleString() : '—'}</span>
        <span>Status: {job.last_status || (job.enabled ? 'ready' : 'paused')}</span>
      </div>
    </div>
  )
}

// ─── 20. Agent Roster ─────────────────────────────────────────────────────────

export function UiStacksAgentRoster({
  subagents,
  style = 'uistacks_agent_roster',
  className,
}: {
  subagents: readonly SubagentRecord[]
  style?: 'uistacks_agent_roster' | 'compact_cards' | 'minimal_rows'
  className?: string
}) {
  if (subagents.length === 0) {
    return (
      <div className="rounded-[12px] border border-[var(--border)] bg-[var(--bg)]/60 px-3 py-2.5 font-mono text-[11.5px] text-[var(--muted)]">
        No subagents spawned yet. Multi-agent delegations appear here in real time.
      </div>
    )
  }

  if (style === 'minimal_rows') {
    return (
      <div className={cn('flex flex-col divide-y divide-[var(--border)]/60', className)}>
        {subagents.map((sa) => (
          <div key={sa.id} className="flex items-center justify-between gap-2 py-2 font-mono text-[11.5px]">
            <div className="flex min-w-0 items-center gap-2">
              <span
                className="size-1.5 shrink-0 rounded-full"
                style={{ backgroundColor: sa.status === 'running' ? 'var(--accent)' : 'var(--muted)' }}
              />
              <span className="font-semibold text-[var(--fg)]">{sa.role}</span>
              <span className="truncate text-[var(--muted)]">{sa.goal}</span>
            </div>
            <span className="shrink-0 text-[var(--muted)]">
              {sa.status} · {formatCompactTokens(sa.tokens_used)} tok
            </span>
          </div>
        ))}
      </div>
    )
  }

  if (style === 'compact_cards') {
    return (
      <div className={cn('grid grid-cols-1 gap-2 sm:grid-cols-2', className)}>
        {subagents.map((sa) => (
          <div
            key={sa.id}
            className="rounded-[10px] border border-[var(--border)] bg-[var(--card)]/70 p-2.5"
          >
            <div className="flex items-center justify-between gap-1.5">
              <span className="truncate font-mono text-[11px] font-semibold text-[var(--fg)]">
                {sa.role}
              </span>
              <span className="font-mono text-[10px] text-[var(--accent)]">{sa.status}</span>
            </div>
            <p className="mt-1 line-clamp-2 text-[11.5px] text-[var(--muted)]">{sa.goal}</p>
          </div>
        ))}
      </div>
    )
  }

  return (
    <div data-uistacks="agent-roster" className={cn('grid grid-cols-1 gap-2.5 md:grid-cols-2', className)}>
      {subagents.map((sa) => {
        const running = sa.status === 'running'
        return (
          <div
            key={sa.id}
            className="flex flex-col gap-2 rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3.5"
          >
            <div className="flex items-start justify-between gap-2">
              <div className="flex min-w-0 items-center gap-2.5">
                <span
                  className={cn(
                    'grid size-8 shrink-0 place-items-center rounded-[10px] border',
                    running
                      ? 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--card)] text-[var(--fg)]',
                  )}
                >
                  <Bot size={15} />
                </span>
                <div className="min-w-0">
                  <p className="truncate text-[13px] font-semibold text-[var(--fg)]">{sa.role}</p>
                  <p className="truncate font-mono text-[10px] text-[var(--muted)]">
                    depth {sa.depth} · {sa.model || 'inherited model'}
                  </p>
                </div>
              </div>
              <span
                className={cn(
                  'inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[10px]',
                  running
                    ? 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)]'
                    : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
                )}
              >
                <span
                  className={cn('size-1.5 rounded-full', running && 'animate-pulse')}
                  style={{ backgroundColor: running ? 'var(--accent)' : 'var(--muted)' }}
                />
                {sa.status}
              </span>
            </div>

            <p className="line-clamp-2 text-[12px] leading-relaxed text-[var(--muted)]">
              {sa.goal}
            </p>

            <div className="flex items-center justify-between gap-2 border-t border-[var(--border)]/60 pt-2 font-mono text-[10px] text-[var(--muted)]">
              <span>{formatCompactTokens(sa.tokens_used)} tok</span>
              <span>${sa.cost_usd.toFixed(4)}</span>
            </div>
          </div>
        )
      })}
    </div>
  )
}

// ─── 21. Model Fallback Chain ─────────────────────────────────────────────────

export function UiStacksModelFallback({
  primaryModel,
  fallbacks,
  onChange,
  className,
}: {
  primaryModel: string
  fallbacks: readonly string[]
  onChange: (nextFallbacks: string[]) => void
  className?: string
}) {
  const [draft, setDraft] = useState('')

  const addModel = () => {
    const clean = draft.trim()
    if (!clean || fallbacks.includes(clean)) return
    onChange([...fallbacks, clean])
    setDraft('')
  }

  const move = (idx: number, delta: -1 | 1) => {
    const target = idx + delta
    if (target < 0 || target >= fallbacks.length) return
    const copy = [...fallbacks]
    const tmp = copy[idx]
    copy[idx] = copy[target]
    copy[target] = tmp
    onChange(copy)
  }

  const remove = (idx: number) => {
    onChange(fallbacks.filter((_, i) => i !== idx))
  }

  return (
    <div
      data-uistacks="model-fallback"
      className={cn(
        'flex flex-col gap-2.5 rounded-[14px] border border-[var(--border)] bg-[var(--bg)]/65 p-3',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          Failover Priority Chain
        </span>
        <span className="font-mono text-[10px] text-[var(--muted)]">
          {fallbacks.length + 1} route{fallbacks.length === 0 ? '' : 's'}
        </span>
      </div>

      <div className="flex items-center gap-2 rounded-[10px] border border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))] px-3 py-2">
        <span className="rounded-full bg-[var(--accent)] px-2 py-0.5 font-mono text-[9.5px] font-semibold text-[var(--primary-fg)]">
          PRIMARY
        </span>
        <span className="min-w-0 flex-1 truncate font-mono text-[12px] font-medium text-[var(--fg)]">
          {primaryModel || 'Active provider default'}
        </span>
      </div>

      {fallbacks.map((m, idx) => (
        <div
          key={`${m}-${idx}`}
          className="flex items-center gap-2 rounded-[10px] border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5"
        >
          <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[9.5px] text-[var(--muted)]">
            #{idx + 1}
          </span>
          <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] text-[var(--fg)]">
            {m}
          </span>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              disabled={idx === 0}
              onClick={() => move(idx, -1)}
              aria-label={`Move ${m} up`}
              className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-30"
            >
              <ChevronUp size={12.5} />
            </button>
            <button
              type="button"
              disabled={idx === fallbacks.length - 1}
              onClick={() => move(idx, 1)}
              aria-label={`Move ${m} down`}
              className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-30"
            >
              <ChevronDown size={12.5} />
            </button>
            <button
              type="button"
              onClick={() => remove(idx)}
              aria-label={`Remove ${m}`}
              className="grid size-6 cursor-pointer place-items-center rounded text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--destructive)]"
            >
              <Trash2 size={12} />
            </button>
          </div>
        </div>
      ))}

      <div className="flex flex-wrap items-center gap-2 pt-0.5">
        <input
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault()
              addModel()
            }
          }}
          placeholder="Add fallback model (e.g. anthropic/claude-sonnet-4.5)"
          className={cn(
            'min-w-[180px] flex-1 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]',
            FOCUS_RING,
          )}
        />
        <button
          type="button"
          onClick={addModel}
          disabled={!draft.trim()}
          className="inline-flex h-8 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-3 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)] hover:text-[var(--accent)] disabled:opacity-45"
        >
          <Plus size={12} />
          Add
        </button>
      </div>
    </div>
  )
}

// ─── 22. MCP Servers Cards ────────────────────────────────────────────────────

export function UiStacksMcpServers({
  servers,
  busyName = null,
  onToggle,
  onSync,
  onDelete,
  className,
}: {
  servers: readonly McpServerStatus[]
  busyName?: string | null
  onToggle?: (srv: McpServerStatus) => void
  onSync?: (srv: McpServerStatus) => void
  onDelete: (name: string) => void
  className?: string
}) {
  const [expanded, setExpanded] = useState<string | null>(null)

  if (servers.length === 0) {
    return (
      <div className="rounded-[12px] border border-dashed border-[var(--border)] bg-[var(--bg)]/50 px-4 py-5 text-center font-mono text-[11.5px] text-[var(--muted)]">
        No external MCP servers configured yet. Add one below to connect tools instantly.
      </div>
    )
  }

  return (
    <div data-uistacks="mcp-servers" className={cn('grid grid-cols-1 gap-2.5 sm:grid-cols-2', className)}>
      {servers.map((srv) => {
        const isHttp = srv.transport === 'http'
        const isBusy = busyName === srv.name
        const isOpen = expanded === srv.name
        return (
          <div
            key={srv.name}
            className="flex flex-col gap-2.5 rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-3.5"
          >
            <div className="flex items-start justify-between gap-2">
              <button
                type="button"
                onClick={() => setExpanded(isOpen ? null : srv.name)}
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-left"
              >
                <span
                  className={cn(
                    'grid size-8 shrink-0 place-items-center rounded-[10px] border',
                    srv.enabled
                      ? 'border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_11%,var(--card))] text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--card)] text-[var(--muted)]',
                  )}
                >
                  {isHttp ? <Layers size={15} /> : <Terminal size={15} />}
                </span>
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span
                      className="size-1.5 rounded-full"
                      style={{
                        backgroundColor: srv.enabled ? 'var(--accent)' : 'var(--muted)',
                      }}
                    />
                    <span className="truncate text-[13px] font-semibold text-[var(--fg)]">
                      {srv.name}
                    </span>
                  </div>
                  <span className="font-mono text-[10px] uppercase text-[var(--muted)]">
                    {srv.transport} · {srv.enabled ? `${srv.tool_count} tool${srv.tool_count === 1 ? '' : 's'}` : 'disabled'}
                  </span>
                </div>
              </button>
              <div className="flex shrink-0 items-center gap-1">
                {onToggle && (
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => onToggle(srv)}
                    className="h-7 cursor-pointer rounded-full border border-[var(--border)] bg-[var(--card)] px-2 font-mono text-[10px] text-[var(--fg)] hover:border-[var(--accent)]/50 disabled:opacity-45"
                  >
                    {srv.enabled ? 'On' : 'Off'}
                  </button>
                )}
                {onSync && (
                  <button
                    type="button"
                    disabled={isBusy}
                    aria-label={`Sync ${srv.name}`}
                    onClick={() => onSync(srv)}
                    className="grid size-7 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] hover:text-[var(--fg)] disabled:opacity-45"
                  >
                    <RefreshCw size={12} className={isBusy ? 'animate-spin' : ''} />
                  </button>
                )}
                <button
                  type="button"
                  disabled={isBusy}
                  aria-label={`Remove MCP server ${srv.name}`}
                  onClick={() => onDelete(srv.name)}
                  className="grid size-7 shrink-0 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] hover:border-[var(--destructive)]/50 hover:text-[var(--destructive)] disabled:opacity-45"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            </div>

            {srv.last_error && (
              <p className="rounded-[8px] border border-[var(--destructive)]/30 bg-[color-mix(in_srgb,var(--destructive)_8%,transparent)] px-2.5 py-1.5 font-mono text-[10.5px] text-[var(--destructive)] [overflow-wrap:anywhere]">
                {srv.last_error}
              </p>
            )}

            {isOpen && srv.tools.length > 0 && (
              <div className="flex flex-wrap gap-1 border-t border-[var(--border)]/65 pt-2">
                {srv.tools.map((t) => (
                  <span
                    key={t}
                    className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]"
                  >
                    {t}
                  </span>
                ))}
              </div>
            )}
          </div>
        )
      })}
    </div>
  )
}

// ─── 23. Agent Builder (Visual Autonomous Goal Loop Card) ─────────────────────

export function UiStacksAgentBuilder({
  name,
  onNameChange,
  goal,
  onGoalChange,
  maxBudgetUsd,
  onMaxBudgetUsdChange,
  maxIterations,
  onMaxIterationsChange,
  verifyCmd,
  onVerifyCmdChange,
  onCreate,
  creating = false,
  className,
}: {
  name: string
  onNameChange: (v: string) => void
  goal: string
  onGoalChange: (v: string) => void
  maxBudgetUsd: string
  onMaxBudgetUsdChange: (v: string) => void
  maxIterations: string
  onMaxIterationsChange: (v: string) => void
  verifyCmd: string
  onVerifyCmdChange: (v: string) => void
  onCreate: () => void
  creating?: boolean
  className?: string
}) {
  return (
    <div
      data-uistacks="agent-builder"
      className={cn(
        'rounded-[16px] border border-[var(--border)] bg-[var(--surface)] p-4',
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]/75 pb-3">
        <div className="flex items-center gap-2">
          <span className="grid size-8 place-items-center rounded-[10px] border border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_12%,var(--card))] text-[var(--accent)]">
            <Sparkles size={15} />
          </span>
          <div>
            <h4 className="text-[13.5px] font-semibold text-[var(--fg)]">
              Autonomous Agent Blueprint
            </h4>
            <p className="font-mono text-[10.5px] text-[var(--muted)]">
              Identity &amp; Caps → Objective → Verification Gate
            </p>
          </div>
        </div>
        <button
          type="button"
          disabled={creating || !name.trim() || !goal.trim()}
          onClick={onCreate}
          className={cn(
            'inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full bg-[var(--accent)] px-3.5 text-[12px] font-medium text-[var(--primary-fg)] disabled:opacity-45',
            FOCUS_RING,
          )}
        >
          <Zap size={12.5} />
          {creating ? 'Creating...' : 'Launch Goal Loop'}
        </button>
      </div>

      <div className="mt-3.5 grid grid-cols-1 gap-3 lg:grid-cols-3">
        {/* Node 1: Identity & Guardrails */}
        <div className="flex flex-col gap-2 rounded-[12px] border border-[var(--border)] bg-[var(--bg)]/65 p-3">
          <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--accent)]">
            <Clock size={11} />
            1 · Identity &amp; Caps
          </span>
          <input
            value={name}
            onChange={(e) => onNameChange(e.target.value)}
            placeholder="Goal title (e.g. Fix Clippy Warnings)"
            className="rounded-[9px] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
          />
          <div className="grid grid-cols-2 gap-2">
            <label className="flex flex-col gap-1 font-mono text-[10px] text-[var(--muted)]">
              Max Iters
              <input
                value={maxIterations}
                onChange={(e) => onMaxIterationsChange(e.target.value)}
                placeholder="10"
                className="rounded-[8px] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11.5px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              />
            </label>
            <label className="flex flex-col gap-1 font-mono text-[10px] text-[var(--muted)]">
              Max Budget ($)
              <input
                value={maxBudgetUsd}
                onChange={(e) => onMaxBudgetUsdChange(e.target.value)}
                placeholder="2.0"
                className="rounded-[8px] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11.5px] text-[var(--fg)] outline-none focus:border-[var(--accent)]"
              />
            </label>
          </div>
        </div>

        {/* Node 2: Objective */}
        <div className="flex flex-col gap-2 rounded-[12px] border border-[var(--border)] bg-[var(--bg)]/65 p-3">
          <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--accent)]">
            <Bot size={11} />
            2 · Autonomous Goal
          </span>
          <textarea
            rows={3}
            value={goal}
            onChange={(e) => onGoalChange(e.target.value)}
            placeholder="Describe what Zenko should achieve autonomously until verified..."
            className="resize-none rounded-[9px] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
          />
        </div>

        {/* Node 3: Verification Gate */}
        <div className="flex flex-col gap-2 rounded-[12px] border border-[var(--border)] bg-[var(--bg)]/65 p-3">
          <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--accent)]">
            <Wrench size={11} />
            3 · Completion Gate
          </span>
          <input
            value={verifyCmd}
            onChange={(e) => onVerifyCmdChange(e.target.value)}
            placeholder="verify argv (e.g. cargo test --workspace)"
            className="rounded-[9px] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
          />
          <p className="text-[11px] leading-snug text-[var(--muted)]">
            When the verification command exits 0, Zenko automatically marks the Goal Loop complete.
          </p>
        </div>
      </div>
    </div>
  )
}
