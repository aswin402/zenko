/**
 * Machine-local Host Environment Registry (`zenko://host/`) panel.
 * Displays live-probed hardware/OS specs, installed GUI/CLI apps with one-click pinning,
 * verified semantic directory bookmarks, and closed-loop learned app-task patterns.
 * Strictly inherits the active global 60/30/10 theme tokens.
 */
import { useCallback, useEffect, useMemo, useState } from 'react'
import { Check, Cpu, FolderIcon, Plus, RefreshCw, Search, Sparkles, Terminal, Trash2 } from 'lucide-react'
import { api } from '@/lib/api'
import type { HostSnapshot } from '@/lib/types'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'

const APP_CATEGORY_FILTERS = [
  { id: 'all', label: 'All' },
  { id: 'music', label: 'Music' },
  { id: 'image_viewer', label: 'Images' },
  { id: 'video', label: 'Video' },
  { id: 'browser', label: 'Browser' },
  { id: 'editor', label: 'Editor' },
  { id: 'document', label: 'Docs' },
  { id: 'file_manager', label: 'Files' },
  { id: 'terminal', label: 'Terminal' },
] as const

const TRUST_TIER_OPTIONS = [
  { value: 'read_write', label: 'read_write' },
  { value: 'read_only', label: 'read_only' },
  { value: 'ask_before_write', label: 'ask_before_write' },
] as const

export function HostEnvPanel({
  toast,
}: {
  toast: (msg: string, kind?: 'info' | 'success' | 'error') => void
}) {
  const [snap, setSnap] = useState<HostSnapshot | null>(null)
  const [loading, setLoading] = useState(false)
  const [refreshing, setRefreshing] = useState(false)
  const [appQuery, setAppQuery] = useState('')
  const [appCategory, setAppCategory] = useState<string>('all')

  const [newAlias, setNewAlias] = useState('')
  const [newPath, setNewPath] = useState('')
  const [newCategory, setNewCategory] = useState('custom')
  const [newTrust, setNewTrust] = useState('read_write')
  const [newDesc, setNewDesc] = useState('')
  const [savingDir, setSavingDir] = useState(false)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const data = await api<HostSnapshot>('/api/host')
      setSnap(data)
    } catch (e: any) {
      toast(e?.message || 'Failed to load host environment', 'error')
    } finally {
      setLoading(false)
    }
  }, [toast])

  useEffect(() => {
    void load()
  }, [load])

  const handleRefresh = async () => {
    setRefreshing(true)
    try {
      const data = await api<HostSnapshot>('/api/host/refresh', { method: 'POST' })
      setSnap(data)
      toast(
        `Host probe refreshed: ${data.total_apps} app(s), ${data.total_dirs} dir bookmark(s)`,
        'success',
      )
    } catch (e: any) {
      toast(e?.message || 'Host refresh failed', 'error')
    } finally {
      setRefreshing(false)
    }
  }

  const handleBookmarkDir = async () => {
    if (!newAlias.trim() || !newPath.trim()) return
    setSavingDir(true)
    try {
      await api('/api/host/dirs', {
        method: 'POST',
        body: JSON.stringify({
          alias: newAlias.trim(),
          path: newPath.trim(),
          category: newCategory.trim() || 'custom',
          trust_tier: newTrust,
          description: newDesc.trim(),
        }),
      })
      toast(`Bookmarked dir "${newAlias.trim()}"`, 'success')
      setNewAlias('')
      setNewPath('')
      setNewDesc('')
      await load()
    } catch (e: any) {
      toast(e?.message || 'Failed to save directory bookmark', 'error')
    } finally {
      setSavingDir(false)
    }
  }

  const handleRemoveDir = async (alias: string) => {
    try {
      await api(`/api/host/dirs/${encodeURIComponent(alias)}`, { method: 'DELETE' })
      toast(`Removed bookmark "${alias}"`, 'info')
      await load()
    } catch (e: any) {
      toast(e?.message || 'Failed to remove bookmark', 'error')
    }
  }

  const handleTogglePinApp = async (appId: string, nextPinned: boolean) => {
    try {
      await api('/api/host/apps/pin', {
        method: 'POST',
        body: JSON.stringify({ app_id: appId, pinned: nextPinned }),
      })
      toast(`${nextPinned ? 'Pinned' : 'Unpinned'} ${appId}`, 'success')
      await load()
    } catch (e: any) {
      toast(e?.message || 'Failed to update app pin', 'error')
    }
  }

  const handleForgetPattern = async (intentKey: string) => {
    try {
      await api(`/api/host/patterns/${encodeURIComponent(intentKey)}`, { method: 'DELETE' })
      toast(`Forgot pattern "${intentKey}"`, 'info')
      await load()
    } catch (e: any) {
      toast(e?.message || 'Failed to forget pattern', 'error')
    }
  }

  const filteredApps = useMemo(() => {
    const apps = snap?.apps ?? []
    const q = appQuery.trim().toLowerCase()
    return apps.filter((a) => {
      if (appCategory !== 'all' && a.category !== appCategory) return false
      if (!q) return true
      return (
        a.id.toLowerCase().includes(q) ||
        a.name.toLowerCase().includes(q) ||
        a.category.toLowerCase().includes(q) ||
        (a.description ?? '').toLowerCase().includes(q) ||
        (a.keywords ?? []).join(' ').toLowerCase().includes(q) ||
        (a.companion_clis ?? []).join(' ').toLowerCase().includes(q) ||
        a.exec_argv.join(' ').toLowerCase().includes(q)
      )
    })
  }, [snap?.apps, appQuery, appCategory])

  const profile = snap?.profile

  return (
    <div className="z-surface-card flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Cpu size={15} className="text-[var(--accent)]" />
          <strong className="text-[14px]">Host Environment &amp; Desktop Registry (`zenko://host/`)</strong>
          <span className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)]">
            machine-local · live-verified
          </span>
        </div>
        <button
          type="button"
          disabled={refreshing || loading}
          onClick={() => void handleRefresh()}
          className="z-btn z-btn-vermilion-soft z-btn-sm"
        >
          <RefreshCw size={12.5} className={refreshing ? 'animate-spin' : ''} />
          {refreshing ? 'Probing...' : 'Refresh Host Probe'}
        </button>
      </div>

      {/* Machine Fingerprint Summary */}
      {profile && (
        <div className="grid grid-cols-1 gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 sm:grid-cols-2 lg:grid-cols-4">
          <div className="flex flex-col gap-0.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">OS &amp; Distro</span>
            <span className="text-[12.5px] font-medium text-[var(--fg)]">
              {profile.distro || profile.os} ({profile.arch})
            </span>
            {profile.kernel && (
              <span className="font-mono text-[10.5px] text-[var(--muted)] truncate">{profile.kernel}</span>
            )}
          </div>
          <div className="flex flex-col gap-0.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">Desktop &amp; Audio</span>
            <span className="text-[12.5px] font-medium text-[var(--fg)]">
              {profile.desktop_env || 'headless'} · {profile.display_server}
            </span>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              audio: {profile.audio_stack || 'n/a'} · media: {profile.media_controller || 'n/a'}
            </span>
          </div>
          <div className="flex flex-col gap-0.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">Hardware</span>
            <span className="text-[12.5px] font-medium text-[var(--fg)]">
              {profile.cpu_cores} cores · {profile.total_ram_mb > 0 ? `${Math.round(profile.total_ram_mb / 1024)} GB RAM` : 'n/a'}
            </span>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              GPU: {profile.gpu_summary || 'n/a'}
            </span>
          </div>
          <div className="flex flex-col gap-0.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">Toolchain &amp; Registry</span>
            <span className="text-[12.5px] font-medium text-[var(--fg)]">
              {profile.toolchains.length} CLIs · pkg: {profile.package_manager || 'n/a'}
            </span>
            <span className="font-mono text-[10.5px] text-[var(--muted)]">
              {snap?.total_apps ?? 0} apps · {snap?.total_dirs ?? 0} dirs · {snap?.total_patterns ?? 0} patterns
            </span>
          </div>
        </div>
      )}

      {/* Semantic Directory Bookmarks */}
      <div className="flex flex-col gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <FolderIcon size={13.5} className="text-[var(--accent)]" />
            <strong className="text-[12.5px]">Semantic Directory Bookmarks ({snap?.dirs.length ?? 0})</strong>
          </div>
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            zenko://host/dirs/&lt;alias&gt;
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <input
            type="text"
            value={newAlias}
            onChange={(e) => setNewAlias(e.target.value)}
            placeholder="Alias (e.g. lofi-music)"
            className="w-36 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
          <input
            type="text"
            value={newPath}
            onChange={(e) => setNewPath(e.target.value)}
            placeholder="Absolute path (e.g. ~/Music/LoFi)"
            className="min-w-[180px] flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
          <input
            type="text"
            value={newCategory}
            onChange={(e) => setNewCategory(e.target.value)}
            placeholder="Category"
            className="w-24 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
          <ZenkoSelect
            value={newTrust}
            onChange={setNewTrust}
            options={TRUST_TIER_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
            className="w-36"
          />
          <input
            type="text"
            value={newDesc}
            onChange={(e) => setNewDesc(e.target.value)}
            placeholder="Note (optional)"
            className="w-40 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
          <button
            type="button"
            disabled={savingDir || !newAlias.trim() || !newPath.trim()}
            onClick={() => void handleBookmarkDir()}
            className="z-btn z-btn-primary z-btn-sm"
          >
            <Plus size={12} /> Bookmark
          </button>
        </div>

        <div className="grid grid-cols-1 gap-1.5 md:grid-cols-2">
          {(snap?.dirs ?? []).map((d) => (
            <div
              key={d.alias}
              className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5"
            >
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="font-mono text-[12px] font-medium text-[var(--fg)]">{d.alias}</span>
                  <span className="rounded border border-[var(--border)] px-1 py-0.2 font-mono text-[10px] text-[var(--muted)]">
                    {d.source}
                  </span>
                  <span className="rounded border border-[var(--border)] px-1 py-0.2 font-mono text-[10px] text-[var(--muted)]">
                    {d.trust_tier}
                  </span>
                  {!d.exists && (
                    <span className="font-mono text-[10px] text-[var(--accent)]">missing</span>
                  )}
                </div>
                <div className="truncate font-mono text-[11px] text-[var(--muted)]" title={d.path}>
                  {d.path}
                </div>
              </div>
              <button
                type="button"
                title={`Remove bookmark ${d.alias}`}
                onClick={() => void handleRemoveDir(d.alias)}
                className="z-btn z-btn-ghost z-btn-sm text-[var(--muted)] hover:text-[var(--accent)]"
              >
                <Trash2 size={12} />
              </button>
            </div>
          ))}
        </div>
      </div>

      {/* Learned App-Task Patterns */}
      <div className="flex flex-col gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <Sparkles size={13.5} className="text-[var(--accent)]" />
            <strong className="text-[12.5px]">Learned App-Task Patterns ({snap?.patterns.length ?? 0})</strong>
          </div>
          <span className="font-mono text-[10.5px] text-[var(--muted)]">
            auto-reinforced via desktop_open
          </span>
        </div>
        {(snap?.patterns.length ?? 0) === 0 ? (
          <p className="text-[12px] text-[var(--muted)]">
            No app-task patterns recorded yet. Ask Zenko to open an image, play music, or open a bookmarked folder — verified launches are learned here automatically.
          </p>
        ) : (
          <div className="flex flex-col gap-1.5">
            {(snap?.patterns ?? []).map((p) => (
              <div
                key={p.intent_key}
                className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-[12px] font-medium text-[var(--fg)]">{p.intent_key}</span>
                    <span className="text-[11.5px] text-[var(--muted)]">→ app `{p.app_id}`</span>
                    {p.dir_alias && (
                      <span className="rounded border border-[var(--border)] px-1 font-mono text-[10px] text-[var(--muted)]">
                        dir:{p.dir_alias}
                      </span>
                    )}
                    <span className="font-mono text-[10.5px] text-[var(--accent)]">
                      {p.success_count} ok{p.fail_count > 0 ? ` / ${p.fail_count} fail` : ''}
                    </span>
                  </div>
                  <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                    {p.command_template.join(' ')}
                  </div>
                  {p.notes && (
                    <div className="mt-0.5 text-[11px] text-[var(--fg)]/80">
                      {p.notes}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  title={`Forget pattern ${p.intent_key}`}
                  onClick={() => void handleForgetPattern(p.intent_key)}
                  className="z-btn z-btn-ghost z-btn-sm text-[var(--muted)] hover:text-[var(--accent)]"
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Installed GUI & CLI Applications */}
      <div className="flex flex-col gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            <Terminal size={13.5} className="text-[var(--accent)]" />
            <strong className="text-[12.5px]">
              Discovered Applications ({filteredApps.length} / {snap?.total_apps ?? 0})
            </strong>
          </div>
          <div className="flex flex-wrap items-center gap-1">
            {APP_CATEGORY_FILTERS.map((cat) => (
              <button
                key={cat.id}
                type="button"
                onClick={() => setAppCategory(cat.id)}
                className={
                  appCategory === cat.id
                    ? 'z-btn z-btn-vermilion-soft z-btn-sm font-mono text-[10.5px]'
                    : 'z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]'
                }
              >
                {cat.label}
              </button>
            ))}
          </div>
        </div>

        <div className="relative">
          <Search size={12.5} className="pointer-events-none absolute left-2.5 top-2 text-[var(--muted)]" />
          <input
            type="text"
            value={appQuery}
            onChange={(e) => setAppQuery(e.target.value)}
            placeholder="Filter apps by name, binary, or category (e.g. mpv, loupe, music, browser)..."
            className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] py-1.5 pl-8 pr-3 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)] focus:border-[var(--accent)] focus:outline-none"
          />
        </div>

        <div className="grid max-h-[260px] grid-cols-1 gap-1.5 overflow-y-auto pr-1 md:grid-cols-2">
          {filteredApps.slice(0, 48).map((app) => (
            <div
              key={app.id}
              className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--surface)] px-2.5 py-1.5"
            >
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="truncate text-[12px] font-medium text-[var(--fg)]">{app.name}</span>
                  <span className="rounded border border-[var(--border)] px-1 font-mono text-[10px] text-[var(--muted)]">
                    {app.category}
                  </span>
                  {app.is_default && (
                    <span className="rounded border border-[var(--border)] px-1 font-mono text-[10px] text-[var(--fg)]">
                      default
                    </span>
                  )}
                  {app.pinned && (
                    <span className="font-mono text-[10px] text-[var(--accent)]">pinned</span>
                  )}
                  {(app.companion_clis ?? []).map((cli) => (
                    <span
                      key={cli}
                      className="rounded border border-[var(--border)] px-1 font-mono text-[10px] text-[var(--accent)]"
                    >
                      cli:{cli}
                    </span>
                  ))}
                </div>
                <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                  {app.exec_argv.join(' ')}
                  {app.description ? ` · ${app.description}` : ''}
                </div>
              </div>
              <button
                type="button"
                onClick={() => void handleTogglePinApp(app.id, !app.pinned)}
                className={
                  app.pinned
                    ? 'z-btn z-btn-vermilion-soft z-btn-sm font-mono text-[10.5px]'
                    : 'z-btn z-btn-ghost z-btn-sm font-mono text-[10.5px]'
                }
                title={app.pinned ? 'Unpin preferred app' : 'Pin as preferred app for this category'}
              >
                <Check size={11} /> {app.pinned ? 'Pinned' : 'Pin'}
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
