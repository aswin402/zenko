import { memo, useState } from 'react'
import { Check, Eye, EyeOff, Search, Shield, Zap } from 'lucide-react'
import { motion } from 'motion/react'
import { useGlobalPreview } from '@/components/preview/GlobalPreviewContext'
import { SPRING_LAYOUT, SPRING_PRESS } from '@/lib/ease'
import { useSharedReducedMotion } from '@/lib/linear-spring'
import type {
  ActiveView,
  ComponentSlots,
  PermissionMode,
  UiCustomization,
  ZMode,
  ZModeDescriptor,
} from '@/lib/types'
import { cn } from '@/lib/utils'
import { resolveComponentChrome } from '@/lib/chrome'
import { prefetchView } from '@/lib/view-prefetch'
import { FALLBACK_ZMODES } from '@/components/chat/ZModeControl'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/motion/popover'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import {
  Skiper98VerticalDock,
  VtooltipContent,
  VtooltipItem,
  type Skiper98DockItem,
} from '@/components/skiperui/vertical-tooltip-menu'
import { ZenkoTooltip } from '@/components/ui/Tooltip'
import { GlassDock, type GlassDockItem } from '@/components/vengeanceui/glass-dock'
import { ZenkoIcon } from './ZenkoIcon'

interface DockEntry {
  id: ActiveView
  label: string
  icon: string
}

const DOCK_ITEMS: DockEntry[] = [
  { id: 'telemetry', label: 'Dashboard', icon: 'grid' },
  { id: 'chat', label: 'Chat Workbench', icon: 'chat' },
  { id: 'graph', label: 'Knowledge Graph', icon: 'graph' },
]

const DOCK_SHELL_CLASS: Record<ComponentSlots['right_menubar']['dock_style'], string> = {
  floating_capsule:
    'fixed right-4 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30 rounded-[18px] border border-[var(--border)] bg-[var(--surface)]/96 p-1.5 shadow-[0_12px_36px_rgba(0,0,0,0.42)]',
  attached_rail:
    'fixed right-0 top-[var(--zenko-topbar-offset,0px)] bottom-0 z-30 justify-start border-l border-[var(--border)] bg-[var(--surface)] px-1.5 py-3',
  glass_pill:
    'fixed right-4 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30 rounded-full border border-[var(--border)] bg-[var(--card)]/72 p-1.5 shadow-[0_14px_40px_rgba(0,0,0,0.36)] backdrop-blur-md',
  vengeance_glass_dock: 'fixed right-4 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30',
  skiper98_vtooltip: 'fixed right-4 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30',
  minimal_strip:
    'fixed right-3 top-[calc(var(--zenko-topbar-offset,0px)+14px)] z-30 rounded-xl border border-transparent bg-transparent p-1',
}

const DOCK_PREVIEW_SHELL_CLASS: Record<ComponentSlots['right_menubar']['dock_style'], string> = {
  floating_capsule:
    'rounded-[18px] border border-[var(--border)] bg-[var(--surface)]/96 p-1.5 shadow-[0_12px_36px_rgba(0,0,0,0.38)]',
  attached_rail:
    'rounded-r-xl border border-[var(--border)] bg-[var(--surface)] px-1.5 py-3',
  glass_pill:
    'rounded-full border border-[var(--border)] bg-[var(--card)]/72 p-1.5 backdrop-blur-md shadow-lg',
  vengeance_glass_dock: '',
  skiper98_vtooltip: '',
  minimal_strip: 'rounded-xl border border-dashed border-[var(--border)]/60 bg-transparent p-1',
}

const DOCK_BORDER_OVERRIDE: Record<
  NonNullable<ComponentSlots['right_menubar']['dock_border_style']>,
  string
> = {
  inherit: '',
  hairline: '!border !border-[var(--border)]',
  crisp: '!border !border-[var(--border-strong)]',
  none: '!border-transparent',
}

const DOCK_BG_OVERRIDE: Record<
  NonNullable<ComponentSlots['right_menubar']['dock_bg_style']>,
  string
> = {
  inherit: '',
  surface: '!bg-[var(--surface)]',
  card: '!bg-[var(--card)]',
  glass: '!bg-[color-mix(in_srgb,var(--card)_72%,transparent)] backdrop-blur-md',
  transparent: '!bg-transparent !shadow-none',
}

const DOCK_POLICY_OPTIONS: ReadonlyArray<[PermissionMode, string, string]> = [
  ['autonomous', 'Autonomous', 'Full freedom · ask on dangerous shell'],
  ['balanced', 'Balanced', 'Auto-run edits · ask shell'],
  ['strict', 'Strict', 'Ask before writes & shell'],
  ['plan', 'Plan', 'Read-only explore & plan'],
]

/**
 * Minimal floating vertical right-edge icon dock powered by spring-gliding `layoutId` highlight,
 * theme-inheriting `<ZenkoTooltip />` hover hints, and optional quick controls (Streaming,
 * Execution Policy, ZMode — all hidden by default).
 */
export const FloatingDock = memo(function FloatingDock({
  activeView,
  onSelectView,
  ui,
  onToggleMode,
  onOpenQuickCustomizer,
  onOpenQuickSearch,
  isTemporaryChat = false,
  onToggleTemporaryChat,
  monitorOpen = false,
  activeBgCount = 0,
  onToggleMonitor,
  permissionMode = 'autonomous',
  onChangePermission,
  zmodes = [],
  zmode = 'balanced',
  onSelectZMode,
  collapsed,
  onToggleCollapse,
  inlinePreview = false,
}: {
  activeView: ActiveView
  onSelectView: (v: ActiveView) => void
  ui: UiCustomization
  onToggleMode: () => void
  onOpenQuickCustomizer: () => void
  onOpenQuickSearch?: () => void
  isTemporaryChat?: boolean
  onToggleTemporaryChat?: () => void
  monitorOpen?: boolean
  activeBgCount?: number
  onToggleMonitor?: () => void
  streamingEnabled?: boolean
  onToggleStreaming?: () => void | Promise<void>
  permissionMode?: PermissionMode
  onChangePermission?: (p: PermissionMode) => void | Promise<void>
  zmodes?: ZModeDescriptor[]
  zmode?: ZMode
  onSelectZMode?: (m: ZMode) => void | Promise<void>
  collapsed?: boolean
  onToggleCollapse: () => void
  inlinePreview?: boolean
}) {
  const reduce = useSharedReducedMotion()
  const preview = useGlobalPreview()
  const slot = ui.components.right_menubar
  const layoutId = inlinePreview ? 'zenko-dock-preview-pill' : 'zenko-dock-active-pill'
  const [policyOpen, setPolicyOpen] = useState(false)
  const [zmodeOpen, setZmodeOpen] = useState(false)

  const handleOpenPreview = () => {
    if (inlinePreview) return
    if (preview.openTabs.length > 0 && preview.openTabs[0]) {
      preview.selectTab(preview.openTabs[0].id)
    } else {
      preview.openLauncher('model3d')
    }
  }

  const showModeToggle = slot.show_mode_toggle !== false
  const showSearchBtn = slot.show_search_button !== false
  const showPolicyCtrl = Boolean(slot.show_policy_control)
  const showZmodeCtrl = Boolean(slot.show_zmode_control)
  const hasQuickControls = showPolicyCtrl || showZmodeCtrl
  const effectiveZModes = zmodes.length > 0 ? zmodes : FALLBACK_ZMODES
  const activeZModeLabel =
    effectiveZModes.find((m) => m.id === zmode)?.label || zmode

  const dockShellChrome = resolveComponentChrome(ui.components.chat_page, 'dock_shell')
  const dockIndicatorChrome = resolveComponentChrome(ui.components.chat_page, 'dock_indicator')
  const dockQuickChrome = resolveComponentChrome(ui.components.chat_page, 'dock_quick_controls')

  const renderQuickControls = (btnRadius = 'rounded-[11px]') => {
    if (!hasQuickControls) return null
    return (
      <>
        <div className="my-0.5 h-px w-5 bg-[var(--border)]" />

        {showPolicyCtrl && (
          <ZenkoTooltip
            label={`Execution policy: ${permissionMode}`}
            side="left"
            disabled={inlinePreview || policyOpen}
          >
            <Popover
              open={policyOpen}
              onOpenChange={(next) => {
                setPolicyOpen(next)
                if (next) setZmodeOpen(false)
              }}
              side="bottom"
              align="end"
              sideOffset={10}
              panelRadius={14}
              gooStrength={ui.surface.popover_style === 'crisp' ? 0 : 7}
            >
              <PopoverTrigger>
                <button
                  type="button"
                  aria-label={`Execution policy: ${permissionMode}`}
                  className={cn(
                    'flex h-9 w-9 cursor-pointer items-center justify-center transition-colors',
                    btnRadius,
                    policyOpen
                      ? 'text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
                    dockQuickChrome,
                  )}
                  style={
                    policyOpen
                      ? { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' }
                      : undefined
                  }
                >
                  <Shield size={16} />
                </button>
              </PopoverTrigger>
              <PopoverContent className="w-56 rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-2xl">
                <div className="mb-1 flex items-center justify-between px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <span>Execution Policy</span>
                  <span className="capitalize text-[var(--accent)]">{permissionMode}</span>
                </div>
                <div className="flex flex-col gap-0.5">
                  {DOCK_POLICY_OPTIONS.map(([id, title, desc]) => (
                    <button
                      key={id}
                      type="button"
                      onClick={() => {
                        onChangePermission?.(id)
                        setPolicyOpen(false)
                      }}
                      className={cn(
                        'flex w-full cursor-pointer flex-col rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]',
                        permissionMode === id && 'bg-[var(--card)]',
                      )}
                    >
                      <span className="flex items-center justify-between text-[12px] font-medium text-[var(--fg)]">
                        {title}
                        {permissionMode === id && (
                          <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                        )}
                      </span>
                      <span className="text-[10.5px] text-[var(--muted)]">{desc}</span>
                    </button>
                  ))}
                </div>
              </PopoverContent>
            </Popover>
          </ZenkoTooltip>
        )}

        {showZmodeCtrl && (
          <ZenkoTooltip
            label={`ZMode: ${activeZModeLabel}`}
            side="left"
            disabled={inlinePreview || zmodeOpen}
          >
            <Popover
              open={zmodeOpen}
              onOpenChange={(next) => {
                setZmodeOpen(next)
                if (next) setPolicyOpen(false)
              }}
              side="bottom"
              align="end"
              sideOffset={10}
              panelRadius={14}
              gooStrength={ui.surface.popover_style === 'crisp' ? 0 : 7}
            >
              <PopoverTrigger>
                <button
                  type="button"
                  aria-label={`ZMode: ${activeZModeLabel}`}
                  className={cn(
                    'flex h-9 w-9 cursor-pointer items-center justify-center transition-colors',
                    btnRadius,
                    zmode !== 'lite' || zmodeOpen
                      ? 'text-[var(--accent)]'
                      : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
                  )}
                  style={
                    zmodeOpen
                      ? { backgroundColor: 'color-mix(in srgb, var(--accent) 13%, transparent)' }
                      : undefined
                  }
                >
                  <Zap size={16} />
                </button>
              </PopoverTrigger>
              <PopoverContent className="w-60 rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-2xl">
                <div className="mb-1 flex items-center justify-between px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
                  <span>ZMode Profile</span>
                  <span className="text-[var(--accent)]">{activeZModeLabel}</span>
                </div>
                <div className="flex flex-col gap-0.5">
                  {effectiveZModes.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => {
                        onSelectZMode?.(m.id)
                        setZmodeOpen(false)
                      }}
                      className={cn(
                        'flex w-full cursor-pointer flex-col rounded-lg px-2.5 py-1.5 text-left transition-colors hover:bg-[var(--card)]',
                        zmode === m.id && 'bg-[var(--card)]',
                      )}
                    >
                      <span className="flex items-center justify-between text-[12px] font-medium text-[var(--fg)]">
                        {m.label}
                        {zmode === m.id && (
                          <Check size={12} style={{ color: 'var(--accent)' }} />
                        )}
                      </span>
                      <span className="text-[10.5px] text-[var(--muted)]">{m.tagline}</span>
                    </button>
                  ))}
                </div>
              </PopoverContent>
            </Popover>
          </ZenkoTooltip>
        )}
      </>
    )
  }

  const renderActivePill = () => {
    if (slot.active_indicator === 'solid_accent') {
      return (
        <motion.span
          layoutId={layoutId}
          transition={reduce ? { duration: 0 } : SPRING_LAYOUT}
          className={cn('pointer-events-none absolute inset-0 rounded-[11px]', dockIndicatorChrome)}
          style={{ backgroundColor: 'var(--primary)' }}
        />
      )
    }
    if (slot.active_indicator === 'side_bar') {
      return (
        <motion.span
          layoutId={layoutId}
          transition={reduce ? { duration: 0 } : SPRING_LAYOUT}
          className={cn(
            'pointer-events-none absolute right-0 top-1.5 bottom-1.5 w-[2.5px] rounded-full',
            dockIndicatorChrome,
          )}
          style={{ backgroundColor: 'var(--accent)' }}
        />
      )
    }
    if (slot.active_indicator === 'dot_indicator') {
      return (
        <motion.span
          layoutId={layoutId}
          transition={reduce ? { duration: 0 } : SPRING_LAYOUT}
          className={cn(
            'pointer-events-none absolute bottom-1 h-1 w-1 rounded-full',
            dockIndicatorChrome,
          )}
          style={{ backgroundColor: 'var(--accent)' }}
        />
      )
    }
    return (
      <motion.span
        layoutId={layoutId}
        transition={reduce ? { duration: 0 } : SPRING_LAYOUT}
        className={cn(
          'pointer-events-none absolute inset-0 rounded-[11px] border',
          dockIndicatorChrome,
        )}
        style={{
          backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
          borderColor: 'color-mix(in srgb, var(--accent) 52%, transparent)',
        }}
      />
    )
  }

  const activeTextClass =
    slot.active_indicator === 'solid_accent' ? 'text-[var(--primary-fg)]' : 'text-[var(--accent)]'

  const shellClass = cn(
    inlinePreview
      ? DOCK_PREVIEW_SHELL_CLASS[slot.dock_style] || DOCK_PREVIEW_SHELL_CLASS.floating_capsule
      : DOCK_SHELL_CLASS[slot.dock_style] || DOCK_SHELL_CLASS.floating_capsule,
    slot.dock_style !== 'vengeance_glass_dock' &&
      slot.dock_style !== 'skiper98_vtooltip' &&
      DOCK_BORDER_OVERRIDE[slot.dock_border_style || 'inherit'],
    slot.dock_style !== 'vengeance_glass_dock' &&
      slot.dock_style !== 'skiper98_vtooltip' &&
      DOCK_BG_OVERRIDE[slot.dock_bg_style || 'inherit'],
    dockShellChrome,
  )

  if (slot.dock_style === 'vengeance_glass_dock') {
    const glassItems: GlassDockItem[] = [
      ...(showSearchBtn
        ? [
            {
              id: 'quick_search',
              title: 'Quick Search (⌘K)',
              icon: <Search size={17} />,
              active: false,
              onClick: () => onOpenQuickSearch?.(),
            },
          ]
        : []),
      ...(showModeToggle
        ? [
            {
              id: 'temp_chat',
              title: isTemporaryChat ? 'Exit Temporary Chat' : 'Temporary Chat (Incognito)',
              icon: <EyeOff size={17} />,
              active: isTemporaryChat,
              onClick: () => onToggleTemporaryChat?.(),
            },
          ]
        : []),
      ...DOCK_ITEMS.map((item) => ({
        id: item.id,
        title: item.label,
        icon: <ZenkoIcon slot={item.icon} icons={ui.icons} size={17} />,
        active: activeView === item.id,
        onClick: () => onSelectView(item.id),
      })),
      {
        id: 'preview_hub',
        title: 'Preview Sidebar (3D, Web, Docs & Media)',
        icon: <Eye size={17} />,
        active: preview.isOpen,
        onClick: handleOpenPreview,
      },
      {
        id: 'zenko_task',
        title: activeBgCount > 0 ? `zenko_task (${activeBgCount} running)` : 'zenko_task',
        icon: <ZenkoIcon slot="terminal" icons={ui.icons} size={17} />,
        active: monitorOpen,
        badge: activeBgCount,
        onClick: onToggleMonitor,
      },
      {
        id: 'appearance',
        title: 'Customization',
        icon: <ZenkoIcon slot="palette" icons={ui.icons} size={17} />,
        active: activeView === 'appearance',
        onClick: () =>
          activeView === 'appearance' ? onOpenQuickCustomizer() : onSelectView('appearance'),
      },
    ]

    return (
      <aside aria-label="Workspace navigation dock" className={shellClass}>
        <GlassDock
          orientation="vertical"
          items={glassItems}
          activeIndicator={slot.active_indicator}
          layoutId={layoutId}
          disableTooltip={inlinePreview}
          trailing={
            <>
              {renderQuickControls('rounded-[13px]')}
              <div className="my-0.5 h-px w-5 bg-[var(--border)]" />
              <ZenkoTooltip
                label={ui.mode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
                side="left"
                disabled={inlinePreview}
              >
                <ThemeToggle
                  mode={ui.mode === 'light' ? 'light' : 'dark'}
                  variant={ui.motion.theme_transition || 'circle-blur'}
                  start="top-right"
                  onToggle={onToggleMode}
                  aria-label="Toggle Dark / Light mode"
                  className="h-9 w-9 rounded-[13px] text-[var(--muted)] transition-colors hover:bg-[var(--surface)]/80 hover:text-[var(--fg)]"
                  iconClassName="size-[17px]"
                />
              </ZenkoTooltip>
              {!inlinePreview && (
                <ZenkoTooltip label="Open Widgets Sidebar" side="left">
                  <button
                    type="button"
                    aria-label="Open Widgets Sidebar"
                    onClick={onToggleCollapse}
                    className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[13px] text-[var(--muted)] transition-colors hover:bg-[var(--surface)]/80 hover:text-[var(--fg)]"
                  >
                    <ZenkoIcon slot="panelRightOpen" icons={ui.icons} size={17} />
                  </button>
                </ZenkoTooltip>
              )}
            </>
          }
        />
      </aside>
    )
  }

  if (slot.dock_style === 'skiper98_vtooltip') {
    const skiperItems: Skiper98DockItem[] = [
      ...(showSearchBtn
        ? [
            {
              id: 'quick_search',
              label: 'Quick Search',
              shortcut: '⌘K',
              icon: <Search size={17} />,
              active: false,
              onClick: () => onOpenQuickSearch?.(),
            },
          ]
        : []),
      ...(showModeToggle
        ? [
            {
              id: 'temp_chat',
              label: isTemporaryChat ? 'Exit Temporary Chat' : 'Temporary Chat',
              icon: <EyeOff size={17} />,
              active: isTemporaryChat,
              onClick: () => onToggleTemporaryChat?.(),
            },
          ]
        : []),
      ...DOCK_ITEMS.map((item) => ({
        id: item.id,
        label: item.label,
        icon: <ZenkoIcon slot={item.icon} icons={ui.icons} size={17} />,
        active: activeView === item.id,
        onClick: () => onSelectView(item.id),
      })),
      {
        id: 'preview_hub',
        label: 'Preview (3D · Web · Docs)',
        icon: <Eye size={17} />,
        active: preview.isOpen,
        onClick: handleOpenPreview,
      },
      {
        id: 'zenko_task',
        label: activeBgCount > 0 ? `zenko_task (${activeBgCount} running)` : 'zenko_task',
        icon: <ZenkoIcon slot="terminal" icons={ui.icons} size={17} />,
        active: monitorOpen,
        badge: activeBgCount,
        onClick: onToggleMonitor,
      },
      {
        id: 'appearance',
        label: 'Customization',
        shortcut: '⌘.',
        icon: <ZenkoIcon slot="palette" icons={ui.icons} size={17} />,
        active: activeView === 'appearance',
        onClick: () =>
          activeView === 'appearance' ? onOpenQuickCustomizer() : onSelectView('appearance'),
      },
    ]

    return (
      <aside aria-label="Workspace navigation dock" className={shellClass}>
        <Skiper98VerticalDock
          items={skiperItems}
          activeIndicator={slot.active_indicator}
          layoutId={layoutId}
          disableLabels={false}
          trailing={
            <>
              {renderQuickControls('rounded-[13px]')}
              <div className="my-0.5 h-px w-5 bg-[var(--border)]" />
              <VtooltipItem id="theme-mode">
                <ThemeToggle
                  mode={ui.mode === 'light' ? 'light' : 'dark'}
                  variant={ui.motion.theme_transition || 'circle-blur'}
                  start="top-right"
                  onToggle={onToggleMode}
                  aria-label="Toggle Dark / Light mode"
                  className="h-9 w-9 rounded-[12px] text-[var(--muted)] transition-colors hover:bg-[var(--card)]/85 hover:text-[var(--fg)]"
                  iconClassName="size-[17px]"
                />
                <VtooltipContent
                  id="theme-mode"
                  label={ui.mode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
                  side="left"
                />
              </VtooltipItem>
              {!inlinePreview && (
                <VtooltipItem id="open-widgets-sidebar">
                  <button
                    type="button"
                    aria-label="Open Widgets Sidebar"
                    onClick={onToggleCollapse}
                    className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[12px] text-[var(--muted)] transition-colors hover:bg-[var(--card)]/85 hover:text-[var(--fg)]"
                  >
                    <ZenkoIcon slot="panelRightOpen" icons={ui.icons} size={17} />
                  </button>
                  <VtooltipContent id="open-widgets-sidebar" label="Open Widgets" side="left" />
                </VtooltipItem>
              )}
            </>
          }
        />
      </aside>
    )
  }

  return (
    <aside
      aria-label="Workspace navigation dock"
      data-scrollbar-scope="right-dock"
      className={cn('flex flex-col items-center gap-1', shellClass)}
    >
      {showSearchBtn && (
        <ZenkoTooltip label="Quick Search" shortcut="⌘K" side="left" disabled={inlinePreview}>
          <motion.button
            type="button"
            aria-label="Quick Search"
            data-dock-search=""
            whileTap={reduce ? undefined : { scale: 0.93 }}
            transition={SPRING_PRESS}
            onClick={() => onOpenQuickSearch?.()}
            className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] text-[var(--muted)] transition-colors hover:bg-[var(--card)]/80 hover:text-[var(--fg)]"
          >
            <Search size={17} />
          </motion.button>
        </ZenkoTooltip>
      )}

      {showModeToggle && (
        <ZenkoTooltip
          label={isTemporaryChat ? 'Exit Temporary Chat' : 'Temporary Chat (Incognito)'}
          side="left"
          disabled={inlinePreview}
        >
          <motion.button
            type="button"
            aria-label={isTemporaryChat ? 'Exit Temporary Chat' : 'Temporary Chat (Incognito)'}
            aria-pressed={isTemporaryChat}
            data-dock-incognito=""
            whileTap={reduce ? undefined : { scale: 0.93 }}
            transition={SPRING_PRESS}
            onClick={() => onToggleTemporaryChat?.()}
            className={cn(
              'relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] transition-colors',
              isTemporaryChat
                ? 'text-[var(--accent)]'
                : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
            )}
            style={
              isTemporaryChat
                ? {
                    backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                    boxShadow: 'inset 0 0 0 1px color-mix(in srgb, var(--accent) 48%, transparent)',
                  }
                : undefined
            }
          >
            <EyeOff size={17} />
          </motion.button>
        </ZenkoTooltip>
      )}

      {DOCK_ITEMS.map((item) => {
        const isActive = activeView === item.id
        return (
          <ZenkoTooltip key={item.id} label={item.label} side="left" disabled={inlinePreview}>
            <motion.button
              type="button"
              aria-label={item.label}
              whileTap={reduce ? undefined : { scale: 0.93 }}
              transition={SPRING_PRESS}
              onClick={() => onSelectView(item.id)}
              onMouseEnter={() => !inlinePreview && prefetchView(item.id)}
              onFocus={() => !inlinePreview && prefetchView(item.id)}
              className={cn(
                'relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] transition-colors',
                isActive
                  ? activeTextClass
                  : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
              )}
            >
              {isActive && renderActivePill()}
              <span className="relative z-10">
                <ZenkoIcon slot={item.icon} icons={ui.icons} size={17} />
              </span>
            </motion.button>
          </ZenkoTooltip>
        )
      })}

      <div className="my-1 h-px w-5 bg-[var(--border)]" />

      <ZenkoTooltip
        label="Preview Sidebar (3D, Web, Docs & Media)"
        side="left"
        disabled={inlinePreview}
      >
        <motion.button
          type="button"
          aria-label="Open Preview Sidebar"
          aria-pressed={preview.isOpen}
          whileTap={reduce ? undefined : { scale: 0.93 }}
          transition={SPRING_PRESS}
          onClick={handleOpenPreview}
          className={cn(
            'relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] transition-colors',
            preview.isOpen
              ? 'text-[var(--accent)]'
              : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
          )}
          style={
            preview.isOpen
              ? {
                  backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                  boxShadow: 'inset 0 0 0 1px color-mix(in srgb, var(--accent) 48%, transparent)',
                }
              : undefined
          }
        >
          <Eye size={17} />
        </motion.button>
      </ZenkoTooltip>

      <ZenkoTooltip
        label={activeBgCount > 0 ? `zenko_task (${activeBgCount} running)` : 'zenko_task'}
        side="left"
        disabled={inlinePreview}
      >
        <motion.button
          type="button"
          aria-label="zenko_task background runner"
          aria-pressed={monitorOpen}
          whileTap={reduce ? undefined : { scale: 0.93 }}
          transition={SPRING_PRESS}
          onClick={onToggleMonitor}
          className={cn(
            'relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] transition-colors',
            monitorOpen
              ? 'text-[var(--accent)]'
              : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
          )}
          style={
            monitorOpen
              ? {
                  backgroundColor: 'color-mix(in srgb, var(--accent) 14%, transparent)',
                  boxShadow: 'inset 0 0 0 1px color-mix(in srgb, var(--accent) 48%, transparent)',
                }
              : undefined
          }
        >
          <span className="relative z-10">
            <ZenkoIcon slot="terminal" icons={ui.icons} size={17} />
          </span>
          {activeBgCount > 0 && (
            <span
              className="absolute right-1 top-1 z-20 flex h-3.5 min-w-[14px] items-center justify-center rounded-full px-1 font-mono text-[9px] font-semibold leading-none"
              style={{
                backgroundColor: 'var(--accent)',
                color: 'var(--primary-fg)',
              }}
            >
              {activeBgCount > 9 ? '9+' : activeBgCount}
            </span>
          )}
        </motion.button>
      </ZenkoTooltip>

      <ZenkoTooltip label="Customization" shortcut="⌘." side="left" disabled={inlinePreview}>
        <button
          type="button"
          aria-label="Customization"
          onClick={() =>
            activeView === 'appearance' ? onOpenQuickCustomizer() : onSelectView('appearance')
          }
          onMouseEnter={() => !inlinePreview && prefetchView('appearance')}
          onFocus={() => !inlinePreview && prefetchView('appearance')}
          className={cn(
            'relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] transition-colors',
            activeView === 'appearance'
              ? activeTextClass
              : 'text-[var(--muted)] hover:bg-[var(--card)]/80 hover:text-[var(--fg)]',
          )}
        >
          {activeView === 'appearance' && renderActivePill()}
          <span className="relative z-10">
            <ZenkoIcon slot="palette" icons={ui.icons} size={17} />
          </span>
        </button>
      </ZenkoTooltip>

      {renderQuickControls('rounded-[11px]')}

      <ZenkoTooltip
        label={ui.mode === 'light' ? 'Switch to Dark mode' : 'Switch to Light mode'}
        side="left"
        disabled={inlinePreview}
      >
        <ThemeToggle
          mode={ui.mode === 'light' ? 'light' : 'dark'}
          variant={ui.motion.theme_transition || 'circle-blur'}
          start="top-right"
          onToggle={onToggleMode}
          aria-label="Toggle Dark / Light mode"
          className="h-9 w-9 rounded-[11px] text-[var(--muted)] transition-colors hover:bg-[var(--card)]/80 hover:text-[var(--fg)]"
          iconClassName="size-[17px]"
        />
      </ZenkoTooltip>

      {!inlinePreview && (
        <ZenkoTooltip label="Open Widgets Sidebar" side="left">
          <button
            type="button"
            aria-label="Open Widgets Sidebar"
            onClick={onToggleCollapse}
            onMouseEnter={() => {
              void import('@/components/widgets/RightWidgetSidebar')
            }}
            className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-[11px] text-[var(--muted)] transition-colors hover:bg-[var(--card)]/80 hover:text-[var(--fg)]"
          >
            <ZenkoIcon slot="panelRightOpen" icons={ui.icons} size={17} />
          </button>
        </ZenkoTooltip>
      )}
    </aside>
  )
})
