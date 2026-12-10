'use client'

/**
 * Motion Brew `ProfileMenu` card adapted to Zenko's global 60/30/10 theme tokens.
 *
 * Features staggered entrance, online avatar header (monogram fallback + optional
 * custom image URL prop — zero hardcoded Unsplash links), edge-to-edge section
 * hairlines, gliding `layoutId` hover/focus pill, hover-animated line icons,
 * count badge pop, interactive Light / Dark / System segmented Appearance switcher,
 * animated Log-out door arrow, full arrow-key navigation (`role="menu"` / `radiogroup`),
 * and reduced-motion support.
 */
import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import { cn } from '@/lib/utils'

export type ProfileAppearanceMode = 'light' | 'dark' | 'system'

export interface ProfileMenuProps {
  name?: string
  email?: string
  /** Optional custom image URL or local path. Defaults to a crisp vector monogram badge. */
  avatar?: string
  inboxCount?: number
  appearance?: ProfileAppearanceMode
  onAppearanceChange?: (mode: ProfileAppearanceMode) => void
  onNavigate?: (itemId: string) => void
  onSignOut?: () => void
  variant?: 'motion_brew_profile' | 'compact_card' | 'minimal_row'
  className?: string
}

function HouseLineIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      animate={active ? { y: -1, scale: 1.06 } : { y: 0, scale: 1 }}
      transition={{ duration: 0.18 }}
    >
      <path d="M3 10.5L12 3l9 7.5" />
      <path d="M5 9.5V20h14V9.5" />
      <path d="M9.5 20v-6h5v6" />
    </motion.svg>
  )
}

function FolderLineIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3V7z" />
      <motion.path
        d="M3 10h18l-1.4 8.2A2 2 0 0 1 17.6 20H6.4a2 2 0 0 1-2-1.8L3 10z"
        animate={active ? { y: 1, scaleY: 0.94 } : { y: 0, scaleY: 1 }}
        transition={{ duration: 0.18 }}
      />
    </motion.svg>
  )
}

function PeopleLineIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      animate={active ? { scale: 1.07 } : { scale: 1 }}
      transition={{ duration: 0.18 }}
    >
      <circle cx="9" cy="8" r="3" />
      <path d="M3 19c0-3 2.5-5 6-5s6 2 6 5" />
      <circle cx="17" cy="9" r="2.2" />
      <path d="M16.5 14.2c2.2.4 4.5 1.9 4.5 4.8" />
    </motion.svg>
  )
}

function EnvelopeCheckIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      animate={active ? { rotate: -4 } : { rotate: 0 }}
      transition={{ duration: 0.18 }}
    >
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M3 7l9 6 9-6" />
    </motion.svg>
  )
}

function BillingCardIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      animate={active ? { x: 1.2 } : { x: 0 }}
      transition={{ duration: 0.18 }}
    >
      <rect x="2.5" y="5.5" width="19" height="13" rx="2" />
      <line x1="2.5" y1="10" x2="21.5" y2="10" />
      <line x1="6.5" y1="14.5" x2="10.5" y2="14.5" />
    </motion.svg>
  )
}

function PulseLineIcon({ active }: { active: boolean }) {
  return (
    <motion.svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      animate={active ? { scale: 1.08 } : { scale: 1 }}
      transition={{ duration: 0.18 }}
    >
      <path d="M3 12h4l2.5-6 4 12 2.5-6h5" />
    </motion.svg>
  )
}

function DoorLogoutIcon({ active }: { active: boolean }) {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
      <motion.g
        animate={active ? { x: 2.5 } : { x: 0 }}
        transition={{ duration: 0.18 }}
      >
        <polyline points="16 17 21 12 16 7" />
        <line x1="21" y1="12" x2="9" y2="12" />
      </motion.g>
    </svg>
  )
}

interface MenuEntry {
  id: string
  label: string
  badge?: number
  renderIcon: (active: boolean) => ReactNode
}

export function ProfileMenu({
  name = 'Aswin',
  email = 'workspace@zenko.local',
  avatar,
  inboxCount = 3,
  appearance: controlledAppearance,
  onAppearanceChange,
  onNavigate,
  onSignOut,
  variant = 'motion_brew_profile',
  className,
}: ProfileMenuProps) {
  const uid = useId()
  const reduce = useReducedMotion() ?? false
  const [internalAppearance, setInternalAppearance] = useState<ProfileAppearanceMode>('dark')
  const appearance = controlledAppearance ?? internalAppearance
  const [hoveredId, setHoveredId] = useState<string | null>(null)
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([])

  const setAppearance = (next: ProfileAppearanceMode) => {
    setInternalAppearance(next)
    onAppearanceChange?.(next)
  }

  const initials = name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((p) => p[0]?.toUpperCase() || '')
    .join('')

  const avatarNode = (
    <span className="relative inline-flex size-8 shrink-0 items-center justify-center rounded-full border border-[var(--border)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] font-mono text-[11px] font-semibold text-[var(--accent)]">
      {avatar ? (
        <img src={avatar} alt={name} className="size-full rounded-full object-cover" />
      ) : (
        initials || 'Z'
      )}
      <span
        aria-label="Online"
        className="absolute -bottom-0.5 -right-0.5 size-2.5 rounded-full border-2 border-[var(--surface)] bg-[#10b981]"
      />
    </span>
  )

  if (variant === 'minimal_row') {
    return (
      <div
        data-slot="profile-menu"
        data-variant="minimal_row"
        className={cn(
          'flex w-full max-w-[280px] items-center justify-between gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--card)]/85 px-3 py-2',
          className,
        )}
      >
        <div className="flex min-w-0 items-center gap-2.5">
          {avatarNode}
          <div className="min-w-0">
            <div className="truncate text-[12.5px] font-medium text-[var(--fg)]">{name}</div>
            <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">{email}</div>
          </div>
        </div>
        <button
          type="button"
          onClick={() => onNavigate?.('setup')}
          className="cursor-pointer rounded-md border border-[var(--border)] px-2 py-1 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
        >
          Manage
        </button>
      </div>
    )
  }

  if (variant === 'compact_card') {
    return (
      <div
        data-slot="profile-menu"
        data-variant="compact_card"
        className={cn(
          'w-full max-w-[272px] overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)] p-2 shadow-lg',
          className,
        )}
      >
        <div className="flex items-center gap-2.5 px-2 py-1.5">
          {avatarNode}
          <div className="min-w-0">
            <div className="truncate text-[13px] font-semibold text-[var(--fg)]">{name}</div>
            <div className="truncate font-mono text-[11px] text-[var(--muted)]">{email}</div>
          </div>
        </div>
        <div className="my-1.5 h-px bg-[var(--border)]" />
        <div className="flex flex-col gap-0.5">
          {[
            { id: 'dashboard', label: 'Dashboard' },
            { id: 'memory', label: 'Workspace Memory' },
            { id: 'setup', label: 'Settings & Plan' },
          ].map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => onNavigate?.(item.id)}
              className="flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-[var(--fg)]/88 transition-colors hover:bg-[var(--card)]"
            >
              <span>{item.label}</span>
            </button>
          ))}
        </div>
      </div>
    )
  }

  const groupOne: readonly MenuEntry[] = [
    { id: 'dashboard', label: 'Dashboard', renderIcon: (a) => <HouseLineIcon active={a} /> },
    { id: 'projects', label: 'Projects', renderIcon: (a) => <FolderLineIcon active={a} /> },
    { id: 'agents', label: 'Team & Agents', renderIcon: (a) => <PeopleLineIcon active={a} /> },
  ]
  const groupTwo: readonly MenuEntry[] = [
    {
      id: 'inbox',
      label: 'Inbox',
      badge: inboxCount,
      renderIcon: (a) => <EnvelopeCheckIcon active={a} />,
    },
    { id: 'billing', label: 'Usage & Plan', renderIcon: (a) => <BillingCardIcon active={a} /> },
    { id: 'activity', label: 'Activity log', renderIcon: (a) => <PulseLineIcon active={a} /> },
  ]

  const allNavEntries = [...groupOne, ...groupTwo, { id: 'logout', label: 'Log out' }]

  const handleMenuKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const buttons = itemRefs.current.filter((b): b is HTMLButtonElement => Boolean(b))
    if (buttons.length === 0) return
    const idx = buttons.indexOf(document.activeElement as HTMLButtonElement)
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      buttons[(idx + 1 + buttons.length) % buttons.length]?.focus()
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      buttons[(idx - 1 + buttons.length) % buttons.length]?.focus()
    } else if (e.key === 'Home') {
      e.preventDefault()
      buttons[0]?.focus()
    } else if (e.key === 'End') {
      e.preventDefault()
      buttons[buttons.length - 1]?.focus()
    }
  }

  let refCursor = 0
  const renderRow = (entry: MenuEntry) => {
    const slotIndex = refCursor++
    const isHovered = hoveredId === entry.id
    return (
      <button
        key={entry.id}
        ref={(el) => {
          itemRefs.current[slotIndex] = el
        }}
        type="button"
        role="menuitem"
        onPointerEnter={() => setHoveredId(entry.id)}
        onFocus={() => setHoveredId(entry.id)}
        onClick={() => onNavigate?.(entry.id)}
        className="relative flex w-full cursor-pointer items-center justify-between gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] text-[var(--fg)]/90 outline-none transition-colors"
      >
        {isHovered ? (
          <motion.span
            layoutId={`pm-pill-${uid}`}
            transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 460, damping: 36 }}
            className="pointer-events-none absolute inset-0 rounded-lg bg-[var(--card)]"
          />
        ) : null}
        <span className="relative z-[1] inline-flex items-center gap-2.5">
          <span className="text-[var(--muted)]">{entry.renderIcon(isHovered && !reduce)}</span>
          <span>{entry.label}</span>
        </span>
        {entry.badge && entry.badge > 0 ? (
          <motion.span
            animate={isHovered && !reduce ? { scale: 1.12 } : { scale: 1 }}
            transition={{ type: 'spring', stiffness: 520, damping: 24 }}
            className="relative z-[1] rounded-full border border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold leading-none text-[var(--accent)]"
          >
            {entry.badge}
          </motion.span>
        ) : null}
      </button>
    )
  }

  const logoutIndex = allNavEntries.length - 1

  return (
    <motion.div
      data-slot="profile-menu"
      data-variant="motion_brew_profile"
      role="menu"
      aria-label="Workspace profile menu"
      onKeyDown={handleMenuKeyDown}
      onPointerLeave={() => setHoveredId(null)}
      initial={reduce ? false : { opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: reduce ? 0 : 0.22 }}
      className={cn(
        'w-full max-w-[292px] overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface)] shadow-xl',
        className,
      )}
    >
      {/* Header */}
      <div className="flex items-center gap-3 px-3.5 py-3">
        {avatarNode}
        <div className="min-w-0">
          <div className="truncate text-[13.5px] font-semibold text-[var(--fg)]">{name}</div>
          <div className="truncate font-mono text-[11px] text-[var(--muted)]">{email}</div>
        </div>
      </div>

      <div className="h-px w-full bg-[var(--border)]" />

      {/* Group 1 */}
      <div className="flex flex-col gap-0.5 p-1.5">{groupOne.map(renderRow)}</div>

      <div className="h-px w-full bg-[var(--border)]" />

      {/* Group 2 */}
      <div className="flex flex-col gap-0.5 p-1.5">{groupTwo.map(renderRow)}</div>

      <div className="h-px w-full bg-[var(--border)]" />

      {/* Appearance segmented control */}
      <div className="flex items-center justify-between gap-2 px-3 py-2.5">
        <span className="inline-flex items-center gap-2 text-[12.5px] text-[var(--fg)]/88">
          <motion.svg
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.9"
            animate={{ rotate: appearance === 'dark' ? 180 : 0 }}
            transition={{ duration: reduce ? 0 : 0.28 }}
            className="text-[var(--muted)]"
          >
            <circle cx="12" cy="12" r="9" />
            <path d="M12 3a9 9 0 0 0 0 18z" fill="currentColor" stroke="none" />
          </motion.svg>
          <span>Appearance</span>
        </span>
        <div
          role="radiogroup"
          aria-label="Appearance mode"
          className="inline-flex items-center rounded-lg border border-[var(--border)] bg-[var(--bg)]/85 p-0.5"
        >
          {(
            [
              { id: 'light', label: 'Light' },
              { id: 'dark', label: 'Dark' },
              { id: 'system', label: 'System' },
            ] as const
          ).map((opt) => {
            const active = appearance === opt.id
            return (
              <button
                key={opt.id}
                type="button"
                role="radio"
                aria-checked={active}
                aria-label={`${opt.label} appearance`}
                onClick={() => setAppearance(opt.id)}
                className={cn(
                  'relative inline-flex cursor-pointer items-center justify-center rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                  active ? 'text-[var(--fg)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {active ? (
                  <motion.span
                    layoutId={`pm-appearance-${uid}`}
                    transition={
                      reduce ? { duration: 0 } : { type: 'spring', stiffness: 460, damping: 34 }
                    }
                    className="absolute inset-0 rounded-md border border-[var(--border)] bg-[var(--card)] shadow-xs"
                  />
                ) : null}
                <span className="relative z-[1]">{opt.label}</span>
              </button>
            )
          })}
        </div>
      </div>

      <div className="h-px w-full bg-[var(--border)]" />

      {/* Log out */}
      <div className="p-1.5">
        <button
          ref={(el) => {
            itemRefs.current[logoutIndex] = el
          }}
          type="button"
          role="menuitem"
          onPointerEnter={() => setHoveredId('logout')}
          onFocus={() => setHoveredId('logout')}
          onClick={() => onSignOut?.()}
          className="relative flex w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] text-[var(--fg)]/90 outline-none transition-colors"
        >
          {hoveredId === 'logout' ? (
            <motion.span
              layoutId={`pm-pill-${uid}`}
              transition={reduce ? { duration: 0 } : { type: 'spring', stiffness: 460, damping: 36 }}
              className="pointer-events-none absolute inset-0 rounded-lg bg-[var(--card)]"
            />
          ) : null}
          <span className="relative z-[1] text-[var(--muted)]">
            <DoorLogoutIcon active={hoveredId === 'logout' && !reduce} />
          </span>
          <span className="relative z-[1]">Sign out</span>
        </button>
      </div>
    </motion.div>
  )
}
