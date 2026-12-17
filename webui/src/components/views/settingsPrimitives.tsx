import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

/**
 * Minimal single-column Settings primitives strictly bound to Zenko's 60/30/10 CSS tokens.
 * No resting shadows, no gradients, no tinted icon boxes, no redundant explanatory rails.
 */

export function SettingsGroup({
  title,
  action,
  children,
  className,
}: {
  title?: string
  action?: ReactNode
  children: ReactNode
  className?: string
}) {
  return (
    <section className={cn('flex min-w-0 flex-col gap-2', className)}>
      {title || action ? (
        <div className="flex min-h-6 items-center justify-between gap-3 px-0.5">
          {title ? (
            <h2 className="text-[12px] font-medium text-[var(--muted)]">{title}</h2>
          ) : (
            <span />
          )}
          {action ? <div className="flex shrink-0 items-center gap-1.5">{action}</div> : null}
        </div>
      ) : null}
      {children}
    </section>
  )
}

export function SettingsPanel({
  children,
  className,
  padded = false,
}: {
  children: ReactNode
  className?: string
  padded?: boolean
}) {
  return (
    <div
      className={cn(
        'z-surface-card min-w-0 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]',
        padded ? 'p-4' : 'p-0',
        className,
      )}
    >
      {children}
    </div>
  )
}

export function SettingsSwitch({
  checked,
  disabled = false,
  label,
  onToggle,
}: {
  checked: boolean
  disabled?: boolean
  label: string
  onToggle: () => void
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-label={label}
      aria-checked={checked}
      disabled={disabled}
      onClick={onToggle}
      className="relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40 disabled:cursor-not-allowed disabled:opacity-45"
      style={{
        backgroundColor: checked ? 'var(--accent)' : 'var(--bg)',
        borderColor: checked ? 'var(--accent)' : 'var(--border-strong)',
      }}
    >
      <span
        className={cn(
          'inline-block h-3.5 w-3.5 rounded-full bg-[var(--primary-fg)] transition-transform',
          checked ? 'translate-x-[17px]' : 'translate-x-[2px]',
        )}
      />
    </button>
  )
}

export function SettingsRow({
  title,
  hint,
  badge,
  control,
  disabled = false,
  className,
}: {
  title: string
  hint?: ReactNode
  badge?: ReactNode
  control: ReactNode
  disabled?: boolean
  className?: string
}) {
  return (
    <div
      className={cn(
        'flex min-w-0 items-center justify-between gap-4 border-b border-[var(--border)] px-4 py-3 last:border-b-0',
        disabled && 'opacity-50',
        className,
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[13px] font-medium text-[var(--fg)]">{title}</span>
          {badge}
        </div>
        {hint ? (
          <div className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">{hint}</div>
        ) : null}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  )
}

export function SettingsToggleRow({
  title,
  hint,
  badge,
  checked,
  disabled = false,
  onToggle,
}: {
  title: string
  hint?: ReactNode
  badge?: ReactNode
  checked: boolean
  disabled?: boolean
  onToggle: () => void
}) {
  return (
    <SettingsRow
      title={title}
      hint={hint}
      badge={badge}
      disabled={disabled}
      control={
        <SettingsSwitch
          label={title}
          checked={checked}
          disabled={disabled}
          onToggle={onToggle}
        />
      }
    />
  )
}

export function SettingsBadge({
  label,
  tone = 'neutral',
}: {
  label: string
  tone?: 'neutral' | 'accent'
}) {
  return (
    <span
      className="inline-flex shrink-0 items-center whitespace-nowrap rounded-[4px] border px-1.5 py-0.5 text-[10.5px] font-medium leading-none"
      style={
        tone === 'accent'
          ? {
              color: 'var(--accent)',
              borderColor: 'color-mix(in srgb, var(--accent) 34%, transparent)',
              backgroundColor: 'color-mix(in srgb, var(--accent) 10%, transparent)',
            }
          : {
              color: 'var(--muted)',
              borderColor: 'var(--border)',
              backgroundColor: 'var(--bg)',
            }
      }
    >
      {label}
    </span>
  )
}

export interface SettingsKpiItem {
  label: string
  value: string
  sub?: string
  accent?: boolean
}

export function SettingsKpiStrip({ items }: { items: readonly SettingsKpiItem[] }) {
  const colsClass =
    items.length <= 2
      ? 'sm:grid-cols-2'
      : items.length === 3
        ? 'sm:grid-cols-3'
        : 'sm:grid-cols-2 lg:grid-cols-4'

  return (
    <div
      className={cn(
        'grid min-w-0 grid-cols-1 divide-y divide-[var(--border)] overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)] sm:divide-x sm:divide-y-0',
        colsClass,
      )}
    >
      {items.map((item) => (
        <div key={item.label} className="flex min-w-0 flex-col gap-0.5 px-4 py-3">
          <span className="text-[11.5px] text-[var(--muted)]">{item.label}</span>
          <span
            className="truncate text-[18px] font-medium tracking-[-0.02em] tabular-nums text-[var(--fg)]"
            style={item.accent ? { color: 'var(--accent)' } : undefined}
          >
            {item.value}
          </span>
          {item.sub ? (
            <span className="truncate text-[11px] tabular-nums text-[var(--muted)]">
              {item.sub}
            </span>
          ) : null}
        </div>
      ))}
    </div>
  )
}

export function SettingsField({
  label,
  hint,
  value,
  onChange,
  onBlur,
  placeholder,
  type = 'text',
  mono = false,
  trailing,
}: {
  label: string
  hint?: string
  value: string
  onChange: (v: string) => void
  onBlur?: () => void
  placeholder?: string
  type?: string
  mono?: boolean
  trailing?: ReactNode
}) {
  return (
    <label className="flex min-w-0 flex-col gap-1.5">
      <div className="flex items-baseline justify-between gap-2">
        <span className="text-[12px] font-medium text-[var(--fg)]">{label}</span>
        {hint ? <span className="text-[11px] text-[var(--muted)]">{hint}</span> : null}
      </div>
      <div className="flex min-w-0 items-center gap-2">
        <input
          type={type}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onBlur={onBlur}
          placeholder={placeholder}
          className={cn(
            'h-8.5 min-w-0 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 transition-colors focus:border-[var(--accent)] focus:outline-none',
            mono && 'font-mono text-[12px]',
          )}
        />
        {trailing}
      </div>
    </label>
  )
}

export function SettingsSegmented<T extends string>({
  options,
  value,
  disabled = false,
  onChange,
}: {
  options: readonly { value: T; label: string; count?: number }[]
  value: T
  disabled?: boolean
  onChange: (next: T) => void
}) {
  return (
    <div
      role="tablist"
      className="inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-0.5"
    >
      {options.map((opt) => {
        const active = opt.value === value
        return (
          <button
            key={opt.value}
            type="button"
            role="tab"
            aria-selected={active}
            disabled={disabled}
            onClick={() => onChange(opt.value)}
            className={cn(
              'inline-flex h-6.5 cursor-pointer items-center gap-1 rounded-[4px] px-2.5 text-[12px] font-medium transition-colors disabled:opacity-50',
              active
                ? 'bg-[var(--card)] text-[var(--fg)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <span>{opt.label}</span>
            {typeof opt.count === 'number' ? (
              <span
                className="text-[10.5px] tabular-nums"
                style={{ color: active ? 'var(--accent)' : 'var(--muted)' }}
              >
                {opt.count}
              </span>
            ) : null}
          </button>
        )
      })}
    </div>
  )
}
