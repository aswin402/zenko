'use client'

/**
 * Halaska UI Kit Primitives (CopyInput, Table, StreamingText, Orb) adapted to
 * inherit Zenko's 60/30/10 CSS theme tokens (`--bg`, `--surface`, `--card`,
 * `--border`, `--fg`, `--muted`, `--accent`) with zero external dependencies.
 */
import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import { Check, Copy } from 'lucide-react'
import { cn } from '@/lib/utils'

/* ----------------------------------------------------------------------------
 * Helper primitives matching Halaska's composable cell API (Stack, Avatar, Badge, Text)
 * -------------------------------------------------------------------------- */

export function HalaskaStack({
  direction = 'row',
  gap = 8,
  align = 'center',
  className,
  children,
}: {
  direction?: 'row' | 'column'
  gap?: number
  align?: 'start' | 'center' | 'end' | 'stretch'
  className?: string
  children: ReactNode
}) {
  return (
    <div
      className={cn('flex', direction === 'column' ? 'flex-col' : 'flex-row', className)}
      style={{
        gap,
        alignItems:
          align === 'start'
            ? 'flex-start'
            : align === 'end'
              ? 'flex-end'
              : align === 'stretch'
                ? 'stretch'
                : 'center',
      }}
    >
      {children}
    </div>
  )
}

export function HalaskaAvatar({
  name,
  size = 20,
  className,
}: {
  name: string
  size?: number
  className?: string
}) {
  const initials = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() || '')
    .join('')

  return (
    <span
      aria-hidden="true"
      className={cn(
        'inline-flex shrink-0 items-center justify-center rounded-full border border-[var(--border)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-mono font-semibold text-[var(--accent)] select-none',
        className,
      )}
      style={{ width: size, height: size, fontSize: Math.max(9, Math.round(size * 0.44)) }}
    >
      {initials || 'Z'}
    </span>
  )
}

export function HalaskaBadge({
  variant = 'default',
  className,
  children,
}: {
  variant?: 'default' | 'success' | 'warning' | 'danger'
  className?: string
  children: ReactNode
}) {
  const toneClass: Record<'default' | 'success' | 'warning' | 'danger', string> = {
    default: 'border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]',
    success:
      'border-[color-mix(in_srgb,var(--accent)_42%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_12%,transparent)] text-[var(--accent)]',
    warning:
      'border-[color-mix(in_srgb,var(--warning)_45%,var(--border))] bg-[color-mix(in_srgb,var(--warning)_12%,transparent)] text-[var(--warning)]',
    danger:
      'border-[color-mix(in_srgb,var(--destructive)_45%,var(--border))] bg-[color-mix(in_srgb,var(--destructive)_12%,transparent)] text-[var(--destructive)]',
  }

  return (
    <span
      className={cn(
        'inline-flex items-center rounded-full border px-2 py-0.5 text-[11px] font-medium leading-none whitespace-nowrap',
        toneClass[variant],
        className,
      )}
    >
      {children}
    </span>
  )
}

export function HalaskaText({
  size = 'sm',
  mono = false,
  muted = false,
  className,
  children,
}: {
  size?: 'xs' | 'sm' | 'md'
  mono?: boolean
  muted?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <span
      className={cn(
        size === 'xs' ? 'text-[11.5px]' : size === 'md' ? 'text-[14px]' : 'text-[12.5px]',
        mono && 'font-mono tabular-nums',
        muted ? 'text-[var(--muted)]' : 'text-[var(--fg)]',
        className,
      )}
    >
      {children}
    </span>
  )
}

/* ----------------------------------------------------------------------------
 * 1. Halaska CopyInput
 * -------------------------------------------------------------------------- */

export function HalaskaCopyInput({
  label,
  value,
  className,
  style,
}: {
  label?: string
  value: string
  className?: string
  style?: CSSProperties
}) {
  const [copied, setCopied] = useState(false)

  const handleCopy = () => {
    if (typeof navigator !== 'undefined' && navigator.clipboard) {
      navigator.clipboard.writeText(value).catch(() => {})
    }
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }

  return (
    <div
      data-slot="halaska-copy-input"
      style={style}
      className="flex w-full max-w-[440px] flex-col gap-1.5"
    >
      {label ? (
        <span className="text-[11.5px] font-medium text-[var(--muted)]">{label}</span>
      ) : null}
      <div
        className={cn(
          'flex items-center overflow-hidden rounded-[var(--radius-sm,8px)] border border-[var(--border)] bg-[var(--card)] transition-colors focus-within:border-[var(--accent)]/60',
          className,
        )}
      >
        <input
          type="text"
          readOnly
          value={value}
          aria-label={label || 'Copyable value'}
          onFocus={(e) => e.currentTarget.select()}
          className="min-w-0 flex-1 bg-transparent px-3 py-2 font-mono text-[12px] text-[var(--fg)] outline-none select-all"
        />
        <button
          type="button"
          onClick={handleCopy}
          aria-label={copied ? 'Copied' : 'Copy value'}
          className={cn(
            'inline-flex h-full shrink-0 cursor-pointer items-center gap-1.5 border-l border-[var(--border)] px-3 py-2 font-mono text-[11px] font-medium transition-colors',
            copied
              ? 'bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)]'
              : 'bg-[var(--surface)]/80 text-[var(--muted)] hover:bg-[var(--surface)] hover:text-[var(--fg)]',
          )}
        >
          {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
          <span>{copied ? 'Copied' : 'Copy'}</span>
        </button>
      </div>
    </div>
  )
}

/* ----------------------------------------------------------------------------
 * 2. Halaska Table (Default / RichCells / Numbers)
 * -------------------------------------------------------------------------- */

export function HalaskaTable({
  columns,
  rows,
  numericColumns,
  className,
  style,
}: {
  columns: readonly string[]
  rows: ReadonlyArray<ReadonlyArray<ReactNode>>
  numericColumns?: readonly number[]
  className?: string
  style?: CSSProperties
}) {
  const numSet = new Set(numericColumns || [])

  return (
    <div
      data-slot="halaska-table"
      style={style}
      className={cn(
        'w-full overflow-hidden rounded-[var(--radius,10px)] border border-[var(--border)] bg-[var(--card)]/75',
        className,
      )}
    >
      <div className="w-full overflow-x-auto">
      <table className="w-full border-collapse text-left text-[12.5px]">
        <thead>
          <tr className="sticky top-0 z-10 border-b border-[var(--border)] bg-[color-mix(in_srgb,var(--fg)_5%,var(--surface))]">
            {columns.map((col, idx) => (
              <th
                key={col}
                className={cn(
                  'sticky top-0 z-10 bg-[color-mix(in_srgb,var(--fg)_5%,var(--surface))] px-3.5 py-2 text-[11px] font-medium tracking-wide text-[var(--muted)]',
                  numSet.has(idx) && 'text-right',
                )}
              >
                {col}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-[var(--border)]/70">
          {rows.map((row, rIdx) => (
            <tr
              key={rIdx}
              className="transition-colors hover:bg-[var(--surface)]/65"
            >
              {row.map((cell, cIdx) => (
                <td
                  key={cIdx}
                  className={cn(
                    'px-3.5 py-2.5 align-middle text-[var(--fg)]/92',
                    cIdx === 0 && 'font-mono text-[12px] text-[var(--muted)]',
                    numSet.has(cIdx) && 'text-right font-mono tabular-nums',
                  )}
                >
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      </div>
    </div>
  )
}

/* ----------------------------------------------------------------------------
 * 3. Halaska StreamingText
 * -------------------------------------------------------------------------- */

export function HalaskaStreamingText({
  text,
  streaming = true,
  charsPerTick = 4,
  tickMs = 26,
  className,
  style,
}: {
  text: string
  streaming?: boolean
  charsPerTick?: number
  tickMs?: number
  className?: string
  style?: CSSProperties
}) {
  const [visibleLen, setVisibleLen] = useState(streaming ? Math.min(10, text.length) : text.length)

  useEffect(() => {
    if (!streaming) {
      setVisibleLen(text.length)
      return
    }
    if (visibleLen >= text.length) return
    const id = window.setInterval(() => {
      setVisibleLen((prev) => {
        if (prev >= text.length) {
          window.clearInterval(id)
          return text.length
        }
        return Math.min(text.length, prev + charsPerTick)
      })
    }, tickMs)
    return () => window.clearInterval(id)
  }, [text, streaming, charsPerTick, tickMs, visibleLen])

  const shown = streaming ? text.slice(0, visibleLen) : text
  const active = streaming && visibleLen < text.length

  return (
    <div
      data-slot="halaska-streaming-text"
      style={style}
      className={cn('text-[14px] leading-relaxed text-[var(--fg)]', className)}
    >
      <span>{shown}</span>
      {streaming ? (
        <span
          aria-hidden="true"
          className={cn(
            'ml-0.5 inline-block h-[1em] w-[2px] translate-y-[2px] rounded-full bg-[var(--accent)] align-baseline',
            active ? 'animate-pulse opacity-100' : 'opacity-45',
          )}
        />
      ) : null}
    </div>
  )
}

/* ----------------------------------------------------------------------------
 * 4. Halaska Orb (Default & Orbit Pill)
 * -------------------------------------------------------------------------- */

export function HalaskaOrb({
  size = 24,
  variant = 'orbit',
  pill = false,
  label,
  color,
  baseColor,
  className,
}: {
  size?: number
  variant?: 'default' | 'orbit'
  pill?: boolean
  label?: string
  color?: string
  baseColor?: string
  className?: string
}) {
  const accent = color || 'var(--accent)'
  const track = baseColor || 'color-mix(in srgb, var(--accent) 24%, var(--border))'

  const orbSvg = (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className="shrink-0"
    >
      <circle cx="16" cy="16" r="12.5" stroke={track} strokeWidth="1.5" />
      <circle cx="16" cy="16" r="6.2" fill={accent} fillOpacity="0.22" />
      <circle cx="16" cy="16" r="3.4" fill={accent} />
      {variant === 'orbit' ? (
        <g
          style={{
            transformOrigin: '16px 16px',
            animation: 'spin 2.2s linear infinite',
          }}
        >
          <path
            d="M16 3.5 A12.5 12.5 0 0 1 28.5 16"
            stroke={accent}
            strokeWidth="2"
            strokeLinecap="round"
          />
          <circle cx="28.5" cy="16" r="2.2" fill={accent} />
        </g>
      ) : (
        <circle
          cx="16"
          cy="16"
          r="9.2"
          stroke={accent}
          strokeOpacity="0.5"
          strokeWidth="1.4"
          strokeDasharray="3 4"
          style={{
            transformOrigin: '16px 16px',
            animation: 'spin 6s linear infinite',
          }}
        />
      )}
    </svg>
  )

  if (pill || label) {
    return (
      <span
        data-slot="halaska-orb"
        data-variant={variant}
        className={cn(
          'inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[12.5px] font-medium text-[var(--fg)]',
          className,
        )}
      >
        {orbSvg}
        {label ? <span className="truncate">{label}</span> : null}
      </span>
    )
  }

  return (
    <span
      data-slot="halaska-orb"
      data-variant={variant}
      className={cn('inline-flex shrink-0 items-center justify-center', className)}
    >
      {orbSvg}
    </span>
  )
}
