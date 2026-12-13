import { useEffect, useState } from 'react'
import { Bell, BellOff, Check, RotateCcw, Sparkles } from 'lucide-react'
import { api } from '@/lib/api'
import type { ToastNotificationsConfig } from '@/lib/types'
import { cn } from '@/lib/utils'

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

const TOAST_TOGGLE_ITEMS: ReadonlyArray<{
  key: ToastCategoryKey
  label: string
  description: string
  group: 'agent' | 'workspace'
}> = [
  {
    key: 'turn_completed',
    label: 'Agent Finished Thinking / Reply',
    description:
      'Show a toast every time the agent finishes thinking and completes a normal chat reply (off by default).',
    group: 'agent',
  },
  {
    key: 'task_completed',
    label: 'Session Task Completed',
    description: 'Notify when a tracked item in Session Tasks transitions to completed.',
    group: 'agent',
  },
  {
    key: 'clarifications',
    label: 'Clarifying Questions',
    description: 'Notify when the agent pauses to ask you a clarifying question.',
    group: 'agent',
  },
  {
    key: 'approvals',
    label: 'Tool Approval Required',
    description: 'Notify when a shell command or edit needs explicit permission.',
    group: 'agent',
  },
  {
    key: 'skills_workflows',
    label: 'Skills, Workflows & Loops',
    description: 'Notify when the agent runs, creates, updates, or deletes skills and workflows.',
    group: 'agent',
  },
  {
    key: 'memory_graph',
    label: 'Memory & Knowledge Graph',
    description: 'Notify when long-term memory entries or knowledge graph nodes are updated.',
    group: 'agent',
  },
  {
    key: 'research_vault',
    label: 'Research Vault',
    description: 'Notify when research dossiers are saved, updated, or recalled.',
    group: 'agent',
  },
  {
    key: 'system_actions',
    label: 'Workspace & UI Actions',
    description: 'Confirm model switches, theme changes, ZMode toggles, steering, and saved settings.',
    group: 'workspace',
  },
  {
    key: 'errors',
    label: 'Errors & Interruptions',
    description: 'Alert on provider errors, failed API requests, or interrupted agent turns.',
    group: 'workspace',
  },
]

function ToastToggleRow({
  label,
  description,
  checked,
  disabled,
  onToggle,
}: {
  label: string
  description: string
  checked: boolean
  disabled?: boolean
  onToggle: () => void
}) {
  return (
    <div
      className={cn(
        'flex items-center justify-between gap-4 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-2.5 transition-opacity',
        disabled && 'opacity-50',
      )}
    >
      <div className="min-w-0 flex-1">
        <div className="text-[12.5px] font-medium text-[var(--fg)]">{label}</div>
        <div className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">{description}</div>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        onClick={onToggle}
        className="relative inline-flex h-5.5 w-10 shrink-0 cursor-pointer items-center rounded-full border transition-colors disabled:cursor-not-allowed"
        style={{
          backgroundColor: checked ? 'var(--accent)' : 'var(--bg)',
          borderColor: checked ? 'var(--accent)' : 'var(--border)',
        }}
      >
        <span
          className={cn(
            'inline-block h-3.5 w-3.5 rounded-full bg-[var(--primary-fg)] shadow-xs transition-transform',
            checked ? 'translate-x-5' : 'translate-x-1',
          )}
        />
      </button>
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

  const savePatch = async (patch: Partial<ToastNotificationsConfig>, silent = true) => {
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
      if (!silent) toast('Toast notification preferences saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save toast preferences', 'error')
    } finally {
      setSaving(false)
    }
  }

  const enabledCount = TOAST_TOGGLE_ITEMS.filter((i) => cfg[i.key]).length

  return (
    <div data-slot="toast-settings-panel" className="flex flex-col gap-5">
      {/* Master Switch + Quick Presets */}
      <div className="z-card flex flex-col gap-3.5 p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <span
              className="flex size-8 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]"
              style={{ color: cfg.enabled ? 'var(--accent)' : 'var(--muted)' }}
            >
              {cfg.enabled ? <Bell size={15} /> : <BellOff size={15} />}
            </span>
            <div>
              <div className="text-[13.5px] font-semibold text-[var(--fg)]">
                WebUI Toast Notifications
              </div>
              <div className="text-[11.5px] text-[var(--muted)]">
                {cfg.enabled
                  ? `${enabledCount} of ${TOAST_TOGGLE_ITEMS.length} notification categories active`
                  : 'All toast popups muted globally'}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={saving}
              onClick={() =>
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
              }
              className="z-btn z-btn-secondary z-btn-sm"
            >
              Essential Only
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => void savePatch(DEFAULT_TOAST_NOTIFICATIONS)}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              <RotateCcw size={12} /> Defaults
            </button>
            <button
              type="button"
              onClick={() => toast('Sample Zenko toast notification', 'info')}
              className="z-btn z-btn-secondary z-btn-sm"
            >
              <Sparkles size={12} /> Test Toast
            </button>
          </div>
        </div>

        <ToastToggleRow
          label="Enable Toast Notifications (Master Switch)"
          description="Turn off to silence every toast notification across the entire WebUI."
          checked={cfg.enabled}
          disabled={saving}
          onToggle={() => void savePatch({ enabled: !cfg.enabled })}
        />
      </div>

      {/* Agent & Tool Activity Toasts */}
      <div className="z-card flex flex-col gap-2.5 p-4">
        <div className="mb-1 flex items-center justify-between">
          <div>
            <h3 className="text-[13px] font-semibold text-[var(--fg)]">
              Agent &amp; Tool Notifications
            </h3>
            <p className="text-[11.5px] text-[var(--muted)]">
              Control live popups emitted while Zenko thinks, runs tools, updates memory, or completes tasks.
            </p>
          </div>
          {saving ? (
            <span className="font-mono text-[10.5px] text-[var(--muted)]">Saving…</span>
          ) : (
            <span className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--muted)]">
              <Check size={11} style={{ color: 'var(--accent)' }} /> Synced
            </span>
          )}
        </div>
        {TOAST_TOGGLE_ITEMS.filter((item) => item.group === 'agent').map((item) => (
          <ToastToggleRow
            key={item.key}
            label={item.label}
            description={item.description}
            checked={cfg[item.key]}
            disabled={!cfg.enabled || saving}
            onToggle={() => void savePatch({ [item.key]: !cfg[item.key] })}
          />
        ))}
      </div>

      {/* Workspace & System Toasts */}
      <div className="z-card flex flex-col gap-2.5 p-4">
        <div className="mb-1">
          <h3 className="text-[13px] font-semibold text-[var(--fg)]">
            Workspace &amp; Error Alerts
          </h3>
          <p className="text-[11.5px] text-[var(--muted)]">
            Control UI action confirmations and error banners.
          </p>
        </div>
        {TOAST_TOGGLE_ITEMS.filter((item) => item.group === 'workspace').map((item) => (
          <ToastToggleRow
            key={item.key}
            label={item.label}
            description={item.description}
            checked={cfg[item.key]}
            disabled={!cfg.enabled || saving}
            onToggle={() => void savePatch({ [item.key]: !cfg[item.key] })}
          />
        ))}
      </div>
    </div>
  )
}
