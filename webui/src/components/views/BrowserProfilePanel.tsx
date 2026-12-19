import { useCallback, useEffect, useState } from 'react'
import {
  Activity,
  Bookmark,
  Clock,
  Globe,
  ImageIcon,
  KeyRound,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Terminal,
  Trash2,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import { ZenkoSelect } from '@/components/ui/ZenkoSelect'
import {
  SettingsBadge,
  SettingsGroup,
  SettingsPanel,
} from './settingsPrimitives'

interface SearchEngineOption {
  id: string
  label: string
  home_url: string
  privacy_note: string
}

interface BrowserBookmarkItem {
  id: string
  title: string
  url: string
  folder: string
  created_at: string
}

interface BrowserHistoryItem {
  url: string
  title: string
  visited_at: string
  visit_count: number
}

interface SavedLoginItem {
  id: string
  domain: string
  url: string
  username: string
  label: string
  remember_session: boolean
  updated_at: string
}

interface BrowserDoctorPayload {
  bridge_version: number
  search_engine: SearchEngineOption
  available_search_engines: SearchEngineOption[]
  remember_sessions: boolean
  save_history: boolean
  stealth_fidelity: boolean
  debug_logging: boolean
  cookies_db_exists: boolean
  cookies_db_bytes: number
  bookmarks_count: number
  history_count: number
  saved_logins_count: number
  gstreamer_codecs?: {
    available?: boolean
    libav?: boolean
    h264?: boolean
    vp9?: boolean
    aac?: boolean
    opus?: boolean
  }
  live_media_diagnostics?: {
    fetch_native_signature?: boolean
    webdriver?: boolean
    cookies_enabled?: boolean
    mse?: Record<string, boolean>
    videos?: Array<{
      readyState: number
      paused: boolean
      currentTime: number
      width: number
      height: number
    }>
  }
  recommendations?: string[]
}

interface InspectorTabItem {
  id: string
  url: string
  title: string
  active: boolean
  suspended?: boolean
  playing_audio?: boolean
  workspace?: string
}

interface InspectorNetworkEntry {
  kind?: string
  method?: string
  url?: string
  status?: number
  ok?: boolean
  ms?: number
  mime?: string
  error?: string
}

interface InspectorConsoleEntry {
  level?: string
  text?: string
  ts?: number
}

interface BrowserInspectorPayload {
  ok: boolean
  running: boolean
  paused_by_human: boolean
  supports_visual_capture: boolean
  status?: {
    running: boolean
    backend: string
    mode: string
    profile: string
    tab_count: number
    suspended_tab_count?: number
    pss_mb?: number | null
    rss_mb?: number | null
    active_url?: string | null
    active_title?: string | null
    last_action?: string | null
    tabs?: InspectorTabItem[]
  }
  network?: {
    inflight: number
    total: number
    entries: InspectorNetworkEntry[]
  }
  console?: {
    total: number
    entries: InspectorConsoleEntry[]
  }
}

interface BrowserPreviewPayload {
  supported: boolean
  backend?: string
  bytes?: number
  data_url?: string
  url?: string
  title?: string
}

interface BrowserProfilePanelProps {
  searchEngine: string
  onSearchEngineChange: (next: string) => void
  toast: (msg: string, tone?: 'success' | 'error' | 'info') => void
}

type ProfileTab = 'live' | 'logins' | 'bookmarks' | 'history' | 'doctor'
type InspectorLogTab = 'network' | 'console'

export function BrowserProfilePanel({
  searchEngine,
  onSearchEngineChange,
  toast,
}: BrowserProfilePanelProps) {
  const [tab, setTab] = useState<ProfileTab>('live')
  const [logTab, setLogTab] = useState<InspectorLogTab>('network')
  const [inspector, setInspector] = useState<BrowserInspectorPayload | null>(null)
  const [preview, setPreview] = useState<BrowserPreviewPayload | null>(null)
  const [capturing, setCapturing] = useState(false)
  const [togglingTakeover, setTogglingTakeover] = useState(false)
  const [tabBusyId, setTabBusyId] = useState<string | null>(null)
  const [doctor, setDoctor] = useState<BrowserDoctorPayload | null>(null)
  const [bookmarks, setBookmarks] = useState<BrowserBookmarkItem[]>([])
  const [history, setHistory] = useState<BrowserHistoryItem[]>([])
  const [logins, setLogins] = useState<SavedLoginItem[]>([])
  const [busy, setBusy] = useState(false)

  // New encrypted login form
  const [loginDomain, setLoginDomain] = useState('')
  const [loginUser, setLoginUser] = useState('')
  const [loginPass, setLoginPass] = useState('')
  const [loginLabel, setLoginLabel] = useState('')

  // New bookmark form
  const [bmUrl, setBmUrl] = useState('')
  const [bmTitle, setBmTitle] = useState('')
  const [bmFolder, setBmFolder] = useState('')

  const refreshInspector = useCallback(async () => {
    const snap = await api<BrowserInspectorPayload>('/api/browser/inspector').catch(() => null)
    if (snap) {
      setInspector(snap)
      if (!snap.running) setPreview(null)
    }
  }, [])

  const refreshAll = useCallback(async () => {
    setBusy(true)
    try {
      const [inspRes, docRes, bmRes, histRes, loginRes] = await Promise.all([
        api<BrowserInspectorPayload>('/api/browser/inspector').catch(() => null),
        api<BrowserDoctorPayload>('/api/browser/doctor').catch(() => null),
        api<{ bookmarks: BrowserBookmarkItem[] }>('/api/browser/bookmarks').catch(() => null),
        api<{ history: BrowserHistoryItem[] }>('/api/browser/history').catch(() => null),
        api<{ logins: SavedLoginItem[] }>('/api/browser/logins').catch(() => null),
      ])
      if (inspRes) {
        setInspector(inspRes)
        if (!inspRes.running) setPreview(null)
      }
      if (docRes) setDoctor(docRes)
      if (bmRes?.bookmarks) setBookmarks(bmRes.bookmarks)
      if (histRes?.history) setHistory(histRes.history)
      if (loginRes?.logins) setLogins(loginRes.logins)
    } finally {
      setBusy(false)
    }
  }, [])

  useEffect(() => {
    void refreshAll()
  }, [refreshAll])

  const handleCapturePreview = async () => {
    setCapturing(true)
    try {
      const res = await api<{ ok: boolean; running: boolean; preview: BrowserPreviewPayload | null }>(
        '/api/browser/screenshot',
      )
      if (!res.running) {
        setPreview(null)
        toast('Browser is hibernated (0 MB RAM)', 'info')
        await refreshInspector()
        return
      }
      if (res.preview && !res.preview.supported) {
        setPreview(null)
        toast(`Engine ${res.preview.backend || ''} is headless zero-paint (no pixel capture)`, 'info')
        return
      }
      setPreview(res.preview)
    } catch (e: any) {
      toast(e?.message || 'Failed to capture browser preview', 'error')
    } finally {
      setCapturing(false)
    }
  }

  const handleToggleTakeover = async () => {
    if (!inspector?.running) return
    const nextPaused = !inspector.paused_by_human
    setTogglingTakeover(true)
    try {
      const res = await api<{ ok: boolean; running: boolean; paused_by_human: boolean }>(
        '/api/browser/takeover',
        {
          method: 'POST',
          body: JSON.stringify({ paused: nextPaused }),
        },
      )
      if (!res.running) {
        toast('Browser is hibernated', 'info')
      } else {
        toast(
          res.paused_by_human ? 'Agent automation paused — human takeover active' : 'Agent automation resumed',
          'success',
        )
      }
      await refreshInspector()
    } catch (e: any) {
      toast(e?.message || 'Failed to update takeover state', 'error')
    } finally {
      setTogglingTakeover(false)
    }
  }

  const handleSwitchTab = async (tabId: string) => {
    setTabBusyId(tabId)
    try {
      await api('/api/browser/tab/switch', {
        method: 'POST',
        body: JSON.stringify({ tab: tabId }),
      })
      await refreshInspector()
    } catch (e: any) {
      toast(e?.message || 'Failed to focus tab', 'error')
    } finally {
      setTabBusyId(null)
    }
  }

  const handleCloseTab = async (tabId: string) => {
    setTabBusyId(tabId)
    try {
      await api('/api/browser/tab/close', {
        method: 'POST',
        body: JSON.stringify({ tab: tabId }),
      })
      await refreshInspector()
    } catch (e: any) {
      toast(e?.message || 'Failed to close tab', 'error')
    } finally {
      setTabBusyId(null)
    }
  }

  const searchEngineOptions = (doctor?.available_search_engines || []).map((e) => ({
    value: e.id,
    label: e.label,
    hint: e.privacy_note,
  }))

  const handleSaveLogin = async () => {
    if (!loginDomain.trim() || !loginUser.trim() || !loginPass) {
      toast('Enter domain, username, and password', 'error')
      return
    }
    try {
      await api('/api/browser/logins', {
        method: 'POST',
        body: JSON.stringify({
          domain: loginDomain.trim(),
          username: loginUser.trim(),
          password: loginPass,
          label: loginLabel.trim() || undefined,
          remember_session: true,
        }),
      })
      setLoginDomain('')
      setLoginUser('')
      setLoginPass('')
      setLoginLabel('')
      toast('Saved encrypted login in SecretVault', 'success')
      await refreshAll()
    } catch (e: any) {
      toast(e?.message || 'Failed to save login', 'error')
    }
  }

  const handleDeleteLogin = async (id: string) => {
    try {
      await api(`/api/browser/logins/${encodeURIComponent(id)}`, { method: 'DELETE' })
      toast('Deleted login from SecretVault', 'success')
      await refreshAll()
    } catch (e: any) {
      toast(e?.message || 'Delete failed', 'error')
    }
  }

  const handleAddBookmark = async () => {
    if (!bmUrl.trim()) {
      toast('Enter a valid http(s) URL', 'error')
      return
    }
    try {
      await api('/api/browser/bookmarks', {
        method: 'POST',
        body: JSON.stringify({
          url: bmUrl.trim(),
          title: bmTitle.trim() || undefined,
          folder: bmFolder.trim() || undefined,
        }),
      })
      setBmUrl('')
      setBmTitle('')
      setBmFolder('')
      toast('Bookmark saved', 'success')
      await refreshAll()
    } catch (e: any) {
      toast(e?.message || 'Failed to add bookmark', 'error')
    }
  }

  const handleDeleteBookmark = async (id: string) => {
    try {
      await api(`/api/browser/bookmarks/${encodeURIComponent(id)}`, { method: 'DELETE' })
      toast('Bookmark removed', 'success')
      await refreshAll()
    } catch (e: any) {
      toast(e?.message || 'Delete failed', 'error')
    }
  }

  const handleClearHistory = async () => {
    try {
      await api('/api/browser/history', { method: 'DELETE' })
      toast('Browsing history cleared', 'success')
      await refreshAll()
    } catch (e: any) {
      toast(e?.message || 'Failed to clear history', 'error')
    }
  }

  const liveTabs = inspector?.status?.tabs || []
  const netEntries = inspector?.network?.entries || []
  const conEntries = inspector?.console?.entries || []

  const tabs: ReadonlyArray<{ id: ProfileTab; label: string; count?: number }> = [
    { id: 'live', label: 'Live Inspector', count: inspector?.running ? liveTabs.length : undefined },
    { id: 'logins', label: 'Vault Logins', count: logins.length },
    { id: 'bookmarks', label: 'Bookmarks', count: bookmarks.length },
    { id: 'history', label: 'History', count: history.length },
    { id: 'doctor', label: 'Diagnostics' },
  ]

  return (
    <SettingsGroup
      title="Live Inspector, Search & Profile"
      action={
        <button
          type="button"
          onClick={() => void refreshAll()}
          disabled={busy}
          className="z-btn z-btn-ghost z-btn-sm"
        >
          <RefreshCw size={11.5} className={busy ? 'animate-spin' : ''} /> Refresh
        </button>
      }
    >
      <SettingsPanel padded className="flex flex-col gap-4">
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg)]">
              <Search size={12.5} className="text-[var(--muted)]" />
              Address Bar Search Engine
            </span>
            <span className="text-[11px] text-[var(--muted)]">Free privacy & web search engines</span>
          </div>
          {searchEngineOptions.length > 0 ? (
            <ZenkoSelect
              ariaLabel="Browser Search Engine"
              value={searchEngine}
              onChange={onSearchEngineChange}
              options={searchEngineOptions}
            />
          ) : (
            <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2 font-mono text-[11.5px] text-[var(--muted)]">
              {searchEngine}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1 border-b border-[var(--border)] pb-2">
          {tabs.map((t) => {
            const active = tab === t.id
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className={active ? 'z-btn z-btn-primary z-btn-sm' : 'z-btn z-btn-ghost z-btn-sm'}
              >
                {t.label}
                {typeof t.count === 'number' ? ` (${t.count})` : ''}
              </button>
            )
          })}
        </div>

        {tab === 'live' ? (
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5">
              <div className="flex flex-wrap items-center gap-1.5">
                <Activity
                  size={13}
                  className={inspector?.running ? 'text-[var(--accent)]' : 'text-[var(--muted)]'}
                />
                <SettingsBadge
                  label={inspector?.running ? 'Live Session' : 'Hibernated · 0 MB'}
                  tone={inspector?.running ? 'accent' : 'neutral'}
                />
                {inspector?.status?.backend ? (
                  <SettingsBadge
                    label={`${inspector.status.backend} · ${inspector.status.mode}`}
                    tone="neutral"
                  />
                ) : null}
                {typeof inspector?.status?.pss_mb === 'number' ? (
                  <SettingsBadge label={`${inspector.status.pss_mb} MB PSS`} tone="neutral" />
                ) : null}
                {inspector?.paused_by_human ? (
                  <SettingsBadge label="Human Takeover" tone="accent" />
                ) : null}
              </div>

              {inspector?.running ? (
                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    disabled={togglingTakeover}
                    onClick={() => void handleToggleTakeover()}
                    className={
                      inspector.paused_by_human
                        ? 'z-btn z-btn-primary z-btn-sm'
                        : 'z-btn z-btn-secondary z-btn-sm'
                    }
                  >
                    {inspector.paused_by_human ? <Play size={11.5} /> : <Pause size={11.5} />}
                    {inspector.paused_by_human ? 'Resume Agent' : 'Pause Agent'}
                  </button>
                  <button
                    type="button"
                    disabled={capturing || !inspector.supports_visual_capture}
                    onClick={() => void handleCapturePreview()}
                    title={
                      inspector.supports_visual_capture
                        ? 'Capture current viewport frame'
                        : 'Active engine is zero-paint (no visual capture)'
                    }
                    className="z-btn z-btn-secondary z-btn-sm"
                  >
                    <ImageIcon size={11.5} /> {capturing ? 'Capturing…' : 'Capture Frame'}
                  </button>
                </div>
              ) : null}
            </div>

            {!inspector?.running ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-3 text-[11.5px] text-[var(--muted)]">
                Browser is currently hibernated at 0 MB RAM. Inspecting never wakes it — open a page with the agent or click Show Browser above to inspect live tabs, viewport frames, network requests, and console logs here.
              </div>
            ) : (
              <>
                {preview?.data_url ? (
                  <div className="overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                    <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] px-3 py-1.5 text-[11px] text-[var(--muted)]">
                      <span className="min-w-0 truncate font-mono">
                        {preview.title || preview.url || 'Viewport Preview'}
                        {typeof preview.bytes === 'number'
                          ? ` · ${Math.round(preview.bytes / 1024)} KB`
                          : ''}
                      </span>
                      <button
                        type="button"
                        onClick={() => setPreview(null)}
                        className="z-btn z-btn-ghost z-btn-sm shrink-0"
                        aria-label="Dismiss preview"
                      >
                        <X size={11.5} />
                      </button>
                    </div>
                    <img
                      src={preview.data_url}
                      alt={preview.title || 'Live browser viewport preview'}
                      className="max-h-72 w-full bg-[var(--bg)] object-contain"
                    />
                  </div>
                ) : null}

                <div className="flex flex-col gap-1.5">
                  <div className="flex items-center justify-between text-[11px] text-[var(--muted)]">
                    <span className="font-medium text-[var(--fg)]">
                      Open Tabs ({liveTabs.length})
                    </span>
                    {inspector.status?.last_action ? (
                      <span className="truncate font-mono">
                        Last: {inspector.status.last_action}
                      </span>
                    ) : null}
                  </div>
                  {liveTabs.length === 0 ? (
                    <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2 text-[11.5px] text-[var(--muted)]">
                      No open tabs reported.
                    </div>
                  ) : (
                    <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                      {liveTabs.map((t) => (
                        <div
                          key={t.id}
                          className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11.5px]"
                        >
                          <button
                            type="button"
                            disabled={tabBusyId === t.id}
                            onClick={() => void handleSwitchTab(t.id)}
                            className="flex min-w-0 flex-1 items-center gap-2 text-left transition-opacity hover:opacity-85"
                          >
                            <Globe
                              size={12}
                              className={
                                t.active
                                  ? 'shrink-0 text-[var(--accent)]'
                                  : 'shrink-0 text-[var(--muted)]'
                              }
                            />
                            <div className="min-w-0">
                              <div className="truncate font-medium text-[var(--fg)]">
                                {t.title || t.url || 'Untitled Tab'}
                              </div>
                              <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">
                                {t.url}
                              </div>
                            </div>
                          </button>
                          <div className="flex shrink-0 items-center gap-1.5">
                            {t.active ? (
                              <SettingsBadge label="Active" tone="accent" />
                            ) : t.suspended ? (
                              <SettingsBadge label="Suspended" tone="neutral" />
                            ) : null}
                            <button
                              type="button"
                              disabled={tabBusyId === t.id}
                              onClick={() => void handleCloseTab(t.id)}
                              className="z-btn z-btn-ghost z-btn-sm"
                              aria-label={`Close tab ${t.title || t.id}`}
                            >
                              <X size={11.5} />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="flex flex-col gap-2">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setLogTab('network')}
                        className={
                          logTab === 'network'
                            ? 'z-btn z-btn-secondary z-btn-sm'
                            : 'z-btn z-btn-ghost z-btn-sm'
                        }
                      >
                        <Globe size={11.5} /> Network ({netEntries.length})
                      </button>
                      <button
                        type="button"
                        onClick={() => setLogTab('console')}
                        className={
                          logTab === 'console'
                            ? 'z-btn z-btn-secondary z-btn-sm'
                            : 'z-btn z-btn-ghost z-btn-sm'
                        }
                      >
                        <Terminal size={11.5} /> Console ({conEntries.length})
                      </button>
                    </div>
                    {typeof inspector.network?.inflight === 'number' &&
                    inspector.network.inflight > 0 ? (
                      <span className="font-mono text-[10.5px] text-[var(--accent)]">
                        {inspector.network.inflight} inflight
                      </span>
                    ) : null}
                  </div>

                  {logTab === 'network' ? (
                    netEntries.length === 0 ? (
                      <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5 text-[11.5px] text-[var(--muted)]">
                        No captured fetch/XHR requests on the active tab yet.
                      </div>
                    ) : (
                      <div className="max-h-52 divide-y divide-[var(--border)] overflow-y-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] font-mono text-[11px]">
                        {[...netEntries].reverse().map((entry, idx) => {
                          const failed =
                            entry.ok === false || (typeof entry.status === 'number' && entry.status >= 400)
                          return (
                            <div
                              key={`${entry.url || 'req'}-${idx}`}
                              className="flex items-center justify-between gap-2 px-3 py-1.5"
                            >
                              <div className="flex min-w-0 items-center gap-2">
                                <span
                                  className={
                                    failed
                                      ? 'shrink-0 font-semibold text-[var(--accent)]'
                                      : 'shrink-0 text-[var(--muted)]'
                                  }
                                >
                                  {entry.status || 'ERR'}
                                </span>
                                <span className="shrink-0 text-[var(--fg)]">
                                  {entry.method || 'GET'}
                                </span>
                                <span className="truncate text-[var(--muted)]">
                                  {entry.url || entry.error || ''}
                                </span>
                              </div>
                              {typeof entry.ms === 'number' ? (
                                <span className="shrink-0 text-[10px] text-[var(--muted)]">
                                  {entry.ms}ms
                                </span>
                              ) : null}
                            </div>
                          )
                        })}
                      </div>
                    )
                  ) : conEntries.length === 0 ? (
                    <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-2.5 text-[11.5px] text-[var(--muted)]">
                      No console messages captured on the active tab yet.
                    </div>
                  ) : (
                    <div className="max-h-52 divide-y divide-[var(--border)] overflow-y-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] font-mono text-[11px]">
                      {[...conEntries].reverse().map((entry, idx) => {
                        const isErr = entry.level === 'error'
                        return (
                          <div
                            key={`${entry.ts || idx}-${idx}`}
                            className="flex items-start gap-2 px-3 py-1.5"
                          >
                            <span
                              className={
                                isErr
                                  ? 'shrink-0 uppercase text-[var(--accent)]'
                                  : 'shrink-0 uppercase text-[var(--muted)]'
                              }
                            >
                              {entry.level || 'log'}
                            </span>
                            <span className="min-w-0 break-all text-[var(--fg)]">
                              {entry.text || ''}
                            </span>
                          </div>
                        )
                      })}
                    </div>
                  )}
                </div>
              </>
            )}
          </div>
        ) : null}

        {tab === 'logins' ? (
          <div className="flex flex-col gap-3">
            <p className="text-[11.5px] text-[var(--muted)]">
              Passwords are encrypted with AES-256-GCM inside Zenko&apos;s SecretVault. AI automations can autofill saved sites without ever seeing raw passwords in prompts or logs.
            </p>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <input
                type="text"
                value={loginDomain}
                onChange={(e) => setLoginDomain(e.target.value)}
                placeholder="Site domain (e.g. youtube.com)"
                className="z-input font-mono text-[12px]"
              />
              <input
                type="text"
                value={loginUser}
                onChange={(e) => setLoginUser(e.target.value)}
                placeholder="Username or email"
                className="z-input font-mono text-[12px]"
              />
              <input
                type="password"
                value={loginPass}
                onChange={(e) => setLoginPass(e.target.value)}
                placeholder="Password (encrypted in SecretVault)"
                className="z-input font-mono text-[12px]"
              />
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={loginLabel}
                  onChange={(e) => setLoginLabel(e.target.value)}
                  placeholder="Label (optional)"
                  className="z-input min-w-0 flex-1 text-[12px]"
                />
                <button
                  type="button"
                  onClick={() => void handleSaveLogin()}
                  className="z-btn z-btn-secondary z-btn-sm shrink-0"
                >
                  <Plus size={12} /> Save
                </button>
              </div>
            </div>
            {logins.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-3 text-[11.5px] text-[var(--muted)]">
                No saved logins yet. Add a site above or sign in directly inside Zenko Browser GUI with Remember Sessions enabled.
              </div>
            ) : (
              <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                {logins.map((item) => (
                  <div key={item.id} className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]">
                    <div className="flex min-w-0 items-center gap-2">
                      <KeyRound size={12.5} className="shrink-0 text-[var(--accent)]" />
                      <div className="min-w-0">
                        <div className="truncate font-medium text-[var(--fg)]">
                          {item.domain} <span className="font-mono text-[11px] text-[var(--muted)]">· {item.username}</span>
                        </div>
                        <div className="truncate text-[10.5px] text-[var(--muted)]">
                          {item.label} · AES-256-GCM encrypted
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => void handleDeleteLogin(item.id)}
                      className="z-btn z-btn-ghost z-btn-sm shrink-0"
                      aria-label={`Delete ${item.domain}`}
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {tab === 'bookmarks' ? (
          <div className="flex flex-col gap-3">
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              <input
                type="text"
                value={bmUrl}
                onChange={(e) => setBmUrl(e.target.value)}
                placeholder="https://example.com"
                className="z-input font-mono text-[12px]"
              />
              <input
                type="text"
                value={bmTitle}
                onChange={(e) => setBmTitle(e.target.value)}
                placeholder="Title (optional)"
                className="z-input text-[12px]"
              />
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={bmFolder}
                  onChange={(e) => setBmFolder(e.target.value)}
                  placeholder="Folder (optional)"
                  className="z-input min-w-0 flex-1 text-[12px]"
                />
                <button
                  type="button"
                  onClick={() => void handleAddBookmark()}
                  className="z-btn z-btn-secondary z-btn-sm shrink-0"
                >
                  <Plus size={12} /> Add
                </button>
              </div>
            </div>
            {bookmarks.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-3 text-[11.5px] text-[var(--muted)]">
                No bookmarks yet. Press ☆ or Ctrl+D inside Zenko Browser GUI, or add one here.
              </div>
            ) : (
              <div className="divide-y divide-[var(--border)] overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                {bookmarks.map((bm) => (
                  <div key={bm.id} className="flex items-center justify-between gap-2 px-3 py-2 text-[12px]">
                    <div className="flex min-w-0 items-center gap-2">
                      <Bookmark size={12.5} className="shrink-0 text-[var(--accent)]" />
                      <div className="min-w-0">
                        <div className="truncate font-medium text-[var(--fg)]">
                          {bm.title}
                          {bm.folder ? (
                            <span className="ml-1.5 text-[10.5px] text-[var(--muted)]">[{bm.folder}]</span>
                          ) : null}
                        </div>
                        <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">{bm.url}</div>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => void handleDeleteBookmark(bm.id)}
                      className="z-btn z-btn-ghost z-btn-sm shrink-0"
                      aria-label={`Remove ${bm.title}`}
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {tab === 'history' ? (
          <div className="flex flex-col gap-2.5">
            <div className="flex items-center justify-between">
              <span className="text-[11.5px] text-[var(--muted)]">
                Recent visits (sensitive OAuth/token query params stripped automatically)
              </span>
              {history.length > 0 ? (
                <button
                  type="button"
                  onClick={() => void handleClearHistory()}
                  className="z-btn z-btn-ghost z-btn-sm"
                >
                  <Trash2 size={11.5} /> Clear
                </button>
              ) : null}
            </div>
            {history.length === 0 ? (
              <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-3 py-3 text-[11.5px] text-[var(--muted)]">
                No history recorded yet.
              </div>
            ) : (
              <div className="max-h-56 divide-y divide-[var(--border)] overflow-y-auto rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)]">
                {history.slice(0, 30).map((h) => (
                  <div key={h.url} className="flex items-center justify-between gap-2 px-3 py-1.5 text-[11.5px]">
                    <div className="flex min-w-0 items-center gap-2">
                      <Clock size={11.5} className="shrink-0 text-[var(--muted)]" />
                      <div className="min-w-0">
                        <div className="truncate text-[var(--fg)]">{h.title || h.url}</div>
                        <div className="truncate font-mono text-[10.5px] text-[var(--muted)]">{h.url}</div>
                      </div>
                    </div>
                    <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">{h.visit_count}×</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        ) : null}

        {tab === 'doctor' && doctor ? (
          <div className="flex flex-col gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] p-3 text-[11.5px]">
            <div className="flex flex-wrap items-center gap-1.5">
              <ShieldCheck size={13} className="text-[var(--accent)]" />
              <span className="font-medium text-[var(--fg)]">Bridge v{doctor.bridge_version}</span>
              <SettingsBadge
                label={doctor.remember_sessions ? 'Sessions Persistent' : 'Ephemeral'}
                tone={doctor.remember_sessions ? 'accent' : 'neutral'}
              />
              <SettingsBadge
                label={doctor.cookies_db_exists ? `Cookies DB (${Math.round(doctor.cookies_db_bytes / 1024)} KB)` : 'Fresh Cookies DB'}
                tone="neutral"
              />
            </div>
            {doctor.gstreamer_codecs?.available ? (
              <div className="flex flex-wrap items-center gap-1.5 font-mono text-[11px] text-[var(--muted)]">
                <span>GStreamer:</span>
                {(['h264', 'vp9', 'aac', 'opus', 'libav'] as const).map((codec) => {
                  const ok = Boolean(doctor.gstreamer_codecs?.[codec])
                  return (
                    <SettingsBadge
                      key={codec}
                      label={`${codec.toUpperCase()} ${ok ? 'OK' : 'Missing'}`}
                      tone={ok ? 'accent' : 'neutral'}
                    />
                  )
                })}
              </div>
            ) : null}
            {doctor.live_media_diagnostics ? (
              <div className="font-mono text-[11px] text-[var(--muted)]">
                Live Fidelity: webdriver={String(doctor.live_media_diagnostics.webdriver)} · native_fetch={String(doctor.live_media_diagnostics.fetch_native_signature)} · cookies={String(doctor.live_media_diagnostics.cookies_enabled)}
              </div>
            ) : null}
            {Array.isArray(doctor.recommendations) && doctor.recommendations.length > 0 ? (
              <ul className="list-disc space-y-1 pl-4 text-[11px] text-[var(--muted)]">
                {doctor.recommendations.map((rec, i) => (
                  <li key={i}>{rec}</li>
                ))}
              </ul>
            ) : (
              <div className="text-[11px] text-[var(--muted)]">
                All media codecs, persistent session storage, and browser fidelity checks are healthy.
              </div>
            )}
          </div>
        ) : null}
      </SettingsPanel>
    </SettingsGroup>
  )
}
