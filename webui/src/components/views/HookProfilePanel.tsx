/**
 * Hook Profiles (`minimal` | `standard` | `strict`) & Built-In Native Rust Quality-Gate Hooks panel.
 * Lets operators switch strictness at runtime and toggle individual zero-subprocess quality hooks
 * via `GET/PATCH /api/hooks`. Strictly inherits global 60/30/10 theme tokens.
 */
import { useCallback, useEffect, useState } from 'react'
import { ListChecks } from 'lucide-react'
import { api } from '@/lib/api'
import type { HookProfile, HookProfileStatus } from '@/lib/types'

const PROFILE_OPTIONS: ReadonlyArray<{ id: HookProfile; label: string; summary: string }> = [
  { id: 'minimal', label: 'Minimal', summary: 'Secret-leak pre-write block only' },
  { id: 'standard', label: 'Standard', summary: 'Secret guard + zero-subprocess diff hygiene' },
  { id: 'strict', label: 'Strict', summary: 'All Standard checks + debounced post-edit stack check' },
]

export function HookProfilePanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [status, setStatus] = useState<HookProfileStatus | null>(null)
  const [saving, setSaving] = useState(false)

  const load = useCallback(async () => {
    try {
      const res = await api<HookProfileStatus>('/api/hooks')
      setStatus(res)
    } catch (e: any) {
      toast(e?.message || 'Failed to load hook profile', 'error')
    }
  }, [toast])

  useEffect(() => {
    void load()
  }, [load])

  const setProfile = async (profile: HookProfile) => {
    setSaving(true)
    try {
      const updated = await api<HookProfileStatus>('/api/hooks', {
        method: 'PATCH',
        body: JSON.stringify({ profile }),
      })
      setStatus(updated)
      toast(`Hook profile switched to ${updated.configured_profile}`, 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to update hook profile', 'error')
    } finally {
      setSaving(false)
    }
  }

  const toggleHook = async (hookId: string, currentlyDisabled: boolean) => {
    setSaving(true)
    try {
      const body = currentlyDisabled ? { enable_hook: hookId } : { disable_hook: hookId }
      const updated = await api<HookProfileStatus>('/api/hooks', {
        method: 'PATCH',
        body: JSON.stringify(body),
      })
      setStatus(updated)
      toast(
        `${currentlyDisabled ? 'Enabled' : 'Disabled'} ${hookId}`,
        'info',
      )
    } catch (e: any) {
      toast(e?.message || 'Failed to toggle hook', 'error')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="z-surface-card flex flex-col gap-3 text-[12.5px]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <ListChecks size={15} style={{ color: 'var(--accent)' }} />
          <div>
            <div className="flex items-center gap-2">
              <strong className="text-[14px]">Hook Profiles &amp; Quality-Gate Hooks</strong>
              {status && (
                <span
                  className="rounded border px-1.5 py-0.5 font-mono text-[10.5px] uppercase"
                  style={{ borderColor: 'var(--accent)', color: 'var(--accent)' }}
                >
                  {status.effective_profile}
                </span>
              )}
            </div>
            <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">
              Native Rust lifecycle guards (overridable via{' '}
              <code className="font-mono">ZENKO_HOOK_PROFILE</code> &amp;{' '}
              <code className="font-mono">ZENKO_DISABLED_HOOKS</code>).
            </p>
          </div>
        </div>
        {status && (
          <div className="flex items-center gap-1.5">
            {PROFILE_OPTIONS.map((opt) => {
              const active = status.configured_profile === opt.id
              return (
                <button
                  key={opt.id}
                  type="button"
                  disabled={saving}
                  title={opt.summary}
                  onClick={() => void setProfile(opt.id)}
                  className="rounded-[var(--radius-sm)] border px-2.5 py-1 font-mono text-[11px] transition-colors"
                  style={{
                    borderColor: active ? 'var(--accent)' : 'var(--border)',
                    color: active ? 'var(--accent)' : 'var(--muted)',
                    background: active ? 'var(--bg)' : 'transparent',
                  }}
                >
                  {opt.label}
                </button>
              )
            })}
          </div>
        )}
      </div>

      {status?.env_profile_override && (
        <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[11px] text-[var(--muted)]">
          Active runtime env override: <code>ZENKO_HOOK_PROFILE={status.env_profile_override}</code>{' '}
          (saved config: <code>{status.configured_profile}</code>)
        </div>
      )}

      {status && (
        <div className="flex flex-col gap-1.5">
          {status.builtin_hooks.map((h) => {
            const envLocked = status.env_disabled_hooks.includes(h.id)
            const stateLabel = h.active ? 'active' : h.disabled ? 'disabled' : 'inactive'
            return (
              <div
                key={h.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <strong className="text-[12px] text-[var(--fg)]">{h.label}</strong>
                    <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                      {h.event}
                    </span>
                    <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                      {h.min_profile}+
                    </span>
                    <span
                      className="rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase"
                      style={{
                        borderColor: h.active ? 'var(--accent)' : 'var(--border)',
                        color: h.active ? 'var(--accent)' : 'var(--muted)',
                      }}
                    >
                      {stateLabel}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11px] text-[var(--muted)]">{h.description}</p>
                </div>
                <button
                  type="button"
                  disabled={saving || envLocked}
                  title={envLocked ? 'Disabled via ZENKO_DISABLED_HOOKS env var' : `Toggle ${h.id}`}
                  onClick={() => void toggleHook(h.id, h.disabled)}
                  className="z-btn z-btn-sm shrink-0 font-mono text-[11px]"
                >
                  {envLocked ? 'Env Off' : h.disabled ? 'Enable' : 'Disable'}
                </button>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
