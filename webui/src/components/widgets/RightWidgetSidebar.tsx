import { memo, useCallback, useEffect, useRef, useState, type FormEvent } from 'react'
import {
  Eye,
  EyeOff,
  Loader2,
  PanelRightClose,
  Plus,
  RefreshCw,
  Search,
  Sparkles,
  Wand2,
  X,
} from 'lucide-react'
import { api } from '@/lib/api'
import { prefetchView } from '@/lib/view-prefetch'
import type { ActiveView, UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { ZenkoIcon } from '@/components/beui/ZenkoIcon'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import { WidgetCard } from './WidgetCard'
import type { WidgetCatalogEntry, WidgetManifest, WidgetsListResponse } from './types'

const SIDEBAR_WIDTH_PX = 312
const TRANSITION_MS = 230

export const RightWidgetSidebar = memo(function RightWidgetSidebar({
  open,
  hidden = false,
  ui,
  activeView,
  onSelectView,
  onCloseToDock,
  onToggleMode,
  onOpenQuickSearch,
  isTemporaryChat = false,
  onToggleTemporaryChat,
  monitorOpen = false,
  activeBgCount = 0,
  onToggleMonitor,
  onAskAgentCreateWidget,
  onNotify,
}: {
  open: boolean
  hidden?: boolean
  ui: UiCustomization
  activeView: ActiveView
  onSelectView: (v: ActiveView) => void
  onCloseToDock: () => void
  onToggleMode: () => void
  onOpenQuickSearch?: () => void
  isTemporaryChat?: boolean
  onToggleTemporaryChat?: () => void
  monitorOpen?: boolean
  activeBgCount?: number
  onToggleMonitor?: () => void
  onAskAgentCreateWidget?: (prompt: string) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}) {
  const { isOpen: previewOpen, openLauncher, openTabs, selectTab } = useGlobalPreview()
  const active = open && !hidden && !previewOpen
  const [rendered, setRendered] = useState(active)
  const [openPhase, setOpenPhase] = useState(active)
  const [widgets, setWidgets] = useState<WidgetManifest[]>([])
  const [catalog, setCatalog] = useState<WidgetCatalogEntry[]>([])
  const [loading, setLoading] = useState(false)
  const [refreshingIds, setRefreshingIds] = useState<Record<string, boolean>>({})
  const [addOpen, setAddOpen] = useState(false)
  const [aiWidgetPrompt, setAiWidgetPrompt] = useState('')
  const initialRefreshedRef = useRef(false)

  useEffect(() => {
    if (active) {
      setRendered(true)
      let raf2 = 0
      const raf1 = window.requestAnimationFrame(() => {
        raf2 = window.requestAnimationFrame(() => setOpenPhase(true))
      })
      return () => {
        window.cancelAnimationFrame(raf1)
        if (raf2) window.cancelAnimationFrame(raf2)
      }
    }
    setOpenPhase(false)
    if (!rendered) return
    const timer = window.setTimeout(() => setRendered(false), TRANSITION_MS + 35)
    return () => window.clearTimeout(timer)
  }, [active, rendered])

  const loadWidgets = useCallback(async (autoRefreshStale = false) => {
    setLoading(true)
    try {
      const res = await api<WidgetsListResponse>('/api/widgets')
      const list = res.widgets || []
      setWidgets(list)
      setCatalog(res.catalog || [])

      if (autoRefreshStale) {
        const stale = list.filter(
          (w) =>
            w.data_source?.type !== 'static' &&
            !w.needs_setup &&
            (!w.last_refreshed_at ||
              Date.now() - Date.parse(w.last_refreshed_at) > Math.max(30, w.refresh_secs) * 1000),
        )
        for (const w of stale) {
          setRefreshingIds((prev) => ({ ...prev, [w.id]: true }))
          api<{ widget: WidgetManifest }>(`/api/widgets/${encodeURIComponent(w.id)}/refresh`, {
            method: 'POST',
          })
            .then((refreshed) => {
              if (refreshed.widget) {
                setWidgets((prev) =>
                  prev.map((item) => (item.id === refreshed.widget.id ? refreshed.widget : item)),
                )
              }
            })
            .catch(() => {})
            .finally(() => {
              setRefreshingIds((prev) => ({ ...prev, [w.id]: false }))
            })
        }
      }
    } catch {
      // ignore transient network errors
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    if (!active) return
    const shouldRefresh = !initialRefreshedRef.current
    initialRefreshedRef.current = true
    void loadWidgets(shouldRefresh)
  }, [active, loadWidgets])

  // Live refresh when Zenko's AI agent installs or updates a widget via `widget_tool`
  useEffect(() => {
    const onUpdated = () => {
      void loadWidgets(true)
    }
    window.addEventListener('zenko-widgets-updated', onUpdated)
    return () => window.removeEventListener('zenko-widgets-updated', onUpdated)
  }, [loadWidgets])

  // Receive sandboxed HTML widget postMessage action requests
  useEffect(() => {
    const onMsg = (ev: MessageEvent) => {
      const d = ev.data as { zenkoWidgetId?: string; action?: string; payload?: Record<string, unknown> }
      if (!d || typeof d.zenkoWidgetId !== 'string' || typeof d.action !== 'string') return
      void api<{ widget?: WidgetManifest }>(
        `/api/widgets/${encodeURIComponent(d.zenkoWidgetId)}/action`,
        {
          method: 'POST',
          body: JSON.stringify({ action: d.action, payload: d.payload || {} }),
        },
      )
        .then((res) => {
          if (res.widget) {
            setWidgets((prev) => prev.map((w) => (w.id === res.widget!.id ? res.widget! : w)))
          }
        })
        .catch(() => {})
    }
    window.addEventListener('message', onMsg)
    return () => window.removeEventListener('message', onMsg)
  }, [])

  const refreshOne = useCallback(async (id: string) => {
    setRefreshingIds((prev) => ({ ...prev, [id]: true }))
    try {
      const res = await api<{ widget: WidgetManifest }>(
        `/api/widgets/${encodeURIComponent(id)}/refresh`,
        { method: 'POST' },
      )
      if (res.widget) {
        setWidgets((prev) => prev.map((w) => (w.id === id ? res.widget : w)))
      }
    } finally {
      setRefreshingIds((prev) => ({ ...prev, [id]: false }))
    }
  }, [])

  const refreshAll = useCallback(async () => {
    const targets = widgets.filter((w) => w.data_source?.type !== 'static' && !w.needs_setup)
    await Promise.all(targets.map((w) => refreshOne(w.id)))
  }, [widgets, refreshOne])

  const installCatalogWidget = async (entry: WidgetCatalogEntry) => {
    try {
      const res = await api<{ widget: WidgetManifest }>('/api/widgets', {
        method: 'POST',
        body: JSON.stringify({ catalog_id: entry.id }),
      })
      if (res.widget) {
        setWidgets((prev) => {
          const exists = prev.some((w) => w.id === res.widget.id)
          return exists
            ? prev.map((w) => (w.id === res.widget.id ? res.widget : w))
            : [...prev, res.widget]
        })
        setAddOpen(false)
        onNotify?.(`Added ${entry.title} widget`, 'success')
        if (res.widget.data_source?.type !== 'static') {
          void refreshOne(res.widget.id)
        }
      }
    } catch (e: any) {
      onNotify?.(e?.message || 'Failed to add widget', 'error')
    }
  }

  const handleAskAgentBuild = (e: FormEvent) => {
    e.preventDefault()
    const clean = aiWidgetPrompt.trim()
    if (!clean) return
    setAiWidgetPrompt('')
    setAddOpen(false)
    onAskAgentCreateWidget?.(
      `Create and install a live interactive widget for the Right Widget Sidebar using widget_tool: ${clean}. Make it visually polished using Zenko's 60/30/10 CSS theme tokens (--bg, --surface, --card, --border, --fg, --muted, --accent). If any API key is required, declare required_secrets and ask me cleanly via ask_user.`,
    )
  }

  if (!rendered) return null

  const exiting = !active

  return (
    <aside
      data-slot="zenko-right-widget-sidebar"
      aria-label="Right widgets sidebar"
      style={{
        width: SIDEBAR_WIDTH_PX,
        transform: openPhase ? 'translate3d(0, 0, 0)' : 'translate3d(100%, 0, 0)',
        opacity: openPhase ? 1 : 0.2,
      }}
      className={cn(
        'zenko-desktop-panel flex h-full shrink-0 p-2 transition-[transform,opacity] duration-[230ms] ease-[cubic-bezier(0.22,1,0.36,1)] will-change-[transform,opacity]',
        exiting
          ? 'pointer-events-none absolute inset-y-0 right-0 z-30'
          : 'relative z-20',
      )}
    >
      <div className="flex h-full w-full flex-col overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] shadow-[0_12px_34px_rgba(0,0,0,0.32)]">
        {/* Top Header */}
        <div className="flex shrink-0 items-center justify-between gap-2 px-3.5 pt-3 pb-2">
          <div className="flex min-w-0 items-center gap-2">
            <Sparkles size={15} className="shrink-0 text-[var(--accent)]" />
            <span
              className="truncate text-[14.5px] font-semibold tracking-[-0.02em] text-[var(--fg)]"
              style={{ fontFamily: 'var(--font-display)' }}
            >
              Widgets
            </span>
            <span className="rounded-full bg-[var(--card)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--muted)] tabular-nums">
              {widgets.length}
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            <ZenkoTooltip label="Add or generate widget" side="bottom">
              <button
                type="button"
                aria-label="Add or generate widget"
                onClick={() => setAddOpen((v) => !v)}
                className={cn(
                  'flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg transition-colors',
                  addOpen
                    ? 'bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
                )}
              >
                {addOpen ? <X size={14} /> : <Plus size={14} />}
              </button>
            </ZenkoTooltip>
            <ZenkoTooltip label="Refresh all widgets" side="bottom">
              <button
                type="button"
                aria-label="Refresh all widgets"
                onClick={() => void refreshAll()}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                <RefreshCw size={13} />
              </button>
            </ZenkoTooltip>
            <ZenkoTooltip label="Switch back to Right Dock" side="bottom">
              <button
                type="button"
                aria-label="Close widgets sidebar and show Right Dock"
                onClick={onCloseToDock}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <PanelRightClose size={14} />
              </button>
            </ZenkoTooltip>
          </div>
        </div>

        {/* Compact Quick Navigation Strip so all Dock actions remain 1-click reachable */}
        <div className="mx-3 mb-2 flex shrink-0 items-center justify-between gap-0.5 rounded-xl border border-[var(--border)]/75 bg-[var(--bg)]/65 px-1.5 py-1">
          <ZenkoTooltip label="Quick Search (⌘K)" side="bottom">
            <button
              type="button"
              onClick={() => onOpenQuickSearch?.()}
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <Search size={13.5} />
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label={isTemporaryChat ? 'Exit Incognito' : 'Incognito Chat'} side="bottom">
            <button
              type="button"
              onClick={() => onToggleTemporaryChat?.()}
              className={cn(
                'flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg transition-colors',
                isTemporaryChat
                  ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
                  : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
              )}
            >
              <EyeOff size={13.5} />
            </button>
          </ZenkoTooltip>
          {(
            [
              ['telemetry', 'Dashboard', 'grid'],
              ['chat', 'Chat', 'chat'],
              ['graph', 'Graph', 'graph'],
            ] as const
          ).map(([id, label, icon]) => (
            <ZenkoTooltip key={id} label={label} side="bottom">
              <button
                type="button"
                onClick={() => onSelectView(id)}
                onMouseEnter={() => prefetchView(id)}
                onFocus={() => prefetchView(id)}
                className={cn(
                  'flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg transition-colors',
                  activeView === id
                    ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
                    : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
                )}
              >
                <ZenkoIcon slot={icon} icons={ui.icons} size={13.5} />
              </button>
            </ZenkoTooltip>
          ))}
          <ZenkoTooltip label="Preview (3D · Web · Docs)" side="bottom">
            <button
              type="button"
              onClick={() => {
                onCloseToDock()
                if (openTabs.length > 0 && openTabs[0]) {
                  selectTab(openTabs[0].id)
                } else {
                  openLauncher('model3d')
                }
              }}
              aria-label="Open Preview Sidebar"
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <Eye size={13.5} />
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="zenko_task" side="bottom">
            <button
              type="button"
              onClick={onToggleMonitor}
              className={cn(
                'relative flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg transition-colors',
                monitorOpen
                  ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]'
                  : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
              )}
            >
              <ZenkoIcon slot="terminal" icons={ui.icons} size={13.5} />
              {activeBgCount > 0 ? (
                <span className="absolute right-0.5 top-0.5 h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
              ) : null}
            </button>
          </ZenkoTooltip>
          <ZenkoTooltip label="Customization" side="bottom">
            <button
              type="button"
              onClick={() => onSelectView('appearance')}
              onMouseEnter={() => prefetchView('appearance')}
              onFocus={() => prefetchView('appearance')}
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            >
              <ZenkoIcon slot="palette" icons={ui.icons} size={13.5} />
            </button>
          </ZenkoTooltip>
          <ThemeToggle
            mode={ui.mode === 'light' ? 'light' : 'dark'}
            variant={ui.motion.theme_transition || 'circle-blur'}
            start="top-right"
            onToggle={onToggleMode}
            aria-label="Toggle Dark / Light mode"
            className="h-7 w-7 rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
            iconClassName="size-[13.5px]"
          />
        </div>

        {/* Add Widget Catalog + AI Generative Widget Drawer */}
        {addOpen ? (
          <div className="mx-3 mb-2 flex shrink-0 flex-col gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--bg)]/85 p-2.5">
            <form onSubmit={handleAskAgentBuild} className="flex flex-col gap-1.5">
              <div className="flex items-center gap-1.5 font-mono text-[9.5px] uppercase tracking-wider text-[var(--accent)]">
                <Wand2 size={11} />
                <span>Ask Zenko AI to Build Any Widget</span>
              </div>
              <div className="flex items-center gap-1">
                <input
                  type="text"
                  value={aiWidgetPrompt}
                  onChange={(e) => setAiWidgetPrompt(e.target.value)}
                  placeholder="e.g. Spotify deck, GitHub PRs, crypto…"
                  className="h-7 min-w-0 flex-1 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 outline-none focus:border-[var(--accent)]"
                />
                <button
                  type="submit"
                  disabled={!aiWidgetPrompt.trim()}
                  className="h-7 shrink-0 cursor-pointer rounded-lg bg-[var(--accent)] px-2.5 text-[10.5px] font-medium text-[var(--primary-fg)] disabled:opacity-40"
                >
                  Build
                </button>
              </div>
            </form>

            <div className="h-px bg-[var(--border)]/70" />

            <div className="flex flex-col gap-1">
              <div className="font-mono text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                Built-In Catalog
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                {catalog.map((entry) => {
                  const installed = widgets.some((w) => w.id === entry.id)
                  return (
                    <button
                      key={entry.id}
                      type="button"
                      onClick={() => void installCatalogWidget(entry)}
                      className={cn(
                        'flex cursor-pointer flex-col items-start rounded-lg border px-2 py-1.5 text-left transition-colors',
                        installed
                          ? 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))]'
                          : 'border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] hover:bg-[var(--card)]',
                      )}
                    >
                      <span className="text-[11px] font-medium text-[var(--fg)]">
                        {entry.title}
                      </span>
                      <span className="truncate font-mono text-[9px] text-[var(--muted)]">
                        {installed ? 'Installed' : entry.category}
                      </span>
                    </button>
                  )
                })}
              </div>
            </div>
          </div>
        ) : null}

        {/* Scrollable Widgets Stack */}
        <CompactScrollArea
          smooth={ui.motion.smooth_scroll !== false}
          className="min-h-0 flex-1"
          viewportClassName="px-3 pb-3 pr-3.5"
        >
          {loading && widgets.length === 0 ? (
            <div className="flex items-center justify-center gap-2 py-10 font-mono text-[11px] text-[var(--muted)]">
              <Loader2 size={14} className="animate-spin text-[var(--accent)]" />
              <span>Loading widgets…</span>
            </div>
          ) : widgets.length === 0 ? (
            <div className="flex flex-col items-center gap-2 rounded-xl border border-dashed border-[var(--border)] px-4 py-8 text-center">
              <Sparkles size={18} className="text-[var(--accent)]" />
              <div className="text-[12px] font-medium text-[var(--fg)]">No widgets yet</div>
              <div className="text-[11px] text-[var(--muted)]">
                Click + to add Weather, Markets, Focus Timer, Music Player, or ask Zenko AI to build a custom widget.
              </div>
            </div>
          ) : (
            <div className="flex flex-col gap-2.5">
              {widgets.map((widget) => (
                <WidgetCard
                  key={widget.id}
                  widget={widget}
                  ui={ui}
                  refreshing={Boolean(refreshingIds[widget.id])}
                  onRefresh={() => refreshOne(widget.id)}
                  onPatch={async (patch) => {
                    const res = await api<{ widget: WidgetManifest }>(
                      `/api/widgets/${encodeURIComponent(widget.id)}`,
                      { method: 'PATCH', body: JSON.stringify(patch) },
                    )
                    if (res.widget) {
                      setWidgets((prev) =>
                        prev
                          .map((w) => (w.id === widget.id ? res.widget : w))
                          .sort((a, b) => Number(b.pinned) - Number(a.pinned) || a.order - b.order),
                      )
                    }
                  }}
                  onDelete={async () => {
                    await api(`/api/widgets/${encodeURIComponent(widget.id)}`, { method: 'DELETE' })
                    setWidgets((prev) => prev.filter((w) => w.id !== widget.id))
                    onNotify?.(`Removed ${widget.title}`, 'info')
                  }}
                  onAction={async (action, payload) => {
                    const res = await api<{ widget?: WidgetManifest }>(
                      `/api/widgets/${encodeURIComponent(widget.id)}/action`,
                      {
                        method: 'POST',
                        body: JSON.stringify({ action, payload: payload || {} }),
                      },
                    )
                    if (res.widget) {
                      setWidgets((prev) => prev.map((w) => (w.id === widget.id ? res.widget! : w)))
                    }
                  }}
                  onSaveSecret={async (key, value) => {
                    const res = await api<{ widget: WidgetManifest }>(
                      `/api/widgets/${encodeURIComponent(widget.id)}/secret`,
                      {
                        method: 'POST',
                        body: JSON.stringify({ key, value }),
                      },
                    )
                    if (res.widget) {
                      setWidgets((prev) => prev.map((w) => (w.id === widget.id ? res.widget : w)))
                      onNotify?.(`Saved ${key} to encrypted Vault`, 'success')
                    }
                  }}
                />
              ))}
            </div>
          )}
        </CompactScrollArea>
      </div>
    </aside>
  )
})
