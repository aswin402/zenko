import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  ChevronDown,
  ChevronUp,
  Cpu,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Square,
  Terminal,
  Trash2,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import type {
  LocalModelRuntimeConfig,
  LocalRuntimeSnapshot,
  LocalRuntimeStateKind,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import { SettingsBadge, SettingsSwitch } from './settingsPrimitives'

const STATUS_BADGE_META: Record<
  LocalRuntimeStateKind,
  { label: string; tone: 'accent' | 'neutral' }
> = {
  running: { label: 'Running', tone: 'accent' },
  attached: { label: 'Attached', tone: 'accent' },
  starting: { label: 'Starting…', tone: 'accent' },
  stopping: { label: 'Stopping…', tone: 'neutral' },
  failed: { label: 'Failed', tone: 'neutral' },
  stopped: { label: 'Stopped', tone: 'neutral' },
}

const COMMAND_PLACEHOLDER_BY_PROVIDER: Record<string, string> = {
  llama_cpp: 'lfm3 server 8080\n# or: llama-server -m ~/models/model.gguf -c 32768 --port 8080',
  ollama: 'ollama serve',
  custom: 'python3 -m vllm.entrypoints.openai.api_server --model ... --port 8000',
}

const IDLE_PRESET_VALUES = new Set(['0', '600', '1800', '3600'])

const IDLE_UNLOAD_OPTIONS = [
  { value: '0', label: 'Always on (24/7)', hint: 'Never unload' },
  { value: '600', label: '10 min idle' },
  { value: '1800', label: '30 min idle' },
  { value: '3600', label: '1 hour idle' },
  { value: 'custom', label: 'Custom seconds…' },
]

function formatIdlePolicy(secs: number): string {
  if (!secs || secs <= 0) return '24/7 Always On'
  if (secs % 3600 === 0) return `Idle ${secs / 3600}h`
  if (secs % 60 === 0) return `Idle ${secs / 60}m`
  return `Idle ${secs}s`
}

interface DraftForm {
  id: string
  label: string
  command: string
  base_url: string
  model_id: string
  working_dir: string
  health_path: string
  startup_timeout_secs: string
  idle_preset: string
  idle_custom_secs: string
  stop_on_switch: boolean
}

function createEmptyDraft(defaultBaseUrl: string): DraftForm {
  return {
    id: '',
    label: '',
    command: '',
    base_url: defaultBaseUrl,
    model_id: '',
    working_dir: '',
    health_path: '/health',
    startup_timeout_secs: '90',
    idle_preset: '0',
    idle_custom_secs: '1800',
    stop_on_switch: true,
  }
}

function draftFromEntry(entry: LocalModelRuntimeConfig): DraftForm {
  const idleStr = String(entry.idle_unload_secs ?? 0)
  const isPreset = IDLE_PRESET_VALUES.has(idleStr)
  return {
    id: entry.id,
    label: entry.label,
    command: entry.command,
    base_url: entry.base_url,
    model_id: entry.model_id,
    working_dir: entry.working_dir,
    health_path: entry.health_path || '/health',
    startup_timeout_secs: String(entry.startup_timeout_secs || 90),
    idle_preset: isPreset ? idleStr : 'custom',
    idle_custom_secs: isPreset ? '1800' : idleStr,
    stop_on_switch: entry.stop_on_switch ?? true,
  }
}

export function LocalRuntimesSection({
  providerKind,
  providerLabel,
  defaultBaseUrl,
  onRuntimeChanged,
  toast,
}: {
  providerKind: string
  providerLabel: string
  defaultBaseUrl: string
  onRuntimeChanged?: () => void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [snapshot, setSnapshot] = useState<LocalRuntimeSnapshot | null>(null)
  const [loading, setLoading] = useState(false)
  const [busyId, setBusyId] = useState<string | null>(null)
  const [stopping, setStopping] = useState(false)
  const [showForm, setShowForm] = useState(false)
  const [showLogs, setShowLogs] = useState(false)
  const [saving, setSaving] = useState(false)
  const [draft, setDraft] = useState<DraftForm>(() => createEmptyDraft(defaultBaseUrl))

  const fetchSnapshot = useCallback(async () => {
    setLoading(true)
    try {
      const data = await api<LocalRuntimeSnapshot>('/api/local-runtimes')
      setSnapshot(data)
    } catch {
      // ignore transient poll errors
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void fetchSnapshot()
  }, [fetchSnapshot])

  useEffect(() => {
    if (snapshot?.status !== 'starting' && snapshot?.status !== 'stopping') return
    const timer = window.setInterval(() => {
      void fetchSnapshot()
    }, 1200)
    return () => window.clearInterval(timer)
  }, [snapshot?.status, fetchSnapshot])

  const providerEntries = useMemo(() => {
    const all = snapshot?.entries || []
    return all.filter((e) => e.provider.toLowerCase() === providerKind.toLowerCase())
  }, [snapshot?.entries, providerKind])

  const activeStatus = snapshot?.status || 'stopped'
  const statusMeta = STATUS_BADGE_META[activeStatus] || STATUS_BADGE_META.stopped
  const isAnyActive = activeStatus === 'running' || activeStatus === 'attached' || activeStatus === 'starting'

  const openAddForm = () => {
    setDraft(createEmptyDraft(defaultBaseUrl))
    setShowForm(true)
  }

  const openEditForm = (entry: LocalModelRuntimeConfig) => {
    setDraft(draftFromEntry(entry))
    setShowForm(true)
  }

  const resolveIdleSecs = (form: DraftForm): number => {
    if (form.idle_preset === 'custom') {
      const parsed = Number.parseInt(form.idle_custom_secs, 10)
      return Number.isFinite(parsed) && parsed > 0 ? parsed : 0
    }
    const parsed = Number.parseInt(form.idle_preset, 10)
    return Number.isFinite(parsed) && parsed > 0 ? parsed : 0
  }

  const handleSave = async (activate: boolean) => {
    if (!draft.label.trim()) {
      toast('Enter a model label', 'error')
      return
    }
    if (!draft.command.trim()) {
      toast('Enter a start command or script', 'error')
      return
    }
    setSaving(true)
    if (activate) {
      toast(`Starting ${draft.label.trim()}…`, 'info')
    }
    try {
      const timeoutNum = Number.parseInt(draft.startup_timeout_secs, 10)
      const res = await api<{ ok: boolean; runtime?: LocalRuntimeSnapshot; error?: string }>(
        '/api/local-runtimes',
        {
          method: 'POST',
          body: JSON.stringify({
            id: draft.id.trim() || undefined,
            provider: providerKind,
            label: draft.label.trim(),
            command: draft.command.trim(),
            base_url: draft.base_url.trim() || defaultBaseUrl,
            model_id: draft.model_id.trim(),
            working_dir: draft.working_dir.trim(),
            health_path: draft.health_path.trim() || '/health',
            startup_timeout_secs:
              Number.isFinite(timeoutNum) && timeoutNum >= 5 ? timeoutNum : 90,
            idle_unload_secs: resolveIdleSecs(draft),
            stop_on_switch: draft.stop_on_switch,
            activate,
          }),
        },
      )
      if (res.runtime) setSnapshot(res.runtime)
      setShowForm(false)
      toast(
        activate ? `${draft.label.trim()} started & active` : `Saved ${draft.label.trim()}`,
        'success',
      )
      onRuntimeChanged?.()
    } catch (e: any) {
      void fetchSnapshot()
      setShowLogs(true)
      toast(e?.message || 'Failed to save local launcher', 'error')
    } finally {
      setSaving(false)
    }
  }

  const handleStart = async (entry: LocalModelRuntimeConfig) => {
    setBusyId(entry.id)
    toast(`Starting ${entry.label}…`, 'info')
    try {
      const res = await api<{ ok: boolean; runtime?: LocalRuntimeSnapshot }>(
        `/api/local-runtimes/${encodeURIComponent(entry.id)}/start`,
        {
          method: 'POST',
          body: JSON.stringify({ activate: true }),
        },
      )
      if (res.runtime) setSnapshot(res.runtime)
      toast(`${entry.label} ready`, 'success')
      onRuntimeChanged?.()
    } catch (e: any) {
      void fetchSnapshot()
      setShowLogs(true)
      toast(e?.message || `Failed to start ${entry.label}`, 'error')
    } finally {
      setBusyId(null)
    }
  }

  const handleStop = async () => {
    setStopping(true)
    try {
      const res = await api<{ ok: boolean; runtime?: LocalRuntimeSnapshot }>(
        '/api/local-runtimes/stop',
        { method: 'POST' },
      )
      if (res.runtime) setSnapshot(res.runtime)
      toast('Local model runtime stopped', 'info')
      onRuntimeChanged?.()
    } catch (e: any) {
      toast(e?.message || 'Failed to stop local runtime', 'error')
    } finally {
      setStopping(false)
    }
  }

  const handleDelete = async (entry: LocalModelRuntimeConfig) => {
    setBusyId(entry.id)
    try {
      const res = await api<{ ok: boolean; runtime?: LocalRuntimeSnapshot }>(
        `/api/local-runtimes/${encodeURIComponent(entry.id)}`,
        { method: 'DELETE' },
      )
      if (res.runtime) setSnapshot(res.runtime)
      if (draft.id === entry.id) setShowForm(false)
      toast(`Removed ${entry.label}`, 'info')
      onRuntimeChanged?.()
    } catch (e: any) {
      toast(e?.message || 'Failed to delete launcher', 'error')
    } finally {
      setBusyId(null)
    }
  }

  return (
    <section className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/55 px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2 text-[12.5px] font-semibold text-[var(--fg)]">
          <Cpu size={14} className="shrink-0 text-[var(--muted)]" />
          <span>Local Model Launchers</span>
          <span className="font-mono text-[11.5px] font-normal tabular-nums text-[var(--muted)]">
            {providerEntries.length}
          </span>
          {isAnyActive && snapshot?.active_label ? (
            <SettingsBadge
              label={
                snapshot.pid
                  ? `${statusMeta.label} · ${snapshot.active_label} (PID ${snapshot.pid})`
                  : `${statusMeta.label} · ${snapshot.active_label}`
              }
              tone={statusMeta.tone}
            />
          ) : (
            <SettingsBadge label={statusMeta.label} tone={statusMeta.tone} />
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={() => void fetchSnapshot()}
            disabled={loading}
            title="Refresh local runtime status"
            className="z-btn z-btn-ghost z-btn-icon h-7 w-7"
          >
            <RefreshCw size={12.5} className={cn(loading && 'animate-spin')} />
          </button>

          <button
            type="button"
            onClick={() => setShowLogs((v) => !v)}
            className="z-btn z-btn-ghost z-btn-sm h-7 px-2 text-[11.5px]"
          >
            <Terminal size={12} />
            <span>Logs</span>
            {showLogs ? <ChevronUp size={11.5} /> : <ChevronDown size={11.5} />}
          </button>

          {isAnyActive ? (
            <button
              type="button"
              disabled={stopping}
              onClick={() => void handleStop()}
              className="z-btn z-btn-secondary z-btn-sm h-7 px-2.5 text-[11.5px]"
            >
              <Square size={11} />
              <span>{stopping ? 'Stopping…' : snapshot?.managed ? 'Stop' : 'Detach'}</span>
            </button>
          ) : null}

          <button
            type="button"
            onClick={openAddForm}
            className="z-btn z-btn-primary z-btn-sm h-7 px-2.5 text-[11.5px]"
          >
            <Plus size={12} />
            <span>Add launcher</span>
          </button>
        </div>
      </div>

      <div className="flex flex-col gap-3 p-4">
        <p className="text-[11.5px] leading-relaxed text-[var(--muted)]">
          Add startup commands or scripts for <span className="text-[var(--fg)]">{providerLabel}</span>.
          Picking a model automatically stops the previous Zenko-managed server and starts the new
          one — staying warm 24/7 by default unless you configure an idle unload timeout.
        </p>

        {snapshot?.status === 'failed' && snapshot.last_error ? (
          <div className="rounded-[8px] border border-[color-mix(in_srgb,var(--accent)_40%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_8%,var(--bg))] px-3 py-2 text-[11.5px] text-[var(--fg)]">
            <span className="font-semibold text-[var(--accent)]">Last launch error: </span>
            <span className="font-mono">{snapshot.last_error}</span>
          </div>
        ) : null}

        {/* Configured Launcher List */}
        {providerEntries.length === 0 && !showForm ? (
          <div className="rounded-[8px] border border-dashed border-[var(--border)] px-3.5 py-5 text-center text-[12px] text-[var(--muted)]">
            No local launchers saved for {providerLabel} yet. Click{' '}
            <button
              type="button"
              onClick={openAddForm}
              className="font-medium text-[var(--accent)] hover:underline"
            >
              Add launcher
            </button>{' '}
            to configure a start script (e.g. <code className="font-mono">lfm3 server 8080</code>).
          </div>
        ) : providerEntries.length > 0 ? (
          <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[8px] border border-[var(--border)] bg-[var(--bg)]">
            {providerEntries.map((entry) => {
              const isEntryActive =
                isAnyActive &&
                snapshot?.active_entry_id?.toLowerCase() === entry.id.toLowerCase()
              const isBusy = busyId === entry.id
              const firstLine = entry.command.split('\n')[0] || entry.command
              return (
                <div
                  key={entry.id}
                  className={cn(
                    'flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5 transition-colors',
                    isEntryActive && 'bg-[color-mix(in_srgb,var(--accent)_6%,transparent)]',
                  )}
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[12.5px] font-medium text-[var(--fg)]">
                        {entry.label}
                      </span>
                      {isEntryActive ? (
                        <SettingsBadge
                          label={snapshot?.managed ? 'Running' : 'Attached'}
                          tone="accent"
                        />
                      ) : null}
                      <SettingsBadge
                        label={formatIdlePolicy(entry.idle_unload_secs)}
                        tone="neutral"
                      />
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 font-mono text-[11px] text-[var(--muted)]">
                      <span className="max-w-[340px] truncate text-[var(--fg)]/80" title={entry.command}>
                        $ {firstLine}
                      </span>
                      <span>·</span>
                      <span>{entry.base_url}</span>
                      {entry.model_id ? (
                        <>
                          <span>·</span>
                          <span className="max-w-[220px] truncate" title={entry.model_id}>
                            {entry.model_id.split('/').pop()}
                          </span>
                        </>
                      ) : null}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    {isEntryActive ? (
                      <button
                        type="button"
                        disabled={stopping || isBusy}
                        onClick={() => void handleStop()}
                        className="z-btn z-btn-secondary z-btn-sm h-7 px-2.5 text-[11.5px]"
                      >
                        <Square size={11} />
                        <span>{snapshot?.managed ? 'Stop' : 'Detach'}</span>
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={isBusy || saving}
                        onClick={() => void handleStart(entry)}
                        className="z-btn z-btn-primary z-btn-sm h-7 px-2.5 text-[11.5px]"
                      >
                        <Play size={11} />
                        <span>{isBusy ? 'Starting…' : 'Start & Use'}</span>
                      </button>
                    )}

                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => openEditForm(entry)}
                      title={`Edit ${entry.label}`}
                      className="z-btn z-btn-ghost z-btn-icon h-7 w-7"
                    >
                      <Pencil size={12} />
                    </button>

                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => void handleDelete(entry)}
                      title={`Delete ${entry.label}`}
                      className="z-btn z-btn-ghost z-btn-icon h-7 w-7 text-[var(--muted)] hover:text-[var(--destructive)]"
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                </div>
              )
            })}
          </div>
        ) : null}

        {/* Inline Add / Edit Form */}
        {showForm ? (
          <div className="flex flex-col gap-3 rounded-[10px] border border-[var(--border)] bg-[var(--bg)] p-3.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12px] font-semibold text-[var(--fg)]">
                {draft.id ? 'Edit Local Launcher' : 'New Local Launcher'}
              </span>
              <button
                type="button"
                onClick={() => setShowForm(false)}
                className="z-btn z-btn-ghost z-btn-icon h-6.5 w-6.5"
                aria-label="Close launcher form"
              >
                <X size={13} />
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <label className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">Model Label</span>
                <input
                  type="text"
                  value={draft.label}
                  onChange={(e) => setDraft((d) => ({ ...d, label: e.target.value }))}
                  placeholder="e.g. LFM3 1.7B"
                  className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Loopback Base URL
                </span>
                <input
                  type="text"
                  value={draft.base_url}
                  onChange={(e) => setDraft((d) => ({ ...d, base_url: e.target.value }))}
                  placeholder={defaultBaseUrl}
                  className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                />
              </label>
            </div>

            <label className="flex flex-col gap-1">
              <div className="flex items-baseline justify-between gap-2">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Start Command / Script
                </span>
                <span className="text-[10.5px] text-[var(--muted)]">
                  Runs in its own process group; ~/.local/bin included
                </span>
              </div>
              <textarea
                rows={3}
                value={draft.command}
                onChange={(e) => setDraft((d) => ({ ...d, command: e.target.value }))}
                placeholder={
                  COMMAND_PLACEHOLDER_BY_PROVIDER[providerKind] ||
                  COMMAND_PLACEHOLDER_BY_PROVIDER.llama_cpp
                }
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
              />
            </label>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <label className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Model ID <span className="font-normal text-[var(--muted)]">(optional)</span>
                </span>
                <input
                  type="text"
                  value={draft.model_id}
                  onChange={(e) => setDraft((d) => ({ ...d, model_id: e.target.value }))}
                  placeholder="Auto-detect from /v1/models"
                  className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Working Dir <span className="font-normal text-[var(--muted)]">(optional)</span>
                </span>
                <input
                  type="text"
                  value={draft.working_dir}
                  onChange={(e) => setDraft((d) => ({ ...d, working_dir: e.target.value }))}
                  placeholder="~/llama.cpp"
                  className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
                />
              </label>

              <label className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Startup Timeout (s)
                </span>
                <input
                  type="number"
                  min={5}
                  max={600}
                  value={draft.startup_timeout_secs}
                  onChange={(e) =>
                    setDraft((d) => ({ ...d, startup_timeout_secs: e.target.value }))
                  }
                  className="h-8.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 font-mono text-[12px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
                />
              </label>
            </div>

            <div className="grid grid-cols-1 items-end gap-3 sm:grid-cols-2">
              <div className="flex flex-col gap-1">
                <span className="text-[11.5px] font-medium text-[var(--fg)]">
                  Inactivity Auto-Unload
                </span>
                <div className="flex items-center gap-2">
                  <div className="min-w-0 flex-1">
                    <ZenkoSelect
                      ariaLabel="Inactivity auto-unload policy"
                      value={draft.idle_preset}
                      onChange={(next) => setDraft((d) => ({ ...d, idle_preset: next }))}
                      className="h-8.5 py-0 text-[12px]"
                      options={IDLE_UNLOAD_OPTIONS}
                    />
                  </div>
                  {draft.idle_preset === 'custom' ? (
                    <input
                      type="number"
                      min={60}
                      max={86400}
                      value={draft.idle_custom_secs}
                      onChange={(e) =>
                        setDraft((d) => ({ ...d, idle_custom_secs: e.target.value }))
                      }
                      aria-label="Custom idle unload seconds"
                      className="h-8.5 w-24 shrink-0 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 font-mono text-[12px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  ) : null}
                </div>
              </div>

              <label className="flex h-8.5 cursor-pointer items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 text-[12px] text-[var(--fg)]">
                <span>Stop previous model on switch</span>
                <SettingsSwitch
                  label="Stop previous model on switch"
                  checked={draft.stop_on_switch}
                  onToggle={() => setDraft((d) => ({ ...d, stop_on_switch: !d.stop_on_switch }))}
                />
              </label>
            </div>

            <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border)] pt-3">
              <button
                type="button"
                disabled={saving}
                onClick={() => setShowForm(false)}
                className="z-btn z-btn-ghost z-btn-sm"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSave(false)}
                className="z-btn z-btn-secondary z-btn-sm"
              >
                {saving ? 'Saving…' : 'Save'}
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleSave(true)}
                className="z-btn z-btn-primary z-btn-sm"
              >
                <Play size={11.5} />
                <span>{saving ? 'Starting…' : 'Save & Start'}</span>
              </button>
            </div>
          </div>
        ) : null}

        {/* Collapsible Live Process Output Logs */}
        {showLogs ? (
          <div className="overflow-hidden rounded-[8px] border border-[var(--border)] bg-[var(--bg)]">
            <div className="flex items-center justify-between border-b border-[var(--border)] px-3 py-1.5 text-[11px] text-[var(--muted)]">
              <span className="font-mono">
                Runtime Output ({snapshot?.log_tail?.length || 0} lines)
              </span>
              <button
                type="button"
                onClick={() => void fetchSnapshot()}
                className="text-[var(--fg)] hover:text-[var(--accent)]"
              >
                Refresh
              </button>
            </div>
            <pre className="max-h-48 overflow-auto p-3 font-mono text-[11px] leading-relaxed text-[var(--muted)]">
              {snapshot?.log_tail && snapshot.log_tail.length > 0
                ? snapshot.log_tail.join('\n')
                : 'No runtime output yet.'}
            </pre>
          </div>
        ) : null}
      </div>
    </section>
  )
}
