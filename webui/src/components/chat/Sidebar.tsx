import { memo, useEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { FolderKanban, FolderPlus, MessageSquare, Search } from 'lucide-react'
import { motion } from 'motion/react'
import { SPRING_PRESS } from '@/lib/ease'
import type {
  ActiveView,
  ChatProject,
  ComponentSlots,
  Session,
  StudioOption,
  UiCustomization,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { resolveComponentChrome } from '@/lib/chrome'
import { ZenkoFoxLogo } from '@/components/beui/ZenkoFoxLogo'
import { ZenkoIcon } from '@/components/beui/ZenkoIcon'
import {
  DesktopSidebarControlsBar,
  shouldShowSidebarWindowControls,
} from '@/components/desktop/DesktopTitlebar'
import { SidebarNav, type SidebarSection } from '@/components/motion-brew/sidebar-nav'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ResponsiveSidebar } from '@/components/ui/responsive-sidebar'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import {
  ProjectIconGlyph,
  SidebarChatExplorer,
  type ChatActionHandlers,
} from './SidebarChatExplorer'

const FRAME_WIDTH: Record<ComponentSlots['left_menubar']['frame_style'], number> = {
  flush_border: 258,
  floating_card: 258,
  compact_rail: 224,
  motion_brew_nav: 268,
  responsive_sidebar: 258,
}

const FRAME_CLASS: Record<ComponentSlots['left_menubar']['frame_style'], string> = {
  flush_border: 'h-full border-r border-[var(--border)] bg-[var(--surface)]',
  floating_card:
    'm-2.5 h-[calc(100%-20px)] rounded-2xl border border-[var(--border)] bg-[var(--surface)] shadow-[0_12px_36px_rgba(0,0,0,0.32)]',
  compact_rail: 'h-full border-r border-[var(--border)] bg-[var(--surface)]',
  motion_brew_nav: 'h-full p-2 bg-transparent',
  responsive_sidebar: 'h-full bg-transparent',
}

const SIDEBAR_BORDER_OVERRIDE: Record<
  NonNullable<ComponentSlots['left_menubar']['sidebar_border_style']>,
  string
> = {
  inherit: '',
  hairline: '!border-[var(--border)]',
  crisp: '!border-[var(--border-strong)]',
  none: '!border-transparent',
}

const SIDEBAR_BG_OVERRIDE: Record<
  NonNullable<ComponentSlots['left_menubar']['sidebar_bg_style']>,
  string
> = {
  inherit: '',
  surface: '!bg-[var(--surface)]',
  canvas: '!bg-[var(--bg)]',
  card: '!bg-[var(--card)]',
  glass: '!bg-[color-mix(in_srgb,var(--surface)_74%,transparent)] backdrop-blur-md',
}

const COLLAPSED_STYLE_OVERRIDE: Record<
  NonNullable<ComponentSlots['left_menubar']['collapsed_rail_style']>,
  string
> = {
  floating_pill:
    'm-2 h-[calc(100%-16px)] rounded-[20px] border border-[var(--border)] bg-[var(--surface)]/96 shadow-[0_12px_32px_rgba(0,0,0,0.34)]',
  flush_rail:
    'm-0 h-full rounded-none border-r border-[var(--border)] bg-[var(--surface)] shadow-none',
  minimal_toggle:
    'm-2 h-auto rounded-2xl border border-[var(--border)] bg-[var(--surface)]/92 shadow-[0_8px_24px_rgba(0,0,0,0.26)]',
}

const NEW_CHAT_CLASS: Record<ComponentSlots['left_menubar']['new_session_style'], string> = {
  vermilion_soft: 'z-btn z-btn-vermilion-soft w-full justify-start px-3.5 py-2.5 text-[13.5px]',
  solid_primary: 'z-btn z-btn-primary w-full justify-start px-3.5 py-2.5 text-[13.5px]',
  outline_minimal:
    'z-btn z-btn-secondary w-full justify-start bg-transparent px-3.5 py-2.5 text-[13.5px]',
  pill_soft:
    'z-btn z-btn-vermilion-soft w-full justify-start rounded-full! px-4 py-2.5 text-[13.5px]',
}

const COLLAPSED_RAIL_FRAME: Record<ComponentSlots['left_menubar']['frame_style'], string> = {
  flush_border:
    'm-2 h-[calc(100%-16px)] rounded-[20px] border border-[var(--border)] bg-[var(--surface)]/96 shadow-[0_12px_32px_rgba(0,0,0,0.34)]',
  floating_card:
    'm-2.5 h-[calc(100%-20px)] rounded-[22px] border border-[var(--border)] bg-[var(--surface)]/96 shadow-[0_14px_38px_rgba(0,0,0,0.4)]',
  compact_rail:
    'm-2 h-[calc(100%-16px)] rounded-[18px] border border-[var(--border)] bg-[var(--surface)]/94 shadow-[0_10px_28px_rgba(0,0,0,0.3)]',
  motion_brew_nav:
    'm-2 h-[calc(100%-16px)] rounded-[20px] border border-[var(--border)] bg-[var(--surface)]/96 shadow-[0_12px_36px_rgba(0,0,0,0.36)]',
  responsive_sidebar:
    'm-2 h-[calc(100%-16px)] rounded-[20px] border border-[var(--border)] bg-[var(--surface)]/82 backdrop-blur-xl shadow-[0_12px_34px_rgba(0,0,0,0.32)]',
}

/**
 * Reusable collapsed-rail quick navigation icons (Search, Projects popover, Chats)
 * rendered inside CollapsedSidebarRail, SidebarNav (when folded), and ResponsiveSidebar (when collapsed).
 */
function CollapsedRailNavItems({
  chatCount,
  projects,
  projectChatCounts,
  activeView,
  showSearch = true,
  showProjects = true,
  inlinePreview = false,
  onExpandToSearch,
  onExpandToProject,
  onExpandToNewProject,
  onExpandToChats,
}: {
  chatCount: number
  projects: readonly ChatProject[]
  projectChatCounts: Readonly<Record<string, number>>
  activeView: ActiveView
  showSearch?: boolean
  showProjects?: boolean
  inlinePreview?: boolean
  onExpandToSearch: () => void
  onExpandToProject: (projectId: string) => void
  onExpandToNewProject: () => void
  onExpandToChats: () => void
}) {
  const [projectsAnchor, setProjectsAnchor] = useState<{ x: number; y: number } | null>(null)
  const popoverRef = useRef<HTMLDivElement>(null)
  const triggerRef = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (!projectsAnchor) return
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node
      if (popoverRef.current?.contains(target) || triggerRef.current?.contains(target)) return
      setProjectsAnchor(null)
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setProjectsAnchor(null)
    }
    window.addEventListener('mousedown', onPointerDown)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('mousedown', onPointerDown)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [projectsAnchor])

  return (
    <div className="flex flex-col items-center gap-1.5" data-collapsed-rail-actions="">
      <div aria-hidden="true" className="my-1.5 h-px w-5 bg-[var(--border)]/85" />

      {showSearch && (
        <ZenkoTooltip label="Search chats" side="right" disabled={inlinePreview}>
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={() => {
              setProjectsAnchor(null)
              onExpandToSearch()
            }}
            aria-label="Search chats"
            data-collapsed-rail-search=""
            className="flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            <Search size={16.5} strokeWidth={1.85} />
          </motion.button>
        </ZenkoTooltip>
      )}

      {showProjects && (
        <ZenkoTooltip
          label={projects.length > 0 ? `Projects (${projects.length})` : 'Projects · create folder'}
          side="right"
          disabled={inlinePreview || Boolean(projectsAnchor)}
        >
          <motion.button
            ref={triggerRef}
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={(e) => {
              if (inlinePreview) return
              if (projectsAnchor) {
                setProjectsAnchor(null)
                return
              }
              const rect = e.currentTarget.getBoundingClientRect()
              setProjectsAnchor({
                x: rect.right + 10,
                y: Math.min(window.innerHeight - 240, Math.max(12, rect.top - 4)),
              })
            }}
            aria-label={`Projects (${projects.length})`}
            aria-expanded={Boolean(projectsAnchor)}
            data-collapsed-rail-projects=""
            className={cn(
              'relative flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] transition-colors',
              projectsAnchor
                ? 'bg-[var(--card)] text-[var(--accent)] shadow-[inset_0_0_0_1px_var(--border)]'
                : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
            )}
          >
            <FolderKanban size={16.5} strokeWidth={1.85} />
          </motion.button>
        </ZenkoTooltip>
      )}

      <ZenkoTooltip
        label={chatCount > 0 ? `Chats (${chatCount}) · click to expand` : 'Chats · click to expand'}
        side="right"
        disabled={inlinePreview}
      >
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={() => {
            setProjectsAnchor(null)
            onExpandToChats()
          }}
          aria-label={`Open chats (${chatCount})`}
          data-collapsed-rail-chats=""
          className={cn(
            'relative flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] transition-colors',
            activeView === 'chat'
              ? 'bg-[var(--card)] text-[var(--accent)] shadow-[inset_0_0_0_1px_var(--border)]'
              : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
          )}
        >
          <MessageSquare size={16.5} strokeWidth={1.85} />
        </motion.button>
      </ZenkoTooltip>

      {projectsAnchor &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={popoverRef}
            role="menu"
            data-collapsed-projects-popover=""
            style={{ top: projectsAnchor.y, left: projectsAnchor.x }}
            className="fixed z-50 w-[224px] rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 text-[12.5px] text-[var(--fg)] shadow-[0_18px_46px_rgba(0,0,0,0.52)]"
          >
            <div className="flex items-center justify-between px-2.5 py-1.5">
              <span className="font-mono text-[10px] font-medium uppercase tracking-[0.09em] text-[var(--muted)]">
                Projects
              </span>
              <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">
                {projects.length}
              </span>
            </div>

            {projects.length === 0 ? (
              <div className="px-2.5 py-2 text-[12px] text-[var(--muted)]">
                Group related chats into project folders.
              </div>
            ) : (
              <div className="flex max-h-[210px] flex-col gap-0.5 overflow-y-auto">
                {projects.map((p) => {
                  const count = projectChatCounts[p.id] || 0
                  return (
                    <button
                      key={p.id}
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        setProjectsAnchor(null)
                        onExpandToProject(p.id)
                      }}
                      className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[9px] px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]"
                    >
                      <span className="inline-flex min-w-0 items-center gap-2">
                        <ProjectIconGlyph
                          icon={p.icon}
                          size={13}
                          className="shrink-0 text-[var(--muted)]"
                        />
                        <span className="truncate font-medium">{p.name}</span>
                      </span>
                      <span className="shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)]">
                        {count}
                      </span>
                    </button>
                  )
                })}
              </div>
            )}

            <div className="my-1 h-px bg-[var(--border)]/75" />

            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setProjectsAnchor(null)
                onExpandToNewProject()
              }}
              className="flex w-full cursor-pointer items-center gap-2 rounded-[9px] px-2.5 py-1.5 text-left font-medium text-[var(--accent)] transition-colors hover:bg-[var(--card)]"
            >
              <FolderPlus size={13} />
              <span>New project</span>
            </button>
          </div>,
          document.body,
        )}
    </div>
  )
}

/**
 * Collapsed vertical icon rail rendered across ALL left menubar frame styles
 * whenever the sidebar is hidden/collapsed.
 */
function CollapsedSidebarRail({
  frameStyle,
  chatCount,
  projects,
  projectChatCounts,
  activeView,
  ui,
  onToggle,
  onNewChat,
  onExpandToSearch,
  onExpandToProject,
  onExpandToNewProject,
  onOpenSettings,
  onClearActiveChat,
  inlinePreview = false,
}: {
  frameStyle: ComponentSlots['left_menubar']['frame_style']
  chatCount: number
  projects: readonly ChatProject[]
  projectChatCounts: Readonly<Record<string, number>>
  activeView: ActiveView
  ui: UiCustomization
  onToggle: () => void
  onNewChat: () => void
  onExpandToSearch: () => void
  onExpandToProject: (projectId: string) => void
  onExpandToNewProject: () => void
  onOpenSettings: () => void
  onClearActiveChat: () => void
  inlinePreview?: boolean
}) {
  const slot = ui.components.left_menubar
  const collapsedStyle = slot.collapsed_rail_style || 'floating_pill'
  const railFrame =
    collapsedStyle === 'floating_pill'
      ? COLLAPSED_RAIL_FRAME[frameStyle] || COLLAPSED_RAIL_FRAME.motion_brew_nav
      : COLLAPSED_STYLE_OVERRIDE[collapsedStyle]
  const borderOverride = SIDEBAR_BORDER_OVERRIDE[slot.sidebar_border_style || 'inherit']
  const bgOverride = SIDEBAR_BG_OVERRIDE[slot.sidebar_bg_style || 'inherit']
  const collapsedRailChrome = resolveComponentChrome(
    ui.components.chat_page,
    'sidebar_collapsed_rail',
  )
  const newChatChrome = resolveComponentChrome(ui.components.chat_page, 'new_session_btn')

  if (collapsedStyle === 'minimal_toggle') {
    const showControls = shouldShowSidebarWindowControls(ui, inlinePreview)
    return (
      <div
        data-slot="sidebar-collapsed-rail"
        data-collapsed-style="minimal_toggle"
        className={cn(
          'flex items-center gap-1.5',
          inlinePreview
            ? 'relative'
            : 'fixed left-3.5 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30',
        )}
      >
        {showControls && (
          <div className="flex h-9 items-center rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 px-1.5 shadow-[0_8px_24px_rgba(0,0,0,0.28)]">
            <DesktopSidebarControlsBar
              ui={ui}
              collapsed
              inlinePreview={inlinePreview}
              className="w-auto px-0 py-0"
            />
          </div>
        )}
        <ZenkoTooltip label="Expand Zenko sidebar" side="right" disabled={inlinePreview}>
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={onToggle}
            aria-label="Expand Zenko sidebar"
            className={cn(
              'group flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 shadow-[0_8px_24px_rgba(0,0,0,0.28)] transition-colors hover:bg-[var(--card)]',
              borderOverride,
              bgOverride,
              collapsedRailChrome,
            )}
          >
            <span className="group-hover:hidden">
              <ZenkoFoxLogo size={19} variant="fox" />
            </span>
            <span className="hidden text-[var(--fg)] group-hover:inline-flex">
              <ZenkoIcon slot="panelLeftOpen" icons={ui.icons} size={15.5} />
            </span>
          </motion.button>
        </ZenkoTooltip>
        <ZenkoTooltip label="New Chat" side="right" disabled={inlinePreview}>
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={onNewChat}
            aria-label="New Chat"
            className={cn(
              'flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface)]/95 text-[var(--accent)] shadow-[0_8px_24px_rgba(0,0,0,0.28)] transition-colors hover:border-[var(--accent)]/55 hover:bg-[var(--card)]',
              newChatChrome,
            )}
          >
            <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
          </motion.button>
        </ZenkoTooltip>
      </div>
    )
  }

  return (
    <aside
      key="collapsed-rail"
      data-slot="sidebar-collapsed-rail"
      data-collapsed-style={collapsedStyle}
      aria-label="Collapsed navigation rail"
      className={cn(
        'zenko-desktop-panel flex w-[58px] shrink-0 flex-col items-center overflow-hidden py-3',
        inlinePreview && 'h-[360px]',
        railFrame,
        borderOverride,
        bgOverride,
        collapsedRailChrome,
      )}
    >
      <DesktopSidebarControlsBar ui={ui} collapsed inlinePreview={inlinePreview} />

      <ZenkoTooltip label="Expand sidebar" side="right">
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onToggle}
          aria-label="Expand sidebar"
          className="group mb-3 flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl transition-colors hover:bg-[var(--card)]"
        >
          <span className="group-hover:hidden">
            <ZenkoFoxLogo size={22} variant="fox" />
          </span>
          <span className="hidden text-[var(--fg)] group-hover:inline-flex">
            <ZenkoIcon slot="panelLeftOpen" icons={ui.icons} size={16} />
          </span>
        </motion.button>
      </ZenkoTooltip>

      <ZenkoTooltip label="New Chat" side="right" disabled={inlinePreview}>
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onNewChat}
          aria-label="New Chat"
          className={cn(
            'flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] border border-[var(--border)] bg-[var(--card)]/75 text-[var(--accent)] transition-colors hover:border-[var(--accent)]/55 hover:bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))]',
            newChatChrome,
          )}
        >
          <ZenkoIcon slot="edit" icons={ui.icons} size={15.5} />
        </motion.button>
      </ZenkoTooltip>

      <CollapsedRailNavItems
        chatCount={chatCount}
        projects={projects}
        projectChatCounts={projectChatCounts}
        activeView={activeView}
        showSearch={slot.show_search !== false}
        showProjects={slot.show_projects !== false}
        inlinePreview={inlinePreview}
        onExpandToSearch={onExpandToSearch}
        onExpandToProject={onExpandToProject}
        onExpandToNewProject={onExpandToNewProject}
        onExpandToChats={onToggle}
      />

      <div className="mt-auto flex w-full flex-col items-center gap-2 border-t border-[var(--border)]/80 pt-3">
        <ZenkoTooltip label="Settings" side="right">
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={onOpenSettings}
            aria-label="Settings"
            className={cn(
              'flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl transition-colors hover:bg-[var(--card)]',
              activeView === 'setup'
                ? 'text-[var(--accent)]'
                : 'text-[var(--muted)] hover:text-[var(--fg)]',
            )}
          >
            <ZenkoIcon slot="settings" icons={ui.icons} size={16} />
          </motion.button>
        </ZenkoTooltip>

        <ZenkoTooltip label="Clear Active Chat" side="right">
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={onClearActiveChat}
            aria-label="Clear Active Chat"
            className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/45 hover:text-[var(--fg)]"
          >
            <ZenkoIcon slot="trash" icons={ui.icons} size={14} />
          </motion.button>
        </ZenkoTooltip>
      </div>
    </aside>
  )
}

export const Sidebar = memo(function Sidebar({
  open,
  onToggle,
  sessions,
  projects = [],
  projectIcons = [],
  activeSessionId,
  activeView,
  ui,
  onSelectSession,
  onNewSession,
  onNewChatInProject,
  onClearActiveSession,
  onDeleteSession,
  onPinChat,
  onRenameChat,
  onCopySessionId,
  onMoveChatToProject,
  onCreateProject,
  onUpdateProject,
  onDeleteProject,
  onOpenSettings,
  inlinePreview = false,
}: {
  open: boolean
  onToggle: () => void
  sessions: Session[]
  projects?: ChatProject[]
  projectIcons?: StudioOption[]
  activeSessionId: string | null
  activeView: ActiveView
  ui: UiCustomization
  onSelectSession: (id: string) => void
  onNewSession: () => void
  onNewChatInProject?: (projectId: string) => void
  onClearActiveSession: () => void
  onDeleteSession: (id: string) => void
  onPinChat?: (id: string, pinned: boolean) => void
  onRenameChat?: (id: string, title: string) => void
  onCopySessionId?: (id: string) => void
  onMoveChatToProject?: (id: string, projectId: string | null) => void
  onCreateProject?: (name: string, icon: string) => Promise<ChatProject | null> | void
  onUpdateProject?: (id: string, patch: { name?: string; icon?: string }) => void
  onDeleteProject?: (id: string) => void
  onOpenSettings: () => void
  inlinePreview?: boolean
}) {
  const slot = ui.components.left_menubar
  const frameWidth = FRAME_WIDTH[slot.frame_style] || 258
  const sidebarFrameChrome = resolveComponentChrome(ui.components.chat_page, 'sidebar_frame')
  const frameClass = cn(
    FRAME_CLASS[slot.frame_style] || FRAME_CLASS.flush_border,
    SIDEBAR_BORDER_OVERRIDE[slot.sidebar_border_style || 'inherit'],
    SIDEBAR_BG_OVERRIDE[slot.sidebar_bg_style || 'inherit'],
    sidebarFrameChrome,
  )
  const newChatClass = cn(
    NEW_CHAT_CLASS[slot.new_session_style] || NEW_CHAT_CLASS.vermilion_soft,
    resolveComponentChrome(ui.components.chat_page, 'new_session_btn'),
  )

  const [focusSearchNonce, setFocusSearchNonce] = useState(0)
  const [expandProjectRequest, setExpandProjectRequest] = useState<{
    id: string
    nonce: number
  } | null>(null)
  const [startCreateProjectNonce, setStartCreateProjectNonce] = useState(0)

  const childCounts = useMemo(() => {
    const counts: Record<string, number> = {}
    for (const s of sessions) {
      if (s.parent_session_id) {
        counts[s.parent_session_id] = (counts[s.parent_session_id] || 0) + 1
      }
    }
    return counts
  }, [sessions])

  const rootSessions = useMemo(() => sessions.filter((s) => !s.parent_session_id), [sessions])

  const projectChatCounts = useMemo(() => {
    const counts: Record<string, number> = {}
    for (const s of rootSessions) {
      if (s.project_id) counts[s.project_id] = (counts[s.project_id] || 0) + 1
    }
    return counts
  }, [rootSessions])

  const chatHandlers = useMemo<ChatActionHandlers>(
    () => ({
      onSelectChat: onSelectSession,
      onNewChatInProject,
      onPinChat,
      onRenameChat,
      onCopySessionId,
      onMoveChatToProject,
      onDeleteChat: onDeleteSession,
      onCreateProject,
      onUpdateProject,
      onDeleteProject,
    }),
    [
      onSelectSession,
      onNewChatInProject,
      onPinChat,
      onRenameChat,
      onCopySessionId,
      onMoveChatToProject,
      onDeleteSession,
      onCreateProject,
      onUpdateProject,
      onDeleteProject,
    ],
  )

  const renderCollapsedItems = (expandFn: () => void) => (
    <CollapsedRailNavItems
      chatCount={rootSessions.length}
      projects={projects}
      projectChatCounts={projectChatCounts}
      activeView={activeView}
      showSearch={slot.show_search !== false}
      showProjects={slot.show_projects !== false}
      inlinePreview={inlinePreview}
      onExpandToSearch={() => {
        expandFn()
        setFocusSearchNonce((n) => n + 1)
      }}
      onExpandToProject={(projectId) => {
        expandFn()
        setExpandProjectRequest({ id: projectId, nonce: Date.now() })
      }}
      onExpandToNewProject={() => {
        expandFn()
        setStartCreateProjectNonce((n) => n + 1)
      }}
      onExpandToChats={expandFn}
    />
  )

  const explorerNode = (
    <SidebarChatExplorer
      sessions={rootSessions}
      projects={projects}
      projectIcons={projectIcons}
      activeSessionId={activeSessionId}
      activeViewIsChat={activeView === 'chat'}
      sessionItemStyle={slot.session_item_style}
      sessionItemChrome={resolveComponentChrome(ui.components.chat_page, 'session_items')}
      showSearch={slot.show_search !== false}
      showProjects={slot.show_projects !== false}
      showTimestamps={Boolean(slot.show_chat_timestamps)}
      inlinePreview={inlinePreview}
      focusSearchNonce={focusSearchNonce}
      expandProjectRequest={expandProjectRequest}
      startCreateProjectNonce={startCreateProjectNonce}
      childCounts={childCounts}
      handlers={chatHandlers}
    />
  )

  const motionBrewSections = useMemo<SidebarSection[]>(
    () => [
      {
        label: 'Conversations',
        items: [
          {
            id: '__chats_group__',
            label: 'Chats',
            icon: 'projects',
            badge: rootSessions.length > 0 ? rootSessions.length : undefined,
            children: rootSessions.map((s) => {
              const subCount = Math.max(s.subagent_count ?? 0, childCounts[s.id] || 0)
              return {
                id: s.id,
                label: s.title,
                badge: subCount > 0 ? subCount : undefined,
              }
            }),
          },
        ],
      },
    ],
    [rootSessions, childCounts],
  )

  if (inlinePreview && !open) {
    return (
      <CollapsedSidebarRail
        frameStyle={slot.frame_style}
        chatCount={rootSessions.length}
        projects={projects}
        projectChatCounts={projectChatCounts}
        activeView={activeView}
        ui={ui}
        inlinePreview={true}
        onToggle={onToggle}
        onNewChat={onNewSession}
        onExpandToSearch={() => {}}
        onExpandToProject={() => {}}
        onExpandToNewProject={() => {}}
        onOpenSettings={onOpenSettings}
        onClearActiveChat={onClearActiveSession}
      />
    )
  }

  if (slot.frame_style === 'responsive_sidebar') {
    const respItems = rootSessions.map((s) => {
      const subCount = Math.max(s.subagent_count ?? 0, childCounts[s.id] || 0)
      return {
        id: s.id,
        label: s.title,
        badge: subCount > 0 ? `${subCount} sub` : undefined,
        channel: s.channel,
      }
    })
    const respNode = (
      <ResponsiveSidebar
        brand={
          <>
            Zenko <span style={{ color: 'var(--accent)' }}>Agent</span>
          </>
        }
        logo={<ZenkoFoxLogo size={20} variant="fox" />}
        items={respItems}
        activeId={activeView === 'chat' ? activeSessionId : null}
        sessionItemStyle={slot.session_item_style}
      sessionItemChrome={resolveComponentChrome(ui.components.chat_page, 'session_items')}
        smoothScroll={ui.motion.smooth_scroll !== false}
        inlinePreview={inlinePreview}
        collapsed={inlinePreview ? undefined : !open}
        onCollapsedChange={
          inlinePreview
            ? undefined
            : (nextCollapsed) => {
                if (nextCollapsed === open) onToggle()
              }
        }
        topSlot={(c) => (
          <DesktopSidebarControlsBar ui={ui} collapsed={c} inlinePreview={inlinePreview} />
        )}
        onSelectItem={onSelectSession}
        onDeleteItem={!inlinePreview ? onDeleteSession : undefined}
        customBody={() => explorerNode}
        collapsedBody={(expand) => renderCollapsedItems(expand)}
        headerAction={(isCollapsed) =>
          isCollapsed ? (
            <ZenkoTooltip label="New Chat" side="right" disabled={inlinePreview}>
              <button
                type="button"
                aria-label="New Chat"
                onClick={onNewSession}
                className={cn(newChatClass, '!h-10 !w-10 !justify-center !p-0')}
                style={
                  slot.new_session_style === 'pill_soft'
                    ? undefined
                    : { borderRadius: 'var(--radius)' }
                }
              >
                <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              </button>
            </ZenkoTooltip>
          ) : (
            <button
              type="button"
              onClick={onNewSession}
              className={newChatClass}
              style={
                slot.new_session_style === 'pill_soft'
                  ? undefined
                  : { borderRadius: 'var(--radius)' }
              }
            >
              <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              <span>New Chat</span>
            </button>
          )
        }
        footer={(isCollapsed) =>
          isCollapsed ? (
            <div className="flex flex-col items-center gap-1.5">
              <ZenkoTooltip label="Settings" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Settings"
                  onClick={onOpenSettings}
                  className={cn(
                    'flex h-9 w-9 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] transition-colors hover:bg-[var(--card)]',
                    activeView === 'setup'
                      ? 'text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <ZenkoIcon slot="settings" icons={ui.icons} size={15} />
                </button>
              </ZenkoTooltip>
              <ZenkoTooltip label="Clear Active Chat" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Clear Active Chat"
                  onClick={onClearActiveSession}
                  className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--fg)]"
                >
                  <ZenkoIcon slot="trash" icons={ui.icons} size={13.5} />
                </button>
              </ZenkoTooltip>
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              <button
                type="button"
                onClick={onOpenSettings}
                className={cn(
                  'flex w-full cursor-pointer items-center gap-2.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-[13px] transition-colors hover:bg-[var(--card)]/60',
                  activeView === 'setup'
                    ? 'text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <ZenkoIcon slot="settings" icons={ui.icons} size={15} />
                <span>Settings</span>
              </button>
              <button
                type="button"
                onClick={onClearActiveSession}
                className="flex w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 px-3 py-2 text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--fg)]"
              >
                <ZenkoIcon slot="trash" icons={ui.icons} size={13.5} />
                <span>Clear Active Chat</span>
              </button>
            </div>
          )
        }
        className={cn(
          inlinePreview ? 'h-[390px] rounded-xl border' : 'h-full',
          SIDEBAR_BORDER_OVERRIDE[slot.sidebar_border_style || 'inherit'],
          SIDEBAR_BG_OVERRIDE[slot.sidebar_bg_style || 'inherit'],
          sidebarFrameChrome,
        )}
      />
    )
    if (inlinePreview) return respNode
    if ((slot.collapsed_rail_style || 'floating_pill') === 'minimal_toggle') {
      return (
        <>
          <div
            style={{ width: open ? frameWidth : 0, opacity: open ? 1 : 0 }}
            className={cn(
              'zenko-desktop-panel flex h-full shrink-0 overflow-hidden transition-[width,opacity] duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)]',
              !open && 'pointer-events-none',
            )}
          >
            {respNode}
          </div>
          {!open ? (
            <CollapsedSidebarRail
              frameStyle={slot.frame_style}
              chatCount={rootSessions.length}
              projects={projects}
              projectChatCounts={projectChatCounts}
              activeView={activeView}
              ui={ui}
              onToggle={onToggle}
              onNewChat={onNewSession}
              onExpandToSearch={() => {
                onToggle()
                setFocusSearchNonce((n) => n + 1)
              }}
              onExpandToProject={(projectId) => {
                onToggle()
                setExpandProjectRequest({ id: projectId, nonce: Date.now() })
              }}
              onExpandToNewProject={() => {
                onToggle()
                setStartCreateProjectNonce((n) => n + 1)
              }}
              onOpenSettings={onOpenSettings}
              onClearActiveChat={onClearActiveSession}
            />
          ) : null}
        </>
      )
    }
    return <div className="flex h-full shrink-0">{respNode}</div>
  }

  if (slot.frame_style === 'motion_brew_nav') {
    const navNode = (
      <SidebarNav
        brand="Zenko"
        logo={<ZenkoFoxLogo size={24} variant="fox" />}
        sections={motionBrewSections}
        value={activeSessionId || ''}
        defaultOpen={['__chats_group__']}
        mobile="sidebar"
        user={null}
        collapsed={inlinePreview ? undefined : !open}
        onCollapsedChange={
          inlinePreview
            ? undefined
            : (nextCollapsed) => {
                if (nextCollapsed === open) onToggle()
              }
        }
        topSlot={(c) => (
          <DesktopSidebarControlsBar ui={ui} collapsed={c} inlinePreview={inlinePreview} />
        )}
        sessionItemStyle={slot.session_item_style}
      sessionItemChrome={resolveComponentChrome(ui.components.chat_page, 'session_items')}
        smoothScroll={ui.motion.smooth_scroll !== false}
        onDeleteChild={!inlinePreview ? onDeleteSession : undefined}
        onNavigate={(id) => {
          onSelectSession(id)
        }}
        customBody={() => explorerNode}
        collapsedBody={(expand) => renderCollapsedItems(expand)}
        headerAction={(isCollapsed) =>
          isCollapsed ? (
            <ZenkoTooltip label="New Chat" side="right" disabled={inlinePreview}>
              <button
                type="button"
                aria-label="New Chat"
                onClick={onNewSession}
                className={cn(newChatClass, '!h-10 !w-10 !justify-center !p-0')}
                style={
                  slot.new_session_style === 'pill_soft'
                    ? undefined
                    : { borderRadius: 'var(--radius)' }
                }
              >
                <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              </button>
            </ZenkoTooltip>
          ) : (
            <button
              type="button"
              onClick={onNewSession}
              className={newChatClass}
              style={
                slot.new_session_style === 'pill_soft'
                  ? undefined
                  : { borderRadius: 'var(--radius)' }
              }
            >
              <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              <span>New Chat</span>
            </button>
          )
        }
        footer={(isCollapsed) =>
          isCollapsed ? (
            <div className="flex flex-col items-center gap-1.5">
              <ZenkoTooltip label="Settings" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Settings"
                  onClick={onOpenSettings}
                  className={cn(
                    'flex h-9 w-9 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] transition-colors hover:bg-[var(--card)]',
                    activeView === 'setup'
                      ? 'text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:text-[var(--fg)]',
                  )}
                >
                  <ZenkoIcon slot="settings" icons={ui.icons} size={15} />
                </button>
              </ZenkoTooltip>
              <ZenkoTooltip label="Clear Active Chat" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Clear Active Chat"
                  onClick={onClearActiveSession}
                  className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--fg)]"
                >
                  <ZenkoIcon slot="trash" icons={ui.icons} size={13.5} />
                </button>
              </ZenkoTooltip>
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              <button
                type="button"
                onClick={onOpenSettings}
                className={cn(
                  'flex w-full cursor-pointer items-center gap-2.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-[13px] transition-colors hover:bg-[var(--card)]/60',
                  activeView === 'setup'
                    ? 'text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <ZenkoIcon slot="settings" icons={ui.icons} size={15} />
                <span>Settings</span>
              </button>
              <button
                type="button"
                onClick={onClearActiveSession}
                className="flex w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 px-3 py-2 text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--fg)]"
              >
                <ZenkoIcon slot="trash" icons={ui.icons} size={13.5} />
                <span>Clear Active Chat</span>
              </button>
            </div>
          )
        }
        className={cn(
          inlinePreview ? 'h-[390px]' : 'h-full',
          SIDEBAR_BORDER_OVERRIDE[slot.sidebar_border_style || 'inherit'],
          SIDEBAR_BG_OVERRIDE[slot.sidebar_bg_style || 'inherit'],
          sidebarFrameChrome,
        )}
      />
    )
    if (inlinePreview) return navNode
    if ((slot.collapsed_rail_style || 'floating_pill') === 'minimal_toggle') {
      return (
        <>
          <div
            style={{ width: open ? frameWidth + 16 : 0, opacity: open ? 1 : 0 }}
            className={cn(
              'zenko-desktop-panel flex h-full shrink-0 overflow-hidden transition-[width,opacity] duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)]',
              !open && 'pointer-events-none',
            )}
          >
            <div className="flex h-full shrink-0 p-2">{navNode}</div>
          </div>
          {!open ? (
            <CollapsedSidebarRail
              frameStyle={slot.frame_style}
              chatCount={rootSessions.length}
              projects={projects}
              projectChatCounts={projectChatCounts}
              activeView={activeView}
              ui={ui}
              onToggle={onToggle}
              onNewChat={onNewSession}
              onExpandToSearch={() => {
                onToggle()
                setFocusSearchNonce((n) => n + 1)
              }}
              onExpandToProject={(projectId) => {
                onToggle()
                setExpandProjectRequest({ id: projectId, nonce: Date.now() })
              }}
              onExpandToNewProject={() => {
                onToggle()
                setStartCreateProjectNonce((n) => n + 1)
              }}
              onOpenSettings={onOpenSettings}
              onClearActiveChat={onClearActiveSession}
            />
          ) : null}
        </>
      )
    }
    return <div className="flex h-full shrink-0 p-2">{navNode}</div>
  }

  const innerContent = (
    <>
      <DesktopSidebarControlsBar
        ui={ui}
        inlinePreview={inlinePreview}
        className="px-4 pt-3 pb-0"
      />
      <div className="flex items-center justify-between px-4 pb-3 pt-3.5">
        <div className="flex items-center gap-2">
          <span
            className="text-[16px] font-bold tracking-[-0.025em] text-[var(--fg)]"
            style={{ fontFamily: 'var(--font-display)' }}
          >
            Zenko <span style={{ color: 'var(--accent)' }}>Agent</span>
          </span>
          <ZenkoFoxLogo size={20} variant="fox" />
        </div>
        {!inlinePreview && (
          <ZenkoTooltip label="Collapse sidebar" side="right">
            <button
              type="button"
              onClick={onToggle}
              aria-label="Collapse sidebar"
              className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              <ZenkoIcon slot="panelLeftClose" icons={ui.icons} size={14} />
            </button>
          </ZenkoTooltip>
        )}
      </div>

      <div className="px-3 pb-2.5">
        <button
          type="button"
          onClick={onNewSession}
          className={newChatClass}
          style={slot.new_session_style === 'pill_soft' ? undefined : { borderRadius: 'var(--radius)' }}
        >
          <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
          <span>New Chat</span>
        </button>
      </div>

      <CompactScrollArea className="flex-1" viewportClassName="px-2.5 py-1 pr-3.5">
        {explorerNode}
      </CompactScrollArea>

      <div className="mt-auto border-t border-[var(--border)] px-3 py-3">
        <button
          type="button"
          onClick={onOpenSettings}
          className={cn(
            'mb-2.5 flex w-full cursor-pointer items-center gap-2.5 rounded-[var(--radius-sm)] px-2 py-1.5 text-[13px] transition-colors',
            activeView === 'setup'
              ? 'text-[var(--fg)]'
              : 'text-[var(--muted)] hover:text-[var(--fg)]',
          )}
        >
          <ZenkoIcon slot="settings" icons={ui.icons} size={15} />
          <span>Settings</span>
        </button>

        <button
          type="button"
          onClick={onClearActiveSession}
          className="flex w-full cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--card)]/70 px-3 py-2 text-[12.5px] text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/40 hover:text-[var(--fg)]"
        >
          <ZenkoIcon slot="trash" icons={ui.icons} size={13.5} />
          <span>Clear Active Chat</span>
        </button>
      </div>
    </>
  )

  if (inlinePreview) {
    return (
      <div
        data-slot="sidebar-frame"
        data-frame-style={slot.frame_style}
        className={cn(
          'flex h-[420px] flex-col overflow-hidden',
          slot.frame_style === 'floating_card'
            ? 'rounded-2xl border border-[var(--border)] bg-[var(--surface)] shadow-xl'
            : 'rounded-xl border border-[var(--border)] bg-[var(--surface)]',
          SIDEBAR_BORDER_OVERRIDE[slot.sidebar_border_style || 'inherit'],
          SIDEBAR_BG_OVERRIDE[slot.sidebar_bg_style || 'inherit'],
          sidebarFrameChrome,
        )}
        style={{ width: frameWidth }}
      >
        {innerContent}
      </div>
    )
  }

  const collapsedStyle = slot.collapsed_rail_style || 'floating_pill'
  const isMinimalToggle = collapsedStyle === 'minimal_toggle'
  const collapsedWidth = collapsedStyle === 'flush_rail' ? 58 : 74
  const targetOuterWidth = open
    ? frameWidth + (slot.frame_style === 'floating_card' ? 20 : 0)
    : isMinimalToggle
      ? 0
      : collapsedWidth

  const collapsedRailNode = (
    <CollapsedSidebarRail
      frameStyle={slot.frame_style}
      chatCount={rootSessions.length}
      projects={projects}
      projectChatCounts={projectChatCounts}
      activeView={activeView}
      ui={ui}
      onToggle={onToggle}
      onNewChat={onNewSession}
      onExpandToSearch={() => {
        onToggle()
        setFocusSearchNonce((n) => n + 1)
      }}
      onExpandToProject={(projectId) => {
        onToggle()
        setExpandProjectRequest({ id: projectId, nonce: Date.now() })
      }}
      onExpandToNewProject={() => {
        onToggle()
        setStartCreateProjectNonce((n) => n + 1)
      }}
      onOpenSettings={onOpenSettings}
      onClearActiveChat={onClearActiveSession}
    />
  )

  return (
    <>
      <div
        style={{ width: targetOuterWidth }}
        className="zenko-desktop-panel relative flex h-full shrink-0 overflow-hidden transition-[width] duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)]"
      >
        <aside
          aria-hidden={!open}
          style={{
            width: frameWidth,
            transform: open ? 'translate3d(0, 0, 0)' : 'translate3d(-12px, 0, 0)',
            opacity: open ? 1 : 0,
          }}
          className={cn(
            'flex shrink-0 flex-col overflow-hidden transition-[transform,opacity] duration-[220ms] ease-[cubic-bezier(0.22,1,0.36,1)] will-change-[transform,opacity]',
            !open && 'pointer-events-none invisible absolute inset-y-0 left-0',
            frameClass,
          )}
        >
          {innerContent}
        </aside>

        {!open && !isMinimalToggle ? collapsedRailNode : null}
      </div>
      {!open && isMinimalToggle ? collapsedRailNode : null}
    </>
  )
})
