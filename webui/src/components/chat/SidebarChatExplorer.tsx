import { useEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { AnimatePresence, motion } from 'motion/react'
import {
  BookOpen,
  Bookmark,
  Briefcase,
  Check,
  ChevronRight,
  Code,
  Copy,
  Database,
  FlaskConical,
  Folder,
  FolderOpen,
  FolderPlus,
  Globe,
  Layers,
  MoreHorizontal,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Rocket,
  Search,
  Sparkles,
  Terminal,
  Trash2,
  X,
  type LucideIcon,
} from 'lucide-react'
import { api } from '@/lib/api'
import { fuzzyMatch, splitFuzzySegments } from '@/lib/fuzzy'
import { cancelSessionPrefetch, scheduleSessionPrefetch } from '@/lib/local-cache'
import { useFenwickVirtualList } from '@/lib/fenwick-virtualizer'
import type { ChatProject, ComponentSlots, Session, StudioOption } from '@/lib/types'
import { cn } from '@/lib/utils'
import { ZenkoTooltip } from '@/components/ui/Tooltip'

export const PROJECT_ICON_MAP: Record<string, LucideIcon> = {
  folder: Folder,
  code: Code,
  rocket: Rocket,
  briefcase: Briefcase,
  flask: FlaskConical,
  book: BookOpen,
  globe: Globe,
  terminal: Terminal,
  sparkles: Sparkles,
  database: Database,
  layers: Layers,
  bookmark: Bookmark,
}

const DEFAULT_PROJECT_ICONS: StudioOption[] = [
  { value: 'folder', label: 'Folder', hint: '' },
  { value: 'code', label: 'Code', hint: '' },
  { value: 'rocket', label: 'Launch', hint: '' },
  { value: 'briefcase', label: 'Work', hint: '' },
  { value: 'flask', label: 'Research', hint: '' },
  { value: 'book', label: 'Docs', hint: '' },
  { value: 'globe', label: 'Web', hint: '' },
  { value: 'terminal', label: 'Ops', hint: '' },
  { value: 'sparkles', label: 'Ideas', hint: '' },
  { value: 'database', label: 'Data', hint: '' },
  { value: 'layers', label: 'Design', hint: '' },
  { value: 'bookmark', label: 'Saved', hint: '' },
]

export function ProjectIconGlyph({
  icon,
  open = false,
  size = 13.5,
  className,
}: {
  icon?: string | null
  open?: boolean
  size?: number
  className?: string
}) {
  const key = (icon || 'folder').trim()
  if (key === 'folder' && open) {
    return <FolderOpen size={size} className={className} />
  }
  const Glyph = PROJECT_ICON_MAP[key] || Folder
  return <Glyph size={size} className={className} />
}

export interface ChatActionHandlers {
  onSelectChat: (id: string) => void
  onNewChatInProject?: (projectId: string) => void
  onPinChat?: (id: string, pinned: boolean) => void
  onRenameChat?: (id: string, title: string) => void
  onCopySessionId?: (id: string) => void
  onMoveChatToProject?: (id: string, projectId: string | null) => void
  onDeleteChat?: (id: string) => void
  onCreateProject?: (name: string, icon: string) => Promise<ChatProject | null> | void
  onUpdateProject?: (id: string, patch: { name?: string; icon?: string }) => void
  onDeleteProject?: (id: string) => void
}

async function copySessionIdToClipboard(sessionId: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(sessionId)
      return true
    } catch {
      // Fall through to legacy selection copy for non-secure HTTP origins.
    }
  }
  if (typeof document === 'undefined') return false
  try {
    const el = document.createElement('textarea')
    el.value = sessionId
    el.setAttribute('readonly', '')
    el.style.position = 'fixed'
    el.style.opacity = '0'
    el.style.pointerEvents = 'none'
    document.body.appendChild(el)
    el.select()
    const ok = document.execCommand('copy')
    document.body.removeChild(el)
    return ok
  } catch {
    return false
  }
}

interface SearchHitPayload {
  session_id: string
  session_title: string
  snippet: string
}

const ACTIVE_ITEM_STYLE: Record<ComponentSlots['left_menubar']['session_item_style'], string> = {
  soft_fill: 'bg-[var(--card)] text-[var(--fg)] font-medium',
  left_accent_bar:
    'border-l-2 border-[var(--accent)] rounded-l-none bg-[var(--card)]/70 text-[var(--fg)] font-medium',
  bordered_card: 'border border-[var(--border)] bg-[var(--card)] text-[var(--fg)] font-medium',
  minimal_text: 'text-[var(--fg)] font-semibold',
}

function HighlightedTitle({ text, indices }: { text: string; indices: readonly number[] }) {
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

interface OpenChatMenuState {
  session: Session
  x: number
  y: number
  showProjectsSub: boolean
}

interface OpenProjectMenuState {
  project: ChatProject
  x: number
  y: number
}

export function SidebarChatExplorer({
  sessions,
  projects,
  projectIcons = [],
  activeSessionId,
  activeViewIsChat,
  sessionItemStyle,
  sessionItemChrome,
  showSearch = true,
  showProjects = true,
  showTimestamps = false,
  inlinePreview = false,
  focusSearchNonce = 0,
  expandProjectRequest = null,
  startCreateProjectNonce = 0,
  childCounts,
  handlers,
}: {
  sessions: readonly Session[]
  projects: readonly ChatProject[]
  projectIcons?: readonly StudioOption[]
  activeSessionId: string | null
  activeViewIsChat: boolean
  sessionItemStyle: ComponentSlots['left_menubar']['session_item_style']
  sessionItemChrome?: string
  showSearch?: boolean
  showProjects?: boolean
  showTimestamps?: boolean
  inlinePreview?: boolean
  focusSearchNonce?: number
  expandProjectRequest?: { id: string; nonce: number } | null
  startCreateProjectNonce?: number
  childCounts: Readonly<Record<string, number>>
  handlers: ChatActionHandlers
}) {
  const iconOptions = projectIcons.length > 0 ? projectIcons : DEFAULT_PROJECT_ICONS
  const activeItemClass = ACTIVE_ITEM_STYLE[sessionItemStyle] || ACTIVE_ITEM_STYLE.soft_fill

  const [query, setQuery] = useState('')
  const [contentSnippets, setContentSnippets] = useState<Record<string, string>>({})
  const [expandedProjects, setExpandedProjects] = useState<Record<string, boolean>>({})
  const searchInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (!focusSearchNonce || inlinePreview) return
    const timer = window.setTimeout(() => {
      searchInputRef.current?.focus()
      searchInputRef.current?.select()
    }, 90)
    return () => window.clearTimeout(timer)
  }, [focusSearchNonce, inlinePreview])

  useEffect(() => {
    if (!expandProjectRequest || inlinePreview) return
    setExpandedProjects((prev) => ({ ...prev, [expandProjectRequest.id]: true }))
  }, [expandProjectRequest, inlinePreview])

  useEffect(() => {
    if (!startCreateProjectNonce || inlinePreview) return
    setCreatingForChatId(null)
    setCreatingProject(true)
  }, [startCreateProjectNonce, inlinePreview])

  // Inline create / edit project state
  const [creatingProject, setCreatingProject] = useState(false)
  const [creatingForChatId, setCreatingForChatId] = useState<string | null>(null)
  const [draftProjectName, setDraftProjectName] = useState('')
  const [draftProjectIcon, setDraftProjectIcon] = useState('folder')
  const [editingProjectId, setEditingProjectId] = useState<string | null>(null)
  const [editProjectName, setEditProjectName] = useState('')
  const [editProjectIcon, setEditProjectIcon] = useState('folder')

  // Inline rename chat state
  const [renamingChatId, setRenamingChatId] = useState<string | null>(null)
  const [renameDraft, setRenameDraft] = useState('')

  // Floating context menus (portaled so they never clip inside scrollbars)
  const [chatMenu, setChatMenu] = useState<OpenChatMenuState | null>(null)
  const [projectMenu, setProjectMenu] = useState<OpenProjectMenuState | null>(null)
  const menuRef = useRef<HTMLDivElement>(null)
  const chatsListRef = useRef<HTMLDivElement>(null)
  const projectMenuRef = useRef<HTMLDivElement>(null)

  // Live backend FTS message search when typing 2+ chars
  useEffect(() => {
    const trimmed = query.trim()
    if (inlinePreview || trimmed.length < 2) {
      setContentSnippets({})
      return
    }
    let cancelled = false
    const timer = window.setTimeout(async () => {
      try {
        const res = await api<{ hits?: SearchHitPayload[] }>(
          `/api/sessions/search?q=${encodeURIComponent(trimmed)}&limit=18`,
        )
        if (cancelled) return
        const map: Record<string, string> = {}
        for (const h of res.hits || []) {
          if (h.session_id && !map[h.session_id]) {
            map[h.session_id] = h.snippet
          }
        }
        setContentSnippets(map)
      } catch {
        if (!cancelled) setContentSnippets({})
      }
    }, 220)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [query, inlinePreview])

  // Close floating menus on outside click, scroll, or keyboard shortcut
  useEffect(() => {
    if (!chatMenu && !projectMenu) return
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node
      if (menuRef.current?.contains(target) || projectMenuRef.current?.contains(target)) return
      setChatMenu(null)
      setProjectMenu(null)
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setChatMenu(null)
        setProjectMenu(null)
        return
      }
      if (!chatMenu || e.metaKey || e.ctrlKey || e.altKey) return
      const key = e.key.toLowerCase()
      const s = chatMenu.session
      if (key === 'p') {
        e.preventDefault()
        handlers.onPinChat?.(s.id, !s.pinned)
        setChatMenu(null)
      } else if (key === 'r') {
        e.preventDefault()
        setRenamingChatId(s.id)
        setRenameDraft(s.title)
        setChatMenu(null)
      } else if (key === 'i') {
        e.preventDefault()
        void copySessionIdToClipboard(s.id).then(() => {
          handlers.onCopySessionId?.(s.id)
        })
        setChatMenu(null)
      }
    }
    window.addEventListener('mousedown', onPointerDown)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('mousedown', onPointerDown)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [chatMenu, projectMenu, handlers])

  const projectById = useMemo(() => {
    const map = new Map<string, ChatProject>()
    for (const p of projects) map.set(p.id, p)
    return map
  }, [projects])

  const trimmedQuery = query.trim()

  // Filter + rank chats with fuzzy matcher + FTS snippet hits
  const filteredEntries = useMemo(() => {
    const list: Array<{ session: Session; indices: number[]; snippet?: string }> = []

    for (const s of sessions) {
      const projName = s.project_id ? projectById.get(s.project_id)?.name || '' : ''
      if (trimmedQuery) {
        const hit = fuzzyMatch(trimmedQuery, s.title, projName ? [projName] : [])
        const snippet = contentSnippets[s.id]
        if (!hit && !snippet) continue
        list.push({ session: s, indices: hit?.indices ?? [], snippet })
      } else {
        list.push({ session: s, indices: [] as number[] })
      }
    }
    return list
  }, [sessions, projectById, trimmedQuery, contentSnippets])

  // Group chats into project folders vs general Chats list (pinned first)
  const { byProject, generalChats } = useMemo(() => {
    const grouped = new Map<string, Array<{ session: Session; indices: number[]; snippet?: string }>>()
    const general: Array<{ session: Session; indices: number[]; snippet?: string }> = []

    for (const item of filteredEntries) {
      const pid = item.session.project_id
      if (showProjects && pid && projectById.has(pid)) {
        const arr = grouped.get(pid) || []
        arr.push(item)
        grouped.set(pid, arr)
      } else {
        general.push(item)
      }
    }

    const sortEntries = (
      arr: Array<{ session: Session; indices: number[]; snippet?: string }>,
    ) =>
      arr.sort((a, b) => {
        const pinDiff = Number(Boolean(b.session.pinned)) - Number(Boolean(a.session.pinned))
        if (pinDiff !== 0) return pinDiff
        return b.session.updated_at.localeCompare(a.session.updated_at)
      })

    sortEntries(general)
    for (const list of grouped.values()) sortEntries(list)
    return { byProject: grouped, generalChats: general }
  }, [filteredEntries, projectById, showProjects])

  const virtualChats = useFenwickVirtualList(chatsListRef, generalChats.length, {
    estimatePx: 34,
    overscan: 10,
    threshold: 36,
  })
  const visibleGeneralChats = virtualChats.enabled
    ? generalChats.slice(virtualChats.startIndex, virtualChats.endIndex)
    : generalChats

  const openChatActionMenu = (e: React.MouseEvent<HTMLButtonElement>, session: Session) => {
    e.stopPropagation()
    const rect = e.currentTarget.getBoundingClientRect()
    const menuHeight = 236
    const spaceBelow = window.innerHeight - rect.bottom
    const y = spaceBelow < menuHeight ? Math.max(12, rect.top - menuHeight + 28) : rect.bottom + 6
    const x = Math.min(window.innerWidth - 230, Math.max(12, rect.left - 12))
    setProjectMenu(null)
    setChatMenu((cur) =>
      cur?.session.id === session.id ? null : { session, x, y, showProjectsSub: false },
    )
  }

  const openProjectActionMenu = (e: React.MouseEvent<HTMLButtonElement>, project: ChatProject) => {
    e.stopPropagation()
    const rect = e.currentTarget.getBoundingClientRect()
    const y = Math.min(window.innerHeight - 160, rect.bottom + 4)
    const x = Math.min(window.innerWidth - 210, Math.max(12, rect.left - 12))
    setChatMenu(null)
    setProjectMenu((cur) => (cur?.project.id === project.id ? null : { project, x, y }))
  }

  const commitRenameChat = (id: string) => {
    const clean = renameDraft.trim()
    setRenamingChatId(null)
    if (clean) handlers.onRenameChat?.(id, clean)
  }

  const submitCreateProject = async () => {
    const clean = draftProjectName.trim()
    if (!clean) return
    const created = await handlers.onCreateProject?.(clean, draftProjectIcon)
    setDraftProjectName('')
    setDraftProjectIcon('folder')
    setCreatingProject(false)
    if (created && typeof created === 'object' && 'id' in created) {
      setExpandedProjects((prev) => ({ ...prev, [created.id]: true }))
      if (creatingForChatId) {
        handlers.onMoveChatToProject?.(creatingForChatId, created.id)
      }
    }
    setCreatingForChatId(null)
  }

  const submitEditProject = (id: string) => {
    const clean = editProjectName.trim()
    setEditingProjectId(null)
    if (clean) {
      handlers.onUpdateProject?.(id, { name: clean, icon: editProjectIcon })
    }
  }

  const renderChatRow = (
    entry: { session: Session; indices: number[]; snippet?: string },
    indented = false,
  ) => {
    const { session: s, indices, snippet } = entry
    const isActive = activeViewIsChat && s.id === activeSessionId
    const isMenuOpen = chatMenu?.session.id === s.id
    const isRenaming = renamingChatId === s.id
    const subCount = Math.max(s.subagent_count ?? 0, childCounts[s.id] || 0)

    return (
      <div
        key={s.id}
        data-chat-row={s.id}
        onClick={() => !isRenaming && handlers.onSelectChat(s.id)}
        onMouseEnter={() => {
          if (!inlinePreview && !isActive) scheduleSessionPrefetch(s.id)
        }}
        onMouseLeave={cancelSessionPrefetch}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (isRenaming) return
          if (e.key === 'Enter') handlers.onSelectChat(s.id)
        }}
        className={cn(
          'zenko-sidebar-row group relative flex cursor-pointer flex-col rounded-[var(--radius-sm)] transition-colors',
          indented ? 'px-2.5 py-1.5' : 'px-2.5 py-1.5',
          isActive
            ? activeItemClass
            : 'text-[var(--muted)] hover:bg-[var(--card)]/60 hover:text-[var(--fg)]',
          sessionItemChrome,
        )}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          {s.pinned && (
            <Pin
              size={11}
              aria-label="Pinned chat"
              className="shrink-0 text-[var(--accent)]"
            />
          )}

          {isRenaming ? (
            <input
              autoFocus
              value={renameDraft}
              onClick={(e) => e.stopPropagation()}
              onChange={(e) => setRenameDraft(e.target.value)}
              onBlur={() => commitRenameChat(s.id)}
              onKeyDown={(e) => {
                e.stopPropagation()
                if (e.key === 'Enter') commitRenameChat(s.id)
                if (e.key === 'Escape') setRenamingChatId(null)
              }}
              aria-label="Rename chat"
              className="min-w-0 flex-1 rounded border border-[var(--accent)]/60 bg-[var(--bg)] px-1.5 py-0.5 text-[12.5px] text-[var(--fg)] outline-none"
            />
          ) : (
            <span className="min-w-0 flex-1 truncate text-[13px] leading-snug">
              <HighlightedTitle text={s.title} indices={indices} />
            </span>
          )}

          {!isRenaming && subCount > 0 && (
            <ZenkoTooltip label={`${subCount} delegated subagent(s)`} side="right">
              <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-px font-mono text-[9.5px] text-[var(--muted)] group-hover:hidden">
                {subCount}
              </span>
            </ZenkoTooltip>
          )}

          {!isRenaming && s.channel === 'telegram' && (
            <span className="shrink-0 font-mono text-[9.5px] text-[var(--muted)] group-hover:hidden">
              TG
            </span>
          )}

          {!isRenaming && showTimestamps && s.updated_at && (
            <span className="shrink-0 font-mono text-[9.5px] tabular-nums text-[var(--muted)]/75 group-hover:hidden">
              {(() => {
                const ms = Date.now() - Date.parse(s.updated_at)
                if (!Number.isFinite(ms) || ms < 60_000) return 'now'
                if (ms < 3_600_000) return `${Math.floor(ms / 60_000)}m`
                if (ms < 86_400_000) return `${Math.floor(ms / 3_600_000)}h`
                return `${Math.floor(ms / 86_400_000)}d`
              })()}
            </span>
          )}

          {!inlinePreview && !isRenaming && (
            <div
              className={cn(
                'flex shrink-0 items-center gap-0.5 transition-opacity',
                isMenuOpen
                  ? 'opacity-100'
                  : 'opacity-0 focus-within:opacity-100 group-hover:opacity-100',
              )}
            >
              <ZenkoTooltip label={s.pinned ? 'Unpin' : 'Pin'} shortcut="P" side="top">
                <button
                  type="button"
                  aria-label={s.pinned ? `Unpin ${s.title}` : `Pin ${s.title}`}
                  onClick={(e) => {
                    e.stopPropagation()
                    handlers.onPinChat?.(s.id, !s.pinned)
                  }}
                  className={cn(
                    'flex h-5 w-5 cursor-pointer items-center justify-center rounded transition-colors hover:bg-[var(--bg)]/80',
                    s.pinned ? 'text-[var(--accent)]' : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  {s.pinned ? <PinOff size={11.5} /> : <Pin size={11.5} />}
                </button>
              </ZenkoTooltip>
              <button
                type="button"
                aria-label={`Chat options for ${s.title}`}
                aria-haspopup="menu"
                aria-expanded={isMenuOpen}
                onClick={(e) => openChatActionMenu(e, s)}
                className={cn(
                  'flex h-5 w-5 cursor-pointer items-center justify-center rounded transition-colors hover:bg-[var(--bg)]/80',
                  isMenuOpen
                    ? 'bg-[var(--bg)]/90 text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <MoreHorizontal size={13} />
              </button>
            </div>
          )}
        </div>

        {snippet && (
          <span className="mt-0.5 line-clamp-1 font-mono text-[10.5px] text-[var(--muted)]/85">
            {snippet}
          </span>
        )}
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-3">
      {/* Minimal Inline Chat Search */}
      {showSearch && (
        <div className="relative">
          <Search
            size={13}
            className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--muted)]"
          />
          <input
            ref={searchInputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search chats..."
            aria-label="Search chats"
            className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--bg)]/70 pl-8 pr-7 text-[12.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/75 outline-none transition-colors focus:border-[var(--accent)]/60"
          />
          {query && (
            <button
              type="button"
              aria-label="Clear chat search"
              onClick={() => setQuery('')}
              className="absolute right-2 top-1/2 flex h-4 w-4 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)]"
            >
              <X size={11.5} />
            </button>
          )}
        </div>
      )}

      {/* Projects (Collapsible Folders) */}
      {showProjects && (
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between px-1.5">
            <span className="font-mono text-[10px] font-medium uppercase tracking-[0.09em] text-[var(--muted)]/85">
              Projects
            </span>
            {!inlinePreview && (
              <ZenkoTooltip label="New project folder" side="right">
                <button
                  type="button"
                  aria-label="New project"
                  onClick={() => {
                    setCreatingForChatId(null)
                    setCreatingProject((v) => !v)
                  }}
                  className="flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                >
                  <FolderPlus size={12.5} />
                </button>
              </ZenkoTooltip>
            )}
          </div>

          {projects.length === 0 ? (
            !inlinePreview && (
              <button
                type="button"
                onClick={() => {
                  setCreatingForChatId(null)
                  setCreatingProject(true)
                }}
                className="flex cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-[12px] text-[var(--muted)]/80 transition-colors hover:bg-[var(--card)]/55 hover:text-[var(--fg)]"
              >
                <FolderPlus size={13} />
                <span>New project</span>
              </button>
            )
          ) : (
            <div className="flex flex-col gap-0.5">
              {projects.map((proj) => {
                const items = byProject.get(proj.id) || []
                const isExpanded = Boolean(trimmedQuery ? items.length > 0 : expandedProjects[proj.id])

                if (trimmedQuery && items.length === 0 && !fuzzyMatch(trimmedQuery, proj.name)) {
                  return null
                }

                return (
                  <div key={proj.id} data-project-folder={proj.id} className="flex flex-col">
                    <div
                      role="button"
                      tabIndex={0}
                      onClick={() =>
                        setExpandedProjects((prev) => ({ ...prev, [proj.id]: !isExpanded }))
                      }
                      onKeyDown={(e) =>
                        e.key === 'Enter' &&
                        setExpandedProjects((prev) => ({ ...prev, [proj.id]: !isExpanded }))
                      }
                      className="group flex cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-[13px] text-[var(--fg)]/88 transition-colors hover:bg-[var(--card)]/55"
                    >
                      <ChevronRight
                        size={12}
                        className={cn(
                          'shrink-0 text-[var(--muted)] transition-transform duration-150',
                          isExpanded && 'rotate-90',
                        )}
                      />
                      <ProjectIconGlyph
                        icon={proj.icon}
                        open={isExpanded}
                        size={13.5}
                        className="shrink-0 text-[var(--muted)] group-hover:text-[var(--accent)]"
                      />
                      <span className="min-w-0 flex-1 truncate font-medium">{proj.name}</span>
                      {items.length > 0 && (
                        <span className="shrink-0 font-mono text-[10px] text-[var(--muted)] group-hover:hidden">
                            {items.length}
                          </span>
                        )}
                        {!inlinePreview && (
                          <div className="hidden shrink-0 items-center gap-0.5 group-hover:flex">
                            <ZenkoTooltip label="New chat in project" side="right">
                              <button
                                type="button"
                                aria-label={`New chat in ${proj.name}`}
                                onClick={(e) => {
                                  e.stopPropagation()
                                  setExpandedProjects((prev) => ({ ...prev, [proj.id]: true }))
                                  handlers.onNewChatInProject?.(proj.id)
                                }}
                                className="flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:bg-[var(--bg)]/80 hover:text-[var(--fg)]"
                              >
                                <Plus size={12} />
                              </button>
                            </ZenkoTooltip>
                            <ZenkoTooltip label="Project options" side="right">
                              <button
                                type="button"
                                aria-label={`Project options for ${proj.name}`}
                                onClick={(e) => openProjectActionMenu(e, proj)}
                                className="flex h-5 w-5 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:bg-[var(--bg)]/80 hover:text-[var(--fg)]"
                              >
                                <MoreHorizontal size={12.5} />
                              </button>
                            </ZenkoTooltip>
                          </div>
                        )}
                      </div>

                    {isExpanded && (
                      <div className="ml-3.5 mt-0.5 flex flex-col gap-0.5 border-l border-[var(--border)]/75 pl-2">
                        {items.length === 0 ? (
                          <span className="px-2 py-1 font-mono text-[10.5px] text-[var(--muted)]/75">
                            No chats yet
                          </span>
                        ) : (
                          items.map((item) => renderChatRow(item, true))
                        )}
                      </div>
                    )}
                  </div>
                )
              })}
            </div>
          )}
        </div>
      )}

      {/* Active Chats List */}
      <div className="flex flex-col gap-1">
        <div className="flex items-center justify-between px-1.5">
          <span className="font-mono text-[10px] font-medium uppercase tracking-[0.09em] text-[var(--muted)]/85">
            Chats
          </span>
          <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]/75">
            {generalChats.length}
          </span>
        </div>

        {generalChats.length === 0 ? (
          <span className="px-2.5 py-2 text-[12px] text-[var(--muted)]/80">
            {trimmedQuery ? 'No matching chats' : 'No chats yet'}
          </span>
        ) : (
          <div
            ref={chatsListRef}
            className="flex flex-col gap-0.5"
            style={
              virtualChats.enabled
                ? {
                    paddingTop: `${virtualChats.paddingTop}px`,
                    paddingBottom: `${virtualChats.paddingBottom}px`,
                  }
                : undefined
            }
          >
            {visibleGeneralChats.map((entry) => renderChatRow(entry))}
          </div>
        )}
      </div>

      {/* Per-Chat Floating Menu (Pin, Rename, Copy Session ID, Move to project, Delete) */}
      {chatMenu &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            data-chat-action-menu=""
            style={{ top: chatMenu.y, left: chatMenu.x }}
            className="fixed z-50 w-[216px] rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[13px] text-[var(--fg)] shadow-[0_18px_46px_rgba(0,0,0,0.52)]"
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handlers.onPinChat?.(chatMenu.session.id, !chatMenu.session.pinned)
                setChatMenu(null)
              }}
              className="flex w-full cursor-pointer items-center justify-between rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-[var(--card)]"
            >
              <span className="inline-flex items-center gap-2.5">
                {chatMenu.session.pinned ? (
                  <PinOff size={14} className="text-[var(--muted)]" />
                ) : (
                  <Pin size={14} className="text-[var(--muted)]" />
                )}
                <span>{chatMenu.session.pinned ? 'Unpin' : 'Pin'}</span>
              </span>
              <span className="font-mono text-[11px] text-[var(--muted)]">P</span>
            </button>

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setRenamingChatId(chatMenu.session.id)
                setRenameDraft(chatMenu.session.title)
                setChatMenu(null)
              }}
              className="flex w-full cursor-pointer items-center justify-between rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-[var(--card)]"
            >
              <span className="inline-flex items-center gap-2.5">
                <Pencil size={14} className="text-[var(--muted)]" />
                <span>Rename</span>
              </span>
              <span className="font-mono text-[11px] text-[var(--muted)]">R</span>
            </button>

            <button
              type="button"
              role="menuitem"
              data-action="copy-session-id"
              onClick={() => {
                const sid = chatMenu.session.id
                setChatMenu(null)
                void copySessionIdToClipboard(sid).then(() => {
                  handlers.onCopySessionId?.(sid)
                })
              }}
              className="flex w-full cursor-pointer items-center justify-between rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-[var(--card)]"
            >
              <span className="inline-flex items-center gap-2.5">
                <Copy size={14} className="text-[var(--muted)]" />
                <span>Copy Session ID</span>
              </span>
              <span className="font-mono text-[11px] text-[var(--muted)]">I</span>
            </button>

            <div className="relative">
              <button
                type="button"
                role="menuitem"
                onClick={() =>
                  setChatMenu((cur) =>
                    cur ? { ...cur, showProjectsSub: !cur.showProjectsSub } : null,
                  )
                }
                className="flex w-full cursor-pointer items-center justify-between rounded-[9px] px-2.5 py-2 text-left transition-colors hover:bg-[var(--card)]"
              >
                <span className="inline-flex items-center gap-2.5">
                  <Folder size={14} className="text-[var(--muted)]" />
                  <span>Move to project</span>
                </span>
                <ChevronRight
                  size={13}
                  className={cn(
                    'text-[var(--muted)] transition-transform',
                    chatMenu.showProjectsSub && 'rotate-90',
                  )}
                />
              </button>

              {chatMenu.showProjectsSub && (
                <div className="my-1 ml-2 flex flex-col gap-0.5 border-l border-[var(--border)] pl-2">
                  {projects.map((p) => {
                    const assigned = chatMenu.session.project_id === p.id
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => {
                          handlers.onMoveChatToProject?.(chatMenu.session.id, p.id)
                          setExpandedProjects((prev) => ({ ...prev, [p.id]: true }))
                          setChatMenu(null)
                        }}
                        className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[8px] px-2 py-1.5 text-left text-[12px] text-[var(--fg)] transition-colors hover:bg-[var(--card)]"
                      >
                        <span className="inline-flex min-w-0 items-center gap-2">
                          <ProjectIconGlyph icon={p.icon} size={12.5} className="shrink-0 text-[var(--muted)]" />
                          <span className="truncate">{p.name}</span>
                        </span>
                        {assigned && <Check size={12} className="shrink-0 text-[var(--accent)]" />}
                      </button>
                    )
                  })}
                  {chatMenu.session.project_id && (
                    <button
                      type="button"
                      onClick={() => {
                        handlers.onMoveChatToProject?.(chatMenu.session.id, null)
                        setChatMenu(null)
                      }}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2 py-1.5 text-left text-[12px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                    >
                      <X size={12} />
                      <span>Remove from project</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      const sid = chatMenu.session.id
                      setChatMenu(null)
                      setCreatingForChatId(sid)
                      setCreatingProject(true)
                    }}
                    className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2 py-1.5 text-left text-[12px] text-[var(--accent)] transition-colors hover:bg-[var(--card)]"
                  >
                    <FolderPlus size={12} />
                    <span>New project...</span>
                  </button>
                </div>
              )}
            </div>

            <div className="my-1 h-px bg-[var(--border)]/75" />

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handlers.onDeleteChat?.(chatMenu.session.id)
                setChatMenu(null)
              }}
              className="flex w-full cursor-pointer items-center gap-2.5 rounded-[9px] px-2.5 py-2 text-left text-[var(--destructive)] transition-colors hover:bg-[color-mix(in_srgb,var(--destructive)_10%,transparent)]"
            >
              <Trash2 size={14} />
              <span>Delete</span>
            </button>
          </div>,
          document.body,
        )}

      {/* Portaled Project Folder Menu */}
      {projectMenu &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={projectMenuRef}
            role="menu"
            style={{ top: projectMenu.y, left: projectMenu.x }}
            className="fixed z-50 w-[184px] rounded-[12px] border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[12.5px] text-[var(--fg)] shadow-[0_14px_38px_rgba(0,0,0,0.48)]"
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handlers.onNewChatInProject?.(projectMenu.project.id)
                setExpandedProjects((prev) => ({ ...prev, [projectMenu.project.id]: true }))
                setProjectMenu(null)
              }}
              className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]"
            >
              <Plus size={13} className="text-[var(--muted)]" />
              <span>New chat here</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setEditingProjectId(projectMenu.project.id)
                setEditProjectName(projectMenu.project.name)
                setEditProjectIcon(projectMenu.project.icon || 'folder')
                setProjectMenu(null)
              }}
              className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]"
            >
              <Pencil size={13} className="text-[var(--muted)]" />
              <span>Edit project</span>
            </button>
            <div className="my-1 h-px bg-[var(--border)]/75" />
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                handlers.onDeleteProject?.(projectMenu.project.id)
                setProjectMenu(null)
              }}
              className="flex w-full cursor-pointer items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[var(--destructive)] transition-colors hover:bg-[color-mix(in_srgb,var(--destructive)_10%,transparent)]"
            >
              <Trash2 size={13} />
              <span>Delete project</span>
            </button>
          </div>,
          document.body,
        )}

      {/* Portaled Floating Create / Edit Project Dialog with Blurred Backdrop */}
      {!inlinePreview &&
        typeof document !== 'undefined' &&
        createPortal(
          <AnimatePresence>
            {(creatingProject || editingProjectId !== null) && (() => {
              const isEdit = editingProjectId !== null
              const activeName = isEdit ? editProjectName : draftProjectName
              const activeIcon = isEdit ? editProjectIcon : draftProjectIcon
              const closeDialog = () => {
                if (isEdit) {
                  setEditingProjectId(null)
                } else {
                  setCreatingProject(false)
                  setCreatingForChatId(null)
                }
              }
              const handleSubmit = () => {
                if (!activeName.trim()) return
                if (isEdit && editingProjectId) {
                  submitEditProject(editingProjectId)
                } else {
                  void submitCreateProject()
                }
              }
              return (
                <motion.div
                  key="project-modal-backdrop"
                  role="dialog"
                  aria-modal="true"
                  aria-label={isEdit ? 'Edit project' : 'Create new project'}
                  data-slot="project-floating-dialog"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.16, ease: 'easeOut' }}
                  onClick={closeDialog}
                  className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-md"
                >
                  <motion.div
                    initial={{ opacity: 0, scale: 0.95, y: 8 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.96, y: 6 }}
                    transition={{ type: 'spring', stiffness: 420, damping: 32 }}
                    onClick={(e) => e.stopPropagation()}
                    className="w-full max-w-[420px] overflow-hidden rounded-[16px] border border-[var(--border)] bg-[var(--card)] shadow-[0_24px_64px_rgba(0,0,0,0.58)]"
                  >
                    {/* Header */}
                    <div className="flex items-center justify-between gap-3 border-b border-[var(--border)]/75 px-5 py-4">
                      <div className="flex min-w-0 items-center gap-2.5">
                        <span className="flex size-8 shrink-0 items-center justify-center rounded-[10px] border border-[color-mix(in_srgb,var(--accent)_35%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_12%,var(--surface))] text-[var(--accent)]">
                          <ProjectIconGlyph icon={activeIcon} size={15} />
                        </span>
                        <div className="min-w-0">
                          <h3 className="truncate text-[14px] font-semibold text-[var(--fg)]">
                            {isEdit ? 'Edit Project' : 'New Project'}
                          </h3>
                          <p className="truncate text-[11.5px] text-[var(--muted)]">
                            {isEdit
                              ? 'Update folder name and workspace icon'
                              : 'Group related sessions under a dedicated folder'}
                          </p>
                        </div>
                      </div>
                      <button
                        type="button"
                        aria-label="Close dialog"
                        onClick={closeDialog}
                        className="flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                      >
                        <X size={15} />
                      </button>
                    </div>

                    {/* Body */}
                    <div className="flex flex-col gap-4 px-5 py-4">
                      <div className="flex flex-col gap-1.5">
                        <label
                          htmlFor="zenko-project-name-input"
                          className="font-mono text-[10.5px] font-medium uppercase tracking-wider text-[var(--muted)]"
                        >
                          Project Name
                        </label>
                        <input
                          id="zenko-project-name-input"
                          autoFocus
                          value={activeName}
                          onChange={(e) =>
                            isEdit
                              ? setEditProjectName(e.target.value)
                              : setDraftProjectName(e.target.value)
                          }
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') handleSubmit()
                            if (e.key === 'Escape') closeDialog()
                          }}
                          placeholder="e.g. Core Engine, Research, Design System…"
                          aria-label="Project name"
                          className="w-full rounded-[10px] border border-[var(--border)] bg-[var(--surface)] px-3 py-2 text-[13px] text-[var(--fg)] placeholder:text-[var(--muted)]/65 outline-none transition-colors focus:border-[var(--accent)]"
                        />
                      </div>

                      <div className="flex flex-col gap-2">
                        <span className="font-mono text-[10.5px] font-medium uppercase tracking-wider text-[var(--muted)]">
                          Folder Icon
                        </span>
                        <div className="grid grid-cols-4 gap-1.5">
                          {iconOptions.map((opt) => {
                            const selected = activeIcon === opt.value
                            return (
                              <ZenkoTooltip key={opt.value} label={opt.label} side="top">
                                <button
                                  type="button"
                                  aria-label={`Project icon ${opt.label}`}
                                  onClick={() =>
                                    isEdit
                                      ? setEditProjectIcon(opt.value)
                                      : setDraftProjectIcon(opt.value)
                                  }
                                  className={cn(
                                    'flex cursor-pointer items-center gap-2 rounded-[9px] border px-2.5 py-2 text-[11.5px] transition-all',
                                    selected
                                      ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--surface))] font-medium text-[var(--accent)]'
                                      : 'border-[var(--border)]/65 bg-[var(--surface)]/70 text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
                                  )}
                                >
                                  <ProjectIconGlyph icon={opt.value} size={13.5} className="shrink-0" />
                                  <span className="truncate">{opt.label}</span>
                                </button>
                              </ZenkoTooltip>
                            )
                          })}
                        </div>
                      </div>
                    </div>

                    {/* Footer */}
                    <div className="flex items-center justify-between gap-3 border-t border-[var(--border)]/75 bg-[var(--surface)]/55 px-5 py-3">
                      <span className="inline-flex min-w-0 items-center gap-1.5 text-[11.5px] text-[var(--muted)]">
                        <ProjectIconGlyph icon={activeIcon} size={12.5} className="shrink-0 text-[var(--accent)]" />
                        <span className="truncate font-mono text-[11px] text-[var(--fg)]/80">
                          {activeName.trim() || 'Untitled project'}
                        </span>
                      </span>
                      <div className="flex shrink-0 items-center gap-2">
                        <button
                          type="button"
                          onClick={closeDialog}
                          className="cursor-pointer rounded-[8px] border border-[var(--border)] bg-transparent px-3 py-1.5 text-[12px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
                        >
                          Cancel
                        </button>
                        <button
                          type="button"
                          disabled={!activeName.trim()}
                          onClick={handleSubmit}
                          className="z-btn z-btn-primary z-btn-sm"
                        >
                          {isEdit ? 'Save Changes' : 'Create Project'}
                        </button>
                      </div>
                    </div>
                  </motion.div>
                </motion.div>
              )
            })()}
          </AnimatePresence>,
          document.body,
        )}
    </div>
  )
}
