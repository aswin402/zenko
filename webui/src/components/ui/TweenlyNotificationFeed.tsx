'use client'

import { motion, useReducedMotion } from 'motion/react'
import { Check, Info, ShieldAlert, X } from 'lucide-react'
import { cn } from '@/lib/utils'

export interface TweenlyNotificationFeedItemProps {
  tone?: 'info' | 'success' | 'error'
  category?: string
  title: string
  description?: string
  timestamp?: string
  onDismiss?: () => void
  className?: string
}

const TONE_META = {
  info: {
    railColor: 'var(--accent)',
    badgeBg: 'color-mix(in srgb, var(--accent) 14%, transparent)',
    badgeFg: 'var(--accent)',
    label: 'Update',
    icon: Info,
  },
  success: {
    railColor: 'var(--accent)',
    badgeBg: 'color-mix(in srgb, var(--accent) 16%, transparent)',
    badgeFg: 'var(--accent)',
    label: 'Done',
    icon: Check,
  },
  error: {
    railColor: 'var(--destructive)',
    badgeBg: 'color-mix(in srgb, var(--destructive) 16%, transparent)',
    badgeFg: 'var(--destructive)',
    label: 'Alert',
    icon: ShieldAlert,
  },
} as const

/**
 * Tweenly Notification Feed item (`@tweenly/notification-feed`) adapted to Zenko's
 * strict 60/30/10 theme tokens with left semantic accent rail, structured category tag,
 * relative timestamp, and crisp dismiss affordance.
 */
export function TweenlyNotificationFeedItem({
  tone = 'info',
  category,
  title,
  description,
  timestamp = 'now',
  onDismiss,
  className,
}: TweenlyNotificationFeedItemProps) {
  const reduced = useReducedMotion() === true
  const meta = TONE_META[tone] || TONE_META.info
  const Icon = meta.icon

  return (
    <motion.div
      data-slot="tweenly-notification-feed"
      data-tone={tone}
      initial={reduced ? false : { opacity: 0, y: -6, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={reduced ? { opacity: 0 } : { opacity: 0, y: -6, scale: 0.98 }}
      transition={reduced ? { duration: 0 } : { duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
      className={cn(
        'relative flex w-full items-start gap-2.5 overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--surface)]/96 py-2.5 pl-3.5 pr-3 text-[var(--fg)] shadow-chatcn-lg backdrop-blur-md',
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-y-2 left-1 w-[2.5px] rounded-full"
        style={{ backgroundColor: meta.railColor }}
      />
      <span
        aria-hidden="true"
        className="mt-0.5 grid size-6 shrink-0 place-items-center rounded-lg"
        style={{ backgroundColor: meta.badgeBg, color: meta.badgeFg }}
      >
        <Icon className="size-3.5" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <span
            className="inline-flex items-center rounded px-1.5 py-px font-mono text-[9.5px] font-semibold uppercase tracking-wider"
            style={{ backgroundColor: meta.badgeBg, color: meta.badgeFg }}
          >
            {category || meta.label}
          </span>
          <span className="shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {timestamp}
          </span>
        </div>
        <div className="mt-1 text-[12.5px] font-medium leading-snug text-[var(--fg)]">
          {title}
        </div>
        {description ? (
          <p className="mt-0.5 text-[11.5px] leading-relaxed text-[var(--muted)]">
            {description}
          </p>
        ) : null}
      </div>
      {onDismiss ? (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss notification"
          className="mt-0.5 grid size-5 shrink-0 cursor-pointer place-items-center rounded-md text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <X className="size-3" />
        </button>
      ) : null}
    </motion.div>
  )
}
