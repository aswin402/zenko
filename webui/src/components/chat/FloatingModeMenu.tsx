import { ArrowLeft, Bookmark, EyeOff, GitBranch, Play, Shield, X } from 'lucide-react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { resolveComponentChrome } from '@/lib/chrome'
import type { ComponentSlots, PermissionMode } from '@/lib/types'
import { cn } from '@/lib/utils'

type ModeIndicatorStyle = NonNullable<ComponentSlots['chat_page']['mode_indicator_style']>
type ModeFloatMenuStyle = NonNullable<ComponentSlots['chat_page']['mode_float_menu_style']>
type ModeFloatMenuPosition = NonNullable<ComponentSlots['chat_page']['mode_float_menu_position']>

const MENU_SHELL_CLASS: Readonly<Record<string, string>> = {
  floating_pill:
    'rounded-full border border-[var(--border)] bg-[var(--surface)]/95 px-3 py-1.5 shadow-[0_10px_28px_rgba(0,0,0,0.34)]',
  glass_bar:
    'rounded-[14px] border border-[var(--border)]/80 bg-[color-mix(in_srgb,var(--card)_72%,transparent)] px-3 py-1.5 shadow-[0_12px_32px_rgba(0,0,0,0.3)] backdrop-blur-md',
  minimal_chip:
    'rounded-[10px] border border-[var(--border)]/75 bg-[var(--surface)]/92 px-2.5 py-1 shadow-xs',
  compact_badge:
    'rounded-full border border-[var(--border)] bg-[var(--surface)]/90 px-2.5 py-0.5',
}

const MENU_POSITION_CLASS: Record<ModeFloatMenuPosition, string> = {
  top_center: 'top-3 left-1/2 -translate-x-1/2',
  bottom_above_composer: 'bottom-28 left-1/2 -translate-x-1/2',
  top_right: 'top-3 right-16',
  bottom_right: 'bottom-28 right-16',
}

const PREVIEW_POSITION_CLASS: Record<ModeFloatMenuPosition, string> = {
  top_center: 'top-3 left-1/2 -translate-x-1/2',
  bottom_above_composer: 'bottom-3 left-1/2 -translate-x-1/2',
  top_right: 'top-3 right-3',
  bottom_right: 'bottom-3 right-3',
}

export function FloatingModeMenu({
  isTemporary,
  isSubagent = false,
  permissionMode = 'autonomous',
  isRunning = false,
  chatSlot,
  inlinePreview = false,
  planDockedInDrawer = false,
  onPromoteTemporary,
  onExitTemporary,
  onApprovePlan,
  onReturnToParent,
}: {
  isTemporary: boolean
  isSubagent?: boolean
  permissionMode?: PermissionMode
  isRunning?: boolean
  chatSlot: ComponentSlots['chat_page']
  inlinePreview?: boolean
  planDockedInDrawer?: boolean
  onPromoteTemporary?: () => void
  onExitTemporary?: () => void
  onApprovePlan?: (targetMode: 'autonomous' | 'balanced') => void
  onReturnToParent?: () => void
}) {
  const reduce = useReducedMotion() === true
  const isPlan = permissionMode === 'plan'
  const isVisible = isTemporary || isPlan || isSubagent
  const showFloatingBar = isTemporary || isSubagent || (isPlan && !planDockedInDrawer)

  const backdropStyle: ModeIndicatorStyle = chatSlot.mode_indicator_style || 'subtle_tint'
  const menuStyle: ModeFloatMenuStyle = chatSlot.mode_float_menu_style || 'floating_pill'
  const menuPos: ModeFloatMenuPosition = chatSlot.mode_float_menu_position || 'top_center'
  const chromeOverride = resolveComponentChrome(chatSlot, 'mode_float_menu')

  const isCompact = menuStyle === 'compact_badge'
  const isDetailed = menuStyle === 'floating_pill' || menuStyle === 'glass_bar'

  const modeKind = isTemporary ? 'temp' : isPlan ? 'plan' : 'subagent'
  const modeLabel =
    modeKind === 'temp'
      ? 'Temporary Chat'
      : modeKind === 'plan'
        ? 'Plan Mode'
        : 'Subagent View'
  const modeHint =
    modeKind === 'temp'
      ? 'Not saved to history'
      : modeKind === 'plan'
        ? 'Read-only planning'
        : 'Isolated worker turn'

  const ModeIcon = modeKind === 'temp' ? EyeOff : modeKind === 'plan' ? Shield : GitBranch

  return (
    <AnimatePresence>
      {isVisible ? (
        <motion.div
          key={`mode-overlay-${modeKind}`}
          initial={reduce ? { opacity: 0 } : { opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={reduce ? { opacity: 0 } : { opacity: 0 }}
          transition={{ duration: reduce ? 0.12 : 0.32, ease: [0.22, 1, 0.36, 1] }}
          className="pointer-events-none contents"
        >
      {/* Canvas Incognito / Mode Backdrop Indicator */}
      {backdropStyle === 'subtle_tint' && (
        <motion.div
          aria-hidden="true"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: reduce ? 0.12 : 0.38, ease: [0.22, 1, 0.36, 1] }}
          className="pointer-events-none absolute inset-0 z-10"
          style={{
            background:
              modeKind === 'temp'
                ? 'radial-gradient(ellipse 90% 48% at 50% 0%, color-mix(in srgb, var(--accent) 13%, transparent), transparent 74%)'
                : 'radial-gradient(ellipse 85% 42% at 50% 0%, color-mix(in srgb, var(--accent) 8%, transparent), transparent 72%)',
            boxShadow:
              modeKind === 'temp'
                ? undefined
                : 'inset 0 0 0 1px color-mix(in srgb, var(--accent) 26%, var(--border))',
          }}
        />
      )}
      {backdropStyle === 'top_hairline' && (
        <motion.div
          aria-hidden="true"
          initial={reduce ? { opacity: 0 } : { opacity: 0, scaleX: 0.2 }}
          animate={{ opacity: 1, scaleX: 1 }}
          exit={reduce ? { opacity: 0 } : { opacity: 0, scaleX: 0.2 }}
          transition={{ duration: reduce ? 0.12 : 0.34, ease: [0.22, 1, 0.36, 1] }}
          className="pointer-events-none absolute inset-x-0 top-0 z-10 h-[2px] origin-center"
          style={{
            background:
              'linear-gradient(90deg, transparent 5%, var(--accent) 50%, transparent 95%)',
          }}
        />
      )}
      {backdropStyle === 'corner_watermark' && (
        <motion.div
          aria-hidden="true"
          initial={{ opacity: 0, scale: 0.92 }}
          animate={{ opacity: 0.045, scale: 1 }}
          exit={{ opacity: 0, scale: 0.92 }}
          transition={{ duration: reduce ? 0.12 : 0.34, ease: [0.22, 1, 0.36, 1] }}
          className="pointer-events-none absolute right-14 top-6 z-10 select-none text-[var(--fg)]"
        >
          <ModeIcon size={88} />
        </motion.div>
      )}

      {/* Sleek Floating Mode Control Menu (Plan controls dock inside ComposerActionDrawer when enabled) */}
      {showFloatingBar ? (
      <motion.div
        role="status"
        aria-label={`${modeLabel} controls`}
        data-mode-menu={modeKind}
        initial={
          reduce
            ? { opacity: 0 }
            : { opacity: 0, y: -10, scale: 0.95, filter: 'blur(4px)' }
        }
        animate={{ opacity: 1, y: 0, scale: 1, filter: 'blur(0px)' }}
        exit={
          reduce
            ? { opacity: 0 }
            : { opacity: 0, y: -8, scale: 0.95, filter: 'blur(4px)' }
        }
        transition={{ duration: reduce ? 0.12 : 0.28, ease: [0.22, 1, 0.36, 1] }}
        className={cn(
          'pointer-events-auto absolute z-20 flex max-w-[calc(100%-2rem)] items-center gap-2',
          inlinePreview ? PREVIEW_POSITION_CLASS[menuPos] : MENU_POSITION_CLASS[menuPos],
          MENU_SHELL_CLASS[menuStyle] || MENU_SHELL_CLASS.minimal_chip,
          chromeOverride,
        )}
      >
        <span className="inline-flex shrink-0 items-center gap-1.5 font-mono text-[11px] font-medium text-[var(--fg)]">
          <ModeIcon size={12.5} style={{ color: 'var(--accent)' }} />
          <span>{modeLabel}</span>
        </span>

        {isDetailed && (
          <span className="hidden text-[11px] text-[var(--muted)] sm:inline">
            · {modeHint}
          </span>
        )}

        {!isCompact && (
          <span aria-hidden="true" className="h-3 w-px shrink-0 bg-[var(--border)]" />
        )}

        {/* Mode-specific compact controls */}
        {modeKind === 'temp' && (
          <div className="flex shrink-0 items-center gap-1">
            {!isCompact && onPromoteTemporary && (
              <button
                type="button"
                onClick={onPromoteTemporary}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--accent)]"
              >
                <Bookmark size={10.5} />
                <span>Save</span>
              </button>
            )}
            {onExitTemporary && (
              <button
                type="button"
                onClick={onExitTemporary}
                aria-label="Exit Temporary Chat"
                className="inline-flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
              >
                <X size={11.5} />
                {!isCompact && <span>Exit</span>}
              </button>
            )}
          </div>
        )}

        {modeKind === 'plan' && onApprovePlan && (
          <div className="flex shrink-0 items-center gap-1">
            {!isCompact && (
              <button
                type="button"
                disabled={isRunning}
                onClick={() => onApprovePlan('autonomous')}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 py-0.5 font-mono text-[10.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-45"
              >
                <Play size={10} />
                <span>Approve &amp; Execute</span>
              </button>
            )}
            <button
              type="button"
              disabled={isRunning}
              onClick={() => onApprovePlan('balanced')}
              aria-label="Exit Plan Mode"
              className="inline-flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-45"
            >
              <X size={11.5} />
              {!isCompact && <span>Exit</span>}
            </button>
          </div>
        )}

        {modeKind === 'subagent' && onReturnToParent && (
          <button
            type="button"
            onClick={onReturnToParent}
            className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--card)]/85 px-2 py-0.5 font-mono text-[10.5px] text-[var(--fg)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--accent)]"
          >
            <ArrowLeft size={10.5} />
            {!isCompact && <span>Parent</span>}
          </button>
        )}
      </motion.div>
      ) : null}
        </motion.div>
      ) : null}
    </AnimatePresence>
  )
}
