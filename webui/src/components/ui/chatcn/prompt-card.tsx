'use client'

/**
 * Zenko Prompt / Document Canvas Card (`PromptCard`).
 *
 * Inspired by ChatGPT's calm copyable Prompt Canvas card and engineered for
 * Zenko's strict 60/30/10 theme token system (`var(--bg)`, `var(--surface)`,
 * `var(--card)`, `var(--border)`, `var(--fg)`, `var(--muted)`, `var(--accent)`).
 *
 * Features:
 * - Rich formatted prose rendering (headings, paragraphs, bold, lists) instead of raw code
 * - 1-click Copy of exact raw prompt text with tactile checkmark confirmation
 * - Accessible Fullscreen Reader Modal (via portal) with word/char count,
 *   Formatted / Raw view switch, Escape/backdrop dismiss, and primary Copy button
 * - 6 minimal, modern theme-native variants customizable in Appearance Studio
 */
import * as React from 'react'
import { createPortal } from 'react-dom'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import {
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  FileText,
  Maximize2,
  Sparkles,
  X,
} from 'lucide-react'
import { cn } from '@/lib/utils'

export type PromptCardVariant =
  | 'chatgpt_canvas'
  | 'obsidian_framed'
  | 'editorial_sheet'
  | 'minimal_hairline'
  | 'accent_tinted'
  | 'mono_spec'

interface VariantStyleSpec {
  container: string
  header: string
  title: string
  body: string
  fadeColor: string
  showIcon?: 'doc' | 'sparkle'
  showStats?: boolean
  monoHeader?: boolean
}

const PROMPT_CARD_VARIANT_SPEC: Readonly<Record<PromptCardVariant, VariantStyleSpec>> = {
  chatgpt_canvas: {
    container:
      'rounded-[14px] border border-[var(--border)] bg-[color-mix(in_srgb,var(--surface)_94%,var(--bg))] shadow-[0_1px_2px_rgba(0,0,0,0.08)]',
    header: 'px-5 pt-3.5 pb-1',
    title: 'text-[12.5px] font-normal tracking-[-0.005em] text-[var(--muted)]',
    body: 'px-5 pt-1.5 pb-5',
    fadeColor: 'color-mix(in srgb, var(--surface) 94%, var(--bg))',
  },
  obsidian_framed: {
    container:
      'overflow-hidden rounded-[12px] border border-[var(--border)] bg-[var(--surface)]/92',
    header:
      'border-b border-[var(--border)]/75 bg-[color-mix(in_srgb,var(--card)_55%,var(--surface))] px-4 py-2.5',
    title: 'text-[12.5px] font-medium text-[var(--fg)]/88',
    body: 'px-5 py-4',
    fadeColor: 'var(--surface)',
    showIcon: 'doc',
    showStats: true,
  },
  editorial_sheet: {
    container:
      'rounded-r-[12px] rounded-l-[3px] border border-[var(--border)]/80 border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/78',
    header: 'px-5 pt-3.5 pb-1',
    title: 'text-[12px] font-medium tracking-[0.01em] text-[var(--muted)]',
    body: 'px-5 pt-1.5 pb-5',
    fadeColor: 'var(--surface)',
  },
  minimal_hairline: {
    container: 'rounded-[12px] border border-[var(--border)]/80 bg-transparent',
    header: 'px-4 pt-3 pb-1',
    title: 'text-[12px] font-normal text-[var(--muted)]',
    body: 'px-4 pt-1 pb-4',
    fadeColor: 'var(--bg)',
  },
  accent_tinted: {
    container:
      'rounded-[14px] border border-[color-mix(in_srgb,var(--accent)_26%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_5%,var(--surface))]',
    header: 'px-5 pt-3.5 pb-1',
    title: 'text-[12.5px] font-medium text-[var(--fg)]/85',
    body: 'px-5 pt-1.5 pb-5',
    fadeColor: 'color-mix(in srgb, var(--accent) 5%, var(--surface))',
    showIcon: 'sparkle',
  },
  mono_spec: {
    container:
      'overflow-hidden rounded-[10px] border border-[var(--border-strong)]/70 bg-[var(--surface)]/85',
    header: 'border-b border-[var(--border)]/70 px-4 py-2',
    title: 'font-mono text-[11px] uppercase tracking-[0.06em] text-[var(--muted)]',
    body: 'px-4 py-3.5',
    fadeColor: 'var(--surface)',
    showStats: true,
    monoHeader: true,
  },
}

const PROMPT_PROSE_COMPONENTS: Components = {
  h1: ({ children }) => (
    <h1 className="mt-4 mb-2.5 text-[17px] font-semibold tracking-[-0.015em] text-[var(--fg)] first:mt-0">
      {children}
    </h1>
  ),
  h2: ({ children }) => (
    <h2 className="mt-4 mb-2 text-[15px] font-semibold tracking-[-0.01em] text-[var(--fg)] first:mt-0">
      {children}
    </h2>
  ),
  h3: ({ children }) => (
    <h3 className="mt-3.5 mb-1.5 text-[14px] font-semibold text-[var(--fg)] first:mt-0">
      {children}
    </h3>
  ),
  p: ({ children }) => (
    <p className="my-2.5 text-[14px] leading-[1.68] text-[var(--fg)]/92 first:mt-0 last:mb-0">
      {children}
    </p>
  ),
  strong: ({ children }) => <strong className="font-semibold text-[var(--fg)]">{children}</strong>,
  em: ({ children }) => <em className="italic text-[var(--fg)]/90">{children}</em>,
  ul: ({ children }) => (
    <ul className="my-2.5 list-disc space-y-1 pl-5 text-[14px] leading-[1.65] text-[var(--fg)]/92 marker:text-[var(--muted)]">
      {children}
    </ul>
  ),
  ol: ({ children }) => (
    <ol className="my-2.5 list-decimal space-y-1 pl-5 text-[14px] leading-[1.65] text-[var(--fg)]/92 marker:text-[var(--muted)] marker:tabular-nums">
      {children}
    </ol>
  ),
  li: ({ children }) => <li className="pl-0.5">{children}</li>,
  blockquote: ({ children }) => (
    <blockquote className="my-2.5 border-l-2 border-[var(--border-strong)] pl-3.5 text-[13.5px] text-[var(--muted)]">
      {children}
    </blockquote>
  ),
  code: ({ children }) => (
    <code className="rounded bg-[var(--card)]/90 px-1.5 py-0.5 font-mono text-[12.5px] text-[var(--fg)]">
      {children}
    </code>
  ),
  hr: () => <hr className="my-4 border-0 border-t border-[var(--border)]/70" />,
}

function countWords(text: string): number {
  let count = 0
  let inWord = false
  for (let i = 0; i < text.length; i++) {
    const isWs = text.charCodeAt(i) <= 32
    if (!isWs && !inWord) {
      count += 1
      inWord = true
    } else if (isWs) {
      inWord = false
    }
  }
  return count
}

function countNonEmptyLines(text: string): number {
  let count = 0
  for (const line of text.split('\n')) {
    if (line.trim().length > 0) count += 1
  }
  return count
}

function resolvePromptVariant(raw?: string): PromptCardVariant {
  if (raw && raw in PROMPT_CARD_VARIANT_SPEC) {
    return raw as PromptCardVariant
  }
  return 'chatgpt_canvas'
}

export interface PromptCardProps {
  title?: string
  content: string
  variant?: string
  streaming?: boolean
  className?: string
}

export const PromptCard = React.memo(function PromptCard({
  title = 'Prompt',
  content,
  variant,
  streaming = false,
  className,
}: PromptCardProps) {
  const resolvedVariant = resolvePromptVariant(variant)
  const spec = PROMPT_CARD_VARIANT_SPEC[resolvedVariant]
  const [copied, setCopied] = React.useState(false)
  const [expandedInline, setExpandedInline] = React.useState(false)
  const [modalOpen, setModalOpen] = React.useState(false)
  const [modalView, setModalView] = React.useState<'formatted' | 'raw'>('formatted')
  const copyTimerRef = React.useRef<number | null>(null)

  const trimmed = content.trim()
  const words = React.useMemo(() => countWords(trimmed), [trimmed])
  const chars = trimmed.length
  const lineCount = React.useMemo(() => countNonEmptyLines(trimmed), [trimmed])
  const isLongPrompt = !streaming && (lineCount > 14 || chars > 960)

  const handleCopy = React.useCallback(async () => {
    if (!trimmed) return
    try {
      await navigator.clipboard.writeText(trimmed)
      setCopied(true)
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current)
      copyTimerRef.current = window.setTimeout(() => setCopied(false), 1800)
    } catch {
      // Clipboard blocked in non-secure context
    }
  }, [trimmed])

  React.useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current)
    }
  }, [])

  React.useEffect(() => {
    if (!modalOpen) return
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape') {
        ev.preventDefault()
        setModalOpen(false)
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [modalOpen])

  const headerIcon =
    spec.showIcon === 'doc' ? (
      <FileText aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
    ) : spec.showIcon === 'sparkle' ? (
      <Sparkles aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
    ) : null

  return (
    <>
      <section
        data-slot="prompt-card"
        data-prompt-card-variant={resolvedVariant}
        aria-label={title}
        className={cn(
          'group/prompt-card relative my-4 min-w-0 transition-colors',
          spec.container,
          className,
        )}
      >
        <div className={cn('flex items-center justify-between gap-3', spec.header)}>
          <div className="flex min-w-0 items-center gap-2">
            {headerIcon}
            <span className={cn('truncate', spec.title)}>{title}</span>
            {spec.showStats && words > 0 ? (
              <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]/80 tabular-nums">
                {spec.monoHeader ? `· ${words}w` : `${words} words`}
              </span>
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <button
              type="button"
              onClick={() => void handleCopy()}
              title={copied ? 'Copied prompt' : 'Copy prompt'}
              aria-label={copied ? 'Copied prompt' : 'Copy prompt'}
              className={cn(
                'inline-flex size-7 cursor-pointer items-center justify-center rounded-lg transition-colors',
                copied
                  ? 'bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
                  : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
              )}
            >
              {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
            </button>
            <button
              type="button"
              onClick={() => setModalOpen(true)}
              title="Expand prompt"
              aria-label="Expand prompt"
              className="inline-flex size-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <Maximize2 className="size-3.5" />
            </button>
          </div>
        </div>

        <div
          className={cn(
            'relative min-w-0',
            spec.body,
            isLongPrompt && !expandedInline && 'max-h-[340px] overflow-hidden',
          )}
        >
          <div className="min-w-0 break-words">
            <ReactMarkdown remarkPlugins={[remarkGfm]} components={PROMPT_PROSE_COMPONENTS}>
              {trimmed}
            </ReactMarkdown>
          </div>
          {isLongPrompt && !expandedInline ? (
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-x-0 bottom-0 h-20"
              style={{
                background: `linear-gradient(to bottom, transparent 0%, ${spec.fadeColor} 88%)`,
              }}
            />
          ) : null}
        </div>

        {isLongPrompt ? (
          <div className="flex items-center justify-between border-t border-[var(--border)]/60 px-4 py-2 text-[11.5px]">
            <button
              type="button"
              onClick={() => setExpandedInline((v) => !v)}
              className="inline-flex cursor-pointer items-center gap-1.5 font-medium text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              {expandedInline ? (
                <>
                  <ChevronUp className="size-3.5" />
                  <span>Collapse prompt</span>
                </>
              ) : (
                <>
                  <ChevronDown className="size-3.5" />
                  <span>Show full prompt</span>
                </>
              )}
            </button>
            <span className="font-mono text-[10.5px] text-[var(--muted)]/80 tabular-nums">
              {words} words
            </span>
          </div>
        ) : null}
      </section>

      {modalOpen && typeof document !== 'undefined'
        ? createPortal(
            <div
              role="dialog"
              aria-modal="true"
              aria-label={title}
              data-slot="prompt-card-modal"
              onClick={() => setModalOpen(false)}
              className="fixed inset-0 z-[120] flex items-center justify-center bg-black/60 p-4 backdrop-blur-[3px] sm:p-6"
            >
              <div
                onClick={(ev) => ev.stopPropagation()}
                className="flex max-h-[86vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface)] shadow-2xl"
              >
                <div className="flex items-center justify-between gap-3 border-b border-[var(--border)]/80 px-5 py-3.5">
                  <div className="min-w-0">
                    <h2 className="truncate text-[14px] font-semibold text-[var(--fg)]">
                      {title}
                    </h2>
                    <div className="mt-0.5 font-mono text-[11px] text-[var(--muted)] tabular-nums">
                      {words} words · {chars} chars
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <div className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/60 p-0.5 text-[11px]">
                      <button
                        type="button"
                        onClick={() => setModalView('formatted')}
                        className={cn(
                          'cursor-pointer rounded-md px-2 py-1 font-medium transition-colors',
                          modalView === 'formatted'
                            ? 'bg-[var(--card)] text-[var(--fg)]'
                            : 'text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        Formatted
                      </button>
                      <button
                        type="button"
                        onClick={() => setModalView('raw')}
                        className={cn(
                          'cursor-pointer rounded-md px-2 py-1 font-medium transition-colors',
                          modalView === 'raw'
                            ? 'bg-[var(--card)] text-[var(--fg)]'
                            : 'text-[var(--muted)] hover:text-[var(--fg)]',
                        )}
                      >
                        Raw
                      </button>
                    </div>
                    <button
                      type="button"
                      onClick={() => void handleCopy()}
                      className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-[12px] font-medium text-[var(--primary-fg,var(--bg))] transition-opacity hover:opacity-90"
                    >
                      {copied ? (
                        <>
                          <Check className="size-3.5" />
                          <span>Copied</span>
                        </>
                      ) : (
                        <>
                          <Copy className="size-3.5" />
                          <span>Copy</span>
                        </>
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={() => setModalOpen(false)}
                      aria-label="Close prompt viewer"
                      className="inline-flex size-8 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                    >
                      <X className="size-4" />
                    </button>
                  </div>
                </div>

                <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">
                  {modalView === 'raw' ? (
                    <pre className="whitespace-pre-wrap break-words font-mono text-[13px] leading-[1.65] text-[var(--fg)]/90">
                      {trimmed}
                    </pre>
                  ) : (
                    <div className="min-w-0 break-words">
                      <ReactMarkdown
                        remarkPlugins={[remarkGfm]}
                        components={PROMPT_PROSE_COMPONENTS}
                      >
                        {trimmed}
                      </ReactMarkdown>
                    </div>
                  )}
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  )
})
