/**
 * Interactive Foundation & Primitive Studio Previews powered by the official
 * `@beui/*` component kit (`alert`, `animated-badge`, `animated-toast-stack`,
 * `checkbox`, `loader`, `popover`, `popover-morph`, `smooth-scroll`,
 * `scroll-reveal`, `tabs`, `expandable-tabs`).
 *
 * Every preview strictly inherits Zenko's global 60/30/10 theme, global icon pack,
 * and independent per-component Border, Radius (Corners), and Background overrides.
 */
import { useState, type ReactNode } from 'react'
import { Activity, Bell, Check, Layers, Settings, Sparkles } from 'lucide-react'
import type { UiCustomization } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'
import {
  Alert as BeuiAlert,
  AlertContent as BeuiAlertContent,
  AlertDescription as BeuiAlertDescription,
  AlertIcon as BeuiAlertIcon,
  AlertTitle as BeuiAlertTitle,
} from '@/components/beui-kit/components/motion/alert'
import { AnimatedBadge as BeuiAnimatedBadge, type AnimatedBadgeStatus } from '@/components/beui-kit/components/motion/animated-badge'
import { AnimatedToastStack as BeuiAnimatedToastStack } from '@/components/beui-kit/components/motion/animated-toast-stack'
import { Checkbox as BeuiCheckbox } from '@/components/beui-kit/components/motion/checkbox'
import { Loader as BeuiLoader, type LoaderVariant as BeuiLoaderVariant } from '@/components/beui-kit/components/motion/loader'
import {
  TransitionsMatrixLoader,
  type MatrixVariant,
} from '@/components/transitions/TransitionsPack'
import {
  resolveThinkingLoaderColors,
  resolveThinkingOrbState,
} from '@/components/chat/ThinkingActivityKit'
import { BoardUiChip } from '@/components/boardui/BoardUiKit'
import { HalaskaOrb } from '@/components/halaska/halaska-kit'
import {
  LibrariesMetalBadge,
  LibrariesThinkingOrb,
  type ThinkingOrbState,
} from '@/components/libraries/LibrariesDevKit'
import { AiCssOrb } from '@/components/aicss/AiCssKit'
import { PixelLoader as EaseUiPixelLoader } from '@/components/easeui/pixel-loader'
import {
  Popover as BeuiPopover,
  PopoverContent as BeuiPopoverContent,
  PopoverTrigger as BeuiPopoverTrigger,
} from '@/components/beui-kit/components/motion/popover'
import {
  MorphPopover as BeuiMorphPopover,
  MorphPopoverContent as BeuiMorphPopoverContent,
  MorphPopoverTrigger as BeuiMorphPopoverTrigger,
} from '@/components/beui-kit/components/motion/popover-morph'
import { SmoothScroll as BeuiSmoothScroll } from '@/components/beui-kit/components/motion/smooth-scroll'
import { ScrollReveal as BeuiScrollReveal } from '@/components/beui-kit/components/motion/scroll-reveal'
import {
  Tabs as BeuiTabs,
  TabsContent as BeuiTabsContent,
  TabsList as BeuiTabsList,
  TabsTrigger as BeuiTabsTrigger,
} from '@/components/beui-kit/components/motion/tabs'
import { ExpandableTabs as BeuiExpandableTabs } from '@/components/beui-kit/components/motion/expandable-tabs'

function AnimatedBadgePreview({ ui }: { ui: UiCustomization }) {
  const style = ui.surface.badge_style || 'beui_animated_badge'
  const chrome = resolveComponentChrome(ui.components.chat_page, 'animated_badge')
  const [status, setStatus] = useState<AnimatedBadgeStatus>('success')
  const states: AnimatedBadgeStatus[] = ['neutral', 'loading', 'success', 'warning', 'danger']

  return (
    <div className="flex w-full max-w-[540px] flex-col items-center gap-4">
      <div className="flex flex-wrap items-center justify-center gap-2.5">
        {style === 'boardui_chip' ? (
          <>
            <BoardUiChip label="Verified" icon={<Sparkles className="size-3.5" />} selected className={chrome} />
            <BoardUiChip label="Indexing" tone="accent" className={chrome} />
            <BoardUiChip label="28 MB RAM" tone="subtle" className={chrome} onRemove={() => {}} />
          </>
        ) : style === 'libraries_metal_fx' ? (
          <>
            <LibrariesMetalBadge preset="chromatic" className={chrome}>
              <Sparkles className="size-3" /> Verified
            </LibrariesMetalBadge>
            <LibrariesMetalBadge preset="silver" className={chrome}>
              28 MB RAM
            </LibrariesMetalBadge>
            <LibrariesMetalBadge preset="gold" className={chrome}>
              Pro
            </LibrariesMetalBadge>
          </>
        ) : style === 'beui_animated_badge' ? (
          <>
            <BeuiAnimatedBadge status={status} className={chrome}>
              {status === 'loading'
                ? 'Syncing…'
                : status === 'success'
                  ? 'Verified'
                  : status === 'warning'
                    ? 'Rate Limited'
                    : status === 'danger'
                      ? 'Failed'
                      : 'Idle'}
            </BeuiAnimatedBadge>
            <BeuiAnimatedBadge status="loading" size="sm" className={chrome}>
              Indexing
            </BeuiAnimatedBadge>
            <BeuiAnimatedBadge status="success" size="sm" className={chrome}>
              28 MB RAM
            </BeuiAnimatedBadge>
          </>
        ) : style === 'accent_outline' ? (
          <>
            <span
              className={cn(
                'inline-flex items-center gap-1.5 rounded-full border border-[var(--accent)] px-2.5 py-1 text-xs font-medium text-[var(--accent)]',
                chrome,
              )}
            >
              <Sparkles className="size-3" /> Verified
            </span>
            <span
              className={cn(
                'inline-flex items-center gap-1.5 rounded-full border border-[var(--border-strong)] px-2.5 py-1 text-xs font-medium text-[var(--fg)]',
                chrome,
              )}
            >
              28 MB RAM
            </span>
          </>
        ) : (
          <>
            <span
              className={cn(
                'inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-xs font-medium text-[var(--fg)]',
                chrome,
              )}
            >
              Verified
            </span>
            <span
              className={cn(
                'inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 py-1 text-xs text-[var(--muted)]',
                chrome,
              )}
            >
              28 MB RAM
            </span>
          </>
        )}
      </div>

      {style === 'beui_animated_badge' ? (
        <div className="flex flex-wrap items-center justify-center gap-1.5">
          {states.map((st) => (
            <button
              key={st}
              type="button"
              onClick={() => setStatus(st)}
              className={cn(
                'cursor-pointer rounded-md border px-2 py-0.5 font-mono text-[11px] transition-colors',
                status === st
                  ? 'border-[var(--accent)] bg-[var(--accent)]/15 text-[var(--fg)]'
                  : 'border-[var(--border)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              {st}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  )
}

function CheckboxPreview({ ui }: { ui: UiCustomization }) {
  const style = ui.surface.checkbox_style || 'beui_checkbox'
  const chrome = resolveComponentChrome(ui.components.chat_page, 'checkbox')
  const [items, setItems] = useState([
    { id: 'c1', label: 'Enable SQLite WAL checkpointing', checked: true },
    { id: 'c2', label: 'Auto-sweep stale Cargo artifacts', checked: true },
    { id: 'c3', label: 'Require approval for shell_exec', checked: false },
  ])

  const toggle = (id: string, next: boolean) => {
    setItems((prev) => prev.map((it) => (it.id === id ? { ...it, checked: next } : it)))
  }

  return (
    <div className="flex w-full max-w-[540px] flex-col gap-3">
      {items.map((item) => (
        <div key={item.id} className="flex items-center gap-3">
          {style === 'beui_checkbox' ? (
            <BeuiCheckbox
              checked={item.checked}
              onCheckedChange={(v) => toggle(item.id, v)}
              label={item.label}
              className={chrome}
            />
          ) : (
            <label className="flex cursor-pointer items-center gap-2.5 text-sm text-[var(--fg)]">
              <button
                type="button"
                role="checkbox"
                aria-checked={item.checked}
                onClick={() => toggle(item.id, !item.checked)}
                className={cn(
                  'inline-flex size-4 shrink-0 items-center justify-center border transition-colors',
                  style === 'rounded_pill' ? 'rounded-full' : 'rounded-[3px]',
                  item.checked
                    ? 'border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]'
                    : 'border-[var(--border-strong)] bg-[var(--card)]',
                  chrome,
                )}
              >
                {item.checked ? <Check className="size-3" /> : null}
              </button>
              <span>{item.label}</span>
            </label>
          )}
        </div>
      ))}
    </div>
  )
}

const TRANSITIONS_MATRIX_LOADERS: Readonly<Record<string, MatrixVariant>> = {
  transitions_matrix_scan: 'scan',
  transitions_matrix_twinkle: 'twinkle',
  transitions_matrix_orbit: 'orbit',
  transitions_matrix_pulse: 'pulse',
}

function LoaderPreview({ ui }: { ui: UiCustomization }) {
  const variant = ui.components.chat_page.loader_variant || 'transitions_matrix_scan'
  const matrixVariant = TRANSITIONS_MATRIX_LOADERS[variant]
  const rounded = ui.components.chat_page.chatcn_matrix_rounded !== false
  const dotColors = resolveThinkingLoaderColors(ui.components.chat_page)
  const chrome = resolveComponentChrome(ui.components.chat_page, 'loader', {
    padIfStyled: 'px-4 py-3',
  })

  const orbState = resolveThinkingOrbState('thinking', ui.components.chat_page.thinking_orb_state)

  return (
    <div className="flex w-full max-w-[540px] flex-col items-center gap-4">
      <div className="font-mono text-[11px] text-[var(--muted)]">
        Active Loader: <span style={{ color: 'var(--accent)' }}>{variant}</span>
      </div>
      <div className={cn('inline-flex items-center gap-4 rounded-lg border border-[var(--border)] bg-[var(--card)] px-5 py-3', chrome)}>
        {variant === 'aicss_orb' ? (
          <AiCssOrb size={24} color={dotColors.active} />
        ) : variant === 'easeui_pixel_loader' ? (
          <span style={{ color: dotColors.active }}>
            <EaseUiPixelLoader label="" />
          </span>
        ) : variant === 'libraries_thinking_orb' ? (
          <LibrariesThinkingOrb
            state={orbState}
            size={24}
            color={dotColors.active}
            baseColor={dotColors.base}
          />
        ) : variant === 'halaska_orb' ? (
          <HalaskaOrb size={24} variant="orbit" color={dotColors.active} baseColor={dotColors.base} />
        ) : matrixVariant ? (
          <span
            style={{
              ['--matrix-base' as string]: dotColors.base,
              ['--matrix-active' as string]: dotColors.active,
            }}
          >
            <TransitionsMatrixLoader variant={matrixVariant} rounded={rounded} />
          </span>
        ) : (
          <BeuiLoader variant={variant as BeuiLoaderVariant} size={22} color={dotColors.active} />
        )}
        <div className="flex flex-col">
          <span className="text-sm font-medium text-[var(--fg)]">Zenko is thinking</span>
          <span className="font-mono text-[11px] text-[var(--muted)]">
            {variant === 'aicss_orb'
              ? 'AICSS pure-CSS swirling plasma orb'
              : variant === 'easeui_pixel_loader'
                ? 'EaseUI crisp pixel-grid loader'
                : variant === 'libraries_thinking_orb'
                  ? `Libraries.dev ThinkingOrb · ${orbState}`
                  : variant === 'halaska_orb'
                    ? 'Halaska concentric orbital ring'
                    : matrixVariant
                      ? 'Transitions.dev 4×4 Matrix Dot Loader'
                      : '60fps kinetic micro-loader'}
          </span>
        </div>
      </div>
    </div>
  )
}

export function BeuiTabsPreview({
  ui,
  variant,
  value,
  onValueChange,
}: {
  ui: UiCustomization
  variant: 'beui_tabs' | 'beui_expandable_tabs'
  value: string
  onValueChange: (v: string) => void
}) {
  const chrome = resolveComponentChrome(ui.components.chat_page, 'tabs')

  if (variant === 'beui_expandable_tabs') {
    return (
      <BeuiExpandableTabs
        value={value}
        onValueChange={(next) => {
          if (next) onValueChange(next)
        }}
        className={chrome}
        items={[
          {
            id: 'overview',
            label: 'Overview',
            icon: <Layers className="size-4" />,
            content: <p className="text-xs text-[var(--muted)]">Workspace overview &amp; telemetry summary.</p>,
          },
          {
            id: 'activity',
            label: 'Activity',
            icon: <Activity className="size-4" />,
            content: <p className="text-xs text-[var(--muted)]">Live tool calls, subagents, and checkpoints.</p>,
          },
          {
            id: 'settings',
            label: 'Settings',
            icon: <Settings className="size-4" />,
            content: <p className="text-xs text-[var(--muted)]">Providers, ZMode, and execution policies.</p>,
          },
        ]}
      />
    )
  }

  return (
    <BeuiTabs value={value} onValueChange={onValueChange} className={cn('w-full', chrome)}>
      <BeuiTabsList>
        <BeuiTabsTrigger value="overview">Overview</BeuiTabsTrigger>
        <BeuiTabsTrigger value="activity">Activity</BeuiTabsTrigger>
        <BeuiTabsTrigger value="settings">Settings</BeuiTabsTrigger>
      </BeuiTabsList>
      <BeuiTabsContent value="overview" className="pt-2 text-xs text-[var(--muted)]">
        Workspace overview &amp; live telemetry summary.
      </BeuiTabsContent>
      <BeuiTabsContent value="activity" className="pt-2 text-xs text-[var(--muted)]">
        Live tool calls, subagents, and workspace checkpoints.
      </BeuiTabsContent>
      <BeuiTabsContent value="settings" className="pt-2 text-xs text-[var(--muted)]">
        Providers, ZMode profiles, and execution policy.
      </BeuiTabsContent>
    </BeuiTabs>
  )
}

export function BeuiAlertPreview({ ui }: { ui: UiCustomization }) {
  const chrome = resolveComponentChrome(ui.components.chat_page, 'alert')
  return (
    <div className="flex w-full max-w-[540px] flex-col gap-2.5">
      <BeuiAlert variant="info" className={chrome}>
        <BeuiAlertIcon />
        <BeuiAlertContent>
          <BeuiAlertTitle>Workspace synced</BeuiAlertTitle>
          <BeuiAlertDescription>
            All 28 BeUI components inherit your active 60/30/10 theme tokens.
          </BeuiAlertDescription>
        </BeuiAlertContent>
      </BeuiAlert>
      <BeuiAlert variant="success" className={chrome}>
        <BeuiAlertIcon />
        <BeuiAlertContent>
          <BeuiAlertTitle>Build verified</BeuiAlertTitle>
          <BeuiAlertDescription>Zero warnings across WebUI and Rust workspace.</BeuiAlertDescription>
        </BeuiAlertContent>
      </BeuiAlert>
    </div>
  )
}

export function BeuiToastStackPreview({ ui }: { ui: UiCustomization }) {
  const chrome = resolveComponentChrome(ui.components.chat_page, 'toast')
  const [toasts, setToasts] = useState([
    {
      id: 't1',
      title: 'Session restored',
      description: 'Returned cleanly to your previous conversation.',
      status: 'success' as const,
    },
    {
      id: 't2',
      title: 'Knowledge Graph updated',
      description: 'Indexed 14 new links across skills & memories.',
      status: 'info' as const,
    },
  ])

  return (
    <div className="flex w-full max-w-[540px] flex-col items-center gap-3">
      <div className="flex w-full items-center justify-between font-mono text-[11px] text-[var(--muted)]">
        <span>BeUI Animated Toast Stack · placement: {ui.surface.toast_position || 'bottom_right'}</span>
        <button
          type="button"
          onClick={() =>
            setToasts((prev) => [
              ...prev.slice(-2),
              {
                id: `t-${Date.now()}`,
                title: 'Notification pushed',
                description: 'Hover stack to expand or swipe to dismiss.',
                status: 'info' as const,
              },
            ])
          }
          className="cursor-pointer rounded-md border border-[var(--border)] px-2 py-0.5 text-[var(--fg)] hover:border-[var(--accent)]"
        >
          + Push toast
        </button>
      </div>
      <div className={cn('relative flex min-h-[108px] w-full items-center justify-center', chrome)}>
        <BeuiAnimatedToastStack
          toasts={toasts}
          onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
          className="!static !inset-auto !transform-none w-full max-w-[360px]"
        />
      </div>
    </div>
  )
}

export function BeuiPopoverPreview({
  ui,
  mode,
}: {
  ui: UiCustomization
  mode: 'beui_popover' | 'beui_popover_morph'
}) {
  const chrome = resolveComponentChrome(ui.components.chat_page, 'popover')
  return (
    <div className="flex w-full max-w-[540px] flex-col items-center gap-3">
      <div className="font-mono text-[11px] text-[var(--muted)]">
        Click button to preview <span style={{ color: 'var(--accent)' }}>{mode}</span>
      </div>
      {mode === 'beui_popover_morph' ? (
        <BeuiMorphPopover>
          <BeuiMorphPopoverTrigger>
            <button
              type="button"
              className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--card)] px-3.5 py-2 text-xs font-medium text-[var(--fg)] hover:border-[var(--accent)]"
            >
              <Bell className="size-3.5 text-[var(--accent)]" />
              Open Morph Popover
            </button>
          </BeuiMorphPopoverTrigger>
          <BeuiMorphPopoverContent className={cn('w-64 p-3', chrome)}>
            <div className="text-xs font-medium text-[var(--fg)]">BeUI Morph Popover</div>
            <p className="mt-1 text-[11.5px] leading-relaxed text-[var(--muted)]">
              Smooth shared-layout morph directly from the trigger into the floating surface.
            </p>
          </BeuiMorphPopoverContent>
        </BeuiMorphPopover>
      ) : (
        <BeuiPopover>
          <BeuiPopoverTrigger>
            <button
              type="button"
              className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--card)] px-3.5 py-2 text-xs font-medium text-[var(--fg)] hover:border-[var(--accent)]"
            >
              <Sparkles className="size-3.5 text-[var(--accent)]" />
              Open BeUI Popover
            </button>
          </BeuiPopoverTrigger>
          <BeuiPopoverContent className={cn('w-64 p-3', chrome)}>
            <div className="text-xs font-medium text-[var(--fg)]">BeUI Floating Popover</div>
            <p className="mt-1 text-[11.5px] leading-relaxed text-[var(--muted)]">
              Anchored spring popover inheriting your theme border, radius, and background overrides.
            </p>
          </BeuiPopoverContent>
        </BeuiPopover>
      )}
    </div>
  )
}

export function BeuiScrollEffectPreview({
  ui,
  kind,
}: {
  ui: UiCustomization
  kind: 'beui_smooth_scroll' | 'beui_scroll_reveal'
}) {
  const chrome = resolveComponentChrome(ui.components.chat_page, 'scroll_container')
  return (
    <div className="flex w-full max-w-[580px] flex-col gap-2.5">
      <div className="flex items-center justify-between font-mono text-[11px] text-[var(--muted)]">
        <span>
          active: <span style={{ color: 'var(--accent)' }}>{kind}</span>
        </span>
        <span>scrollbar: {ui.surface.scrollbar_style || 'accent_thin'}</span>
      </div>
      <BeuiSmoothScroll
        root={false}
        className={cn(
          'max-h-40 overflow-y-auto rounded-xl border border-[var(--border)] bg-[var(--surface)]/75 p-4 text-[12.5px] leading-relaxed text-[var(--fg)]/88',
          chrome,
        )}
      >
        <div className="flex flex-col gap-3">
          {kind === 'beui_scroll_reveal' ? (
            <>
              <BeuiScrollReveal y={10} blur={4}>
                <p>Scroll Reveal enters each block with a calm blur-and-lift transition.</p>
              </BeuiScrollReveal>
              <BeuiScrollReveal y={10} blur={4} delay={0.08}>
                <p className="text-[var(--muted)]">
                  Native Rust 24/7 daemon with SQLite WAL, mimalloc, rustls, and bounded Tokio workers.
                </p>
              </BeuiScrollReveal>
              <BeuiScrollReveal y={10} blur={4} delay={0.14}>
                <p className="font-mono text-[11.5px]" style={{ color: 'var(--accent)' }}>
                  --&gt; AGENT ok 1.1s · 28.4 MB VmRSS
                </p>
              </BeuiScrollReveal>
            </>
          ) : (
            <>
              <p>
                <strong>BeUI Smooth Scroll</strong> applies Lenis inertia scrolling cleanly inside
                this container without blocking native trackpad gestures.
              </p>
              <p className="text-[var(--muted)]">
                Zero Node.js at runtime — the entire React + Tailwind WebUI compiles and embeds
                directly via rust-embed.
              </p>
              <p className="text-[var(--muted)]">
                Custom Border, Corner Radius, and Background overrides apply directly to this frame.
              </p>
              <p className="font-mono text-[11.5px]" style={{ color: 'var(--accent)' }}>
                --&gt; SMOOTH SCROLL active · 60fps
              </p>
            </>
          )}
        </div>
      </BeuiSmoothScroll>
    </div>
  )
}

export function renderBeuiFoundationPreview(
  previewKey: string,
  ui: UiCustomization,
): ReactNode | null {
  const MAP: Record<string, () => ReactNode> = {
    beui_animated_badge: () => <AnimatedBadgePreview ui={ui} />,
    beui_checkbox: () => <CheckboxPreview ui={ui} />,
    beui_loader: () => <LoaderPreview ui={ui} />,
  }
  const fn = MAP[previewKey]
  return fn ? fn() : null
}
