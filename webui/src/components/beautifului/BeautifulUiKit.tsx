'use client'

import { useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  Check,
  ChevronDown,
  ChevronRight,
  CornerDownLeft,
  FileText,
  Globe,
  Loader2,
  Pencil,
  Search,
  Sparkles,
  Terminal,
} from '@/lib/themed-lucide'
import { cn } from '@/lib/utils'

/**
 * BeautifulUI (`beautifului.dev`) AI Agent Primitives adapted strictly to Zenko's
 * 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--card`, `--border`, `--fg`,
 * `--muted`, `--accent`) and global icon pack:
 * - `BeautifulUiApprovalCard` (`approval-card.json`)
 * - `BeautifulUiToolChips` (`tool-chips.json`)
 * - `BeautifulUiThinkingState` (`thinking-state.json`)
 */

/* ── 1. BeautifulUI Approval Card (Human-in-the-loop) ─────────────────────── */

export interface BeautifulUiApprovalProps {
  title: string
  description?: string
  toolName?: string
  command?: string
  status?: 'pending' | 'approved' | 'rejected'
  onApprove?: () => void
  onAlwaysAllow?: () => void
  onReject?: () => void
  className?: string
}

export function BeautifulUiApprovalCard({
  title,
  description,
  toolName,
  command,
  status = 'pending',
  onApprove,
  onAlwaysAllow,
  onReject,
  className,
}: BeautifulUiApprovalProps) {
  const reduced = useReducedMotion() === true
  const [selectedChoice, setSelectedChoice] = useState<'approve' | 'always' | 'deny'>('approve')
  const [resolved, setResolved] = useState<'approved' | 'rejected' | null>(
    status === 'pending' ? null : status,
  )

  const choices = [
    { id: 'approve' as const, label: 'Allow once', hint: 'Run this step only' },
    ...(onAlwaysAllow
      ? [{ id: 'always' as const, label: 'Always allow', hint: 'Trust this tool in session' }]
      : []),
    { id: 'deny' as const, label: 'Decline', hint: 'Skip and suggest alternative' },
  ]

  const commit = () => {
    if (selectedChoice === 'deny') {
      setResolved('rejected')
      onReject?.()
    } else if (selectedChoice === 'always') {
      setResolved('approved')
      onAlwaysAllow?.()
    } else {
      setResolved('approved')
      onApprove?.()
    }
  }

  return (
    <div
      data-slot="beautifului-approval-card"
      data-state={resolved ?? 'pending'}
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/90',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)]/65 px-3.5 py-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <span className="inline-flex size-5 shrink-0 items-center justify-center rounded-md bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-mono text-[10.5px] font-semibold tabular-nums text-[var(--accent)]">
            1
          </span>
          <span className="truncate text-[13px] font-medium text-[var(--fg)]">{title}</span>
        </div>
        {toolName ? (
          <span className="shrink-0 rounded-md border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
            {toolName}
          </span>
        ) : null}
      </div>

      <div className="flex flex-col gap-2.5 p-3.5">
        {description ? (
          <p className="text-[12px] leading-relaxed text-[var(--muted)]">{description}</p>
        ) : null}
        {command ? (
          <pre className="overflow-x-auto rounded-lg border border-[var(--border)]/70 bg-[var(--card)] px-2.5 py-1.5 font-mono text-[11.5px] text-[var(--fg)]/88">
            {command}
          </pre>
        ) : null}

        {resolved ? (
          <div className="inline-flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg)]/85">
            <Check className="size-3.5 text-[var(--accent)]" />
            <span>{resolved === 'approved' ? 'Approved — continuing run' : 'Declined'}</span>
          </div>
        ) : (
          <>
            <div className="flex flex-col gap-1">
              {choices.map((ch) => {
                const active = selectedChoice === ch.id
                return (
                  <button
                    key={ch.id}
                    type="button"
                    onClick={() => setSelectedChoice(ch.id)}
                    className={cn(
                      'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 text-left text-[12px] transition-colors',
                      active
                        ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] text-[var(--fg)]'
                        : 'border-transparent bg-transparent text-[var(--muted)] hover:bg-[var(--card)]/70 hover:text-[var(--fg)]',
                    )}
                  >
                    <span className="inline-flex items-center gap-2 font-medium">
                      <span
                        className={cn(
                          'grid size-3.5 place-items-center rounded-full border',
                          active ? 'border-[var(--accent)] bg-[var(--accent)]' : 'border-[var(--border-strong)]',
                        )}
                      >
                        {active ? <span className="size-1.5 rounded-full bg-[var(--bg)]" /> : null}
                      </span>
                      {ch.label}
                    </span>
                    <span className="font-mono text-[10.5px] text-[var(--muted)]/80">{ch.hint}</span>
                  </button>
                )
              })}
            </div>

            <div className="flex items-center justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={() => {
                  setResolved('rejected')
                  onReject?.()
                }}
                className="cursor-pointer rounded-full px-3 py-1 text-[12px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                Skip
              </button>
              <motion.button
                type="button"
                whileTap={reduced ? undefined : { scale: 0.97 }}
                onClick={commit}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-[var(--fg)] px-3.5 py-1 text-[12px] font-medium text-[var(--bg)] transition-opacity hover:opacity-90"
              >
                <span>Continue</span>
                <CornerDownLeft className="size-3" />
              </motion.button>
            </div>
          </>
        )}
      </div>
    </div>
  )
}

/* ── 2. BeautifulUI Tool Chips (Compact tool & diff chips) ────────────────── */

export interface BeautifulUiToolStep {
  id: string
  kind: 'think' | 'read' | 'write' | 'run'
  label: string
  chip: string
  detail?: string
  additions?: number
  deletions?: number
  status?: 'running' | 'done' | 'error'
}

const TOOL_CHIP_ICON = {
  think: Sparkles,
  read: FileText,
  write: Pencil,
  run: Terminal,
} as const

export function BeautifulUiToolChips({
  header,
  steps,
  inline = false,
  onToggleStep,
  className,
}: {
  header?: string
  steps: readonly BeautifulUiToolStep[]
  inline?: boolean
  onToggleStep?: (stepId: string) => void
  className?: string
}) {
  const [openIds, setOpenIds] = useState<Record<string, boolean>>({})

  const toggle = (id: string) => {
    if (onToggleStep) {
      onToggleStep(id)
      return
    }
    setOpenIds((prev) => ({ ...prev, [id]: !prev[id] }))
  }

  return (
    <div
      data-slot="beautifului-tool-chips"
      data-inline={inline ? 'true' : undefined}
      className={cn(
        inline
          ? 'flex w-full min-w-0 flex-col gap-0.5 overflow-hidden'
          : 'flex w-full min-w-0 flex-col gap-1.5 overflow-hidden rounded-[var(--radius)] border border-[var(--border)]/80 bg-[var(--surface)]/75 p-2.5',
        className,
      )}
    >
      {header ? (
        <div className="px-1 font-mono text-[11px] text-[var(--muted)]">{header}</div>
      ) : null}
      <div className="flex min-w-0 flex-col gap-1">
        {steps.map((step) => {
          const Icon = TOOL_CHIP_ICON[step.kind] || Terminal
          const expanded = Boolean(openIds[step.id])
          return (
            <div key={step.id} className="flex min-w-0 flex-col">
              <button
                type="button"
                onClick={() => (onToggleStep || step.detail) && toggle(step.id)}
                className={cn(
                  'group flex w-full min-w-0 cursor-pointer items-center gap-2 overflow-hidden rounded-md text-left text-[12.5px] transition-colors hover:bg-[var(--card)]/70',
                  inline ? 'px-1 py-0.5' : 'px-1.5 py-1',
                )}
              >
                {step.status === 'running' ? (
                  <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
                ) : (
                  <Icon className="size-3.5 shrink-0 text-[var(--muted)] group-hover:text-[var(--fg)]" />
                )}
                <span className="shrink-0 whitespace-nowrap text-[var(--muted)] group-hover:text-[var(--fg)]">
                  {step.label}
                </span>
                <span className="inline-flex min-w-0 max-w-full items-center gap-1.5 overflow-hidden rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[11px] text-[var(--fg)]/90">
                  <span className="truncate">{step.chip}</span>
                  {typeof step.additions === 'number' || typeof step.deletions === 'number' ? (
                    <span className="shrink-0 text-[10px] text-[var(--accent)]">
                      {step.additions ? `+${step.additions}` : ''}
                      {step.deletions ? ` -${step.deletions}` : ''}
                    </span>
                  ) : null}
                </span>
                {!onToggleStep && step.detail ? (
                  <ChevronRight
                    className={cn(
                      'ml-auto size-3 shrink-0 text-[var(--muted)]/60 transition-transform',
                      expanded && 'rotate-90',
                    )}
                  />
                ) : null}
              </button>
              <AnimatePresence initial={false}>
                {!onToggleStep && expanded && step.detail ? (
                  <motion.pre
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: 'auto', opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={{ duration: 0.16 }}
                    className="ml-6 mt-1 overflow-x-auto rounded-md border border-[var(--border)]/65 bg-[var(--card)]/80 px-2.5 py-1.5 font-mono text-[11px] leading-relaxed text-[var(--muted)]"
                  >
                    {step.detail}
                  </motion.pre>
                ) : null}
              </AnimatePresence>
            </div>
          )
        })}
      </div>
    </div>
  )
}

/* ── 3. BeautifulUI Thinking State (Expandable Trace) ─────────────────────── */

export interface BeautifulUiThinkingRow {
  primary: string
  secondary?: string
  mono?: boolean
  done?: boolean
}

export function BeautifulUiThinkingState({
  mode = 'reasoning',
  label = 'Thinking',
  durationLabel,
  streaming = true,
  rows,
  defaultOpen = true,
  className,
}: {
  mode?: 'steps' | 'reasoning' | 'search' | 'coding'
  label?: string
  durationLabel?: string
  streaming?: boolean
  rows: readonly BeautifulUiThinkingRow[]
  defaultOpen?: boolean
  className?: string
}) {
  const [open, setOpen] = useState(defaultOpen || streaming)
  const ModeIcon =
    mode === 'search' ? Search : mode === 'coding' ? Terminal : mode === 'steps' ? Sparkles : Globe

  return (
    <div
      data-slot="beautifului-thinking-state"
      data-mode={mode}
      data-streaming={streaming ? 'true' : undefined}
      className={cn(
        'w-full min-w-0 rounded-[var(--radius)] border border-[var(--border)]/75 bg-[var(--surface)]/70 px-3 py-2',
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-2 text-left text-[12.5px]"
      >
        <span className="inline-flex min-w-0 items-center gap-2">
          {streaming ? (
            <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
          ) : (
            <ModeIcon className="size-3.5 shrink-0 text-[var(--accent)]" />
          )}
          <span className="truncate font-medium text-[var(--fg)]/90">{label}</span>
          {durationLabel ? (
            <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]">
              {durationLabel}
            </span>
          ) : null}
        </span>
        <ChevronDown
          className={cn(
            'size-3.5 shrink-0 text-[var(--muted)] transition-transform duration-150',
            open && 'rotate-180',
          )}
        />
      </button>

      {open && rows.length > 0 ? (
        <div className="mt-2 flex flex-col gap-1 border-l border-[var(--border)] pl-3">
          {rows.map((r, idx) => (
            <div key={idx} className="flex items-start gap-2 text-[12px] leading-relaxed">
              {mode === 'steps' ? (
                r.done === false && streaming ? (
                  <Loader2 className="mt-0.5 size-3 shrink-0 animate-spin text-[var(--accent)]" />
                ) : (
                  <Check className="mt-0.5 size-3 shrink-0 text-[var(--muted)]" />
                )
              ) : null}
              <span className={cn('min-w-0 flex-1 text-[var(--muted)]', r.mono && 'font-mono text-[11.5px]')}>
                {r.primary}
              </span>
              {r.secondary ? (
                <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]/75">
                  {r.secondary}
                </span>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  )
}
