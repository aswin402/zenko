'use client'

import { memo, useMemo, useState, type ReactNode } from 'react'
import {
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  Circle,
  CornerDownLeft,
  Sparkles,
  Terminal,
} from 'lucide-react'
import { resolveFieldRequirement } from '@/components/chat/AskUserMinimalVariants'
import {
  DrawerChoicePill,
  DrawerMetaChip,
  DrawerPillButton,
} from '@/components/chat/composer-drawer/primitives'
import {
  resolveClarificationDrawerVariant,
  type ClarificationDrawerVariant,
} from '@/components/chat/composer-drawer/registry'
import type {
  AskUserKind,
  AskUserResolution,
  ClarificationOption,
  ClarificationRecord,
  ComponentSlots,
} from '@/lib/types'
import { cn } from '@/lib/utils'

const DEFAULT_FEEDBACK_OPTIONS: readonly string[] = [
  'Looks great',
  'Needs adjustments',
  'Missing details',
  'Different approach',
]

function isMultiMode(mode?: string): boolean {
  return mode === 'multi' || mode === 'multiple'
}

interface ChoiceRenderProps {
  question: string
  context?: string
  options: readonly ClarificationOption[]
  multi: boolean
  allowCustom: boolean
  selected: readonly string[]
  custom: string
  busy: boolean
  confirmLabel: string
  stepMeta?: { current: number; total: number }
  onToggle: (optId: string) => void
  onCustomChange: (v: string) => void
  onBack?: () => void
  onSubmit: () => void
}

function CustomInputRow({
  value,
  placeholder,
  mono,
  canSubmit,
  onChange,
  onEnter,
}: {
  value: string
  placeholder?: string
  mono?: boolean
  canSubmit: boolean
  onChange: (v: string) => void
  onEnter: () => void
}) {
  return (
    <div className="flex items-center gap-2 border-b border-[var(--border)]/65 pb-1 focus-within:border-[var(--accent)]">
      {mono ? <span className="font-mono text-[11px] text-[var(--accent)]">›</span> : null}
      <input
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey && canSubmit) {
            e.preventDefault()
            onEnter()
          }
        }}
        placeholder={placeholder || 'Or type a custom answer…'}
        className={cn(
          'w-full bg-transparent text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/70 outline-none',
          mono && 'font-mono text-[11.5px]',
        )}
      />
    </div>
  )
}

function MinimalHairlineChoiceBody({
  question,
  context,
  options,
  selected,
  custom,
  allowCustom,
  busy,
  confirmLabel,
  onToggle,
  onCustomChange,
  onBack,
  onSubmit,
  divided = true,
}: ChoiceRenderProps & { divided?: boolean }) {
  const canSubmit = selected.length > 0 || custom.trim().length > 0
  return (
    <div className="flex flex-col gap-2">
      <div>
        <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{question}</p>
        {context ? <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{context}</p> : null}
      </div>

      <div className={cn(divided ? 'divide-y divide-[var(--border)]/40' : 'flex flex-col gap-0.5')}>
        {options.map((opt) => {
          const active = selected.includes(opt.id)
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => onToggle(opt.id)}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2.5 py-1.5 text-left transition-colors',
                !divided && '-mx-1.5 rounded-[var(--radius-sm)] px-1.5',
                active
                  ? cn(
                      'text-[var(--fg)]',
                      !divided && 'bg-[color-mix(in_srgb,var(--accent)_8%,transparent)]',
                    )
                  : cn(
                      'text-[var(--fg)]/85 hover:text-[var(--fg)]',
                      !divided && 'hover:bg-[var(--surface)]/65',
                    ),
              )}
            >
              <span className="flex min-w-0 flex-1 items-center gap-2">
                {active ? (
                  <CheckCircle2 className="size-3.5 shrink-0 text-[var(--accent)]" />
                ) : (
                  <Circle className="size-3.5 shrink-0 text-[var(--muted)]/55" />
                )}
                <span className={cn('truncate text-[12px]', active && 'font-medium')}>{opt.label}</span>
                {opt.recommended ? (
                  <Sparkles className="size-3 shrink-0 text-[var(--accent)]" />
                ) : null}
              </span>
              {opt.description ? (
                <span className="hidden max-w-[44%] truncate text-[11px] text-[var(--muted)] sm:inline">
                  {opt.description}
                </span>
              ) : null}
            </button>
          )
        })}
      </div>

      {allowCustom ? (
        <CustomInputRow
          value={custom}
          canSubmit={canSubmit}
          onChange={onCustomChange}
          onEnter={onSubmit}
        />
      ) : null}

      <div className="flex items-center justify-end gap-1.5 pt-0.5">
        {onBack ? (
          <DrawerPillButton tone="ghost" disabled={busy} onClick={onBack}>
            <ArrowLeft className="size-3" />
            <span>Back</span>
          </DrawerPillButton>
        ) : null}
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={onSubmit}>
          <Check className="size-3" />
          <span>{busy ? 'Sending…' : confirmLabel}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function MinimalCleanChoiceBody(props: ChoiceRenderProps) {
  return <MinimalHairlineChoiceBody {...props} divided={false} />
}

function MinimalRailChoiceBody(props: ChoiceRenderProps) {
  return (
    <div className="border-l-2 border-[color-mix(in_srgb,var(--accent)_70%,transparent)] pl-3">
      <MinimalHairlineChoiceBody {...props} divided={false} />
    </div>
  )
}

function MinimalPillsChoiceBody({
  question,
  context,
  options,
  selected,
  custom,
  allowCustom,
  busy,
  confirmLabel,
  onToggle,
  onCustomChange,
  onBack,
  onSubmit,
}: ChoiceRenderProps) {
  const canSubmit = selected.length > 0 || custom.trim().length > 0
  return (
    <div className="flex flex-col gap-2">
      <div>
        <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{question}</p>
        {context ? <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{context}</p> : null}
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        {options.map((opt) => {
          const active = selected.includes(opt.id)
          return (
            <DrawerChoicePill key={opt.id} selected={active} onClick={() => onToggle(opt.id)}>
              {active ? (
                <Check className="size-3 text-[var(--accent)]" />
              ) : opt.recommended ? (
                <Sparkles className="size-3 text-[var(--accent)]" />
              ) : null}
              <span>{opt.label}</span>
            </DrawerChoicePill>
          )
        })}
      </div>

      <div className="flex items-center gap-2 pt-0.5">
        {allowCustom ? (
          <div className="min-w-0 flex-1">
            <CustomInputRow
              value={custom}
              placeholder="Add note or custom answer…"
              canSubmit={canSubmit}
              onChange={onCustomChange}
              onEnter={onSubmit}
            />
          </div>
        ) : (
          <span className="flex-1" />
        )}
        {onBack ? (
          <DrawerPillButton tone="ghost" disabled={busy} onClick={onBack}>
            <ArrowLeft className="size-3" />
            <span>Back</span>
          </DrawerPillButton>
        ) : null}
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={onSubmit}>
          <Check className="size-3" />
          <span>{busy ? 'Sending…' : confirmLabel}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function MinimalTerminalChoiceBody({
  question,
  options,
  selected,
  custom,
  allowCustom,
  busy,
  confirmLabel,
  onToggle,
  onCustomChange,
  onBack,
  onSubmit,
}: ChoiceRenderProps) {
  const canSubmit = selected.length > 0 || custom.trim().length > 0
  return (
    <div className="flex flex-col gap-2 font-mono text-[11.5px]">
      <div className="flex items-center gap-1.5 text-[var(--fg)]">
        <Terminal className="size-3 shrink-0 text-[var(--accent)]" />
        <span className="truncate font-medium">{question}</span>
      </div>

      <div className="flex flex-col gap-0.5 pl-1">
        {options.map((opt, idx) => {
          const active = selected.includes(opt.id)
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => onToggle(opt.id)}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2 py-1 text-left transition-colors',
                active ? 'text-[var(--accent)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              <span className="flex min-w-0 items-center gap-2">
                <span className="shrink-0">[{idx + 1}]</span>
                <span className="truncate">{opt.label}</span>
              </span>
              {active ? <Check className="size-3 shrink-0" /> : null}
            </button>
          )
        })}
      </div>

      <div className="flex items-center gap-2 pt-0.5">
        {allowCustom ? (
          <div className="min-w-0 flex-1">
            <CustomInputRow
              value={custom}
              mono
              placeholder="custom…"
              canSubmit={canSubmit}
              onChange={onCustomChange}
              onEnter={onSubmit}
            />
          </div>
        ) : (
          <span className="flex-1" />
        )}
        {onBack ? (
          <DrawerPillButton tone="ghost" compact disabled={busy} onClick={onBack}>
            <ArrowLeft className="size-3" />
            <span>back</span>
          </DrawerPillButton>
        ) : null}
        <DrawerPillButton tone="primary" compact disabled={!canSubmit || busy} onClick={onSubmit}>
          <CornerDownLeft className="size-3" />
          <span>{busy ? 'sending…' : confirmLabel.toLowerCase()}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerOptionListChoiceBody({
  question,
  context,
  options,
  multi,
  selected,
  custom,
  allowCustom,
  busy,
  confirmLabel,
  onToggle,
  onCustomChange,
  onBack,
  onSubmit,
  divided = true,
}: ChoiceRenderProps & { divided?: boolean }) {
  const canSubmit = selected.length > 0 || custom.trim().length > 0
  return (
    <div className="flex flex-col gap-2">
      <div>
        <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{question}</p>
        {context ? <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{context}</p> : null}
      </div>

      <div className={cn(divided ? 'divide-y divide-[var(--border)]/40' : 'flex flex-col gap-1')}>
        {options.map((opt) => {
          const active = selected.includes(opt.id)
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => onToggle(opt.id)}
              className={cn(
                'flex w-full cursor-pointer items-start gap-2.5 rounded-[var(--radius-sm)] px-1.5 py-1.5 text-left transition-colors',
                active
                  ? 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]'
                  : 'hover:bg-[var(--surface)]/65',
              )}
            >
              <span
                className={cn(
                  'mt-0.5 grid size-3.5 shrink-0 place-items-center border transition-colors',
                  multi ? 'rounded-[3px]' : 'rounded-full',
                  active
                    ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'border-[var(--border-strong)] bg-transparent',
                )}
              >
                {active ? <Check className="size-2.5 stroke-[2.5]" /> : null}
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg)]">
                  <span>{opt.label}</span>
                  {opt.recommended ? (
                    <DrawerMetaChip accent>
                      <Sparkles className="size-2.5" />
                      <span>rec</span>
                    </DrawerMetaChip>
                  ) : null}
                </span>
                {opt.description ? (
                  <span className="mt-0.5 block text-[11px] leading-snug text-[var(--muted)]">
                    {opt.description}
                  </span>
                ) : null}
              </span>
            </button>
          )
        })}
      </div>

      {allowCustom ? (
        <CustomInputRow
          value={custom}
          canSubmit={canSubmit}
          onChange={onCustomChange}
          onEnter={onSubmit}
        />
      ) : null}

      <div className="flex items-center justify-end gap-1.5 pt-0.5">
        {onBack ? (
          <DrawerPillButton tone="ghost" disabled={busy} onClick={onBack}>
            <ArrowLeft className="size-3" />
            <span>Back</span>
          </DrawerPillButton>
        ) : null}
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={onSubmit}>
          <Check className="size-3" />
          <span>{busy ? 'Sending…' : confirmLabel}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerWizardChoiceBody(props: ChoiceRenderProps) {
  const { stepMeta, confirmLabel, busy, selected, custom, onBack, onSubmit } = props
  const canSubmit = selected.length > 0 || custom.trim().length > 0
  const isNext = confirmLabel === 'Next'

  return (
    <div className="flex flex-col gap-2">
      {stepMeta ? (
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1">
            {Array.from({ length: stepMeta.total }, (_, idx) => (
              <span
                key={idx}
                className={cn(
                  'h-1 rounded-full transition-all',
                  idx === stepMeta.current
                    ? 'w-5 bg-[var(--accent)]'
                    : idx < stepMeta.current
                      ? 'w-2 bg-[color-mix(in_srgb,var(--accent)_55%,transparent)]'
                      : 'w-2 bg-[var(--border-strong)]',
                )}
              />
            ))}
          </div>
          <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {stepMeta.current + 1} / {stepMeta.total}
          </span>
        </div>
      ) : null}

      <div className="flex flex-col gap-1.5">
        <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{props.question}</p>
        <div className="flex flex-wrap items-center gap-1.5">
          {props.options.map((opt, idx) => {
            const active = selected.includes(opt.id)
            return (
              <DrawerChoicePill key={opt.id} selected={active} onClick={() => props.onToggle(opt.id)}>
                <span className="font-mono text-[10px] text-[var(--muted)]">{idx + 1}</span>
                <span>{opt.label}</span>
                {active ? <Check className="size-3 text-[var(--accent)]" /> : null}
              </DrawerChoicePill>
            )
          })}
        </div>
        {props.allowCustom ? (
          <CustomInputRow
            value={custom}
            canSubmit={canSubmit}
            onChange={props.onCustomChange}
            onEnter={onSubmit}
          />
        ) : null}
      </div>

      <div className="flex items-center justify-between gap-2 pt-0.5">
        <div>
          {onBack ? (
            <DrawerPillButton tone="ghost" disabled={busy} onClick={onBack}>
              <ArrowLeft className="size-3" />
              <span>Back</span>
            </DrawerPillButton>
          ) : null}
        </div>
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={onSubmit}>
          <span>{busy ? 'Sending…' : confirmLabel}</span>
          {isNext ? <ArrowRight className="size-3" /> : <Check className="size-3" />}
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerOptionCleanChoiceBody(props: ChoiceRenderProps) {
  return <DrawerOptionListChoiceBody {...props} divided={false} />
}

const CHOICE_VARIANT_RENDERERS: Readonly<
  Record<ClarificationDrawerVariant, (props: ChoiceRenderProps) => ReactNode>
> = {
  minimal_clean: MinimalCleanChoiceBody,
  minimal_hairline: MinimalHairlineChoiceBody,
  minimal_rail: MinimalRailChoiceBody,
  minimal_pills: MinimalPillsChoiceBody,
  minimal_terminal: MinimalTerminalChoiceBody,
  drawer_option_clean: DrawerOptionCleanChoiceBody,
  drawer_option_list: DrawerOptionListChoiceBody,
  drawer_wizard_step: DrawerWizardChoiceBody,
}

function DrawerFeedbackKindBody({
  item,
  onResolve,
}: {
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const reasons = useMemo(
    () => (item.options.length > 0 ? item.options.map((o) => o.label) : DEFAULT_FEEDBACK_OPTIONS),
    [item.options],
  )
  const [selected, setSelected] = useState<string[]>([])
  const [note, setNote] = useState('')
  const [busy, setBusy] = useState(false)

  const toggle = (r: string) =>
    setSelected((cur) => (cur.includes(r) ? cur.filter((x) => x !== r) : [...cur, r]))

  const canSubmit = selected.length > 0 || note.trim().length > 0

  const handleSubmit = async () => {
    if (!canSubmit || busy) return
    setBusy(true)
    try {
      const chosenIds = item.options.filter((o) => selected.includes(o.label)).map((o) => o.id)
      await onResolve(item.id, {
        selected_option_id: chosenIds[0] || selected[0] || 'accept',
        selected_option_ids: chosenIds.length > 0 ? chosenIds : selected,
        custom_answer: note.trim() || null,
        rating: selected[0] || null,
      })
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{item.question}</p>
      <div className="flex flex-wrap gap-1.5">
        {reasons.map((r) => {
          const active = selected.includes(r)
          return (
            <DrawerChoicePill key={r} selected={active} onClick={() => toggle(r)}>
              {active ? <Check className="size-3 text-[var(--accent)]" /> : null}
              <span>{r}</span>
            </DrawerChoicePill>
          )
        })}
      </div>
      <div className="flex items-center gap-2 pt-0.5">
        <div className="min-w-0 flex-1">
          <CustomInputRow
            value={note}
            placeholder="Add details…"
            canSubmit={canSubmit}
            onChange={setNote}
            onEnter={() => void handleSubmit()}
          />
        </div>
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={() => void handleSubmit()}>
          <Check className="size-3" />
          <span>{busy ? 'Sending…' : 'Send'}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerDataInputKindBody({
  item,
  onResolve,
}: {
  item: ClarificationRecord
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const fields = item.fields ?? []
  const [values, setValues] = useState<Record<string, string>>(() => {
    const init: Record<string, string> = {}
    for (const f of fields) {
      if (f.default_value) init[f.id] = f.default_value
    }
    return init
  })
  const [freeform, setFreeform] = useState('')
  const [busy, setBusy] = useState(false)

  const missingRequired = fields.some(
    (f) => resolveFieldRequirement(f).required && !(values[f.id] || '').trim(),
  )
  const canSubmit = fields.length > 0 ? !missingRequired : freeform.trim().length > 0

  const handleSubmit = async () => {
    if (!canSubmit || busy) return
    setBusy(true)
    try {
      await onResolve(item.id, {
        selected_option_id: 'data_submitted',
        field_values: fields.length > 0 ? values : undefined,
        custom_answer: fields.length === 0 ? freeform.trim() : null,
      })
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">{item.question}</p>
      {fields.length > 0 ? (
        <div className="grid gap-2 sm:grid-cols-2">
          {fields.map((f) => {
            const req = resolveFieldRequirement(f)
            return (
              <label key={f.id} className="flex flex-col gap-1">
                <span className="flex items-center gap-1.5 text-[11px] text-[var(--muted)]">
                  <span className="font-medium text-[var(--fg)]/90">{f.label}</span>
                  {req.badge ? (
                    <span className="font-mono text-[9.5px] text-[var(--muted)]/75">
                      {req.badge}
                    </span>
                  ) : null}
                </span>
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
                  className="w-full border-b border-[var(--border)] bg-transparent pb-1 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 outline-none focus:border-[var(--accent)]"
                />
              </label>
            )
          })}
        </div>
      ) : (
        <CustomInputRow
          value={freeform}
          placeholder="Type the requested value…"
          canSubmit={canSubmit}
          onChange={setFreeform}
          onEnter={() => void handleSubmit()}
        />
      )}
      <div className="flex items-center justify-end">
        <DrawerPillButton tone="primary" disabled={!canSubmit || busy} onClick={() => void handleSubmit()}>
          <CornerDownLeft className="size-3" />
          <span>{busy ? 'Sending…' : 'Submit'}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerRecommendationKindBody({
  item,
  variant,
  onResolve,
}: {
  item: ClarificationRecord
  variant: ClarificationDrawerVariant
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const [showAlternatives, setShowAlternatives] = useState(false)
  const [selected, setSelected] = useState<string[]>([])
  const [custom, setCustom] = useState('')
  const [busy, setBusy] = useState(false)
  const rec = item.recommendation
  const primaryAcceptId =
    item.options.find((o) => o.recommended)?.id || item.options[0]?.id || 'accept'

  if (showAlternatives) {
    const ChoiceRenderer = CHOICE_VARIANT_RENDERERS[variant]
    return (
      <ChoiceRenderer
        question={item.question}
        context={rec?.summary || item.context}
        options={item.options}
        multi={false}
        allowCustom={true}
        selected={selected}
        custom={custom}
        busy={busy}
        confirmLabel="Confirm"
        onToggle={(id) => setSelected([id])}
        onCustomChange={setCustom}
        onBack={() => setShowAlternatives(false)}
        onSubmit={() => {
          setBusy(true)
          void Promise.resolve(
            onResolve(item.id, {
              selected_option_id: selected[0] || (custom.trim() ? 'custom' : ''),
              selected_option_ids: selected,
              custom_answer: custom.trim() || null,
            }),
          ).finally(() => setBusy(false))
        }}
      />
    )
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-2.5">
      <div className="flex min-w-0 flex-1 items-start gap-2">
        <Sparkles className="mt-0.5 size-3.5 shrink-0 text-[var(--accent)]" />
        <div className="min-w-0 flex-1">
          <p className="text-[12.5px] font-medium leading-snug text-[var(--fg)]">
            {rec?.title || item.title || item.question}
          </p>
          {rec?.summary || item.context ? (
            <p className="mt-0.5 line-clamp-2 text-[11.5px] text-[var(--muted)]">
              {rec?.summary || item.context}
            </p>
          ) : null}
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1">
        {item.options.length > 1 || item.allow_custom ? (
          <DrawerPillButton tone="subtle" onClick={() => setShowAlternatives(true)}>
            <span>{rec?.alternatives_label || 'Other'}</span>
          </DrawerPillButton>
        ) : null}
        <DrawerPillButton
          tone="primary"
          disabled={busy}
          onClick={() => {
            setBusy(true)
            void Promise.resolve(
              onResolve(item.id, {
                selected_option_id: primaryAcceptId,
                selected_option_ids: [primaryAcceptId],
              }),
            ).finally(() => setBusy(false))
          }}
        >
          <Check className="size-3" />
          <span>{rec?.accept_label || 'Accept'}</span>
        </DrawerPillButton>
      </div>
    </div>
  )
}

function DrawerChoiceOrFlowBody({
  item,
  variant,
  onResolve,
}: {
  item: ClarificationRecord
  variant: ClarificationDrawerVariant
  onResolve: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const steps = useMemo(() => {
    if (item.kind === 'question_flow' && item.steps && item.steps.length > 0) return item.steps
    return [
      {
        id: 'single',
        question: item.question,
        description: item.context,
        selection_mode: item.selection_mode,
        options: item.options,
      },
    ]
  }, [item])

  const [stepIdx, setStepIdx] = useState(0)
  const [answers, setAnswers] = useState<Record<string, string[]>>({})
  const [custom, setCustom] = useState('')
  const [busy, setBusy] = useState(false)

  const step = steps[stepIdx] || steps[0]
  const multi = isMultiMode(step.selection_mode)
  const selected = answers[step.id] || []
  const isLast = stepIdx + 1 >= steps.length
  const Renderer = CHOICE_VARIANT_RENDERERS[variant]

  const toggle = (optId: string) => {
    setAnswers((prev) => {
      const cur = prev[step.id] || []
      const next = multi
        ? cur.includes(optId)
          ? cur.filter((x) => x !== optId)
          : [...cur, optId]
        : [optId]
      return { ...prev, [step.id]: next }
    })
  }

  const handleSubmit = async () => {
    if (busy || (selected.length === 0 && !custom.trim())) return
    const val = selected.length > 0 ? selected : [custom.trim()]
    const nextAnswers = { ...answers, [step.id]: val }
    if (!isLast) {
      setAnswers(nextAnswers)
      setCustom('')
      setStepIdx((i) => i + 1)
      return
    }
    setBusy(true)
    try {
      if (item.kind === 'question_flow' && item.steps && item.steps.length > 0) {
        await onResolve(item.id, {
          selected_option_id: 'flow_completed',
          step_answers: nextAnswers,
          custom_answer: custom.trim() || null,
        })
      } else {
        await onResolve(item.id, {
          selected_option_id: selected[0] || (custom.trim() ? 'custom' : ''),
          selected_option_ids: selected,
          custom_answer: custom.trim() || null,
        })
      }
    } finally {
      setBusy(false)
    }
  }

  return (
    <Renderer
      question={step.question}
      context={step.description}
      options={step.options}
      multi={multi}
      allowCustom={item.allow_custom !== false}
      selected={selected}
      custom={custom}
      busy={busy}
      confirmLabel={isLast ? 'Confirm' : 'Next'}
      stepMeta={steps.length > 1 ? { current: stepIdx, total: steps.length } : undefined}
      onToggle={toggle}
      onCustomChange={setCustom}
      onBack={stepIdx > 0 ? () => setStepIdx((i) => Math.max(0, i - 1)) : undefined}
      onSubmit={() => void handleSubmit()}
    />
  )
}

export const ClarificationPanel = memo(function ClarificationPanel({
  clarifications,
  chatSlot,
  onResolve,
}: {
  clarifications: readonly ClarificationRecord[]
  chatSlot?: ComponentSlots['chat_page']
  onResolve?: (id: string, resolution: AskUserResolution) => void | Promise<void>
}) {
  const item = clarifications[0]
  if (!item || !onResolve) return null

  const variant = resolveClarificationDrawerVariant(chatSlot?.chatcn_questionnaire_variant)
  const kind: AskUserKind = item.kind || 'option_list'

  return (
    <div
      data-slot="drawer-clarification-panel"
      data-clarification-variant={variant}
      data-clarification-kind={kind}
      className="px-3.5 pb-2.5 pt-1"
    >
      {kind === 'feedback' ? (
        <DrawerFeedbackKindBody key={item.id} item={item} onResolve={onResolve} />
      ) : kind === 'data_input' ? (
        <DrawerDataInputKindBody key={item.id} item={item} onResolve={onResolve} />
      ) : kind === 'recommendation' ? (
        <DrawerRecommendationKindBody key={item.id} item={item} variant={variant} onResolve={onResolve} />
      ) : (
        <DrawerChoiceOrFlowBody key={item.id} item={item} variant={variant} onResolve={onResolve} />
      )}

      {clarifications.length > 1 ? (
        <div className="mt-1.5 flex items-center justify-end font-mono text-[10px] text-[var(--muted)]">
          +{clarifications.length - 1} more waiting
        </div>
      ) : null}
    </div>
  )
})
