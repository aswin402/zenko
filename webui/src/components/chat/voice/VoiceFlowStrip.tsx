'use client'

import { motion, useReducedMotion } from 'motion/react'
import { Activity, Check, Loader2, Mic, Square, X } from 'lucide-react'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { cn } from '@/lib/utils'
import { formatVoiceClock } from '@/components/chat/voice/useVoiceRecorder'
import type { VoiceFlowController } from '@/components/chat/voice/useVoiceFlow'
import type { VoiceInputMode } from '@/lib/voice'

export type VoiceFlowStripStyle = 'minimal_strip' | 'pulse_pill' | 'waveform_bar' | 'mono_hud'

const VOICE_FLOW_STYLE_SET: ReadonlySet<string> = new Set<VoiceFlowStripStyle>([
  'minimal_strip',
  'pulse_pill',
  'waveform_bar',
  'mono_hud',
])

export function normalizeVoiceFlowStyle(raw?: string): VoiceFlowStripStyle {
  return raw && VOICE_FLOW_STYLE_SET.has(raw) ? (raw as VoiceFlowStripStyle) : 'minimal_strip'
}

const TRANSPORT_SHORT_LABELS: Record<string, string> = {
  native_rust_pcm: 'Rust PCM16',
  deepgram_ws: 'Deepgram WS',
  cloud_wav_window: 'Rust VAD',
  browser_speech: 'Browser',
}

/**
 * Ultra-minimal 60/30/10 1-click quick toggle between **Voice Flow** (live words)
 * and **Voice Recorder** (clip + waveform) inside the Prompt Input Shell toolbar.
 */
export function VoiceModeQuickSwitch({
  mode,
  disabled = false,
  onChangeMode,
  className,
}: {
  mode: VoiceInputMode
  disabled?: boolean
  onChangeMode: (next: VoiceInputMode) => void
  className?: string
}) {
  return (
    <div
      data-slot="voice-mode-switch"
      role="group"
      aria-label="Voice input mode"
      className={cn(
        'inline-flex h-7 shrink-0 items-center rounded-full border border-[var(--border)]/80 bg-[var(--surface)]/80 p-0.5 text-[10.5px] font-medium',
        disabled && 'pointer-events-none opacity-50',
        className,
      )}
    >
      <Tooltip content="Voice Flow — stream live words straight into your prompt as you speak">
        <button
          type="button"
          aria-pressed={mode === 'live_flow'}
          onClick={() => onChangeMode('live_flow')}
          className={cn(
            'inline-flex h-6 cursor-pointer items-center gap-1 rounded-full px-2 transition-colors',
            mode === 'live_flow'
              ? 'bg-[var(--card)] text-[var(--fg)] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_40%,var(--border))]'
              : 'text-[var(--muted)] hover:text-[var(--fg)]',
          )}
        >
          <Activity className={cn('size-3', mode === 'live_flow' && 'text-[var(--accent)]')} />
          <span>Flow</span>
        </button>
      </Tooltip>
      <Tooltip content="Voice Recorder — record audio clip with waveform before transcribing">
        <button
          type="button"
          aria-pressed={mode === 'recorder'}
          onClick={() => onChangeMode('recorder')}
          className={cn(
            'inline-flex h-6 cursor-pointer items-center gap-1 rounded-full px-2 transition-colors',
            mode === 'recorder'
              ? 'bg-[var(--card)] text-[var(--fg)] shadow-[0_0_0_1px_color-mix(in_srgb,var(--accent)_40%,var(--border))]'
              : 'text-[var(--muted)] hover:text-[var(--fg)]',
          )}
        >
          <Mic className={cn('size-3', mode === 'recorder' && 'text-[var(--accent)]')} />
          <span>Rec</span>
        </button>
      </Tooltip>
    </div>
  )
}

/**
 * Compact 60/30/10 docked status bar rendered inside the Prompt Input Shell while
 * **Voice Flow** streams live words straight into the visible textarea.
 */
export function VoiceFlowStrip({
  flow,
  styleVariant = 'minimal_strip',
  chromeClassName,
  className,
  onSwitchToRecorder,
}: {
  flow: Pick<
    VoiceFlowController,
    | 'phase'
    | 'speaking'
    | 'elapsedMs'
    | 'bins'
    | 'committedWordCount'
    | 'latencyMs'
    | 'transport'
    | 'providerLabel'
    | 'stop'
  >
  styleVariant?: VoiceFlowStripStyle | string
  chromeClassName?: string
  className?: string
  onSwitchToRecorder?: () => void
}) {
  const reduce = useReducedMotion() ?? false
  const variant = normalizeVoiceFlowStyle(styleVariant)
  const isBusy = flow.phase === 'connecting' || flow.phase === 'flushing'
  const statusWord =
    flow.phase === 'connecting'
      ? 'Connecting'
      : flow.phase === 'flushing'
        ? 'Finalizing'
        : flow.speaking
          ? 'Speaking'
          : 'Listening'
  const transportTag = TRANSPORT_SHORT_LABELS[flow.transport] || flow.providerLabel
  const latencyLabel = flow.latencyMs ? `${flow.latencyMs}ms` : null

  const miniBars = (count: number) => (
    <span aria-hidden="true" className="inline-flex h-3.5 items-center gap-[2px]">
      {flow.bins.slice(0, count).map((val, idx) => (
        <span
          key={idx}
          className={cn(
            'w-[2px] rounded-full transition-[height,background-color] duration-100 motion-reduce:transition-none',
            flow.speaking ? 'bg-[var(--accent)]' : 'bg-[var(--muted)]/55',
          )}
          style={{ height: `${Math.round(Math.max(22, Math.min(100, val * 100)))}%` }}
        />
      ))}
    </span>
  )

  if (variant === 'pulse_pill') {
    return (
      <motion.div
        data-slot="voice-flow-strip"
        data-voice-flow-style="pulse_pill"
        initial={reduce ? { opacity: 0 } : { opacity: 0, y: 4 }}
        animate={{ opacity: 1, y: 0 }}
        exit={reduce ? { opacity: 0 } : { opacity: 0, y: 4 }}
        transition={{ duration: 0.16 }}
        className={cn('mx-3 mb-1 flex items-center justify-between gap-2', className)}
      >
        <div
          className={cn(
            'inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 py-1 text-[11.5px] text-[var(--fg)]',
            chromeClassName,
          )}
        >
          {isBusy ? (
            <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
          ) : (
            <span className="relative flex size-2">
              {flow.speaking && !reduce ? (
                <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-[var(--accent)] opacity-60" />
              ) : null}
              <span
                className={cn(
                  'relative inline-flex size-2 rounded-full',
                  flow.speaking ? 'bg-[var(--accent)]' : 'bg-[var(--muted)]',
                )}
              />
            </span>
          )}
          <span className="font-medium">Voice Flow</span>
          <span className="text-[var(--muted)]">·</span>
          <span className="text-[var(--muted)]">{statusWord}</span>
          {miniBars(5)}
          <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
            {formatVoiceClock(flow.elapsedMs)}
          </span>
        </div>

        <div className="flex items-center gap-1">
          <Tooltip content="Stop Voice Flow">
            <button
              type="button"
              onClick={() => flow.stop(false)}
              disabled={flow.phase === 'flushing'}
              className="inline-flex h-7 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 text-[11px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Check className="size-3" />
              <span>Done</span>
            </button>
          </Tooltip>
        </div>
      </motion.div>
    )
  }

  if (variant === 'mono_hud') {
    return (
      <motion.div
        data-slot="voice-flow-strip"
        data-voice-flow-style="mono_hud"
        initial={reduce ? { opacity: 0 } : { opacity: 0, y: 3 }}
        animate={{ opacity: 1, y: 0 }}
        exit={reduce ? { opacity: 0 } : { opacity: 0, y: 3 }}
        transition={{ duration: 0.14 }}
        className={cn(
          'mx-3 mb-1 flex items-center justify-between gap-2 border-t border-[var(--border)]/70 pt-1.5 font-mono text-[10.5px] text-[var(--muted)]',
          chromeClassName,
          className,
        )}
      >
        <div className="flex min-w-0 items-center gap-2 truncate">
          <span
            className={cn(
              'inline-block size-1.5 shrink-0 rounded-full',
              flow.speaking || isBusy ? 'bg-[var(--accent)]' : 'bg-[var(--muted)]/70',
            )}
          />
          <span className="text-[var(--fg)]">FLOW</span>
          <span>16kHz</span>
          <span>·</span>
          <span>{transportTag}</span>
          <span>·</span>
          <span className={cn(flow.speaking && 'text-[var(--accent)]')}>
            VAD:{flow.speaking ? 'ON' : 'IDLE'}
          </span>
          {latencyLabel ? (
            <>
              <span>·</span>
              <span className="tabular-nums">{latencyLabel}</span>
            </>
          ) : null}
          <span>·</span>
          <span className="tabular-nums">{formatVoiceClock(flow.elapsedMs)}</span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          {onSwitchToRecorder ? (
            <button
              type="button"
              onClick={onSwitchToRecorder}
              className="cursor-pointer text-[10px] text-[var(--muted)] underline-offset-2 hover:text-[var(--fg)] hover:underline"
            >
              [REC]
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => flow.stop(false)}
            disabled={flow.phase === 'flushing'}
            className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--accent)]/50 bg-[color-mix(in_srgb,var(--accent)_14%,transparent)] px-2 py-0.5 text-[10px] text-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_22%,transparent)] disabled:opacity-50"
          >
            <Square className="size-2 fill-current" />
            <span>STOP</span>
          </button>
        </div>
      </motion.div>
    )
  }

  if (variant === 'waveform_bar') {
    return (
      <motion.div
        data-slot="voice-flow-strip"
        data-voice-flow-style="waveform_bar"
        initial={reduce ? { opacity: 0 } : { opacity: 0, y: 4 }}
        animate={{ opacity: 1, y: 0 }}
        exit={reduce ? { opacity: 0 } : { opacity: 0, y: 4 }}
        transition={{ duration: 0.16 }}
        className={cn(
          'mx-3 mb-1 flex items-center gap-2.5 rounded-[var(--radius-sm)] border border-[var(--border)]/80 bg-[var(--surface)]/85 px-2.5 py-1.5',
          chromeClassName,
          className,
        )}
      >
        <span className="flex shrink-0 items-center gap-1.5 text-[11px] font-medium text-[var(--fg)]">
          {isBusy ? (
            <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
          ) : (
            <Activity className={cn('size-3.5', flow.speaking ? 'text-[var(--accent)]' : 'text-[var(--muted)]')} />
          )}
          <span>{statusWord}</span>
        </span>

        <span
          aria-hidden="true"
          className="flex h-4 min-w-0 flex-1 items-center gap-[2.5px] overflow-hidden"
        >
          {flow.bins.slice(0, 16).map((val, idx) => (
            <span
              key={idx}
              className={cn(
                'w-[2.5px] shrink-0 rounded-full transition-[height,background-color] duration-100 motion-reduce:transition-none',
                flow.speaking ? 'bg-[var(--accent)]' : 'bg-[var(--fg)]/45',
              )}
              style={{ height: `${Math.round(Math.max(18, Math.min(100, val * 100)))}%` }}
            />
          ))}
        </span>

        <span className="hidden shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)] sm:inline">
          {flow.committedWordCount > 0 ? `${flow.committedWordCount}w · ` : ''}
          {flow.providerLabel}
          {latencyLabel ? ` · ${latencyLabel}` : ''}
        </span>

        <button
          type="button"
          onClick={() => flow.stop(false)}
          disabled={flow.phase === 'flushing'}
          className="inline-flex h-6 shrink-0 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 text-[10.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          <Square className="size-2 fill-current" />
          <span>Done</span>
        </button>
      </motion.div>
    )
  }

  // Default: `minimal_strip`
  return (
    <motion.div
      data-slot="voice-flow-strip"
      data-voice-flow-style="minimal_strip"
      initial={reduce ? { opacity: 0 } : { opacity: 0, y: 3 }}
      animate={{ opacity: 1, y: 0 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, y: 3 }}
      transition={{ duration: 0.15 }}
      className={cn(
        'mx-3 mb-1 flex items-center justify-between gap-2 border-t border-[var(--border)]/60 pt-1.5 text-[11px]',
        chromeClassName,
        className,
      )}
    >
      <div className="flex min-w-0 items-center gap-2">
        {isBusy ? (
          <Loader2 className="size-3 shrink-0 animate-spin text-[var(--accent)]" />
        ) : (
          <span
            className={cn(
              'size-1.5 shrink-0 rounded-full transition-colors',
              flow.speaking ? 'bg-[var(--accent)]' : 'bg-[var(--muted)]/60',
            )}
          />
        )}
        <span className="font-medium text-[var(--fg)]">Voice Flow</span>
        <span className="text-[var(--muted)]">{statusWord}</span>
        {miniBars(6)}
        <span className="hidden truncate font-mono text-[10px] tabular-nums text-[var(--muted)] sm:inline">
          {flow.providerLabel}
          {latencyLabel ? ` · ${latencyLabel}` : ''}
        </span>
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {formatVoiceClock(flow.elapsedMs)}
        </span>
        {onSwitchToRecorder ? (
          <Tooltip content="Switch to Voice Recorder mode">
            <button
              type="button"
              onClick={onSwitchToRecorder}
              className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] px-2 text-[10px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
            >
              <Mic className="size-2.5" />
              <span className="hidden sm:inline">Recorder</span>
            </button>
          </Tooltip>
        ) : null}
        <Tooltip content="Cancel without flushing">
          <button
            type="button"
            aria-label="Cancel Voice Flow"
            onClick={() => flow.stop(true)}
            className="grid size-6 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
          >
            <X className="size-3" />
          </button>
        </Tooltip>
        <Tooltip content="Finish Voice Flow">
          <button
            type="button"
            onClick={() => flow.stop(false)}
            disabled={flow.phase === 'flushing'}
            className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-full bg-[var(--accent)] px-2.5 text-[10.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            <Check className="size-3" />
            <span>Done</span>
          </button>
        </Tooltip>
      </div>
    </motion.div>
  )
}
