'use client'

import type { ReactNode } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { AudioLines, Check, CircleStop, Loader2, Mic, Pause, Sparkles, Square, X } from 'lucide-react'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { cn } from '@/lib/utils'
import {
  deterministicWaveArray,
  formatVoiceClock,
  useVoiceRecorder,
  type VoiceRecorderController,
} from '@/components/chat/voice/useVoiceRecorder'
import type { VoiceFlowController } from '@/components/chat/voice/useVoiceFlow'
import type { VoiceInputMode } from '@/lib/voice'
import type { ComposerDeckVoiceVariant } from '@/components/chat/voice/VoiceComposerDeck'

export {
  VoiceComposerDeck,
  BeuiVoiceNoteBar,
  ComposerDeckRecorderBar,
  AssistantUiComposerVoiceBar,
  TweenlyAiRecorderBar,
  type ComposerDeckVoiceVariant,
} from '@/components/chat/voice/VoiceComposerDeck'
export {
  useVoiceRecorder,
  deterministicWaveArray,
  formatVoiceClock,
  type VoiceRecorderController,
  type VoiceRecorderPhase,
} from '@/components/chat/voice/useVoiceRecorder'

export type VoiceMicVariant =
  | 'ghost_icon'
  | 'chatcn_dictation_button'
  | 'soft_pill'
  | 'accent_orb'
  | 'waveform_pill'
  | 'morph_voice_pill'
  | 'beui_voice_note'
  | 'composer_deck_recorder'
  | 'assistant_ui_composer_voice'
  | 'tweenly_ai_recorder'
  | 'breeze_murmur'

export type VoiceMicAnimation =
  | 'eq_bars'
  | 'ribbon_wave'
  | 'dot_matrix'
  | 'pulse_rings'
  | 'mirror_wave'
  | 'orbit_halo'
  | 'minimal_pulse'

export type VoiceMicIdleIcon =
  | 'mic'
  | 'audio_lines'
  | 'waveform'
  | 'broadcast'
  | 'sparkle_mic'
  | 'record_dot'

export type VoiceMicActiveIcon =
  | 'rotating_square'
  | 'solid_square'
  | 'stop_circle'
  | 'pulsing_dot'
  | 'pause_bars'
  | 'check_done'

interface VoiceVariantDescriptor {
  usesComposerDeck: boolean
  enableReview: boolean
  idleClass: string
  activeClass: string
}

const VOICE_VARIANT_TABLE: Record<VoiceMicVariant, VoiceVariantDescriptor> = {
  ghost_icon: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass: 'size-8 rounded-full text-[var(--muted)] hover:bg-chatcn-fill-hover hover:text-[var(--fg)]',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] px-2.5 text-[var(--accent)]',
  },
  chatcn_dictation_button: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'size-8 rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]/60 hover:bg-[var(--card)]',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] px-2.5 text-[var(--accent)]',
  },
  soft_pill: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'h-8 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] hover:border-[var(--accent)]/55',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] px-2.5 text-[var(--accent)]',
  },
  accent_orb: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'size-8 rounded-full border border-[var(--accent)]/40 bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_22%,var(--surface))]',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_20%,var(--card))] px-2.5 text-[var(--accent)]',
  },
  waveform_pill: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'h-8 rounded-full border border-[var(--border)] bg-[var(--card)] px-2.5 text-[11.5px] text-[var(--fg)] hover:border-[var(--accent)]/55',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] px-2.5 text-[var(--accent)]',
  },
  morph_voice_pill: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'h-8 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 text-[var(--fg)] hover:border-[var(--accent)]/60',
    activeClass:
      'h-8 rounded-full border border-[var(--accent)]/75 bg-[var(--card)] px-2.5 text-[var(--fg)]',
  },
  beui_voice_note: {
    usesComposerDeck: true,
    enableReview: false,
    idleClass:
      'size-8 rounded-full border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:border-[var(--accent)]/55 hover:text-[var(--fg)]',
    activeClass:
      'size-8 rounded-full border border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))] text-[var(--accent)]',
  },
  composer_deck_recorder: {
    usesComposerDeck: true,
    enableReview: false,
    idleClass:
      'size-8 rounded-full text-[var(--muted)] hover:bg-chatcn-fill-hover hover:text-[var(--fg)]',
    activeClass:
      'size-8 rounded-full border border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_16%,var(--surface))] text-[var(--accent)]',
  },
  assistant_ui_composer_voice: {
    usesComposerDeck: true,
    enableReview: false,
    idleClass:
      'size-8 rounded-full text-[var(--muted)] hover:bg-chatcn-fill-hover hover:text-[var(--fg)]',
    activeClass: 'size-8 rounded-full bg-[var(--fg)] text-[var(--bg)] hover:opacity-90',
  },
  tweenly_ai_recorder: {
    usesComposerDeck: true,
    enableReview: true,
    idleClass:
      'size-8 rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--fg)] hover:border-[var(--accent)]/60',
    activeClass:
      'size-8 rounded-full border border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]',
  },
  breeze_murmur: {
    usesComposerDeck: false,
    enableReview: false,
    idleClass:
      'h-8 rounded-full border border-[var(--border)]/80 bg-[color-mix(in_srgb,var(--surface)_80%,transparent)] px-2.5 text-[11.5px] font-medium text-[var(--fg)] backdrop-blur-sm hover:border-[var(--accent)]/55',
    activeClass:
      'h-8 w-auto rounded-full border border-[var(--accent)]/70 bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] px-2.5 text-[var(--fg)] shadow-[0_0_20px_-6px_color-mix(in_srgb,var(--accent)_65%,transparent)]',
  },
}

const VOICE_IDLE_ICON_RENDERERS: Readonly<Record<VoiceMicIdleIcon, (cls?: string) => ReactNode>> = {
  mic: (cls = 'size-4') => <Mic className={cls} />,
  audio_lines: (cls = 'size-4') => <AudioLines className={cls} />,
  waveform: (cls = 'size-4') => (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" className={cls} aria-hidden="true">
      <line x1="4" y1="10" x2="4" y2="14" />
      <line x1="8" y1="7" x2="8" y2="17" />
      <line x1="12" y1="4" x2="12" y2="20" />
      <line x1="16" y1="7" x2="16" y2="17" />
      <line x1="20" y1="10" x2="20" y2="14" />
    </svg>
  ),
  broadcast: (cls = 'size-4') => (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" className={cls} aria-hidden="true">
      <circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none" />
      <path d="M8.5 8.5a5 5 0 0 0 0 7" />
      <path d="M15.5 8.5a5 5 0 0 1 0 7" />
      <path d="M5.6 5.6a9 9 0 0 0 0 12.8" />
      <path d="M18.4 5.6a9 9 0 0 1 0 12.8" />
    </svg>
  ),
  sparkle_mic: (cls = 'size-4') => <Sparkles className={cls} />,
  record_dot: (cls = 'size-4') => (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" className={cls} aria-hidden="true">
      <circle cx="12" cy="12" r="8" />
      <circle cx="12" cy="12" r="3.6" fill="currentColor" stroke="none" />
    </svg>
  ),
}

const VOICE_ACTIVE_ICON_RENDERERS: Readonly<
  Record<VoiceMicActiveIcon, (reduce: boolean, compact?: boolean) => ReactNode>
> = {
  rotating_square: (reduce, compact) => (
    <motion.span
      className={cn('block rounded-[3px] bg-[var(--accent)]', compact ? 'size-2.5' : 'size-3')}
      animate={reduce ? undefined : { rotate: [0, 180, 360] }}
      transition={{ duration: 2, repeat: Number.POSITIVE_INFINITY, ease: 'easeInOut' }}
    />
  ),
  solid_square: (_reduce, compact) => (
    <Square className={cn('fill-current text-[var(--accent)]', compact ? 'size-2.5' : 'size-3')} />
  ),
  stop_circle: (_reduce, compact) => (
    <CircleStop className={cn('text-[var(--accent)]', compact ? 'size-3.5' : 'size-4')} />
  ),
  pulsing_dot: (reduce, compact) => (
    <span className={cn('relative inline-flex items-center justify-center', compact ? 'size-3.5' : 'size-4')}>
      {!reduce ? (
        <span className="zenko-voice-pulse-ring pointer-events-none absolute inset-0 rounded-full bg-[var(--accent)]/40" />
      ) : null}
      <span className={cn('relative rounded-full bg-[var(--accent)]', compact ? 'size-2' : 'size-2.5')} />
    </span>
  ),
  pause_bars: (_reduce, compact) => (
    <Pause className={cn('fill-current text-[var(--accent)]', compact ? 'size-3' : 'size-3.5')} />
  ),
  check_done: (_reduce, compact) => (
    <Check className={cn('text-[var(--accent)]', compact ? 'size-3.5' : 'size-4')} />
  ),
}

interface VoiceAnimRenderCtx {
  bars: number[]
  reduce: boolean
  previewMode: boolean
  compact?: boolean
}

const VOICE_ANIMATION_RENDERERS: Readonly<Record<VoiceMicAnimation, (ctx: VoiceAnimRenderCtx) => ReactNode>> = {
  eq_bars: ({ bars, reduce, previewMode, compact }) => {
    const slice = compact ? bars.slice(0, 6) : bars
    return (
      <span className={cn('flex items-center gap-[2px]', compact ? 'h-3.5' : 'h-4')} aria-hidden="true">
        {slice.map((level, i) => (
          <span
            key={i}
            className={cn(
              'w-[2px] rounded-full bg-[var(--accent)] transition-[height] duration-150 motion-reduce:transition-none',
              previewMode && !reduce && 'zenko-waveform-bar',
            )}
            style={
              previewMode && !reduce
                ? {
                    height: `${Math.round(4 + level * (compact ? 8 : 10))}px`,
                    animationDelay: `${(i * 95) % 680}ms`,
                  }
                : { height: `${Math.round(3 + level * (compact ? 9 : 11))}px` }
            }
          />
        ))}
      </span>
    )
  },
  ribbon_wave: ({ reduce, compact }) => (
    <span
      className={cn('relative inline-flex items-center overflow-hidden', compact ? 'h-3.5 w-8' : 'h-4 w-12')}
      aria-hidden="true"
    >
      <svg
        viewBox="0 0 72 16"
        className={cn('h-full w-[72px] shrink-0 text-[var(--accent)]', !reduce && 'zenko-voice-ribbon-path')}
        fill="none"
      >
        <path
          d="M0 8 Q6 2 12 8 T24 8 T36 8 T48 8 T60 8 T72 8"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
        />
        <path
          d="M0 8 Q6 13 12 8 T24 8 T36 8 T48 8 T60 8 T72 8"
          stroke="currentColor"
          strokeOpacity="0.35"
          strokeWidth="1.3"
          strokeLinecap="round"
        />
      </svg>
    </span>
  ),
  dot_matrix: ({ bars, reduce, compact }) => {
    const count = compact ? 5 : 8
    return (
      <span className="inline-flex h-4 items-center gap-[3px]" aria-hidden="true">
        {Array.from({ length: count }, (_, i) => {
          const level = bars[Math.floor((i / count) * bars.length)] ?? 0.5
          return (
            <span
              key={i}
              className={cn(
                'size-[3.5px] rounded-full bg-[var(--accent)]',
                !reduce && 'zenko-voice-dot',
              )}
              style={{
                opacity: 0.45 + level * 0.55,
                animationDelay: `${i * 95}ms`,
              }}
            />
          )
        })}
      </span>
    )
  },
  pulse_rings: ({ reduce, compact }) => (
    <span
      className={cn('relative inline-flex items-center justify-center', compact ? 'size-4' : 'size-5')}
      aria-hidden="true"
    >
      {!reduce ? (
        <>
          <span className="zenko-voice-pulse-ring pointer-events-none absolute inset-0 rounded-full border border-[var(--accent)]" />
          <span
            className="zenko-voice-pulse-ring pointer-events-none absolute inset-0 rounded-full border border-[var(--accent)]"
            style={{ animationDelay: '700ms' }}
          />
        </>
      ) : null}
      <span className="relative size-1.5 rounded-full bg-[var(--accent)]" />
    </span>
  ),
  mirror_wave: ({ bars, reduce, previewMode, compact }) => {
    const half = compact ? 3 : 6
    const mirrored = Array.from({ length: half * 2 }, (_, idx) => {
      const dist = Math.abs(idx - (half - 0.5))
      const env = Math.max(0.25, 1 - dist / half)
      const amp = bars[idx % bars.length] ?? 0.55
      return Math.min(1, (0.28 + amp * 0.72) * (0.45 + env * 0.65))
    })
    return (
      <span className={cn('flex items-center gap-[2px]', compact ? 'h-3.5' : 'h-4')} aria-hidden="true">
        {mirrored.map((level, i) => (
          <span
            key={i}
            className={cn(
              'w-[2px] rounded-full bg-[var(--accent)] transition-[height] duration-150 motion-reduce:transition-none',
              previewMode && !reduce && 'zenko-waveform-bar',
            )}
            style={{
              height: `${Math.round(3 + level * (compact ? 9 : 11))}px`,
              animationDelay: `${Math.abs(i - half) * 110}ms`,
            }}
          />
        ))}
      </span>
    )
  },
  orbit_halo: ({ reduce, compact }) => (
    <span
      className={cn('relative inline-flex items-center justify-center', compact ? 'size-4' : 'size-5')}
      aria-hidden="true"
    >
      <span className="absolute inset-0.5 rounded-full border border-[var(--accent)]/40" />
      <span className={cn('absolute inset-0', !reduce && 'zenko-voice-orbit-spin')}>
        <span className="absolute top-0 left-1/2 size-[3px] -translate-x-1/2 rounded-full bg-[var(--accent)]" />
        <span className="absolute bottom-0 left-1/2 size-[2.5px] -translate-x-1/2 rounded-full bg-[var(--accent)]/60" />
      </span>
      <span className={cn('relative size-1.5 rounded-full bg-[var(--accent)]', !reduce && 'zenko-voice-breathe')} />
    </span>
  ),
  minimal_pulse: ({ reduce }) => (
    <span className="inline-flex items-center gap-1.5" aria-hidden="true">
      <span
        className={cn(
          'size-2 rounded-full bg-[var(--accent)]',
          !reduce && 'zenko-voice-breathe',
        )}
      />
      <span className="h-[1.5px] w-4 rounded-full bg-[var(--accent)]/45" />
    </span>
  ),
}

export function normalizeVoiceMicVariant(variant?: string): VoiceMicVariant {
  if (variant && Object.prototype.hasOwnProperty.call(VOICE_VARIANT_TABLE, variant)) {
    return variant as VoiceMicVariant
  }
  return 'ghost_icon'
}

export function normalizeVoiceMicAnimation(animation?: string): VoiceMicAnimation {
  if (animation && Object.prototype.hasOwnProperty.call(VOICE_ANIMATION_RENDERERS, animation)) {
    return animation as VoiceMicAnimation
  }
  return 'eq_bars'
}

export function normalizeVoiceMicIdleIcon(icon?: string): VoiceMicIdleIcon {
  if (icon && Object.prototype.hasOwnProperty.call(VOICE_IDLE_ICON_RENDERERS, icon)) {
    return icon as VoiceMicIdleIcon
  }
  return 'mic'
}

export function normalizeVoiceMicActiveIcon(icon?: string): VoiceMicActiveIcon {
  if (icon && Object.prototype.hasOwnProperty.call(VOICE_ACTIVE_ICON_RENDERERS, icon)) {
    return icon as VoiceMicActiveIcon
  }
  return 'rotating_square'
}

export function renderVoiceIdleIcon(icon?: string, className = 'size-4'): ReactNode {
  return VOICE_IDLE_ICON_RENDERERS[normalizeVoiceMicIdleIcon(icon)](className)
}

export function renderVoiceActiveIcon(
  icon?: string,
  reduce = false,
  compact = false,
): ReactNode {
  return VOICE_ACTIVE_ICON_RENDERERS[normalizeVoiceMicActiveIcon(icon)](reduce, compact)
}

export function isComposerDeckVoiceVariant(variant?: string): variant is ComposerDeckVoiceVariant {
  const norm = normalizeVoiceMicVariant(variant)
  return VOICE_VARIANT_TABLE[norm].usesComposerDeck
}

export function voiceVariantEnablesReview(variant?: string): boolean {
  const norm = normalizeVoiceMicVariant(variant)
  return VOICE_VARIANT_TABLE[norm].enableReview
}

const MORPH_BAR_COUNT = 12
const MORPH_PREVIEW_WAVE = deterministicWaveArray(MORPH_BAR_COUNT, 1.35)

/**
 * Dual-engine Chat Composer Speech-to-Text trigger & inline morphing voice input.
 *
 * Supports 11 themed style variants, 7 live recording animation variants, and customizable
 * idle & recording/stop icons — all driven by declarative lookup tables & 60/30/10 theme tokens.
 */
export function VoiceMicButton({
  variant = 'ghost_icon',
  animation = 'eq_bars',
  idleIcon = 'mic',
  activeIcon = 'rotating_square',
  className,
  disabled = false,
  previewRecording = false,
  recorder: externalRecorder,
  liveFlow,
  voiceMode = 'recorder',
  onTranscript,
  onNotify,
}: {
  variant?: VoiceMicVariant | string
  animation?: VoiceMicAnimation | string
  idleIcon?: VoiceMicIdleIcon | string
  activeIcon?: VoiceMicActiveIcon | string
  className?: string
  disabled?: boolean
  previewRecording?: boolean
  recorder?: VoiceRecorderController
  liveFlow?: VoiceFlowController
  voiceMode?: VoiceInputMode
  onTranscript?: (text: string, autoSend: boolean) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}) {
  const reduce = useReducedMotion() ?? false
  const normalizedVariant = normalizeVoiceMicVariant(variant)
  const normalizedAnim = normalizeVoiceMicAnimation(animation)
  const normalizedIdleIcon = normalizeVoiceMicIdleIcon(idleIcon)
  const normalizedActiveIcon = normalizeVoiceMicActiveIcon(activeIcon)
  const spec = VOICE_VARIANT_TABLE[normalizedVariant]

  const internalRecorder = useVoiceRecorder({
    disabled: disabled || Boolean(externalRecorder) || previewRecording || (voiceMode === 'live_flow' && Boolean(liveFlow)),
    enableReview: spec.enableReview,
    onTranscript: onTranscript ?? (() => {}),
    onNotify,
  })
  const rec = externalRecorder ?? internalRecorder
  const usingLiveFlow = voiceMode === 'live_flow' && Boolean(liveFlow)

  const isRecording =
    previewRecording ||
    (usingLiveFlow && liveFlow
      ? liveFlow.phase === 'listening'
      : rec.phase === 'recording' || rec.phase === 'paused')
  const isTranscribing =
    !previewRecording &&
    (usingLiveFlow && liveFlow
      ? liveFlow.phase === 'connecting' || liveFlow.phase === 'flushing'
      : rec.phase === 'transcribing')
  const isReview = !usingLiveFlow && rec.phase === 'review'
  const isSent = !usingLiveFlow && rec.phase === 'sent' && !previewRecording
  const isActive = isRecording || isReview
  const activeBins = usingLiveFlow && liveFlow ? liveFlow.bins : rec.bins
  const activeProviderLabel = usingLiveFlow && liveFlow ? liveFlow.providerLabel : rec.providerLabel

  const handleToggle = () => {
    if (previewRecording) return
    if (usingLiveFlow && liveFlow) liveFlow.toggle()
    else rec.toggle()
  }
  const handleDiscard = () => {
    if (usingLiveFlow && liveFlow) liveFlow.stop(true)
    else rec.discard()
  }

  const elapsedMs = previewRecording
    ? 4000
    : usingLiveFlow && liveFlow
      ? liveFlow.elapsedMs
      : rec.elapsedMs
  const tipLabel = isTranscribing
    ? usingLiveFlow
      ? `Finalizing Voice (${activeProviderLabel})…`
      : `Transcribing via ${activeProviderLabel}…`
    : isReview
      ? 'Transcribe recorded voice note'
      : isRecording
        ? 'Stop voice recording'
        : `Voice Recorder (${activeProviderLabel})`

  const liveBars = previewRecording
    ? MORPH_PREVIEW_WAVE
    : Array.from({ length: MORPH_BAR_COUNT }, (_, i) => {
        const idx = Math.floor((i / MORPH_BAR_COUNT) * activeBins.length)
        return activeBins[idx] ?? MORPH_PREVIEW_WAVE[i]
      })

  const renderAnim = (compact = false) =>
    VOICE_ANIMATION_RENDERERS[normalizedAnim]({
      bars: liveBars,
      reduce,
      previewMode: previewRecording,
      compact,
    })

  const renderIdle = (cls = 'size-4') => VOICE_IDLE_ICON_RENDERERS[normalizedIdleIcon](cls)
  const renderStop = (compact = false) => VOICE_ACTIVE_ICON_RENDERERS[normalizedActiveIcon](reduce, compact)

  // Variant: ChatCN Dictation Button (`chatcn.dev/r/dictation-button.json`)
  if (normalizedVariant === 'chatcn_dictation_button') {
    return (
      <div
        data-slot="prompt-voice-mic"
        data-mic-variant="chatcn_dictation_button"
        data-mic-animation={normalizedAnim}
        data-voice-mode={voiceMode}
        data-recording={isRecording ? 'true' : undefined}
        className="inline-flex shrink-0 items-center"
      >
        <Tooltip content={tipLabel}>
          <button
            type="button"
            disabled={disabled || isTranscribing}
            aria-label={tipLabel}
            aria-pressed={isRecording}
            onClick={handleToggle}
            className={cn(
              'relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 outline-none transition-all disabled:cursor-not-allowed disabled:opacity-50',
              isRecording ? spec.activeClass : spec.idleClass,
              className,
            )}
          >
            {isRecording && !reduce ? (
              <span
                aria-hidden="true"
                className="zenko-dictation-ring pointer-events-none absolute inset-0 rounded-full border border-[var(--accent)]"
              />
            ) : null}
            {isTranscribing ? (
              <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
            ) : isRecording ? (
              <>
                <span className="flex size-4 items-center justify-center">{renderStop(true)}</span>
                {renderAnim(true)}
                <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                  {formatVoiceClock(elapsedMs)}
                </span>
              </>
            ) : isSent ? (
              <Check className="size-3.5 text-[var(--accent)]" />
            ) : (
              renderIdle('size-4')
            )}
          </button>
        </Tooltip>
      </div>
    )
  }

  // Variant: Expanding Morph Pill (`voice-input.tsx`)
  if (normalizedVariant === 'morph_voice_pill') {
    return (
      <div
        data-slot="prompt-voice-mic"
        data-mic-variant={normalizedVariant}
        data-mic-animation={normalizedAnim}
        data-voice-mode={voiceMode}
        data-recording={isRecording ? 'true' : undefined}
        className="inline-flex shrink-0 items-center gap-1"
      >
        <Tooltip content={tipLabel}>
          <motion.button
            type="button"
            layout
            disabled={disabled || isTranscribing}
            aria-label={tipLabel}
            aria-pressed={isRecording}
            transition={{ layout: { duration: reduce ? 0 : 0.35 } }}
            onClick={handleToggle}
            className={cn(
              'inline-flex shrink-0 cursor-pointer items-center justify-center outline-none transition-colors disabled:cursor-not-allowed disabled:opacity-50',
              isRecording ? spec.activeClass : spec.idleClass,
              className,
            )}
          >
            <span className="flex size-5 items-center justify-center">
              {isTranscribing ? (
                <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
              ) : isRecording ? (
                renderStop(false)
              ) : isSent ? (
                <Check className="size-3.5 text-[var(--accent)]" />
              ) : (
                renderIdle('size-4')
              )}
            </span>

            <AnimatePresence mode="wait" initial={false}>
              {isRecording ? (
                <motion.span
                  key="morph-active"
                  initial={reduce ? { opacity: 0 } : { opacity: 0, width: 0, marginLeft: 0 }}
                  animate={{ opacity: 1, width: 'auto', marginLeft: 8 }}
                  exit={reduce ? { opacity: 0 } : { opacity: 0, width: 0, marginLeft: 0 }}
                  transition={{ duration: reduce ? 0.1 : 0.3 }}
                  className="flex items-center gap-2 overflow-hidden"
                >
                  {renderAnim(false)}
                  <span className="w-10 text-center font-mono text-[11px] tabular-nums text-[var(--muted)]">
                    {formatVoiceClock(elapsedMs, true)}
                  </span>
                </motion.span>
              ) : null}
            </AnimatePresence>
          </motion.button>
        </Tooltip>

        {isRecording && !previewRecording ? (
          <Tooltip content="Discard recording">
            <button
              type="button"
              aria-label="Discard recording"
              onClick={handleDiscard}
              className="grid size-7 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--fg)]"
            >
              <X className="size-3.5" />
            </button>
          </Tooltip>
        ) : null}
      </div>
    )
  }

  // Breeze Murmur (`@breeze/murmur`): serene acoustic murmur pill with concentric soft halo & live animation
  if (normalizedVariant === 'breeze_murmur') {
    return (
      <div
        className="inline-flex items-center gap-1"
        data-slot="breeze-murmur"
        data-mic-animation={normalizedAnim}
        data-voice-mode={voiceMode}
        data-recording={isRecording ? 'true' : undefined}
      >
        <Tooltip content={tipLabel}>
          <motion.button
            type="button"
            layout={!reduce}
            disabled={disabled || isTranscribing}
            aria-label={tipLabel}
            aria-pressed={isRecording}
            data-slot="prompt-voice-mic"
            data-mic-variant="breeze_murmur"
            data-mic-animation={normalizedAnim}
            data-recording={isRecording ? 'true' : undefined}
            onClick={handleToggle}
            transition={{ type: 'spring', stiffness: 420, damping: 32 }}
            className={cn(
              'relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 overflow-hidden transition-colors outline-none disabled:cursor-not-allowed disabled:opacity-50',
              isRecording ? spec.activeClass : spec.idleClass,
              className,
            )}
          >
            {isRecording ? (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 rounded-full opacity-35"
                style={{
                  background:
                    'radial-gradient(circle at 22% 50%, color-mix(in srgb, var(--accent) 45%, transparent), transparent 65%)',
                }}
              />
            ) : null}
            {isTranscribing ? (
              <Loader2 className="relative z-10 size-3.5 animate-spin text-[var(--accent)]" />
            ) : isRecording ? (
              <>
                <span className="relative z-10 flex size-4 items-center justify-center">
                  {renderStop(true)}
                </span>
                <span className="relative z-10 inline-flex items-center">{renderAnim(false)}</span>
                <span className="relative z-10 font-mono text-[10.5px] tabular-nums text-[var(--fg)]">
                  {formatVoiceClock(elapsedMs)}
                </span>
              </>
            ) : isSent ? (
              <Check className="size-3.5 text-[var(--accent)]" />
            ) : (
              <>
                <span className="text-[var(--accent)]">{renderIdle('size-3.5')}</span>
                <span className="inline-flex h-3 items-center gap-[2px] opacity-65" aria-hidden="true">
                  <span className="h-[38%] w-[1.8px] rounded-full bg-current" />
                  <span className="h-[78%] w-[1.8px] rounded-full bg-current" />
                  <span className="h-[54%] w-[1.8px] rounded-full bg-current" />
                </span>
              </>
            )}
          </motion.button>
        </Tooltip>
        {isRecording && !previewRecording ? (
          <Tooltip content="Discard recording">
            <button
              type="button"
              aria-label="Discard recording"
              onClick={handleDiscard}
              className="grid size-7 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-chatcn-fill-hover hover:text-[var(--fg)]"
            >
              <X className="size-3.5" />
            </button>
          </Tooltip>
        ) : null}
      </div>
    )
  }

  // Full-composer deck triggers keep a crisp compact button in the toolbar while
  // `<VoiceComposerDeck>` takes over the composer input slot cleanly.
  if (spec.usesComposerDeck) {
    return (
      <Tooltip content={tipLabel}>
        <button
          type="button"
          disabled={disabled || isTranscribing}
          aria-label={tipLabel}
          aria-pressed={isActive}
          data-slot="prompt-voice-mic"
          data-mic-variant={normalizedVariant}
          data-mic-animation={normalizedAnim}
          data-voice-mode={voiceMode}
          data-recording={isActive ? 'true' : undefined}
          onClick={handleToggle}
          className={cn(
            'inline-flex shrink-0 cursor-pointer items-center justify-center transition-all outline-none disabled:cursor-not-allowed disabled:opacity-50',
            isActive ? spec.activeClass : spec.idleClass,
            isSent && 'text-[var(--accent)]',
            className,
          )}
        >
          {isTranscribing ? (
            <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
          ) : isActive ? (
            renderStop(false)
          ) : isSent ? (
            <Check className="size-4 text-[var(--accent)]" />
          ) : (
            renderIdle('size-4')
          )}
        </button>
      </Tooltip>
    )
  }

  // Classic inline toolbar variants: `ghost_icon`, `soft_pill`, `accent_orb`, `waveform_pill`
  return (
    <Tooltip content={tipLabel}>
      <button
        type="button"
        disabled={disabled || isTranscribing}
        aria-label={tipLabel}
        aria-pressed={isRecording}
        data-slot="prompt-voice-mic"
        data-mic-variant={normalizedVariant}
        data-mic-animation={normalizedAnim}
        data-voice-mode={voiceMode}
        data-recording={isRecording ? 'true' : undefined}
        onClick={handleToggle}
        className={cn(
          'inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 transition-all outline-none disabled:cursor-not-allowed disabled:opacity-50',
          isRecording ? spec.activeClass : spec.idleClass,
          className,
        )}
      >
        {isTranscribing ? (
          <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
        ) : isRecording ? (
          <>
            <span className="flex size-4 items-center justify-center">{renderStop(true)}</span>
            {renderAnim(true)}
            <span className="font-mono text-[10.5px] tabular-nums">
              {formatVoiceClock(elapsedMs)}
            </span>
          </>
        ) : isSent ? (
          <Check className="size-4 text-[var(--accent)]" />
        ) : (
          <>
            {renderIdle('size-4')}
            {normalizedVariant === 'soft_pill' ? <span>Voice</span> : null}
            {normalizedVariant === 'waveform_pill' ? (
              <span className="inline-flex h-2.5 items-end gap-[2px] opacity-65" aria-hidden="true">
                <span className="h-[45%] w-[2px] rounded-full bg-current" />
                <span className="h-[85%] w-[2px] rounded-full bg-current" />
                <span className="h-[55%] w-[2px] rounded-full bg-current" />
              </span>
            ) : null}
          </>
        )}
      </button>
    </Tooltip>
  )
}
