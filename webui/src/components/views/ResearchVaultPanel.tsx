import { useCallback, useEffect, useState } from 'react'
import {
  ChevronDown,
  ChevronRight,
  ExternalLink,
  Globe,
  History,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Sliders,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import type {
  ResearchRefreshReport,
  ResearchSourceRecord,
  ResearchTopicDetail,
  ResearchTopicRecord,
  ResearchVaultConfig,
  ResearchVaultHit,
  ResearchVaultStats,
  ResearchVolatilityDescriptor,
} from '@/lib/types'
import { SmoothCaretInput } from '@/components/skiperui/smooth-caret'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'

const FALLBACK_VOLATILITIES: ResearchVolatilityDescriptor[] = [
  { id: 'realtime', label: 'Real-Time (1h)', half_life_hours: 1, description: 'Live prices & breaking news' },
  { id: 'fast_moving', label: 'Fast-Moving (3d)', half_life_hours: 72, description: 'AI agents, active repos & releases' },
  { id: 'evolving', label: 'Evolving (14d)', half_life_hours: 336, description: 'Frameworks, APIs & tooling' },
  { id: 'evergreen', label: 'Evergreen (90d)', half_life_hours: 2160, description: 'Papers, RFCs & specs' },
]

function formatAge(iso: string): string {
  const ms = Date.now() - new Date(iso).getTime()
  if (!Number.isFinite(ms) || ms < 0) return 'now'
  const hrs = Math.floor(ms / 3_600_000)
  if (hrs < 1) return 'just now'
  if (hrs < 24) return `${hrs}h ago`
  return `${Math.floor(hrs / 24)}d ago`
}

export function ResearchVaultPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [subView, setSubView] = useState<'topics' | 'sources'>('topics')
  const [topics, setTopics] = useState<ResearchTopicRecord[]>([])
  const [sources, setSources] = useState<ResearchSourceRecord[]>([])
  const [stats, setStats] = useState<ResearchVaultStats | null>(null)
  const [cfg, setCfg] = useState<ResearchVaultConfig | null>(null)
  const [volatilities, setVolatilities] = useState<ResearchVolatilityDescriptor[]>(FALLBACK_VOLATILITIES)
  const [showSettings, setShowSettings] = useState(false)
  const [loading, setLoading] = useState(false)

  // Hybrid recall search
  const [recallQuery, setRecallQuery] = useState('')
  const [recallHits, setRecallHits] = useState<ResearchVaultHit[] | null>(null)
  const [recalling, setRecalling] = useState(false)

  // Create topic form
  const [showNewForm, setShowNewForm] = useState(false)
  const [newTitle, setNewTitle] = useState('')
  const [newSlug, setNewSlug] = useState('')
  const [newCategory, setNewCategory] = useState('ai')
  const [newVolatility, setNewVolatility] = useState<string>('fast_moving')
  const [newSummary, setNewSummary] = useState('')
  const [newUrls, setNewUrls] = useState('')
  const [newTags, setNewTags] = useState('')
  const [newPinned, setNewPinned] = useState(false)

  // Create standalone URL form
  const [newSourceUrl, setNewSourceUrl] = useState('')
  const [newSourceTitle, setNewSourceTitle] = useState('')

  // Expanded topic detail & inline edit
  const [expandedSlug, setExpandedSlug] = useState<string | null>(null)
  const [detail, setDetail] = useState<ResearchTopicDetail | null>(null)
  const [refreshingSlug, setRefreshingSlug] = useState<string | null>(null)
  const [editingSlug, setEditingSlug] = useState<string | null>(null)
  const [editTitle, setEditTitle] = useState('')
  const [editSummary, setEditSummary] = useState('')
  const [editVolatility, setEditVolatility] = useState('fast_moving')
  const [editNewUrl, setEditNewUrl] = useState('')

  const loadOverview = useCallback(async () => {
    setLoading(true)
    try {
      const res = await api<{
        topics: ResearchTopicRecord[]
        sources: ResearchSourceRecord[]
        stats: ResearchVaultStats
        config: ResearchVaultConfig
        volatilities?: ResearchVolatilityDescriptor[]
      }>('/api/research-vault?limit=80')
      setTopics(res.topics ?? [])
      setSources(res.sources ?? [])
      setStats(res.stats ?? null)
      setCfg(res.config ?? null)
      if (Array.isArray(res.volatilities) && res.volatilities.length > 0) {
        setVolatilities(res.volatilities)
      }
    } catch (e: any) {
      toast(e.message || 'Failed to load Research Vault', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  useEffect(() => {
    loadOverview()
  }, [loadOverview])

  async function loadTopicDetail(slug: string) {
    if (expandedSlug === slug) {
      setExpandedSlug(null)
      setDetail(null)
      return
    }
    setExpandedSlug(slug)
    try {
      const d = await api<ResearchTopicDetail>(`/api/research-vault/topics/${encodeURIComponent(slug)}`)
      setDetail(d)
    } catch (e: any) {
      toast(e.message || 'Failed to load dossier', 'error')
    }
  }

  async function runRecall(q = recallQuery) {
    const trimmed = q.trim()
    if (!trimmed) {
      setRecallHits(null)
      return
    }
    setRecalling(true)
    try {
      const res = await api<{ hits: ResearchVaultHit[] }>(
        `/api/research-vault/recall?q=${encodeURIComponent(trimmed)}&limit=10`,
      )
      setRecallHits(res.hits ?? [])
    } catch (e: any) {
      toast(e.message || 'Recall failed', 'error')
    } finally {
      setRecalling(false)
    }
  }

  async function refreshTopic(slug: string) {
    setRefreshingSlug(slug)
    try {
      const rep = await api<ResearchRefreshReport>(
        `/api/research-vault/topics/${encodeURIComponent(slug)}/refresh`,
        { method: 'POST' },
      )
      toast(
        `Refreshed ${rep.topic_slug}: ${rep.updated_sources} updated, ${rep.not_modified + rep.unchanged_hash} unchanged, ${rep.failed_sources} failed`,
        rep.failed_sources > 0 && rep.updated_sources === 0 ? 'info' : 'success',
      )
      await loadOverview()
      if (expandedSlug === slug) {
        const d = await api<ResearchTopicDetail>(`/api/research-vault/topics/${encodeURIComponent(slug)}`)
        setDetail(d)
      }
    } catch (e: any) {
      toast(e.message || 'Conditional refresh failed', 'error')
    } finally {
      setRefreshingSlug(null)
    }
  }

  async function updateVaultConfig(patch: Partial<ResearchVaultConfig>) {
    try {
      const res = await api<{ ok: boolean; config: ResearchVaultConfig }>('/api/research-vault/config', {
        method: 'PUT',
        body: JSON.stringify(patch),
      })
      setCfg(res.config)
      toast('Updated Research Vault settings', 'success')
    } catch (e: any) {
      toast(e.message || 'Failed to save config', 'error')
    }
  }

  return (
    <div className="flex flex-col gap-4">
      {/* Header & Live Stats */}
      <div className="z-surface-card flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-2">
              <Globe size={14} className="text-[var(--accent)]" />
              <strong className="text-[14px]">Internal Research Vault</strong>
              <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                SQLite FTS5 + TurboQuant + hub:research/
              </span>
            </div>
            <p className="mt-0.5 text-[12px] text-[var(--muted)]">
              Persistent high-value research dossiers & canonical URLs with exponential freshness decay and conditional delta refresh.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => setShowNewForm((v) => !v)}
              className={showNewForm ? 'z-btn z-btn-vermilion-soft z-btn-sm' : 'z-btn z-btn-primary z-btn-sm'}
            >
              <Plus size={12.5} /> New Topic
            </button>
            <button
              type="button"
              onClick={() => setShowSettings((v) => !v)}
              className={showSettings ? 'z-btn z-btn-vermilion-soft z-btn-sm' : 'z-btn z-btn-ghost z-btn-sm'}
            >
              <Sliders size={12.5} /> Policy
            </button>
            <button
              type="button"
              onClick={() => loadOverview()}
              disabled={loading}
              className="z-btn z-btn-ghost z-btn-sm"
              title="Reload Research Vault"
            >
              <RefreshCw size={12.5} className={loading ? 'animate-spin' : ''} />
            </button>
          </div>
        </div>

        {/* Compact Stats Strip (strict 60/30/10 monochrome + single accent) */}
        {stats && (
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-5">
            {[
              { label: 'Topics', value: `${stats.topics_active}`, sub: `${stats.topics_pinned} pinned` },
              { label: 'Fresh / Aging', value: `${stats.topics_fresh} / ${stats.topics_aging}`, sub: `${stats.topics_stale} stale` },
              { label: 'Canonical URLs', value: `${stats.sources_active}`, sub: `${stats.sources_dead} dead` },
              { label: 'RAG Vectors', value: `${stats.vectors_total}`, sub: `${stats.chunks_total} chunks` },
              { label: 'Revisions', value: `${stats.revisions_total}`, sub: `${stats.topics_archived} archived` },
            ].map((item) => (
              <div
                key={item.label}
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-2"
              >
                <div className="text-[10.5px] uppercase tracking-wider text-[var(--muted)]">{item.label}</div>
                <div className="mt-0.5 font-mono text-[14px] font-semibold">{item.value}</div>
                <div className="font-mono text-[10px] text-[var(--muted)]">{item.sub}</div>
              </div>
            ))}
          </div>
        )}

        {/* Inline Policy Toggles */}
        {showSettings && cfg && (
          <div className="grid gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 sm:grid-cols-2">
            {(
              [
                {
                  key: 'enabled',
                  label: 'Research Vault Enabled',
                  desc: 'Expose `research_vault` CRUD & recall-first retrieval to orchestrator.',
                },
                {
                  key: 'auto_stage_sources',
                  label: 'Auto-Stage High-Value URLs',
                  desc: 'Passively store authoritative URLs & chunks from `zsearch` and `zcrawl`.',
                },
                {
                  key: 'dream_consolidation',
                  label: 'Dream Self-Improvement',
                  desc: 'Consolidate uncaptured web research sessions & prune dead URLs during Dream.',
                },
                {
                  key: 'dream_refresh_pinned',
                  label: 'Dream Conditional Pinned Refresh',
                  desc: 'Conditionally re-verify aging pinned topics via ETag/SHA-256 while idle.',
                },
              ] as const
            ).map((opt) => (
              <label
                key={opt.key}
                className="flex cursor-pointer items-start justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2"
              >
                <div className="min-w-0">
                  <div className="text-[12px] font-medium">{opt.label}</div>
                  <div className="text-[11px] text-[var(--muted)]">{opt.desc}</div>
                </div>
                <input
                  type="checkbox"
                  checked={Boolean(cfg[opt.key])}
                  onChange={(e) => updateVaultConfig({ [opt.key]: e.target.checked })}
                  className="mt-1 accent-[var(--accent)]"
                />
              </label>
            ))}
          </div>
        )}

        {/* Create Topic Form */}
        {showNewForm && (
          <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
            <div className="flex items-center justify-between">
              <strong className="text-[12.5px]">Create / Upsert Research Dossier</strong>
              <button
                type="button"
                onClick={() => setShowNewForm(false)}
                className="cursor-pointer text-[var(--muted)] hover:text-[var(--fg)]"
              >
                <X size={14} />
              </button>
            </div>
            <div className="grid gap-2 sm:grid-cols-3">
              <input
                value={newTitle}
                onChange={(e) => setNewTitle(e.target.value)}
                placeholder="Topic title (e.g. Hermes Agent)"
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px]"
              />
              <input
                value={newSlug}
                onChange={(e) => setNewSlug(e.target.value)}
                placeholder="slug (optional, auto-derived)"
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[12px]"
              />
              <ZenkoSelect
                value={newVolatility}
                onChange={setNewVolatility}
                options={volatilities.map((v) => ({ value: v.id, label: v.label }))}
              />
            </div>
            <textarea
              value={newSummary}
              onChange={(e) => setNewSummary(e.target.value)}
              rows={3}
              placeholder="Compiled verified summary of key findings..."
              className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[12px]"
            />
            <div className="grid gap-2 sm:grid-cols-3">
              <input
                value={newUrls}
                onChange={(e) => setNewUrls(e.target.value)}
                placeholder="Canonical URLs (comma-separated)"
                className="sm:col-span-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11.5px]"
              />
              <input
                value={newCategory}
                onChange={(e) => setNewCategory(e.target.value)}
                placeholder="Category (ai, rust, finance...)"
                className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 font-mono text-[11.5px]"
              />
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-1 items-center gap-2">
                <input
                  value={newTags}
                  onChange={(e) => setNewTags(e.target.value)}
                  placeholder="Tags (comma-separated)"
                  className="w-full max-w-[260px] rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 text-[11.5px]"
                />
                <label className="flex cursor-pointer items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
                  <input
                    type="checkbox"
                    checked={newPinned}
                    onChange={(e) => setNewPinned(e.target.checked)}
                    className="accent-[var(--accent)]"
                  />
                  Pin dossier
                </label>
              </div>
              <button
                type="button"
                className="z-btn z-btn-primary z-btn-sm"
                onClick={async () => {
                  if (!newTitle.trim() || !newSummary.trim()) {
                    toast('Provide both topic title and summary', 'error')
                    return
                  }
                  try {
                    const urls = newUrls
                      .split(/[,\n]/)
                      .map((s) => s.trim())
                      .filter(Boolean)
                    const tags = newTags
                      .split(',')
                      .map((s) => s.trim())
                      .filter(Boolean)
                    await api('/api/research-vault/topics', {
                      method: 'POST',
                      body: JSON.stringify({
                        slug: newSlug.trim() || undefined,
                        title: newTitle.trim(),
                        category: newCategory.trim() || 'general',
                        volatility: newVolatility,
                        summary: newSummary.trim(),
                        urls,
                        tags,
                        pinned: newPinned,
                      }),
                    })
                    setNewTitle('')
                    setNewSlug('')
                    setNewSummary('')
                    setNewUrls('')
                    setNewTags('')
                    setNewPinned(false)
                    setShowNewForm(false)
                    toast('Saved Research Vault dossier', 'success')
                    loadOverview()
                  } catch (e: any) {
                    toast(e.message || 'Failed to save dossier', 'error')
                  }
                }}
              >
                <Plus size={12.5} /> Save Dossier
              </button>
            </div>
          </div>
        )}

        {/* Hybrid Recall Bar */}
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative flex-1 min-w-[200px]">
            <Search size={13} className="pointer-events-none absolute left-2.5 top-2.5 z-10 text-[var(--muted)]" />
            <SmoothCaretInput
              value={recallQuery}
              onChange={(e) => {
                setRecallQuery(e.target.value)
                if (!e.target.value.trim()) setRecallHits(null)
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') runRecall()
              }}
              placeholder="Hybrid FTS5 + TurboQuant recall across dossiers & canonical URLs..."
              className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] py-1.5 pl-8 pr-3 text-[12.5px] focus:border-[var(--accent)] focus:outline-none"
            />
          </div>
          <button
            type="button"
            disabled={recalling}
            onClick={() => runRecall()}
            className="z-btn z-btn-primary z-btn-sm"
          >
            {recalling ? 'Searching...' : 'Recall'}
          </button>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setSubView('topics')}
              className={subView === 'topics' ? 'z-btn z-btn-vermilion-soft z-btn-sm' : 'z-btn z-btn-ghost z-btn-sm'}
            >
              Topics ({topics.length})
            </button>
            <button
              type="button"
              onClick={() => setSubView('sources')}
              className={subView === 'sources' ? 'z-btn z-btn-vermilion-soft z-btn-sm' : 'z-btn z-btn-ghost z-btn-sm'}
            >
              URLs ({sources.length})
            </button>
          </div>
        </div>

        {/* Hybrid Recall Results */}
        {recallHits !== null && (
          <div className="flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-2.5">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[11px] text-[var(--muted)]">
                Hybrid Recall Hits ({recallHits.length})
              </span>
              <button
                type="button"
                onClick={() => {
                  setRecallQuery('')
                  setRecallHits(null)
                }}
                className="z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]"
              >
                Clear
              </button>
            </div>
            {recallHits.length === 0 ? (
              <p className="text-[12px] text-[var(--muted)]">No matching research topics or staged URLs yet.</p>
            ) : (
              recallHits.map((h, i) => (
                <div
                  key={`${h.slug}-${i}`}
                  className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-[12px]"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="font-medium">{h.title}</span>
                      <span className="font-mono text-[10.5px] text-[var(--muted)]">{h.slug}</span>
                      <span
                        className="rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase"
                        style={{
                          borderColor: h.freshness_state === 'stale' ? 'var(--accent)' : 'var(--border)',
                          color: h.freshness_state === 'stale' ? 'var(--accent)' : 'var(--muted)',
                        }}
                      >
                        {h.freshness_state} · {Math.round(h.freshness_score * 100)}%
                      </span>
                      <span className="font-mono text-[10px] text-[var(--muted)]">
                        score {h.score.toFixed(2)} · {formatAge(h.last_verified_at)}
                      </span>
                    </div>
                    {h.topic_id && (
                      <button
                        type="button"
                        onClick={() => refreshTopic(h.slug)}
                        disabled={refreshingSlug === h.slug}
                        className="z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]"
                      >
                        <RefreshCw size={11} className={refreshingSlug === h.slug ? 'animate-spin' : ''} /> Refresh
                      </button>
                    )}
                  </div>
                  <p className="mt-1 text-[11.5px] text-[var(--muted)]">{h.matched_excerpt}</p>
                  {h.matched_urls.length > 0 && (
                    <div className="mt-1 flex flex-wrap gap-2">
                      {h.matched_urls.slice(0, 3).map((u) => (
                        <a
                          key={u}
                          href={u}
                          target="_blank"
                          rel="noreferrer"
                          className="inline-flex items-center gap-1 font-mono text-[10.5px] text-[var(--accent)] hover:underline"
                        >
                          <ExternalLink size={10} /> {u}
                        </a>
                      ))}
                    </div>
                  )}
                </div>
              ))
            )}
          </div>
        )}

        {/* Topics List */}
        {subView === 'topics' && (
          <div className="flex flex-col gap-2">
            {topics.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-4 text-center text-[12px] text-[var(--muted)]">
                No research dossiers yet. Ask Zenko to research any topic — or create one above — and it will persist, recall, and refresh automatically.
              </div>
            ) : (
              topics.map((t) => {
                const isExpanded = expandedSlug === t.slug
                const isEditing = editingSlug === t.slug
                const isStale = t.freshness_state === 'stale'
                return (
                  <div
                    key={t.id}
                    className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5 text-[12.5px]"
                  >
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <button
                        type="button"
                        onClick={() => loadTopicDetail(t.slug)}
                        className="flex min-w-0 flex-1 cursor-pointer items-start gap-2 text-left"
                      >
                        <span className="mt-0.5 text-[var(--muted)]">
                          {isExpanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                        </span>
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="font-medium">{t.title}</span>
                            <span className="font-mono text-[10.5px] text-[var(--muted)]">{t.slug}</span>
                            <span
                              className="rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase"
                              style={{
                                borderColor: isStale ? 'var(--accent)' : 'var(--border)',
                                color: isStale ? 'var(--accent)' : 'var(--muted)',
                              }}
                            >
                              {t.freshness_state} ({Math.round(t.freshness_score * 100)}%)
                            </span>
                            <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                              {t.volatility} · r{t.revision_count}
                            </span>
                            <span className="font-mono text-[10px] text-[var(--muted)]">
                              {t.source_count} url(s) · {formatAge(t.last_verified_at)}
                            </span>
                          </div>
                          <p className="mt-1 line-clamp-2 text-[11.5px] text-[var(--muted)]">{t.summary}</p>
                        </div>
                      </button>

                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          title="Conditional ETag/SHA-256 delta refresh"
                          disabled={refreshingSlug === t.slug}
                          onClick={() => refreshTopic(t.slug)}
                          className="z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]"
                        >
                          <RefreshCw size={12} className={refreshingSlug === t.slug ? 'animate-spin' : ''} />
                        </button>
                        <button
                          type="button"
                          title={t.pinned ? 'Unpin topic' : 'Pin topic'}
                          onClick={async () => {
                            await api(`/api/research-vault/topics/${encodeURIComponent(t.slug)}`, {
                              method: 'PATCH',
                              body: JSON.stringify({ pinned: !t.pinned }),
                            })
                            loadOverview()
                          }}
                          className={
                            t.pinned
                              ? 'z-btn z-btn-vermilion-soft z-btn-sm'
                              : 'z-btn z-btn-ghost z-btn-sm'
                          }
                        >
                          <Sparkles size={12} />
                        </button>
                        <button
                          type="button"
                          title="Edit dossier"
                          onClick={() => {
                            setEditingSlug(t.slug)
                            setEditTitle(t.title)
                            setEditSummary(t.summary)
                            setEditVolatility(t.volatility)
                            setEditNewUrl('')
                          }}
                          className="z-btn z-btn-ghost z-btn-sm"
                        >
                          <Pencil size={12} />
                        </button>
                        <button
                          type="button"
                          title="Delete dossier"
                          onClick={async () => {
                            await api(`/api/research-vault/topics/${encodeURIComponent(t.slug)}`, {
                              method: 'DELETE',
                            })
                            if (expandedSlug === t.slug) {
                              setExpandedSlug(null)
                              setDetail(null)
                            }
                            toast(`Deleted topic ${t.slug}`, 'info')
                            loadOverview()
                          }}
                          className="z-btn z-btn-danger z-btn-sm"
                        >
                          <Trash2 size={12} />
                        </button>
                      </div>
                    </div>

                    {/* Inline Edit Panel */}
                    {isEditing && (
                      <div className="mt-2.5 flex flex-col gap-2 border-t border-[var(--border)] pt-2.5">
                        <div className="grid gap-2 sm:grid-cols-2">
                          <input
                            value={editTitle}
                            onChange={(e) => setEditTitle(e.target.value)}
                            className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[12px]"
                          />
                          <ZenkoSelect
                            value={editVolatility}
                            onChange={setEditVolatility}
                            options={volatilities.map((v) => ({ value: v.id, label: v.label }))}
                          />
                        </div>
                        <textarea
                          value={editSummary}
                          onChange={(e) => setEditSummary(e.target.value)}
                          rows={3}
                          className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[12px]"
                        />
                        <input
                          value={editNewUrl}
                          onChange={(e) => setEditNewUrl(e.target.value)}
                          placeholder="Add another canonical URL (optional)"
                          className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11.5px]"
                        />
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            className="z-btn z-btn-primary z-btn-sm"
                            onClick={async () => {
                              try {
                                await api(`/api/research-vault/topics/${encodeURIComponent(t.slug)}`, {
                                  method: 'PATCH',
                                  body: JSON.stringify({
                                    title: editTitle.trim(),
                                    summary: editSummary.trim(),
                                    volatility: editVolatility,
                                    urls: editNewUrl.trim() ? [editNewUrl.trim()] : [],
                                  }),
                                })
                                setEditingSlug(null)
                                toast(`Updated ${t.slug}`, 'success')
                                await loadOverview()
                                if (expandedSlug === t.slug) {
                                  const d = await api<ResearchTopicDetail>(
                                    `/api/research-vault/topics/${encodeURIComponent(t.slug)}`,
                                  )
                                  setDetail(d)
                                }
                              } catch (e: any) {
                                toast(e.message || 'Update failed', 'error')
                              }
                            }}
                          >
                            Save
                          </button>
                          <button
                            type="button"
                            className="z-btn z-btn-ghost z-btn-sm"
                            onClick={() => setEditingSlug(null)}
                          >
                            Cancel
                          </button>
                        </div>
                      </div>
                    )}

                    {/* Expanded Dossier Detail (Claims + Sources + Revision Log) */}
                    {isExpanded && detail && detail.topic.slug === t.slug && (
                      <div className="mt-3 flex flex-col gap-3 border-t border-[var(--border)] pt-3">
                        {detail.topic.claims.length > 0 && (
                          <div>
                            <div className="mb-1 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                              Verified Claims ({detail.topic.claims.length})
                            </div>
                            <div className="flex flex-col gap-1">
                              {detail.topic.claims.map((c) => (
                                <div
                                  key={c.id}
                                  className="rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[11.5px]"
                                >
                                  <span className="font-mono text-[10px] uppercase text-[var(--muted)]">
                                    [{c.status} · {Math.round(c.confidence * 100)}%]
                                  </span>{' '}
                                  <span className={c.status === 'superseded' ? 'line-through text-[var(--muted)]' : ''}>
                                    {c.statement}
                                  </span>
                                </div>
                              ))}
                            </div>
                          </div>
                        )}

                        {detail.sources.length > 0 && (
                          <div>
                            <div className="mb-1 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                              Canonical Sources ({detail.sources.length})
                            </div>
                            <div className="flex flex-col gap-1">
                              {detail.sources.map((s) => (
                                <div
                                  key={s.canonical_url}
                                  className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5 text-[11.5px]"
                                >
                                  <div className="min-w-0 flex-1">
                                    <a
                                      href={s.canonical_url}
                                      target="_blank"
                                      rel="noreferrer"
                                      className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
                                    >
                                      <ExternalLink size={11} /> {s.title}
                                    </a>
                                    <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                                      {s.canonical_url} · {s.source_tier} · val {s.value_score.toFixed(2)} · {s.freshness_state}
                                    </div>
                                  </div>
                                  <button
                                    type="button"
                                    onClick={async () => {
                                      await api('/api/research-vault/sources/pin', {
                                        method: 'PATCH',
                                        body: JSON.stringify({ url: s.canonical_url, pinned: !s.pinned }),
                                      })
                                      const d = await api<ResearchTopicDetail>(
                                        `/api/research-vault/topics/${encodeURIComponent(t.slug)}`,
                                      )
                                      setDetail(d)
                                    }}
                                    className={
                                      s.pinned
                                        ? 'z-btn z-btn-vermilion-soft z-btn-sm'
                                        : 'z-btn z-btn-ghost z-btn-sm'
                                    }
                                  >
                                    <Sparkles size={11} />
                                  </button>
                                </div>
                              ))}
                            </div>
                          </div>
                        )}

                        {detail.revisions.length > 0 && (
                          <div>
                            <div className="mb-1 flex items-center gap-1 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
                              <History size={11} /> Revision Log ({detail.revisions.length})
                            </div>
                            <div className="flex flex-col gap-1">
                              {detail.revisions.slice(0, 6).map((rev) => (
                                <div
                                  key={rev.id}
                                  className="font-mono text-[11px] text-[var(--muted)]"
                                >
                                  <span className="text-[var(--fg)]">r{rev.revision_num}</span> ({rev.trigger} ·{' '}
                                  {formatAge(rev.created_at)}): {rev.delta_summary}
                                </div>
                              ))}
                            </div>
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                )
              })
            )}
          </div>
        )}

        {/* Canonical URL Registry Sub-View */}
        {subView === 'sources' && (
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <input
                value={newSourceUrl}
                onChange={(e) => setNewSourceUrl(e.target.value)}
                placeholder="https://github.com/... (pin or store canonical URL)"
                className="flex-1 min-w-[220px] rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 font-mono text-[11.5px]"
              />
              <input
                value={newSourceTitle}
                onChange={(e) => setNewSourceTitle(e.target.value)}
                placeholder="Optional label"
                className="w-[180px] rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-[12px]"
              />
              <button
                type="button"
                className="z-btn z-btn-secondary z-btn-sm"
                onClick={async () => {
                  if (!newSourceUrl.trim()) return
                  try {
                    await api('/api/research-vault/sources', {
                      method: 'POST',
                      body: JSON.stringify({
                        url: newSourceUrl.trim(),
                        title: newSourceTitle.trim() || undefined,
                        pinned: true,
                      }),
                    })
                    setNewSourceUrl('')
                    setNewSourceTitle('')
                    toast('Saved canonical URL', 'success')
                    loadOverview()
                  } catch (e: any) {
                    toast(e.message || 'Failed to save URL', 'error')
                  }
                }}
              >
                <Globe size={12} /> Save URL
              </button>
              <button
                type="button"
                className="z-btn z-btn-ghost z-btn-sm font-mono text-[11px]"
                onClick={async () => {
                  try {
                    const res = await api<{ pruned_sources: number; archived_topics: number }>(
                      '/api/research-vault/prune',
                      { method: 'POST', body: JSON.stringify({}) },
                    )
                    toast(`Pruned ${res.pruned_sources} dead URL(s)`, 'info')
                    loadOverview()
                  } catch (e: any) {
                    toast(e.message || 'Prune failed', 'error')
                  }
                }}
              >
                Prune Dead
              </button>
            </div>

            {sources.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-4 text-center text-[12px] text-[var(--muted)]">
                No canonical research URLs stored yet.
              </div>
            ) : (
              sources.map((s) => (
                <div
                  key={s.canonical_url}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-[12px]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <a
                        href={s.canonical_url}
                        target="_blank"
                        rel="noreferrer"
                        className="inline-flex items-center gap-1 font-medium text-[var(--accent)] hover:underline"
                      >
                        <ExternalLink size={11} /> {s.title}
                      </a>
                      <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                        {s.source_tier}
                      </span>
                      <span className="font-mono text-[10px] text-[var(--muted)]">
                        val {s.value_score.toFixed(2)} · cites {s.citation_count} · {s.freshness_state} · {formatAge(s.last_verified_at)}
                      </span>
                    </div>
                    <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                      {s.canonical_url}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={async () => {
                        await api('/api/research-vault/sources/pin', {
                          method: 'PATCH',
                          body: JSON.stringify({ url: s.canonical_url, pinned: !s.pinned }),
                        })
                        loadOverview()
                      }}
                      className={
                        s.pinned ? 'z-btn z-btn-vermilion-soft z-btn-sm' : 'z-btn z-btn-ghost z-btn-sm'
                      }
                    >
                      <Sparkles size={12} />
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api(
                          `/api/research-vault/sources?url=${encodeURIComponent(s.canonical_url)}`,
                          { method: 'DELETE' },
                        )
                        toast('Deleted canonical URL', 'info')
                        loadOverview()
                      }}
                      className="z-btn z-btn-danger z-btn-sm"
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  )
}
