import { useCallback, useEffect, useState } from 'react'
import {
  Bookmark,
  Clock,
  KeyRound,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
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

interface BrowserProfilePanelProps {
  searchEngine: string
  onSearchEngineChange: (next: string) => void
  toast: (msg: string, tone?: 'success' | 'error' | 'info') => void
}

type ProfileTab = 'logins' | 'bookmarks' | 'history' | 'doctor'

export function BrowserProfilePanel({
  searchEngine,
  onSearchEngineChange,
  toast,
}: BrowserProfilePanelProps) {
  const [tab, setTab] = useState<ProfileTab>('logins')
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

  const refreshAll = useCallback(async () => {
    setBusy(true)
    try {
      const [docRes, bmRes, histRes, loginRes] = await Promise.all([
        api<BrowserDoctorPayload>('/api/browser/doctor').catch(() => null),
        api<{ bookmarks: BrowserBookmarkItem[] }>('/api/browser/bookmarks').catch(() => null),
        api<{ history: BrowserHistoryItem[] }>('/api/browser/history').catch(() => null),
        api<{ logins: SavedLoginItem[] }>('/api/browser/logins').catch(() => null),
      ])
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

  const tabs: ReadonlyArray<{ id: ProfileTab; label: string; count?: number }> = [
    { id: 'logins', label: 'Vault Logins', count: logins.length },
    { id: 'bookmarks', label: 'Bookmarks', count: bookmarks.length },
    { id: 'history', label: 'History', count: history.length },
    { id: 'doctor', label: 'Diagnostics' },
  ]

  return (
    <SettingsGroup
      title="Search, Vault & Profile"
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
