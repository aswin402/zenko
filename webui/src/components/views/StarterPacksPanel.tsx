/**
 * Auto-Active Stack Packs Status & Optional Fork/Customize Drawer.
 * Detected workspace stacks are ALREADY active virtually inside Zenko's orchestrator
 * with zero manual install; this panel provides live visibility and an optional
 * Fork-to-Workspace action if an operator wants to edit a built-in pack's rules.
 * Strictly inherits global 60/30/10 theme tokens.
 */
import { useCallback, useEffect, useState } from 'react'
import { Check, Download, GitBranch, Layers, RefreshCw } from 'lucide-react'
import { api } from '@/lib/api'
import type { StarterPackRecommendationReport } from '@/lib/types'

type SelectiveScope = 'full' | 'skills_only' | 'workflows_only'

const SCOPE_OPTIONS: ReadonlyArray<{ id: SelectiveScope; label: string }> = [
  { id: 'full', label: 'Full Pack' },
  { id: 'skills_only', label: 'Skills Only' },
  { id: 'workflows_only', label: 'Workflows Only' },
]

export function StarterPacksPanel({
  toast,
  onInstalled,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
  onInstalled?: () => Promise<void> | void
}) {
  const [report, setReport] = useState<StarterPackRecommendationReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [installingId, setInstallingId] = useState<string | null>(null)
  const [scope, setScope] = useState<SelectiveScope>('full')
  const [activateOnInstall, setActivateOnInstall] = useState(false)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const res = await api<StarterPackRecommendationReport>('/api/packs/recommend')
      setReport(res)
    } catch (e: any) {
      toast(e?.message || 'Failed to scan starter packs', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  useEffect(() => {
    void load()
  }, [load])

  const handleInstall = async (packId: string) => {
    setInstallingId(packId)
    try {
      const res = await api<{
        pack_name: string
        staged_as_draft: boolean
        imported_skills: number
        imported_workflows: number
        rejected?: Array<{ kind: string; slug: string; reason: string }>
      }>('/api/packs/install', {
        method: 'POST',
        body: JSON.stringify({
          pack_id: packId,
          skills_only: scope === 'skills_only',
          workflows_only: scope === 'workflows_only',
          workspace_scope: true,
          activate: activateOnInstall,
        }),
      })
      const mode = res.staged_as_draft ? 'Draft' : 'Active'
      toast(
        `Forked ${res.pack_name} to workspace (${mode}: ${res.imported_skills} skill, ${res.imported_workflows} workflow)`,
        'success',
      )
      await load()
      await onInstalled?.()
    } catch (e: any) {
      toast(e?.message || `Failed to install ${packId}`, 'error')
    } finally {
      setInstallingId(null)
    }
  }

  return (
    <div className="flex flex-col gap-3 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 text-[12px]">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <Layers size={14} style={{ color: 'var(--accent)' }} />
          <strong className="text-[13px] text-[var(--fg)]">Auto-Active Stack Packs</strong>
          {report && report.detected_stacks.length > 0 && (
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              auto-active: {report.detected_stacks.join(', ')} (zero setup needed)
            </span>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {SCOPE_OPTIONS.map((opt) => {
            const active = scope === opt.id
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => setScope(opt.id)}
                className="rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] transition-colors"
                style={{
                  borderColor: active ? 'var(--accent)' : 'var(--border)',
                  color: active ? 'var(--accent)' : 'var(--muted)',
                }}
              >
                {opt.label}
              </button>
            )
          })}
          <button
            type="button"
            onClick={() => setActivateOnInstall((v) => !v)}
            className="rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] transition-colors"
            style={{
              borderColor: activateOnInstall ? 'var(--accent)' : 'var(--border)',
              color: activateOnInstall ? 'var(--accent)' : 'var(--muted)',
            }}
            title="Toggle whether installed packs stage safely as Draft (default) or activate immediately"
          >
            {activateOnInstall ? 'Mode: Active' : 'Mode: Draft'}
          </button>
          <button
            type="button"
            disabled={loading}
            onClick={() => void load()}
            className="z-btn z-btn-ghost z-btn-sm"
            title="Re-detect workspace stacks"
          >
            <RefreshCw size={11} className={loading ? 'animate-spin' : ''} />
          </button>
        </div>
      </div>

      {report && (
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {report.packs.map((pack) => {
            const busy = installingId === pack.id
            const badgeText = pack.already_installed
              ? 'CUSTOMIZED'
              : pack.auto_active
                ? 'AUTO-ACTIVE'
                : 'OPTIONAL'
            const badgeColor =
              pack.auto_active || pack.already_installed ? 'var(--accent)' : 'var(--muted)'
            const actionLabel = busy
              ? 'Saving…'
              : pack.already_installed
                ? 'Reset Fork'
                : pack.auto_active
                  ? 'Fork to Edit'
                  : 'Add Pack'
            return (
              <div
                key={pack.id}
                className="flex flex-col justify-between gap-2 rounded-[var(--radius-sm)] border bg-[var(--surface)] p-2.5"
                style={{
                  borderColor: pack.auto_active ? 'var(--accent)' : 'var(--border)',
                }}
              >
                <div className="flex flex-col gap-1">
                  <div className="flex flex-wrap items-center justify-between gap-1.5">
                    <div className="flex items-center gap-1.5">
                      <strong className="text-[12.5px] text-[var(--fg)]">{pack.name}</strong>
                      <code className="font-mono text-[10px] text-[var(--muted)]">{pack.id}</code>
                    </div>
                    <span
                      className="rounded border px-1.5 py-0.5 font-mono text-[9.5px] font-semibold"
                      style={{ borderColor: badgeColor, color: badgeColor }}
                    >
                      {badgeText}
                    </span>
                  </div>
                  <p className="text-[11px] text-[var(--muted)]">{pack.tagline}</p>
                  {pack.matched_markers.length > 0 && (
                    <div className="font-mono text-[10px] text-[var(--muted)]">
                      matched: {pack.matched_markers.join(', ')}
                    </div>
                  )}
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
                  <div className="flex flex-wrap items-center gap-1 font-mono text-[10px] text-[var(--muted)]">
                    {pack.skill_slugs.map((s) => (
                      <span
                        key={s}
                        className="rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5"
                      >
                        skill:{s}
                      </span>
                    ))}
                    {pack.workflow_slugs.map((w) => (
                      <span
                        key={w}
                        className="flex items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5"
                      >
                        <GitBranch size={9.5} />
                        {w}
                      </span>
                    ))}
                  </div>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleInstall(pack.id)}
                    className="z-btn z-btn-sm shrink-0 font-mono text-[10.5px]"
                    title={
                      pack.auto_active
                        ? 'Already auto-active in the orchestrator — click only if you want an editable workspace copy'
                        : 'Add this optional stack pack to your workspace'
                    }
                  >
                    {pack.auto_active || pack.already_installed ? (
                      <Check size={11} />
                    ) : (
                      <Download size={11} />
                    )}
                    {actionLabel}
                  </button>
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
