import {
  ArrowDownToLine,
  Check,
  Flame,
  Gauge,
  Layers,
  Palette,
  RotateCcw,
  ShieldAlert,
  Shrink,
  Sparkles,
  Type,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import type { ConciseMode, ConciseModeDescriptor, ZMode, ZModeDescriptor } from '@/lib/types'
import type { ConciseUpdatePatch } from '@/components/chat/ZModeControl'
import { cn } from '@/lib/utils'
import { SettingsBadge } from './settingsPrimitives'

/**
 * Style 3 — Tactile Bento & Visual Meters (Arc / Teenage Engineering aesthetic)
 * Sculptural rounded-2xl modular cards, 4-bar visual intensity gauges,
 * stepped prose selector card, and full-surface clickable toggle tiles.
 */

const ZMODE_META: Readonly<
  Record<ZMode, { icon: LucideIcon; cue: string; level: number }>
> = {
  lite: { icon: Sparkles, cue: 'Full prose', level: 1 },
  balanced: { icon: Gauge, cue: 'Default', level: 2 },
  high: { icon: Flame, cue: 'High savings', level: 3 },
  ultra: { icon: Zap, cue: 'Max savings', level: 4 },
}

function BentoToggleTile({
  icon: Icon,
  title,
  tag,
  checked,
  disabled,
  onToggle,
}: {
  icon: LucideIcon
  title: string
  tag: string
  checked: boolean
  disabled: boolean
  onToggle: () => void
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={onToggle}
      className={cn(
        'group flex min-w-0 cursor-pointer flex-col justify-between gap-5 rounded-2xl border p-4 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40 disabled:cursor-not-allowed disabled:opacity-50',
        checked
          ? 'border-[color-mix(in_srgb,var(--accent)_45%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_6%,var(--surface))]'
          : 'border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
      )}
    >
      <div className="flex items-center justify-between gap-3">
        <span
          className={cn(
            'flex h-9 w-9 items-center justify-center rounded-xl border transition-colors',
            checked
              ? 'border-[color-mix(in_srgb,var(--accent)_35%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--bg))] text-[var(--accent)]'
              : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
          )}
        >
          <Icon size={17} strokeWidth={1.85} />
        </span>

        {/* Visual switch indicator inside the button (no nested button) */}
        <span
          aria-hidden="true"
          className="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors"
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
        </span>
      </div>

      <div className="flex items-end justify-between gap-2">
        <span className="text-[13.5px] font-semibold text-[var(--fg)]">{title}</span>
        <span className="text-[11px] text-[var(--muted)]">{tag}</span>
      </div>
    </button>
  )
}

export function ZModeSettingsPanel({
  zmodes,
  zmode,
  zmodeCustomized,
  conciseModes,
  conciseMode,
  autoClarityEnabled,
  readLessEnabled,
  saving,
  onSelectZMode,
  onUpdateConcise,
  onCustomizeConciseButton,
}: {
  zmodes: readonly ZModeDescriptor[]
  zmode: ZMode
  zmodeCustomized: boolean
  conciseModes: readonly ConciseModeDescriptor[]
  conciseMode: ConciseMode
  autoClarityEnabled: boolean
  readLessEnabled: boolean
  saving: boolean
  onSelectZMode?: (mode: ZMode) => void
  onUpdateConcise: (patch: ConciseUpdatePatch) => void
  onCustomizeConciseButton?: () => void
}) {
  const activeDesc = zmodes.find((m) => m.id === zmode) ?? zmodes[1] ?? zmodes[0]
  const activeConciseDesc = conciseModes.find((m) => m.id === conciseMode)

  return (
    <div className="flex flex-col gap-3">
      {/* 1. 4-Card Sculptural Preset Bento */}
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
        {zmodes.map((m) => {
          const selected = zmode === m.id
          const meta = ZMODE_META[m.id] || { icon: Gauge, cue: m.tagline, level: 2 }
          const Icon = meta.icon
          return (
            <button
              key={m.id}
              type="button"
              disabled={saving}
              onClick={() => onSelectZMode?.(m.id)}
              className={cn(
                'group flex min-w-0 cursor-pointer flex-col justify-between gap-4 rounded-2xl border p-4 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40 disabled:opacity-50',
                selected
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_8%,var(--surface))]'
                  : 'border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
              )}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className={cn(
                    'flex h-9 w-9 items-center justify-center rounded-xl border transition-colors',
                    selected
                      ? 'border-[color-mix(in_srgb,var(--accent)_40%,transparent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--bg))] text-[var(--accent)]'
                      : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] group-hover:text-[var(--fg)]',
                  )}
                >
                  <Icon size={17} strokeWidth={1.85} />
                </span>
                {selected ? (
                  <span
                    className="flex h-5 w-5 items-center justify-center rounded-full"
                    style={{ backgroundColor: 'var(--accent)', color: 'var(--primary-fg)' }}
                  >
                    <Check size={11} strokeWidth={3} />
                  </span>
                ) : null}
              </div>

              <div className="flex flex-col gap-2.5">
                <div>
                  <div className="text-[14px] font-semibold tracking-[-0.01em] text-[var(--fg)]">
                    {m.label}
                  </div>
                  <div className="mt-0.5 text-[11px] text-[var(--muted)]">{meta.cue}</div>
                </div>

                {/* 4-bar visual intensity meter */}
                <div className="grid grid-cols-4 gap-1" aria-hidden="true">
                  {[1, 2, 3, 4].map((step) => {
                    const lit = step <= meta.level
                    return (
                      <span
                        key={step}
                        className="h-1 rounded-full transition-colors"
                        style={{
                          backgroundColor: lit
                            ? selected
                              ? 'var(--accent)'
                              : 'color-mix(in srgb, var(--fg) 38%, transparent)'
                            : 'var(--border)',
                        }}
                      />
                    )
                  })}
                </div>
              </div>
            </button>
          )
        })}
      </div>

      {/* 2. Compact Live Parameter Strip + Actions */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5">
        <div className="flex flex-wrap items-center gap-3 text-[11.5px] text-[var(--muted)]">
          {activeDesc ? (
            <>
              <span className="inline-flex items-center gap-1.5 font-mono tabular-nums">
                <Type size={12} />
                <span>{activeDesc.concise_mode}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 font-mono tabular-nums">
                <Shrink size={12} />
                <span>{activeDesc.minimalism_mode}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 font-mono tabular-nums">
                <Layers size={12} />
                <span>{Math.round(activeDesc.microcompact_trigger_ratio * 100)}%</span>
              </span>
            </>
          ) : null}
          {zmodeCustomized ? <SettingsBadge label="Custom" tone="accent" /> : null}
        </div>

        <div className="flex items-center gap-1.5">
          {zmodeCustomized && onSelectZMode ? (
            <button
              type="button"
              disabled={saving}
              onClick={() => onSelectZMode(zmode)}
              className="z-btn z-btn-ghost z-btn-sm"
            >
              <RotateCcw size={11.5} /> Reset
            </button>
          ) : null}
          {onCustomizeConciseButton ? (
            <button
              type="button"
              onClick={onCustomizeConciseButton}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              <Palette size={11.5} /> Style button
            </button>
          ) : null}
        </div>
      </div>

      {/* 3. Prose Stepped Bento Card */}
      <div className="flex flex-col gap-3 rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Type size={14} className="text-[var(--muted)]" />
            <span className="text-[13.5px] font-semibold text-[var(--fg)]">Prose density</span>
          </div>
          {activeConciseDesc ? (
            <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
              {activeConciseDesc.target_reduction_pct > 0
                ? `-${activeConciseDesc.target_reduction_pct}% tokens`
                : 'Standard'}
            </span>
          ) : null}
        </div>

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
          {conciseModes.map((m) => {
            const active = conciseMode === m.id
            return (
              <button
                key={m.id}
                type="button"
                disabled={saving}
                onClick={() => onUpdateConcise({ concise_mode: m.id })}
                className={cn(
                  'flex cursor-pointer items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-left transition-colors disabled:opacity-50',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--bg))] text-[var(--fg)]'
                    : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
                )}
              >
                <span className="text-[12.5px] font-medium">{m.label}</span>
                <span
                  className="font-mono text-[11px] tabular-nums"
                  style={active ? { color: 'var(--accent)' } : undefined}
                >
                  {m.target_reduction_pct > 0 ? `-${m.target_reduction_pct}%` : '0%'}
                </span>
              </button>
            )
          })}
        </div>
      </div>

      {/* 4. Dual Clickable Toggle Bento Tiles */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <BentoToggleTile
          icon={ShieldAlert}
          title="Auto-clarity"
          tag="Warnings"
          checked={autoClarityEnabled}
          disabled={saving}
          onToggle={() => onUpdateConcise({ auto_clarity: !autoClarityEnabled })}
        />
        <BentoToggleTile
          icon={ArrowDownToLine}
          title="Read-Less"
          tag="Tool output"
          checked={readLessEnabled}
          disabled={saving}
          onToggle={() => onUpdateConcise({ read_less: !readLessEnabled })}
        />
      </div>
    </div>
  )
}
