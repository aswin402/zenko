'use client'

/**
 * Extended `@assistant-ui` Elements completing full 19/19 coverage alongside
 * the existing `webui/src/components/assistant-ui/elements/*` suite:
 * - `AuiRetrievalChunks` (`elements/retrieval-chunks`)
 * - `AuiAgentPlan` (`elements/agent-plan`)
 * - `AuiApprovalCard` (`elements/approval-card`)
 * - `AuiConversationMap` (`@assistant-ui/conversation-map`)
 * - `AuiContextDisplay` (`elements/context-display`)
 *
 * Strictly inherits Zenko's 60/30/10 theme tokens, global icon pack, and
 * single-surface per-component chrome (zero extra outer wrapper borders).
 */

import { useState } from 'react'
import {
  Check,
  ChevronDown,
  Circle,
  CircleX,
  Compass,
  Database,
  FileText,
  Gauge,
  ListChecks,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  Terminal,
} from 'lucide-react'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/chatcn/popover'
import { cn } from '@/lib/utils'

/* ── 1. elements/retrieval-chunks ────────────────────────────────────────── */

export interface AuiRetrievedChunkItem {
  id: string
  source: string
  section?: string
  score: number
  excerpt: string
}

export function AuiRetrievalChunks({
  title = 'Retrieved Context',
  chunks,
  defaultOpen = true,
  className,
}: {
  title?: string
  chunks: readonly AuiRetrievedChunkItem[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const [expandedId, setExpandedId] = useState<string | null>(chunks[0]?.id ?? null)

  return (
    <div
      data-slot="aui-retrieval-chunks"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/80 text-[12.5px]',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/70"
      >
        <span className="inline-flex items-center gap-2 font-medium text-[var(--fg)]">
          <Database className="size-3.5 text-[var(--accent)]" />
          <span>{title}</span>
          <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-px font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {chunks.length} chunks
          </span>
        </span>
        <ChevronDown
          className={cn(
            'size-3.5 text-[var(--muted)] transition-transform duration-150',
            open && 'rotate-180',
          )}
        />
      </button>

      {open ? (
        <div className="divide-y divide-[var(--border)]/65 border-t border-[var(--border)]/70">
          {chunks.map((chunk) => {
            const pct = Math.round(Math.max(0, Math.min(1, chunk.score)) * 100)
            const isExp = expandedId === chunk.id
            return (
              <div key={chunk.id} className="px-3.5 py-2.5">
                <button
                  type="button"
                  onClick={() => setExpandedId((prev) => (prev === chunk.id ? null : chunk.id))}
                  className="flex w-full cursor-pointer items-center justify-between gap-2 text-left"
                >
                  <span className="inline-flex min-w-0 items-center gap-1.5">
                    <FileText className="size-3.5 shrink-0 text-[var(--muted)]" />
                    <span className="truncate font-mono text-[11.5px] font-medium text-[var(--fg)]">
                      {chunk.source}
                    </span>
                    {chunk.section ? (
                      <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                        · {chunk.section}
                      </span>
                    ) : null}
                  </span>
                  <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[10.5px] tabular-nums text-[var(--accent)]">
                    <span className="h-1.5 w-10 overflow-hidden rounded-full bg-[var(--border)]">
                      <span
                        className="block h-full rounded-full bg-[var(--accent)]"
                        style={{ width: `${pct}%` }}
                      />
                    </span>
                    {pct}%
                  </span>
                </button>
                {isExp ? (
                  <p className="mt-1.5 rounded-md bg-[var(--card)]/70 px-2.5 py-2 font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
                    {chunk.excerpt}
                  </p>
                ) : null}
              </div>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}

/* ── 2. elements/agent-plan ──────────────────────────────────────────────── */

export interface AuiAgentPlanStep {
  id: string
  title: string
  detail?: string
  status: 'done' | 'in_progress' | 'pending'
}

export function AuiAgentPlan({
  title = 'Execution Plan',
  subtitle,
  steps,
  defaultOpen = true,
  className,
}: {
  title?: string
  subtitle?: string
  steps: readonly AuiAgentPlanStep[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen)
  const doneCount = steps.filter((s) => s.status === 'done').length
  const pct = steps.length > 0 ? Math.round((doneCount / steps.length) * 100) : 0

  return (
    <div
      data-slot="aui-agent-plan"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-3 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--card)]/65"
      >
        <div className="flex min-w-0 items-center gap-2">
          <ListChecks className="size-4 shrink-0 text-[var(--accent)]" />
          <div className="min-w-0">
            <div className="truncate text-[13px] font-medium text-[var(--fg)]">{title}</div>
            {subtitle ? (
              <div className="truncate text-[11px] text-[var(--muted)]">{subtitle}</div>
            ) : null}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {doneCount}/{steps.length}
          </span>
          <span className="h-1.5 w-14 overflow-hidden rounded-full bg-[var(--border)]">
            <span
              className="block h-full rounded-full bg-[var(--accent)] transition-all"
              style={{ width: `${pct}%` }}
            />
          </span>
          <ChevronDown
            className={cn(
              'size-3.5 text-[var(--muted)] transition-transform duration-150',
              open && 'rotate-180',
            )}
          />
        </div>
      </button>

      {open ? (
        <ol className="divide-y divide-[var(--border)]/55 border-t border-[var(--border)]/70 px-3.5">
          {steps.map((step, idx) => (
            <li key={step.id} className="flex items-start gap-2.5 py-2.5 text-[12.5px]">
              <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center">
                {step.status === 'done' ? (
                  <span className="grid size-4 place-items-center rounded-full bg-[color-mix(in_srgb,var(--accent)_18%,var(--card))] text-[var(--accent)]">
                    <Check className="size-2.5" strokeWidth={2.6} />
                  </span>
                ) : step.status === 'in_progress' ? (
                  <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
                ) : (
                  <Circle className="size-3 text-[var(--muted)]/55" />
                )}
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-baseline gap-2">
                  <span className="font-mono text-[10.5px] text-[var(--muted)]">
                    {String(idx + 1).padStart(2, '0')}
                  </span>
                  <span
                    className={cn(
                      'leading-snug',
                      step.status === 'done'
                        ? 'text-[var(--muted)] line-through decoration-[var(--muted)]/50'
                        : step.status === 'in_progress'
                          ? 'font-medium text-[var(--fg)]'
                          : 'text-[var(--fg)]/85',
                    )}
                  >
                    {step.title}
                  </span>
                </div>
                {step.detail ? (
                  <div className="mt-0.5 pl-6 text-[11px] text-[var(--muted)]">{step.detail}</div>
                ) : null}
              </div>
            </li>
          ))}
        </ol>
      ) : null}
    </div>
  )
}

/* ── 3. elements/approval-card ───────────────────────────────────────────── */

export function AuiApprovalCard({
  toolName,
  summary,
  command,
  risk = 'medium',
  status: statusProp,
  onApprove,
  onApproveAlways,
  onDeny,
  className,
}: {
  toolName: string
  summary: string
  command?: string
  risk?: 'low' | 'medium' | 'high'
  status?: 'pending' | 'approved' | 'denied'
  onApprove?: () => void
  onApproveAlways?: () => void
  onDeny?: () => void
  className?: string
}) {
  const [localStatus, setLocalStatus] = useState<'pending' | 'approved' | 'denied'>('pending')
  const effective = statusProp || localStatus

  return (
    <div
      data-slot="aui-approval-card"
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85 p-3.5 text-[12.5px]',
        className,
      )}
    >
      <div className="flex items-start justify-between gap-2.5">
        <div className="flex min-w-0 items-start gap-2.5">
          <span className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-md bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--accent)]">
            {effective === 'approved' ? (
              <ShieldCheck className="size-3.5" />
            ) : (
              <ShieldAlert className="size-3.5" />
            )}
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="font-mono text-[12px] font-semibold text-[var(--fg)]">
                {toolName}
              </span>
              <span
                className={cn(
                  'rounded-full border px-1.5 py-px font-mono text-[9.5px] uppercase',
                  risk === 'high'
                    ? 'border-[var(--destructive)]/45 text-[var(--destructive)]'
                    : 'border-[var(--border)] text-[var(--muted)]',
                )}
              >
                {risk} risk
              </span>
            </div>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">{summary}</p>
          </div>
        </div>
      </div>

      {command ? (
        <div className="mt-2.5 flex items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)]/75 bg-[var(--bg)]/85 px-2.5 py-1.5 font-mono text-[11.5px] text-[var(--fg)]/90">
          <Terminal className="size-3 shrink-0 text-[var(--muted)]" />
          <code className="truncate">{command}</code>
        </div>
      ) : null}

      {effective === 'pending' ? (
        <div className="mt-3 flex flex-wrap items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => {
              setLocalStatus('denied')
              onDeny?.()
            }}
            className="h-7 cursor-pointer rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[11.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
          >
            Deny
          </button>
          {onApproveAlways ? (
            <button
              type="button"
              onClick={() => {
                setLocalStatus('approved')
                onApproveAlways()
              }}
              className="h-7 cursor-pointer rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55"
            >
              Always allow
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => {
              setLocalStatus('approved')
              onApprove?.()
            }}
            className="h-7 cursor-pointer rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 text-[11.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
          >
            Approve
          </button>
        </div>
      ) : (
        <div className="mt-2.5 flex items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
          {effective === 'approved' ? (
            <>
              <Check className="size-3.5 text-[var(--accent)]" />
              <span>Approved — tool execution permitted</span>
            </>
          ) : (
            <>
              <CircleX className="size-3.5 text-[var(--destructive)]" />
              <span>Denied — execution cancelled</span>
            </>
          )}
        </div>
      )}
    </div>
  )
}

/* ── 4. @assistant-ui/conversation-map ───────────────────────────────────── */

export interface AuiConversationMapNode {
  id: string
  role: 'user' | 'assistant' | 'tools'
  label: string
  detail?: string
}

export function AuiConversationMap({
  nodes,
  activeId,
  onSelect,
  className,
}: {
  nodes: readonly AuiConversationMapNode[]
  activeId?: string
  onSelect?: (id: string) => void
  className?: string
}) {
  const [selected, setSelected] = useState(activeId || nodes[nodes.length - 1]?.id || '')
  const current = selected || activeId

  return (
    <div
      data-slot="aui-conversation-map"
      className={cn(
        'flex w-full items-center justify-between gap-3 rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/85 px-3 py-2.5',
        className,
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="mb-1.5 flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Compass className="size-3 text-[var(--accent)]" />
          <span>Conversation Map</span>
          <span className="opacity-70">· {nodes.length} turns</span>
        </div>
        <div className="flex flex-col gap-1">
          {nodes.map((node) => {
            const isActive = node.id === current
            return (
              <button
                key={node.id}
                type="button"
                onClick={() => {
                  setSelected(node.id)
                  onSelect?.(node.id)
                }}
                className={cn(
                  'group flex cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-left transition-colors',
                  isActive
                    ? 'bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))] text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:bg-[var(--card)]/70 hover:text-[var(--fg)]',
                )}
              >
                <span
                  className={cn(
                    'h-1.5 shrink-0 rounded-full transition-all',
                    isActive
                      ? 'w-4 bg-[var(--accent)]'
                      : node.role === 'user'
                        ? 'w-2 bg-[var(--fg)]/45'
                        : 'w-2.5 bg-[var(--border-strong)]',
                  )}
                />
                <span className="truncate text-[12px] font-medium">{node.label}</span>
                {node.detail ? (
                  <span className="ml-auto shrink-0 font-mono text-[10px] text-[var(--muted)]">
                    {node.detail}
                  </span>
                ) : null}
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
}

/* ── 5. elements/context-display ─────────────────────────────────────────── */

export interface AuiContextSegment {
  key: string
  label: string
  tokens: number
}

function fmtCompactTok(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
  if (n >= 1_000) return `${(n / 1_000).toFixed(n >= 10_000 ? 0 : 1)}k`
  return String(Math.round(n))
}

export function AuiContextDisplay({
  used,
  limit,
  model,
  segments = [],
  menuAnimation,
  className,
  panelClassName,
}: {
  used: number
  limit: number
  model?: string
  segments?: readonly AuiContextSegment[]
  menuAnimation?: string
  className?: string
  panelClassName?: string
}) {
  const safeLimit = Math.max(1, limit)
  const pct = Math.min(100, Math.round((used / safeLimit) * 100))

  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-slot="aui-context-display"
          className={cn(
            'inline-flex h-7 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2.5 font-mono text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]',
            className,
          )}
        >
          <Gauge className="size-3.5 text-[var(--accent)]" />
          <span className="font-medium tabular-nums text-[var(--fg)]">{pct}%</span>
          <span className="h-1.5 w-8 overflow-hidden rounded-full bg-[var(--border)]">
            <span
              className="block h-full rounded-full bg-[var(--accent)]"
              style={{ width: `${pct}%` }}
            />
          </span>
          <span className="hidden tabular-nums opacity-80 sm:inline">
            {fmtCompactTok(used)}/{fmtCompactTok(safeLimit)}
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        data-composer-menu-anim={menuAnimation}
        className={cn(
          'w-72 rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)] p-3 text-xs shadow-xl',
          panelClassName,
        )}
      >
        <div className="flex items-baseline justify-between border-b border-[var(--border)]/70 pb-2">
          <span className="font-medium text-[var(--fg)]">Context Display</span>
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {fmtCompactTok(used)} / {fmtCompactTok(safeLimit)} ({pct}%)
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
                  {fmtCompactTok(seg.tokens)}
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
      </PopoverContent>
    </Popover>
  )
}
