import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  Archive,
  CornerDownLeft,
  EyeOff,
  LayoutGrid,
  Lock,
  MessageSquare,
  Moon,
  Palette,
  Pin,
  Plus,
  Search,
  Settings,
  Share2,
  Sliders,
  Sparkles,
  Sun,
  Terminal,
  X,
  Zap,
} from 'lucide-react'
import { api } from '@/lib/api'
import { SPRING_PANEL } from '@/lib/ease'
import { fuzzyMatch, splitFuzzySegments } from '@/lib/fuzzy'
import type {
  ActiveView,
  ChatProject,
  Session,
  SettingsGroupSchema,
  StudioCategory,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { ProjectIconGlyph } from '@/components/chat/SidebarChatExplorer'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'

export type SearchScope = 'all' | 'chats' | 'projects' | 'views' | 'settings' | 'studio' | 'actions'

interface SearchResultItem {
  id: string
  scope: Exclude<SearchScope, 'all'>
  title: string
  subtitle?: string
  badge?: string
  icon: ReactNode
  keywords?: string[]
  onSelect: () => void
}

interface ContentSearchHit {
  session_id: string
  session_title: string
  snippet: string
}

const SCOPE_TABS: ReadonlyArray<{ id: SearchScope; label: string }> = [
  { id: 'all', label: 'All' },
  { id: 'chats', label: 'Chats' },
  { id: 'projects', label: 'Projects' },
  { id: 'settings', label: 'Settings' },
  { id: 'studio', label: 'Customize' },
  { id: 'views', label: 'Views' },
  { id: 'actions', label: 'Actions' },
]

const SCOPE_LABEL: Record<Exclude<SearchScope, 'all'>, string> = {
  chats: 'Chats',
  projects: 'Projects',
  views: 'Views',
  settings: 'Settings',
  studio: 'Appearance Studio',
  actions: 'Quick Actions',
}

function HighlightMatch({ text, indices }: { text: string; indices: readonly number[] }) {
  const segs = splitFuzzySegments(text, indices)
  return (
    <>
      {segs.map((seg, i) =>
        seg.highlighted ? (
          <mark
            key={i}
            className="rounded-[2px] bg-transparent font-semibold text-[var(--accent)]"
          >
            {seg.text}
          </mark>
        ) : (
          <span key={i}>{seg.text}</span>
        ),
      )}
    </>
  )
}

export function GlobalQuickSearch({
  open,
  onClose,
  sessions,
  projects,
  settingsSchema,
  studioSchema,
  isDarkMode,
  streamingEnabled,
  isTemporaryChat,
  onSelectChat,
  onNewChat,
  onNewChatInProject,
  onToggleTemporaryChat,
  onSelectView,
  onOpenSettingsPage,
  onOpenStudioTarget,
  onToggleMode,
  onToggleStreaming,
  onToggleMonitor,
  paletteStyle = 'default',
  className,
}: {
  open: boolean
  onClose: () => void
  sessions: readonly Session[]
  projects: readonly ChatProject[]
  settingsSchema: readonly SettingsGroupSchema[]
  studioSchema: readonly StudioCategory[]
  isDarkMode: boolean
  streamingEnabled: boolean
  isTemporaryChat: boolean
  onSelectChat: (id: string) => void
  onNewChat: () => void
  onNewChatInProject: (projectId: string) => void
  onToggleTemporaryChat: () => void
  onSelectView: (view: ActiveView) => void
  onOpenSettingsPage: (pageId: string) => void
  onOpenStudioTarget: (categoryId: string, subId: string) => void
  onToggleMode: () => void
  onToggleStreaming: () => void
  onToggleMonitor: () => void
  paletteStyle?: 'default' | 'easeui_palette'
  className?: string
}) {
  const [query, setQuery] = useState('')
  const [scope, setScope] = useState<SearchScope>('all')
  const [activeIndex, setActiveIndex] = useState(0)
  const [ftsHits, setFtsHits] = useState<Record<string, string>>({})
  const inputRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    setQuery('')
    setScope('all')
    setActiveIndex(0)
    setFtsHits({})
    const t = window.setTimeout(() => inputRef.current?.focus(), 20)
    return () => window.clearTimeout(t)
  }, [open])

  // Debounced full-text message search across all stored chats
  useEffect(() => {
    if (!open) return
    const trimmed = query.trim()
    if (trimmed.length < 2) {
      setFtsHits({})
      return
    }
    let cancelled = false
    const timer = window.setTimeout(async () => {
      try {
        const res = await api<{ hits?: ContentSearchHit[] }>(
          `/api/sessions/search?q=${encodeURIComponent(trimmed)}&limit=16`,
        )
        if (cancelled) return
        const map: Record<string, string> = {}
        for (const h of res.hits || []) {
          if (h.session_id && !map[h.session_id]) map[h.session_id] = h.snippet
        }
        setFtsHits(map)
      } catch {
        if (!cancelled) setFtsHits({})
      }
    }, 180)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [open, query])

  const projectById = useMemo(() => {
    const map = new Map<string, ChatProject>()
    for (const p of projects) map.set(p.id, p)
    return map
  }, [projects])

  const allItems = useMemo<SearchResultItem[]>(() => {
    const items: SearchResultItem[] = []

    // 1. Quick Actions
    items.push(
      {
        id: 'action:new-chat',
        scope: 'actions',
        title: 'New Chat',
        subtitle: 'Start a fresh conversation',
        badge: 'Action',
        icon: <Plus size={14} />,
        keywords: ['create', 'conversation', 'blank', 'fresh'],
        onSelect: () => {
          onNewChat()
          onClose()
        },
      },
      {
        id: 'action:temp-chat',
        scope: 'actions',
        title: isTemporaryChat ? 'Exit Temporary Chat' : 'Start Temporary Chat',
        subtitle: 'Quick scratch chat hidden from sidebar history',
        badge: isTemporaryChat ? 'Active' : 'Ephemeral',
        icon: <EyeOff size={14} />,
        keywords: ['ephemeral', 'incognito', 'private', 'scratch', 'temp'],
        onSelect: () => {
          onToggleTemporaryChat()
          onClose()
        },
      },
      {
        id: 'action:theme-mode',
        scope: 'actions',
        title: isDarkMode ? 'Switch to Light Mode' : 'Switch to Dark Mode',
        subtitle: 'Toggle global 60/30/10 theme polarity',
        badge: isDarkMode ? 'Dark' : 'Light',
        icon: isDarkMode ? <Sun size={14} /> : <Moon size={14} />,
        keywords: ['theme', 'dark', 'light', 'appearance', 'color'],
        onSelect: () => {
          onToggleMode()
          onClose()
        },
      },
      {
        id: 'action:streaming',
        scope: 'actions',
        title: `Live Response Streaming: ${streamingEnabled ? 'ON' : 'OFF'}`,
        subtitle: 'Toggle token-by-token SSE streaming (also in Settings)',
        badge: streamingEnabled ? 'ON' : 'OFF',
        icon: <Zap size={14} />,
        keywords: ['stream', 'sse', 'tokens', 'settings', 'live'],
        onSelect: () => {
          onToggleStreaming()
          onClose()
        },
      },
      {
        id: 'action:monitor',
        scope: 'actions',
        title: 'Toggle zenko_task Monitor',
        subtitle: 'Inspect running background terminals and subagents',
        badge: 'Tasks',
        icon: <Terminal size={14} />,
        keywords: ['terminal', 'jobs', 'background', 'activity', 'subagents'],
        onSelect: () => {
          onToggleMonitor()
          onClose()
        },
      },
    )

    // 2. Views
    const viewDefs: ReadonlyArray<{
      view: ActiveView
      title: string
      subtitle: string
      icon: ReactNode
      keywords: string[]
    }> = [
      {
        view: 'chat',
        title: 'Chat Workbench',
        subtitle: 'Active conversation and workspace tools',
        icon: <MessageSquare size={14} />,
        keywords: ['home', 'messages', 'prompt', 'chat'],
      },
      {
        view: 'telemetry',
        title: 'Dashboard & Telemetry',
        subtitle: 'RAM, token spend, KV cache, heatmap & agent roster',
        icon: <LayoutGrid size={14} />,
        keywords: ['analytics', 'metrics', 'usage', 'stats', 'roster'],
      },
      {
        view: 'graph',
        title: 'Knowledge Graph',
        subtitle: 'Obsidian-style unified graph of skills, memories, concepts, brain & code',
        icon: <Share2 size={14} />,
        keywords: [
          'knowledge',
          'graph',
          'obsidian',
          'nodes',
          'connections',
          'skills',
          'communities',
          'god nodes',
          'megamemory',
          'graphify',
        ],
      },
      {
        view: 'memory',
        title: 'Memory, Skills & Vault',
        subtitle: 'Prompt snapshots, skills catalog, Zenko Shield & workflows',
        icon: <Sparkles size={14} />,
        keywords: ['skills', 'shield', 'audit', 'eval', 'vault', 'snapshots'],
      },
      {
        view: 'automation',
        title: 'Cron, Heartbeats & Goal Loops',
        subtitle: 'Scheduled tasks, zero-token scripts & autonomous goals',
        icon: <Zap size={14} />,
        keywords: ['cron', 'schedule', 'heartbeat', 'goals', 'hub', 'automation'],
      },
      {
        view: 'gateways',
        title: 'Telegram & Gateways',
        subtitle: '24/7 messaging bridge and paired peers',
        icon: <MessageSquare size={14} />,
        keywords: ['telegram', 'bot', 'channels', 'peers'],
      },
      {
        view: 'appearance',
        title: 'Appearance Studio',
        subtitle: 'Customize themes, icons, chat UI, layout & components',
        icon: <Palette size={14} />,
        keywords: ['customize', 'theme', 'studio', 'colors', 'fonts', 'uistacks'],
      },
      {
        view: 'setup',
        title: 'Settings Studio',
        subtitle: 'Providers, streaming, policy, ZMode, MCP, LSP & ZBrowser',
        icon: <Settings size={14} />,
        keywords: ['config', 'preferences', 'setup', 'providers', 'streaming'],
      },
    ]
    for (const v of viewDefs) {
      items.push({
        id: `view:${v.view}`,
        scope: 'views',
        title: v.title,
        subtitle: v.subtitle,
        badge: 'View',
        icon: v.icon,
        keywords: v.keywords,
        onSelect: () => {
          onSelectView(v.view)
          onClose()
        },
      })
    }

    // 3. Projects
    for (const p of projects) {
      const count = sessions.filter((s) => !s.parent_session_id && !s.archived && s.project_id === p.id).length
      items.push({
        id: `project:${p.id}`,
        scope: 'projects',
        title: p.name,
        subtitle: p.description || `${count} chat${count === 1 ? '' : 's'} · click to start a chat here`,
        badge: `${count} chats`,
        icon: <ProjectIconGlyph icon={p.icon} size={14} />,
        keywords: ['folder', 'category', 'project', p.icon],
        onSelect: () => {
          const first = sessions.find((s) => !s.parent_session_id && !s.archived && s.project_id === p.id)
          if (first) onSelectChat(first.id)
          else onNewChatInProject(p.id)
          onClose()
        },
      })
    }

    // 4. Chats
    for (const s of sessions) {
      if (s.parent_session_id) continue
      const proj = s.project_id ? projectById.get(s.project_id) : undefined
      const snippet = ftsHits[s.id]
      const flags = [
        proj ? proj.name : null,
        s.pinned ? 'Pinned' : null,
        s.locked ? 'Locked' : null,
        s.archived ? 'Archived' : null,
      ].filter(Boolean)
      items.push({
        id: `chat:${s.id}`,
        scope: 'chats',
        title: s.title,
        subtitle: snippet || (flags.length > 0 ? flags.join(' · ') : undefined),
        badge: s.archived ? 'Archived' : proj ? proj.name : undefined,
        icon: s.pinned ? (
          <Pin size={13.5} className="text-[var(--accent)]" />
        ) : s.archived ? (
          <Archive size={13.5} />
        ) : s.locked ? (
          <Lock size={13.5} />
        ) : (
          <MessageSquare size={13.5} />
        ),
        keywords: [proj?.name || '', s.channel, s.pinned ? 'pinned' : '', s.archived ? 'archived' : ''],
        onSelect: () => {
          onSelectChat(s.id)
          onClose()
        },
      })
    }

    // 5. Settings Pages (100% schema-driven from Rust)
    for (const grp of settingsSchema) {
      for (const page of grp.pages) {
        items.push({
          id: `settings:${page.id}`,
          scope: 'settings',
          title: page.label,
          subtitle: page.subtitle,
          badge: grp.label,
          icon: <Settings size={13.5} />,
          keywords: [...page.keywords, grp.label, 'settings'],
          onSelect: () => {
            onOpenSettingsPage(page.id)
            onClose()
          },
        })
      }
    }

    // 6. Appearance Studio Categories & Sub-components (100% schema-driven from Rust)
    for (const cat of studioSchema) {
      for (const sub of cat.sub_components) {
        const controlLabels = sub.controls.map((c) => c.label)
        const optionLabels = sub.controls.flatMap((c) => c.options.map((o) => o.label))
        items.push({
          id: `studio:${cat.id}:${sub.id}`,
          scope: 'studio',
          title: sub.label,
          subtitle: `${cat.label}${sub.group ? ` / ${sub.group}` : ''} — ${sub.description}`,
          badge: cat.label,
          icon: <Sliders size={13.5} />,
          keywords: [cat.label, sub.group || '', ...controlLabels, ...optionLabels],
          onSelect: () => {
            onOpenStudioTarget(cat.id, sub.id)
            onClose()
          },
        })
      }
    }

    return items
  }, [
    sessions,
    projects,
    projectById,
    ftsHits,
    settingsSchema,
    studioSchema,
    isDarkMode,
    streamingEnabled,
    isTemporaryChat,
    onSelectChat,
    onNewChat,
    onNewChatInProject,
    onToggleTemporaryChat,
    onSelectView,
    onOpenSettingsPage,
    onOpenStudioTarget,
    onToggleMode,
    onToggleStreaming,
    onToggleMonitor,
    onClose,
  ])

  const rankedResults = useMemo(() => {
    const trimmed = query.trim()
    const scoped = scope === 'all' ? allItems : allItems.filter((item) => item.scope === scope)

    if (!trimmed) {
      // Curated zero-query overview: quick actions + recent chats + projects + primary views
      const recentChats = scoped.filter((i) => i.scope === 'chats').slice(0, 6)
      const projItems = scoped.filter((i) => i.scope === 'projects').slice(0, 4)
      const actions = scoped.filter((i) => i.scope === 'actions').slice(0, 4)
      const views = scoped.filter((i) => i.scope === 'views')
      const combined =
        scope === 'all' ? [...recentChats, ...projItems, ...actions, ...views] : scoped.slice(0, 24)
      return combined.map((item) => ({ item, indices: [] as number[], score: 0 }))
    }

    const scored: Array<{ item: SearchResultItem; indices: number[]; score: number }> = []
    for (const item of scoped) {
      const extras = [item.subtitle || '', item.badge || '', ...(item.keywords || [])].filter(Boolean)
      const hit = fuzzyMatch(trimmed, item.title, extras)
      const isFtsChatHit =
        item.scope === 'chats' && Boolean(ftsHits[item.id.replace('chat:', '')])
      if (hit) {
        scored.push({
          item,
          indices: hit.indices,
          score: hit.score + (isFtsChatHit ? 14 : 0),
        })
      } else if (isFtsChatHit) {
        scored.push({ item, indices: [], score: 12 })
      }
    }
    scored.sort((a, b) => b.score - a.score)
    return scored.slice(0, 32)
  }, [allItems, query, scope, ftsHits])

  useEffect(() => {
    setActiveIndex(0)
  }, [query, scope])

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-search-idx="${activeIndex}"]`)
    el?.scrollIntoView({ block: 'nearest' })
  }, [activeIndex])

  useEffect(() => {
    if (!open) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        onClose()
      } else if (e.key === 'ArrowDown') {
        e.preventDefault()
        setActiveIndex((idx) => (rankedResults.length > 0 ? (idx + 1) % rankedResults.length : 0))
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        setActiveIndex((idx) =>
          rankedResults.length > 0
            ? (idx - 1 + rankedResults.length) % rankedResults.length
            : 0,
        )
      } else if (e.key === 'Enter' && rankedResults[activeIndex]) {
        e.preventDefault()
        rankedResults[activeIndex].item.onSelect()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, rankedResults, activeIndex, onClose])

  return (
    <AnimatePresence>
      {open && (
        <div
          data-global-quick-search=""
          data-palette-style={paletteStyle}
          className="fixed inset-0 z-50 flex items-start justify-center bg-[color-mix(in_srgb,var(--bg)_68%,transparent)] px-4 pt-[11vh] backdrop-blur-xs"
          onClick={(e) => e.target === e.currentTarget && onClose()}
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label="Global Quick Search"
            initial={
              paletteStyle === 'easeui_palette'
                ? { opacity: 0, y: -6 }
                : { opacity: 0, scale: 0.96, y: -10 }
            }
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={
              paletteStyle === 'easeui_palette'
                ? { opacity: 0, y: -4 }
                : { opacity: 0, scale: 0.96, y: -8 }
            }
            transition={paletteStyle === 'easeui_palette' ? { duration: 0.14 } : SPRING_PANEL}
            className={cn(
              'flex w-full max-w-[600px] flex-col overflow-hidden border border-[var(--border)] bg-[var(--surface)] shadow-[0_24px_64px_rgba(0,0,0,0.58)]',
              paletteStyle === 'easeui_palette'
                ? 'rounded-[var(--radius)] border-[var(--border-strong)] bg-[var(--card)]'
                : 'rounded-[18px]',
              className,
            )}
          >
            {/* Search Input Bar */}
            <div className="flex items-center gap-2.5 border-b border-[var(--border)] px-4 py-3">
              <Search size={16} className="shrink-0 text-[var(--accent)]" />
              <input
                ref={inputRef}
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Fuzzy search chats, projects, settings, customization, actions..."
                aria-label="Global quick search"
                className="min-w-0 flex-1 bg-transparent text-[14px] text-[var(--fg)] placeholder:text-[var(--muted)]/80 outline-none"
              />
              {query && (
                <button
                  type="button"
                  aria-label="Clear search"
                  onClick={() => setQuery('')}
                  className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]"
                >
                  <X size={13} />
                </button>
              )}
              <kbd className="hidden rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--muted)] sm:inline">
                ESC
              </kbd>
            </div>

            {/* Scope Filter Pills */}
            <div className="flex items-center gap-1 overflow-x-auto border-b border-[var(--border)]/70 px-3 py-2">
              {SCOPE_TABS.map((tab) => {
                const active = scope === tab.id
                return (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => setScope(tab.id)}
                    className={cn(
                      'shrink-0 cursor-pointer rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors',
                      active
                        ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] text-[var(--fg)]'
                        : 'border-transparent text-[var(--muted)] hover:bg-[var(--card)]/70 hover:text-[var(--fg)]',
                    )}
                  >
                    {tab.label}
                  </button>
                )
              })}
            </div>

            {/* Results List */}
            <CompactScrollArea autoHeight viewportClassName="max-h-[54vh] p-2 pr-3">
              <div ref={listRef} className="flex flex-col gap-0.5">
                {rankedResults.length === 0 ? (
                  <div className="px-4 py-10 text-center text-[13px] text-[var(--muted)]">
                    No matches for &ldquo;{query}&rdquo;
                  </div>
                ) : (
                  rankedResults.map(({ item, indices }, idx) => {
                    const selected = idx === activeIndex
                    return (
                      <button
                        key={item.id}
                        type="button"
                        data-search-idx={idx}
                        onMouseEnter={() => setActiveIndex(idx)}
                        onClick={item.onSelect}
                        className={cn(
                          'flex w-full cursor-pointer items-center gap-3 rounded-[10px] px-3 py-2 text-left transition-colors',
                          selected
                            ? 'bg-[var(--card)] text-[var(--fg)]'
                            : 'text-[var(--fg)]/85 hover:bg-[var(--card)]/65',
                        )}
                      >
                        <span
                          className={cn(
                            'flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border',
                            selected
                              ? 'border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_12%,var(--bg))] text-[var(--accent)]'
                              : 'border-[var(--border)] bg-[var(--bg)]/80 text-[var(--muted)]',
                          )}
                        >
                          {item.icon}
                        </span>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-[13px] font-medium">
                              <HighlightMatch text={item.title} indices={indices} />
                            </span>
                            <span className="shrink-0 rounded border border-[var(--border)]/80 bg-[var(--bg)] px-1.5 py-px font-mono text-[9.5px] text-[var(--muted)]">
                              {item.badge || SCOPE_LABEL[item.scope]}
                            </span>
                          </div>
                          {item.subtitle && (
                            <p className="mt-0.5 truncate text-[11.5px] text-[var(--muted)]">
                              {item.subtitle}
                            </p>
                          )}
                        </div>
                        {selected && (
                          <CornerDownLeft size={12.5} className="shrink-0 text-[var(--accent)]" />
                        )}
                      </button>
                    )
                  })
                )}
              </div>
            </CompactScrollArea>

            {/* Footer Hints */}
            <div className="flex items-center justify-between border-t border-[var(--border)]/70 bg-[var(--bg)]/50 px-4 py-2 font-mono text-[10.5px] text-[var(--muted)]">
              <div className="flex items-center gap-3">
                <span>↑↓ navigate</span>
                <span>↵ open</span>
                <span>esc close</span>
              </div>
              <span>{rankedResults.length} results</span>
            </div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  )
}
