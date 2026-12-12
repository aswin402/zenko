import { useEffect, useState } from 'react'
import { Check, Cpu, RefreshCw, Sparkles, Zap } from 'lucide-react'
import { api } from '@/lib/api'
import { cn } from '@/lib/utils'

interface AutocompleteConfigPayload {
  enabled: boolean
  mode: 'off' | 'local_only' | 'hybrid' | 'ai_only'
  max_history_prompts: number
  use_phrase_graph: boolean
  use_workspace_slots: boolean
  ai_model: string
  debounce_ms: number
  ai_pause_ms: number
}

interface AutocompleteStatsPayload {
  indexed_prompts: number
  unique_prompts: number
  template_count: number
  phrase_edges: number
  workspace_entries: number
  mode: string
  enabled: boolean
}

const MODE_OPTIONS: ReadonlyArray<{
  id: AutocompleteConfigPayload['mode']
  label: string
  badge: string
  description: string
}> = [
  {
    id: 'local_only',
    label: 'ZenkoSuggest Local',
    badge: 'Recommended · <3ms',
    description:
      '100% offline Rust History Trie + Interpolated Kneser-Ney Phrase Graph + live Workspace/Knowledge Graph Slots. Zero RAM bloat, zero API cost.',
  },
  {
    id: 'hybrid',
    label: '2-Tier Hybrid',
    badge: 'Local + Fast AI Pause',
    description:
      'Instant Tier-1 ZenkoSuggest on every keystroke; falls back to your fast LLM only after a typing pause when local confidence is low.',
  },
  {
    id: 'ai_only',
    label: 'Fast AI Only',
    badge: 'Pause-Triggered LLM',
    description:
      'Uses only the configured fast model after a typing pause for novel prose completions.',
  },
  {
    id: 'off',
    label: 'Off',
    badge: 'Disabled',
    description: 'Disable inline ghost-text prompt suggestions.',
  },
]

export function AutocompleteSettingsPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [cfg, setCfg] = useState<AutocompleteConfigPayload>({
    enabled: true,
    mode: 'local_only',
    max_history_prompts: 600,
    use_phrase_graph: true,
    use_workspace_slots: true,
    ai_model: '',
    debounce_ms: 50,
    ai_pause_ms: 400,
  })
  const [stats, setStats] = useState<AutocompleteStatsPayload | null>(null)
  const [saving, setSaving] = useState(false)
  const [testInput, setTestInput] = useState('')
  const [testResult, setTestResult] = useState<{
    completion: string
    source: string
    confidence: number
    latency_ms: number
  } | null>(null)

  const refresh = async () => {
    try {
      const res = await api<{ stats: AutocompleteStatsPayload; config: AutocompleteConfigPayload }>(
        '/api/suggest/config',
      )
      if (res.config) setCfg(res.config)
      if (res.stats) setStats(res.stats)
    } catch {
      // ignore initial load hiccup
    }
  }

  useEffect(() => {
    void refresh()
  }, [])

  const patchConfig = async (patch: Partial<AutocompleteConfigPayload>, quiet = false) => {
    setSaving(true)
    const optimistic = { ...cfg, ...patch }
    setCfg(optimistic)
    try {
      const res = await api<{
        ok: boolean
        config: AutocompleteConfigPayload
        stats: AutocompleteStatsPayload
      }>('/api/suggest/config', {
        method: 'PATCH',
        body: JSON.stringify(patch),
      })
      if (res.config) setCfg(res.config)
      if (res.stats) setStats(res.stats)
      if (!quiet) toast('ZenkoSuggest settings saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Failed to save autocomplete config', 'error')
    } finally {
      setSaving(false)
    }
  }

  useEffect(() => {
    if (testInput.trim().length < 2) {
      setTestResult(null)
      return
    }
    const timer = window.setTimeout(() => {
      api<{
        completion: string
        source: string
        confidence: number
        latency_ms: number
      }>('/api/suggest', {
        method: 'POST',
        body: JSON.stringify({
          prefix: testInput,
          allow_ai: cfg.mode === 'hybrid' || cfg.mode === 'ai_only',
        }),
      })
        .then(setTestResult)
        .catch(() => setTestResult(null))
    }, 100)
    return () => window.clearTimeout(timer)
  }, [testInput, cfg.mode])

  return (
    <div className="flex flex-col gap-5">
      {/* Telemetry Overview */}
      <div className="z-surface-card flex flex-col gap-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">
              ZenkoSuggest Engine Status
            </h2>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Indexes your past chat prompts, contiguous phrase transitions, active workspace files,
              and Knowledge Graph titles for instant inline Tab completion.
            </p>
          </div>
          <button
            type="button"
            onClick={() => void refresh()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/60"
          >
            <RefreshCw className="size-3.5" />
            <span>Refresh Index</span>
          </button>
        </div>

        <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-5">
          {[
            { label: 'Prompts Indexed', value: stats?.indexed_prompts ?? 0 },
            { label: 'Unique Prompts', value: stats?.unique_prompts ?? 0 },
            { label: 'Phrase Edges', value: stats?.phrase_edges ?? 0 },
            { label: 'Slot Templates', value: stats?.template_count ?? 0 },
            { label: 'Workspace Targets', value: stats?.workspace_entries ?? 0 },
          ].map((m) => (
            <div
              key={m.label}
              className="rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 px-3 py-2.5"
            >
              <div className="font-mono text-[16px] font-semibold tabular-nums text-[var(--fg)]">
                {m.value.toLocaleString()}
              </div>
              <div className="mt-0.5 text-[11px] text-[var(--muted)]">{m.label}</div>
            </div>
          ))}
        </div>
      </div>

      {/* Mode Selection */}
      <div className="z-surface-card flex flex-col gap-3">
        <div>
          <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Suggestion Engine Mode</h2>
          <p className="mt-0.5 text-[12px] text-[var(--muted)]">
            Press <kbd className="rounded border border-[var(--border)] px-1 font-mono text-[10.5px]">Tab</kbd>{' '}
            to accept the full ghost suggestion, <kbd className="rounded border border-[var(--border)] px-1 font-mono text-[10.5px]">→</kbd>{' '}
            or <kbd className="rounded border border-[var(--border)] px-1 font-mono text-[10.5px]">Alt+→</kbd> word-by-word,
            and <kbd className="rounded border border-[var(--border)] px-1 font-mono text-[10.5px]">Esc</kbd> to dismiss.
          </p>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          {MODE_OPTIONS.map((opt) => {
            const active = cfg.mode === opt.id
            return (
              <button
                key={opt.id}
                type="button"
                disabled={saving}
                onClick={() =>
                  void patchConfig({
                    mode: opt.id,
                    enabled: opt.id !== 'off',
                  })
                }
                className={cn(
                  'flex cursor-pointer flex-col items-start gap-1.5 rounded-xl border p-3.5 text-left transition-all',
                  active
                    ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]'
                    : 'border-[var(--border)] bg-[var(--surface)]/65 hover:border-[var(--border-strong)]',
                )}
              >
                <div className="flex w-full items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 text-[13px] font-semibold text-[var(--fg)]">
                    {opt.id === 'local_only' ? (
                      <Zap className="size-3.5 text-[var(--accent)]" />
                    ) : opt.id === 'hybrid' ? (
                      <Sparkles className="size-3.5 text-[var(--accent)]" />
                    ) : (
                      <Cpu className="size-3.5 text-[var(--muted)]" />
                    )}
                    {opt.label}
                  </span>
                  <span
                    className={cn(
                      'inline-flex items-center gap-1 rounded-full border px-2 py-0.5 font-mono text-[10px]',
                      active
                        ? 'border-[var(--accent)]/45 bg-[var(--accent)]/15 text-[var(--accent)]'
                        : 'border-[var(--border)] text-[var(--muted)]',
                    )}
                  >
                    {active ? <Check className="size-2.5" /> : null}
                    {opt.badge}
                  </span>
                </div>
                <p className="text-[11.5px] leading-relaxed text-[var(--muted)]">
                  {opt.description}
                </p>
              </button>
            )
          })}
        </div>
      </div>

      {/* Tier-1 & Tier-2 Tuning */}
      <div className="z-surface-card flex flex-col gap-4">
        <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Engine Layers &amp; Tuning</h2>

        <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-[var(--border)] bg-[var(--surface)]/60 px-3.5 py-2.5">
          <div>
            <div className="text-[13px] font-medium text-[var(--fg)]">
              Interpolated Kneser-Ney Phrase Graph
            </div>
            <div className="text-[11.5px] text-[var(--muted)]">
              Learns contiguous 2–4 word transitions across your prompt history for natural mid-sentence completions.
            </div>
          </div>
          <input
            type="checkbox"
            checked={cfg.use_phrase_graph}
            onChange={(e) => void patchConfig({ use_phrase_graph: e.target.checked })}
            className="size-4 accent-[var(--accent)]"
          />
        </label>

        <label className="flex cursor-pointer items-center justify-between gap-4 rounded-xl border border-[var(--border)] bg-[var(--surface)]/60 px-3.5 py-2.5">
          <div>
            <div className="text-[13px] font-medium text-[var(--fg)]">
              Workspace Files &amp; Knowledge Graph Slots
            </div>
            <div className="text-[11.5px] text-[var(--muted)]">
              Generalizes file paths in past prompts into live &lt;file&gt; slots filled from your active repository and memories.
            </div>
          </div>
          <input
            type="checkbox"
            checked={cfg.use_workspace_slots}
            onChange={(e) => void patchConfig({ use_workspace_slots: e.target.checked })}
            className="size-4 accent-[var(--accent)]"
          />
        </label>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-medium text-[var(--fg)]">History Depth</span>
              <span className="font-mono text-[11px] text-[var(--accent)]">
                {cfg.max_history_prompts} prompts
              </span>
            </div>
            <input
              type="range"
              min={50}
              max={2000}
              step={50}
              value={cfg.max_history_prompts}
              onChange={(e) => setCfg((c) => ({ ...c, max_history_prompts: Number(e.target.value) }))}
              onMouseUp={(e) =>
                void patchConfig({ max_history_prompts: Number((e.target as HTMLInputElement).value) })
              }
              className="w-full accent-[var(--accent)]"
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <label className="text-[12px] font-medium text-[var(--fg)]">
              Tier-2 Fast AI Model Override (optional)
            </label>
            <input
              type="text"
              value={cfg.ai_model}
              onChange={(e) => setCfg((c) => ({ ...c, ai_model: e.target.value }))}
              onBlur={() => void patchConfig({ ai_model: cfg.ai_model }, true)}
              placeholder="Defaults to provider fast_model"
              className="rounded-lg border border-[var(--border)] bg-[var(--bg)] px-3 py-1.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
            />
          </div>
        </div>
      </div>

      {/* Live Test Playground */}
      <div className="z-surface-card flex flex-col gap-3">
        <div>
          <h2 className="text-[14.5px] font-semibold text-[var(--fg)]">Live ZenkoSuggest Tester</h2>
          <p className="mt-0.5 text-[12px] text-[var(--muted)]">
            Type any partial prompt or filename to inspect real-time completions, source layer, and latency.
          </p>
        </div>
        <input
          type="text"
          value={testInput}
          onChange={(e) => setTestInput(e.target.value)}
          placeholder="Try typing a recurring prompt or a file name like PromptCom..."
          className="w-full rounded-xl border border-[var(--border)] bg-[var(--bg)] px-3.5 py-2.5 text-[13px] text-[var(--fg)] placeholder:text-[var(--muted)] outline-none focus:border-[var(--accent)]"
        />
        {testResult ? (
          <div className="flex flex-col gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 px-3.5 py-2.5">
            <div className="font-mono text-[12.5px] text-[var(--fg)]">
              <span>{testInput}</span>
              <span className="text-[var(--accent)] opacity-75">
                {testResult.completion || ' (no match yet)'}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-3 font-mono text-[10.5px] text-[var(--muted)]">
              <span>source: {testResult.source}</span>
              <span>confidence: {Math.round(testResult.confidence * 100)}%</span>
              <span>latency: {testResult.latency_ms} ms</span>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  )
}
