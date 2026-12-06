import { useEffect, useMemo, useState, type ReactNode } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import {
  Activity,
  ArrowUp,
  BrainIcon,
  ChevronDown,
  Clock,
  CornerDownLeft,
  Layers,
  Send,
  Settings,
  Sparkles,
} from 'lucide-react'
import { splitIntoStreamingSegments, type ZenkoVaultBadge } from '@/lib/elements'
import type { ComponentSlots, UiCustomization } from '@/lib/types'
import { cn } from '@/lib/utils'
import { StreamingResponse } from '@/components/agents/streaming-response'
import { Stretchtext } from '@/components/aimran/stretchtext'
import { AgentAvatar, UserAvatar } from '@/components/beui/ZenkoAvatars'
import { ZenkoIcon } from '@/components/beui/ZenkoIcon'
import {
  Alert as EaseAlert,
  AlertDescription as EaseAlertDescription,
  AlertTitle as EaseAlertTitle,
} from '@/components/easeui/alert'
import { MessageBubble as EaseMessageBubble } from '@/components/easeui/message-bubble'
import { StreamingResponse as EaseStreamingResponse } from '@/components/easeui/streaming-response'
import { StreamingResponse as RareStreamingResponse } from '@/components/rareui/streaming-response'
import { ExpandableTabs } from '@/components/skiperui/expandable-tabs'
import { AnimatedButton } from '@/components/vengeanceui/animated-button'
import { LineHoverLink, type LineHoverVariant } from '@/components/vengeanceui/line-hover-link'
import { LiquidButton } from '@/components/vengeanceui/liquid-button'
import { ComposerBeam } from '@/components/ui/ComposerBeam'
import { BibataCursorPreview, FALLBACK_BIBATA_PRESETS } from '@/components/views/BrowserOverlayStudio'
import { MODEL_BADGE_CLASS, MarkdownProse, USER_BUBBLE_CLASS } from '@/components/chat/ChatStream'
import {
  AgentExecutionChain,
  type ExecutionTimelineEntry,
} from '@/components/chat/AgentExecutionChain'
import {
  ActivityDisplay,
  ApprovalElement,
  AssistantMessageFooter,
  CitationsDisplay,
  ErrorStateDisplay,
  FileTreeDisplay,
  LoadingStatusBar,
  MarkdownCodeBlock,
  SkillAndMemoryBadges,
  SmartToolElement,
  StoppedRunDisplay,
  WebSearchDisplay,
  type NormalizedToolStep,
} from '@/components/chat/ChatElements'
import {
  Alert,
  AlertContent,
  AlertDescription,
  AlertIcon,
  AlertTitle,
} from '@/components/motion/alert'
import { Loader, type LoaderVariant } from '@/components/motion/loader'
import { Tabs, TabsList, TabsTrigger } from '@/components/motion/tabs'
import { ThemeToggle } from '@/components/motion/theme-toggle'
import { DataTable } from '@/components/assistant-ui/elements/data-table'
import { StreamingText } from '@/components/assistant-ui/elements/streaming-text'
import { InteriorStreamingText } from '@/components/interior/streaming-text'
import { KobraReasoningSteps, KobraStreamingText } from '@/components/kobra'
import {
  TransitionsReasoningStream,
  TransitionsStreamingText,
} from '@/components/transitions/TransitionsPack'
import {
  ChatCnReasoning,
  ChatCnStreamingText,
  ChatCnSystemNotice,
  ChatCnTable,
} from '@/components/chatcn'
import { UiStacksStreamingTable } from '@/components/uistacks'
import { StudioOptionThumbnail } from '@/components/views/StudioOptionThumbnail'

// ─── Declarative Gallery Registry (zero hardcoded if/else chains) ──────────────

export interface GalleryControlMeta {
  cols: 2 | 3
  tall?: boolean
  animated?: boolean
}

/**
 * Controls that render as spacious openz-style `VariantPreviewCard` galleries with real,
 * live (and continuously animated!) components inside every card.
 */
export const GALLERY_CONTROL_CONFIG: Readonly<Record<string, GalleryControlMeta>> = {
  // Animated chat & agent components
  'components.chat_page.execution_flow_mode': { cols: 2, tall: true, animated: true },
  'components.chat_page.streaming_style': { cols: 2, tall: true, animated: true },
  'components.chat_page.activity_style': { cols: 2, tall: true, animated: true },
  'components.chat_page.thinking_style': { cols: 2, tall: true, animated: true },
  'components.chat_page.loading_style': { cols: 2, animated: true },
  'components.chat_page.loader_variant': { cols: 3, animated: true },
  'components.composer.border_animation': { cols: 2, animated: true },
  'surface.input_caret_style': { cols: 3, animated: true },
  'surface.link_hover_style': { cols: 3, animated: true },
  'motion.preset': { cols: 2, animated: true },
  'buttons.motion': { cols: 3, animated: true },
  'motion.theme_transition': { cols: 3, animated: true },
  'motion.theme_toggle_icon': { cols: 3, animated: true },
  'surface.tooltip_motion': { cols: 2, animated: true },
  'components.browser.beam_style': { cols: 2, animated: true },

  // Live real-component visual galleries
  'components.chat_page.user_bubble': { cols: 2 },
  'components.chat_page.model_badge_style': { cols: 3 },
  'motion.orb_style': { cols: 3, animated: true },
  'components.chat_page.user_avatar': { cols: 3 },
  'components.chat_page.background': { cols: 3 },
  'components.chat_page.code_block_style': { cols: 2, tall: true },
  'components.chat_page.diff_style': { cols: 2, tall: true },
  'components.chat_page.shell_style': { cols: 2, tall: true },
  'surface.table_style': { cols: 2, tall: true },
  'components.chat_page.file_tree_style': { cols: 2, tall: true },
  'components.chat_page.web_search_style': { cols: 2, tall: true },
  'components.chat_page.approval_style': { cols: 2, tall: true },
  'components.chat_page.error_state_style': { cols: 2 },
  'components.chat_page.stopped_run_style': { cols: 2 },
  'components.chat_page.skill_badge_style': { cols: 2 },
  'components.chat_page.citations_style': { cols: 2 },
  'components.chat_page.message_actions_style': { cols: 2 },
  'components.composer.shell_variant': { cols: 2 },
  'components.composer.send_button_shape': { cols: 2 },
  'components.composer.send_button_icon': { cols: 2 },
  'buttons.style': { cols: 3 },
  'buttons.shape': { cols: 3 },
  'surface.card_style': { cols: 3 },
  'surface.tabs_variant': { cols: 2 },
  'surface.alert_style': { cols: 2 },
  'surface.toast_style': { cols: 2 },
  'surface.tooltip_style': { cols: 2 },
  'icons.pack': { cols: 3, animated: true },
  'components.browser.cursor_style': { cols: 3 },
}

export const ANIMATED_PREVIEW_KEYS: ReadonlySet<string> = new Set([
  'execution_chain',
  'chat_style_presets',
  'streaming_response',
  'agent_activity',
  'thinking_trace',
  'loading_state',
  'composer_animation',
  'input_cursor',
  'links',
  'motion',
  'buttons',
  'tooltips',
  'icons',
  'icon_families',
  'avatars',
  'knowledge_graph',
  'browser_beam',
])

// ─── Shared Live Simulation Hooks (Reduced-Motion Safe) ───────────────────────

/**
 * Smoothly streams `fullText` word-by-word, holds briefly upon completion so completed
 * footers/actions can be inspected, then loops cleanly. Zero timers when paused or reduced-motion.
 */
export function useSimulatedTokenStream(
  fullText: string,
  enabled: boolean,
  replayTick = 0,
  msPerWord = 68,
  holdSteps = 26,
): { visibleText: string; wordCount: number; isStreaming: boolean; cycle: number } {
  const reduce = useReducedMotion() ?? false
  const words = useMemo(() => fullText.split(/\s+/).filter(Boolean), [fullText])
  const total = words.length
  const active = enabled && !reduce && total > 0

  const [state, setState] = useState<{ step: number; cycle: number }>({
    step: active ? 2 : total,
    cycle: 0,
  })

  useEffect(() => {
    setState((prev) => ({ step: active ? 2 : total, cycle: prev.cycle + 1 }))
  }, [replayTick, active, total])

  useEffect(() => {
    if (!active) return
    const id = window.setInterval(() => {
      setState((prev) => {
        if (prev.step < total + holdSteps) {
          return { step: prev.step + 1, cycle: prev.cycle }
        }
        return { step: 1, cycle: prev.cycle + 1 }
      })
    }, msPerWord)
    return () => window.clearInterval(id)
  }, [active, total, holdSteps, msPerWord])

  const shown = active ? Math.min(total, state.step) : total
  const isStreaming = active && state.step < total
  const visibleText = shown >= total ? fullText : words.slice(0, shown).join(' ')
  return { visibleText, wordCount: shown, isStreaming, cycle: state.cycle }
}

export interface SimulatedAgentState {
  phase: number
  isLive: boolean
  isRunning: boolean
  elapsedSeconds: number
  liveStatusText: string
  timeline: ExecutionTimelineEntry[]
  tools: NormalizedToolStep[]
  aggregatedThinking: string
  activityItems: Array<
    | { id: string; type: 'trace'; kind: 'thinking'; label: string; detail: string }
    | { id: string; type: 'tool'; action: 'read' | 'run' | 'edit'; target: string; additions?: number; deletions?: number }
  >
  summaryText: string
  cycle: number
}

const SIM_READ_OK: NormalizedToolStep = {
  id: 'sim-read',
  name: 'read_file',
  args_preview: '{"path":"crates/zenko-core/src/ui.rs"}',
  status: 'ok',
  duration_ms: 8,
  content: 'pub struct ChatPageSlotConfig { ... }',
}

const SIM_READ_RUNNING: NormalizedToolStep = {
  ...SIM_READ_OK,
  status: 'running',
  duration_ms: undefined,
}

const SIM_SHELL_OK: NormalizedToolStep = {
  id: 'sim-shell',
  name: 'shell_exec',
  args_preview: '{"command":"cargo test --workspace"}',
  status: 'ok',
  duration_ms: 412,
  content: 'test result: ok. 101 passed; 0 failed',
}

const SIM_SHELL_RUNNING: NormalizedToolStep = {
  ...SIM_SHELL_OK,
  status: 'running',
  duration_ms: undefined,
}

const SIM_DIFF_OK: NormalizedToolStep = {
  id: 'sim-diff',
  name: 'edit_file',
  args_preview: '{"path":"crates/zenko-core/src/ui.rs"}',
  status: 'ok',
  duration_ms: 14,
  diff: '+++ b/crates/zenko-core/src/ui.rs\n@@ -281,3 +281,5 @@\n+    pub show_glow: bool,\n+    pub show_particles: bool,',
  content: 'Updated ui.rs cleanly',
}

/**
 * Loops through a realistic multi-step agent turn:
 *   0: Thinking streaming...
 *   1: Thinking done -> Tool call running (read_file)
 *   2: Tool done -> Interim agent commentary
 *   3: Thinking 2 -> Tool call running (cargo test)
 *   4: Completed (5 steps) -> holds cleanly so auto-collapse & completed cards are visible
 */
export function useSimulatedAgentRun(enabled: boolean, replayTick = 0): SimulatedAgentState {
  const reduce = useReducedMotion() ?? false
  const active = enabled && !reduce

  const [tick, setTick] = useState<{ step: number; cycle: number }>({
    step: active ? 0 : 4,
    cycle: 0,
  })

  useEffect(() => {
    setTick((prev) => ({ step: active ? 0 : 4, cycle: prev.cycle + 1 }))
  }, [replayTick, active])

  useEffect(() => {
    if (!active) return
    // Phases 0..3 advance every ~1.25s; phase 4 & 5 hold completed view for ~2.5s before restarting
    const id = window.setInterval(() => {
      setTick((prev) => {
        if (prev.step < 5) return { step: prev.step + 1, cycle: prev.cycle }
        return { step: 0, cycle: prev.cycle + 1 }
      })
    }, 1250)
    return () => window.clearInterval(id)
  }, [active])

  const phase = active ? Math.min(4, tick.step) : 4

  return useMemo<SimulatedAgentState>(() => {
    const isCompleted = phase >= 4
    const timeline: ExecutionTimelineEntry[] = []

    if (phase === 0) {
      timeline.push({
        id: 't1',
        kind: 'thinking',
        active: true,
        durationMs: 1100,
        text: 'Inspecting crates/zenko-core/src/ui.rs and checking workspace test targets...',
      })
    } else {
      timeline.push({
        id: 't1',
        kind: 'thinking',
        durationMs: 1400,
        text: 'Inspecting crates/zenko-core/src/ui.rs and checking workspace test targets.',
      })
    }

    if (phase === 1) {
      timeline.push({ id: 'tl1', kind: 'tools', tools: [SIM_READ_RUNNING] })
    } else if (phase >= 2) {
      timeline.push({ id: 'tl1', kind: 'tools', tools: [SIM_READ_OK] })
    }

    if (phase >= 2) {
      timeline.push({
        id: 'n1',
        kind: 'note',
        active: phase === 2,
        text: 'Found schema registry — running workspace test suite and applying patch.',
      })
    }

    if (phase === 3) {
      timeline.push({
        id: 't2',
        kind: 'thinking',
        active: true,
        durationMs: 900,
        text: 'Verifying cargo test --workspace before finalizing response...',
      })
      timeline.push({ id: 'tl2', kind: 'tools', tools: [SIM_SHELL_RUNNING] })
    } else if (phase >= 4) {
      timeline.push({
        id: 't2',
        kind: 'thinking',
        durationMs: 1200,
        text: 'Workspace tests passed with zero warnings. Ready to present summary.',
      })
      timeline.push({ id: 'tl2', kind: 'tools', tools: [SIM_SHELL_OK, SIM_DIFF_OK] })
    }

    const tools =
      phase === 0
        ? []
        : phase === 1
          ? [SIM_READ_RUNNING]
          : phase === 2
            ? [SIM_READ_OK]
            : phase === 3
              ? [SIM_READ_OK, SIM_SHELL_RUNNING]
              : [SIM_READ_OK, SIM_SHELL_OK, SIM_DIFF_OK]

    const statusByPhase = [
      'Thinking through crate graph...',
      'Reading crates/zenko-core/src/ui.rs...',
      'Drafting execution plan...',
      'Running cargo test --workspace...',
      'Completed 5 steps',
    ]

    const aggregatedThinking = timeline
      .filter((e): e is Extract<ExecutionTimelineEntry, { kind: 'thinking' }> => e.kind === 'thinking')
      .map((e) => e.text)
      .join('\n\n')

    const activityItems: SimulatedAgentState['activityItems'] = [
      {
        id: 'ai-think',
        type: 'trace',
        kind: 'thinking',
        label: isCompleted ? 'Thought for 3s' : 'Thinking...',
        detail: 'Checking crate layout & schema tokens',
      },
      ...(phase >= 1
        ? [
            {
              id: 'ai-read',
              type: 'tool' as const,
              action: 'read' as const,
              target: phase === 1 ? 'crates/zenko-core/src/ui.rs · running' : 'crates/zenko-core/src/ui.rs · 8ms',
            },
          ]
        : []),
      ...(phase >= 3
        ? [
            {
              id: 'ai-run',
              type: 'tool' as const,
              action: 'run' as const,
              target: phase === 3 ? 'cargo test --workspace · running' : 'cargo test --workspace · 412ms',
            },
          ]
        : []),
      ...(phase >= 4
        ? [
            {
              id: 'ai-edit',
              type: 'tool' as const,
              action: 'edit' as const,
              target: 'crates/zenko-core/src/ui.rs',
              additions: 2,
              deletions: 0,
            },
          ]
        : []),
    ]

    return {
      phase,
      isLive: !isCompleted,
      isRunning: !isCompleted,
      elapsedSeconds: phase + 1,
      liveStatusText: statusByPhase[phase] || 'Working...',
      timeline,
      tools,
      aggregatedThinking,
      activityItems,
      summaryText: 'Completed 5 steps',
      cycle: tick.cycle,
    }
  }, [phase, tick.cycle])
}

export function useSimulatedTicker(
  intervalMs: number,
  maxSteps: number,
  enabled: boolean,
  replayTick = 0,
): number {
  const reduce = useReducedMotion() ?? false
  const active = enabled && !reduce
  const [step, setStep] = useState(0)

  useEffect(() => {
    setStep(0)
  }, [replayTick, active])

  useEffect(() => {
    if (!active) return
    const id = window.setInterval(() => {
      setStep((s) => (s + 1) % maxSteps)
    }, intervalMs)
    return () => window.clearInterval(id)
  }, [active, intervalMs, maxSteps])

  return step
}

// ─── Individual Live Animated Preview Micro-Stages ────────────────────────────

const STREAM_SAMPLE_MD =
  'Daemon healthy at **28.4 MB VmRSS** with **SQLite WAL** and `0 warnings`.'
const STREAM_SAMPLE_PLAIN =
  'Daemon healthy at 28.4 MB VmRSS with SQLite WAL mode and zero warnings across all crates.'

function LiveStreamingVariant({
  style,
  ui,
  playing,
  replayTick,
}: {
  style: string
  ui: UiCustomization
  playing: boolean
  replayTick: number
}) {
  const { visibleText, wordCount, isStreaming, cycle } = useSimulatedTokenStream(
    STREAM_SAMPLE_MD,
    playing,
    replayTick,
    78,
    20,
  )
  const plainStream = useSimulatedTokenStream(STREAM_SAMPLE_PLAIN, playing, replayTick, 74, 20)
  const parsedSegments = useMemo(() => splitIntoStreamingSegments(STREAM_SAMPLE_MD), [])

  if (style === 'chatcn_streaming_text') {
    return (
      <div className="w-full text-[12.5px]">
        <ChatCnStreamingText streaming={isStreaming}>
          <MarkdownProse text={visibleText} markdownStyle={ui.components.chat_page.markdown_style} />
        </ChatCnStreamingText>
      </div>
    )
  }
  if (style === 'interior_stream') {
    return (
      <div key={`${replayTick}-${cycle}`} className="w-full text-[12.5px]">
        <InteriorStreamingText
          text={STREAM_SAMPLE_PLAIN}
          tokensPerSecond={22}
          showSkip={false}
          label="Interior live stream"
        />
      </div>
    )
  }
  if (style === 'kobra_stream') {
    return (
      <div className="w-full text-[12.5px]">
        <KobraStreamingText text={plainStream.visibleText} streaming={plainStream.isStreaming} />
      </div>
    )
  }
  if (style === 'transitions_stream') {
    return (
      <div className="w-full text-[12.5px]">
        <TransitionsStreamingText text={plainStream.visibleText} streaming={plainStream.isStreaming} />
      </div>
    )
  }
  if (style === 'aui_streaming_text') {
    return (
      <div className="w-full text-[12.5px]">
        <StreamingText
          segments={parsedSegments.segments}
          count={Math.min(parsedSegments.wordCount, wordCount)}
          streaming={isStreaming}
        />
      </div>
    )
  }
  if (style === 'easeui_stream') {
    return (
      <div className="w-full text-[12.5px]">
        <EaseStreamingResponse
          status={isStreaming ? 'streaming' : 'complete'}
          copyText={STREAM_SAMPLE_MD}
          showFeedback
        >
          <div className="inline">
            <MarkdownProse text={visibleText} />
            {isStreaming && (
              <span className="ml-1 inline-block h-3.5 w-1.5 animate-pulse rounded-xs bg-[var(--accent)] align-middle" />
            )}
          </div>
        </EaseStreamingResponse>
      </div>
    )
  }
  if (style === 'rareui_stream') {
    return (
      <div key={`${replayTick}-${cycle}`} className="w-full text-[12.5px]">
        <RareStreamingResponse
          text={STREAM_SAMPLE_MD}
          status={playing ? 'streaming' : 'done'}
          ink="var(--accent)"
          actions={false}
        />
      </div>
    )
  }
  if (style === 'beui_stream') {
    return (
      <div className="w-full text-[12.5px]">
        <StreamingResponse
          status={isStreaming ? 'streaming' : 'complete'}
          copyText={STREAM_SAMPLE_MD}
          showActions={false}
          announce={false}
        >
          <div className="inline">
            <MarkdownProse text={visibleText} />
            {isStreaming && (
              <span className="ml-1 inline-block h-3.5 w-[2px] animate-pulse bg-[var(--accent)] align-middle" />
            )}
          </div>
        </StreamingResponse>
      </div>
    )
  }
  return (
    <div className="w-full text-[12.5px]">
      <MarkdownProse text={visibleText} />
      {isStreaming && (
        <span className="mt-1 inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />
      )}
    </div>
  )
}

function LiveExecutionFlowVariant({
  mode,
  ui,
  playing,
  replayTick,
}: {
  mode: NonNullable<ComponentSlots['chat_page']['execution_flow_mode']>
  ui: UiCustomization
  playing: boolean
  replayTick: number
}) {
  const sim = useSimulatedAgentRun(playing, replayTick)
  const chatSlot = useMemo(
    () => ({
      ...ui.components.chat_page,
      execution_flow_mode: mode,
    }),
    [ui.components.chat_page, mode],
  )
  const shouldAutoCollapse =
    !sim.isLive && chatSlot.chain_collapse_on_complete !== false && mode !== 'split_two_cards'

  return (
    <div className="pointer-events-none flex w-full flex-col gap-2">
      <div className="flex items-center justify-between font-mono text-[9.5px] text-[var(--muted)]">
        <span className="inline-flex items-center gap-1.5">
          <span
            className={cn(
              'h-1.5 w-1.5 rounded-full',
              sim.isLive ? 'bg-[var(--accent)] animate-pulse' : 'bg-[var(--muted)]/55',
            )}
          />
          {sim.isLive ? `Live · ${sim.elapsedSeconds}s` : 'Completed'}
        </span>
        <span>{sim.isLive ? sim.liveStatusText : 'Auto-collapsed / Final'}</span>
      </div>
      <div className="w-full origin-top">
        <AgentExecutionChain
          timeline={sim.timeline}
          isLive={sim.isLive}
          isRunning={sim.isRunning}
          liveStatusText={sim.liveStatusText}
          elapsedLabel={`${sim.elapsedSeconds}s`}
          summaryText={sim.summaryText}
          thoughtDurationLabel="3s"
          thoughtDurationSeconds={3}
          aggregatedThinking={sim.aggregatedThinking}
          aggregatedTools={sim.tools}
          activityItems={sim.activityItems}
          chatSlot={chatSlot}
          showThinking={true}
          open={!shouldAutoCollapse}
          onOpenChange={() => {}}
        />
      </div>
      {!sim.isLive && (
        <div className="rounded-[var(--radius-sm)] border border-[var(--border)]/50 bg-[var(--surface)]/45 px-2.5 py-1.5 text-[11px] text-[var(--fg)]/85">
          101 tests passed — schema updated cleanly.
        </div>
      )}
    </div>
  )
}

function LiveActivityStyleVariant({
  activityStyle,
  ui,
  playing,
  replayTick,
}: {
  activityStyle: NonNullable<ComponentSlots['chat_page']['activity_style']>
  ui: UiCustomization
  playing: boolean
  replayTick: number
}) {
  const sim = useSimulatedAgentRun(playing, replayTick)
  const chatSlot = ui.components.chat_page

  return (
    <div className="pointer-events-none w-full">
      <ActivityDisplay
        style={activityStyle}
        diffStyle={chatSlot.diff_style}
        shellStyle={chatSlot.shell_style}
        fileTreeStyle={chatSlot.file_tree_style}
        webSearchStyle={chatSlot.web_search_style}
        status={sim.isLive ? 'working' : 'complete'}
        statusLabel={sim.isLive ? sim.liveStatusText : 'Completed 3 steps'}
        durationSeconds={sim.elapsedSeconds}
        durationLabel={`${sim.elapsedSeconds}s`}
        defaultOpen={true}
        tools={sim.tools.length > 0 ? sim.tools : [SIM_READ_RUNNING]}
        items={sim.activityItems}
      />
    </div>
  )
}

const THINKING_SAMPLE =
  'Checking SQLite WAL page cache and verifying mimalloc footprint across all 8 workspace crates before applying patch.'

function LiveThinkingVariant({
  thinkingStyle,
  playing,
  replayTick,
}: {
  thinkingStyle: string
  playing: boolean
  replayTick: number
}) {
  const { visibleText, isStreaming } = useSimulatedTokenStream(
    THINKING_SAMPLE,
    playing,
    replayTick,
    72,
    22,
  )

  if (thinkingStyle === 'hidden') {
    return (
      <div className="w-full rounded-xl border border-dashed border-[var(--border)] px-3 py-4 text-center font-mono text-[11px] text-[var(--muted)]">
        Reasoning traces hidden
      </div>
    )
  }
  if (thinkingStyle === 'aimran_stretchtext') {
    return (
      <div className="w-full text-[12px]">
        <Stretchtext
          size={13}
          mainColor="var(--accent)"
          secondaryColor="color-mix(in srgb, var(--accent) 26%, var(--surface))"
          segments={[
            { kind: 'text', text: 'Verified ' },
            { kind: 'expand', id: 's1', trigger: 'SQLite WAL', detail: ' (28.4 MB RSS)' },
            { kind: 'text', text: ' & ' },
            { kind: 'expand', id: 's2', trigger: '101 tests', detail: ' across 8 crates' },
          ]}
        />
      </div>
    )
  }
  if (thinkingStyle === 'chatcn_reasoning') {
    return (
      <div className="w-full">
        <ChatCnReasoning
          durationLabel={isStreaming ? 'live' : '3s'}
          defaultOpen={true}
          text={visibleText}
        />
      </div>
    )
  }
  if (thinkingStyle === 'kobra_reasoning') {
    return (
      <div className="w-full">
        <KobraReasoningSteps
          durationLabel={isStreaming ? 'live' : '3s'}
          defaultOpen={true}
          thinking={visibleText}
        />
      </div>
    )
  }
  if (thinkingStyle === 'transitions_reasoning') {
    return (
      <div className="w-full">
        <TransitionsReasoningStream height={74} text={visibleText} />
      </div>
    )
  }
  if (thinkingStyle === 'inline_quote') {
    return (
      <div className="w-full border-l-2 border-[var(--accent)]/55 pl-3 font-mono text-[11px] leading-relaxed text-[var(--muted)]">
        {visibleText}
        {isStreaming && (
          <span className="ml-1 inline-block h-2.5 w-1 animate-pulse bg-[var(--accent)] align-middle" />
        )}
      </div>
    )
  }
  return (
    <div className="flex w-full flex-col gap-1.5">
      <div
        className={cn(
          'inline-flex w-fit items-center gap-1.5 text-[11.5px] text-[var(--muted)]',
          thinkingStyle === 'minimal_bar' &&
            'rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 py-0.5 font-mono text-[10.5px]',
        )}
      >
        <Clock size={11.5} className={isStreaming ? 'text-[var(--accent)] animate-pulse' : ''} />
        <span className="font-medium">{isStreaming ? 'Thinking...' : 'Thought for 3s'}</span>
        <ChevronDown size={12} className="rotate-180" />
      </div>
      <div className="border-l border-[var(--border)] pl-3 font-mono text-[11px] leading-relaxed text-[var(--muted)]">
        <span className="mb-0.5 flex items-center gap-1 text-[10px] uppercase tracking-wider">
          <BrainIcon size={11} style={{ color: 'var(--accent)' }} /> Trace
        </span>
        {visibleText}
      </div>
    </div>
  )
}

const LOADING_PHRASES = [
  'Thinking through plan...',
  'Reading crates/zenko-core...',
  'Running workspace tests...',
  'Synthesizing answer...',
]

function LiveLoadingVariant({
  loadingStyle,
  loaderVariant,
  playing,
  replayTick,
}: {
  loadingStyle: NonNullable<ComponentSlots['chat_page']['loading_style']>
  loaderVariant: LoaderVariant
  playing: boolean
  replayTick: number
}) {
  const tick = useSimulatedTicker(1400, LOADING_PHRASES.length, playing, replayTick)
  return (
    <div className="flex w-full items-center justify-center py-2">
      <LoadingStatusBar
        loadingStyle={loadingStyle}
        loaderVariant={loaderVariant}
        label={LOADING_PHRASES[tick]}
        elapsedLabel={`${tick + 1}s`}
        active={playing}
      />
    </div>
  )
}

function LiveComposerBeamVariant({
  beamAnimation,
  ui,
  activeMode,
  playing,
}: {
  beamAnimation: NonNullable<ComponentSlots['composer']['border_animation']>
  ui: UiCustomization
  activeMode: 'dark' | 'light'
  playing: boolean
}) {
  return (
    <div className="w-full max-w-[260px] py-1">
      <ComposerBeam
        animation={beamAnimation}
        trigger="always"
        colorVariant={ui.components.composer.beam_color_variant || 'theme_accent'}
        strength={ui.components.composer.beam_strength ?? 0.78}
        shellVariant="floating_card"
        isWorking={playing}
        isFocused={true}
        themeMode={activeMode}
      >
        <div className="flex items-center justify-between gap-2 rounded-[16px] border border-[var(--border)] bg-[var(--surface)] px-3 py-2.5 text-[11.5px] text-[var(--muted)]">
          <span className="truncate">Running workspace build...</span>
          <span className="grid h-6 w-6 shrink-0 place-items-center rounded-lg bg-[var(--accent)] text-[var(--primary-fg)]">
            <ArrowUp size={12} />
          </span>
        </div>
      </ComposerBeam>
    </div>
  )
}

const CARET_TYPING_PHRASE = 'Audit workspace & run tests'

function LiveCaretVariant({
  caretStyle,
  playing,
  replayTick,
}: {
  caretStyle: string
  playing: boolean
  replayTick: number
}) {
  const tick = useSimulatedTicker(120, CARET_TYPING_PHRASE.length + 12, playing, replayTick)
  const chars = playing ? Math.min(CARET_TYPING_PHRASE.length, tick + 4) : 14
  const typed = CARET_TYPING_PHRASE.slice(0, chars)

  const renderCaret = () => {
    if (caretStyle === 'terminal_block') {
      return <span className="ml-px inline-block h-[14px] w-[7px] animate-pulse rounded-[1px] bg-[var(--accent)] align-middle" />
    }
    if (caretStyle === 'hollow_block') {
      return <span className="ml-px inline-block h-[14px] w-[7px] animate-pulse rounded-[1px] border border-[var(--accent)] align-middle" />
    }
    if (caretStyle === 'underline_bar') {
      return <span className="ml-px inline-block h-[2px] w-[8px] translate-y-[4px] animate-pulse bg-[var(--accent)] align-middle" />
    }
    if (caretStyle === 'thick_pillar') {
      return <span className="ml-px inline-block h-[15px] w-[3px] animate-pulse rounded-full bg-[var(--accent)] align-middle" />
    }
    if (caretStyle === 'glow_beam') {
      return (
        <span
          className="ml-px inline-block h-[15px] w-[2px] animate-pulse rounded-full bg-[var(--accent)] align-middle"
          style={{ boxShadow: '0 0 8px var(--accent)' }}
        />
      )
    }
    if (caretStyle === 'chatcn_streaming_caret') {
      return <span className="ml-0.5 inline-block h-[14px] w-[2px] animate-pulse rounded-full bg-[var(--accent)] align-middle" />
    }
    if (caretStyle === 'native_default') {
      return <span className="ml-px inline-block h-[14px] w-[1.5px] animate-pulse bg-[var(--fg)] align-middle" />
    }
    return <span className="ml-px inline-block h-[15px] w-[2px] animate-pulse rounded-full bg-[var(--accent)] align-middle" />
  }

  return (
    <div className="flex w-full items-center rounded-xl border border-[var(--border)] bg-[var(--surface)] px-3 py-2.5 font-mono text-[11.5px] text-[var(--fg)]">
      <span className="truncate">{typed}</span>
      {renderCaret()}
    </div>
  )
}

function LiveMotionPresetVariant({
  preset,
  playing,
}: {
  preset: string
  playing: boolean
}) {
  const reduce = useReducedMotion() ?? false
  const duration =
    preset === 'reduced' ? 0.01 : preset === 'calm' ? 1.4 : preset === 'fluid' ? 0.95 : 0.48
  const ease: [number, number, number, number] =
    preset === 'fluid' ? [0.22, 1, 0.36, 1] : preset === 'calm' ? [0.4, 0, 0.2, 1] : [0.16, 1, 0.3, 1]

  return (
    <div className="flex w-full flex-col items-center gap-3 px-2">
      <div className="relative h-8 w-full max-w-[200px] overflow-hidden rounded-full border border-[var(--border)] bg-[var(--surface)] p-1">
        <motion.div
          className="h-6 w-14 rounded-full bg-[var(--accent)]"
          animate={
            playing && !reduce && preset !== 'reduced'
              ? { x: [0, 134, 0] }
              : { x: 67 }
          }
          transition={
            playing && !reduce && preset !== 'reduced'
              ? { duration: duration * 2.2, ease, repeat: Infinity, repeatDelay: 0.35 }
              : { duration: 0 }
          }
        />
      </div>
      <span className="font-mono text-[10px] text-[var(--muted)]">
        {preset === 'reduced' ? 'Instant transitions (0ms)' : `${Math.round(duration * 1000)}ms curve`}
      </span>
    </div>
  )
}

function LiveButtonMotionVariant({
  motionStyle,
  playing,
}: {
  motionStyle: string
  playing: boolean
}) {
  const reduce = useReducedMotion() ?? false
  if (motionStyle === 'animated_beui') {
    return <AnimatedButton className="px-3 py-1.5 text-[12px]">Run Task</AnimatedButton>
  }
  if (motionStyle === 'liquid_fill') {
    return <LiquidButton className="px-3 py-1.5 text-[12px]">Run Task</LiquidButton>
  }
  return (
    <motion.button
      type="button"
      className="z-btn z-btn-primary z-btn-sm pointer-events-none"
      animate={
        !playing || reduce || motionStyle === 'none'
          ? undefined
          : motionStyle === 'tactile_press'
            ? { scale: [1, 0.94, 1] }
            : { y: [0, -3, 0] }
      }
      transition={{ duration: 1.5, repeat: Infinity, repeatDelay: 0.6 }}
    >
      Run Task
    </motion.button>
  )
}

function LiveThemeTransitionVariant({
  variant,
  playing,
}: {
  variant: string
  playing: boolean
}) {
  const reduce = useReducedMotion() ?? false
  return (
    <div className="relative flex h-16 w-full max-w-[180px] items-center justify-center overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface)]">
      <div className="flex w-full items-center justify-between px-3 font-mono text-[9.5px] text-[var(--muted)]">
        <span>Dark</span>
        <span>Light</span>
      </div>
      <motion.div
        className={cn(
          'pointer-events-none absolute inset-0 bg-[var(--accent)]/25',
          variant.includes('circle') ? 'rounded-full' : '',
        )}
        animate={
          !playing || reduce || variant === 'none'
            ? { opacity: 0.2 }
            : variant.includes('circle')
              ? { scale: [0.1, 1.45, 0.1], opacity: [0.55, 0.18, 0.55] }
              : { x: ['-100%', '100%'] }
        }
        transition={{ duration: 2.2, repeat: Infinity, ease: 'easeInOut' }}
      />
    </div>
  )
}

function LiveTooltipMotionVariant({
  motionKind,
  playing,
}: {
  motionKind: string
  playing: boolean
}) {
  const reduce = useReducedMotion() ?? false
  return (
    <div className="flex flex-col items-center gap-2">
      <motion.span
        className="rounded-full border border-[var(--accent)]/45 bg-[var(--card)] px-2.5 py-1 font-mono text-[10.5px] text-[var(--fg)] shadow-md"
        animate={
          !playing || reduce || motionKind === 'instant'
            ? { opacity: 1, y: 0, scale: 1 }
            : motionKind === 'scale'
              ? { scale: [0.85, 1, 0.85], opacity: [0.5, 1, 0.5] }
              : motionKind === 'fade'
                ? { opacity: [0.3, 1, 0.3] }
                : { y: [5, 0, 5], opacity: [0.45, 1, 0.45] }
        }
        transition={{ duration: 1.8, repeat: Infinity, ease: 'easeInOut' }}
      >
        Cmd+K Search
      </motion.span>
      <span className="rounded-md border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[10px] text-[var(--muted)]">
        Hover target
      </span>
    </div>
  )
}

// ─── Static & Sample Data for Real-Component Variant Cards ────────────────────

const MINI_TABLE_COLUMNS = [
  { key: 'crate', label: 'Crate', priority: 'primary' as const },
  { key: 'rss', label: 'RSS', format: { kind: 'number' as const, decimals: 1 } },
]
const MINI_TABLE_ROWS = [
  { crate: 'zenko-core', rss: 6.2 },
  { crate: 'zenko-webui', rss: 3.8 },
]
const MINI_FILE_NODES = [
  { path: 'crates/zenko-core', name: 'zenko-core', depth: 0, kind: 'folder' as const },
  { path: 'crates/zenko-core/ui.rs', name: 'ui.rs', depth: 1, kind: 'file' as const, additions: 14, deletions: 2 },
]
const MINI_SEARCH_RESULTS = [
  { title: 'Zenko Native Runtime', domain: 'rust-lang.org', url: 'https://rust-lang.org' },
]
const MINI_CITATIONS = [
  { id: 'c1', title: 'Zenko Architecture', domain: 'docs.zenko.local', url: 'https://rust-lang.org' },
]
const MINI_BADGES: ZenkoVaultBadge[] = [
  { id: 'b1', kind: 'skill', prefix: 'skill', label: 'rust-review', change: 'updated', actionLabel: 'patched' },
  { id: 'b2', kind: 'memory', prefix: 'memory', label: 'MEMORY.md', change: 'added', actionLabel: 'saved' },
]
const MINI_CHIPS = MINI_BADGES.map((b) => ({
  id: b.id,
  text: `${b.prefix}: ${b.label}`,
  change: b.change,
}))
const MINI_APPROVAL = {
  id: 'mini-apr',
  session_id: 'preview',
  call_id: 'c1',
  tool_name: 'shell_exec',
  args_preview: '{"command":"cargo test"}',
  risk: 'moderate' as const,
  status: 'pending',
  created_at: new Date().toISOString(),
}

// ─── Main Declarative Live Variant Dispatcher ─────────────────────────────────

export function LiveVariantPreview({
  path,
  value,
  ui,
  activeModel,
  activeMode,
  playing,
  replayTick,
}: {
  path: string
  value: string
  ui: UiCustomization
  activeModel: string
  activeMode: 'dark' | 'light'
  playing: boolean
  replayTick: number
}): ReactNode {
  const chatSlot = ui.components.chat_page

  const DISPATCH: Record<string, () => ReactNode> = {
    'components.chat_page.streaming_style': () => (
      <LiveStreamingVariant style={value} ui={ui} playing={playing} replayTick={replayTick} />
    ),

    'components.chat_page.execution_flow_mode': () => (
      <LiveExecutionFlowVariant
        mode={value as NonNullable<ComponentSlots['chat_page']['execution_flow_mode']>}
        ui={ui}
        playing={playing}
        replayTick={replayTick}
      />
    ),

    'components.chat_page.activity_style': () => (
      <LiveActivityStyleVariant
        activityStyle={value as NonNullable<ComponentSlots['chat_page']['activity_style']>}
        ui={ui}
        playing={playing}
        replayTick={replayTick}
      />
    ),

    'components.chat_page.thinking_style': () => (
      <LiveThinkingVariant thinkingStyle={value} playing={playing} replayTick={replayTick} />
    ),

    'components.chat_page.loading_style': () => (
      <LiveLoadingVariant
        loadingStyle={value as NonNullable<ComponentSlots['chat_page']['loading_style']>}
        loaderVariant={(chatSlot.loader_variant || 'dot-matrix') as LoaderVariant}
        playing={playing}
        replayTick={replayTick}
      />
    ),

    'components.chat_page.loader_variant': () => (
      <div className="flex flex-col items-center gap-2 py-2">
        <Loader variant={value as LoaderVariant} size={28} />
        <span className="font-mono text-[10px] text-[var(--muted)]">{value}</span>
      </div>
    ),

    'components.composer.border_animation': () => (
      <LiveComposerBeamVariant
        beamAnimation={value as NonNullable<ComponentSlots['composer']['border_animation']>}
        ui={ui}
        activeMode={activeMode}
        playing={playing}
      />
    ),

    'surface.input_caret_style': () => (
      <LiveCaretVariant caretStyle={value} playing={playing} replayTick={replayTick} />
    ),

    'surface.link_hover_style': () => (
      <div className="flex flex-col items-center gap-2 py-1" onClick={(e) => e.stopPropagation()}>
        <LineHoverLink
          variant={value as LineHoverVariant}
          href="#preview-link"
          onClick={(e) => e.preventDefault()}
          className="text-[13.5px] font-medium text-[var(--fg)]"
        >
          Inspect Zenko Docs
        </LineHoverLink>
        <span className="font-mono text-[9.5px] text-[var(--muted)]">Hover to test motion</span>
      </div>
    ),

    'motion.preset': () => <LiveMotionPresetVariant preset={value} playing={playing} />,

    'buttons.motion': () => <LiveButtonMotionVariant motionStyle={value} playing={playing} />,

    'motion.theme_transition': () => <LiveThemeTransitionVariant variant={value} playing={playing} />,

    'motion.theme_toggle_icon': () => (
      <div className="flex items-center gap-3" onClick={(e) => e.stopPropagation()}>
        <ThemeToggle
          mode={activeMode}
          variant={ui.motion.theme_transition || 'circle-blur'}
          iconVariant={value as UiCustomization['motion']['theme_toggle_icon']}
          start="center"
          onToggle={() => {}}
          className="h-10 w-10 rounded-xl border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]"
          iconClassName="size-4.5"
        />
        <span className="font-mono text-[10.5px] text-[var(--muted)]">{value}</span>
      </div>
    ),

    'surface.tooltip_motion': () => (
      <LiveTooltipMotionVariant motionKind={value} playing={playing} />
    ),

    'surface.tooltip_style': () => (
      <span
        className={cn(
          'rounded-full px-3 py-1 font-mono text-[11px] text-[var(--fg)]',
          value === 'accent_edge' && 'border border-[var(--accent)]/60 bg-[var(--card)] shadow-md',
          value === 'minimal' && 'border border-[var(--border)] bg-[var(--surface)]',
          value === 'solid_invert' && 'bg-[var(--fg)] text-[var(--bg)]',
          value === 'glass' && 'border border-[var(--border)]/70 bg-[var(--card)]/75 backdrop-blur-md',
        )}
      >
        Search workspace (⌘K)
      </span>
    ),

    'motion.orb_style': () => (
      <div className="flex items-center justify-center py-2">
        {value === 'hidden' ? (
          <span className="font-mono text-[11px] text-[var(--muted)]">Hidden</span>
        ) : (
          <AgentAvatar
            variant={value as UiCustomization['motion']['orb_style']}
            frame={chatSlot.agent_avatar_frame || 'squircle'}
            icons={ui.icons}
            size={44}
          />
        )}
      </div>
    ),

    'components.chat_page.user_avatar': () => (
      <div className="flex items-center justify-center py-2">
        {value === 'hidden' ? (
          <span className="font-mono text-[11px] text-[var(--muted)]">Hidden</span>
        ) : (
          <UserAvatar
            variant={value as NonNullable<ComponentSlots['chat_page']['user_avatar']>}
            frame={chatSlot.user_avatar_frame || 'circle'}
            icons={ui.icons}
            size={40}
          />
        )}
      </div>
    ),

    'components.chat_page.user_bubble': () => (
      <div className="flex w-full justify-end">
        {value === 'easeui_bubble' ? (
          <EaseMessageBubble align="end" tone="neutral" className="text-[12.5px]">
            Audit workspace tests &amp; RAM
          </EaseMessageBubble>
        ) : (
          <div
            className={cn(
              'max-w-[92%] text-[12.5px]',
              USER_BUBBLE_CLASS[value as ComponentSlots['chat_page']['user_bubble']] ||
                USER_BUBBLE_CLASS.soft_card,
            )}
          >
            Audit workspace tests &amp; RAM
          </div>
        )}
      </div>
    ),

    'components.chat_page.model_badge_style': () => (
      <div className="flex items-center gap-2 text-[12px]">
        <span className="font-semibold text-[var(--fg)]">Zenko</span>
        {value === 'hidden' ? (
          <span className="font-mono text-[10px] text-[var(--muted)]">(hidden)</span>
        ) : (
          <span
            className={
              (MODEL_BADGE_CLASS as Record<string, string>)[value] ||
              MODEL_BADGE_CLASS.bordered_chip
            }
          >
            {activeModel.split('/').pop() || 'claude-sonnet'}
          </span>
        )}
      </div>
    ),

    'components.chat_page.background': () => (
      <div
        data-chat-bg={value}
        className="zenko-chat-bg flex h-[86px] w-full items-center justify-center rounded-xl border border-[var(--border)]/70 bg-[var(--bg)]"
      >
        <span className="rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2.5 py-0.5 font-mono text-[10px] text-[var(--muted)] backdrop-blur-xs">
          {value}
        </span>
      </div>
    ),

    'components.chat_page.code_block_style': () => (
      <div className="pointer-events-none w-full">
        <MarkdownCodeBlock
          className={value === 'aimran_copy_cmd' ? 'language-bash' : 'language-rust'}
          style={value as NonNullable<ComponentSlots['chat_page']['code_block_style']>}
        >
          {value === 'aimran_copy_cmd'
            ? 'just verify'
            : 'pub fn healthy() -> bool {\n    true\n}'}
        </MarkdownCodeBlock>
      </div>
    ),

    'components.chat_page.diff_style': () => (
      <div className="pointer-events-none w-full">
        <SmartToolElement
          tool={SIM_DIFF_OK}
          toolCardStyle="aui_smart"
          diffStyle={value as NonNullable<ComponentSlots['chat_page']['diff_style']>}
        />
      </div>
    ),

    'components.chat_page.shell_style': () => (
      <div className="pointer-events-none w-full">
        <SmartToolElement
          tool={SIM_SHELL_OK}
          toolCardStyle="aui_smart"
          shellStyle={value as NonNullable<ComponentSlots['chat_page']['shell_style']>}
        />
      </div>
    ),

    'surface.table_style': () => (
      <div className="pointer-events-none w-full">
        {value === 'chatcn_table' ? (
          <ChatCnTable
            title="Crates"
            headers={['Crate', 'RSS']}
            rows={[
              ['zenko-core', '6.2 MB'],
              ['zenko-webui', '3.8 MB'],
            ]}
          />
        ) : value === 'uistacks_streaming_table' ? (
          <UiStacksStreamingTable
            title="Crates"
            columns={['Crate', 'RSS']}
            rows={[
              ['zenko-core', '6.2 MB'],
              ['zenko-webui', '3.8 MB'],
            ]}
          />
        ) : (
          <DataTable
            columns={MINI_TABLE_COLUMNS}
            rows={MINI_TABLE_ROWS}
            tableStyle={value as UiCustomization['surface']['table_style']}
          />
        )}
      </div>
    ),

    'components.chat_page.file_tree_style': () => (
      <div className="pointer-events-none w-full">
        <FileTreeDisplay
          style={value as NonNullable<ComponentSlots['chat_page']['file_tree_style']>}
          title="crates/zenko-core"
          visibleCount={MINI_FILE_NODES.length}
          totalAdditions={14}
          totalDeletions={2}
          nodes={MINI_FILE_NODES}
        />
      </div>
    ),

    'components.chat_page.web_search_style': () => (
      <div className="pointer-events-none w-full">
        <WebSearchDisplay
          style={value as NonNullable<ComponentSlots['chat_page']['web_search_style']>}
          query="zenko architecture"
          searching={false}
          results={MINI_SEARCH_RESULTS}
          idPrefix={`ws-${value}`}
        />
      </div>
    ),

    'components.chat_page.approval_style': () => (
      <div className="pointer-events-none w-full">
        <ApprovalElement
          approval={MINI_APPROVAL}
          style={value as NonNullable<ComponentSlots['chat_page']['approval_style']>}
          onResolve={() => {}}
        />
      </div>
    ),

    'components.chat_page.error_state_style': () => (
      <div className="pointer-events-none w-full">
        <ErrorStateDisplay
          style={value as NonNullable<ComponentSlots['chat_page']['error_state_style']>}
          title="Request timed out"
          detail="Upstream closed after 30s."
          retrying={false}
          onRetry={() => {}}
        />
      </div>
    ),

    'components.chat_page.stopped_run_style': () => (
      <div className="pointer-events-none w-full">
        <StoppedRunDisplay
          style={value as NonNullable<ComponentSlots['chat_page']['stopped_run_style']>}
          words={['Checking', 'workspace', 'crates...']}
          reason="Stopped by user"
          onContinue={() => {}}
          onDiscard={() => {}}
        />
      </div>
    ),

    'components.chat_page.skill_badge_style': () => (
      <div className="pointer-events-none flex w-full justify-center">
        {value === 'hidden' ? (
          <span className="font-mono text-[11px] text-[var(--muted)]">Badges hidden</span>
        ) : (
          <SkillAndMemoryBadges
            inline
            style={value as NonNullable<ComponentSlots['chat_page']['skill_badge_style']>}
            skills={['rust-review']}
            chips={MINI_CHIPS}
            badges={MINI_BADGES}
          />
        )}
      </div>
    ),

    'components.chat_page.citations_style': () => (
      <div className="pointer-events-none w-full">
        <CitationsDisplay
          citations={MINI_CITATIONS}
          style={value as NonNullable<ComponentSlots['chat_page']['citations_style']>}
        />
      </div>
    ),

    'components.chat_page.message_actions_style': () => (
      <div className="pointer-events-none w-full">
        <AssistantMessageFooter
          style={value as NonNullable<ComponentSlots['chat_page']['message_actions_style']>}
          text="Daemon healthy at 28.4 MB."
          citations={[]}
          onRegenerate={() => {}}
          tokenMeta={<span className="font-mono text-[10px] text-[var(--muted)]">4.2k tok</span>}
        />
      </div>
    ),

    'components.composer.shell_variant': () => (
      <div
        className={cn(
          'flex w-full items-center justify-between gap-2 px-3.5 py-2.5 text-[11.5px] text-[var(--muted)]',
          value === 'pill_capsule' && 'rounded-[28px] border border-[var(--border)] bg-[var(--card)] shadow-md',
          value === 'minimal_bar' && 'rounded-xl border border-[var(--border)] bg-[var(--surface)]',
          value === 'glass_dock' && 'rounded-[18px] border border-[var(--border)] bg-[var(--card)]/70 backdrop-blur-md shadow-lg',
          value === 'beui_pro_input' && 'rounded-[16px] border border-[var(--border)] bg-[var(--surface)] ring-1 ring-[var(--border)]/60 shadow-lg',
          value === 'motion_brew_prompt' && 'rounded-[22px] border border-[var(--border)] bg-[var(--card)] shadow-lg',
          value === 'floating_card' && 'rounded-[18px] border border-[var(--border)] bg-[var(--surface)] shadow-md',
        )}
      >
        <span>Ask Zenko anything...</span>
        <span className="grid h-6 w-6 place-items-center rounded-lg bg-[var(--accent)] text-[var(--primary-fg)]">
          <ArrowUp size={12} />
        </span>
      </div>
    ),

    'components.composer.send_button_shape': () => {
      const shapeCls =
        value === 'circle'
          ? 'h-9 w-9 rounded-full'
          : value === 'pill_label'
            ? 'h-9 rounded-full px-3.5 gap-1.5 text-[12px] font-medium'
            : value === 'chatcn_send'
              ? 'h-9 rounded-[10px] px-3 gap-1.5 text-[12px] font-medium'
              : 'h-9 w-9 rounded-[10px]'
      return (
        <div className="flex items-center gap-2.5">
          <span className={cn('z-btn z-btn-primary inline-flex items-center justify-center', shapeCls)}>
            <ArrowUp size={14} />
            {(value === 'pill_label' || value === 'chatcn_send') && <span>Send</span>}
          </span>
          <span className={cn('z-btn z-btn-danger inline-flex items-center justify-center', shapeCls)}>
            <ZenkoIcon slot="stop" icons={ui.icons} size={12} />
            {(value === 'pill_label' || value === 'chatcn_send') && <span>Stop</span>}
          </span>
        </div>
      )
    },

    'components.composer.send_button_icon': () => {
      const Icon =
        value === 'send'
          ? Send
          : value === 'sparkles'
            ? Sparkles
            : value === 'corner_up'
              ? CornerDownLeft
              : ArrowUp
      return (
        <span className="z-btn z-btn-primary inline-flex h-9 w-9 items-center justify-center rounded-[10px]">
          <Icon size={15} />
        </span>
      )
    },

    'buttons.style': () => (
      <div className="flex items-center gap-2">
        <span
          className={cn(
            'inline-flex h-8 items-center rounded-lg px-3.5 text-[12px] font-medium',
            value === 'solid' && 'bg-[var(--accent)] text-[var(--primary-fg)]',
            value === 'outline' && 'border border-[var(--accent)] text-[var(--accent)]',
            value === 'soft' && 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-[var(--accent)]',
            value === 'ghost' && 'text-[var(--accent)] hover:bg-[var(--card)]',
          )}
        >
          Primary
        </span>
      </div>
    ),

    'buttons.shape': () => (
      <span
        className={cn(
          'inline-flex h-8 items-center bg-[var(--accent)] px-4 text-[12px] font-medium text-[var(--primary-fg)]',
          value === 'sharp' && 'rounded-[2px]',
          value === 'rounded' && 'rounded-[8px]',
          value === 'pill' && 'rounded-full',
        )}
      >
        Action
      </span>
    ),

    'surface.card_style': () => (
      <div
        className={cn(
          'w-full max-w-[190px] rounded-xl p-3 text-[11px]',
          value === 'minimal_top' && 'border-t-2 border-t-[var(--accent)] border-x border-b border-[var(--border)] bg-[var(--card)]',
          value === 'flat' && 'bg-[var(--surface)]',
          value === 'bordered' && 'border border-[var(--border-strong)] bg-[var(--card)]',
          value === 'elevated' && 'border border-[var(--border)] bg-[var(--card)] shadow-lg',
          value === 'glass' && 'border border-[var(--border)]/70 bg-[var(--card)]/70 backdrop-blur-md',
        )}
      >
        <div className="font-semibold text-[var(--fg)]">Workspace Card</div>
        <div className="mt-0.5 text-[10px] text-[var(--muted)]">Global 60/30/10 tokens</div>
      </div>
    ),

    'surface.tabs_variant': () => (
      <div className="pointer-events-none flex justify-center">
        {value === 'skiper96' ? (
          <ExpandableTabs
            value="overview"
            onValueChange={() => {}}
            items={[
              { id: 'overview', label: 'Overview', icon: <Layers size={13} /> },
              { id: 'activity', label: 'Activity', icon: <Activity size={13} /> },
              { id: 'settings', label: 'Settings', icon: <Settings size={13} /> },
            ]}
          />
        ) : (
          <Tabs value="overview" onValueChange={() => {}} variant={value as UiCustomization['surface']['tabs_variant']}>
            <TabsList>
              <TabsTrigger value="overview">Overview</TabsTrigger>
              <TabsTrigger value="activity">Activity</TabsTrigger>
            </TabsList>
          </Tabs>
        )}
      </div>
    ),

    'surface.alert_style': () => (
      <div className="pointer-events-none w-full">
        {value === 'chatcn_system_notice' ? (
          <ChatCnSystemNotice title="Synced" message="SQLite WAL active." tone="accent" />
        ) : value === 'easeui_alert' ? (
          <EaseAlert variant="success">
            <div>
              <EaseAlertTitle>EaseUI Alert</EaseAlertTitle>
              <EaseAlertDescription>Clean left accent stripe.</EaseAlertDescription>
            </div>
          </EaseAlert>
        ) : value === 'compact' ? (
          <div className="rounded-lg border border-[var(--accent)]/45 bg-[var(--surface)] px-3 py-2 text-[11.5px] text-[var(--fg)]">
            Compact accent strip alert.
          </div>
        ) : (
          <Alert variant="info">
            <AlertIcon />
            <AlertContent>
              <AlertTitle>BeUI Motion Alert</AlertTitle>
              <AlertDescription>Theme-harmonized notice.</AlertDescription>
            </AlertContent>
          </Alert>
        )}
      </div>
    ),

    'surface.toast_style': () => (
      <div
        className={cn(
          'flex items-center gap-2 px-3.5 py-2 text-[11.5px] text-[var(--fg)] shadow-md',
          value === 'pill' && 'rounded-full border border-[var(--border)] bg-[var(--card)]',
          value === 'accent_bar' && 'rounded-lg border border-[var(--border)] border-l-2 border-l-[var(--accent)] bg-[var(--card)]',
          value === 'minimal' && 'rounded-lg border border-[var(--border)] bg-[var(--surface)]',
          value !== 'pill' && value !== 'accent_bar' && value !== 'minimal' && 'rounded-xl border border-[var(--border)] bg-[var(--card)]',
        )}
      >
        <span className="h-2 w-2 rounded-full bg-[var(--accent)]" />
        <span>Profile saved cleanly</span>
      </div>
    ),

    'icons.pack': () => (
      <div className="flex items-center justify-center gap-3.5 py-2">
        {(['chat', 'sparkle', 'terminal', 'graph'] as const).map((slot) => (
          <ZenkoIcon
            key={slot}
            slot={slot}
            icons={{ ...ui.icons, pack: value as UiCustomization['icons']['pack'] }}
            size={20}
            animateAlways={playing}
            className="text-[var(--fg)]"
          />
        ))}
      </div>
    ),

    'components.browser.beam_style': () => (
      <LiveComposerBeamVariant
        beamAnimation={
          value === 'none'
            ? 'none'
            : value === 'md'
              ? 'border_beam_md'
              : value === 'sm'
                ? 'border_beam_sm'
                : value === 'line'
                  ? 'border_beam_line'
                  : value === 'pulse-outside'
                    ? 'border_beam_pulse_out'
                    : 'border_beam_pulse_in'
        }
        ui={ui}
        activeMode={activeMode}
        playing={playing}
      />
    ),

    'components.browser.cursor_style': () => {
      const preset = FALLBACK_BIBATA_PRESETS.find((p) => p.id === value) || FALLBACK_BIBATA_PRESETS[0]
      return (
        <div className="flex items-center justify-center py-2">
          <BibataCursorPreview preset={preset} size={28} />
        </div>
      )
    },
  }

  const renderer = DISPATCH[path]
  if (renderer) return renderer()
  return <StudioOptionThumbnail path={path} value={value} ui={ui} />
}
