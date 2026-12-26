/**
 * Visual Declarative DAG Workflow Studio Editor (`Create`, `Edit`, `Fork`).
 * Strictly inherits 60/30/10 Zenko theme tokens, computes live Kahn topological
 * waves client-side (zero regex), and persists validated specs via `POST /api/workflows`.
 */
import { useMemo, useState } from 'react'
import { Check, ChevronDown, ChevronUp, GitBranch, Plus, Trash2, X } from 'lucide-react'
import { api } from '@/lib/api'
import type { WorkflowSpec, WorkflowStage, WorkflowStageKind } from '@/lib/types'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'

const STAGE_KIND_OPTIONS: { value: WorkflowStageKind; label: string }[] = [
  { value: 'deterministic', label: 'deterministic (single argv)' },
  { value: 'parallel_fan_out', label: 'parallel_fan_out (concurrent argv)' },
  { value: 'agent_loop', label: 'agent_loop (scoped LLM)' },
  { value: 'verify_gate', label: 'verify_gate (check + repair)' },
]

const MODEL_TIER_OPTIONS = [
  { value: '', label: 'inherit default' },
  { value: 'fast', label: 'fast' },
  { value: 'lead', label: 'lead' },
  { value: 'plan', label: 'plan' },
  { value: 'advisor', label: 'advisor' },
]

interface StageDraft {
  id: string
  title: string
  kind: WorkflowStageKind
  dependsOnText: string
  commandText: string
  parallelCommandsText: string
  prompt: string
  skillSlug: string
  allowedToolsText: string
  maxIterations: string
  modelTier: '' | 'fast' | 'lead' | 'plan' | 'advisor'
  onFailStage: string
  maxRetries: string
}

/** Deterministic quote-aware argv splitter (zero regex). */
function splitArgv(line: string): string[] {
  const out: string[] = []
  let cur = ''
  let quote: '"' | "'" | null = null
  let escaped = false
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i]
    if (escaped) {
      cur += ch
      escaped = false
      continue
    }
    if (quote !== "'" && ch === '\\') {
      escaped = true
      continue
    }
    if (quote !== null) {
      if (ch === quote) {
        quote = null
      } else {
        cur += ch
      }
      continue
    }
    if (ch === '"' || ch === "'") {
      quote = ch
      continue
    }
    if (ch === ' ' || ch === '\t') {
      if (cur.length > 0) {
        out.push(cur)
        cur = ''
      }
      continue
    }
    cur += ch
  }
  if (cur.length > 0) out.push(cur)
  return out
}

function joinArgv(argv: string[] | undefined): string {
  if (!argv || argv.length === 0) return ''
  return argv
    .map((tok) =>
      tok.includes(' ') || tok.includes('\t') ? `"${tok.split('"').join('\\"')}"` : tok,
    )
    .join(' ')
}

function stageToDraft(st: WorkflowStage): StageDraft {
  return {
    id: st.id,
    title: st.title,
    kind: st.kind,
    dependsOnText: (st.depends_on ?? []).join(', '),
    commandText: joinArgv(st.command),
    parallelCommandsText: (st.parallel_commands ?? []).map(joinArgv).join('\n'),
    prompt: st.prompt ?? '',
    skillSlug: st.skill_slug ?? '',
    allowedToolsText: (st.allowed_tools ?? []).join(', '),
    maxIterations: st.max_iterations != null ? String(st.max_iterations) : '',
    modelTier: st.model_tier ?? '',
    onFailStage: st.on_fail_stage ?? '',
    maxRetries: st.max_retries ? String(st.max_retries) : '0',
  }
}

function defaultNewStage(index: number, prevId?: string): StageDraft {
  return {
    id: `stage_${index + 1}`,
    title: `Stage ${index + 1}`,
    kind: 'deterministic',
    dependsOnText: prevId ?? '',
    commandText: 'git status --short',
    parallelCommandsText: '',
    prompt: '',
    skillSlug: '',
    allowedToolsText: '',
    maxIterations: '',
    modelTier: '',
    onFailStage: '',
    maxRetries: '0',
  }
}

function parseCsvList(raw: string): string[] {
  return raw
    .split(',')
    .map((s) => s.trim())
    .filter((s) => s.length > 0)
}

function computeClientWaves(stages: StageDraft[]): { waves: string[][]; error: string | null } {
  if (stages.length === 0) return { waves: [], error: 'Add at least one stage.' }
  const idToIdx = new Map<string, number>()
  for (let i = 0; i < stages.length; i += 1) {
    const key = stages[i].id.trim().toLowerCase()
    if (!key) return { waves: [], error: `Stage #${i + 1} requires an id.` }
    if (idToIdx.has(key)) return { waves: [], error: `Duplicate stage id "${stages[i].id}".` }
    idToIdx.set(key, i)
  }
  const indeg = new Array<number>(stages.length).fill(0)
  const adj: number[][] = Array.from({ length: stages.length }, () => [])
  for (let i = 0; i < stages.length; i += 1) {
    const seen = new Set<number>()
    for (const dep of parseCsvList(stages[i].dependsOnText)) {
      const depIdx = idToIdx.get(dep.toLowerCase())
      if (depIdx === undefined) {
        return { waves: [], error: `Stage "${stages[i].id}" depends on unknown stage "${dep}".` }
      }
      if (depIdx === i) {
        return { waves: [], error: `Stage "${stages[i].id}" cannot depend on itself.` }
      }
      if (!seen.has(depIdx)) {
        seen.add(depIdx)
        adj[depIdx].push(i)
        indeg[i] += 1
      }
    }
  }
  const waves: string[][] = []
  let frontier: number[] = []
  for (let i = 0; i < stages.length; i += 1) {
    if (indeg[i] === 0) frontier.push(i)
  }
  let visited = 0
  while (frontier.length > 0) {
    waves.push(frontier.map((idx) => stages[idx].id.trim()))
    visited += frontier.length
    const next: number[] = []
    for (const u of frontier) {
      for (const v of adj[u]) {
        indeg[v] -= 1
        if (indeg[v] === 0) next.push(v)
      }
    }
    frontier = next
  }
  if (visited !== stages.length) {
    return { waves: [], error: 'Cycle detected in stage dependencies.' }
  }
  return { waves, error: null }
}

export function WorkflowEditorModal({
  mode,
  initial,
  onClose,
  onSaved,
  toast,
}: {
  mode: 'create' | 'edit' | 'fork'
  initial?: WorkflowSpec
  onClose: () => void
  onSaved: () => Promise<void> | void
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [slug, setSlug] = useState(() => {
    if (!initial) return ''
    return mode === 'fork' ? `${initial.slug}-custom` : initial.slug
  })
  const [name, setName] = useState(() => {
    if (!initial) return ''
    return mode === 'fork' ? `${initial.name} (Custom)` : initial.name
  })
  const [description, setDescription] = useState(initial?.description ?? '')
  const [triggersText, setTriggersText] = useState((initial?.triggers ?? []).join(', '))
  const [workspaceScope, setWorkspaceScope] = useState(initial?.source === 'workspace')
  const [autoCheckpoint, setAutoCheckpoint] = useState(Boolean(initial?.auto_checkpoint))
  const [rollbackOnFailure, setRollbackOnFailure] = useState(Boolean(initial?.rollback_on_failure))
  const [status, setStatus] = useState<'active' | 'draft' | 'archived'>(
    mode === 'edit' && (initial?.status === 'draft' || initial?.status === 'archived')
      ? initial.status
      : 'active',
  )
  const [stages, setStages] = useState<StageDraft[]>(() =>
    initial && initial.stages.length > 0
      ? initial.stages.map(stageToDraft)
      : [defaultNewStage(0)],
  )
  const [saving, setSaving] = useState(false)

  const dagPreview = useMemo(() => computeClientWaves(stages), [stages])

  const updateStage = (idx: number, patch: Partial<StageDraft>) => {
    setStages((prev) => prev.map((st, i) => (i === idx ? { ...st, ...patch } : st)))
  }

  const moveStage = (idx: number, delta: -1 | 1) => {
    const target = idx + delta
    if (target < 0 || target >= stages.length) return
    setStages((prev) => {
      const next = [...prev]
      const [item] = next.splice(idx, 1)
      next.splice(target, 0, item)
      return next
    })
  }

  const handleSave = async () => {
    const cleanSlug = slug.trim()
    if (!cleanSlug) {
      toast('Workflow slug is required', 'error')
      return
    }
    if (dagPreview.error) {
      toast(dagPreview.error, 'error')
      return
    }
    const builtStages: WorkflowStage[] = stages.map((st) => {
      const parsedMaxIter = Number.parseInt(st.maxIterations, 10)
      const parsedRetries = Number.parseInt(st.maxRetries, 10)
      return {
        id: st.id.trim(),
        title: st.title.trim() || st.id.trim(),
        kind: st.kind,
        depends_on: parseCsvList(st.dependsOnText),
        command:
          st.kind === 'deterministic' || st.kind === 'verify_gate'
            ? splitArgv(st.commandText)
            : [],
        parallel_commands:
          st.kind === 'parallel_fan_out'
            ? st.parallelCommandsText
                .split('\n')
                .map((l) => splitArgv(l.trim()))
                .filter((arr) => arr.length > 0)
            : [],
        prompt: st.kind === 'agent_loop' && st.prompt.trim() ? st.prompt.trim() : undefined,
        skill_slug: st.kind === 'agent_loop' && st.skillSlug.trim() ? st.skillSlug.trim() : undefined,
        allowed_tools: st.kind === 'agent_loop' ? parseCsvList(st.allowedToolsText) : [],
        max_iterations:
          st.kind === 'agent_loop' && Number.isFinite(parsedMaxIter) && parsedMaxIter > 0
            ? parsedMaxIter
            : undefined,
        model_tier:
          st.kind === 'agent_loop' && st.modelTier
            ? (st.modelTier as 'fast' | 'lead' | 'plan' | 'advisor')
            : undefined,
        on_fail_stage:
          st.kind === 'verify_gate' && st.onFailStage.trim() ? st.onFailStage.trim() : undefined,
        max_retries:
          st.kind === 'verify_gate' && Number.isFinite(parsedRetries) && parsedRetries > 0
            ? parsedRetries
            : 0,
      }
    })

    const workflow: WorkflowSpec = {
      slug: cleanSlug,
      stable_id: mode === 'edit' ? initial?.stable_id : undefined,
      name: name.trim() || cleanSlug,
      description: description.trim() || 'Declarative Zenko DAG workflow',
      triggers: parseCsvList(triggersText),
      status,
      source: workspaceScope ? 'workspace' : 'global',
      author: 'user',
      auto_checkpoint: autoCheckpoint,
      rollback_on_failure: autoCheckpoint && rollbackOnFailure,
      stages: builtStages,
    }

    setSaving(true)
    try {
      await api('/api/workflows', {
        method: 'POST',
        body: JSON.stringify({ workflow, workspace_scope: workspaceScope }),
      })
      toast(`Saved workflow zenko://workflows/${cleanSlug}`, 'success')
      await onSaved()
      onClose()
    } catch (e: any) {
      toast(e?.message || 'Failed to save workflow', 'error')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-3 rounded-[var(--radius-sm)] border border-[var(--accent)]/40 bg-[var(--bg)] p-3">
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] pb-2">
        <div className="flex items-center gap-2">
          <GitBranch size={13.5} className="text-[var(--accent)]" />
          <strong className="text-[12.5px] text-[var(--fg)]">
            {mode === 'create'
              ? 'New Declarative DAG Workflow'
              : mode === 'fork'
                ? `Fork Workflow (${initial?.slug ?? ''})`
                : `Edit Workflow (${initial?.slug ?? ''})`}
          </strong>
        </div>
        <button type="button" onClick={onClose} className="z-btn z-btn-ghost z-btn-sm">
          <X size={12} />
        </button>
      </div>

      {/* Metadata Grid */}
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        <label className="flex flex-col gap-1">
          <span className="font-mono text-[10px] text-[var(--muted)]">Slug (kebab-case)</span>
          <input
            type="text"
            value={slug}
            disabled={mode === 'edit'}
            onChange={(e) => setSlug(e.target.value)}
            placeholder="e.g. rust-test-fix-loop"
            className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none disabled:opacity-60"
          />
        </label>
        <label className="flex flex-col gap-1">
          <span className="font-mono text-[10px] text-[var(--muted)]">Display Name</span>
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Rust Test & Repair Loop"
            className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
        </label>
        <label className="flex flex-col gap-1 sm:col-span-2">
          <span className="font-mono text-[10px] text-[var(--muted)]">Description</span>
          <input
            type="text"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="Concise description of when & what this workflow executes"
            className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
        </label>
        <label className="flex flex-col gap-1 sm:col-span-2">
          <span className="font-mono text-[10px] text-[var(--muted)]">
            Trigger Phrases (comma-separated, for Turn-0 auto-routing)
          </span>
          <input
            type="text"
            value={triggersText}
            onChange={(e) => setTriggersText(e.target.value)}
            placeholder="fix tests, run ci gate, pre-ship audit"
            className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
        </label>
      </div>

      {/* Scope & Safety Options */}
      <div className="flex flex-wrap items-center gap-3 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--fg)]">
        <label className="inline-flex cursor-pointer items-center gap-1.5">
          <input
            type="checkbox"
            checked={workspaceScope}
            onChange={(e) => setWorkspaceScope(e.target.checked)}
            className="accent-[var(--accent)]"
          />
          <span>Workspace (`.zenko/workflows/`)</span>
        </label>
        <label className="inline-flex cursor-pointer items-center gap-1.5">
          <input
            type="checkbox"
            checked={autoCheckpoint}
            onChange={(e) => {
              setAutoCheckpoint(e.target.checked)
              if (!e.target.checked) setRollbackOnFailure(false)
            }}
            className="accent-[var(--accent)]"
          />
          <span>Auto Checkpoint</span>
        </label>
        <label className="inline-flex cursor-pointer items-center gap-1.5">
          <input
            type="checkbox"
            disabled={!autoCheckpoint}
            checked={autoCheckpoint && rollbackOnFailure}
            onChange={(e) => setRollbackOnFailure(e.target.checked)}
            className="accent-[var(--accent)] disabled:opacity-40"
          />
          <span className={!autoCheckpoint ? 'text-[var(--muted)]' : ''}>Rollback on Failure</span>
        </label>
        <div className="ml-auto flex items-center gap-1.5">
          <span className="text-[10px] text-[var(--muted)]">Status:</span>
          {(['active', 'draft', 'archived'] as const).map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => setStatus(s)}
              className={
                status === s
                  ? 'rounded border border-[var(--accent)] px-1.5 py-0.5 text-[10px] text-[var(--accent)]'
                  : 'rounded border border-[var(--border)] px-1.5 py-0.5 text-[10px] text-[var(--muted)]'
              }
            >
              {s}
            </button>
          ))}
        </div>
      </div>

      {/* Live Topological Wave Preview */}
      <div className="rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[10.5px]">
        {dagPreview.error ? (
          <span className="text-[var(--accent)]">DAG Error: {dagPreview.error}</span>
        ) : (
          <span className="text-[var(--muted)]">
            Topological Waves:{' '}
            <span className="text-[var(--fg)]">
              {dagPreview.waves.map((w, i) => `W${i + 1}:[${w.join(' || ')}]`).join(' → ')}
            </span>
          </span>
        )}
      </div>

      {/* Stage Cards */}
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <span className="font-mono text-[11px] text-[var(--fg)]">
            Stages ({stages.length})
          </span>
          <button
            type="button"
            onClick={() =>
              setStages((prev) => [
                ...prev,
                defaultNewStage(prev.length, prev[prev.length - 1]?.id),
              ])
            }
            className="z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]"
          >
            <Plus size={11.5} /> Add Stage
          </button>
        </div>

        {stages.map((st, idx) => (
          <div
            key={idx}
            className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] p-2.5"
          >
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="font-mono text-[10px] text-[var(--muted)]">#{idx + 1}</span>
              <input
                type="text"
                value={st.id}
                onChange={(e) => updateStage(idx, { id: e.target.value })}
                placeholder="stage_id"
                className="w-28 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[11px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
              />
              <input
                type="text"
                value={st.title}
                onChange={(e) => updateStage(idx, { title: e.target.value })}
                placeholder="Stage Title"
                className="min-w-[140px] flex-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)] focus:border-[var(--accent)] focus:outline-none"
              />
              <ZenkoSelect
                value={st.kind}
                onChange={(v) => updateStage(idx, { kind: v as WorkflowStageKind })}
                options={STAGE_KIND_OPTIONS}
                className="w-52"
              />
              <button
                type="button"
                disabled={idx === 0}
                onClick={() => moveStage(idx, -1)}
                className="z-btn z-btn-ghost z-btn-sm disabled:opacity-30"
                title="Move up"
              >
                <ChevronUp size={11.5} />
              </button>
              <button
                type="button"
                disabled={idx === stages.length - 1}
                onClick={() => moveStage(idx, 1)}
                className="z-btn z-btn-ghost z-btn-sm disabled:opacity-30"
                title="Move down"
              >
                <ChevronDown size={11.5} />
              </button>
              <button
                type="button"
                disabled={stages.length <= 1}
                onClick={() => setStages((prev) => prev.filter((_, i) => i !== idx))}
                className="z-btn z-btn-danger z-btn-sm disabled:opacity-30"
                title="Remove stage"
              >
                <Trash2 size={11.5} />
              </button>
            </div>

            <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
              <input
                type="text"
                value={st.dependsOnText}
                onChange={(e) => updateStage(idx, { dependsOnText: e.target.value })}
                placeholder="depends_on (comma-separated stage ids, blank = Wave 1)"
                className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
              />

              {(st.kind === 'deterministic' || st.kind === 'verify_gate') && (
                <input
                  type="text"
                  value={st.commandText}
                  onChange={(e) => updateStage(idx, { commandText: e.target.value })}
                  placeholder="argv command (e.g. cargo test --workspace)"
                  className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                />
              )}

              {st.kind === 'agent_loop' && (
                <ZenkoSelect
                  value={st.modelTier}
                  onChange={(v) =>
                    updateStage(idx, {
                      modelTier: v as '' | 'fast' | 'lead' | 'plan' | 'advisor',
                    })
                  }
                  options={MODEL_TIER_OPTIONS}
                />
              )}

              {st.kind === 'parallel_fan_out' && (
                <textarea
                  rows={2}
                  value={st.parallelCommandsText}
                  onChange={(e) => updateStage(idx, { parallelCommandsText: e.target.value })}
                  placeholder={'One argv command per line\ngit status --short\ngit diff --stat'}
                  className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none sm:col-span-2"
                />
              )}

              {st.kind === 'agent_loop' && (
                <>
                  <textarea
                    rows={2}
                    value={st.prompt}
                    onChange={(e) => updateStage(idx, { prompt: e.target.value })}
                    placeholder="Scoped agent stage prompt / objective"
                    className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none sm:col-span-2"
                  />
                  <input
                    type="text"
                    value={st.allowedToolsText}
                    onChange={(e) => updateStage(idx, { allowedToolsText: e.target.value })}
                    placeholder="allowed_tools (e.g. read_file, code_search, hash_edit)"
                    className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <div className="flex gap-1.5">
                    <input
                      type="text"
                      value={st.skillSlug}
                      onChange={(e) => updateStage(idx, { skillSlug: e.target.value })}
                      placeholder="optional skill_slug"
                      className="min-w-0 flex-1 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                    />
                    <input
                      type="number"
                      min={1}
                      max={32}
                      value={st.maxIterations}
                      onChange={(e) => updateStage(idx, { maxIterations: e.target.value })}
                      placeholder="iters"
                      className="w-20 rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                    />
                  </div>
                </>
              )}

              {st.kind === 'verify_gate' && (
                <>
                  <input
                    type="text"
                    value={st.onFailStage}
                    onChange={(e) => updateStage(idx, { onFailStage: e.target.value })}
                    placeholder="on_fail_stage id (optional repair loop target)"
                    className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                  />
                  <input
                    type="number"
                    min={0}
                    max={5}
                    value={st.maxRetries}
                    onChange={(e) => updateStage(idx, { maxRetries: e.target.value })}
                    placeholder="max_retries (0-5)"
                    className="rounded border border-[var(--border)] bg-[var(--bg)] px-2 py-1 font-mono text-[10.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </>
              )}
            </div>
          </div>
        ))}
      </div>

      <div className="flex items-center justify-end gap-2 border-t border-[var(--border)] pt-2">
        <button type="button" onClick={onClose} className="z-btn z-btn-ghost z-btn-sm">
          Cancel
        </button>
        <button
          type="button"
          disabled={saving || Boolean(dagPreview.error) || !slug.trim()}
          onClick={() => void handleSave()}
          className="z-btn z-btn-primary z-btn-sm"
        >
          <Check size={12} />
          {saving ? 'Saving...' : 'Validate & Save Workflow'}
        </button>
      </div>
    </div>
  )
}
