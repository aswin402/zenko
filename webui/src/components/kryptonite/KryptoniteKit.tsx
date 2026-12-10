'use client'

import type { ReactNode } from 'react'
import { AlertTriangle, CheckCircle2, CircleX, Info, X } from 'lucide-react'
import { motion, useReducedMotion } from 'motion/react'
import { cn } from '@/lib/utils'

/**
 * Kryptonite UI Kit (`kryptonite-ui.vercel.app`) — Alert, Toast & Bubble.
 * Signature crystalline rim-lit obsidian/alabaster framing strictly inheriting
 * Zenko's 60/30/10 CSS theme tokens and global icon family.
 */

export type KryptoniteTone = 'info' | 'success' | 'warning' | 'destructive'

const TONE_SPEC: Readonly<
  Record<
    KryptoniteTone,
    { color: string; icon: typeof Info; label: string }
  >
> = {
  info: { color: 'var(--accent)', icon: Info, label: 'Info' },
  success: { color: 'var(--success)', icon: CheckCircle2, label: 'Success' },
  warning: { color: 'var(--warning)', icon: AlertTriangle, label: 'Warning' },
  destructive: { color: 'var(--destructive)', icon: CircleX, label: 'Error' },
}

export interface KryptoniteAlertProps {
  tone?: KryptoniteTone
  title: string
  description?: string
  actionLabel?: string
  onAction?: () => void
  onDismiss?: () => void
  className?: string
}

export function KryptoniteAlert({
  tone = 'info',
  title,
  description,
  actionLabel,
  onAction,
  onDismiss,
  className,
}: KryptoniteAlertProps) {
  const reduce = useReducedMotion() ?? false
  const spec = TONE_SPEC[tone] ?? TONE_SPEC.info
  const Icon = spec.icon

  return (
    <motion.div
      role="alert"
      data-slot="kryptonite-alert"
      data-tone={tone}
      initial={reduce ? false : { opacity: 0, y: 6, scale: 0.99 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      transition={{ duration: reduce ? 0 : 0.22, ease: [0.22, 1, 0.36, 1] }}
      className={cn(
        'relative overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--card)] px-4 py-3 text-[var(--fg)] shadow-[0_12px_30px_-14px_rgba(0,0,0,0.45)]',
        className,
      )}
    >
      {/* Top specular luminous edge */}
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-0 top-0 h-[1.5px]"
        style={{
          background: `linear-gradient(90deg, transparent 0%, ${spec.color} 35%, color-mix(in srgb, ${spec.color} 55%, var(--fg)) 55%, transparent 100%)`,
          opacity: 0.85,
        }}
      />
      {/* Corner crystalline aura */}
      <span
        aria-hidden="true"
        className="pointer-events-none absolute -top-10 -left-10 size-28 rounded-full blur-2xl"
        style={{ backgroundColor: spec.color, opacity: 0.14 }}
      />

      <div className="relative flex items-start gap-3">
        <span
          className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg border"
          style={{
            color: spec.color,
            borderColor: `color-mix(in srgb, ${spec.color} 32%, var(--border))`,
            backgroundColor: `color-mix(in srgb, ${spec.color} 12%, var(--surface))`,
          }}
        >
          <Icon className="size-3.5" />
        </span>

        <div className="min-w-0 flex-1">
          <div className="text-[13px] font-semibold leading-snug text-[var(--fg)]">{title}</div>
          {description ? (
            <p className="mt-0.5 text-[12px] leading-relaxed text-[var(--muted)]">{description}</p>
          ) : null}
          {actionLabel && onAction ? (
            <button
              type="button"
              onClick={onAction}
              className="mt-2 inline-flex cursor-pointer items-center rounded-md border px-2.5 py-1 text-[11px] font-medium transition-colors hover:bg-[var(--surface)]"
              style={{
                borderColor: `color-mix(in srgb, ${spec.color} 38%, var(--border))`,
                color: spec.color,
              }}
            >
              {actionLabel}
            </button>
          ) : null}
        </div>

        {onDismiss ? (
          <button
            type="button"
            onClick={onDismiss}
            aria-label="Dismiss alert"
            className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
          >
            <X className="size-3.5" />
          </button>
        ) : null}
      </div>
    </motion.div>
  )
}

export interface KryptoniteToastProps {
  tone?: KryptoniteTone
  title: string
  description?: string
  actionLabel?: string
  onAction?: () => void
  onDismiss?: () => void
  className?: string
}

export function KryptoniteToast({
  tone = 'info',
  title,
  description,
  actionLabel,
  onAction,
  onDismiss,
  className,
}: KryptoniteToastProps) {
  const reduce = useReducedMotion() ?? false
  const spec = TONE_SPEC[tone] ?? TONE_SPEC.info
  const Icon = spec.icon

  return (
    <motion.div
      role="status"
      data-slot="kryptonite-toast"
      data-tone={tone}
      initial={reduce ? false : { opacity: 0, y: -10, scale: 0.96 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, y: -6, scale: 0.96 }}
      transition={{ type: 'spring', stiffness: 420, damping: 30 }}
      className={cn(
        'relative flex w-full max-w-sm items-center gap-3 overflow-hidden rounded-2xl border border-[var(--border)] bg-[color-mix(in_srgb,var(--surface)_92%,transparent)] px-3.5 py-2.5 text-[var(--fg)] shadow-[0_18px_40px_-14px_rgba(0,0,0,0.55)] backdrop-blur-md',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-4 top-0 h-[1.5px] rounded-full"
        style={{
          background: `linear-gradient(90deg, transparent, ${spec.color}, transparent)`,
        }}
      />
      <span
        className="flex size-7 shrink-0 items-center justify-center rounded-full border"
        style={{
          color: spec.color,
          borderColor: `color-mix(in srgb, ${spec.color} 34%, var(--border))`,
          backgroundColor: `color-mix(in srgb, ${spec.color} 13%, var(--card))`,
        }}
      >
        <Icon className="size-3.5" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-[12.5px] font-semibold text-[var(--fg)]">{title}</div>
        {description ? (
          <div className="truncate text-[11.5px] text-[var(--muted)]">{description}</div>
        ) : null}
      </div>
      {actionLabel && onAction ? (
        <button
          type="button"
          onClick={onAction}
          className="shrink-0 cursor-pointer rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-[11px] font-medium text-[var(--fg)] transition-colors hover:border-[var(--accent)]/50"
        >
          {actionLabel}
        </button>
      ) : null}
      {onDismiss ? (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss toast"
          className="flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <X className="size-3.5" />
        </button>
      ) : null}
    </motion.div>
  )
}

export interface KryptoniteBubbleProps {
  children: ReactNode
  className?: string
}

export function KryptoniteBubble({ children, className }: KryptoniteBubbleProps) {
  return (
    <div
      data-slot="kryptonite-bubble"
      className={cn(
        'relative overflow-hidden rounded-[18px] rounded-br-[6px] border border-[color-mix(in_srgb,var(--accent)_28%,var(--border))] bg-[linear-gradient(155deg,color-mix(in_srgb,var(--accent)_11%,var(--card))_0%,var(--surface)_100%)] px-4 py-2.5 text-[var(--fg)] shadow-[0_8px_24px_-12px_rgba(0,0,0,0.45),inset_0_1px_0_rgba(255,255,255,0.08)]',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-3 top-0 h-px"
        style={{
          background:
            'linear-gradient(90deg, transparent, color-mix(in srgb, var(--accent) 65%, var(--fg)), transparent)',
          opacity: 0.65,
        }}
      />
      <div className="relative">{children}</div>
    </div>
  )
}
