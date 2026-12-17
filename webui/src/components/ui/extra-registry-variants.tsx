'use client'

/**
 * Additional curated registry variants:
 * - Knowns-UI (`KnownsThemeToggle`, `KnownsAlert`)
 * - SpectrumUI (`SpectrumToastStack`)
 * - EasyUI (`EasyUiModelPickerPanel`)
 *
 * Strictly inherits Zenko's global 60/30/10 theme tokens and icon family.
 */
import { useMemo, useState, type ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  CircleAlert,
  Cpu,
  Info,
  Moon,
  Search,
  Sparkles,
  Sun,
  X,
} from 'lucide-react'
import type { ModelInfo, ProviderDescriptor } from '@/lib/types'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { cn } from '@/lib/utils'

/* ----------------------------------------------------------------------------
 * 1. Knowns-UI ThemeToggle
 * -------------------------------------------------------------------------- */

export function KnownsThemeToggle({
  isDark,
  className,
}: {
  isDark: boolean
  className?: string
}) {
  const reduce = useReducedMotion() ?? false
  return (
    <span
      data-slot="knowns-theme-toggle"
      aria-hidden="true"
      className={cn(
        'relative inline-flex h-6 w-11 items-center rounded-full border border-[var(--border)] bg-[var(--surface)] p-0.5 transition-colors',
        className,
      )}
    >
      <motion.span
        layout
        transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 480, damping: 32 }}
        className={cn(
          'inline-flex size-4.5 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] shadow-xs',
          isDark ? 'translate-x-[19px]' : 'translate-x-0',
        )}
      >
        {isDark ? <Moon className="size-2.5" /> : <Sun className="size-2.5" />}
      </motion.span>
    </span>
  )
}

/* ----------------------------------------------------------------------------
 * 2. Knowns-UI Alert
 * -------------------------------------------------------------------------- */

export type KnownsAlertVariant = 'info' | 'success' | 'warning' | 'danger'

export function KnownsAlert({
  variant = 'info',
  title,
  description,
  action,
  onDismiss,
  className,
}: {
  variant?: KnownsAlertVariant
  title: string
  description?: string
  action?: ReactNode
  onDismiss?: () => void
  className?: string
}) {
  const toneIcon: Record<KnownsAlertVariant, ReactNode> = {
    info: <Info className="size-4 text-[var(--accent)]" />,
    success: <CheckCircle2 className="size-4 text-[var(--accent)]" />,
    warning: <AlertTriangle className="size-4 text-[#f59e0b]" />,
    danger: <CircleAlert className="size-4 text-[var(--destructive,#ef4444)]" />,
  }

  const toneBorder: Record<KnownsAlertVariant, string> = {
    info: 'border-l-[var(--accent)]',
    success: 'border-l-[var(--accent)]',
    warning: 'border-l-[#f59e0b]',
    danger: 'border-l-[var(--destructive,#ef4444)]',
  }

  return (
    <div
      data-slot="knowns-alert"
      data-variant={variant}
      role="status"
      className={cn(
        'flex w-full items-start gap-3 rounded-[var(--radius,10px)] border border-[var(--border)] border-l-[3px] bg-[var(--card)] px-3.5 py-3 shadow-xs',
        toneBorder[variant],
        className,
      )}
    >
      <span className="mt-0.5 inline-flex size-7 shrink-0 items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--surface)]">
        {toneIcon[variant]}
      </span>
      <div className="min-w-0 flex-1">
        <div className="text-[13px] font-semibold text-[var(--fg)]">{title}</div>
        {description ? (
          <p className="mt-0.5 text-[12px] leading-relaxed text-[var(--muted)]">{description}</p>
        ) : null}
        {action ? <div className="mt-2">{action}</div> : null}
      </div>
      {onDismiss ? (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss alert"
          className="cursor-pointer rounded-md p-1 text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
        >
          <X className="size-3.5" />
        </button>
      ) : null}
    </div>
  )
}

/* ----------------------------------------------------------------------------
 * 3. SpectrumUI Toast Stack
 * -------------------------------------------------------------------------- */

export interface SpectrumToastItem {
  id: string
  title: string
  description?: string
  kind?: 'info' | 'success' | 'error'
}

export function SpectrumToastStack({
  toasts,
  onDismiss,
  className,
}: {
  toasts: readonly SpectrumToastItem[]
  onDismiss?: (id: string) => void
  className?: string
}) {
  const [expanded, setExpanded] = useState(false)
  const reduce = useReducedMotion() ?? false
  const visible = toasts.slice(-3).reverse()

  return (
    <div
      data-slot="spectrum-toast-stack"
      onMouseEnter={() => setExpanded(true)}
      onMouseLeave={() => setExpanded(false)}
      className={cn('relative flex w-full max-w-[360px] flex-col', className)}
      style={{ minHeight: expanded ? visible.length * 72 : 76 }}
    >
      <AnimatePresence initial={false}>
        {visible.map((t, idx) => {
          const offsetY = expanded ? idx * 68 : idx * 10
          const scale = expanded ? 1 : Math.max(0.88, 1 - idx * 0.05)
          const opacity = expanded ? 1 : Math.max(0.55, 1 - idx * 0.22)
          return (
            <motion.div
              key={t.id}
              initial={reduce ? false : { opacity: 0, y: -12, scale: 0.94 }}
              animate={{ opacity, y: offsetY, scale }}
              exit={reduce ? { opacity: 0 } : { opacity: 0, x: 24, scale: 0.92 }}
              transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 420, damping: 32 }}
              style={{ zIndex: visible.length - idx }}
              className="absolute inset-x-0 top-0 flex items-start gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--card)] px-3.5 py-2.5 shadow-lg backdrop-blur-md"
            >
              <span
                className={cn(
                  'mt-1 size-2 shrink-0 rounded-full',
                  t.kind === 'error' ? 'bg-[var(--destructive,#ef4444)]' : 'bg-[var(--accent)]',
                )}
              />
              <div className="min-w-0 flex-1">
                <div className="truncate text-[12.5px] font-medium text-[var(--fg)]">{t.title}</div>
                {t.description ? (
                  <div className="truncate text-[11.5px] text-[var(--muted)]">{t.description}</div>
                ) : null}
              </div>
              {onDismiss ? (
                <button
                  type="button"
                  onClick={() => onDismiss(t.id)}
                  aria-label="Dismiss toast"
                  className="cursor-pointer rounded p-0.5 text-[var(--muted)] hover:text-[var(--fg)]"
                >
                  <X className="size-3.5" />
                </button>
              ) : null}
            </motion.div>
          )
        })}
      </AnimatePresence>
    </div>
  )
}

/* ----------------------------------------------------------------------------
 * 4. EasyUI Model Picker Panel (`Surajmaurya1/easyui/model-picker`)
 * -------------------------------------------------------------------------- */

export function EasyUiModelPickerPanel({
  activeProvider,
  browsingProvider,
  onBrowseProvider,
  activeModel,
  providers,
  models,
  onSelect,
  density = 'compact',
  className,
}: {
  activeProvider: string
  browsingProvider?: string
  onBrowseProvider?: (providerId: string) => void
  activeModel: string
  providers: readonly ProviderDescriptor[]
  models: readonly ModelInfo[]
  onSelect: (providerId: string, modelId: string) => void
  density?: 'compact' | 'comfortable'
  className?: string
}) {
  const [query, setQuery] = useState('')
  const [localProvider, setLocalProvider] = useState(
    browsingProvider || activeProvider || providers[0]?.id || 'anthropic',
  )
  const selectedProvider = browsingProvider || localProvider

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const list = models.length > 0
      ? models
      : [
          { id: activeModel || 'claude-sonnet-4-6', name: activeModel || 'Claude Sonnet 4.6', context_length: 200_000 },
          { id: 'MiniMax-M3.1-Flash', name: 'MiniMax-M3.1-Flash', context_length: 128_000, is_free: true },
        ]
    return q
      ? list.filter((m) => m.id.toLowerCase().includes(q) || (m.name || '').toLowerCase().includes(q))
      : list
  }, [models, query, activeModel])

  return (
    <div
      data-slot="easyui-model-picker"
      className={cn(
        'flex w-[320px] max-w-full flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] shadow-xl',
        className,
      )}
    >
      <div className="flex items-center gap-2 border-b border-[var(--border)] px-3 py-2">
        <Search className="size-3.5 shrink-0 text-[var(--muted)]" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search models…"
          className="min-w-0 flex-1 bg-transparent text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/70 outline-none"
        />
        <span className="rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
          EasyUI
        </span>
      </div>

      {providers.length > 0 ? (
        <div className="flex items-center gap-1 overflow-x-auto border-b border-[var(--border)]/70 px-2.5 py-1.5">
          {providers.map((p) => {
            const active = selectedProvider === p.id
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  setLocalProvider(p.id)
                  onBrowseProvider?.(p.id)
                }}
                className={cn(
                  'shrink-0 cursor-pointer rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors',
                  active
                    ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'bg-[var(--card)] text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {p.label}
              </button>
            )
          })}
        </div>
      ) : null}

      <CompactScrollArea
        autoHeight
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        viewportClassName="max-h-56 p-1.5 pr-3"
      >
        <div className="flex flex-col gap-0.5">
        {filtered.slice(0, 60).map((m) => {
          const isSelected = m.id === activeModel
          return (
            <button
              key={m.id}
              type="button"
              onClick={() => onSelect(selectedProvider, m.id)}
              className={cn(
                'flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 text-left transition-colors',
                density === 'comfortable' ? 'py-2' : 'py-1.5',
                isSelected
                  ? 'bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))] text-[var(--fg)]'
                  : 'text-[var(--fg)]/88 hover:bg-[var(--card)]',
              )}
            >
              <span className="flex min-w-0 items-center gap-2">
                {m.is_free ? (
                  <Sparkles className="size-3.5 shrink-0 text-[var(--accent)]" />
                ) : (
                  <Cpu className="size-3.5 shrink-0 text-[var(--muted)]" />
                )}
                <span className="truncate font-mono text-[12px]">{m.name || m.id}</span>
              </span>
              <span className="flex shrink-0 items-center gap-1.5">
                {m.context_length ? (
                  <span className="font-mono text-[10px] text-[var(--muted)]">
                    {Math.round(m.context_length / 1000)}k
                  </span>
                ) : null}
                {isSelected ? <Check className="size-3.5 text-[var(--accent)]" /> : null}
              </span>
            </button>
          )
        })}
        </div>
      </CompactScrollArea>
    </div>
  )
}
