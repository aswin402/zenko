import { useEffect, useState } from 'react'
import {
  AlertTriangle,
  Bell,
  BellOff,
  BookOpen,
  CheckCircle2,
  CircleHelp,
  MessageSquare,
  Network,
  Send,
  ShieldCheck,
  SlidersHorizontal,
  Workflow,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import type { ToastNotificationsConfig } from '@/lib/types'
import { cn } from '@/lib/utils'
import { SettingsSwitch } from './settingsPrimitives'

/**
 * Style 2 — Borderless Hairline List (Linear / macOS System Settings aesthetic)
 * Zero card boxes around groups: open canvas with full-bleed hairline dividers,
 * 30px rounded icon wells per row, and high-contrast monochrome preset pills.
 */

export const DEFAULT_TOAST_NOTIFICATIONS: ToastNotificationsConfig = {
  enabled: true,
  turn_completed: false,
  task_completed: true,
  clarifications: true,
  approvals: true,
  skills_workflows: true,
  memory_graph: true,
  research_vault: true,
  system_actions: true,
  errors: true,
}

type ToastCategoryKey = Exclude<keyof ToastNotificationsConfig, 'enabled'>
type ToastPreset = 'default' | 'essential' | 'mute'

interface ToastToggleItem {
  key: ToastCategoryKey
  label: string
  icon: LucideIcon
}

const PRESET_OPTIONS: ReadonlyArray<{ id: ToastPreset; label: string; icon: LucideIcon }> = [
  { id: 'default', label: 'Default', icon: Bell },
  { id: 'essential', label: 'Essential', icon: ShieldCheck },
  { id: 'mute', label: 'Muted', icon: BellOff },
]

const AGENT_TOGGLES: readonly ToastToggleItem[] = [
  { key: 'approvals', label: 'Tool approvals', icon: ShieldCheck },
  { key: 'clarifications', label: 'Clarifying questions', icon: CircleHelp },
  { key: 'task_completed', label: 'Task completed', icon: CheckCircle2 },
  { key: 'turn_completed', label: 'Reply finished', icon: MessageSquare },
  { key: 'skills_workflows', label: 'Skills & workflows', icon: Workflow },
  { key: 'memory_graph', label: 'Memory & graph', icon: Network },
  { key: 'research_vault', label: 'Research vault', icon: BookOpen },
]

const SYSTEM_TOGGLES: readonly ToastToggleItem[] = [
  { key: 'errors', label: 'Errors & interruptions', icon: AlertTriangle },
  { key: 'system_actions', label: 'Settings & actions', icon: SlidersHorizontal },
]

function detectPreset(cfg: ToastNotificationsConfig): ToastPreset {
  if (!cfg.enabled) return 'mute'
  if (
    cfg.approvals &&
    cfg.clarifications &&
    cfg.task_completed &&
    cfg.errors &&
    !cfg.turn_completed &&
    !cfg.skills_workflows &&
    !cfg.memory_graph &&
    !cfg.research_vault &&
    !cfg.system_actions
  ) {
    return 'essential'
  }
  return 'default'
}

function HairlineToggleRow({
  item,
  checked,
  disabled,
  onToggle,
}: {
  item: ToastToggleItem
  checked: boolean
  disabled: boolean
  onToggle: () => void
}) {
  const Icon = item.icon
  return (
    <div
      className={cn(
        'flex items-center justify-between gap-4 py-3 transition-opacity',
        disabled && 'opacity-45',
      )}
    >
      <div className="flex min-w-0 items-center gap-3">
        <span
          className={cn(
            'flex h-7.5 w-7.5 shrink-0 items-center justify-center rounded-[8px] border transition-colors',
            checked && !disabled
              ? 'border-[var(--border-strong)] bg-[var(--surface)] text-[var(--fg)]'
              : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]',
          )}
        >
          <Icon size={14} strokeWidth={1.85} />
        </span>
        <span className="truncate text-[13.5px] font-medium text-[var(--fg)]">{item.label}</span>
      </div>
      <SettingsSwitch
        label={item.label}
        checked={checked}
        disabled={disabled}
        onToggle={onToggle}
      />
    </div>
  )
}

export function ToastSettingsPanel({
  initialConfig,
  onConfigUpdated,
  toast,
}: {
  initialConfig?: Partial<ToastNotificationsConfig>
  onConfigUpdated?: (next: ToastNotificationsConfig) => void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<ToastNotificationsConfig>(() => ({
    ...DEFAULT_TOAST_NOTIFICATIONS,
    ...(initialConfig || {}),
  }))
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    let active = true
    api<{ config?: Partial<ToastNotificationsConfig> }>('/api/notifications/config')
      .then((res) => {
        if (!active || !res?.config) return
        const merged = { ...DEFAULT_TOAST_NOTIFICATIONS, ...res.config }
        setCfg(merged)
        onConfigUpdated?.(merged)
      })
      .catch(() => {})
    return () => {
      active = false
    }
  }, [])

  const savePatch = async (patch: Partial<ToastNotificationsConfig>) => {
    const optimistic = { ...cfg, ...patch }
    setCfg(optimistic)
    onConfigUpdated?.(optimistic)
    setSaving(true)
    try {
      const res = await api<{ ok?: boolean; config?: ToastNotificationsConfig }>(
        '/api/notifications/config',
        {
          method: 'PATCH',
          body: JSON.stringify(patch),
        },
      )
      if (res?.config) {
        const merged = { ...DEFAULT_TOAST_NOTIFICATIONS, ...res.config }
        setCfg(merged)
        onConfigUpdated?.(merged)
      }
    } catch (e: any) {
      toast(e?.message || 'Failed to save', 'error')
    } finally {
      setSaving(false)
    }
  }

  const applyPreset = (preset: ToastPreset) => {
    if (preset === 'mute') {
      void savePatch({ enabled: false })
    } else if (preset === 'essential') {
      void savePatch({
        ...DEFAULT_TOAST_NOTIFICATIONS,
        enabled: true,
        turn_completed: false,
        task_completed: true,
        clarifications: true,
        approvals: true,
        skills_workflows: false,
        memory_graph: false,
        research_vault: false,
        system_actions: false,
        errors: true,
      })
    } else {
      void savePatch(DEFAULT_TOAST_NOTIFICATIONS)
    }
  }

  const activePreset = detectPreset(cfg)

  return (
    <div data-slot="toast-settings-panel" className="flex flex-col gap-7">
      {/* Monochrome Floating Preset Pill Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div
          role="tablist"
          aria-label="Notification preset"
          className="inline-flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface)] p-1"
        >
          {PRESET_OPTIONS.map((opt) => {
            const Icon = opt.icon
            const active = activePreset === opt.id
            return (
              <button
                key={opt.id}
                type="button"
                role="tab"
                aria-selected={active}
                disabled={saving}
                onClick={() => applyPreset(opt.id)}
                className={cn(
                  'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full px-3 text-[12px] font-medium transition-colors disabled:opacity-50',
                  active
                    ? 'bg-[var(--fg)] text-[var(--bg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <Icon size={12.5} />
                <span>{opt.label}</span>
              </button>
            )
          })}
        </div>

        <button
          type="button"
          onClick={() => toast('Sample notification', 'info')}
          className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-transparent px-3 text-[12px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
        >
          <Send size={12} />
          <span>Test</span>
        </button>
      </div>

      {/* Borderless Hairline Agent List */}
      <section className="flex flex-col">
        <div className="border-b border-[var(--border)] pb-2 text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
          Agent
        </div>
        <div className="divide-y divide-[var(--border)]">
          {AGENT_TOGGLES.map((item) => (
            <HairlineToggleRow
              key={item.key}
              item={item}
              checked={cfg[item.key]}
              disabled={!cfg.enabled || saving}
              onToggle={() => void savePatch({ [item.key]: !cfg[item.key] })}
            />
          ))}
        </div>
      </section>

      {/* Borderless Hairline System List */}
      <section className="flex flex-col">
        <div className="border-b border-[var(--border)] pb-2 text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
          System
        </div>
        <div className="divide-y divide-[var(--border)]">
          {SYSTEM_TOGGLES.map((item) => (
            <HairlineToggleRow
              key={item.key}
              item={item}
              checked={cfg[item.key]}
              disabled={!cfg.enabled || saving}
              onToggle={() => void savePatch({ [item.key]: !cfg[item.key] })}
            />
          ))}
        </div>
      </section>
    </div>
  )
}
