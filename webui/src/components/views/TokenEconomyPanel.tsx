import { useCallback, useEffect, useState } from 'react'
import {
  Activity,
  Bookmark,
  Check,
  Copy,
  Cpu,
  FileCode2,
  FilePen,
  FolderSearch,
  GitBranch,
  ListChecks,
  Plus,
  RefreshCw,
  RotateCcw,
  RotateCw,
  Scissors,
  Search,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Wrench,
  Zap,
  type LucideIcon,
} from 'lucide-react'
import { api, formatCompactTokens } from '@/lib/api'
import type {
  CodeMinimalismMode,
  CustomFilterVerifyReport,
  DebtScanReport,
  EconomyConfig,
  MinimalismAuditPayload,
  MissedSavingsOpportunity,
  TokenEconomyReport,
  ToolLatticeReport,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { SettingsBadge, SettingsSwitch } from './settingsPrimitives'

/**
 * Style 4 — Swiss Editorial Ledger & Workbench (Stripe / Datadog aesthetic)
 * Sharp 6px geometry, open oversized 26px tabular KPIs divided by vertical rules,
 * underline tab tracks, and a compact 2-column icon guard matrix.
 */

interface EconomyToggleMeta {
  key:
    | 'auto_micro_skills'
    | 'auto_tool_prune'
    | 'p90_loop_guard'
    | 'optional_fast_judge'
    | 'auto_bloat_hint'
  label: string
  hint: string
  icon: LucideIcon
}

const ECONOMY_TOGGLES: readonly EconomyToggleMeta[] = [
  { key: 'auto_micro_skills', label: 'Auto micro-skills', hint: 'Learn repo fixes', icon: Sparkles },
  { key: 'auto_tool_prune', label: 'Tool pruning', hint: 'Defer unused tools', icon: Scissors },
  { key: 'p90_loop_guard', label: 'P90 loop guard', hint: 'Stop repetitive loops', icon: RotateCw },
  { key: 'auto_bloat_hint', label: 'Diff bloat check', hint: 'Flag large additions', icon: FilePen },
  { key: 'optional_fast_judge', label: 'Fast-model judge', hint: 'Semantic P90 check', icon: Cpu },
]

const MINIMALISM_LEVELS: readonly { id: CodeMinimalismMode; label: string }[] = [
  { id: 'off', label: 'Off' },
  { id: 'lite', label: 'Lite' },
  { id: 'full', label: 'Full' },
  { id: 'ultra', label: 'Ultra' },
]

type InspectorTab = 'skills' | 'tools' | 'lattice' | 'filters' | 'audit'

const INSPECTOR_TABS: ReadonlyArray<{ id: InspectorTab; label: string; icon: LucideIcon }> = [
  { id: 'skills', label: 'Skills', icon: Sparkles },
  { id: 'tools', label: 'Tools', icon: Wrench },
  { id: 'lattice', label: 'Lattice', icon: Activity },
  { id: 'filters', label: 'Filters', icon: SlidersHorizontal },
  { id: 'audit', label: 'Audit', icon: ListChecks },
]

export function TokenEconomyPanel({
  toast,
  syncKey,
  onEconomyConfigChanged,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
  syncKey?: string
  onEconomyConfigChanged?: (zmodeCustomized?: boolean) => void
}) {
  const [report, setReport] = useState<TokenEconomyReport | null>(null)
  const [lattice, setLattice] = useState<ToolLatticeReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [busy, setBusy] = useState(false)
  const [newFact, setNewFact] = useState('')
  const [newFixedCmd, setNewFixedCmd] = useState('')
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>('skills')
  const [debtReport, setDebtReport] = useState<DebtScanReport | null>(null)
  const [scanningDebt, setScanningDebt] = useState(false)
  const [auditPayload, setAuditPayload] = useState<MinimalismAuditPayload | null>(null)
  const [runningAudit, setRunningAudit] = useState(false)
  const [copiedSummary, setCopiedSummary] = useState(false)
  const [discovered, setDiscovered] = useState<MissedSavingsOpportunity[] | null>(null)
  const [discovering, setDiscovering] = useState(false)
  const [filterVerify, setFilterVerify] = useState<CustomFilterVerifyReport | null>(null)

  const refresh = useCallback(async () => {
    setLoading(true)
    try {
      const [data, lat] = await Promise.all([
        api<TokenEconomyReport>('/api/economy'),
        api<ToolLatticeReport>('/api/tools/lattice').catch(() => null),
      ])
      setReport(data)
      if (lat) setLattice(lat)
    } catch {
      /* fail open while daemon initializes */
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    refresh()
  }, [refresh, syncKey])

  const updateEconomyCfg = async (patch: Partial<EconomyConfig>) => {
    setBusy(true)
    try {
      const res = await api<{ ok: boolean; economy?: EconomyConfig; zmode_customized?: boolean }>(
        '/api/economy/config',
        {
          method: 'PATCH',
          body: JSON.stringify(patch),
        },
      )
      if (res.economy) {
        setReport((prev) => (prev ? { ...prev, config: res.economy! } : prev))
      }
      onEconomyConfigChanged?.(res.zmode_customized)
      toast('Saved', 'success')
    } catch (e: any) {
      toast(e?.message || 'Save failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const addMicroSkill = async () => {
    if (!newFact.trim()) return
    setBusy(true)
    try {
      await api('/api/economy/micro-skills', {
        method: 'POST',
        body: JSON.stringify({
          fact: newFact.trim(),
          fixed_cmd: newFixedCmd.trim() || null,
        }),
      })
      setNewFact('')
      setNewFixedCmd('')
      toast('Added micro-skill', 'success')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Failed to add', 'error')
    } finally {
      setBusy(false)
    }
  }

  const retireSkill = async (id: string) => {
    setBusy(true)
    try {
      await api(`/api/economy/micro-skills/${encodeURIComponent(id)}`, { method: 'DELETE' })
      toast('Retired micro-skill', 'info')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Failed to retire', 'error')
    } finally {
      setBusy(false)
    }
  }

  const restoreTool = async (toolName: string, pin = true) => {
    setBusy(true)
    try {
      await api('/api/economy/tools/restore', {
        method: 'POST',
        body: JSON.stringify({ tool_name: toolName, pin }),
      })
      toast(`Restored ${toolName}`, 'success')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Restore failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const pruneTool = async (toolName: string) => {
    setBusy(true)
    try {
      await api('/api/economy/tools/prune', {
        method: 'POST',
        body: JSON.stringify({ tool_name: toolName }),
      })
      toast(`Deferred ${toolName}`, 'info')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Defer failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const reauditTools = async () => {
    setBusy(true)
    try {
      const res = await api<{ ok: boolean; restored: number }>('/api/economy/tools/reaudit', {
        method: 'POST',
      })
      toast(`Re-audited (${res.restored} restored)`, 'info')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Re-audit failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const resetToolCircuit = async (toolName: string) => {
    setBusy(true)
    try {
      await api(`/api/tools/health/${encodeURIComponent(toolName)}/reset`, { method: 'POST' })
      toast(`Reset health for ${toolName}`, 'success')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Health reset failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const repinMcpTool = async (serverName: string, toolName: string) => {
    setBusy(true)
    try {
      await api(
        `/api/mcp/pins/${encodeURIComponent(serverName)}/${encodeURIComponent(toolName)}/repin`,
        { method: 'POST' },
      )
      toast(`Re-pinned ${serverName}::${toolName}`, 'success')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Re-pin failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const scanDebt = async () => {
    setScanningDebt(true)
    try {
      const data = await api<DebtScanReport>('/api/economy/minimalism/debt')
      setDebtReport(data)
      setInspectorTab('audit')
      toast(`${data.total_found} debt markers in ${data.files_scanned} files`, 'info')
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Debt scan failed', 'error')
    } finally {
      setScanningDebt(false)
    }
  }

  const runBloatAudit = async () => {
    setRunningAudit(true)
    try {
      const data = await api<MinimalismAuditPayload>('/api/economy/minimalism/audit')
      setAuditPayload(data)
      setInspectorTab('audit')
      toast(
        `${data.repo.files_scanned} files · ${data.repo.dormant_dependencies.length} dormant deps`,
        'info',
      )
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Audit failed', 'error')
    } finally {
      setRunningAudit(false)
    }
  }

  const runDiscover = async () => {
    setDiscovering(true)
    try {
      const res = await api<{ opportunities: MissedSavingsOpportunity[] }>(
        '/api/economy/discover?limit=8',
      )
      setDiscovered(res.opportunities || [])
      setInspectorTab('filters')
      if ((res.opportunities || []).length === 0) {
        toast('No missed savings found', 'info')
      } else {
        toast(`Found ${res.opportunities.length} opportunities`, 'info')
      }
    } catch (e: any) {
      toast(e?.message || 'Scan failed', 'error')
    } finally {
      setDiscovering(false)
    }
  }

  const verifyProjectFilters = async () => {
    setBusy(true)
    try {
      const rep = await api<CustomFilterVerifyReport>('/api/economy/filters/verify')
      setFilterVerify(rep)
      toast(
        rep.exists
          ? `filters.toml: ${rep.valid ? 'valid' : 'invalid'} · ${rep.rule_count} rules`
          : 'No .zenko/filters.toml found',
        rep.valid ? 'success' : 'error',
      )
    } catch (e: any) {
      toast(e?.message || 'Verify failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const toggleProjectFilterTrust = async (trust: boolean) => {
    setBusy(true)
    try {
      if (trust) {
        const res = await api<{ ok: boolean; sha256: string; verify: CustomFilterVerifyReport }>(
          '/api/economy/filters/trust',
          { method: 'POST' },
        )
        setFilterVerify(res.verify)
        toast(`Trusted (${res.sha256.slice(0, 12)}…)`, 'success')
      } else {
        await api('/api/economy/filters/trust', { method: 'DELETE' })
        toast('Trust revoked', 'info')
      }
      await refresh()
    } catch (e: any) {
      toast(e?.message || 'Trust update failed', 'error')
    } finally {
      setBusy(false)
    }
  }

  const copyMarkdownSummary = async () => {
    if (!report) return
    const s = report.summary
    const m = report.code_metrics
    const churnTotal = (m?.lines_added ?? 0) + (m?.lines_deleted ?? 0)
    const delRatio = churnTotal > 0 ? (((m?.lines_deleted ?? 0) / churnTotal) * 100).toFixed(1) : '0.0'
    const md = [
      `### Zenko Efficiency Report (\`${report.repo_scope}\`)`,
      `- **Net Token ROI:** ${s.net_tokens_saved >= 0 ? '+' : ''}${s.net_tokens_saved} tok (~$${s.estimated_usd_saved.toFixed(4)}) [Read-Less +${s.read_less_tokens_saved} · Output-Dedup +${s.output_dedup_tokens_saved ?? 0} · Shunt +${s.shunt_tokens_saved ?? 0} · Tool-Prune +${s.tool_prune_tokens_saved} · Overhead -${s.overhead_tokens}]`,
      `- **Micro-Skills:** ${s.active_micro_skills} active, ${s.candidate_micro_skills} candidate, ${s.retired_micro_skills} retired`,
      `- **Tool Pruning & Loop Guard:** ${s.pruned_tools_count} deferred · P90=${s.p90_turn_calls} (envelope ${s.envelope_calls})`,
      `- **Code Minimalism (\`${report.config.minimalism_mode}\`):** +${m?.lines_added ?? 0} / -${m?.lines_deleted ?? 0} LOC (deletion ratio ${delRatio}%, ${m?.debt_markers_last_seen ?? 0} debt markers)`,
    ].join('\n')
    try {
      await navigator.clipboard.writeText(md)
      setCopiedSummary(true)
      toast('Copied summary', 'success')
      window.setTimeout(() => setCopiedSummary(false), 1800)
    } catch {
      toast('Clipboard unavailable', 'error')
    }
  }

  const cfg = report?.config
  const sum = report?.summary
  const codeMetrics = report?.code_metrics
  const minimalismOptions =
    report?.minimalism_modes && report.minimalism_modes.length > 0
      ? report.minimalism_modes.map((m) => ({ id: m.id, label: m.label }))
      : MINIMALISM_LEVELS
  const enabled = cfg?.enabled ?? true
  const activeMinMode: CodeMinimalismMode = cfg?.minimalism_mode ?? 'lite'

  const tabCounts: Record<InspectorTab, number> = {
    skills: report?.micro_skills.length ?? 0,
    tools: report?.tool_usage.length ?? 0,
    lattice:
      (lattice?.catalog.open_circuits ?? 0) +
      (lattice?.catalog.quarantined_mcp_pins ?? 0) ||
      (lattice?.health.length ?? 0),
    filters: report?.by_command?.length ?? 0,
    audit: (auditPayload ? 1 : 0) + (debtReport ? debtReport.total_found : 0),
  }

  return (
    <div className="flex flex-col gap-6">
      {/* 1. Architectural Top Control Rail */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border)] pb-4">
        <div className="flex flex-wrap items-center gap-3">
          <label className="inline-flex cursor-pointer items-center gap-2">
            <Zap
              size={14}
              style={{ color: enabled ? 'var(--accent)' : 'var(--muted)' }}
            />
            <SettingsSwitch
              label="Enable Token Economy"
              checked={enabled}
              disabled={busy || !cfg}
              onToggle={() => updateEconomyCfg({ enabled: !enabled })}
            />
            <span className="text-[13px] font-medium text-[var(--fg)]">
              {enabled ? 'Active' : 'Paused'}
            </span>
          </label>
          {report?.repo_scope ? (
            <span className="inline-flex items-center gap-1.5 border-l border-[var(--border)] pl-3 font-mono text-[11.5px] text-[var(--muted)]">
              <GitBranch size={12.5} />
              <span>{report.repo_scope}</span>
            </span>
          ) : null}
        </div>

        <div className="flex items-center gap-1.5">
          {report ? (
            <button
              type="button"
              onClick={copyMarkdownSummary}
              className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
            >
              {copiedSummary ? <Check size={12} /> : <Copy size={12} />}
              <span>{copiedSummary ? 'Copied' : 'Export'}</span>
            </button>
          ) : null}
          <button
            type="button"
            onClick={refresh}
            disabled={loading}
            aria-label="Refresh telemetry"
            title="Refresh"
            className="z-btn z-btn-secondary z-btn-icon h-7 w-7 rounded-[6px]"
          >
            <RefreshCw size={12} className={loading ? 'animate-spin' : ''} />
          </button>
        </div>
      </div>

      {/* 2. Open Oversized Editorial Telemetry Figures (no boxes!) */}
      {sum ? (
        <div className="grid grid-cols-1 gap-4 border-b border-[var(--border)] pb-6 sm:grid-cols-3 sm:gap-0 sm:divide-x sm:divide-[var(--border)]">
          <div className="flex flex-col gap-1 sm:pr-5">
            <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
              <Activity size={12.5} style={{ color: 'var(--accent)' }} />
              <span>Net saved</span>
            </span>
            <span
              className="text-[26px] font-semibold leading-none tracking-[-0.03em] tabular-nums"
              style={{ color: sum.net_tokens_saved > 0 ? 'var(--accent)' : 'var(--fg)' }}
            >
              {sum.net_tokens_saved >= 0 ? '+' : '-'}
              {formatCompactTokens(Math.abs(sum.net_tokens_saved))}
            </span>
            <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
              ~${sum.estimated_usd_saved.toFixed(4)}
            </span>
          </div>

          <div className="flex flex-col gap-1 sm:px-5">
            <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
              <Sparkles size={12.5} />
              <span>Micro-skills</span>
            </span>
            <span className="text-[26px] font-semibold leading-none tracking-[-0.03em] tabular-nums text-[var(--fg)]">
              {sum.active_micro_skills}
            </span>
            <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
              {sum.candidate_micro_skills} pending · {sum.retired_micro_skills} retired
            </span>
          </div>

          <div className="flex flex-col gap-1 sm:pl-5">
            <span className="inline-flex items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
              <Scissors size={12.5} />
              <span>Deferred tools</span>
            </span>
            <span className="text-[26px] font-semibold leading-none tracking-[-0.03em] tabular-nums text-[var(--fg)]">
              {sum.pruned_tools_count}
            </span>
            <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
              {sum.baseline_samples > 0
                ? `P90 ${sum.p90_turn_calls} · cap ${sum.envelope_calls}`
                : 'Learning baseline'}
            </span>
          </div>
        </div>
      ) : null}

      {/* 3. Code Minimalism Underline Track */}
      {cfg ? (
        <section className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <FileCode2 size={14} className="text-[var(--muted)]" />
              <span className="text-[13px] font-semibold text-[var(--fg)]">Code minimalism</span>
              {codeMetrics ? (
                <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                  +{codeMetrics.lines_added} / -{codeMetrics.lines_deleted} LOC
                </span>
              ) : null}
            </div>
            <div className="flex items-center gap-1">
              <button
                type="button"
                disabled={runningAudit}
                onClick={runBloatAudit}
                className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
              >
                <FolderSearch size={12} />
                <span>{runningAudit ? 'Auditing…' : 'Audit'}</span>
              </button>
              <button
                type="button"
                disabled={scanningDebt}
                onClick={scanDebt}
                className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
              >
                <Bookmark size={12} />
                <span>{scanningDebt ? 'Scanning…' : 'Debt'}</span>
              </button>
            </div>
          </div>

          <div
            role="tablist"
            aria-label="Code minimalism level"
            className="grid grid-cols-4 border-b border-[var(--border)]"
          >
            {minimalismOptions.map((lvl) => {
              const active = activeMinMode === lvl.id
              return (
                <button
                  key={lvl.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  disabled={busy}
                  onClick={() => updateEconomyCfg({ minimalism_mode: lvl.id })}
                  className={cn(
                    'relative cursor-pointer py-2 text-center text-[12.5px] font-medium transition-colors disabled:opacity-50',
                    active ? 'text-[var(--fg)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <span>{lvl.label}</span>
                  {active ? (
                    <span
                      className="absolute inset-x-0 -bottom-px h-[2px]"
                      style={{ backgroundColor: 'var(--accent)' }}
                    />
                  ) : null}
                </button>
              )
            })}
          </div>
        </section>
      ) : null}

      {/* 4. Compact 2-Column Guard Matrix */}
      {cfg ? (
        <section className="flex flex-col gap-2">
          <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
            Guards
          </div>
          <div className="grid grid-cols-1 gap-px overflow-hidden rounded-[6px] border border-[var(--border)] bg-[var(--border)] sm:grid-cols-2">
            {ECONOMY_TOGGLES.map((item, idx) => {
              const Icon = item.icon
              const on = Boolean(cfg[item.key])
              const isOddLast = ECONOMY_TOGGLES.length % 2 === 1 && idx === ECONOMY_TOGGLES.length - 1
              return (
                <div
                  key={item.key}
                  className={cn(
                    'flex items-center justify-between gap-3 bg-[var(--surface)] px-3.5 py-3',
                    isOddLast && 'sm:col-span-2',
                    !enabled && 'opacity-50',
                  )}
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <Icon
                      size={14}
                      className="shrink-0"
                      style={{ color: on && enabled ? 'var(--accent)' : 'var(--muted)' }}
                    />
                    <div className="min-w-0">
                      <div className="truncate text-[12.5px] font-medium text-[var(--fg)]">
                        {item.label}
                      </div>
                      <div className="truncate text-[11px] text-[var(--muted)]">{item.hint}</div>
                    </div>
                  </div>
                  <SettingsSwitch
                    label={item.label}
                    checked={on}
                    disabled={busy || !enabled}
                    onToggle={() => updateEconomyCfg({ [item.key]: !on })}
                  />
                </div>
              )
            })}
          </div>
        </section>
      ) : null}

      {/* 5. Underlined Tab Workbench */}
      {report ? (
        <section className="flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)]">
            <div role="tablist" aria-label="Economy inspector" className="flex items-center gap-4">
              {INSPECTOR_TABS.map((tab) => {
                const Icon = tab.icon
                const active = inspectorTab === tab.id
                const count = tabCounts[tab.id]
                return (
                  <button
                    key={tab.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setInspectorTab(tab.id)}
                    className={cn(
                      'relative inline-flex cursor-pointer items-center gap-1.5 pb-2.5 text-[12.5px] font-medium transition-colors',
                      active ? 'text-[var(--fg)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
                    )}
                  >
                    <Icon size={13} style={active ? { color: 'var(--accent)' } : undefined} />
                    <span>{tab.label}</span>
                    <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                      {count}
                    </span>
                    {active ? (
                      <span
                        className="absolute inset-x-0 -bottom-px h-[2px]"
                        style={{ backgroundColor: 'var(--accent)' }}
                      />
                    ) : null}
                  </button>
                )
              })}
            </div>

            <div className="pb-1.5">
              {inspectorTab === 'tools' && (report.pruned_tools.length ?? 0) > 0 ? (
                <button
                  type="button"
                  disabled={busy}
                  onClick={reauditTools}
                  className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
                >
                  <RotateCcw size={11.5} /> Re-audit
                </button>
              ) : inspectorTab === 'filters' ? (
                <button
                  type="button"
                  disabled={discovering}
                  onClick={runDiscover}
                  className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
                >
                  <Search size={11.5} /> {discovering ? 'Scanning…' : 'Scan'}
                </button>
              ) : null}
            </div>
          </div>

          <div className="overflow-hidden rounded-[6px] border border-[var(--border)] bg-[var(--surface)]">
            {inspectorTab === 'skills' ? (
              <div className="flex flex-col">
                <div className="flex flex-col gap-2 border-b border-[var(--border)] p-3.5">
                  <input
                    value={newFact}
                    onChange={(e) => setNewFact(e.target.value)}
                    placeholder="Add repo fact…"
                    className="h-8.5 w-full rounded-[6px] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 focus:border-[var(--accent)] focus:outline-none"
                  />
                  <div className="flex gap-2">
                    <input
                      value={newFixedCmd}
                      onChange={(e) => setNewFixedCmd(e.target.value)}
                      placeholder="Command (optional)"
                      className="h-8 flex-1 rounded-[6px] border border-[var(--border)] bg-[var(--bg)] px-2.5 font-mono text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 focus:border-[var(--accent)] focus:outline-none"
                    />
                    <button
                      type="button"
                      disabled={busy || !newFact.trim()}
                      onClick={addMicroSkill}
                      className="z-btn z-btn-secondary z-btn-sm shrink-0 rounded-[6px]"
                    >
                      <Plus size={12} /> Add
                    </button>
                  </div>
                </div>
                {report.micro_skills.length === 0 ? (
                  <div className="px-4 py-5 text-[12px] text-[var(--muted)]">No micro-skills yet.</div>
                ) : (
                  <div className="max-h-64 divide-y divide-[var(--border)] overflow-y-auto">
                    {report.micro_skills.map((ms) => (
                      <div key={ms.id} className="flex items-start justify-between gap-3 px-4 py-2.5">
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <SettingsBadge
                              label={ms.status}
                              tone={ms.status === 'active' ? 'accent' : 'neutral'}
                            />
                            <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                              {ms.corroborations}× · {ms.need_hits}/{ms.exposures}
                            </span>
                          </div>
                          <p className="mt-1 text-[12.5px] leading-snug text-[var(--fg)]">{ms.fact}</p>
                        </div>
                        {ms.status !== 'retired' ? (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => retireSkill(ms.id)}
                            title="Retire"
                            className="z-btn z-btn-ghost z-btn-sm shrink-0 px-1.5 text-[var(--muted)] hover:text-[var(--fg)]"
                          >
                            <Trash2 size={12} />
                          </button>
                        ) : null}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ) : null}

            {inspectorTab === 'tools' ? (
              report.tool_usage.length === 0 ? (
                <div className="px-4 py-5 text-[12px] text-[var(--muted)]">No tool usage yet.</div>
              ) : (
                <div className="max-h-64 divide-y divide-[var(--border)] overflow-y-auto">
                  {report.tool_usage.slice(0, 24).map((tu) => (
                    <div
                      key={tu.tool_name}
                      className="flex items-center justify-between gap-3 px-4 py-2.5 text-[12px]"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="truncate font-mono text-[var(--fg)]">{tu.tool_name}</span>
                        {tu.pruned_to_deferred ? <SettingsBadge label="Deferred" tone="accent" /> : null}
                        {tu.manually_pinned ? <SettingsBadge label="Pinned" /> : null}
                      </div>
                      <div className="flex shrink-0 items-center gap-2.5">
                        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
                          {tu.call_count} · ~{tu.estimated_schema_tokens}t
                        </span>
                        {tu.pruned_to_deferred ? (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => restoreTool(tu.tool_name, true)}
                            className="z-btn z-btn-secondary z-btn-sm rounded-[6px]"
                          >
                            Restore
                          </button>
                        ) : (
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => pruneTool(tu.tool_name)}
                            className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
                          >
                            Defer
                          </button>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              )
            ) : null}

            {inspectorTab === 'lattice' ? (
              !lattice ? (
                <div className="px-4 py-5 text-[12px] text-[var(--muted)]">
                  Loading tool lattice telemetry…
                </div>
              ) : (
                <div className="divide-y divide-[var(--border)]">
                  {/* Compact 4-metric lattice strip */}
                  <div className="grid grid-cols-2 gap-px bg-[var(--border)] sm:grid-cols-4">
                    <div className="bg-[var(--surface)] px-3.5 py-2.5">
                      <div className="text-[10.5px] uppercase tracking-[0.06em] text-[var(--muted)]">
                        Catalog
                      </div>
                      <div className="mt-0.5 font-mono text-[13px] font-medium tabular-nums text-[var(--fg)]">
                        {lattice.catalog.eager_tools}E · {lattice.catalog.deferred_tools}D
                        {lattice.catalog.mcp_tools > 0 ? ` · ${lattice.catalog.mcp_tools}M` : ''}
                      </div>
                    </div>
                    <div className="bg-[var(--surface)] px-3.5 py-2.5">
                      <div className="text-[10.5px] uppercase tracking-[0.06em] text-[var(--muted)]">
                        Read Cache
                      </div>
                      <div className="mt-0.5 font-mono text-[13px] font-medium tabular-nums text-[var(--fg)]">
                        {Math.round(lattice.read_cache.hit_rate * 100)}%
                        <span className="ml-1.5 text-[11px] font-normal text-[var(--muted)]">
                          {lattice.read_cache.hits}/{lattice.read_cache.hits + lattice.read_cache.misses}
                        </span>
                      </div>
                    </div>
                    <div className="bg-[var(--surface)] px-3.5 py-2.5">
                      <div className="text-[10.5px] uppercase tracking-[0.06em] text-[var(--muted)]">
                        Open Circuits
                      </div>
                      <div
                        className="mt-0.5 font-mono text-[13px] font-medium tabular-nums"
                        style={
                          lattice.catalog.open_circuits > 0
                            ? { color: 'var(--accent)' }
                            : undefined
                        }
                      >
                        {lattice.catalog.open_circuits}
                      </div>
                    </div>
                    <div className="bg-[var(--surface)] px-3.5 py-2.5">
                      <div className="text-[10.5px] uppercase tracking-[0.06em] text-[var(--muted)]">
                        MCP Quarantine
                      </div>
                      <div
                        className="mt-0.5 font-mono text-[13px] font-medium tabular-nums"
                        style={
                          lattice.catalog.quarantined_mcp_pins > 0
                            ? { color: 'var(--accent)' }
                            : undefined
                        }
                      >
                        {lattice.catalog.quarantined_mcp_pins}
                        <span className="ml-1.5 text-[11px] font-normal text-[var(--muted)]">
                          / {lattice.mcp_pins.length} pins
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* Tool Health & Circuit Breakers */}
                  <div className="flex flex-col">
                    <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--bg)] px-4 py-2 text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
                      <span>Tool Health ({lattice.health.length})</span>
                      <span className="font-mono text-[10.5px] normal-case">
                        drift {lattice.read_cache.external_drift_drops} · epoch{' '}
                        {lattice.read_cache.stale_epoch_drops}
                      </span>
                    </div>
                    {lattice.health.length === 0 ? (
                      <div className="px-4 py-3.5 text-[12px] text-[var(--muted)]">
                        No tracked tool health samples yet.
                      </div>
                    ) : (
                      <div className="max-h-48 divide-y divide-[var(--border)] overflow-y-auto">
                        {lattice.health.slice(0, 20).map((h) => (
                          <div
                            key={h.tool_name}
                            className="flex items-center justify-between gap-3 px-4 py-2 text-[12px]"
                          >
                            <div className="flex min-w-0 items-center gap-2">
                              <span className="truncate font-mono text-[var(--fg)]">
                                {h.tool_name}
                              </span>
                              {h.circuit_open ? (
                                <SettingsBadge label="Circuit Open" tone="accent" />
                              ) : null}
                            </div>
                            <div className="flex shrink-0 items-center gap-2.5 font-mono text-[11.5px] tabular-nums">
                              <span className="text-[var(--muted)]">
                                {Math.round(h.posterior_mean * 100)}% · {h.total_calls}×
                                {h.consecutive_failures > 0
                                  ? ` · ${h.consecutive_failures} err`
                                  : ''}
                              </span>
                              {h.circuit_open || h.consecutive_failures > 0 ? (
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => resetToolCircuit(h.tool_name)}
                                  className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
                                >
                                  Reset
                                </button>
                              ) : null}
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>

                  {/* MCP Schema Pins & Quarantine */}
                  {lattice.mcp_pins.length > 0 ? (
                    <div className="flex flex-col">
                      <div className="border-b border-[var(--border)] bg-[var(--bg)] px-4 py-2 text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
                        MCP Schema Pins ({lattice.mcp_pins.length})
                      </div>
                      <div className="max-h-44 divide-y divide-[var(--border)] overflow-y-auto">
                        {lattice.mcp_pins.map((pin) => (
                          <div
                            key={`${pin.server_name}::${pin.tool_name}`}
                            className="flex items-center justify-between gap-3 px-4 py-2 text-[12px]"
                          >
                            <div className="min-w-0">
                              <div className="flex items-center gap-2">
                                <span className="truncate font-mono text-[var(--fg)]">
                                  {pin.server_name}::{pin.tool_name}
                                </span>
                                {pin.quarantined ? (
                                  <SettingsBadge label="Quarantined" tone="accent" />
                                ) : null}
                              </div>
                              {pin.quarantine_reason ? (
                                <div className="truncate text-[11px] text-[var(--muted)]">
                                  {pin.quarantine_reason}
                                </div>
                              ) : null}
                            </div>
                            <div className="flex shrink-0 items-center gap-2 font-mono text-[11px] text-[var(--muted)]">
                              <span>{pin.schema_sha256.slice(0, 10)}</span>
                              {pin.quarantined ? (
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => repinMcpTool(pin.server_name, pin.tool_name)}
                                  className="z-btn z-btn-secondary z-btn-sm rounded-[6px]"
                                >
                                  Re-Pin
                                </button>
                              ) : null}
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>
                  ) : null}

                  {/* Learned Jargon & Transition Graph */}
                  <div className="grid grid-cols-1 divide-y divide-[var(--border)] sm:grid-cols-2 sm:divide-x sm:divide-y-0">
                    <div className="flex flex-col gap-1.5 p-3.5 font-mono text-[11.5px]">
                      <span className="font-sans text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
                        Learned Jargon ({lattice.jargon_aliases.length})
                      </span>
                      {lattice.jargon_aliases.length === 0 ? (
                        <span className="font-sans text-[12px] text-[var(--muted)]">None yet.</span>
                      ) : (
                        lattice.jargon_aliases.slice(0, 8).map((j) => (
                          <div
                            key={`${j.stem}->${j.tool_name}`}
                            className="flex items-center justify-between gap-2"
                          >
                            <span className="truncate text-[var(--fg)]">
                              {j.stem} → {j.tool_name}
                            </span>
                            <span className="shrink-0 tabular-nums text-[var(--muted)]">
                              {Math.round(j.precision * 100)}% ({j.pos})
                            </span>
                          </div>
                        ))
                      )}
                    </div>
                    <div className="flex flex-col gap-1.5 p-3.5 font-mono text-[11.5px]">
                      <span className="font-sans text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--muted)]">
                        Top Transitions ({lattice.transitions.length})
                      </span>
                      {lattice.transitions.length === 0 ? (
                        <span className="font-sans text-[12px] text-[var(--muted)]">None yet.</span>
                      ) : (
                        lattice.transitions.slice(0, 8).map((tr) => (
                          <div
                            key={`${tr.from_tool}->${tr.to_tool}`}
                            className="flex items-center justify-between gap-2"
                          >
                            <span className="truncate text-[var(--fg)]">
                              {tr.from_tool} → {tr.to_tool}
                            </span>
                            <span className="shrink-0 tabular-nums text-[var(--muted)]">
                              {tr.count}×
                            </span>
                          </div>
                        ))
                      )}
                    </div>
                  </div>
                </div>
              )
            ) : null}

            {inspectorTab === 'filters' ? (
              <div className="flex flex-col">
                {report.filter_status?.project_file_exists ? (
                  <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] px-4 py-2.5 text-[12px]">
                    <div className="flex items-center gap-2">
                      <span className="font-mono text-[var(--fg)]">.zenko/filters.toml</span>
                      <SettingsBadge
                        label={
                          report.filter_status.trusted
                            ? `Trusted · ${report.filter_status.rule_count}`
                            : `Untrusted · ${report.filter_status.rule_count}`
                        }
                        tone={report.filter_status.trusted ? 'accent' : 'neutral'}
                      />
                    </div>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        disabled={busy}
                        onClick={verifyProjectFilters}
                        className="z-btn z-btn-ghost z-btn-sm rounded-[6px]"
                      >
                        Verify
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => toggleProjectFilterTrust(!report.filter_status?.trusted)}
                        className="z-btn z-btn-secondary z-btn-sm rounded-[6px]"
                      >
                        {report.filter_status.trusted ? 'Revoke' : 'Trust'}
                      </button>
                    </div>
                  </div>
                ) : null}

                {filterVerify && filterVerify.exists && !filterVerify.valid ? (
                  <div className="border-b border-[var(--border)] bg-[var(--bg)] px-4 py-2.5 font-mono text-[11.5px] text-[var(--muted)]">
                    {(filterVerify.errors || []).map((err, i) => (
                      <div key={i}>error: {err}</div>
                    ))}
                    {(filterVerify.test_failures || []).map((tf, i) => (
                      <div key={i}>
                        FAIL [{tf.filter_name}::{tf.test_name}]
                      </div>
                    ))}
                  </div>
                ) : null}

                {(report.by_command?.length ?? 0) === 0 ? (
                  <div className="px-4 py-5 text-[12px] text-[var(--muted)]">No command savings yet.</div>
                ) : (
                  <div className="divide-y divide-[var(--border)]">
                    {report.by_command!.map((c) => (
                      <div
                        key={c.command_family}
                        className="flex items-center justify-between gap-3 px-4 py-2.5 text-[12px]"
                      >
                        <span className="truncate font-mono text-[var(--fg)]">{c.command_family}</span>
                        <div className="flex shrink-0 items-center gap-3 font-mono text-[11.5px] tabular-nums">
                          <span className="text-[var(--muted)]">
                            {c.calls}×{c.raw_bypasses ? ` (${c.raw_bypasses} raw)` : ''}
                          </span>
                          <span className="font-medium" style={{ color: 'var(--accent)' }}>
                            +{formatCompactTokens(c.tokens_saved)}
                          </span>
                        </div>
                      </div>
                    ))}
                  </div>
                )}

                {discovered && discovered.length > 0 ? (
                  <div className="border-t border-[var(--border)] p-3.5">
                    <div className="mb-2 flex items-center justify-between text-[11.5px] text-[var(--muted)]">
                      <span>Missed ({discovered.length})</span>
                      <button
                        type="button"
                        onClick={async () => {
                          const snippet =
                            'schema_version = 1\n\n' +
                            discovered.map((d) => d.suggested_filter_toml).join('\n')
                          try {
                            await navigator.clipboard.writeText(snippet)
                            toast('Copied filters.toml', 'success')
                          } catch {
                            toast('Clipboard unavailable', 'error')
                          }
                        }}
                        className="cursor-pointer font-medium hover:underline"
                        style={{ color: 'var(--accent)' }}
                      >
                        Copy TOML
                      </button>
                    </div>
                    <div className="divide-y divide-[var(--border)] rounded-[6px] border border-[var(--border)] bg-[var(--bg)]">
                      {discovered.map((item) => (
                        <div
                          key={item.command_prefix}
                          className="flex items-center justify-between gap-3 px-3 py-2 font-mono text-[11.5px]"
                        >
                          <span className="truncate text-[var(--fg)]">{item.command_prefix}</span>
                          <span className="shrink-0 tabular-nums text-[var(--muted)]">
                            {item.calls}× · ~{formatCompactTokens(item.estimated_missed_tokens)}t
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                ) : null}
              </div>
            ) : null}

            {inspectorTab === 'audit' ? (
              !auditPayload && !debtReport ? (
                <div className="flex items-center justify-between gap-3 px-4 py-5 text-[12px] text-[var(--muted)]">
                  <span>No scan results yet.</span>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={runningAudit}
                      onClick={runBloatAudit}
                      className="z-btn z-btn-secondary z-btn-sm rounded-[6px]"
                    >
                      {runningAudit ? 'Auditing…' : 'Audit'}
                    </button>
                    <button
                      type="button"
                      disabled={scanningDebt}
                      onClick={scanDebt}
                      className="z-btn z-btn-secondary z-btn-sm rounded-[6px]"
                    >
                      {scanningDebt ? 'Scanning…' : 'Debt'}
                    </button>
                  </div>
                </div>
              ) : (
                <div className="divide-y divide-[var(--border)]">
                  {auditPayload ? (
                    <div className="flex flex-col gap-2.5 p-4 text-[12px]">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="font-medium text-[var(--fg)]">
                          {auditPayload.repo.files_scanned} files · {auditPayload.repo.total_lines} LOC
                        </span>
                        <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
                          +{auditPayload.diff.lines_added} / -{auditPayload.diff.lines_deleted}
                        </span>
                      </div>
                      {auditPayload.diff.findings.length > 0 ? (
                        <div className="flex flex-col gap-1 rounded-[6px] border border-[var(--border)] bg-[var(--bg)] p-2.5 font-mono text-[11.5px]">
                          {auditPayload.diff.findings.map((f, idx) => (
                            <span key={idx} className="text-[var(--fg)]">
                              {f}
                            </span>
                          ))}
                        </div>
                      ) : null}
                      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <div className="flex flex-col gap-1 font-mono text-[11.5px]">
                          <span className="text-[var(--muted)]">
                            Dormant ({auditPayload.repo.dormant_dependencies.length})
                          </span>
                          {auditPayload.repo.dormant_dependencies.length === 0 ? (
                            <span className="text-[var(--muted)]">None</span>
                          ) : (
                            auditPayload.repo.dormant_dependencies.slice(0, 8).map((dep, i) => (
                              <span key={i} className="truncate text-[var(--fg)]">
                                {dep.package} <span className="text-[var(--muted)]">({dep.manifest})</span>
                              </span>
                            ))
                          )}
                        </div>
                        <div className="flex flex-col gap-1 font-mono text-[11.5px]">
                          <span className="text-[var(--muted)]">
                            Duplicates ({auditPayload.repo.duplicate_symbols.length}) · Wrappers (
                            {auditPayload.repo.thin_wrappers.length})
                          </span>
                          {auditPayload.repo.duplicate_symbols.length === 0 &&
                          auditPayload.repo.thin_wrappers.length === 0 ? (
                            <span className="text-[var(--muted)]">None</span>
                          ) : (
                            <>
                              {auditPayload.repo.duplicate_symbols.slice(0, 4).map((dup, i) => (
                                <span key={`d-${i}`} className="truncate text-[var(--fg)]">
                                  {dup.symbol} · {dup.locations.slice(0, 2).join(', ')}
                                </span>
                              ))}
                              {auditPayload.repo.thin_wrappers.slice(0, 4).map((w, i) => (
                                <span key={`w-${i}`} className="truncate text-[var(--fg)]">
                                  {w.name} · {w.path}:L{w.line}
                                </span>
                              ))}
                            </>
                          )}
                        </div>
                      </div>
                    </div>
                  ) : null}

                  {debtReport ? (
                    <div className="flex flex-col gap-2 p-4">
                      <span className="text-[12px] font-medium text-[var(--fg)]">
                        Debt ({debtReport.total_found} in {debtReport.files_scanned} files)
                      </span>
                      {debtReport.items.length === 0 ? (
                        <span className="text-[12px] text-[var(--muted)]">None.</span>
                      ) : (
                        <div className="max-h-52 divide-y divide-[var(--border)] overflow-y-auto rounded-[6px] border border-[var(--border)] bg-[var(--bg)] font-mono text-[11.5px]">
                          {debtReport.items.slice(0, 30).map((d, idx) => (
                            <div key={`${d.path}:${d.line}:${idx}`} className="flex items-baseline gap-2 px-3 py-1.5">
                              <span style={{ color: 'var(--accent)' }}>{d.marker}</span>
                              <span className="shrink-0 text-[var(--muted)]">
                                {d.path}:L{d.line}
                              </span>
                              <span className="truncate text-[var(--fg)]">{d.text}</span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  ) : null}
                </div>
              )
            ) : null}
          </div>
        </section>
      ) : null}
    </div>
  )
}
