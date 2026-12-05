/**
 * Zenko Shield — Zero-LLM Harness Security & Hygiene Scorecard.
 * Audits ExecPolicy, Vault/secrets, network auth, MCP servers, lifecycle hooks,
 * skills integrity, prompt documents, and workspace .gitignore hygiene via `/api/audit`.
 * Strictly inherits the active global 60/30/10 theme tokens (zero competing rainbow hues).
 */
import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Download,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from 'lucide-react'
import { api } from '@/lib/api'
import type { AuditCategory, AuditSeverity, HarnessAuditReport } from '@/lib/types'

const SEVERITY_STYLE: Record<AuditSeverity, { border: string; color: string; label: string }> = {
  critical: { border: 'var(--destructive)', color: 'var(--destructive)', label: 'CRITICAL' },
  high: { border: 'var(--destructive)', color: 'var(--destructive)', label: 'HIGH' },
  medium: { border: 'var(--accent)', color: 'var(--accent)', label: 'MEDIUM' },
  low: { border: 'var(--border)', color: 'var(--fg)', label: 'LOW' },
  info: { border: 'var(--border)', color: 'var(--muted)', label: 'INFO' },
}

const SEVERITY_FILTERS: ReadonlyArray<{ id: 'all' | AuditSeverity; label: string }> = [
  { id: 'all', label: 'All' },
  { id: 'critical', label: 'Critical' },
  { id: 'high', label: 'High' },
  { id: 'medium', label: 'Medium' },
  { id: 'low', label: 'Low' },
  { id: 'info', label: 'Info' },
]

function gradeAccentColor(grade: string): string {
  switch (grade) {
    case 'A':
    case 'B':
      return 'var(--accent)'
    case 'C':
      return 'var(--fg)'
    default:
      return 'var(--destructive)'
  }
}

export function ShieldAuditPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [report, setReport] = useState<HarnessAuditReport | null>(null)
  const [loading, setLoading] = useState(false)
  const [exportingSarif, setExportingSarif] = useState(false)
  const [selectedCategory, setSelectedCategory] = useState<'all' | AuditCategory>('all')
  const [selectedSeverity, setSelectedSeverity] = useState<'all' | AuditSeverity>('all')
  const [showPassed, setShowPassed] = useState(false)

  const runAudit = useCallback(
    async (notify: boolean) => {
      setLoading(true)
      try {
        const res = await api<HarnessAuditReport>('/api/audit', { method: 'POST' })
        setReport(res)
        if (notify) {
          toast(
            `Zenko Shield: Grade ${res.grade} (${res.score}/100 · ${res.findings.length} finding(s))`,
            res.critical_count > 0 || res.high_count > 0 ? 'error' : 'success',
          )
        }
      } catch (e: any) {
        toast(e?.message || 'Harness security audit failed', 'error')
      } finally {
        setLoading(false)
      }
    },
    [toast],
  )

  useEffect(() => {
    void runAudit(false)
  }, [runAudit])

  const handleExportSarif = useCallback(async () => {
    setExportingSarif(true)
    try {
      const sarif = await api<Record<string, unknown>>('/api/audit?format=sarif', {
        method: 'POST',
      })
      const blob = new Blob([JSON.stringify(sarif, null, 2)], {
        type: 'application/sarif+json',
      })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = 'zenko-shield-audit.sarif.json'
      document.body.appendChild(a)
      a.click()
      a.remove()
      URL.revokeObjectURL(url)
      toast('Exported SARIF v2.1.0 report (zenko-shield-audit.sarif.json)', 'success')
    } catch (e: any) {
      toast(e?.message || 'SARIF export failed', 'error')
    } finally {
      setExportingSarif(false)
    }
  }, [toast])

  const filteredFindings = useMemo(() => {
    if (!report) return []
    return report.findings.filter((f) => {
      if (selectedCategory !== 'all' && f.category !== selectedCategory) return false
      if (selectedSeverity !== 'all' && f.severity !== selectedSeverity) return false
      return true
    })
  }, [report, selectedCategory, selectedSeverity])

  const isHealthy = report ? report.critical_count === 0 && report.high_count === 0 : true
  const gradeColor = report ? gradeAccentColor(report.grade) : 'var(--muted)'

  return (
    <div className="z-surface-card flex flex-col gap-3.5 text-[12.5px]">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          {isHealthy ? (
            <ShieldCheck size={16} style={{ color: 'var(--accent)' }} />
          ) : (
            <ShieldAlert size={16} style={{ color: 'var(--destructive)' }} />
          )}
          <div>
            <div className="flex items-center gap-2">
              <strong className="text-[14px]">Zenko Shield — Harness Security Audit</strong>
              {report && (
                <span
                  className="rounded border px-1.5 py-0.5 font-mono text-[11px] font-semibold"
                  style={{ borderColor: gradeColor, color: gradeColor }}
                >
                  Grade {report.grade} · {report.score}/100
                </span>
              )}
            </div>
            <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">
              {report
                ? `${report.checks_run} deterministic checks across 8 domains · ${report.elapsed_ms}ms · zero LLM tokens`
                : 'Zero-LLM static scanner for ExecPolicy, Vault, Network, MCP, Hooks, Skills, Prompts & Workspace.'}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className="z-btn z-btn-ghost z-btn-sm flex items-center gap-1.5"
            disabled={loading || exportingSarif}
            onClick={() => void handleExportSarif()}
            title="Download OASIS SARIF v2.1.0 report for GitHub Code Scanning & IDE viewers"
          >
            <Download size={12} />
            {exportingSarif ? 'Exporting…' : 'Export SARIF'}
          </button>
          <button
            type="button"
            className="z-btn z-btn-sm flex items-center gap-1.5"
            disabled={loading}
            onClick={() => void runAudit(true)}
          >
            <RefreshCw size={12} className={loading ? 'animate-spin' : ''} />
            {loading ? 'Scanning…' : 'Run Audit'}
          </button>
        </div>
      </div>

      {report && (
        <>
          {/* 8-Domain Score Grid */}
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {report.categories.map((cat) => {
              const active = selectedCategory === cat.category
              const tone =
                cat.highest_severity === 'critical' || cat.highest_severity === 'high'
                  ? 'var(--destructive)'
                  : cat.score === 100
                    ? 'var(--accent)'
                    : 'var(--fg)'
              return (
                <button
                  key={cat.category}
                  type="button"
                  onClick={() =>
                    setSelectedCategory((prev) => (prev === cat.category ? 'all' : cat.category))
                  }
                  className="flex flex-col gap-1 rounded-[var(--radius-sm)] border bg-[var(--bg)] px-2.5 py-2 text-left transition-colors"
                  style={{
                    borderColor: active ? 'var(--accent)' : 'var(--border)',
                  }}
                >
                  <div className="flex items-center justify-between gap-1">
                    <span className="truncate text-[11px] font-medium text-[var(--fg)]">
                      {cat.label}
                    </span>
                    <span className="font-mono text-[11px] font-semibold" style={{ color: tone }}>
                      {cat.score}
                    </span>
                  </div>
                  <div className="font-mono text-[10px] text-[var(--muted)]">
                    {cat.findings_count === 0
                      ? `${cat.checks_run} clean`
                      : `${cat.findings_count} finding${cat.findings_count === 1 ? '' : 's'}`}
                  </div>
                </button>
              )
            })}
          </div>

          {/* Severity Filter Bar */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {SEVERITY_FILTERS.map((flt) => {
                const count =
                  flt.id === 'all'
                    ? report.findings.length
                    : flt.id === 'critical'
                      ? report.critical_count
                      : flt.id === 'high'
                        ? report.high_count
                        : flt.id === 'medium'
                          ? report.medium_count
                          : flt.id === 'low'
                            ? report.low_count
                            : report.info_count
                const active = selectedSeverity === flt.id
                return (
                  <button
                    key={flt.id}
                    type="button"
                    onClick={() => setSelectedSeverity(flt.id)}
                    className="rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] transition-colors"
                    style={{
                      borderColor: active ? 'var(--accent)' : 'var(--border)',
                      color: active ? 'var(--accent)' : 'var(--muted)',
                      background: active ? 'var(--bg)' : 'transparent',
                    }}
                  >
                    {flt.label} ({count})
                  </button>
                )
              })}
            </div>
            {selectedCategory !== 'all' && (
              <button
                type="button"
                onClick={() => setSelectedCategory('all')}
                className="font-mono text-[10.5px] text-[var(--accent)] hover:underline"
              >
                Clear domain filter
              </button>
            )}
          </div>

          {/* Findings List */}
          {filteredFindings.length === 0 ? (
            <div className="flex items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5 font-mono text-[11.5px] text-[var(--muted)]">
              <CheckCircle2 size={14} style={{ color: 'var(--accent)' }} />
              <span>
                {report.findings.length === 0
                  ? 'Zero security or hygiene findings detected across your harness.'
                  : 'No findings match the active domain/severity filter.'}
              </span>
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              {filteredFindings.map((f, idx) => {
                const st = SEVERITY_STYLE[f.severity] ?? SEVERITY_STYLE.info
                return (
                  <div
                    key={`${f.id}-${idx}`}
                    className="flex flex-col gap-1 rounded-[var(--radius-sm)] border bg-[var(--bg)] px-3 py-2.5"
                    style={{ borderColor: st.border }}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <span
                          className="rounded border px-1.5 py-0.5 font-mono text-[10px] font-semibold"
                          style={{ borderColor: st.border, color: st.color }}
                        >
                          {st.label}
                        </span>
                        <span className="font-mono text-[10.5px] text-[var(--muted)]">{f.id}</span>
                        <strong className="text-[12.5px] text-[var(--fg)]">{f.title}</strong>
                      </div>
                      <span className="max-w-full truncate font-mono text-[10.5px] text-[var(--muted)]">
                        {f.location}
                      </span>
                    </div>
                    <p className="text-[11.5px] text-[var(--muted)]">{f.detail}</p>
                    <p className="font-mono text-[11px] text-[var(--fg)]">
                      Fix: {f.remediation}
                    </p>
                  </div>
                )
              })}
            </div>
          )}

          {/* Collapsible Passed Checks */}
          {report.passed_checks.length > 0 && (
            <div>
              <button
                type="button"
                onClick={() => setShowPassed((v) => !v)}
                className="flex items-center gap-1.5 font-mono text-[11px] text-[var(--muted)] hover:text-[var(--fg)]"
              >
                {showPassed ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                Passed security checks ({report.passed_checks.length})
              </button>
              {showPassed && (
                <ul className="mt-1.5 flex flex-col gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2 font-mono text-[11px] text-[var(--muted)]">
                  {report.passed_checks.map((p, i) => (
                    <li key={i} className="flex items-center gap-1.5">
                      <span style={{ color: 'var(--accent)' }}>+</span>
                      <span>{p}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </>
      )}
    </div>
  )
}
