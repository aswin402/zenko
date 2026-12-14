import { useEffect, useMemo, useState } from 'react'
import { useReducedMotion } from 'motion/react'
import type { ExecutionTimelineEntry } from '@/components/chat/AgentExecutionChain'
import type { NormalizedToolStep } from '@/components/chat/ChatElements'

/**
 * Preview keys whose full-component showcase plays ONCE cleanly on mount / style switch
 * and then settles to rest — with a quiet floating Replay button inside the showcase corner.
 */
export const REPLAYABLE_PREVIEW_KEYS: ReadonlySet<string> = new Set([
  'chatcn_mode_overview',
  'chatcn_worked_for',
  'chatcn_thinking_indicator',
  'chatcn_reasoning',
  'chatcn_run_status',
  'chatcn_markdown',
  'prompt_model_menu',
  'prompt_permission_menu',
  'prompt_zmode_menu',
  'prompt_menu_panel',
  'chatcn_context_meter_menu',
  'execution_chain',
  'chat_style_presets',
  'chat_layout',
  'streaming_response',
  'agent_activity',
  'thinking_trace',
  'loading_state',
  'loading_status',
  'loader_glyph',
  'composer_animation',
  'input_cursor',
  'knowledge_graph',
  'browser_chrome',
  'browser_beam',
  'browser_cursor',
  'motion_speed',
])

/**
 * Preview keys whose components stay calm at rest and animate purely on hover or click.
 */
export const HOVER_INTERACTIVE_PREVIEW_KEYS: ReadonlySet<string> = new Set([
  'buttons',
  'chat_metadata',
  'model_badge',
  'timestamps',
  'day_dividers',
  'token_cost',
  'skill_badges',
  'memory_badges',
  'citations',
  'mode_float_menu',
  'link_hover',
  'hover_hints',
  'avatars',
  'send_button_focus',
  'card_surfaces',
  'tabs_only',
  'accordion_only',
  'theme_transition',
  'theme_toggle_icon',
  'icon_families',
])

/**
 * Plays a realistic token stream ONCE from start to finish, then stops cleanly and frees its timer.
 * Re-triggers whenever `triggerKey` changes (e.g., user selects a style or clicks Replay).
 */
export function usePlayOnceTokenStream(
  fullText: string,
  triggerKey: string | number,
  msPerWord = 46,
): { visibleText: string; wordCount: number; isStreaming: boolean; done: boolean } {
  const reduce = useReducedMotion() ?? false
  const words = useMemo(() => fullText.split(/\s+/).filter(Boolean), [fullText])
  const total = words.length

  const [step, setStep] = useState<number>(() => (reduce ? total : 1))

  useEffect(() => {
    if (reduce || total === 0) {
      setStep(total)
      return
    }
    setStep(1)
    const id = window.setInterval(() => {
      setStep((prev) => {
        if (prev >= total) {
          window.clearInterval(id)
          return total
        }
        return prev + 1
      })
    }, msPerWord)
    return () => window.clearInterval(id)
  }, [triggerKey, reduce, total, msPerWord])

  const shown = Math.min(total, step)
  const done = shown >= total
  const visibleText = done ? fullText : words.slice(0, shown).join(' ')
  return { visibleText, wordCount: shown, isStreaming: !done, done }
}

/**
 * Runs a single timed burst (e.g., 3.2s) on mount / style switch / Replay, then settles to rest.
 * Zero idle CPU or background looping once complete.
 */
export function usePlayOnceBurst(
  triggerKey: string | number,
  durationMs = 3200,
): { active: boolean; elapsedSeconds: number } {
  const reduce = useReducedMotion() ?? false
  const [active, setActive] = useState<boolean>(() => !reduce)
  const [elapsedSeconds, setElapsedSeconds] = useState(1)

  useEffect(() => {
    if (reduce) {
      setActive(false)
      setElapsedSeconds(Math.max(1, Math.round(durationMs / 1000)))
      return
    }
    setActive(true)
    setElapsedSeconds(1)

    const secTimer = window.setInterval(() => {
      setElapsedSeconds((s) => s + 1)
    }, 1000)

    const stopTimer = window.setTimeout(() => {
      setActive(false)
      window.clearInterval(secTimer)
    }, durationMs)

    return () => {
      window.clearTimeout(stopTimer)
      window.clearInterval(secTimer)
    }
  }, [triggerKey, durationMs, reduce])

  return { active, elapsedSeconds }
}

export interface SimulatedAgentState {
  phase: number
  isLive: boolean
  isRunning: boolean
  done: boolean
  elapsedSeconds: number
  liveStatusText: string
  timeline: ExecutionTimelineEntry[]
  tools: NormalizedToolStep[]
  aggregatedThinking: string
  activityItems: Array<
    | { id: string; type: 'trace'; kind: 'thinking'; label: string; detail: string }
    | {
        id: string
        type: 'tool'
        action: 'read' | 'run' | 'edit'
        target: string
        additions?: number
        deletions?: number
      }
  >
  summaryText: string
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
 * Plays ONE realistic multi-step agent execution sequence from Thinking -> Tools -> Interim Note ->
 * Final Verification -> Completed, then stops cleanly at rest (with zero background polling).
 */
export function usePlayOnceAgentRun(triggerKey: string | number): SimulatedAgentState {
  const reduce = useReducedMotion() ?? false
  const [phase, setPhase] = useState<number>(() => (reduce ? 4 : 0))

  useEffect(() => {
    if (reduce) {
      setPhase(4)
      return
    }
    setPhase(0)
    const id = window.setInterval(() => {
      setPhase((prev) => {
        if (prev >= 4) {
          window.clearInterval(id)
          return 4
        }
        return prev + 1
      })
    }, 950)
    return () => window.clearInterval(id)
  }, [triggerKey, reduce])

  return useMemo<SimulatedAgentState>(() => {
    const isCompleted = phase >= 4
    const timeline: ExecutionTimelineEntry[] = []

    if (phase === 0) {
      timeline.push({
        id: 't1',
        kind: 'thinking',
        active: true,
        durationMs: 900,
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
              target:
                phase === 1
                  ? 'crates/zenko-core/src/ui.rs · running'
                  : 'crates/zenko-core/src/ui.rs · 8ms',
            },
          ]
        : []),
      ...(phase >= 3
        ? [
            {
              id: 'ai-run',
              type: 'tool' as const,
              action: 'run' as const,
              target:
                phase === 3
                  ? 'cargo test --workspace · running'
                  : 'cargo test --workspace · 412ms',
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
      done: isCompleted,
      elapsedSeconds: phase + 1,
      liveStatusText: statusByPhase[phase] || 'Working...',
      timeline,
      tools,
      aggregatedThinking,
      activityItems,
      summaryText: 'Completed 5 steps',
    }
  }, [phase])
}
