import { memo, useMemo } from 'react'
import { FolderKanban } from 'lucide-react'
import { motion, AnimatePresence } from 'motion/react'
import { EASE_DRAWER, SPRING_PRESS } from '@/lib/ease'
import type { ActiveView, ComponentSlots, Session, UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'
import { ZenkoFoxLogo } from '@/components/beui/ZenkoFoxLogo'
import { ZenkoIcon } from '@/components/beui/ZenkoIcon'
import { SidebarNav, type SidebarSection } from '@/components/motion-brew/sidebar-nav'
import { CompactScrollArea } from '@/components/ui/CompactScrollArea'
import { ResponsiveSidebar } from '@/components/ui/responsive-sidebar'
import { ZenkoTooltip } from '@/components/ui/Tooltip'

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

const NEW_SESSION_CLASS: Record<ComponentSlots['left_menubar']['new_session_style'], string> = {
  vermilion_soft: 'z-btn z-btn-vermilion-soft w-full justify-start px-3.5 py-2.5 text-[13.5px]',
  solid_primary: 'z-btn z-btn-primary w-full justify-start px-3.5 py-2.5 text-[13.5px]',
  outline_minimal:
    'z-btn z-btn-secondary w-full justify-start bg-transparent px-3.5 py-2.5 text-[13.5px]',
  pill_soft:
    'z-btn z-btn-vermilion-soft w-full justify-start rounded-full! px-4 py-2.5 text-[13.5px]',
}

const SESSION_ACTIVE_CLASS: Record<ComponentSlots['left_menubar']['session_item_style'], string> = {
  soft_fill: 'bg-[var(--card)] text-[var(--fg)] font-medium',
  left_accent_bar: 'border-l-2 border-[var(--accent)] rounded-l-none bg-[var(--card)]/70 text-[var(--fg)] font-medium',
  bordered_card: 'border border-[var(--border)] bg-[var(--card)] text-[var(--fg)] font-medium',
  minimal_text: 'text-[var(--fg)] font-semibold',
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
 * Motion-Brew-styled collapsed vertical icon rail rendered across ALL left menubar frame styles
 * whenever the sidebar is hidden/collapsed (fox emblem, expand toggle, new session CTA,
 * sessions indicator with active badge dot, settings & clear session actions).
 */
function CollapsedSidebarRail({
  frameStyle,
  sessionCount,
  activeView,
  ui,
  onToggle,
  onNewSession,
  onOpenSettings,
  onClearActiveSession,
}: {
  frameStyle: ComponentSlots['left_menubar']['frame_style']
  sessionCount: number
  activeView: ActiveView
  ui: UiCustomization
  onToggle: () => void
  onNewSession: () => void
  onOpenSettings: () => void
  onClearActiveSession: () => void
}) {
  const railFrame = COLLAPSED_RAIL_FRAME[frameStyle] || COLLAPSED_RAIL_FRAME.motion_brew_nav
  return (
    <motion.aside
      key="collapsed-rail"
      initial={{ width: 0, opacity: 0, x: -10 }}
      animate={{ width: 58, opacity: 1, x: 0 }}
      exit={{ width: 0, opacity: 0, x: -10 }}
      transition={{ duration: 0.22, ease: EASE_DRAWER }}
      aria-label="Collapsed navigation rail"
      className={cn(
        'flex shrink-0 flex-col items-center overflow-hidden py-3.5',
        railFrame,
      )}
    >
      {/* Top Brand Fox Emblem */}
      <ZenkoTooltip label="Expand Zenko sidebar" side="right">
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onToggle}
          aria-label="Expand Zenko sidebar"
          className="mb-3 flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl transition-colors hover:bg-[var(--card)]"
        >
          <ZenkoFoxLogo size={22} variant="fox" />
        </motion.button>
      </ZenkoTooltip>

      {/* Expand Sidebar Trigger */}
      <ZenkoTooltip label="Open sidebar" side="right">
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onToggle}
          aria-label="Open sidebar"
          className="mb-3 flex h-9 w-9 cursor-pointer items-center justify-center rounded-xl text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          <ZenkoIcon slot="panelLeftOpen" icons={ui.icons} size={16} />
        </motion.button>
      </ZenkoTooltip>

      {/* New Session Accent Icon Button */}
      <ZenkoTooltip label="New Session" side="right">
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onNewSession}
          aria-label="New Session"
          className="flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] border border-[var(--border)] bg-[var(--card)]/75 text-[var(--accent)] transition-colors hover:border-[var(--accent)]/55 hover:bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))]"
        >
          <ZenkoIcon slot="edit" icons={ui.icons} size={15.5} />
        </motion.button>
      </ZenkoTooltip>

      {/* Hairline Divider */}
      <div aria-hidden="true" className="my-3 h-px w-5 bg-[var(--border)]/85" />

      {/* Active Sessions Stack Indicator with Live Accent Dot */}
      <ZenkoTooltip
        label={
          sessionCount > 0
            ? `Sessions (${sessionCount}) · click to expand`
            : 'Sessions · click to expand'
        }
        side="right"
      >
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          transition={SPRING_PRESS}
          onClick={onToggle}
          aria-label={`Open sessions (${sessionCount})`}
          className={cn(
            'relative flex h-10 w-10 cursor-pointer items-center justify-center rounded-[13px] transition-colors',
            activeView === 'chat'
              ? 'bg-[var(--card)] text-[var(--accent)] shadow-[inset_0_0_0_1px_var(--border)]'
              : 'text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]',
          )}
        >
          <FolderKanban size={17} strokeWidth={1.85} />
          {sessionCount > 0 && (
            <span
              aria-hidden="true"
              className="absolute right-1.5 top-1.5 h-2.5 w-2.5 rounded-full ring-2 ring-[var(--surface)]"
              style={{ backgroundColor: 'var(--accent)' }}
            />
          )}
        </motion.button>
      </ZenkoTooltip>

      {/* Bottom Footer Utilities (Settings + Clear Active Session) */}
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

        <ZenkoTooltip label="Clear Active Session" side="right">
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            transition={SPRING_PRESS}
            onClick={onClearActiveSession}
            aria-label="Clear Active Session"
            className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] border border-[var(--border)] bg-[var(--card)]/70 text-[var(--muted)] transition-colors hover:border-[var(--destructive)]/45 hover:text-[var(--fg)]"
          >
            <ZenkoIcon slot="trash" icons={ui.icons} size={14} />
          </motion.button>
        </ZenkoTooltip>
      </div>
    </motion.aside>
  )
}

export const Sidebar = memo(function Sidebar({
  open,
  onToggle,
  sessions,
  activeSessionId,
  activeView,
  ui,
  onSelectSession,
  onNewSession,
  onClearActiveSession,
  onDeleteSession,
  onOpenSettings,
  inlinePreview = false,
}: {
  open: boolean
  onToggle: () => void
  sessions: Session[]
  activeSessionId: string | null
  activeView: ActiveView
  ui: UiCustomization
  onSelectSession: (id: string) => void
  onNewSession: () => void
  onClearActiveSession: () => void
  onDeleteSession: (id: string) => void
  onOpenSettings: () => void
  inlinePreview?: boolean
}) {
  const slot = ui.components.left_menubar
  const frameWidth = FRAME_WIDTH[slot.frame_style] || 258
  const frameClass = FRAME_CLASS[slot.frame_style] || FRAME_CLASS.flush_border
  const newSessionClass = NEW_SESSION_CLASS[slot.new_session_style] || NEW_SESSION_CLASS.vermilion_soft
  const activeItemClass = SESSION_ACTIVE_CLASS[slot.session_item_style] || SESSION_ACTIVE_CLASS.soft_fill

  // Keep Chat Sidebar clean: show root sessions only, with a compact child-count badge when a session spawned subagents.
  const childCounts: Record<string, number> = {}
  for (const s of sessions) {
    if (s.parent_session_id) {
      childCounts[s.parent_session_id] = (childCounts[s.parent_session_id] || 0) + 1
    }
  }
  const rootSessions = useMemo(() => sessions.filter((s) => !s.parent_session_id), [sessions])

  const motionBrewSections = useMemo<SidebarSection[]>(
    () => [
      {
        label: 'Conversations',
        items: [
          {
            id: '__sessions_group__',
            label: 'Sessions',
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
        smoothScroll={ui.motion.smooth_scroll !== false}
        inlinePreview={inlinePreview}
        onSelectItem={onSelectSession}
        onDeleteItem={!inlinePreview ? onDeleteSession : undefined}
        headerAction={(isCollapsed) =>
          isCollapsed ? (
            <ZenkoTooltip label="New Session" side="right" disabled={inlinePreview}>
              <button
                type="button"
                aria-label="New Session"
                onClick={onNewSession}
                className={cn(newSessionClass, '!h-10 !w-10 !justify-center !p-0')}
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
              className={newSessionClass}
              style={
                slot.new_session_style === 'pill_soft'
                  ? undefined
                  : { borderRadius: 'var(--radius)' }
              }
            >
              <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              <span>New Session</span>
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
              <ZenkoTooltip label="Clear Active Session" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Clear Active Session"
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
                <span>Clear Active Session</span>
              </button>
            </div>
          )
        }
        className={cn(inlinePreview ? 'h-[390px] rounded-xl border' : 'h-full')}
      />
    )
    if (inlinePreview) return respNode
    return (
      <AnimatePresence mode="wait" initial={false}>
        {open ? (
          <motion.div
            key="resp-open"
            initial={{ opacity: 0, x: -14 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -14 }}
            transition={{ duration: 0.2, ease: EASE_DRAWER }}
            className="flex h-full shrink-0"
          >
            {respNode}
          </motion.div>
        ) : (
          <CollapsedSidebarRail
            frameStyle={slot.frame_style}
            sessionCount={rootSessions.length}
            activeView={activeView}
            ui={ui}
            onToggle={onToggle}
            onNewSession={onNewSession}
            onOpenSettings={onOpenSettings}
            onClearActiveSession={onClearActiveSession}
          />
        )}
      </AnimatePresence>
    )
  }

  if (slot.frame_style === 'motion_brew_nav') {
    const navNode = (
      <SidebarNav
        brand="Zenko"
        logo={<ZenkoFoxLogo size={24} variant="fox" />}
        sections={motionBrewSections}
        value={activeSessionId || ''}
        defaultOpen={['__sessions_group__']}
        mobile="sidebar"
        user={null}
        sessionItemStyle={slot.session_item_style}
        smoothScroll={ui.motion.smooth_scroll !== false}
        onDeleteChild={!inlinePreview ? onDeleteSession : undefined}
        onNavigate={(id) => {
          onSelectSession(id)
        }}
        headerAction={(isCollapsed) =>
          isCollapsed ? (
            <ZenkoTooltip label="New Session" side="right" disabled={inlinePreview}>
              <button
                type="button"
                aria-label="New Session"
                onClick={onNewSession}
                className={cn(
                  newSessionClass,
                  '!h-10 !w-10 !justify-center !p-0',
                )}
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
              className={newSessionClass}
              style={
                slot.new_session_style === 'pill_soft'
                  ? undefined
                  : { borderRadius: 'var(--radius)' }
              }
            >
              <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
              <span>New Session</span>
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
              <ZenkoTooltip label="Clear Active Session" side="right" disabled={inlinePreview}>
                <button
                  type="button"
                  aria-label="Clear Active Session"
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
                <span>Clear Active Session</span>
              </button>
            </div>
          )
        }
        className={cn(inlinePreview ? 'h-[390px]' : 'h-full')}
      />
    )
    if (inlinePreview) return navNode
    return (
      <AnimatePresence mode="wait" initial={false}>
        {open ? (
          <motion.div
            key="mb-open"
            initial={{ opacity: 0, x: -14 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -14 }}
            transition={{ duration: 0.2, ease: EASE_DRAWER }}
            className="flex h-full shrink-0 p-2"
          >
            {navNode}
          </motion.div>
        ) : (
          <CollapsedSidebarRail
            frameStyle={slot.frame_style}
            sessionCount={rootSessions.length}
            activeView={activeView}
            ui={ui}
            onToggle={onToggle}
            onNewSession={onNewSession}
            onOpenSettings={onOpenSettings}
            onClearActiveSession={onClearActiveSession}
          />
        )}
      </AnimatePresence>
    )
  }

  const innerContent = (
    <>
      <div className="flex items-center justify-between px-4 pb-3 pt-4">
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

      <div className="px-3 pb-3">
        <button
          type="button"
          onClick={onNewSession}
          className={newSessionClass}
          style={slot.new_session_style === 'pill_soft' ? undefined : { borderRadius: 'var(--radius)' }}
        >
          <ZenkoIcon slot="edit" icons={ui.icons} size={15} />
          <span>New Session</span>
        </button>
      </div>

      <CompactScrollArea className="flex-1" viewportClassName="px-2.5 py-1 pr-3.5">
        <div className="flex flex-col gap-0.5">
          {rootSessions.map((s) => {
            const isActive = activeView === 'chat' && s.id === activeSessionId
            const subCount = Math.max(s.subagent_count ?? 0, childCounts[s.id] || 0)
            return (
              <div
                key={s.id}
                onClick={() => onSelectSession(s.id)}
                role="button"
                tabIndex={0}
                onKeyDown={(e) => e.key === 'Enter' && onSelectSession(s.id)}
                className={cn(
                  'group flex cursor-pointer items-center gap-2 rounded-[var(--radius-sm)] px-3 py-2 text-[13px] transition-colors',
                  isActive
                    ? activeItemClass
                    : 'text-[var(--muted)] hover:bg-[var(--card)]/60 hover:text-[var(--fg)]',
                )}
              >
                <span className="min-w-0 flex-1 truncate">{s.title}</span>
                {subCount > 0 && (
                  <span
                    title={`${subCount} delegated subagent(s)`}
                    className="shrink-0 rounded border border-[var(--border)] bg-[var(--bg)] px-1 py-px font-mono text-[9.5px] text-[var(--muted)]"
                  >
                    {subCount} sub
                  </span>
                )}
                {s.channel === 'telegram' && (
                  <span className="shrink-0 rounded px-1 py-0.5 font-mono text-[10px] text-[var(--muted)]">
                    TG
                  </span>
                )}
                {!inlinePreview && (
                  <ZenkoTooltip label="Delete session" side="right">
                    <button
                      type="button"
                      aria-label="Delete session"
                      onClick={(e) => {
                        e.stopPropagation()
                        onDeleteSession(s.id)
                      }}
                      className="hidden h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--muted)] hover:text-[var(--fg)] group-hover:flex"
                    >
                      <ZenkoIcon slot="trash" icons={ui.icons} size={12} />
                    </button>
                  </ZenkoTooltip>
                )}
              </div>
            )
          })}
        </div>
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
          <span>Clear Active Session</span>
        </button>
      </div>
    </>
  )

  if (inlinePreview) {
    return (
      <div
        className={cn(
          'flex h-[390px] flex-col overflow-hidden',
          slot.frame_style === 'floating_card'
            ? 'rounded-2xl border border-[var(--border)] bg-[var(--surface)] shadow-xl'
            : 'rounded-xl border border-[var(--border)] bg-[var(--surface)]',
        )}
        style={{ width: frameWidth }}
      >
        {innerContent}
      </div>
    )
  }

  return (
    <AnimatePresence mode="wait" initial={false}>
      {open ? (
        <motion.aside
          key="std-open"
          initial={{ width: 0, opacity: 0 }}
          animate={{ width: frameWidth, opacity: 1 }}
          exit={{ width: 0, opacity: 0 }}
          transition={{ duration: 0.22, ease: EASE_DRAWER }}
          className={cn('flex shrink-0 flex-col overflow-hidden', frameClass)}
        >
          {innerContent}
        </motion.aside>
      ) : (
        <CollapsedSidebarRail
          frameStyle={slot.frame_style}
          sessionCount={rootSessions.length}
          activeView={activeView}
          ui={ui}
          onToggle={onToggle}
          onNewSession={onNewSession}
          onOpenSettings={onOpenSettings}
          onClearActiveSession={onClearActiveSession}
        />
      )}
    </AnimatePresence>
  )
})
