'use client'

import { memo, type CSSProperties, type ReactNode } from 'react'
import { Pencil, Search, Sparkles, Wrench } from 'lucide-react'
import type { ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'
import {
  TransitionsMatrixLoader,
  TransitionsThinkingStates,
  type MatrixVariant,
} from '@/components/transitions/TransitionsPack'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { formatChatcnDuration, useChatcnElapsed } from '@/hooks/use-chatcn-elapsed'
import { ThinkingShimmer as BeuiThinkingShimmer } from '@/components/beui-kit/components/agents/loading-states/thinking-shimmer'
import { AgentProgress as BeuiAgentProgress } from '@/components/beui-kit/components/agents/loading-states/agent-progress'
import {
  Loader as BeuiLoader,
  type LoaderVariant as BeuiLoaderVariant,
} from '@/components/beui-kit/components/motion/loader'
import { AiElementsShimmer } from '@/components/ai-elements'
import { UiStacksThinkingState } from '@/components/uistacks'
import { HalaskaOrb } from '@/components/halaska/halaska-kit'
import {
  LibrariesThinkingOrb,
  type ThinkingOrbState,
} from '@/components/libraries/LibrariesDevKit'
import { AiStatus as RareUiAiStatus } from '@/components/rareui/ai-status'
import { AiCssOrb } from '@/components/aicss/AiCssKit'
import { PixelLoader as EaseUiPixelLoader } from '@/components/easeui/pixel-loader'
import { ThinkingIndicator as AuiThinkingIndicator } from '@/components/assistant-ui/elements/thinking-indicator'
import { GenerationLoader as AuiGenerationLoader } from '@/components/assistant-ui/elements/loading-state'
import { RunActivity as AuiRunActivity } from '@/components/assistant-ui/elements/run-activity'
import { BeuiProThinkingLoader } from '@/components/beui-pro'
import KokonutAILoading from '@/components/kokonutui/ai-loading'
import { UiStacksGenerationProgress } from '@/components/uistacks'
import { BeautifulUiThinkingState } from '@/components/beautifului/BeautifulUiKit'

/**
 * Separated, modular Thinking Animation, Loading Bar/Dot Loader, and Live State Animation kit.
 *
 * Three independent customizable pillars:
 * 1. `ThinkingLoaderGlyph` — Transitions.dev Matrix Dot Loader (scan/twinkle/orbit/pulse),
 *    animated progress bars (sliding/breathing/segmented), or BeUI loaders — toggleable ON/OFF.
 * 2. `ThinkingAnimationRow` — Thinking label animation style (Shimmer, Timer, Transitions.dev
 *    Thinking States, BeUI Shimmer, Soft Pulse, Caret Motif) paired with optional `ThinkingLoaderGlyph`.
 * 3. `LiveStateStatusRow` — Live phase transitions (`Thinking` / `Searching` / `Working` / `Writing`)
 *    powered by Transitions.dev Thinking States, ChatCN Shimmer, Badge, BeUI AgentProgress, or Live Bar.
 */

const LOADER_SPEED_MS: Readonly<Record<string, number>> = {
  fast: 800,
  normal: 1200,
  calm: 1800,
}

const MATRIX_STYLE_MAP: Readonly<Record<string, MatrixVariant>> = {
  matrix_scan: 'scan',
  matrix_twinkle: 'twinkle',
  matrix_orbit: 'orbit',
  matrix_pulse: 'pulse',
}

const BEUI_LOADER_STYLE_MAP: Readonly<Record<string, BeuiLoaderVariant>> = {
  beui_dot_matrix: 'dot-matrix',
  beui_bars: 'bars',
  beui_dots: 'dots',
  beui_helix: 'helix',
  beui_spinner: 'spinner',
}

const LOADER_DOT_PALETTES: Readonly<Record<string, { active: string; base: string }>> = {
  theme_accent: {
    active: 'var(--accent)',
    base: 'color-mix(in srgb, var(--muted) 32%, transparent)',
  },
  foreground: {
    active: 'var(--fg)',
    base: 'color-mix(in srgb, var(--fg) 22%, transparent)',
  },
  muted: {
    active: 'var(--muted)',
    base: 'color-mix(in srgb, var(--muted) 22%, transparent)',
  },
  dual_contrast: {
    active: 'var(--accent)',
    base: 'color-mix(in srgb, var(--fg) 30%, transparent)',
  },
  emerald: {
    active: '#10b981',
    base: 'rgba(16, 185, 129, 0.24)',
  },
  cyan: {
    active: '#06b6d4',
    base: 'rgba(6, 182, 212, 0.24)',
  },
  amber: {
    active: '#f59e0b',
    base: 'rgba(245, 158, 11, 0.24)',
  },
}

export function resolveThinkingLoaderColors(chatSlot?: ComponentSlots['chat_page']): {
  active: string
  base: string
} {
  const tone = chatSlot?.chatcn_thinking_loader_dot_tone || 'theme_accent'
  const palette = LOADER_DOT_PALETTES[tone] || LOADER_DOT_PALETTES.theme_accent
  return {
    active: chatSlot?.chatcn_thinking_loader_active_color?.trim() || palette.active,
    base: chatSlot?.chatcn_thinking_loader_base_color?.trim() || palette.base,
  }
}

export const DEFAULT_THINKING_CYCLE_STATES: readonly string[] = [
  'Thinking…',
  'Analyzing context…',
  'Evaluating next step…',
]

export const DEFAULT_AGENT_STATE_CYCLE: readonly string[] = [
  'Thinking',
  'Searching workspace',
  'Working on changes',
  'Writing response',
]

export type AgentLivePhase = 'thinking' | 'searching' | 'working' | 'writing'

export const AGENT_PHASE_META: Readonly<Record<AgentLivePhase, { label: string; icon: typeof Pencil }>> = {
  thinking: { label: 'Thinking', icon: Sparkles },
  searching: { label: 'Searching', icon: Search },
  working: { label: 'Working', icon: Wrench },
  writing: { label: 'Writing', icon: Pencil },
}

const PHASE_TO_ORB_STATE: Readonly<Record<AgentLivePhase, ThinkingOrbState>> = {
  thinking: 'breathing',
  searching: 'searching',
  working: 'working',
  writing: 'composing',
}

export const ThinkingLoaderGlyph = memo(function ThinkingLoaderGlyph({
  chatSlot,
  forceShow = false,
  className,
}: {
  chatSlot: ComponentSlots['chat_page']
  forceShow?: boolean
  className?: string
}) {
  const show = forceShow || chatSlot.chatcn_thinking_show_loader !== false
  const style = chatSlot.chatcn_thinking_loader_style || 'matrix_scan'
  if (!show || style === 'none') return null

  const cycleMs = LOADER_SPEED_MS[chatSlot.chatcn_thinking_loader_speed || 'normal'] ?? 1200
  const rounded = chatSlot.chatcn_matrix_rounded !== false
  const dotColors = resolveThinkingLoaderColors(chatSlot)
  const loaderChrome = resolveComponentChrome(chatSlot, 'thinking_loader', {
    padIfStyled: 'px-1.5 py-1',
  })

  const matrixVariant = MATRIX_STYLE_MAP[style]
  if (matrixVariant) {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        data-dot-tone={chatSlot.chatcn_thinking_loader_dot_tone || 'theme_accent'}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={
          {
            '--matrix-cycle': `${cycleMs}ms`,
            '--matrix-base': dotColors.base,
            '--matrix-active': dotColors.active,
          } as CSSProperties
        }
      >
        <TransitionsMatrixLoader variant={matrixVariant} rounded={rounded} cycleMs={cycleMs} />
      </span>
    )
  }

  if (style === 'bar_indeterminate') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        aria-hidden="true"
        className={cn(
          'relative inline-flex h-1.5 w-14 shrink-0 overflow-hidden rounded-full',
          loaderChrome,
          className,
        )}
        style={
          {
            '--zenko-loader-cycle': `${cycleMs}ms`,
            backgroundColor: dotColors.base,
          } as CSSProperties
        }
      >
        <span
          className="zenko-bar-indeterminate block h-full w-6 rounded-full"
          style={{ backgroundColor: dotColors.active }}
        />
      </span>
    )
  }

  if (style === 'bar_pulse') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        aria-hidden="true"
        className={cn(
          'inline-flex h-1 w-12 shrink-0 items-center overflow-hidden rounded-full',
          loaderChrome,
          className,
        )}
        style={
          {
            '--zenko-loader-cycle': `${cycleMs}ms`,
            backgroundColor: dotColors.base,
          } as CSSProperties
        }
      >
        <span
          className="zenko-bar-pulse block h-full w-full origin-center rounded-full"
          style={{ backgroundColor: dotColors.active }}
        />
      </span>
    )
  }

  if (style === 'bar_segmented') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        aria-hidden="true"
        className={cn('inline-flex shrink-0 items-center gap-1', loaderChrome, className)}
        style={{ '--zenko-loader-cycle': `${cycleMs}ms` } as CSSProperties}
      >
        {[0, 1, 2, 3].map((i) => (
          <span
            key={i}
            className="zenko-bar-seg block h-1.5 w-2.5 rounded-full"
            style={{
              backgroundColor: dotColors.active,
              animationDelay: `${Math.round((cycleMs / 4) * i)}ms`,
            }}
          />
        ))}
      </span>
    )
  }

  const speedMult =
    chatSlot.chatcn_thinking_loader_speed === 'fast'
      ? 1.5
      : chatSlot.chatcn_thinking_loader_speed === 'calm'
        ? 0.65
        : 1

  if (style === 'libraries_thinking_orb') {
    const orbState = (chatSlot.thinking_orb_state || 'working') as ThinkingOrbState
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <LibrariesThinkingOrb
          state={orbState}
          size={20}
          speed={speedMult}
          color={dotColors.active}
          baseColor={dotColors.base}
        />
      </span>
    )
  }

  if (style === 'aicss_orb') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <AiCssOrb size={18} color={dotColors.active} />
      </span>
    )
  }

  if (style === 'easeui_pixel_loader') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <EaseUiPixelLoader label="" />
      </span>
    )
  }

  if (style === 'aui_loading_dots' || style === 'aui_loading_squares') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <AuiGenerationLoader
          label=""
          tick={0}
          inline
          variant={style === 'aui_loading_squares' ? 'squares' : 'dots'}
        />
      </span>
    )
  }

  if (style === 'beui_pro_thinking') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <BeuiProThinkingLoader label="" active />
      </span>
    )
  }

  if (style === 'kokonut_loading') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <KokonutAILoading label="" active />
      </span>
    )
  }

  if (style === 'chatcn_motif') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        aria-hidden="true"
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <span
          className="block size-2.5 rounded-[2.5px] animate-pulse"
          style={{
            backgroundColor: dotColors.active,
            boxShadow: `0 0 8px color-mix(in srgb, ${dotColors.active} 45%, transparent)`,
            animationDuration: `${cycleMs}ms`,
          }}
        />
      </span>
    )
  }

  if (style === 'orbital_ring') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        aria-hidden="true"
        className={cn('relative inline-flex size-4 shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <span
          className="zenko-loader-orbital absolute inset-0 rounded-full border-[1.75px] border-transparent"
          style={{
            borderTopColor: dotColors.active,
            borderRightColor: dotColors.base,
            animationDuration: `${Math.max(550, Math.round(cycleMs * 0.85))}ms`,
          }}
        />
        <span
          className="size-1 rounded-full"
          style={{ backgroundColor: dotColors.active }}
        />
      </span>
    )
  }

  if (style === 'halaska_orb') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <HalaskaOrb
          size={18}
          variant="orbit"
          color={dotColors.active}
          baseColor={dotColors.base}
        />
      </span>
    )
  }

  if (style === 'beui_progress') {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="beui_progress"
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <BeuiAgentProgress
          hideLabel
          showElapsed
          initialSeconds={1.2}
          className="gap-1.5 text-[11px] text-current"
        />
      </span>
    )
  }

  const beuiVar = BEUI_LOADER_STYLE_MAP[style]
  if (beuiVar) {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <BeuiLoader variant={beuiVar} size={15} color={dotColors.active} />
      </span>
    )
  }

  return null
})

export const ThinkingAnimationRow = memo(function ThinkingAnimationRow({
  label = 'Thinking',
  states,
  startedAt,
  chatSlot,
  className,
}: {
  label?: string
  states?: readonly string[]
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  className?: string
}) {
  const rawVariant = chatSlot.chatcn_thinking_variant || 'label'
  const thinkingChrome = resolveComponentChrome(chatSlot, 'thinking_indicator', {
    padIfStyled: 'px-2.5 py-1',
  })
  const showLoader = chatSlot.chatcn_thinking_show_loader !== false
  const loaderNode = showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} /> : null

  const RENDERERS: Record<string, () => ReactNode> = {
    aicss_thinking_reasoning: () => {
      const dotColors = resolveThinkingLoaderColors(chatSlot)
      return (
        <div
          data-slot="thinking-indicator"
          data-variant="aicss_thinking_reasoning"
          className={cn(
            'inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/75 px-3 py-1 text-[13px]',
            thinkingChrome,
            className,
          )}
        >
          <AiCssOrb size={15} color={dotColors.active} />
          <span className="aicss-shimmer-label font-medium">{label}…</span>
        </div>
      )
    },
    aicss_orb: () => {
      const dotColors = resolveThinkingLoaderColors(chatSlot)
      return (
        <AiCssOrb
          size={18}
          color={dotColors.active}
          pill
          label={label}
          className={cn(thinkingChrome, className)}
        />
      )
    },
    aui_thinking_indicator: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="aui_thinking_indicator"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        <AuiThinkingIndicator label={label} />
      </div>
    ),
    easeui_pixel_loader: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="easeui_pixel_loader"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        <EaseUiPixelLoader label={label} showElapsed />
      </div>
    ),
    beui_pro_thinking: () => (
      <BeuiProThinkingLoader
        label={`${label}…`}
        active
        className={cn(thinkingChrome, className)}
      />
    ),
    kokonut_loading: () => (
      <KokonutAILoading
        label={`${label}…`}
        active
        className={cn(thinkingChrome, className)}
      />
    ),
    beautifului_thinking_state: () => (
      <BeautifulUiThinkingState
        mode="steps"
        label={label}
        streaming={true}
        defaultOpen={false}
        rows={[{ primary: 'Analyzing workspace context…', done: false }]}
        className={cn(thinkingChrome, className)}
      />
    ),
    transitions_thinking_states: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="transitions_thinking_states"
        className={cn('inline-flex items-center gap-2.5 text-[13.5px]', thinkingChrome, className)}
      >
        {loaderNode}
        <TransitionsThinkingStates
          label={label}
          states={states && states.length > 1 ? states : DEFAULT_THINKING_CYCLE_STATES}
          showBuiltInLoader={false}
        />
      </div>
    ),
    uistacks_thinking_state: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="uistacks_thinking_state"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        {loaderNode}
        <UiStacksThinkingState active={true} label={label} />
      </div>
    ),
    halaska_orb: () => {
      const dotColors = resolveThinkingLoaderColors(chatSlot)
      return (
        <HalaskaOrb
          size={18}
          variant="orbit"
          pill
          label={label}
          color={dotColors.active}
          baseColor={dotColors.base}
          className={cn(thinkingChrome, className)}
        />
      )
    },
    libraries_thinking_orb: () => {
      const dotColors = resolveThinkingLoaderColors(chatSlot)
      const orbState = (chatSlot.thinking_orb_state || 'working') as ThinkingOrbState
      return (
        <div
          data-slot="thinking-indicator"
          data-variant="libraries_thinking_orb"
          className={cn('inline-flex items-center gap-2.5 text-[13.5px]', thinkingChrome, className)}
        >
          <LibrariesThinkingOrb
            state={orbState}
            size={20}
            color={dotColors.active}
            baseColor={dotColors.base}
          />
          <ShimmerText active={true}>{label}</ShimmerText>
        </div>
      )
    },
    rareui_ai_status: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="rareui_ai_status"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        <RareUiAiStatus state="thinking" label={label} timer={true} shimmer={true} />
      </div>
    ),
    ai_elements_shimmer: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="ai_elements_shimmer"
        className={cn('inline-flex items-center gap-2.5', thinkingChrome, className)}
      >
        {loaderNode}
        <AiElementsShimmer>{label}</AiElementsShimmer>
      </div>
    ),
    beui_shimmer: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="beui_shimmer"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        {loaderNode}
        <BeuiThinkingShimmer>{label}</BeuiThinkingShimmer>
      </div>
    ),
    beui_loader: () => {
      const dotColors = resolveThinkingLoaderColors(chatSlot)
      return (
        <div
          data-slot="thinking-indicator"
          data-variant="beui_loader"
          className={cn('inline-flex items-center gap-2 text-xs text-[var(--muted)]', thinkingChrome, className)}
        >
          {loaderNode ?? <BeuiLoader variant="dot-matrix" size={15} color={dotColors.active} />}
          <BeuiThinkingShimmer>{label}</BeuiThinkingShimmer>
        </div>
      )
    },
    pulse_glow: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="pulse_glow"
        className={cn(
          'inline-flex items-center gap-2 text-[13.5px] font-medium text-[var(--accent)] animate-pulse',
          thinkingChrome,
          className,
        )}
      >
        {loaderNode}
        <span>{label}…</span>
      </div>
    ),
    typewriter_reveal: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="typewriter_reveal"
        className={cn('inline-flex items-center gap-2 text-[13.5px] font-medium text-[var(--fg)]', thinkingChrome, className)}
      >
        {loaderNode}
        <span className="zenko-think-typewriter inline-flex items-center overflow-hidden whitespace-nowrap font-mono text-[13px]">
          {label}…
        </span>
      </div>
    ),
    wave_bounce: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="wave_bounce"
        className={cn('inline-flex items-center gap-2 text-[13.5px] font-medium text-[var(--fg)]/90', thinkingChrome, className)}
      >
        {loaderNode}
        <span className="inline-flex items-baseline" aria-label={`${label}…`}>
          {`${label}…`.split('').map((ch, idx) => (
            <span
              key={idx}
              aria-hidden="true"
              className="zenko-think-wave inline-block"
              style={{ animationDelay: `${idx * 55}ms` }}
            >
              {ch === ' ' ? '\u00A0' : ch}
            </span>
          ))}
        </span>
      </div>
    ),
    blur_focus: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="blur_focus"
        className={cn('inline-flex items-center gap-2 text-[13.5px] font-medium text-[var(--fg)]', thinkingChrome, className)}
      >
        {loaderNode}
        <span className="zenko-think-blur-focus">{label}…</span>
      </div>
    ),
    gradient_accent: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="gradient_accent"
        className={cn('inline-flex items-center gap-2 text-[13.5px] font-semibold', thinkingChrome, className)}
      >
        {loaderNode}
        <span className="zenko-think-gradient-flow">{label}…</span>
      </div>
    ),
  }

  const customRenderer = RENDERERS[rawVariant]
  if (customRenderer) return <>{customRenderer()}</>

  const chatcnVariant: ThinkingIndicatorVariant =
    rawVariant === 'timer' || rawVariant === 'motif' ? rawVariant : 'label'

  return (
    <div
      data-slot="thinking-indicator"
      data-variant={chatcnVariant}
      className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
    >
      {loaderNode}
      <ThinkingIndicator
        active={true}
        variant={chatcnVariant}
        label={label}
        startedAt={startedAt}
        delay={0}
      />
    </div>
  )
})

export const LiveStateStatusRow = memo(function LiveStateStatusRow({
  isRunning,
  phase,
  cycleStates,
  startedAt,
  durationMs,
  chatSlot,
  className,
}: {
  isRunning: boolean
  phase: AgentLivePhase
  cycleStates?: readonly string[]
  startedAt?: number
  durationMs?: number
  chatSlot: ComponentSlots['chat_page']
  className?: string
}) {
  const variant = chatSlot.chatcn_run_status_variant || 'plain'
  const showIcon = chatSlot.chatcn_run_status_show_icon !== false
  const showTimer = chatSlot.chatcn_run_status_show_timer !== false
  const showLoader = chatSlot.chatcn_run_status_show_loader !== false
  const runStatusChrome = resolveComponentChrome(chatSlot, 'run_status', {
    padIfStyled: 'px-2.5 py-1',
  })

  const { ms } = useChatcnElapsed({ running: isRunning, startedAt, durationMs })
  const meta = AGENT_PHASE_META[phase]
  const Icon = meta.icon
  const secondsLabel =
    showTimer && ms !== undefined && ms >= 1000
      ? formatChatcnDuration(ms, { precise: false }).replace(/\u00a0/g, '')
      : undefined

  if (!isRunning && variant !== 'badge') return null

  if (variant === 'phase_stepper') {
    const stages: readonly { id: AgentLivePhase; short: string }[] = [
      { id: 'thinking', short: 'Think' },
      { id: 'searching', short: 'Search' },
      { id: 'working', short: 'Tools' },
      { id: 'writing', short: 'Write' },
    ]
    const activeIdx = Math.max(0, stages.findIndex((s) => s.id === phase))
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="phase_stepper"
        className={cn(
          'inline-flex flex-wrap items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-3 py-1 text-[11.5px] select-none',
          runStatusChrome,
          className,
        )}
      >
        {showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow /> : null}
        <span className="inline-flex items-center gap-1.5">
          {stages.map((st, idx) => {
            const reached = idx <= activeIdx
            const current = idx === activeIdx
            return (
              <span key={st.id} className="inline-flex items-center gap-1.5">
                {idx > 0 ? (
                  <span
                    aria-hidden="true"
                    className={cn(
                      'h-px w-3 transition-colors',
                      reached ? 'bg-[var(--accent)]/60' : 'bg-[var(--border)]',
                    )}
                  />
                ) : null}
                <span
                  className={cn(
                    'inline-flex items-center gap-1 transition-colors',
                    current
                      ? 'font-medium text-[var(--fg)]'
                      : reached
                        ? 'text-[var(--muted)]'
                        : 'text-[var(--muted)]/50',
                  )}
                >
                  <span
                    aria-hidden="true"
                    className={cn(
                      'size-1.5 rounded-full',
                      current
                        ? 'bg-[var(--accent)] animate-pulse'
                        : reached
                          ? 'bg-[var(--accent)]/60'
                          : 'bg-[var(--border-strong)]',
                    )}
                  />
                  <span>{st.short}</span>
                </span>
              </span>
            )
          })}
        </span>
        {secondsLabel ? (
          <span className="border-l border-[var(--border)] pl-2 font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {secondsLabel}
          </span>
        ) : null}
      </div>
    )
  }

  if (variant === 'terminal_status') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="terminal_status"
        className={cn(
          'inline-flex items-center gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1 font-mono text-[11.5px] text-[var(--fg)] select-none',
          runStatusChrome,
          className,
        )}
      >
        <span className="font-semibold text-[var(--accent)]">[RUN]</span>
        {showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow /> : null}
        <span>{meta.label.toLowerCase()}…</span>
        {secondsLabel ? (
          <span className="tabular-nums text-[var(--muted)]">({secondsLabel})</span>
        ) : null}
      </div>
    )
  }

  if (variant === 'floating_ribbon') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="floating_ribbon"
        className={cn(
          'inline-flex items-center gap-2 rounded-full border border-[color-mix(in_srgb,var(--accent)_30%,var(--border))] bg-[color-mix(in_srgb,var(--card)_84%,transparent)] px-3 py-1 text-[12.5px] backdrop-blur-md select-none',
          runStatusChrome,
          className,
        )}
      >
        {showLoader ? (
          <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow />
        ) : (
          <span aria-hidden="true" className="size-2 rounded-full bg-[var(--accent)] animate-pulse" />
        )}
        {showIcon ? <Icon aria-hidden="true" className="size-3.5 text-[var(--accent)]" /> : null}
        <ShimmerText active={isRunning}>{meta.label}</ShimmerText>
        {secondsLabel ? (
          <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]">
            {secondsLabel}
          </span>
        ) : null}
      </div>
    )
  }

  if (variant === 'aui_run_activity') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="aui_run_activity"
        className={cn('w-full max-w-md', className)}
      >
        <AuiRunActivity
          status={isRunning ? 'running' : 'complete'}
          statusLabel={meta.label}
          durationLabel={secondsLabel}
          open={false}
          onOpenChange={() => {}}
          entries={[
            { id: 'ra-1', kind: 'tool', label: 'Inspecting workspace context', content: 'Loaded active workspace files.' },
            { id: 'ra-2', kind: 'commentary', label: `${meta.label}…`, content: isRunning ? 'Streaming live step.' : 'Completed step.' },
          ]}
          className={runStatusChrome}
        />
      </div>
    )
  }

  if (variant === 'aicss_orb') {
    const dotColors = resolveThinkingLoaderColors(chatSlot)
    return (
      <AiCssOrb
        size={18}
        color={dotColors.active}
        pill
        label={secondsLabel ? `${meta.label} · ${secondsLabel}` : meta.label}
        className={cn(runStatusChrome, className)}
      />
    )
  }

  if (variant === 'uistacks_generation_progress') {
    return (
      <UiStacksGenerationProgress
        title={meta.label}
        status={isRunning ? 'generating' : 'done'}
        elapsedLabel={secondsLabel}
        className={cn(runStatusChrome, className)}
      />
    )
  }

  if (variant === 'transitions_states') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="transitions_states"
        className={cn(
          'chatcn-text-14 inline-flex min-h-6 items-center gap-2.5 select-none',
          runStatusChrome,
          className,
        )}
      >
        {showLoader ? (
          <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow />
        ) : showIcon ? (
          <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
        ) : null}
        <TransitionsThinkingStates
          label={meta.label}
          states={cycleStates && cycleStates.length > 1 ? cycleStates : undefined}
          elapsedLabel={secondsLabel}
          showBuiltInLoader={false}
        />
      </div>
    )
  }

  if (variant === 'rareui_ai_status') {
    const rareState =
      !isRunning
        ? 'done'
        : phase === 'searching'
          ? 'researching'
          : phase === 'working'
            ? 'analyzing'
            : phase === 'writing'
              ? 'writing'
              : 'thinking'
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="rareui_ai_status"
        className={cn('inline-flex items-center gap-2', runStatusChrome, className)}
      >
        <RareUiAiStatus
          state={rareState}
          label={meta.label}
          timer={showTimer}
          elapsed={showTimer && ms !== undefined ? Math.floor(ms / 1000) : undefined}
          shimmer={isRunning}
        />
      </div>
    )
  }

  if (variant === 'uistacks_thinking_state') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="uistacks_thinking_state"
        className={cn('inline-flex items-center gap-2', runStatusChrome, className)}
      >
        {showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow /> : null}
        <UiStacksThinkingState
          active={isRunning}
          label={meta.label}
          elapsedLabel={secondsLabel}
        />
      </div>
    )
  }

  if (variant === 'halaska_orb') {
    const dotColors = resolveThinkingLoaderColors(chatSlot)
    return (
      <HalaskaOrb
        size={18}
        variant="orbit"
        pill
        label={secondsLabel ? `${meta.label} · ${secondsLabel}` : meta.label}
        color={dotColors.active}
        baseColor={dotColors.base}
        className={cn(runStatusChrome, className)}
      />
    )
  }

  if (variant === 'libraries_thinking_orb') {
    const dotColors = resolveThinkingLoaderColors(chatSlot)
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="libraries_thinking_orb"
        className={cn(
          'chatcn-text-14 inline-flex min-h-6 items-center gap-2.5 select-none',
          runStatusChrome,
          className,
        )}
      >
        <LibrariesThinkingOrb
          state={PHASE_TO_ORB_STATE[phase] || 'working'}
          size={20}
          color={dotColors.active}
          baseColor={dotColors.base}
        />
        <ShimmerText active={isRunning}>{meta.label}</ShimmerText>
        {secondsLabel ? (
          <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">{secondsLabel}</span>
        ) : null}
      </div>
    )
  }

  if (variant === 'beui_progress') {
    return (
      <div
        data-slot="chatcn-calm-status"
        data-variant="beui_progress"
        className={cn('inline-flex items-center gap-2', runStatusChrome, className)}
      >
        {showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow /> : null}
        <BeuiAgentProgress
          label={meta.label}
          elapsedSeconds={showTimer && ms !== undefined ? Math.floor(ms / 1000) : 0}
        />
      </div>
    )
  }

  if (variant === 'badge') {
    return (
      <RunStatus
        status={isRunning ? 'running' : 'done'}
        label={isRunning ? meta.label : 'Done'}
        startedAt={showTimer ? startedAt : undefined}
        durationMs={showTimer ? durationMs : undefined}
        variant="badge"
        className={cn(runStatusChrome, className)}
      />
    )
  }

  if (variant === 'live_bar') {
    const cycleMs = LOADER_SPEED_MS[chatSlot.chatcn_thinking_loader_speed || 'normal'] ?? 1200
    const dotColors = resolveThinkingLoaderColors(chatSlot)
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="live_bar"
        className={cn(
          'flex w-full max-w-xs flex-col gap-1.5 select-none',
          runStatusChrome,
          className,
        )}
      >
        <div className="flex items-center justify-between gap-2 text-[13px]">
          <span className="inline-flex items-center gap-2">
            {showLoader ? (
              <ThinkingLoaderGlyph chatSlot={chatSlot} forceShow />
            ) : showIcon ? (
              <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
            ) : null}
            <ShimmerText active={isRunning}>{meta.label}</ShimmerText>
          </span>
          {secondsLabel ? (
            <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
              {secondsLabel}
            </span>
          ) : null}
        </div>
        <span
          aria-hidden="true"
          className="relative block h-1 w-full overflow-hidden rounded-full"
          style={
            {
              '--zenko-loader-cycle': `${cycleMs}ms`,
              backgroundColor: dotColors.base,
            } as CSSProperties
          }
        >
          <span
            className="zenko-bar-indeterminate block h-full w-1/3 rounded-full"
            style={{ backgroundColor: dotColors.active }}
          />
        </span>
      </div>
    )
  }

  return (
    <div
      role="status"
      data-slot="chatcn-calm-status"
      data-variant="plain"
      className={cn(
        'chatcn-text-14 inline-flex h-6 items-center gap-2 select-none',
        runStatusChrome,
        className,
      )}
    >
      {showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} /> : null}
      {showIcon ? (
        <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
      ) : null}
      <ShimmerText active={isRunning}>{meta.label}</ShimmerText>
      {secondsLabel ? (
        <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">{secondsLabel}</span>
      ) : null}
    </div>
  )
})
