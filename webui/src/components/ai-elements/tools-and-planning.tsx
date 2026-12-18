'use client'

/**
 * Official shadcn/ui AI Elements (`elements.ai-sdk.dev`) — Tool, Confirmation,
 * Plan, Task, Queue, Commit, and Agent — adapted cleanly to Zenko's 60/30/10
 * theme tokens and themed icon pack.
 */
import { memo, useState } from 'react'
import {
  Bot,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronsUpDown,
  Circle,
  CircleX,
  Clock,
  Copy,
  FileCode2,
  GitCommitHorizontal,
  ListTodo,
  Search,
  ShieldAlert,
  Wrench,
} from 'lucide-react'
import { AiElementsShimmer } from '@/components/ai-elements/shimmer-and-cot'
import { cn } from '@/lib/utils'

/* ── 1. AI Elements Tool (`ai-elements/tool.tsx`) ────────────────────────── */

export type AiElementsToolState = 'running' | 'completed' | 'error' | 'approval'

const TOOL_STATE_META: Readonly<
  Record<AiElementsToolState, { label: string; icon: typeof CheckCircle2; tone: string }>
> = {
  running: { label: 'Running', icon: Clock, tone: 'text-[var(--accent)]' },
  completed: { label: 'Completed', icon: CheckCircle2, tone: 'text-[var(--success)]' },
  error: { label: 'Error', icon: CircleX, tone: 'text-[var(--destructive)]' },
  approval: { label: 'Awaiting Approval', icon: ShieldAlert, tone: 'text-[var(--warning)]' },
}

export const AiElementsTool = memo(function AiElementsTool({
  name,
  state = 'completed',
  input,
  output,
  errorText,
  defaultOpen = false,
  className,
}: {
  name: string
  state?: AiElementsToolState
  input?: unknown
  output?: string
  errorText?: string
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const meta = TOOL_STATE_META[state] || TOOL_STATE_META.completed
  const StatusIcon = meta.icon

  return (
    <div
      data-slot="ai-elements-tool"
      className={cn(
        'not-prose w-full overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]/75',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full cursor-pointer items-center justify-between gap-3 px-3 py-2.5 text-left transition-colors hover:bg-[var(--card)]/60"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Wrench className="size-3.5 shrink-0 text-[var(--muted)]" />
          <span className="truncate text-[13px] font-medium text-[var(--fg)]">{name}</span>
          <span className="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg)]/85">
            <StatusIcon className={cn('size-3', meta.tone, state === 'running' && 'animate-pulse')} />
            <span>{meta.label}</span>
          </span>
        </div>
        <ChevronDown
          className={cn('size-4 shrink-0 text-[var(--muted)] transition-transform', open && 'rotate-180')}
        />
      </button>

      {open ? (
        <div className="space-y-3 border-t border-[var(--border)]/70 p-3 text-xs">
          {input !== undefined ? (
            <div className="space-y-1">
              <div className="font-mono text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
                Parameters
              </div>
              <pre className="max-h-40 overflow-auto rounded-md border border-[var(--border)]/70 bg-[var(--bg)]/80 p-2.5 font-mono text-[11.5px] text-[var(--fg)]/90">
                {typeof input === 'string' ? input : JSON.stringify(input, null, 2)}
              </pre>
            </div>
          ) : null}
          {output || errorText ? (
            <div className="space-y-1">
              <div className="font-mono text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
                {errorText ? 'Error' : 'Result'}
              </div>
              <pre
                className={cn(
                  'max-h-48 overflow-auto rounded-md border p-2.5 font-mono text-[11.5px] whitespace-pre-wrap',
                  errorText
                    ? 'border-[var(--destructive)]/40 bg-[var(--destructive)]/10 text-[var(--destructive)]'
                    : 'border-[var(--border)]/70 bg-[var(--bg)]/80 text-[var(--fg)]/90',
                )}
              >
                {errorText || output}
              </pre>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
})

/* ── 2. AI Elements Confirmation (`ai-elements/confirmation.tsx`) ────────── */

export const AiElementsConfirmation = memo(function AiElementsConfirmation({
  title,
  description,
  status = 'pending',
  onApprove,
  onReject,
  className,
}: {
  title: string
  description?: string
  status?: 'pending' | 'approved' | 'rejected'
  onApprove?: () => void
  onReject?: () => void
  className?: string
}) {
  const [localStatus, setLocalStatus] = useState(status)
  const effective = status !== 'pending' ? status : localStatus

  return (
    <div
      data-slot="ai-elements-confirmation"
      role="alert"
      className={cn(
        'flex flex-col gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/85 p-3.5 text-[13px]',
        className,
      )}
    >
      <div className="flex items-start gap-2.5">
        <ShieldAlert className="mt-0.5 size-4 shrink-0 text-[var(--accent)]" />
        <div className="min-w-0 flex-1">
          <div className="font-medium text-[var(--fg)]">{title}</div>
          {description ? (
            <p className="mt-0.5 text-[12px] leading-relaxed text-[var(--muted)]">{description}</p>
          ) : null}
        </div>
      </div>

      {effective === 'pending' ? (
        <div className="flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => {
              setLocalStatus('rejected')
              onReject?.()
            }}
            className="h-7 cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg)] px-3 text-xs font-medium text-[var(--fg)]/85 transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
          >
            Reject
          </button>
          <button
            type="button"
            onClick={() => {
              setLocalStatus('approved')
              onApprove?.()
            }}
            className="h-7 cursor-pointer rounded-md bg-[var(--accent)] px-3 text-xs font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
          >
            Approve
          </button>
        </div>
      ) : (
        <div className="flex items-center gap-1.5 pl-6 text-xs text-[var(--muted)]">
          {effective === 'approved' ? (
            <>
              <Check className="size-3.5 text-[var(--success)]" />
              <span>Approved by user</span>
            </>
          ) : (
            <>
              <CircleX className="size-3.5 text-[var(--destructive)]" />
              <span>Rejected by user</span>
            </>
          )}
        </div>
      )}
    </div>
  )
})

/* ── 3. AI Elements Plan (`ai-elements/plan.tsx`) ────────────────────────── */

export const AiElementsPlan = memo(function AiElementsPlan({
  title,
  description,
  steps,
  isStreaming = false,
  defaultOpen = true,
  className,
}: {
  title: string
  description?: string
  steps: ReadonlyArray<{ id: string; title: string; done?: boolean }>
  isStreaming?: boolean
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  return (
    <div
      data-slot="ai-elements-plan"
      className={cn(
        'rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 shadow-xs',
        className,
      )}
    >
      <div className="flex items-start justify-between gap-3 px-4 py-3">
        <div className="min-w-0">
          <div className="text-[13.5px] font-semibold text-[var(--fg)]">
            {isStreaming ? <AiElementsShimmer>{title}</AiElementsShimmer> : title}
          </div>
          {description ? (
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">{description}</p>
          ) : null}
        </div>
        <button
          type="button"
          aria-label="Toggle plan"
          onClick={() => setOpen((o) => !o)}
          className="inline-flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <ChevronsUpDown className="size-3.5" />
        </button>
      </div>
      {open ? (
        <div className="space-y-1.5 border-t border-[var(--border)]/70 px-4 py-3 text-[12.5px]">
          {steps.map((s, idx) => (
            <div key={s.id} className="flex items-start gap-2.5 text-[var(--fg)]/88">
              <span className="shrink-0 whitespace-nowrap pt-[1px] font-mono text-[11px] tabular-nums text-[var(--accent)]">
                {String(idx + 1).padStart(2, '0')}
              </span>
              <span className={cn('min-w-0 flex-1', s.done && 'line-through text-[var(--muted)]')}>
                {s.title}
              </span>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
})

/* ── 4. AI Elements Task (`ai-elements/task.tsx`) ────────────────────────── */

export const AiElementsTask = memo(function AiElementsTask({
  title,
  items,
  defaultOpen = true,
  className,
}: {
  title: string
  items: ReadonlyArray<{ id: string; text: string; file?: string }>
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  return (
    <div data-slot="ai-elements-task" className={cn('space-y-2 text-[13px]', className)}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full cursor-pointer items-center gap-2 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        <Search className="size-3.5 shrink-0" />
        <span className="text-[13px] font-medium">{title}</span>
        <ChevronDown className={cn('size-3.5 transition-transform', open && 'rotate-180')} />
      </button>
      {open ? (
        <div className="ml-1.5 space-y-2 border-l-2 border-[var(--border)] pl-3.5">
          {items.map((item) => (
            <div
              key={item.id}
              className="flex flex-wrap items-center gap-1.5 text-[12.5px] text-[var(--muted)]"
            >
              <span>{item.text}</span>
              {item.file ? (
                <span className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--fg)]">
                  <FileCode2 className="size-3 text-[var(--accent)]" />
                  <span>{item.file}</span>
                </span>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
})

/* ── 5. AI Elements Queue (`ai-elements/queue.tsx`) ──────────────────────── */

export const AiElementsQueue = memo(function AiElementsQueue({
  title = 'Task Queue',
  items,
  defaultOpen = true,
  className,
}: {
  title?: string
  items: ReadonlyArray<{ id: string; title: string; description?: string; completed?: boolean }>
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const doneCount = items.filter((i) => i.completed).length

  return (
    <div
      data-slot="ai-elements-queue"
      className={cn(
        'flex flex-col gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 p-3 shadow-xs',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full cursor-pointer items-center justify-between rounded-md bg-[var(--card)]/70 px-2.5 py-1.5 text-xs font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        <span className="inline-flex items-center gap-2">
          <ChevronDown className={cn('size-3.5 transition-transform', !open && '-rotate-90')} />
          <ListTodo className="size-3.5 text-[var(--accent)]" />
          <span>{title}</span>
        </span>
        <span className="font-mono text-[11px] tabular-nums">
          {doneCount}/{items.length}
        </span>
      </button>

      {open ? (
        <ul className="space-y-1 pt-0.5">
          {items.map((item) => (
            <li
              key={item.id}
              className="flex items-start gap-2 rounded-md px-2.5 py-1.5 text-[12.5px] transition-colors hover:bg-[var(--card)]/70"
            >
              <span
                className={cn(
                  'mt-1 inline-block size-2.5 shrink-0 rounded-full border',
                  item.completed
                    ? 'border-[var(--accent)] bg-[var(--accent)]'
                    : 'border-[var(--muted)]/60',
                )}
              />
              <div className="min-w-0 flex-1">
                <div
                  className={cn(
                    'truncate',
                    item.completed ? 'line-through text-[var(--muted)]' : 'text-[var(--fg)]/90',
                  )}
                >
                  {item.title}
                </div>
                {item.description ? (
                  <div className="truncate text-[11px] text-[var(--muted)]">{item.description}</div>
                ) : null}
              </div>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  )
})

/* ── 6. AI Elements Commit (`ai-elements/commit.tsx`) ────────────────────── */

export const AiElementsCommit = memo(function AiElementsCommit({
  sha,
  message,
  author = 'Zenko',
  files = [],
  defaultOpen = true,
  className,
}: {
  sha: string
  message: string
  author?: string
  files?: ReadonlyArray<{ path: string; status: 'A' | 'M' | 'D'; additions: number; deletions: number }>
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const [copied, setCopied] = useState(false)

  return (
    <div
      data-slot="ai-elements-commit"
      className={cn(
        'rounded-lg border border-[var(--border)] bg-[var(--surface)]/80 p-3 text-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={() => setOpen((o) => !o)}
          className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
        >
          <GitCommitHorizontal className="size-4 shrink-0 text-[var(--accent)]" />
          <div className="min-w-0 flex-1">
            <div className="truncate text-[13px] font-medium text-[var(--fg)]">{message}</div>
            <div className="font-mono text-[10.5px] text-[var(--muted)]">{author}</div>
          </div>
        </button>
        <button
          type="button"
          onClick={() => {
            navigator.clipboard?.writeText(sha).catch(() => {})
            setCopied(true)
            window.setTimeout(() => setCopied(false), 1200)
          }}
          className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-1 font-mono text-[11px] text-[var(--fg)]/85 hover:border-[var(--accent)]"
        >
          <span>{sha.slice(0, 7)}</span>
          {copied ? <Check className="size-3 text-[var(--success)]" /> : <Copy className="size-3" />}
        </button>
      </div>

      {open && files.length > 0 ? (
        <div className="mt-2.5 space-y-1 border-t border-[var(--border)]/70 pt-2">
          {files.map((f) => (
            <div
              key={f.path}
              className="flex items-center justify-between gap-2 rounded px-1.5 py-1 hover:bg-[var(--card)]/60"
            >
              <div className="flex min-w-0 items-center gap-2">
                <span className="font-mono text-[10px] font-semibold text-[var(--accent)]">
                  {f.status}
                </span>
                <span className="truncate font-mono text-[11.5px] text-[var(--fg)]/88">{f.path}</span>
              </div>
              <span className="shrink-0 font-mono text-[11px] tabular-nums">
                <span className="text-[var(--success)]">+{f.additions}</span>{' '}
                <span className="text-[var(--destructive)]">-{f.deletions}</span>
              </span>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
})

/* ── 7. AI Elements Agent (`ai-elements/agent.tsx`) ──────────────────────── */

export const AiElementsAgent = memo(function AiElementsAgent({
  name,
  model,
  instructions,
  tools = [],
  className,
}: {
  name: string
  model?: string
  instructions?: string
  tools?: readonly string[]
  className?: string
}) {
  return (
    <div
      data-slot="ai-elements-agent"
      className={cn(
        'w-full rounded-xl border border-[var(--border)] bg-[var(--surface)]/80 text-xs',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 px-4 py-3">
        <div className="flex items-center gap-2">
          <Bot className="size-4 text-[var(--accent)]" />
          <span className="text-[13.5px] font-semibold text-[var(--fg)]">{name}</span>
        </div>
        {model ? (
          <span className="rounded-md border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--muted)]">
            {model}
          </span>
        ) : null}
      </div>
      {instructions ? (
        <div className="border-t border-[var(--border)]/70 px-4 py-2.5">
          <div className="mb-1 text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            Instructions
          </div>
          <p className="rounded-md bg-[var(--card)]/70 p-2.5 leading-relaxed text-[var(--muted)]">
            {instructions}
          </p>
        </div>
      ) : null}
      {tools.length > 0 ? (
        <div className="border-t border-[var(--border)]/70 px-4 py-2.5">
          <div className="mb-1.5 text-[10.5px] font-semibold tracking-wider text-[var(--muted)] uppercase">
            Tools ({tools.length})
          </div>
          <div className="flex flex-wrap gap-1.5">
            {tools.map((t) => (
              <span
                key={t}
                className="inline-flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)]/85"
              >
                <Circle className="size-1.5 fill-[var(--accent)] text-[var(--accent)]" />
                {t}
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  )
})
