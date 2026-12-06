import { memo, useState, type ReactNode } from 'react'
import {
  Activity,
  ArrowRightLeft,
  Bot,
  Brain,
  Check,
  CheckCircle2,
  ChevronDown,
  Circle,
  CircleX,
  Clock,
  ExternalLink,
  FileCode2,
  FolderSearch,
  Globe,
  ListChecks,
  ListTodo,
  Loader2,
  Sliders,
  Sparkles,
  Terminal,
  Wrench,
} from 'lucide-react'
import { cn } from '@/lib/utils'
import { extractJsonField } from '@/lib/elements'
import type { AskUserResolution, ClarificationRecord, SubagentRecord } from '@/lib/types'
import { ChatCnAnsiOutput } from './conversation-and-markdown'

/* ============================================================================
 * 1. ChatCnTrace (`trace.json`) & ChatCnTraceGroup (`trace-group.json`)
 * ========================================================================== */

export type ChatCnTraceStatus = 'running' | 'ok' | 'error' | 'pending'

export const ChatCnTrace = memo(function ChatCnTrace({
  title,
  subtitle,
  status = 'ok',
  durationLabel,
  icon,
  defaultOpen = false,
  children,
  className,
}: {
  title: string
  subtitle?: string
  status?: ChatCnTraceStatus
  durationLabel?: string
  icon?: ReactNode
  defaultOpen?: boolean
  children?: ReactNode
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const hasBody = Boolean(children)

  return (
    <div
      data-slot="chatcn-trace"
      className={cn(
        'rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--surface)]/85',
        className,
      )}
    >
      <button
        type="button"
        disabled={!hasBody}
        onClick={() => hasBody && setOpen((v) => !v)}
        aria-expanded={hasBody ? open : undefined}
        className={cn(
          'flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[12px]',
          hasBody ? 'cursor-pointer hover:bg-[var(--card)]/50' : 'cursor-default',
        )}
      >
        <span className="shrink-0" style={{ color: status === 'error' ? 'var(--destructive)' : 'var(--accent)' }}>
          {status === 'running' ? (
            <Loader2 size={12.5} className="animate-spin" />
          ) : status === 'error' ? (
            <CircleX size={12.5} />
          ) : icon ? (
            icon
          ) : (
            <CheckCircle2 size={12.5} />
          )}
        </span>
        <span className="min-w-0 flex-1 truncate font-mono text-[11.5px] font-medium text-[var(--fg)]">
          {title}
          {subtitle && (
            <span className="ml-1.5 font-normal text-[var(--muted)]">{subtitle}</span>
          )}
        </span>
        {durationLabel && (
          <span className="shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {durationLabel}
          </span>
        )}
        {hasBody && (
          <ChevronDown
            size={12}
            className={cn('shrink-0 text-[var(--muted)] transition-transform', open && 'rotate-180')}
          />
        )}
      </button>
      {hasBody && open && (
        <div className="border-t border-[var(--border)]/65 bg-[var(--bg)]/55 px-3 py-2 text-[11.5px]">
          {children}
        </div>
      )}
    </div>
  )
})

export const ChatCnTraceGroup = memo(function ChatCnTraceGroup({
  title,
  stepCount,
  status = 'ok',
  durationLabel,
  defaultOpen = true,
  children,
  className,
}: {
  title: string
  stepCount: number
  status?: ChatCnTraceStatus
  durationLabel?: string
  defaultOpen?: boolean
  children: ReactNode
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  return (
    <div
      data-slot="chatcn-trace-group"
      className={cn(
        'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/85 p-2',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] px-1.5 py-1 text-left transition-colors hover:bg-[var(--card)]/55"
      >
        <Activity
          size={13}
          className={cn('shrink-0', status === 'running' && 'animate-pulse')}
          style={{ color: 'var(--accent)' }}
        />
        <span className="text-[12px] font-medium text-[var(--fg)]">{title}</span>
        <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9.5px] tabular-nums text-[var(--muted)]">
          {stepCount} {stepCount === 1 ? 'step' : 'steps'}
        </span>
        {durationLabel && (
          <span className="ml-auto font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {durationLabel}
          </span>
        )}
        <ChevronDown
          size={12.5}
          className={cn(
            !durationLabel && 'ml-auto',
            'shrink-0 text-[var(--muted)] transition-transform',
            open && 'rotate-180',
          )}
        />
      </button>
      {open && (
        <div className="mt-2 ml-2.5 flex flex-col gap-1.5 border-l border-[var(--border)] pl-3">
          {children}
        </div>
      )}
    </div>
  )
})

/* ============================================================================
 * 2. ChatCnReasoning (`reasoning.json`) & ChatCnRunStatus (`run-status.json`)
 * ========================================================================== */

export const ChatCnReasoning = memo(function ChatCnReasoning({
  text,
  durationLabel,
  active = false,
  defaultOpen = false,
  className,
}: {
  text: string
  durationLabel?: string
  active?: boolean
  defaultOpen?: boolean
  className?: string
}) {
  return (
    <ChatCnTrace
      title={active ? 'Thinking…' : durationLabel ? `Thought for ${durationLabel}` : 'Reasoning'}
      status={active ? 'running' : 'ok'}
      icon={<Brain size={12.5} />}
      defaultOpen={defaultOpen || active}
      className={className}
    >
      <div className="max-h-48 overflow-y-auto whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
        {text}
      </div>
    </ChatCnTrace>
  )
})

export const ChatCnRunStatus = memo(function ChatCnRunStatus({
  status,
  label,
  completedSteps,
  totalSteps,
  durationLabel,
  className,
}: {
  status: 'running' | 'completed' | 'error' | 'stopped'
  label: string
  completedSteps?: number
  totalSteps?: number
  durationLabel?: string
  className?: string
}) {
  const statusTag: Record<typeof status, string> = {
    running: 'RUNNING',
    completed: 'COMPLETE',
    error: 'FAILED',
    stopped: 'STOPPED',
  }

  return (
    <div
      data-slot="chatcn-run-status"
      className={cn(
        'flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-1.5 text-[11.5px]',
        className,
      )}
    >
      <div className="flex items-center gap-2">
        {status === 'running' ? (
          <Loader2 size={12.5} className="animate-spin" style={{ color: 'var(--accent)' }} />
        ) : status === 'error' ? (
          <CircleX size={12.5} style={{ color: 'var(--destructive)' }} />
        ) : (
          <CheckCircle2 size={12.5} style={{ color: 'var(--accent)' }} />
        )}
        <span
          className="rounded px-1.5 py-px font-mono text-[9.5px] font-semibold uppercase"
          style={{
            backgroundColor:
              status === 'error'
                ? 'color-mix(in srgb, var(--destructive) 14%, transparent)'
                : 'color-mix(in srgb, var(--accent) 13%, transparent)',
            color: status === 'error' ? 'var(--destructive)' : 'var(--accent)',
          }}
        >
          {statusTag[status]}
        </span>
        <span className="font-medium text-[var(--fg)]">{label}</span>
      </div>
      <div className="flex items-center gap-2 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
        {totalSteps !== undefined && totalSteps > 0 && (
          <span>
            {completedSteps ?? totalSteps}/{totalSteps} tools
          </span>
        )}
        {durationLabel && (
          <span className="inline-flex items-center gap-1">
            <Clock size={10} />
            {durationLabel}
          </span>
        )}
      </div>
    </div>
  )
})

/* ============================================================================
 * 3. ChatCN Tool Cards:
 *    - ChatCnToolCall (`tool-call.json`)
 *    - ChatCnToolWebFetch (`tool-web-fetch.json`)
 *    - ChatCnToolFileRead (`tool-file-read.json`)
 *    - ChatCnToolSearchCode (`tool-search-code.json`)
 *    - ChatCnToolCodeExec (`tool-code-exec.json`)
 *    - ChatCnToolFallback (`tool-fallback.json`)
 * ========================================================================== */

export interface ChatCnToolItem {
  id: string
  name: string
  args_preview?: string
  status: 'running' | 'ok' | 'error'
  duration_ms?: number
  content: string
}

function fmtDuration(ms?: number): string | undefined {
  if (!ms || ms <= 0) return undefined
  return ms < 1000 ? `${Math.round(ms)}ms` : `${(ms / 1000).toFixed(1)}s`
}

export const ChatCnToolWebFetch = memo(function ChatCnToolWebFetch({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  const url = extractJsonField(tool.args_preview, ['url', 'query']) || tool.args_preview || 'Web request'
  let host = url
  try {
    if (url.startsWith('http')) host = new URL(url).hostname.replace(/^www\./, '')
  } catch {
    host = url
  }

  return (
    <ChatCnTrace
      title={tool.name}
      subtitle={host.slice(0, 64)}
      status={tool.status}
      durationLabel={fmtDuration(tool.duration_ms)}
      icon={<Globe size={12.5} />}
      defaultOpen={defaultOpen}
    >
      <div className="flex flex-col gap-1.5">
        {url.startsWith('http') && (
          <a
            href={url}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--accent)] hover:underline"
          >
            <span className="truncate">{url}</span>
            <ExternalLink size={10.5} />
          </a>
        )}
        {tool.content && (
          <div className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11.5px] text-[var(--fg)]/85">
            {tool.content.slice(0, 800)}
          </div>
        )}
      </div>
    </ChatCnTrace>
  )
})

export const ChatCnToolFileRead = memo(function ChatCnToolFileRead({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  const path = extractJsonField(tool.args_preview, ['path', 'file_path', 'file']) || tool.args_preview || 'File'
  const lineCount = tool.content ? tool.content.split('\n').length : 0

  return (
    <ChatCnTrace
      title="Read file"
      subtitle={`${path.slice(0, 68)}${lineCount > 0 ? ` · ${lineCount}L` : ''}`}
      status={tool.status}
      durationLabel={fmtDuration(tool.duration_ms)}
      icon={<FileCode2 size={12.5} />}
      defaultOpen={defaultOpen}
    >
      {tool.content ? (
        <pre className="max-h-44 overflow-auto font-mono text-[11px] leading-relaxed text-[var(--fg)]/88">
          {tool.content.slice(0, 1200)}
        </pre>
      ) : null}
    </ChatCnTrace>
  )
})

export const ChatCnToolSearchCode = memo(function ChatCnToolSearchCode({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  const pattern =
    extractJsonField(tool.args_preview, ['pattern', 'query', 'path']) || tool.args_preview || 'Code search'
  const hits = tool.content ? tool.content.split('\n').filter((l) => l.trim()).slice(0, 14) : []

  return (
    <ChatCnTrace
      title="Search code"
      subtitle={`"${pattern.slice(0, 48)}"${hits.length > 0 ? ` · ${hits.length}+ hits` : ''}`}
      status={tool.status}
      durationLabel={fmtDuration(tool.duration_ms)}
      icon={<FolderSearch size={12.5} />}
      defaultOpen={defaultOpen}
    >
      {hits.length > 0 ? (
        <div className="flex max-h-44 flex-col gap-0.5 overflow-auto font-mono text-[11px] text-[var(--fg)]/88">
          {hits.map((h, i) => (
            <div key={i} className="truncate rounded px-1.5 py-0.5 hover:bg-[var(--card)]/60">
              {h}
            </div>
          ))}
        </div>
      ) : null}
    </ChatCnTrace>
  )
})

export const ChatCnToolCodeExec = memo(function ChatCnToolCodeExec({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  const cmd =
    extractJsonField(tool.args_preview, ['command', 'cmd']) || tool.args_preview || tool.name

  return (
    <ChatCnTrace
      title="$ exec"
      subtitle={cmd.slice(0, 72)}
      status={tool.status}
      durationLabel={fmtDuration(tool.duration_ms)}
      icon={<Terminal size={12.5} />}
      defaultOpen={defaultOpen}
    >
      {tool.content ? (
        <div className="max-h-48 overflow-auto rounded bg-[var(--surface)] p-2">
          <ChatCnAnsiOutput text={tool.content.slice(0, 1800)} />
        </div>
      ) : null}
    </ChatCnTrace>
  )
})

export const ChatCnToolFallback = memo(function ChatCnToolFallback({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  return (
    <ChatCnTrace
      title={tool.name}
      subtitle={tool.args_preview?.slice(0, 64)}
      status={tool.status}
      durationLabel={fmtDuration(tool.duration_ms)}
      icon={<Wrench size={12.5} />}
      defaultOpen={defaultOpen}
    >
      <div className="flex flex-col gap-1.5 font-mono text-[11px]">
        {tool.args_preview && (
          <div className="rounded bg-[var(--card)]/65 px-2 py-1 text-[var(--muted)]">
            {tool.args_preview}
          </div>
        )}
        {tool.content && (
          <pre className="max-h-44 overflow-auto whitespace-pre-wrap break-words text-[var(--fg)]/88">
            {tool.content.slice(0, 1200)}
          </pre>
        )}
      </div>
    </ChatCnTrace>
  )
})

export const ChatCnToolCall = memo(function ChatCnToolCall({
  tool,
  defaultOpen = false,
}: {
  tool: ChatCnToolItem
  defaultOpen?: boolean
}) {
  const n = tool.name.toLowerCase()
  if (n.includes('web') || n.includes('fetch') || n.includes('zsearch') || n.includes('browser')) {
    return <ChatCnToolWebFetch tool={tool} defaultOpen={defaultOpen} />
  }
  if (n.includes('read_file') || n.includes('file_read') || n.includes('list_dir')) {
    return <ChatCnToolFileRead tool={tool} defaultOpen={defaultOpen} />
  }
  if (n.includes('grep') || n.includes('search_code') || n.includes('find_files') || n.includes('symbol')) {
    return <ChatCnToolSearchCode tool={tool} defaultOpen={defaultOpen} />
  }
  if (n.includes('shell') || n.includes('exec') || n.includes('command') || n.includes('terminal')) {
    return <ChatCnToolCodeExec tool={tool} defaultOpen={defaultOpen} />
  }
  return <ChatCnToolFallback tool={tool} defaultOpen={defaultOpen} />
})

/* ============================================================================
 * 4. ChatCnPlan (`plan.json`), ChatCnTodoList (`todo-list.json`), ChatCnTask (`task.json`)
 * ========================================================================== */

export interface ChatCnPlanStep {
  id: string
  label: string
  status: 'pending' | 'active' | 'done' | 'failed'
  detail?: string
}

export const ChatCnTask = memo(function ChatCnTask({
  step,
  index,
  className,
}: {
  step: ChatCnPlanStep
  index?: number
  className?: string
}) {
  const statusGlyph = {
    pending: <Circle size={13} className="text-[var(--muted)]" />,
    active: <Loader2 size={13} className="animate-spin text-[var(--accent)]" />,
    done: <CheckCircle2 size={13} style={{ color: 'var(--accent)' }} />,
    failed: <CircleX size={13} style={{ color: 'var(--destructive)' }} />,
  }[step.status]

  return (
    <div
      data-slot="chatcn-task"
      className={cn(
        'flex items-start gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)]/90 px-3 py-2 text-[12px]',
        step.status === 'active' && 'border-[var(--accent)]/45',
        className,
      )}
    >
      <span className="mt-0.5 shrink-0">{statusGlyph}</span>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          {index !== undefined && (
            <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">
              {String(index + 1).padStart(2, '0')}
            </span>
          )}
          <span
            className={cn(
              'font-medium',
              step.status === 'done' ? 'text-[var(--muted)] line-through' : 'text-[var(--fg)]',
            )}
          >
            {step.label}
          </span>
        </div>
        {step.detail && (
          <p className="mt-0.5 text-[11px] leading-snug text-[var(--muted)]">{step.detail}</p>
        )}
      </div>
      <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
        {step.status}
      </span>
    </div>
  )
})

export const ChatCnPlan = memo(function ChatCnPlan({
  title = 'Execution Plan',
  summary,
  steps,
  className,
}: {
  title?: string
  summary?: string
  steps: readonly ChatCnPlanStep[]
  className?: string
}) {
  const [open, setOpen] = useState(true)
  const doneCount = steps.filter((s) => s.status === 'done').length
  const pct = steps.length > 0 ? Math.round((doneCount / steps.length) * 100) : 0

  return (
    <div
      data-slot="chatcn-plan"
      className={cn(
        'overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 bg-[var(--card)]/65 px-3 py-2 text-left"
      >
        <div className="flex min-w-0 items-center gap-2">
          <ListChecks size={13.5} style={{ color: 'var(--accent)' }} />
          <span className="truncate text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
          <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
            {doneCount}/{steps.length}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <div className="h-1.5 w-16 overflow-hidden rounded-full bg-[var(--bg)]">
            <div
              className="h-full rounded-full transition-[width] duration-300"
              style={{ width: `${pct}%`, backgroundColor: 'var(--accent)' }}
            />
          </div>
          <ChevronDown
            size={13}
            className={cn('text-[var(--muted)] transition-transform', open && 'rotate-180')}
          />
        </div>
      </button>
      {open && (
        <div className="flex flex-col gap-1.5 p-2.5">
          {summary && <p className="px-1 text-[11.5px] text-[var(--muted)]">{summary}</p>}
          {steps.map((s, idx) => (
            <ChatCnTask key={s.id} step={s} index={idx} />
          ))}
        </div>
      )}
    </div>
  )
})

export const ChatCnTodoList = memo(function ChatCnTodoList({
  title = 'Tasks',
  steps,
  className,
}: {
  title?: string
  steps: readonly ChatCnPlanStep[]
  className?: string
}) {
  const doneCount = steps.filter((s) => s.status === 'done').length
  return (
    <div
      data-slot="chatcn-todo-list"
      className={cn(
        'rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3',
        className,
      )}
    >
      <div className="mb-2 flex items-center justify-between font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5">
          <ListTodo size={12.5} style={{ color: 'var(--accent)' }} />
          <span className="text-[var(--fg)]">{title}</span>
        </span>
        <span className="tabular-nums">
          {doneCount}/{steps.length} done
        </span>
      </div>
      <ul className="flex flex-col gap-1">
        {steps.map((s) => (
          <li
            key={s.id}
            className="flex items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1 text-[12px] hover:bg-[var(--card)]/55"
          >
            {s.status === 'done' ? (
              <Check size={12.5} style={{ color: 'var(--accent)' }} />
            ) : s.status === 'active' ? (
              <Loader2 size={12.5} className="animate-spin" style={{ color: 'var(--accent)' }} />
            ) : s.status === 'failed' ? (
              <CircleX size={12.5} style={{ color: 'var(--destructive)' }} />
            ) : (
              <Circle size={12} className="text-[var(--muted)]" />
            )}
            <span
              className={cn(
                'min-w-0 flex-1 truncate',
                s.status === 'done' ? 'text-[var(--muted)] line-through' : 'text-[var(--fg)]',
              )}
            >
              {s.label}
            </span>
          </li>
        ))}
      </ul>
    </div>
  )
})

/* ============================================================================
 * 5. ChatCnSubagent (`subagent.json`) & ChatCnHandoff (`handoff.json`)
 * ========================================================================== */

export const ChatCnHandoff = memo(function ChatCnHandoff({
  fromAgent,
  toAgent,
  reason,
  className,
}: {
  fromAgent: string
  toAgent: string
  reason?: string
  className?: string
}) {
  return (
    <div
      data-slot="chatcn-handoff"
      className={cn(
        'flex flex-wrap items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/65 px-3 py-1.5 text-[11.5px]',
        className,
      )}
    >
      <ArrowRightLeft size={12.5} style={{ color: 'var(--accent)' }} />
      <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
        Handoff
      </span>
      <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[11px] font-medium text-[var(--fg)]">
        {fromAgent}
      </span>
      <span className="text-[var(--muted)]">→</span>
      <span
        className="rounded px-1.5 py-0.5 font-mono text-[11px] font-medium"
        style={{
          backgroundColor: 'color-mix(in srgb, var(--accent) 13%, var(--surface))',
          color: 'var(--accent)',
        }}
      >
        {toAgent}
      </span>
      {reason && <span className="truncate text-[11px] text-[var(--muted)]">· {reason}</span>}
    </div>
  )
})

export const ChatCnSubagent = memo(function ChatCnSubagent({
  agent,
  className,
}: {
  agent: Pick<SubagentRecord, 'id' | 'role' | 'goal' | 'status' | 'model' | 'workspace_mode' | 'summary'>
  className?: string
}) {
  const isRunning = agent.status === 'running'
  return (
    <div
      data-slot="chatcn-subagent"
      className={cn(
        'flex flex-col gap-1.5 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3 text-[12px]',
        isRunning && 'border-[var(--accent)]/45',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span
            className="flex h-6 w-6 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--card)]"
            style={{ color: isRunning ? 'var(--accent)' : 'var(--muted)' }}
          >
            <Bot size={13} />
          </span>
          <span className="font-mono text-[11.5px] font-semibold text-[var(--fg)]">
            {agent.role}
          </span>
          {agent.model && (
            <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9.5px] text-[var(--muted)]">
              {agent.model}
            </span>
          )}
        </div>
        <span
          className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[9.5px] uppercase"
          style={{
            color:
              agent.status === 'failed'
                ? 'var(--destructive)'
                : isRunning
                  ? 'var(--accent)'
                  : 'var(--muted)',
          }}
        >
          {isRunning && <Loader2 size={9.5} className="animate-spin" />}
          {agent.status}
        </span>
      </div>
      <p className="line-clamp-2 text-[11.5px] text-[var(--muted)]">{agent.goal}</p>
      {agent.summary && (
        <div className="rounded-[var(--radius-sm)] bg-[var(--card)]/60 px-2.5 py-1.5 text-[11px] text-[var(--fg)]/90">
          {agent.summary}
        </div>
      )}
    </div>
  )
})

/* ============================================================================
 * 6. ChatCnQuestionnaire (`questionnaire.json`)
 * ========================================================================== */

export const ChatCnQuestionnaire = memo(function ChatCnQuestionnaire({
  item,
  onResolve,
  className,
}: {
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
  className?: string
}) {
  const [selected, setSelected] = useState<string>(item.recommended_option_id || item.options[0]?.id || '')
  const [note, setNote] = useState('')

  return (
    <div
      data-slot="chatcn-questionnaire"
      className={cn(
        'flex flex-col gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] p-3.5',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--accent)]">
          <Sliders size={12} />
          <span>{item.title || 'Questionnaire'}</span>
        </span>
        <span className="font-mono text-[10px] text-[var(--muted)]">
          {item.options.length} choices
        </span>
      </div>

      <div>
        <p className="text-[13.5px] font-semibold leading-snug text-[var(--fg)]">{item.question}</p>
        {item.context && <p className="mt-0.5 text-[12px] text-[var(--muted)]">{item.context}</p>}
      </div>

      <div className="grid gap-1.5">
        {item.options.map((opt, idx) => {
          const active = selected === opt.id
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => setSelected(opt.id)}
              className={cn(
                'flex cursor-pointer items-start gap-2.5 rounded-[10px] border px-3 py-2 text-left transition-colors',
                active
                  ? 'border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                  : 'border-[var(--border)] bg-[var(--card)]/55 hover:border-[var(--muted)]/50',
              )}
            >
              <span
                className="mt-0.5 flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full border font-mono text-[10px]"
                style={{
                  borderColor: active ? 'var(--accent)' : 'var(--border)',
                  backgroundColor: active ? 'var(--accent)' : 'transparent',
                  color: active ? 'var(--primary-fg)' : 'var(--muted)',
                }}
              >
                {active ? <Check size={10} /> : idx + 1}
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--fg)]">
                  <span>{opt.label}</span>
                  {opt.recommended && (
                    <span className="inline-flex items-center gap-0.5 rounded px-1.5 py-px font-mono text-[9.5px] text-[var(--accent)]">
                      <Sparkles size={9} />
                      Recommended
                    </span>
                  )}
                </div>
                {opt.description && (
                  <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{opt.description}</p>
                )}
              </div>
            </button>
          )
        })}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <input
          type="text"
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder="Optional details..."
          className="h-8 min-w-[160px] flex-1 rounded-[9px] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
        />
        <button
          type="button"
          onClick={() =>
            onResolve(item.id, {
              selected_option_id: selected || 'custom',
              selected_option_ids: selected ? [selected] : [],
              custom_answer: note.trim() || null,
            })
          }
          className="cursor-pointer rounded-[9px] bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
        >
          Submit answer
        </button>
      </div>
    </div>
  )
})
