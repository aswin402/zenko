'use client'

import { memo, type CSSProperties, type ReactNode } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import {
  Compass,
  Cpu,
  FolderSearch,
  Pencil,
  PencilLine,
  Search,
  Sparkles,
  Terminal,
  Wrench,
} from 'lucide-react'
import type { ComponentSlots } from '@/lib/types'
import { resolveComponentChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'
import {
  TransitionsMatrixLoader,
  TransitionsThinkingStates,
  type MatrixVariant,
  type ThinkingSwapStyle,
} from '@/components/transitions/TransitionsPack'
import {
  ThinkingIndicator,
  type ThinkingIndicatorVariant,
} from '@/components/ui/chatcn/thinking-indicator'
import { RunStatus } from '@/components/ui/chatcn/run-status'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { formatChatcnDuration, useChatcnElapsed } from '@/hooks/use-chatcn-elapsed'
import { ThinkingShimmer as BeuiThinkingShimmer } from '@/components/beui-kit/components/agents/loading-states/thinking-shimmer'
import { ReasoningText as BeuiReasoningText } from '@/components/beui-kit/components/agents/loading-states/reasoning-text'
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
import {
  AiStatus as RareUiAiStatus,
  AiStatusIcon as RareUiAiStatusIcon,
  type AiStatusState as RareUiStatusState,
} from '@/components/rareui/ai-status'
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

export const PHASE_TO_MATRIX_VARIANT: Readonly<Record<AgentLivePhase, MatrixVariant>> = {
  thinking: 'pulse',
  planning: 'scan',
  searching: 'orbit',
  reading: 'scan',
  editing: 'twinkle',
  running: 'twinkle',
  analyzing: 'orbit',
  working: 'orbit',
  writing: 'pulse',
}

const PHASE_ICON_MOTION: Readonly<
  Record<
    AgentLivePhase,
    {
      animate: { rotate?: number[]; scale?: number[]; x?: number[]; y?: number[]; opacity?: number[] }
      durationScale: number
    }
  >
> = {
  thinking: { animate: { scale: [0.92, 1.12, 0.92], rotate: [0, 12, -10, 0] }, durationScale: 1.3 },
  planning: { animate: { rotate: [0, 35, -25, 0], scale: [0.95, 1.06, 0.95] }, durationScale: 1.45 },
  searching: { animate: { x: [-1.5, 1.5, -1, 0], y: [-1, 1.2, -0.5, 0], rotate: [0, -10, 8, 0] }, durationScale: 1.2 },
  reading: { animate: { y: [-1.5, 1.5, -1.5], opacity: [0.78, 1, 0.78] }, durationScale: 1.25 },
  editing: { animate: { rotate: [-14, 6, -10, 4, -14], x: [-1, 1.5, -0.5, 1, -1] }, durationScale: 1.05 },
  running: { animate: { scale: [0.92, 1.14, 0.96, 1.08, 0.92] }, durationScale: 0.9 },
  analyzing: { animate: { rotate: [0, 90, 180, 270, 360], scale: [0.95, 1.06, 0.95] }, durationScale: 2.2 },
  working: { animate: { rotate: [-18, 18, -18] }, durationScale: 1.1 },
  writing: { animate: { x: [-1.5, 1.5, -1.5], y: [0.5, -1.2, 0.5] }, durationScale: 1.0 },
}

const PHASE_CADENCE_MULT: Readonly<Record<AgentLivePhase, number>> = {
  thinking: 1.15,
  planning: 1.1,
  searching: 0.85,
  reading: 1.0,
  editing: 0.9,
  running: 0.72,
  analyzing: 0.95,
  working: 0.88,
  writing: 1.05,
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

export type AgentLivePhase =
  | 'thinking'
  | 'planning'
  | 'searching'
  | 'reading'
  | 'editing'
  | 'running'
  | 'analyzing'
  | 'working'
  | 'writing'

export const EDITABLE_AGENT_PHASES: readonly { key: AgentLivePhase; title: string }[] = [
  { key: 'thinking', title: 'Thinking' },
  { key: 'planning', title: 'Planning' },
  { key: 'searching', title: 'Searching' },
  { key: 'reading', title: 'Reading' },
  { key: 'editing', title: 'Editing' },
  { key: 'running', title: 'Running' },
  { key: 'analyzing', title: 'Analyzing' },
  { key: 'writing', title: 'Writing' },
]

export const AGENT_PHASE_VOCABULARY_PACKS: Readonly<
  Record<string, Readonly<Record<AgentLivePhase, string>>>
> = {
  zenko_default: {
    thinking: 'Thinking',
    planning: 'Planning',
    searching: 'Searching',
    reading: 'Reading',
    editing: 'Editing',
    running: 'Running',
    analyzing: 'Analyzing',
    working: 'Working',
    writing: 'Writing',
  },
  atelier_craft: {
    thinking: 'Pondering',
    planning: 'Sketching',
    searching: 'Scouting',
    reading: 'Perusing',
    editing: 'Sculpting',
    running: 'Forging',
    analyzing: 'Distilling',
    working: 'Crafting',
    writing: 'Composing',
  },
  systems_ops: {
    thinking: 'Reasoning',
    planning: 'Architecting',
    searching: 'Indexing',
    reading: 'Inspecting',
    editing: 'Patching',
    running: 'Executing',
    analyzing: 'Profiling',
    working: 'Processing',
    writing: 'Streaming',
  },
  zen_minimal: {
    thinking: 'Focusing',
    planning: 'Mapping',
    searching: 'Seeking',
    reading: 'Reviewing',
    editing: 'Refining',
    running: 'Verifying',
    analyzing: 'Weighing',
    working: 'Working',
    writing: 'Drafting',
  },
  spark_playful: {
    thinking: 'Noodling',
    planning: 'Plotting',
    searching: 'Spelunking',
    reading: 'Skimming',
    editing: 'Tinkering',
    running: 'Crunching',
    analyzing: 'Decoding',
    working: 'Brewing',
    writing: 'Storytelling',
  },
}

export function resolvePhaseWord(
  phase: AgentLivePhase,
  chatSlot?: ComponentSlots['chat_page'],
): string {
  const vocabKey = chatSlot?.agent_phase_vocabulary || 'zenko_default'
  if (vocabKey === 'custom') {
    const custom = chatSlot?.agent_phase_custom_words?.[phase]?.trim()
    if (custom) return custom
  }
  const pack =
    AGENT_PHASE_VOCABULARY_PACKS[vocabKey] || AGENT_PHASE_VOCABULARY_PACKS.zenko_default
  return pack[phase] || AGENT_PHASE_VOCABULARY_PACKS.zenko_default[phase]
}

export function resolveAgentCycleWords(
  chatSlot?: ComponentSlots['chat_page'],
  phases: readonly AgentLivePhase[] = [
    'thinking',
    'planning',
    'searching',
    'reading',
    'editing',
    'running',
    'writing',
  ],
): string[] {
  return phases.map((p) => `${resolvePhaseWord(p, chatSlot)}…`)
}

export const DEFAULT_THINKING_CYCLE_STATES: readonly string[] = [
  'Thinking…',
  'Planning…',
  'Analyzing…',
]

export const DEFAULT_AGENT_STATE_CYCLE: readonly string[] = [
  'Thinking…',
  'Planning…',
  'Searching…',
  'Reading…',
  'Editing…',
  'Running…',
  'Writing…',
]

export const AGENT_PHASE_META: Readonly<
  Record<AgentLivePhase, { label: string; icon: typeof Pencil }>
> = {
  thinking: { label: 'Thinking', icon: Sparkles },
  planning: { label: 'Planning', icon: Compass },
  searching: { label: 'Searching', icon: Search },
  reading: { label: 'Reading', icon: FolderSearch },
  editing: { label: 'Editing', icon: Pencil },
  running: { label: 'Running', icon: Terminal },
  analyzing: { label: 'Analyzing', icon: Cpu },
  working: { label: 'Working', icon: Wrench },
  writing: { label: 'Writing', icon: PencilLine },
}

const PHASE_TO_ORB_STATE: Readonly<Record<AgentLivePhase, ThinkingOrbState>> = {
  thinking: 'breathing',
  planning: 'solving',
  searching: 'searching',
  reading: 'listening',
  editing: 'shaping',
  running: 'working',
  analyzing: 'weaving',
  working: 'working',
  writing: 'composing',
}

const EXPLICIT_THINKING_ORB_STATES: ReadonlySet<ThinkingOrbState> = new Set([
  'working',
  'searching',
  'solving',
  'listening',
  'connecting',
  'weaving',
  'composing',
  'breathing',
  'shaping',
])

/**
 * Resolves the LibrariesThinkingOrb animation state: explicit user overrides take precedence
 * over live-phase auto mapping; `'auto'` (or unset) dynamically tracks the active agent phase.
 */
export function resolveThinkingOrbState(
  phase: AgentLivePhase,
  configured?: string,
): ThinkingOrbState {
  if (
    configured &&
    configured !== 'auto' &&
    EXPLICIT_THINKING_ORB_STATES.has(configured as ThinkingOrbState)
  ) {
    return configured as ThinkingOrbState
  }
  return PHASE_TO_ORB_STATE[phase] || 'working'
}

export const PHASE_TO_RAREUI_STATE: Readonly<Record<AgentLivePhase, RareUiStatusState>> = {
  thinking: 'thinking',
  planning: 'thinking',
  searching: 'researching',
  reading: 'researching',
  editing: 'writing',
  running: 'analyzing',
  analyzing: 'analyzing',
  working: 'analyzing',
  writing: 'writing',
}

export const ThinkingLoaderGlyph = memo(function ThinkingLoaderGlyph({
  chatSlot,
  phase = 'thinking',
  forceShow = false,
  className,
}: {
  chatSlot: ComponentSlots['chat_page']
  phase?: AgentLivePhase
  forceShow?: boolean
  className?: string
}) {
  const reduceMotion = useReducedMotion() ?? false
  const show = forceShow || chatSlot.chatcn_thinking_show_loader !== false
  const style = chatSlot.chatcn_thinking_loader_style || 'matrix_adaptive'
  if (!show || style === 'none') return null

  const cycleMs = LOADER_SPEED_MS[chatSlot.chatcn_thinking_loader_speed || 'normal'] ?? 1200
  const rounded = chatSlot.chatcn_matrix_rounded !== false
  const dotColors = resolveThinkingLoaderColors(chatSlot)
  const loaderChrome = resolveComponentChrome(chatSlot, 'thinking_loader', {
    padIfStyled: 'px-1.5 py-1',
  })

  const matrixVariant: MatrixVariant | undefined =
    style === 'matrix_adaptive'
      ? PHASE_TO_MATRIX_VARIANT[phase] || 'pulse'
      : MATRIX_STYLE_MAP[style]
  if (matrixVariant) {
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        data-matrix-phase={phase}
        data-matrix-pattern={matrixVariant}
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
    const orbState = resolveThinkingOrbState(phase, chatSlot.thinking_orb_state)
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style={style}
        data-phase={phase}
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
        data-phase={phase}
        className={cn('inline-flex shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <BeuiAgentProgress
          phase={phase}
          cycleMs={cycleMs}
          hideLabel
          showElapsed
          initialSeconds={1.2}
          className="gap-1.5 text-[11px] text-current"
        />
      </span>
    )
  }

  if (style === 'zenko_themed_icon') {
    const PhaseIcon = (AGENT_PHASE_META[phase] || AGENT_PHASE_META.thinking).icon
    const motionSpec = PHASE_ICON_MOTION[phase] || PHASE_ICON_MOTION.thinking
    const dur = Math.max(0.55, (cycleMs / 1000) * motionSpec.durationScale)
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="zenko_themed_icon"
        data-phase={phase}
        aria-hidden="true"
        className={cn('relative inline-flex size-4.5 shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <motion.span
          key={phase}
          className="inline-flex items-center justify-center"
          initial={reduceMotion ? false : { opacity: 0.5, scale: 0.8 }}
          animate={reduceMotion ? { opacity: [0.65, 1, 0.65] } : motionSpec.animate}
          transition={{
            duration: dur,
            repeat: Infinity,
            ease: 'easeInOut',
          }}
        >
          <PhaseIcon className="size-3.5" />
        </motion.span>
      </span>
    )
  }

  if (style === 'knowns_agent_loader') {
    const phaseMult = PHASE_CADENCE_MULT[phase] ?? 1
    const orbitDur = Math.max(520, Math.round(cycleMs * phaseMult))
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="knowns_agent_loader"
        data-phase={phase}
        aria-hidden="true"
        className={cn('relative inline-flex size-[18px] shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <svg
          width="18"
          height="18"
          viewBox="0 0 18 18"
          fill="none"
          className="zenko-knowns-orbit"
          style={{ animationDuration: `${orbitDur}ms` }}
        >
          <circle cx="9" cy="9" r="6.75" stroke={dotColors.base} strokeWidth="1.4" />
          <path
            d="M9 2.25 A6.75 6.75 0 0 1 15.75 9"
            stroke={dotColors.active}
            strokeWidth="1.7"
            strokeLinecap="round"
          />
          <circle cx="15.75" cy="9" r="1.5" fill={dotColors.active} />
          <circle cx="2.25" cy="9" r="1.05" fill={dotColors.active} opacity="0.55" />
        </svg>
        <span
          className="zenko-knowns-core pointer-events-none absolute size-[4.5px] rounded-full"
          style={{
            backgroundColor: dotColors.active,
            animationDuration: `${Math.round(orbitDur * 1.15)}ms`,
          }}
        />
      </span>
    )
  }

  if (style === 'dissolve_thinking_orb') {
    const phaseMult = PHASE_CADENCE_MULT[phase] ?? 1
    const pulseDur = Math.max(750, Math.round(cycleMs * 1.35 * phaseMult))
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="dissolve_thinking_orb"
        data-phase={phase}
        aria-hidden="true"
        className={cn('relative inline-flex size-[18px] shrink-0 items-center justify-center', loaderChrome, className)}
      >
        <span
          className="zenko-dissolve-orb-halo absolute inset-0 rounded-full"
          style={{
            background: `radial-gradient(circle, color-mix(in srgb, ${dotColors.active} 45%, transparent) 0%, transparent 72%)`,
            animationDuration: `${pulseDur}ms`,
          }}
        />
        <span
          className="zenko-dissolve-orb-ring absolute inset-[2px] rounded-full"
          style={{
            border: `1.25px solid color-mix(in srgb, ${dotColors.active} 55%, ${dotColors.base})`,
            animationDuration: `${Math.round(pulseDur * 0.85)}ms`,
          }}
        />
        <span
          className="zenko-dissolve-orb-core relative size-[7px] rounded-full"
          style={{
            background: `radial-gradient(circle at 35% 35%, color-mix(in srgb, #ffffff 42%, ${dotColors.active}), ${dotColors.active})`,
            boxShadow: `0 0 8px color-mix(in srgb, ${dotColors.active} 55%, transparent)`,
            animationDuration: `${pulseDur}ms`,
          }}
        />
      </span>
    )
  }

  if (style === 'rareui_animated_icon') {
    const rareState = PHASE_TO_RAREUI_STATE[phase] || 'thinking'
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="rareui_animated_icon"
        data-phase={phase}
        className={cn('inline-flex size-4.5 shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <RareUiAiStatusIcon state={rareState} />
      </span>
    )
  }

  if (style === 'phase_icon_pulse') {
    const PhaseIcon = (AGENT_PHASE_META[phase] || AGENT_PHASE_META.thinking).icon
    return (
      <span
        data-slot="thinking-loader"
        data-loader-style="phase_icon_pulse"
        data-phase={phase}
        aria-hidden="true"
        className={cn('inline-flex size-4 shrink-0 items-center justify-center', loaderChrome, className)}
        style={{ color: dotColors.active }}
      >
        <PhaseIcon
          className="size-3.5 animate-pulse"
          style={{ animationDuration: `${cycleMs}ms` }}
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

export function stripTrailingEllipsis(text: string): string {
  const trimmed = text.trim()
  if (trimmed.endsWith('...')) return trimmed.slice(0, -3).trimEnd()
  if (trimmed.endsWith('…')) return trimmed.slice(0, -1).trimEnd()
  return trimmed
}

export function ensureEllipsis(text: string): string {
  const base = stripTrailingEllipsis(text)
  return base ? `${base}…` : ''
}

export const ThinkingAnimationRow = memo(function ThinkingAnimationRow({
  label,
  phase = 'thinking',
  states,
  startedAt,
  chatSlot,
  className,
}: {
  label?: string
  phase?: AgentLivePhase
  states?: readonly string[]
  startedAt?: number
  chatSlot: ComponentSlots['chat_page']
  className?: string
}) {
  const resolvedLabel = label ?? resolvePhaseWord(phase, chatSlot)
  const ellipsizedLabel = ensureEllipsis(resolvedLabel)
  const rawVariant = chatSlot.chatcn_thinking_variant || 'label'
  const thinkingChrome = resolveComponentChrome(chatSlot, 'thinking_indicator', {
    padIfStyled: 'px-2.5 py-1',
  })
  const showLoader = chatSlot.chatcn_thinking_show_loader !== false
  const loaderNode = showLoader ? <ThinkingLoaderGlyph chatSlot={chatSlot} phase={phase} /> : null
  const rareState = PHASE_TO_RAREUI_STATE[phase] || 'thinking'
  const dotColors = resolveThinkingLoaderColors(chatSlot)

  const RENDERERS: Record<string, () => ReactNode> = {
    rareui_icon_shimmer: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="rareui_icon_shimmer"
        data-phase={phase}
        className={cn('inline-flex items-center gap-2 text-[13.5px]', thinkingChrome, className)}
      >
        <span
          aria-hidden="true"
          className="inline-flex size-5 shrink-0 items-center justify-center"
          style={{ color: dotColors.active }}
        >
          <RareUiAiStatusIcon state={rareState} />
        </span>
        <ShimmerText active={true}>{resolvedLabel}</ShimmerText>
      </div>
    ),
    icon_only_phase: () => (
      <div
        role="status"
        aria-label={resolvedLabel}
        title={resolvedLabel}
        data-slot="thinking-indicator"
        data-variant="icon_only_phase"
        data-phase={phase}
        className={cn(
          'inline-flex size-6 items-center justify-center rounded-full',
          thinkingChrome,
          className,
        )}
        style={{ color: dotColors.active }}
      >
        <RareUiAiStatusIcon state={rareState} />
      </div>
    ),
    aicss_thinking_reasoning: () => {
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
          <span className="aicss-shimmer-label font-medium">{ellipsizedLabel}</span>
        </div>
      )
    },
    aicss_orb: () => {
      return (
        <AiCssOrb
          size={18}
          color={dotColors.active}
          pill
          label={resolvedLabel}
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
        <AuiThinkingIndicator label={resolvedLabel} />
      </div>
    ),
    easeui_pixel_loader: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="easeui_pixel_loader"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        <EaseUiPixelLoader label={resolvedLabel} showElapsed={startedAt !== undefined} />
      </div>
    ),
    beui_pro_thinking: () => (
      <BeuiProThinkingLoader
        label={ellipsizedLabel}
        active
        className={cn(thinkingChrome, className)}
      />
    ),
    kokonut_loading: () => (
      <KokonutAILoading
        label={ellipsizedLabel}
        active
        className={cn(thinkingChrome, className)}
      />
    ),
    beautifului_thinking_state: () => (
      <BeautifulUiThinkingState
        mode="steps"
        label={resolvedLabel}
        streaming={true}
        defaultOpen={false}
        rows={[{ primary: ellipsizedLabel, done: false }]}
        className={cn(thinkingChrome, className)}
      />
    ),
    transitions_thinking_states: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="transitions_thinking_states"
        data-phase={phase}
        className={cn('inline-flex items-center gap-2.5 text-[13.5px]', thinkingChrome, className)}
      >
        {loaderNode}
        <TransitionsThinkingStates
          label={resolvedLabel}
          states={states && states.length > 1 ? states : undefined}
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
        <UiStacksThinkingState active={true} label={resolvedLabel} />
      </div>
    ),
    halaska_orb: () => {
      return (
        <HalaskaOrb
          size={18}
          variant="orbit"
          pill
          label={resolvedLabel}
          color={dotColors.active}
          baseColor={dotColors.base}
          className={cn(thinkingChrome, className)}
        />
      )
    },
    libraries_thinking_orb: () => {
      const orbState = resolveThinkingOrbState(phase, chatSlot.thinking_orb_state)
      return (
        <div
          data-slot="thinking-indicator"
          data-variant="libraries_thinking_orb"
          data-phase={phase}
          className={cn('inline-flex items-center gap-2.5 text-[13.5px]', thinkingChrome, className)}
        >
          <LibrariesThinkingOrb
            state={orbState}
            size={20}
            color={dotColors.active}
            baseColor={dotColors.base}
          />
          <ShimmerText active={true}>{resolvedLabel}</ShimmerText>
        </div>
      )
    },
    rareui_ai_status: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="rareui_ai_status"
        data-phase={phase}
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        <RareUiAiStatus
          state={rareState}
          label={stripTrailingEllipsis(resolvedLabel)}
          timer={startedAt !== undefined}
          shimmer={true}
        />
      </div>
    ),
    ai_elements_shimmer: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="ai_elements_shimmer"
        className={cn('inline-flex items-center gap-2.5', thinkingChrome, className)}
      >
        {loaderNode}
        <AiElementsShimmer>{resolvedLabel}</AiElementsShimmer>
      </div>
    ),
    beui_shimmer: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="beui_shimmer"
        className={cn('inline-flex items-center gap-2', thinkingChrome, className)}
      >
        {loaderNode}
        <BeuiThinkingShimmer>{resolvedLabel}</BeuiThinkingShimmer>
      </div>
    ),
    beui_loader: () => {
      return (
        <div
          data-slot="thinking-indicator"
          data-variant="beui_loader"
          className={cn('inline-flex items-center gap-2 text-xs text-[var(--muted)]', thinkingChrome, className)}
        >
          {loaderNode ?? <BeuiLoader variant="dot-matrix" size={15} color={dotColors.active} />}
          <BeuiThinkingShimmer>{resolvedLabel}</BeuiThinkingShimmer>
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
        <span>{ellipsizedLabel}</span>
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
          {ellipsizedLabel}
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
        <span className="inline-flex items-baseline" aria-label={ellipsizedLabel}>
          {ellipsizedLabel.split('').map((ch, idx) => (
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
        <span className="zenko-think-blur-focus">{ellipsizedLabel}</span>
      </div>
    ),
    gradient_accent: () => (
      <div
        data-slot="thinking-indicator"
        data-variant="gradient_accent"
        className={cn('inline-flex items-center gap-2 text-[13.5px] font-semibold', thinkingChrome, className)}
      >
        {loaderNode}
        <span className="zenko-think-gradient-flow">{ellipsizedLabel}</span>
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
        label={resolvedLabel}
        startedAt={startedAt}
        delay={0}
      />
    </div>
  )
})

const TRANSITIONS_SWAP_MAP: Readonly<Record<string, ThinkingSwapStyle>> = {
  transitions_states: 'blur_vertical',
  transitions_slide_swap: 'slide_horizontal',
  transitions_fade_scale: 'focus_scale',
  word_flip: 'word_flip',
}

const BEUI_REASONING_MODE_MAP: Readonly<Record<string, 'cascade' | 'swap' | 'scramble'>> = {
  beui_reasoning_cascade: 'cascade',
  beui_reasoning_swap: 'swap',
  beui_reasoning_scramble: 'scramble',
}

/** Loader styles that already render a phase-specific icon (preventing a duplicate phase icon beside them). */
const ICON_BEARING_LOADER_STYLES: ReadonlySet<string> = new Set([
  'zenko_themed_icon',
  'rareui_animated_icon',
  'phase_icon_pulse',
])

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
  const rawVariant = chatSlot.chatcn_run_status_variant || 'plain'
  const variant = rawVariant === 'floating_ribbon' ? 'plain' : rawVariant
  const showIcon = chatSlot.chatcn_run_status_show_icon !== false
  const showTimer = chatSlot.chatcn_run_status_show_timer !== false
  const showLoader = Boolean(chatSlot.chatcn_run_status_show_loader)
  const loaderStyle = chatSlot.chatcn_thinking_loader_style || 'matrix_adaptive'
  const hasActiveLoader = showLoader && loaderStyle !== 'none'
  const effectiveShowIcon =
    showIcon && !(hasActiveLoader && ICON_BEARING_LOADER_STYLES.has(loaderStyle))
  const runStatusChrome = resolveComponentChrome(chatSlot, 'run_status', {
    padIfStyled: 'px-2.5 py-1',
  })

  const { ms } = useChatcnElapsed({ running: isRunning, startedAt, durationMs })
  const meta = AGENT_PHASE_META[phase] || AGENT_PHASE_META.thinking
  const phaseLabel = stripTrailingEllipsis(resolvePhaseWord(phase, chatSlot))
  const ellipsizedPhaseLabel = ensureEllipsis(phaseLabel)
  const Icon = meta.icon
  const rareState: RareUiStatusState = !isRunning
    ? 'done'
    : PHASE_TO_RAREUI_STATE[phase] || 'thinking'
  const secondsLabel =
    showTimer && ms !== undefined && ms >= 1000
      ? formatChatcnDuration(ms, { precise: false }).replace(/\u00a0/g, '')
      : undefined

  if (!isRunning && variant !== 'badge') return null

  const loaderNode = showLoader ? (
    <ThinkingLoaderGlyph chatSlot={chatSlot} phase={phase} forceShow />
  ) : null

  const swapStyle = TRANSITIONS_SWAP_MAP[variant]
  if (swapStyle) {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant={variant}
        data-phase={phase}
        className={cn(
          'chatcn-text-14 inline-flex min-h-6 items-center gap-2 select-none',
          runStatusChrome,
          className,
        )}
      >
        {loaderNode}
        {effectiveShowIcon ? (
          <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
        ) : null}
        <TransitionsThinkingStates
          label={ellipsizedPhaseLabel}
          states={cycleStates && cycleStates.length > 1 ? cycleStates : undefined}
          elapsedLabel={secondsLabel}
          transitionStyle={swapStyle}
          showBuiltInLoader={false}
        />
      </div>
    )
  }

  const beuiReasoningMode = BEUI_REASONING_MODE_MAP[variant]
  if (beuiReasoningMode) {
    // Only animate real phase changes (never fabricate random read/write/search cycling in live runs).
    const phrases =
      cycleStates && cycleStates.length > 1 ? [...cycleStates] : [phaseLabel]
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant={variant}
        data-phase={phase}
        className={cn(
          'inline-flex min-h-6 items-center gap-2 select-none',
          runStatusChrome,
          className,
        )}
      >
        {loaderNode}
        {effectiveShowIcon ? (
          <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
        ) : null}
        <BeuiReasoningText
          phrases={phrases}
          variant={beuiReasoningMode}
          indicator={null}
          className="text-[13.5px] text-[var(--fg)]/88"
        />
        {secondsLabel ? (
          <span className="font-mono text-[11.5px] tabular-nums text-[var(--muted)]">
            {secondsLabel}
          </span>
        ) : null}
      </div>
    )
  }

  if (variant === 'rareui_ai_status') {
    return (
      <div
        role="status"
        data-slot="chatcn-calm-status"
        data-variant="rareui_ai_status"
        data-phase={phase}
        className={cn('inline-flex items-center gap-2', runStatusChrome, className)}
      >
        {loaderNode}
        <RareUiAiStatus
          state={rareState}
          label={phaseLabel}
          showIcon={effectiveShowIcon}
          timer={showTimer}
          elapsed={showTimer && ms !== undefined ? Math.floor(ms / 1000) : undefined}
          shimmer={isRunning}
        />
      </div>
    )
  }

  if (variant === 'badge') {
    return (
      <RunStatus
        status={isRunning ? 'running' : 'done'}
        label={isRunning ? phaseLabel : 'Done'}
        startedAt={showTimer ? startedAt : undefined}
        durationMs={showTimer ? durationMs : undefined}
        variant="badge"
        className={cn(runStatusChrome, className)}
      />
    )
  }

  return (
    <div
      role="status"
      data-slot="chatcn-calm-status"
      data-variant="plain"
      data-phase={phase}
      className={cn(
        'chatcn-text-14 inline-flex h-6 items-center gap-2 select-none',
        runStatusChrome,
        className,
      )}
    >
      {loaderNode}
      {effectiveShowIcon ? (
        <Icon aria-hidden="true" className="text-chatcn-fg-subtle size-3.5 shrink-0" />
      ) : null}
      <ShimmerText active={isRunning}>{ellipsizedPhaseLabel}</ShimmerText>
      {secondsLabel ? (
        <span className="chatcn-text-13 text-chatcn-fg-subtle tabular-nums">{secondsLabel}</span>
      ) : null}
    </div>
  )
})
