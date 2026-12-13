'use client'

import { useRef, useState } from 'react'
import { Check, ChevronDown, ChevronRight, CircleCheck, CircleX, Copy, Loader2, Terminal } from 'lucide-react'
import { CompactHorizontalScrollOverlay } from '@/components/ui/CompactScrollThumb'
import { cn } from '@/lib/utils'

/**
 * Clean shadcn/ui New-York style variants (`code-block`, `questionnaire`, `trace`)
 * strictly inheriting Zenko's global 60/30/10 theme tokens & global icon pack.
 */

export function ShadcnCodeBlock({
  code,
  language = 'text',
  filename,
  showLineNumbers = true,
  defaultWrap = false,
  className,
}: {
  code: string
  language?: string
  filename?: string
  showLineNumbers?: boolean
  defaultWrap?: boolean
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  const [wrap, setWrap] = useState(defaultWrap)
  const scrollRef = useRef<HTMLDivElement>(null)
  const lines = code.replace(/\n$/, '').split('\n')

  const handleCopy = () => {
    navigator.clipboard?.writeText(code).catch(() => {})
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1500)
  }

  return (
    <div
      data-slot="shadcn-code-block"
      className={cn(
        'overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)] px-3 py-1.5">
        <div className="flex min-w-0 items-center gap-2">
          <Terminal className="size-3.5 shrink-0 text-[var(--muted)]" />
          <span className="truncate font-mono text-[11px] font-medium text-[var(--fg)]">
            {filename || language}
          </span>
          {filename && language ? (
            <span className="rounded bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              {language}
            </span>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() => setWrap((w) => !w)}
            className="cursor-pointer rounded px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            {wrap ? 'No wrap' : 'Wrap'}
          </button>
          <button
            type="button"
            onClick={handleCopy}
            aria-label={copied ? 'Copied code' : 'Copy code'}
            className="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            {copied ? <Check className="size-3 text-[var(--accent)]" /> : <Copy className="size-3" />}
            <span>{copied ? 'Copied' : 'Copy'}</span>
          </button>
        </div>
      </div>
      <div className="relative">
        <div
          ref={scrollRef}
          className="scrollbar-hide overflow-x-auto p-3 pb-4 font-mono text-[12px] leading-relaxed"
        >
          <pre className={cn('m-0', wrap && 'whitespace-pre-wrap break-words')}>
            {lines.map((line, i) => (
              <div key={i} className="flex gap-3">
                {showLineNumbers ? (
                  <span className="w-6 shrink-0 select-none text-right text-[11px] tabular-nums text-[var(--muted)]/55">
                    {i + 1}
                  </span>
                ) : null}
                <code className="min-w-0 flex-1">{line || ' '}</code>
              </div>
            ))}
          </pre>
        </div>
        <CompactHorizontalScrollOverlay targetRef={scrollRef} insetPx={10} />
      </div>
    </div>
  )
}

export interface ShadcnQuestionOption {
  id: string
  label: string
  description?: string
}

export function ShadcnQuestionnaire({
  title,
  prompt,
  options,
  defaultValue,
  onSubmit,
  className,
}: {
  title?: string
  prompt: string
  options: readonly ShadcnQuestionOption[]
  defaultValue?: string
  onSubmit?: (value: string) => void
  className?: string
}) {
  const [selected, setSelected] = useState(defaultValue || options[0]?.id || '')
  const [submitted, setSubmitted] = useState(false)

  return (
    <div
      data-slot="shadcn-questionnaire"
      className={cn(
        'flex flex-col gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)] p-4',
        className,
      )}
    >
      <div>
        {title ? (
          <div className="font-mono text-[10.5px] font-medium uppercase tracking-wider text-[var(--muted)]">
            {title}
          </div>
        ) : null}
        <div className="mt-0.5 text-[13.5px] font-medium text-[var(--fg)]">{prompt}</div>
      </div>
      <div role="radiogroup" className="flex flex-col gap-1.5">
        {options.map((opt) => {
          const checked = selected === opt.id
          return (
            <button
              key={opt.id}
              type="button"
              role="radio"
              aria-checked={checked}
              onClick={() => {
                setSelected(opt.id)
                setSubmitted(false)
              }}
              className={cn(
                'flex cursor-pointer items-start gap-2.5 rounded-[var(--radius-sm)] border px-3 py-2 text-left transition-colors',
                checked
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))]'
                  : 'border-[var(--border)] bg-[var(--surface)]/70 hover:border-[var(--border-strong)]',
              )}
            >
              <span
                className={cn(
                  'mt-0.5 grid size-4 shrink-0 place-items-center rounded-full border',
                  checked ? 'border-[var(--accent)] bg-[var(--accent)]' : 'border-[var(--border-strong)]',
                )}
              >
                {checked ? <span className="size-1.5 rounded-full bg-[var(--primary-fg)]" /> : null}
              </span>
              <span className="min-w-0 flex-1">
                <span className="block text-[12.5px] font-medium text-[var(--fg)]">{opt.label}</span>
                {opt.description ? (
                  <span className="mt-0.5 block text-[11.5px] text-[var(--muted)]">
                    {opt.description}
                  </span>
                ) : null}
              </span>
            </button>
          )
        })}
      </div>
      <div className="flex items-center justify-end gap-2">
        {submitted ? (
          <span className="inline-flex items-center gap-1 font-mono text-[11px] text-[var(--accent)]">
            <Check className="size-3" /> Submitted
          </span>
        ) : null}
        <button
          type="button"
          onClick={() => {
            setSubmitted(true)
            onSubmit?.(selected)
          }}
          className="cursor-pointer rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
        >
          Confirm selection
        </button>
      </div>
    </div>
  )
}

export interface ShadcnTraceSpan {
  id: string
  label: string
  detail?: string
  status: 'done' | 'running' | 'error'
  durationMs?: number
  output?: string
}

export function ShadcnTrace({
  title = 'Execution Trace',
  spans,
  compact = false,
  className,
}: {
  title?: string
  spans: readonly ShadcnTraceSpan[]
  compact?: boolean
  className?: string
}) {
  const [openIds, setOpenIds] = useState<Record<string, boolean>>({})
  const totalMs = spans.reduce((acc, s) => acc + (s.durationMs || 0), 0)

  const toggle = (id: string) => setOpenIds((prev) => ({ ...prev, [id]: !prev[id] }))

  return (
    <div
      data-slot="shadcn-trace"
      className={cn(
        'overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface)] px-3 py-1.5">
        <span className="text-[12px] font-medium text-[var(--fg)]">{title}</span>
        <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {spans.length} spans{totalMs > 0 ? ` · ${totalMs} ms` : ''}
        </span>
      </div>
      <div className="divide-y divide-[var(--border)]/65">
        {spans.map((span) => {
          const expanded = Boolean(openIds[span.id])
          return (
            <div key={span.id} className={cn(compact ? 'px-2.5 py-1.5' : 'px-3 py-2')}>
              <button
                type="button"
                onClick={() => span.output && toggle(span.id)}
                className="flex w-full cursor-pointer items-center gap-2 text-left"
              >
                {span.output ? (
                  expanded ? (
                    <ChevronDown className="size-3 shrink-0 text-[var(--muted)]" />
                  ) : (
                    <ChevronRight className="size-3 shrink-0 text-[var(--muted)]" />
                  )
                ) : (
                  <span className="w-3 shrink-0" />
                )}
                {span.status === 'running' ? (
                  <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
                ) : span.status === 'error' ? (
                  <CircleX className="size-3.5 shrink-0 text-[var(--destructive)]" />
                ) : (
                  <CircleCheck className="size-3.5 shrink-0 text-[var(--accent)]" />
                )}
                <span className="text-[12px] font-medium text-[var(--fg)]">{span.label}</span>
                {span.detail ? (
                  <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-[var(--muted)]">
                    {span.detail}
                  </span>
                ) : (
                  <span className="flex-1" />
                )}
                {typeof span.durationMs === 'number' ? (
                  <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                    {span.durationMs} ms
                  </span>
                ) : null}
              </button>
              {expanded && span.output ? (
                <pre className="mt-1.5 ml-5 overflow-x-auto rounded bg-[var(--bg)] p-2 font-mono text-[11px] text-[var(--muted)]">
                  {span.output}
                </pre>
              ) : null}
            </div>
          )
        })}
      </div>
    </div>
  )
}
