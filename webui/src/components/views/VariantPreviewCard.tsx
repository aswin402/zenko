import type { ReactNode } from 'react'
import { Check } from 'lucide-react'
import { cn } from '@/lib/utils'

/**
 * Minimal, clean live preview card for Appearance Studio variants (inspired by openz's
 * clean gallery cards, strictly following Zenko's 60/30/10 theme & hairline chrome).
 *
 * Structure:
 *   Header : Variant Title + optional Default / Live badges + Active pill
 *   Stage  : Generous `bg-[var(--bg)]` live interactive/animated component preview
 *   Footer : Concise 1-line hint + crisp Select / Selected button
 */
export function VariantPreviewCard({
  title,
  description,
  selected,
  isDefault,
  animated,
  tall,
  onSelect,
  onHoverStart,
  onHoverEnd,
  children,
}: {
  title: string
  description?: string
  selected: boolean
  isDefault?: boolean
  animated?: boolean
  tall?: boolean
  onSelect: () => void
  onHoverStart?: () => void
  onHoverEnd?: () => void
  children: ReactNode
}) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          onSelect()
        }
      }}
      onMouseEnter={onHoverStart}
      onMouseLeave={onHoverEnd}
      className={cn(
        'group flex cursor-pointer flex-col overflow-hidden rounded-2xl border transition-all duration-150 outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60',
        selected
          ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_4%,var(--surface))] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_24%,transparent)]'
          : 'border-[var(--border)] bg-[var(--surface)]/65 hover:border-[var(--border-strong)] hover:bg-[var(--surface)]/95',
      )}
    >
      {/* Minimal Header */}
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)]/60 px-3.5 py-2.5">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-[12.5px] font-semibold text-[var(--fg)]">{title}</span>
          {isDefault && (
            <span className="shrink-0 rounded-full border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9px] text-[var(--muted)]">
              Default
            </span>
          )}
          {animated && (
            <span
              className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] px-1.5 py-px font-mono text-[9px] text-[var(--accent)]"
              title="Live animated preview"
            >
              <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)] animate-pulse" />
              Live
            </span>
          )}
        </div>
        {selected && (
          <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-[var(--accent)] px-2 py-0.5 font-mono text-[9.5px] font-medium text-[var(--primary-fg)]">
            <Check size={9.5} strokeWidth={2.8} />
            Active
          </span>
        )}
      </div>

      {/* Live Preview Stage */}
      <div
        className={cn(
          'relative flex flex-1 items-center justify-center overflow-hidden bg-[var(--bg)] px-4 py-4',
          tall ? 'min-h-[168px]' : 'min-h-[116px]',
        )}
      >
        <div className="flex w-full items-center justify-center">{children}</div>
      </div>

      {/* Quiet Footer */}
      <div className="flex items-center justify-between gap-3 border-t border-[var(--border)]/60 bg-[var(--surface)]/55 px-3.5 py-2">
        <span className="min-w-0 flex-1 truncate text-[11px] text-[var(--muted)]">
          {description || ''}
        </span>
        <span
          className={cn(
            'shrink-0 rounded-full px-2.5 py-0.5 text-[10.5px] font-medium transition-colors',
            selected
              ? 'bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] text-[var(--accent)]'
              : 'border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] group-hover:border-[var(--fg)]/25 group-hover:text-[var(--fg)]',
          )}
        >
          {selected ? 'Selected' : 'Select'}
        </span>
      </div>
    </div>
  )
}
