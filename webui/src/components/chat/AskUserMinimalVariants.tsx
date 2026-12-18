import { useEffect, useMemo, useState } from 'react'
import { Check, CornerDownLeft, Info, ListChecks, MessageSquare, Sliders, Sparkles } from 'lucide-react'
import { cn } from '@/lib/utils'
import type { AskUserField, AskUserKind, AskUserResolution, ClarificationRecord } from '@/lib/types'

export type MinimalAskUserVariant =
  | 'minimal_hairline'
  | 'minimal_rail'
  | 'minimal_sheet'
  | 'minimal_pills'
  | 'minimal_terminal'

export const MINIMAL_ASK_USER_VARIANTS: ReadonlySet<string> = new Set<MinimalAskUserVariant>([
  'minimal_hairline',
  'minimal_rail',
  'minimal_sheet',
  'minimal_pills',
  'minimal_terminal',
])

export function isMinimalAskUserVariant(v?: string): v is MinimalAskUserVariant {
  return Boolean(v && MINIMAL_ASK_USER_VARIANTS.has(v))
}

const KIND_META: Readonly<Record<AskUserKind, { label: string; icon: typeof Sliders }>> = {
  option_list: { label: 'Choice', icon: Sliders },
  question_flow: { label: 'Questions', icon: ListChecks },
  recommendation: { label: 'Recommendation', icon: Sparkles },
  data_input: { label: 'Input', icon: Info },
  feedback: { label: 'Feedback', icon: MessageSquare },
}

const DEFAULT_FEEDBACK_OPTIONS: readonly string[] = [
  'Looks great',
  'Needs adjustments',
  'Missing details',
  'Different approach',
]

function isMultiMode(mode?: string): boolean {
  return mode === 'multi' || mode === 'multiple'
}

/**
 * Determines whether a field is truly required and whether an extra badge is needed
 * (prevents contradictory "Notes (optional) required" or redundant "Notes (optional) optional").
 */
export function resolveFieldRequirement(field: AskUserField): {
  required: boolean
  badge: 'required' | 'optional' | null
} {
  const low = field.label.toLowerCase()
  const mentionsOptional = low.includes('(optional)') || low.endsWith(' optional')
  const required = field.required === false || mentionsOptional ? false : true
  if (required) return { required: true, badge: 'required' }
  return { required: false, badge: mentionsOptional ? null : 'optional' }
}

interface VariantSkin {
  outer: string
  header: string
  kicker: string
  question: string
  context: string
  body: string
  optionWrap: string
  optionRow: (selected: boolean) => string
  input: string
  footer: string
  primaryBtn: (enabled: boolean) => string
  secondaryBtn: string
  isTerminal?: boolean
  isPills?: boolean
}

const VARIANT_SKINS: Readonly<Record<MinimalAskUserVariant, VariantSkin>> = {
  minimal_hairline: {
    outer: 'w-full py-1',
    header: 'flex flex-col gap-0.5 pb-2.5',
    kicker: 'flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--muted)]',
    question: 'text-[13.5px] font-medium leading-snug text-[var(--fg)]',
    context: 'text-[12px] leading-relaxed text-[var(--muted)]',
    body: 'flex flex-col gap-2.5',
    optionWrap: 'divide-y divide-[var(--border)]/55',
    optionRow: (selected) =>
      cn(
        'group flex w-full cursor-pointer items-start justify-between gap-3 px-1.5 py-2 text-left transition-colors',
        selected
          ? 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)] text-[var(--fg)]'
          : 'hover:bg-[var(--surface)]/75 text-[var(--fg)]/90',
      ),
    input:
      'w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]/70 px-2.5 py-1.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/75 outline-none transition-colors focus:border-[var(--accent)]',
    footer: 'flex items-center justify-between gap-2 pt-2',
    primaryBtn: (enabled) =>
      cn(
        'inline-flex h-7.5 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-[12px] font-medium transition-colors',
        enabled
          ? 'cursor-pointer bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
          : 'cursor-not-allowed border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]/70',
      ),
    secondaryBtn:
      'inline-flex h-7.5 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-transparent px-2.5 text-[12px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
  },
  minimal_rail: {
    outer: 'w-full border-l-2 border-[var(--accent)]/60 pl-3.5 py-0.5',
    header: 'flex flex-col gap-0.5 pb-2',
    kicker: 'flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--muted)]',
    question: 'text-[13.5px] font-medium leading-snug text-[var(--fg)]',
    context: 'text-[12px] leading-relaxed text-[var(--muted)]',
    body: 'flex flex-col gap-2',
    optionWrap: 'flex flex-col gap-0.5',
    optionRow: (selected) =>
      cn(
        'group flex w-full cursor-pointer items-start justify-between gap-3 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-left transition-colors',
        selected
          ? 'bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))] text-[var(--fg)]'
          : 'hover:bg-[var(--surface)] text-[var(--fg)]/90',
      ),
    input:
      'w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)]/70 px-2.5 py-1.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/75 outline-none transition-colors focus:border-[var(--accent)]',
    footer: 'flex items-center justify-between gap-2 pt-1.5',
    primaryBtn: (enabled) =>
      cn(
        'inline-flex h-7.5 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-[12px] font-medium transition-colors',
        enabled
          ? 'cursor-pointer bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
          : 'cursor-not-allowed border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]/70',
      ),
    secondaryBtn:
      'inline-flex h-7.5 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-transparent px-2.5 text-[12px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  },
  minimal_sheet: {
    outer: 'w-full py-1',
    header: 'flex flex-col gap-0.5 pb-2.5',
    kicker: 'flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--muted)]',
    question: 'text-[13.5px] font-medium leading-snug text-[var(--fg)]',
    context: 'text-[12px] leading-relaxed text-[var(--muted)]',
    body: 'flex flex-col gap-1.5',
    optionWrap: 'divide-y divide-[var(--border)]/55',
    optionRow: (selected) =>
      cn(
        'group flex w-full cursor-pointer items-start justify-between gap-3 rounded-[var(--radius-sm)] px-2.5 py-2 text-left transition-colors',
        selected
          ? 'bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))] text-[var(--fg)]'
          : 'hover:bg-[var(--surface)]/75 text-[var(--fg)]/90',
      ),
    input:
      'w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/75 outline-none transition-colors focus:border-[var(--accent)]',
    footer: 'flex items-center justify-between gap-2 pt-2',
    primaryBtn: (enabled) =>
      cn(
        'inline-flex h-7.5 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-[12px] font-medium transition-colors',
        enabled
          ? 'cursor-pointer bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
          : 'cursor-not-allowed border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]/70',
      ),
    secondaryBtn:
      'inline-flex h-7.5 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[12px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
  },
  minimal_pills: {
    outer: 'w-full py-1',
    header: 'flex flex-col gap-0.5 pb-2',
    kicker: 'flex items-center gap-1.5 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--muted)]',
    question: 'text-[13.5px] font-medium leading-snug text-[var(--fg)]',
    context: 'text-[12px] leading-relaxed text-[var(--muted)]',
    body: 'flex flex-col gap-2',
    optionWrap: 'flex flex-wrap gap-1.5',
    optionRow: (selected) =>
      cn(
        'inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1.5 text-[12px] font-medium transition-colors',
        selected
          ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] text-[var(--fg)]'
          : 'border-[var(--border)] bg-[var(--surface)]/75 text-[var(--fg)]/85 hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
      ),
    input:
      'w-full rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-1.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/75 outline-none transition-colors focus:border-[var(--accent)]',
    footer: 'flex items-center justify-between gap-2 pt-1.5',
    primaryBtn: (enabled) =>
      cn(
        'inline-flex h-7.5 items-center gap-1.5 rounded-full px-3.5 text-[12px] font-medium transition-colors',
        enabled
          ? 'cursor-pointer bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
          : 'cursor-not-allowed border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]/70',
      ),
    secondaryBtn:
      'inline-flex h-7.5 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-transparent px-3 text-[12px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
    isPills: true,
  },
  minimal_terminal: {
    outer: 'w-full py-1 font-mono',
    header: 'flex flex-col gap-1 pb-2',
    kicker: 'flex items-center gap-1.5 text-[10px] uppercase tracking-[0.1em] text-[var(--muted)]',
    question: 'text-[12.5px] font-medium leading-snug text-[var(--fg)]',
    context: 'text-[11.5px] leading-relaxed text-[var(--muted)]',
    body: 'flex flex-col gap-2',
    optionWrap: 'flex flex-col gap-0.5',
    optionRow: (selected) =>
      cn(
        'group flex w-full cursor-pointer items-start justify-between gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12px] transition-colors',
        selected
          ? 'bg-[color-mix(in_srgb,var(--accent)_11%,var(--surface))] text-[var(--fg)]'
          : 'text-[var(--fg)]/80 hover:bg-[var(--surface)]/80 hover:text-[var(--fg)]',
      ),
    input:
      'w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)]/60 px-2.5 py-1.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/70 outline-none transition-colors focus:border-[var(--accent)]',
    footer: 'flex items-center justify-between gap-2 pt-2',
    primaryBtn: (enabled) =>
      cn(
        'inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] px-2.5 font-mono text-[11.5px] font-medium transition-colors',
        enabled
          ? 'cursor-pointer bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90'
          : 'cursor-not-allowed border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]/65',
      ),
    secondaryBtn:
      'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-transparent px-2.5 font-mono text-[11.5px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]',
    isTerminal: true,
  },
}

function MinimalChoiceSurface({
  variant,
  kicker,
  stepBadge,
  question,
  context,
  options,
  multi,
  allowCustom,
  confirmLabel,
  onSubmit,
}: {
  variant: MinimalAskUserVariant
  kicker: string
  stepBadge?: string
  question: string
  context?: string
  options: ReadonlyArray<{ id: string; label: string; description?: string; recommended?: boolean }>
  multi: boolean
  allowCustom: boolean
  confirmLabel: string
  onSubmit: (ids: string[], customNote?: string) => void | Promise<void>
}) {
  const skin = VARIANT_SKINS[variant]
  const defaultSelected = useMemo(() => {
    const rec = options.find((o) => o.recommended)
    return rec ? [rec.id] : options[0] ? [options[0].id] : []
  }, [options])
  const [selected, setSelected] = useState<string[]>(defaultSelected)
  const [custom, setCustom] = useState('')
  const [submitting, setSubmitting] = useState(false)

  useEffect(() => {
    setSelected(defaultSelected)
  }, [defaultSelected])

  const toggle = (id: string) => {
    if (multi) {
      setSelected((cur) => (cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]))
    } else {
      setSelected([id])
    }
  }

  const canSubmit = selected.length > 0 || (allowCustom && custom.trim().length > 0)
  const activeOption = options.find((o) => o.id === selected[selected.length - 1])

  const handleConfirm = async () => {
    if (!canSubmit || submitting) return
    setSubmitting(true)
    try {
      await onSubmit(selected, custom.trim() || undefined)
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div data-slot="ask-user-card" data-variant={variant} data-kind="option_list" className={skin.outer}>
      <div className={skin.header}>
        <div className="flex items-center justify-between gap-2">
          <span className={skin.kicker}>
            {skin.isTerminal ? (
              <span className="text-[var(--accent)]">?</span>
            ) : (
              <Sliders className="size-3 text-[var(--accent)]" />
            )}
            <span>{kicker}</span>
          </span>
          {stepBadge ? (
            <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">{stepBadge}</span>
          ) : null}
        </div>
        <p className={skin.question}>{question}</p>
        {context ? <p className={skin.context}>{context}</p> : null}
      </div>

      <div className={skin.body}>
        <div className={skin.optionWrap}>
          {options.map((opt, idx) => {
            const isSelected = selected.includes(opt.id)
            if (skin.isPills) {
              return (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => toggle(opt.id)}
                  className={skin.optionRow(isSelected)}
                >
                  {isSelected ? <Check className="size-3 text-[var(--accent)]" /> : null}
                  <span>{opt.label}</span>
                  {opt.recommended ? (
                    <span className="font-mono text-[9.5px] uppercase tracking-wider text-[var(--accent)]">
                      rec
                    </span>
                  ) : null}
                </button>
              )
            }
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => toggle(opt.id)}
                className={skin.optionRow(isSelected)}
              >
                <span className="flex min-w-0 items-start gap-2.5">
                  {skin.isTerminal ? (
                    <span
                      className={cn(
                        'shrink-0 select-none',
                        isSelected ? 'text-[var(--accent)]' : 'text-[var(--muted)]/60',
                      )}
                    >
                      {isSelected ? (multi ? '[x]' : '>') : multi ? '[ ]' : ' '}
                    </span>
                  ) : (
                    <span
                      className={cn(
                        'mt-0.5 flex size-3.5 shrink-0 items-center justify-center border transition-colors',
                        multi ? 'rounded-[3px]' : 'rounded-full',
                        isSelected
                          ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                          : 'border-[var(--border-strong)] bg-transparent',
                      )}
                    >
                      {isSelected ? (
                        multi ? (
                          <Check className="size-2.5" strokeWidth={3} />
                        ) : (
                          <span className="size-1.5 rounded-full bg-[var(--primary-fg)]" />
                        )
                      ) : null}
                    </span>
                  )}
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="flex flex-wrap items-baseline gap-1.5">
                      <span
                        className={cn(
                          'text-[12.5px] leading-snug',
                          isSelected ? 'font-medium text-[var(--fg)]' : 'text-[var(--fg)]/90',
                        )}
                      >
                        {opt.label}
                      </span>
                      {opt.recommended ? (
                        <span className="font-mono text-[10px] text-[var(--accent)]">
                          recommended
                        </span>
                      ) : null}
                    </span>
                    {opt.description ? (
                      <span className="text-[11.5px] leading-snug text-[var(--muted)]">
                        {opt.description}
                      </span>
                    ) : null}
                  </span>
                </span>
                <span className="shrink-0 pt-0.5 font-mono text-[10px] tabular-nums text-[var(--muted)]/55">
                  {idx + 1}
                </span>
              </button>
            )
          })}
        </div>

        {skin.isPills && activeOption?.description ? (
          <p className="text-[11.5px] text-[var(--muted)]">{activeOption.description}</p>
        ) : null}

        {allowCustom ? (
          <div>
            <input
              value={custom}
              onChange={(e) => setCustom(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && canSubmit) {
                  e.preventDefault()
                  void handleConfirm()
                }
              }}
              placeholder={skin.isTerminal ? '$ optional note…' : 'Optional note or custom answer…'}
              className={skin.input}
            />
          </div>
        ) : null}
      </div>

      <div className={skin.footer}>
        <span className="font-mono text-[10.5px] text-[var(--muted)]/70">
          {multi ? `${selected.length} selected` : 'Select one'}
        </span>
        <button
          type="button"
          disabled={!canSubmit || submitting}
          onClick={() => void handleConfirm()}
          className={skin.primaryBtn(canSubmit && !submitting)}
        >
          <span>{submitting ? 'Sending…' : confirmLabel}</span>
          <CornerDownLeft className="size-3 opacity-80" />
        </button>
      </div>
    </div>
  )
}

function MinimalDataInputSurface({
  variant,
  item,
  onResolve,
}: {
  variant: MinimalAskUserVariant
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const skin = VARIANT_SKINS[variant]
  const fields = item.fields || []
  const [values, setValues] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {}
    for (const f of fields) init[f.id] = f.default_value || ''
    return init
  })
  const [freeform, setFreeform] = useState('')
  const [submitting, setSubmitting] = useState(false)

  const missingRequired = fields.some((f) => {
    const { required } = resolveFieldRequirement(f)
    return required && !(values[f.id] || '').trim()
  })
  const canSubmit = fields.length > 0 ? !missingRequired : freeform.trim().length > 0

  const handleSubmit = async () => {
    if (!canSubmit || submitting) return
    setSubmitting(true)
    try {
      const cleanValues: Record<string, string> = {}
      for (const f of fields) {
        const v = (values[f.id] || '').trim()
        if (v) cleanValues[f.id] = v
      }
      await onResolve(item.id, {
        selected_option_id: 'data_submitted',
        field_values: cleanValues,
        custom_answer: freeform.trim() || null,
      })
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div data-slot="ask-user-card" data-variant={variant} data-kind="data_input" className={skin.outer}>
      <div className={skin.header}>
        <span className={skin.kicker}>
          {skin.isTerminal ? (
            <span className="text-[var(--accent)]">$</span>
          ) : (
            <Info className="size-3 text-[var(--accent)]" />
          )}
          <span>{item.title || KIND_META.data_input.label}</span>
        </span>
        <p className={skin.question}>{item.question}</p>
        {item.context ? <p className={skin.context}>{item.context}</p> : null}
      </div>

      <div className={skin.body}>
        {fields.length > 0 ? (
          <div className="flex flex-col gap-2.5">
            {fields.map((f) => {
              const { badge } = resolveFieldRequirement(f)
              return (
                <label key={f.id} className="flex flex-col gap-1">
                  <span className="flex items-baseline justify-between gap-2 text-[12px]">
                    <span className="font-medium text-[var(--fg)]/90">
                      {skin.isTerminal ? `${f.label}:` : f.label}
                    </span>
                    {badge === 'required' ? (
                      <span className="font-mono text-[10px] text-[var(--accent)]">required</span>
                    ) : badge === 'optional' ? (
                      <span className="font-mono text-[10px] text-[var(--muted)]/75">optional</span>
                    ) : null}
                  </span>
                  {f.description ? (
                    <span className="text-[11px] text-[var(--muted)]">{f.description}</span>
                  ) : null}
                  {f.multiline ? (
                    <textarea
                      rows={3}
                      value={values[f.id] || ''}
                      placeholder={f.placeholder || ''}
                      onChange={(e) => setValues((prev) => ({ ...prev, [f.id]: e.target.value }))}
                      className={cn(skin.input, 'resize-y rounded-[var(--radius-sm)] py-2')}
                    />
                  ) : (
                    <input
                      type={f.secret ? 'password' : 'text'}
                      value={values[f.id] || ''}
                      placeholder={f.placeholder || ''}
                      onChange={(e) => setValues((prev) => ({ ...prev, [f.id]: e.target.value }))}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' && canSubmit) {
                          e.preventDefault()
                          void handleSubmit()
                        }
                      }}
                      className={skin.input}
                    />
                  )}
                </label>
              )
            })}
          </div>
        ) : (
          <textarea
            rows={3}
            value={freeform}
            onChange={(e) => setFreeform(e.target.value)}
            placeholder="Type the requested information…"
            className={cn(skin.input, 'resize-y rounded-[var(--radius-sm)] py-2')}
          />
        )}
      </div>

      <div className={skin.footer}>
        <span className="font-mono text-[10.5px] text-[var(--muted)]/70">
          {missingRequired ? 'Fill required fields' : 'Ready to submit'}
        </span>
        <button
          type="button"
          disabled={!canSubmit || submitting}
          onClick={() => void handleSubmit()}
          className={skin.primaryBtn(canSubmit && !submitting)}
        >
          <span>{submitting ? 'Submitting…' : 'Submit'}</span>
          <CornerDownLeft className="size-3 opacity-80" />
        </button>
      </div>
    </div>
  )
}

function MinimalRecommendationSurface({
  variant,
  item,
  onResolve,
}: {
  variant: MinimalAskUserVariant
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const skin = VARIANT_SKINS[variant]
  const [showAlternatives, setShowAlternatives] = useState(false)
  const rec = item.recommendation
  const primaryAcceptId =
    item.options.find((o) => o.recommended)?.id || item.options[0]?.id || 'accept'
  const hasAlternatives = item.options.length > 1 || Boolean(item.allow_custom)

  if (showAlternatives) {
    return (
      <MinimalChoiceSurface
        variant={variant}
        kicker={item.title || 'Alternatives'}
        question={item.question}
        context={rec?.summary || item.context}
        options={item.options}
        multi={false}
        allowCustom={true}
        confirmLabel="Confirm"
        onSubmit={(ids, customNote) =>
          onResolve(item.id, {
            selected_option_id: ids[0] || (customNote ? 'custom' : ''),
            selected_option_ids: ids,
            custom_answer: customNote || null,
          })
        }
      />
    )
  }

  return (
    <div data-slot="ask-user-card" data-variant={variant} data-kind="recommendation" className={skin.outer}>
      <div className={skin.header}>
        <div className="flex items-center justify-between gap-2">
          <span className={skin.kicker}>
            <Sparkles className="size-3 text-[var(--accent)]" />
            <span>{rec?.confidence || 'Recommendation'}</span>
          </span>
        </div>
        <p className={skin.question}>{rec?.title || item.title || item.question}</p>
        {rec?.summary || item.context ? (
          <p className={skin.context}>{rec?.summary || item.context}</p>
        ) : null}
      </div>

      {rec?.rationale || (rec?.pros && rec.pros.length > 0) || (rec?.cons && rec.cons.length > 0) ? (
        <div className="flex flex-col gap-2 py-1">
          {rec?.rationale ? (
            <p className="text-[12px] leading-relaxed text-[var(--fg)]/85">{rec.rationale}</p>
          ) : null}
          {(rec?.pros && rec.pros.length > 0) || (rec?.cons && rec.cons.length > 0) ? (
            <div className="grid gap-2.5 sm:grid-cols-2">
              {rec?.pros && rec.pros.length > 0 ? (
                <div className="flex flex-col gap-1 border-l border-[var(--accent)]/50 pl-2.5">
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--accent)]">
                    Pros
                  </span>
                  {rec.pros.map((p) => (
                    <span key={p} className="text-[11.5px] text-[var(--fg)]/85">
                      + {p}
                    </span>
                  ))}
                </div>
              ) : null}
              {rec?.cons && rec.cons.length > 0 ? (
                <div className="flex flex-col gap-1 border-l border-[var(--border-strong)] pl-2.5">
                  <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                    Tradeoffs
                  </span>
                  {rec.cons.map((c) => (
                    <span key={c} className="text-[11.5px] text-[var(--muted)]">
                      - {c}
                    </span>
                  ))}
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}

      <div className={skin.footer}>
        {hasAlternatives ? (
          <button
            type="button"
            onClick={() => setShowAlternatives(true)}
            className={skin.secondaryBtn}
          >
            {rec?.alternatives_label || 'Alternatives'}
          </button>
        ) : (
          <span />
        )}
        <button
          type="button"
          onClick={() =>
            void onResolve(item.id, {
              selected_option_id: primaryAcceptId,
              selected_option_ids: [primaryAcceptId],
            })
          }
          className={skin.primaryBtn(true)}
        >
          <Check className="size-3" />
          <span>{rec?.accept_label || 'Accept'}</span>
        </button>
      </div>
    </div>
  )
}

function MinimalFeedbackSurface({
  variant,
  item,
  onResolve,
}: {
  variant: MinimalAskUserVariant
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const skin = VARIANT_SKINS[variant]
  const reasons = useMemo(
    () => (item.options.length > 0 ? item.options.map((o) => o.label) : DEFAULT_FEEDBACK_OPTIONS),
    [item.options],
  )
  const [selected, setSelected] = useState<string[]>([])
  const [note, setNote] = useState('')

  const toggleReason = (reason: string) => {
    setSelected((cur) =>
      cur.includes(reason) ? cur.filter((r) => r !== reason) : [...cur, reason],
    )
  }

  const canSubmit = selected.length > 0 || note.trim().length > 0

  return (
    <div data-slot="ask-user-card" data-variant={variant} data-kind="feedback" className={skin.outer}>
      <div className={skin.header}>
        <span className={skin.kicker}>
          <MessageSquare className="size-3 text-[var(--accent)]" />
          <span>{item.title || KIND_META.feedback.label}</span>
        </span>
        <p className={skin.question}>{item.question}</p>
        {item.context ? <p className={skin.context}>{item.context}</p> : null}
      </div>

      <div className="flex flex-col gap-2.5">
        <div className="flex flex-wrap gap-1.5">
          {reasons.map((r) => {
            const active = selected.includes(r)
            return (
              <button
                key={r}
                type="button"
                onClick={() => toggleReason(r)}
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11.5px] transition-colors',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] font-medium text-[var(--fg)]'
                    : 'border-[var(--border)] bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
                )}
              >
                {active ? <Check className="size-3 text-[var(--accent)]" /> : null}
                <span>{r}</span>
              </button>
            )
          })}
        </div>
        <input
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder="Add details or requested adjustments…"
          className={skin.input}
        />
      </div>

      <div className={skin.footer}>
        <span className="font-mono text-[10.5px] text-[var(--muted)]/70">Feedback</span>
        <button
          type="button"
          disabled={!canSubmit}
          onClick={() => {
            const chosenIds = item.options
              .filter((o) => selected.includes(o.label))
              .map((o) => o.id)
            void onResolve(item.id, {
              selected_option_id: chosenIds[0] || selected[0] || 'accept',
              selected_option_ids: chosenIds.length > 0 ? chosenIds : selected,
              custom_answer: note.trim() || null,
              rating: selected[0] || null,
            })
          }}
          className={skin.primaryBtn(canSubmit)}
        >
          <span>Send feedback</span>
        </button>
      </div>
    </div>
  )
}

export function MinimalAskUserCard({
  variant,
  item,
  onResolve,
}: {
  variant: MinimalAskUserVariant
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const kind: AskUserKind = item.kind || 'option_list'
  const [stepIdx, setStepIdx] = useState(0)
  const [stepAnswers, setStepAnswers] = useState<Record<string, string[]>>({})

  if (kind === 'data_input') {
    return <MinimalDataInputSurface variant={variant} item={item} onResolve={onResolve} />
  }
  if (kind === 'recommendation') {
    return <MinimalRecommendationSurface variant={variant} item={item} onResolve={onResolve} />
  }
  if (kind === 'feedback') {
    return <MinimalFeedbackSurface variant={variant} item={item} onResolve={onResolve} />
  }
  if (kind === 'question_flow' && item.steps && item.steps.length > 0) {
    const step = item.steps[stepIdx] || item.steps[0]
    const isLast = stepIdx + 1 >= item.steps.length
    return (
      <MinimalChoiceSurface
        key={step.id}
        variant={variant}
        kicker={item.title || KIND_META.question_flow.label}
        stepBadge={`${stepIdx + 1} / ${item.steps.length}`}
        question={step.question}
        context={step.description}
        options={step.options}
        multi={isMultiMode(step.selection_mode)}
        allowCustom={Boolean(item.allow_custom)}
        confirmLabel={isLast ? 'Submit' : 'Next'}
        onSubmit={(ids, customNote) => {
          const val = ids.length > 0 ? ids : customNote ? [customNote] : []
          const nextAnswers = { ...stepAnswers, [step.id]: val }
          if (!isLast) {
            setStepAnswers(nextAnswers)
            setStepIdx((i) => i + 1)
            return
          }
          return onResolve(item.id, {
            selected_option_id: 'flow_completed',
            step_answers: nextAnswers,
            custom_answer: customNote || null,
          })
        }}
      />
    )
  }

  return (
    <MinimalChoiceSurface
      variant={variant}
      kicker={item.title || KIND_META.option_list.label}
      question={item.question}
      context={item.context}
      options={item.options}
      multi={isMultiMode(item.selection_mode)}
      allowCustom={Boolean(item.allow_custom)}
      confirmLabel="Confirm"
      onSubmit={(ids, customNote) =>
        onResolve(item.id, {
          selected_option_id: ids[0] || (customNote ? 'custom' : ''),
          selected_option_ids: ids,
          custom_answer: customNote || null,
        })
      }
    />
  )
}
