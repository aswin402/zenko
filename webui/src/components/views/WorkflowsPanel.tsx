import { useCallback, useEffect, useRef, useState } from 'react'
import {
  Activity,
  Archive,
  Check,
  Copy,
  Download,
  GitBranch,
  History,
  Layers,
  Pencil,
  PlayIcon,
  Plus,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Upload,
} from 'lucide-react'
import { api } from '@/lib/api'
import type {
  ContextOutcomeRecord,
  ModelReliabilityRecord,
  SelfImprovementEvalReport,
  SkillLiftVerdict,
  SkillOverlapRecommendation,
  WorkflowRunRecord,
  WorkflowSpec,
  WorkflowTelemetry,
  WorkflowVersionSnapshot,
} from '@/lib/types'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { StarterPacksPanel } from './StarterPacksPanel'
import { WorkflowEditorModal } from './WorkflowEditorModal'

type WorkflowEntry = [WorkflowSpec, WorkflowTelemetry]

const SKILL_LIFT_VERDICT_STYLE: Record<
  SkillLiftVerdict,
  { label: string; color: string; border: string }
> = {
  positive_lift: { label: 'LIFT +', color: 'var(--accent)', border: 'var(--accent)' },
  neutral: { label: 'NEUTRAL', color: 'var(--fg)', border: 'var(--border)' },
  negative_lift: { label: 'DRAG −', color: 'var(--destructive)', border: 'var(--destructive)' },
  insufficient_data: { label: 'WARMING', color: 'var(--muted)', border: 'var(--border)' },
}

const OVERLAP_REC_STYLE: Record<
  SkillOverlapRecommendation,
  { label: string; color: string; border: string }
> = {
  merge_into_existing: { label: 'MERGE', color: 'var(--accent)', border: 'var(--accent)' },
  review_overlap: { label: 'REVIEW', color: 'var(--fg)', border: 'var(--border)' },
  distinct: { label: 'DISTINCT', color: 'var(--muted)', border: 'var(--border)' },
}

export function WorkflowsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [items, setItems] = useState<WorkflowEntry[]>([])
  const [runs, setRuns] = useState<WorkflowRunRecord[]>([])
  const [outcomes, setOutcomes] = useState<ContextOutcomeRecord[]>([])
  const [modelRel, setModelRel] = useState<ModelReliabilityRecord[]>([])
  const [loading, setLoading] = useState(false)
  const [goalInput, setGoalInput] = useState('')
  const [runningSlug, setRunningSlug] = useState<string | null>(null)
  const [lastRun, setLastRun] = useState<WorkflowRunRecord | null>(null)
  const [editorState, setEditorState] = useState<{
    mode: 'create' | 'edit' | 'fork'
    workflow?: WorkflowSpec
  } | null>(null)
  const [evalReport, setEvalReport] = useState<SelfImprovementEvalReport | null>(null)
  const [evalRunning, setEvalRunning] = useState(false)
  const [packBusy, setPackBusy] = useState(false)
  const [starterPacksOpen, setStarterPacksOpen] = useState(false)
  const [historySlug, setHistorySlug] = useState<string | null>(null)
  const [snapshotsBySlug, setSnapshotsBySlug] = useState<Record<string, WorkflowVersionSnapshot[]>>({})
  const packInputRef = useRef<HTMLInputElement | null>(null)

  const refresh = useCallback(async () => {
    setLoading(true)
    try {
      const [wfRes, runRes, outRes, relRes] = await Promise.all([
        api<{ workflows: WorkflowEntry[] }>('/api/workflows'),
        api<{ runs: WorkflowRunRecord[] }>('/api/workflows/runs?limit=8'),
        api<{ outcomes: ContextOutcomeRecord[] }>('/api/context/outcomes?limit=12'),
        api<{ models: ModelReliabilityRecord[] }>('/api/models/reliability?limit=16'),
      ])
      setItems(wfRes.workflows ?? [])
      setRuns(runRes.runs ?? [])
      setOutcomes(outRes.outcomes ?? [])
      setModelRel(relRes.models ?? [])
    } catch (e: any) {
      toast(e?.message || 'Failed to load workflows & outcomes', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  const handleExportPack = useCallback(async () => {
    setPackBusy(true)
    try {
      const pack = await api<Record<string, unknown>>('/api/packs/export', {
        method: 'POST',
        body: JSON.stringify({}),
      })
      const packName = typeof pack.name === 'string' && pack.name.trim() ? pack.name.trim() : 'zenko-pack'
      const blob = new Blob([JSON.stringify(pack, null, 2)], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = `${packName}.zenko-pack.json`
      document.body.appendChild(a)
      a.click()
      a.remove()
      URL.revokeObjectURL(url)
      toast(`Exported secret-scrubbed pack ${packName}.zenko-pack.json`, 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to export capability pack', 'error')
    } finally {
      setPackBusy(false)
    }
  }, [toast])

  const handleImportPackFile = useCallback(
    async (file: File) => {
      setPackBusy(true)
      try {
        const text = await file.text()
        const pack = JSON.parse(text)
        const report = await api<{
          pack_name: string
          imported_workflows: number
          imported_skills: number
          imported_okf: number
          imported_research_topics: number
          rejected?: Array<{ kind: string; slug: string; reason: string }>
        }>('/api/packs/import', {
          method: 'POST',
          body: JSON.stringify({ pack, workspace_scope: true, activate: false }),
        })
        const rejectedCount = report.rejected?.length ?? 0
        toast(
          `Imported ${report.pack_name} as Draft (${report.imported_workflows} wf, ${report.imported_skills} skill, ${report.imported_okf} OKF, ${report.imported_research_topics} research${rejectedCount > 0 ? `, ${rejectedCount} blocked by audit` : ''})`,
          rejectedCount > 0 ? 'info' : 'success',
        )
        await refresh()
      } catch (e: any) {
        toast(e?.message || 'Failed to import capability pack', 'error')
      } finally {
        setPackBusy(false)
      }
    },
    [refresh, toast],
  )

  const handleRunEval = useCallback(async () => {
    setEvalRunning(true)
    try {
      const res = await api<SelfImprovementEvalReport>('/api/eval/run?limit=32')
      setEvalReport(res)
      toast(
        `Self-improvement eval: ${res.grade.toUpperCase()} (${Math.round(res.composite_score * 100)}%, ${res.elapsed_ms}ms)`,
        res.grade === 'healthy' ? 'success' : 'info',
      )
    } catch (e: any) {
      toast(e?.message || 'Failed to run eval harness', 'error')
    } finally {
      setEvalRunning(false)
    }
  }, [toast])

  useEffect(() => {
    void refresh()
  }, [refresh])

  const handleApprove = async (slug: string) => {
    try {
      await api(`/api/workflows/${encodeURIComponent(slug)}/approve`, { method: 'POST' })
      toast(`Approved workflow ${slug}`, 'success')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Failed to approve workflow', 'error')
    }
  }

  const handleDelete = async (slug: string) => {
    try {
      await api(`/api/workflows/${encodeURIComponent(slug)}`, { method: 'DELETE' })
      toast(`Deleted workflow ${slug}`, 'info')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Failed to delete workflow', 'error')
    }
  }

  const handleToggleArchive = async (wf: WorkflowSpec) => {
    const nextStatus = wf.status === 'archived' ? 'active' : 'archived'
    try {
      await api(`/api/workflows/${encodeURIComponent(wf.slug)}`, {
        method: 'PATCH',
        body: JSON.stringify({ status: nextStatus }),
      })
      toast(
        nextStatus === 'archived'
          ? `Archived workflow ${wf.slug}`
          : `Restored workflow ${wf.slug} to active`,
        'success',
      )
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Failed to update workflow status', 'error')
    }
  }

  const handleToggleHistory = async (slug: string) => {
    if (historySlug === slug) {
      setHistorySlug(null)
      return
    }
    setHistorySlug(slug)
    try {
      const res = await api<{ snapshots: WorkflowVersionSnapshot[] }>(
        `/api/workflows/${encodeURIComponent(slug)}/snapshots`,
      )
      setSnapshotsBySlug((prev) => ({ ...prev, [slug]: res.snapshots ?? [] }))
    } catch (e: any) {
      toast(e?.message || 'Failed to load workflow snapshots', 'error')
    }
  }

  const handleRollback = async (slug: string, snapshotId: string) => {
    try {
      await api(`/api/workflows/${encodeURIComponent(slug)}/rollback`, {
        method: 'POST',
        body: JSON.stringify({ snapshot_id: snapshotId }),
      })
      toast(`Rolled back ${slug} to ${snapshotId}`, 'success')
      await refresh()
      const res = await api<{ snapshots: WorkflowVersionSnapshot[] }>(
        `/api/workflows/${encodeURIComponent(slug)}/snapshots`,
      )
      setSnapshotsBySlug((prev) => ({ ...prev, [slug]: res.snapshots ?? [] }))
    } catch (e: any) {
      toast(e?.message || 'Failed to roll back workflow', 'error')
    }
  }

  const handleRun = async (slug: string, resumeRunId?: string) => {
    setRunningSlug(slug)
    try {
      const res = await api<{ run: WorkflowRunRecord }>(
        `/api/workflows/${encodeURIComponent(slug)}/run`,
        {
          method: 'POST',
          body: JSON.stringify({
            goal: goalInput.trim() || undefined,
            resume_run_id: resumeRunId || undefined,
          }),
        },
      )
      setLastRun(res.run)
      toast(
        `${resumeRunId ? 'Resumed' : 'Workflow'} ${slug} ${res.run.status} (${res.run.duration_ms}ms)`,
        res.run.status === 'succeeded' ? 'success' : 'error',
      )
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Workflow execution failed', 'error')
    } finally {
      setRunningSlug(null)
    }
  }

  const draftCount = items.filter(([wf]) => wf.status === 'draft').length

  return (
    <div className="flex flex-col gap-3">
      <div className="z-surface-card flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <GitBranch size={14} className="text-[var(--accent)]" />
            <strong className="text-[13.5px]">Declarative DAG Workflows (`zenko://workflows/`)</strong>
            <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
              {items.length} total
            </span>
            {draftCount > 0 && (
              <span className="rounded border border-[var(--accent)]/40 px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--accent)] tabular-nums">
                {draftCount} draft awaiting approval
              </span>
            )}
          </div>
          <div className="flex items-center gap-1.5">
            <div className="w-[220px]">
              <SmoothCaretInput
                value={goalInput}
                onChange={(e) => setGoalInput(e.target.value)}
                placeholder="Optional goal override for run..."
                className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
            <button
              type="button"
              onClick={() => setEditorState({ mode: 'create' })}
              className="z-btn z-btn-primary z-btn-sm"
            >
              <Plus size={12} />
              New Workflow
            </button>
            <button
              type="button"
              disabled={packBusy}
              onClick={() => void handleExportPack()}
              className="z-btn z-btn-ghost z-btn-sm"
              title="Export secret-scrubbed .zenko-pack.json bundle (workflows, skills, OKF, research)"
            >
              <Download size={12} />
              Export Pack
            </button>
            <button
              type="button"
              disabled={packBusy}
              onClick={() => packInputRef.current?.click()}
              className="z-btn z-btn-ghost z-btn-sm"
              title="Import .zenko-pack.json safely as Draft (audited by Kahn DAG + ExecPolicy)"
            >
              <Upload size={12} />
              Import Pack
            </button>
            <input
              ref={packInputRef}
              type="file"
              accept=".json,.zenko-pack.json"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0]
                if (file) {
                  void handleImportPackFile(file)
                }
                e.target.value = ''
              }}
            />
            <button
              type="button"
              onClick={() => setStarterPacksOpen((v) => !v)}
              className="z-btn z-btn-ghost z-btn-sm"
              style={
                starterPacksOpen
                  ? { borderColor: 'var(--accent)', color: 'var(--accent)' }
                  : undefined
              }
              title="View stack packs auto-activated by Zenko's orchestrator (optional customize/fork)"
            >
              <Layers size={12} />
              Stack Packs
            </button>
            <button
              type="button"
              disabled={loading}
              onClick={() => void refresh()}
              className="z-btn z-btn-ghost z-btn-sm"
            >
              <RefreshCw size={12} className={loading ? 'animate-spin' : ''} />
              Refresh
            </button>
          </div>
        </div>

        {starterPacksOpen && (
          <StarterPacksPanel toast={toast} onInstalled={refresh} />
        )}

        {editorState && (
          <WorkflowEditorModal
            mode={editorState.mode}
            initial={editorState.workflow}
            onClose={() => setEditorState(null)}
            onSaved={refresh}
            toast={toast}
          />
        )}

        <div className="flex flex-col gap-2">
          {items.map(([wf, tel]) => {
            const isDraft = wf.status === 'draft'
            const isArchived = wf.status === 'archived'
            const isRunning = runningSlug === wf.slug
            const isHistoryOpen = historySlug === wf.slug
            const snaps = snapshotsBySlug[wf.slug] ?? []
            return (
              <div
                key={wf.slug}
                className="flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-2.5"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                    <strong className="text-[12.5px] text-[var(--fg)]">{wf.name}</strong>
                    <code className="font-mono text-[10.5px] text-[var(--muted)]">
                      zenko://workflows/{wf.slug}
                    </code>
                    <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                      {wf.source}
                    </span>
                    <span
                      className="rounded border px-1.5 py-0.5 font-mono text-[10px]"
                      style={{
                        borderColor: isDraft ? 'var(--accent)' : 'var(--border)',
                        color: isDraft ? 'var(--accent)' : 'var(--muted)',
                      }}
                    >
                      {wf.status}
                    </span>
                    {wf.auto_checkpoint && (
                      <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                        {wf.rollback_on_failure ? 'checkpoint+rollback' : 'checkpoint'}
                      </span>
                    )}
                    {wf.stable_id && (
                      <button
                        type="button"
                        onClick={() => {
                          void navigator.clipboard?.writeText(`zenko://id/${wf.stable_id}`)
                          toast(`Copied zenko://id/${wf.stable_id}`, 'info')
                        }}
                        className="cursor-pointer rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/50 hover:text-[var(--fg)]"
                        title="Copy rename-proof stable URI"
                      >
                        id:{wf.stable_id}
                      </button>
                    )}
                    {(tel.total_runs > 0 || (tel.recommended_count ?? 0) > 0) && (
                      <span className="font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
                        {tel.total_runs > 0
                          ? `· ${Math.round(tel.pass_rate * 100)}% pass (${tel.total_runs} runs · ${tel.avg_duration_ms}ms)`
                          : ''}
                        {(tel.recommended_count ?? 0) > 0
                          ? ` · ${Math.round((tel.adoption_rate ?? 0) * 100)}% adopted (${tel.adopted_count ?? 0}/${tel.recommended_count})`
                          : ''}
                      </span>
                    )}
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    {isDraft && (
                      <button
                        type="button"
                        onClick={() => void handleApprove(wf.slug)}
                        className="z-btn z-btn-vermilion-soft z-btn-sm font-mono text-[11px]"
                      >
                        <Check size={12} />
                        Approve
                      </button>
                    )}
                    {!isDraft && !isArchived && (
                      <button
                        type="button"
                        disabled={runningSlug !== null}
                        onClick={() => void handleRun(wf.slug)}
                        className="z-btn z-btn-ghost z-btn-sm font-mono text-[11px]"
                      >
                        <PlayIcon size={11.5} />
                        {isRunning ? 'Running...' : 'Run'}
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => void handleToggleArchive(wf)}
                      className="z-btn z-btn-ghost z-btn-sm"
                      title={isArchived ? 'Restore workflow to active' : 'Archive workflow'}
                    >
                      <Archive size={11.5} />
                    </button>
                    <button
                      type="button"
                      onClick={() => setEditorState({ mode: 'fork', workflow: wf })}
                      className="z-btn z-btn-ghost z-btn-sm"
                      title="Fork workflow into a customizable copy"
                    >
                      <Copy size={11.5} />
                    </button>
                    {wf.source !== 'builtin' && (
                      <>
                        <button
                          type="button"
                          onClick={() => void handleToggleHistory(wf.slug)}
                          className={
                            isHistoryOpen
                              ? 'z-btn z-btn-vermilion-soft z-btn-sm'
                              : 'z-btn z-btn-ghost z-btn-sm'
                          }
                          title="Version snapshots & rollback"
                        >
                          <History size={11.5} />
                        </button>
                        <button
                          type="button"
                          onClick={() => setEditorState({ mode: 'edit', workflow: wf })}
                          className="z-btn z-btn-ghost z-btn-sm"
                          title="Edit custom workflow"
                        >
                          <Pencil size={11.5} />
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDelete(wf.slug)}
                          className="z-btn z-btn-danger z-btn-sm"
                          title="Delete custom workflow"
                        >
                          <Trash2 size={12} />
                        </button>
                      </>
                    )}
                  </div>
                </div>

                <p className="text-[11.5px] leading-snug text-[var(--muted)]">{wf.description}</p>

                <div className="flex flex-wrap items-center gap-1 pt-0.5">
                  {wf.stages.map((st, idx) => (
                    <span
                      key={st.id}
                      className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--muted)]"
                    >
                      {idx > 0 && <span className="opacity-50">→</span>}
                      <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[var(--fg)]">
                        {st.id}
                        <span className="ml-1 text-[var(--muted)]">
                          ({st.kind}{st.model_tier ? `·${st.model_tier}` : ''})
                        </span>
                      </span>
                    </span>
                  ))}
                </div>

                {isHistoryOpen && (
                  <div className="mt-1 flex flex-col gap-1 border-t border-[var(--border)] pt-2">
                    <span className="font-mono text-[10px] text-[var(--muted)]">
                      Snapshots ({snaps.length})
                    </span>
                    {snaps.length === 0 ? (
                      <span className="font-mono text-[10.5px] text-[var(--muted)]">
                        No snapshots recorded yet — snapshots are created automatically before edits.
                      </span>
                    ) : (
                      snaps.map((snap) => (
                        <div
                          key={snap.id}
                          className="flex items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[10.5px]"
                        >
                          <span className="min-w-0 flex-1 truncate text-[var(--fg)]">
                            {snap.id}
                            <span className="ml-2 text-[var(--muted)]">
                              {snap.reason} · {snap.size_bytes}B
                            </span>
                          </span>
                          <button
                            type="button"
                            onClick={() => void handleRollback(wf.slug, snap.id)}
                            className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded border border-[var(--accent)]/40 px-1.5 py-0.5 text-[10px] text-[var(--accent)] transition-colors hover:border-[var(--accent)]"
                          >
                            <RotateCcw size={10} />
                            Rollback
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            )
          })}
        </div>

        {lastRun && (
          <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-2.5">
            <div className="flex items-center justify-between gap-2 pb-1.5">
              <span className="font-mono text-[11px] text-[var(--fg)]">
                Latest Run: <code>{lastRun.workflow_slug}</code> [{lastRun.status} · {lastRun.duration_ms}ms · {lastRun.total_retries} retries]
              </span>
              <button
                type="button"
                onClick={() => setLastRun(null)}
                className="font-mono text-[10.5px] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                dismiss
              </button>
            </div>
            <div className="flex flex-col gap-1 font-mono text-[10.5px]">
              {lastRun.stage_outcomes.map((st, i) => (
                <div key={`${st.stage_id}-${i}`} className="flex items-start gap-2 text-[var(--muted)]">
                  <span style={{ color: st.succeeded ? 'var(--fg)' : 'var(--accent)' }}>
                    [{st.succeeded ? 'PASS' : 'FAIL'}]
                  </span>
                  <span className="text-[var(--fg)]">{st.stage_id}</span>
                  <span>({st.duration_ms}ms)</span>
                  <span className="truncate">{st.output_excerpt}</span>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* Closed-Loop Context Outcome Graph Utility + Recent Runs */}
      <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
        <div className="z-surface-card flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Activity size={13.5} className="text-[var(--accent)]" />
              <strong className="text-[12.5px]">Closed-Loop Context Outcome Utility</strong>
            </div>
            <span className="font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
              {outcomes.length} tracked URI(s)
            </span>
          </div>
          {outcomes.length === 0 ? (
            <p className="text-[11.5px] text-[var(--muted)]">
              Utility scores automatically populate as turns recall `zenko://` memories, skills, cases, and workflows.
            </p>
          ) : (
            <div className="flex flex-col gap-1">
              {outcomes.map((o) => {
                const isLow = o.utility_score < 0.9
                return (
                  <div
                    key={o.uri}
                    className="flex items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px]"
                  >
                    <span className="min-w-0 flex-1 truncate text-[var(--fg)]">{o.uri}</span>
                    <span className="shrink-0 text-[var(--muted)] tabular-nums">
                      {o.recalls}x · {o.turns_succeeded} ok · {o.turns_with_friction} fric
                    </span>
                    <span
                      className="shrink-0 tabular-nums"
                      style={{ color: isLow ? 'var(--accent)' : 'var(--fg)' }}
                    >
                      {o.utility_score.toFixed(2)}x
                    </span>
                  </div>
                )
              })}
            </div>
          )}
        </div>

        <div className="z-surface-card flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2">
            <strong className="text-[12.5px]">Recent Workflow Executions</strong>
            <span className="font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
              {runs.length} recent
            </span>
          </div>
          {runs.length === 0 ? (
            <p className="text-[11.5px] text-[var(--muted)]">
              No workflow runs recorded yet. Trigger a workflow above or via `workflow_tool`.
            </p>
          ) : (
            <div className="flex flex-col gap-1">
              {runs.map((r) => (
                <div
                  key={r.id}
                  className="flex items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px]"
                >
                  <span className="min-w-0 flex-1 truncate text-[var(--fg)]">{r.workflow_slug}</span>
                  <span
                    className="shrink-0"
                    style={{ color: r.status === 'succeeded' ? 'var(--muted)' : 'var(--accent)' }}
                  >
                    {r.status}
                  </span>
                  <span className="shrink-0 text-[var(--muted)] tabular-nums">
                    {r.duration_ms}ms · {r.stage_outcomes.length} stg
                    {r.resumed_from_run_id ? ' · resumed' : ''}
                  </span>
                  {r.status === 'failed' && (
                    <button
                      type="button"
                      disabled={runningSlug !== null}
                      onClick={() => void handleRun(r.workflow_slug, r.id)}
                      className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded border border-[var(--accent)]/40 px-1.5 py-0.5 font-mono text-[10px] text-[var(--accent)] transition-colors hover:border-[var(--accent)] disabled:opacity-40"
                      title="Skip succeeded stages and resume from failure"
                    >
                      <RotateCcw size={10} />
                      Resume
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Universal Model Booster — Empirical Model Reliability & Adaptive Diet Ledger */}
      <div className="z-surface-card flex flex-col gap-2">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Activity size={13.5} className="text-[var(--accent)]" />
            <strong className="text-[12.5px]">Universal Model Booster Reliability</strong>
          </div>
          <span className="font-mono text-[10.5px] text-[var(--muted)] tabular-nums">
            {modelRel.length} model profile(s)
          </span>
        </div>
        {modelRel.length === 0 ? (
          <p className="text-[11.5px] text-[var(--muted)]">
            Empirical per-(provider, model, task tier) pass rate, tool-error rate, JSON coercion rate, and automatic schema-diet triggers accumulate automatically across turns.
          </p>
        ) : (
          <div className="flex flex-col gap-1">
            {modelRel.map((m) => (
              <div
                key={`${m.provider_kind}:${m.model_id}:${m.task_kind}`}
                className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[10.5px]"
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  <span className="truncate text-[var(--fg)]">{m.model_id}</span>
                  <span className="rounded border border-[var(--border)] px-1 py-0.5 text-[9.5px] text-[var(--muted)]">
                    {m.provider_kind} · {m.task_kind}
                  </span>
                  {m.high_friction && (
                    <span className="rounded border border-[var(--accent)]/50 px-1 py-0.5 text-[9.5px] text-[var(--accent)]">
                      schema-diet + rails
                    </span>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-2 text-[var(--muted)] tabular-nums">
                  <span>{m.turns_passed}/{m.turns_total} pass</span>
                  <span>err {(m.tool_error_rate * 100).toFixed(0)}%</span>
                  <span>coerce {(m.coercion_rate * 100).toFixed(0)}%</span>
                  {m.escalations > 0 && <span>esc {m.escalations}</span>}
                  <span style={{ color: m.high_friction ? 'var(--accent)' : 'var(--fg)' }}>
                    {(m.reliability_score * 100).toFixed(0)}%
                  </span>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Deterministic Self-Improvement Benchmark & Regression Eval Scorecard */}
      <div className="z-surface-card flex flex-col gap-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <ShieldCheck size={13.5} className="text-[var(--accent)]" />
            <strong className="text-[12.5px]">Self-Improvement Benchmark &amp; Regression Eval</strong>
            {evalReport && (
              <span
                className="rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase tabular-nums"
                style={{
                  borderColor: evalReport.grade === 'healthy' ? 'var(--border)' : 'var(--accent)',
                  color: evalReport.grade === 'healthy' ? 'var(--fg)' : 'var(--accent)',
                }}
              >
                {evalReport.grade} · {Math.round(evalReport.composite_score * 100)}%
              </span>
            )}
          </div>
          <button
            type="button"
            disabled={evalRunning}
            onClick={() => void handleRunEval()}
            className="z-btn z-btn-ghost z-btn-sm font-mono text-[11px]"
          >
            <RefreshCw size={11.5} className={evalRunning ? 'animate-spin' : ''} />
            {evalRunning ? 'Evaluating...' : 'Run Offline Eval'}
          </button>
        </div>

        {!evalReport ? (
          <p className="text-[11.5px] text-[var(--muted)]">
            Zero-LLM deterministic replay harness: tests recorded troubleshooting Case recall (`Recall@5` / `MRR`), skill friction regressions, chronological workflow pass-rate deltas, context utility, and model reliability.
          </p>
        ) : (
          <div className="flex flex-col gap-2">
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4 font-mono text-[10.5px]">
              <div className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5">
                <div className="text-[9.5px] text-[var(--muted)]">Case Recall@{evalReport.retrieval_top_k}</div>
                <div className="text-[12px] text-[var(--fg)] tabular-nums">
                  {Math.round(evalReport.retrieval_recall_at_k * 100)}% · MRR {evalReport.retrieval_mrr.toFixed(2)}
                </div>
              </div>
              <div className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5">
                <div className="text-[9.5px] text-[var(--muted)]">Context Utility</div>
                <div className="text-[12px] text-[var(--fg)] tabular-nums">
                  {evalReport.avg_context_utility.toFixed(2)}x ({evalReport.tracked_outcome_uris} URIs)
                </div>
              </div>
              <div className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5">
                <div className="text-[9.5px] text-[var(--muted)]">Workflow Pass / Delta</div>
                <div
                  className="text-[12px] tabular-nums"
                  style={{
                    color: evalReport.workflow_pass_rate_delta < -0.15 ? 'var(--accent)' : 'var(--fg)',
                  }}
                >
                  {Math.round(evalReport.workflow_overall_pass_rate * 100)}% ({evalReport.workflow_pass_rate_delta >= 0 ? '+' : ''}
                  {Math.round(evalReport.workflow_pass_rate_delta * 100)}%)
                </div>
              </div>
              <div className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1.5">
                <div className="text-[9.5px] text-[var(--muted)]">Regressed Skills / Models</div>
                <div
                  className="text-[12px] tabular-nums"
                  style={{
                    color:
                      evalReport.regressed_skills.length > 0 || evalReport.high_friction_models > 0
                        ? 'var(--accent)'
                        : 'var(--fg)',
                  }}
                >
                  {evalReport.regressed_skills.length} skill · {evalReport.high_friction_models} diet
                </div>
              </div>
            </div>
            {/* Tier-3: 5-Dimension Observational Skill Lift */}
            {(evalReport.skill_lift_summaries?.length ?? 0) > 0 && (
              <div className="flex flex-col gap-1.5 rounded border border-[var(--border)] bg-[var(--bg)] px-2.5 py-2 font-mono text-[10.5px]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold text-[var(--fg)]">
                    5D Observational Skill Lift
                  </span>
                  <span className="text-[10px] text-[var(--muted)] tabular-nums">
                    {evalReport.skill_lift_summaries!.filter((s) => s.verdict === 'positive_lift').length}{' '}
                    positive ·{' '}
                    {evalReport.skill_lift_summaries!.filter((s) => s.verdict === 'negative_lift').length}{' '}
                    drag · {evalReport.skill_lift_summaries!.length} tracked
                  </span>
                </div>
                <div className="flex flex-col gap-1">
                  {evalReport.skill_lift_summaries!.slice(0, 8).map((s) => {
                    const meta =
                      SKILL_LIFT_VERDICT_STYLE[s.verdict] ??
                      SKILL_LIFT_VERDICT_STYLE.insufficient_data
                    const liftPct = Math.round(s.composite_lift * 100)
                    return (
                      <div
                        key={s.slug}
                        className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] px-2 py-1"
                      >
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span className="truncate text-[var(--fg)]">{s.slug}</span>
                          <span
                            className="rounded border px-1 py-0.5 text-[9px] font-semibold"
                            style={{ borderColor: meta.border, color: meta.color }}
                          >
                            {meta.label}
                          </span>
                          {s.turn0_score_delta !== 0 && (
                            <span
                              className="rounded border px-1 py-0.5 text-[9px] tabular-nums"
                              style={{
                                borderColor:
                                  s.turn0_score_delta > 0 ? 'var(--accent)' : 'var(--destructive)',
                                color:
                                  s.turn0_score_delta > 0 ? 'var(--accent)' : 'var(--destructive)',
                              }}
                              title="Autonomous Turn-0 skill selector score adjustment"
                            >
                              T0 {s.turn0_score_delta > 0 ? `+${s.turn0_score_delta}` : s.turn0_score_delta}
                            </span>
                          )}
                        </div>
                        <div className="flex shrink-0 flex-wrap items-center gap-2 text-[10px] text-[var(--muted)] tabular-nums">
                          <span title="Correctness / Discoverability / Effectiveness / Efficiency / Security">
                            C{s.dimensions.correctness} D{s.dimensions.discoverability} Ef
                            {s.dimensions.effectiveness} Ey{s.dimensions.efficiency} S
                            {s.dimensions.security}
                          </span>
                          <span>
                            {s.treatment_turns}t/{s.baseline_turns}b
                          </span>
                          <span style={{ color: meta.color }}>
                            {liftPct >= 0 ? `+${liftPct}%` : `${liftPct}%`} · {s.dimensions.overall}/100
                          </span>
                        </div>
                      </div>
                    )
                  })}
                </div>
              </div>
            )}

            {/* Tier-2: Zero-LLM Semantic Overlap & Intra-Skill Redundancy */}
            {evalReport.skill_overlap && (
              <div className="flex flex-col gap-1.5 rounded border border-[var(--border)] bg-[var(--bg)] px-2.5 py-2 font-mono text-[10.5px]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold text-[var(--fg)]">
                    Tier-2 Semantic Overlap &amp; Redundancy
                  </span>
                  <span className="text-[10px] text-[var(--muted)] tabular-nums">
                    {evalReport.skill_overlap.skills_analyzed} skills ·{' '}
                    {evalReport.skill_overlap.catalog_overlaps.length} pair(s) ·{' '}
                    {evalReport.skill_overlap.intra_redundancies.length} intra · ~
                    {evalReport.skill_overlap.estimated_redundant_tokens} redundant tok
                  </span>
                </div>
                {evalReport.skill_overlap.catalog_overlaps.length === 0 &&
                evalReport.skill_overlap.intra_redundancies.length === 0 ? (
                  <div className="text-[10px] text-[var(--muted)]">
                    Catalog skills are semantically distinct with zero duplicate sections detected.
                  </div>
                ) : (
                  <div className="flex flex-col gap-1">
                    {evalReport.skill_overlap.catalog_overlaps.slice(0, 6).map((pair) => {
                      const recStyle =
                        OVERLAP_REC_STYLE[pair.recommendation] ?? OVERLAP_REC_STYLE.review_overlap
                      return (
                        <div
                          key={`${pair.slug_a}:${pair.slug_b}`}
                          className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] px-2 py-1"
                        >
                          <div className="flex min-w-0 items-center gap-1.5">
                            <span className="truncate text-[var(--fg)]">
                              {pair.slug_a} ↔ {pair.slug_b}
                            </span>
                            <span
                              className="rounded border px-1 py-0.5 text-[9px] font-semibold"
                              style={{ borderColor: recStyle.border, color: recStyle.color }}
                            >
                              {recStyle.label}
                            </span>
                          </div>
                          <span className="shrink-0 text-[10px] text-[var(--muted)] tabular-nums">
                            {Math.round(pair.similarity * 100)}% sim (cos{' '}
                            {Math.round(pair.cosine_score * 100)}% · sh{' '}
                            {Math.round(pair.shingle_score * 100)}%)
                          </span>
                        </div>
                      )
                    })}
                    {evalReport.skill_overlap.intra_redundancies.slice(0, 4).map((hit, idx) => (
                      <div
                        key={`${hit.slug}-${idx}`}
                        className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] px-2 py-1 text-[10px]"
                      >
                        <span className="min-w-0 truncate text-[var(--muted)]">
                          <span className="text-[var(--fg)]">{hit.slug}</span> · {hit.section_a} ↔{' '}
                          {hit.section_b}
                        </span>
                        <span className="shrink-0 text-[var(--accent)] tabular-nums">
                          {Math.round(hit.similarity * 100)}% repeat
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Tier-3: Declarative evals.json Trigger Precision/Recall Replay */}
            {(evalReport.trigger_replay_reports?.length ?? 0) > 0 && (
              <div className="flex flex-col gap-1.5 rounded border border-[var(--border)] bg-[var(--bg)] px-2.5 py-2 font-mono text-[10.5px]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold text-[var(--fg)]">
                    Trigger Eval Contracts (`evals.json`)
                  </span>
                  <span className="text-[10px] text-[var(--muted)] tabular-nums">
                    {evalReport.trigger_replay_reports!.filter((r) => r.passed).length}/
                    {evalReport.trigger_replay_reports!.length} passing
                  </span>
                </div>
                <div className="flex flex-col gap-1">
                  {evalReport.trigger_replay_reports!.slice(0, 8).map((tr) => (
                    <div
                      key={tr.slug}
                      className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] px-2 py-1"
                    >
                      <div className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate text-[var(--fg)]">{tr.slug}</span>
                        <span
                          className="rounded border px-1 py-0.5 text-[9px] font-semibold"
                          style={{
                            borderColor: tr.passed ? 'var(--border)' : 'var(--destructive)',
                            color: tr.passed ? 'var(--fg)' : 'var(--destructive)',
                          }}
                        >
                          {tr.passed ? 'PASS' : 'FAIL'}
                        </span>
                      </div>
                      <span className="shrink-0 text-[10px] text-[var(--muted)] tabular-nums">
                        P {Math.round(tr.precision * 100)}% · R {Math.round(tr.recall * 100)}% · F1{' '}
                        {Math.round(tr.f1 * 100)}%
                        {(tr.false_negatives > 0 || tr.false_positives > 0) && (
                          <>
                            {' '}
                            ({tr.false_negatives} miss · {tr.false_positives} fp)
                          </>
                        )}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {evalReport.recommendations.length > 0 && (
              <div className="flex flex-col gap-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[10.5px] text-[var(--muted)]">
                {evalReport.recommendations.map((rec, idx) => (
                  <div key={idx}>· {rec}</div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  )
}
