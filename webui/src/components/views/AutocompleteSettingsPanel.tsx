import { useEffect, useState } from 'react'
import { RefreshCw } from 'lucide-react'
import { api } from '@/lib/api'
import {
  SettingsField,
  SettingsGroup,
  SettingsKpiStrip,
  SettingsPanel,
  SettingsRow,
  SettingsSegmented,
  SettingsToggleRow,
} from './settingsPrimitives'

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

const MODE_OPTIONS: readonly { value: AutocompleteConfigPayload['mode']; label: string }[] = [
  { value: 'local_only', label: 'Local' },
  { value: 'hybrid', label: 'Hybrid' },
  { value: 'ai_only', label: 'Fast AI' },
  { value: 'off', label: 'Off' },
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
      /* ignore initial load hiccup */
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
      if (!quiet) toast('Saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Save failed', 'error')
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
    <div className="flex flex-col gap-6">
      <SettingsKpiStrip
        items={[
          {
            label: 'Indexed',
            value: (stats?.indexed_prompts ?? 0).toLocaleString(),
            sub: `${(stats?.unique_prompts ?? 0).toLocaleString()} unique`,
          },
          {
            label: 'Phrases',
            value: (stats?.phrase_edges ?? 0).toLocaleString(),
          },
          {
            label: 'Templates',
            value: (stats?.template_count ?? 0).toLocaleString(),
          },
          {
            label: 'Workspace',
            value: (stats?.workspace_entries ?? 0).toLocaleString(),
          },
        ]}
      />

      <SettingsGroup
        title="Engine"
        action={
          <button
            type="button"
            onClick={() => void refresh()}
            className="z-btn z-btn-ghost z-btn-sm"
          >
            <RefreshCw size={11.5} /> Refresh
          </button>
        }
      >
        <SettingsPanel>
          <SettingsRow
            title="Mode"
            hint="Tab accepts · Esc dismisses"
            control={
              <SettingsSegmented<AutocompleteConfigPayload['mode']>
                value={cfg.mode}
                disabled={saving}
                onChange={(mode) =>
                  void patchConfig({
                    mode,
                    enabled: mode !== 'off',
                  })
                }
                options={MODE_OPTIONS}
              />
            }
          />
          <SettingsToggleRow
            title="Phrase graph"
            checked={cfg.use_phrase_graph}
            disabled={saving}
            onToggle={() => void patchConfig({ use_phrase_graph: !cfg.use_phrase_graph })}
          />
          <SettingsToggleRow
            title="Workspace slots"
            checked={cfg.use_workspace_slots}
            disabled={saving}
            onToggle={() => void patchConfig({ use_workspace_slots: !cfg.use_workspace_slots })}
          />
          <div className="grid grid-cols-1 gap-3.5 border-t border-[var(--border)] p-4 sm:grid-cols-2">
            <div className="flex flex-col gap-2">
              <div className="flex items-baseline justify-between text-[12px]">
                <span className="font-medium text-[var(--fg)]">History depth</span>
                <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
                  {cfg.max_history_prompts}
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
                className="mt-1 w-full accent-[var(--accent)]"
              />
            </div>
            <SettingsField
              label="Fast AI model"
              hint="Optional"
              value={cfg.ai_model}
              onChange={(v) => setCfg((c) => ({ ...c, ai_model: v }))}
              onBlur={() => void patchConfig({ ai_model: cfg.ai_model }, true)}
              placeholder="Provider fast model"
              mono
            />
          </div>
        </SettingsPanel>
      </SettingsGroup>

      <SettingsGroup title="Test">
        <SettingsPanel padded className="flex flex-col gap-3">
          <input
            type="text"
            value={testInput}
            onChange={(e) => setTestInput(e.target.value)}
            placeholder="Type a prompt prefix…"
            className="h-8.5 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 focus:border-[var(--accent)] focus:outline-none"
          />
          {testResult ? (
            <div className="flex flex-col gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2">
              <div className="font-mono text-[12px] text-[var(--fg)]">
                <span>{testInput}</span>
                <span style={{ color: 'var(--accent)' }}>
                  {testResult.completion || ' (no match)'}
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-3 font-mono text-[11px] tabular-nums text-[var(--muted)]">
                <span>{testResult.source}</span>
                <span>{Math.round(testResult.confidence * 100)}%</span>
                <span>{testResult.latency_ms} ms</span>
              </div>
            </div>
          ) : null}
        </SettingsPanel>
      </SettingsGroup>
    </div>
  )
}
