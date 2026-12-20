'use client'

import type { MouseEvent } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { Check, CircleStop, Loader2, Mic, Square, X } from 'lucide-react'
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

export function normalizeVoiceMicVariant(variant?: string): VoiceMicVariant {
  if (variant && Object.prototype.hasOwnProperty.call(VOICE_VARIANT_TABLE, variant)) {
    return variant as VoiceMicVariant
  }
  return 'ghost_icon'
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
 * Supports 9 themed variants:
 * - Inline toolbar pills: `ghost_icon`, `soft_pill`, `accent_orb`, `waveform_pill`, `morph_voice_pill`
 * - Full-composer recording decks (paired with `<VoiceComposerDeck>`):
 *   `beui_voice_note`, `composer_deck_recorder`, `assistant_ui_composer_voice`, `tweenly_ai_recorder`
 */
export function VoiceMicButton({
  variant = 'ghost_icon',
  className,
  disabled = false,
  previewRecording = false,
  recorder: externalRecorder,
  liveFlow,
  voiceMode = 'recorder',
  onToggleMode,
  onTranscript,
  onNotify,
}: {
  variant?: VoiceMicVariant | string
  className?: string
  disabled?: boolean
  previewRecording?: boolean
  recorder?: VoiceRecorderController
  liveFlow?: VoiceFlowController
  voiceMode?: VoiceInputMode
  onToggleMode?: () => void
  onTranscript?: (text: string, autoSend: boolean) => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}) {
  const reduce = useReducedMotion() ?? false
  const normalizedVariant = normalizeVoiceMicVariant(variant)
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
  const handleContextMenu = (e: MouseEvent) => {
    if (!onToggleMode || isActive || isTranscribing) return
    e.preventDefault()
    onToggleMode()
  }

  const elapsedMs = previewRecording
    ? 4000
    : usingLiveFlow && liveFlow
      ? liveFlow.elapsedMs
      : rec.elapsedMs
  const tipLabel = isTranscribing
    ? usingLiveFlow
      ? `Finalizing Voice Flow (${activeProviderLabel})…`
      : `Transcribing via ${activeProviderLabel}…`
    : isReview
      ? 'Transcribe recorded voice note'
      : isRecording
        ? usingLiveFlow
          ? 'Stop Voice Flow'
          : 'Stop voice recording'
        : usingLiveFlow
          ? `Voice Flow — live words (${activeProviderLabel})${onToggleMode ? ' · Right-click for Recorder' : ''}`
          : `Voice Recorder (${activeProviderLabel})${onToggleMode ? ' · Right-click for Voice Flow' : ''}`

  // Variant: ChatCN Dictation Button (`chatcn.dev/r/dictation-button.json`)
  if (normalizedVariant === 'chatcn_dictation_button') {
    return (
      <div
        data-slot="prompt-voice-mic"
        data-mic-variant="chatcn_dictation_button"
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
            onContextMenu={handleContextMenu}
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
                <span className="relative flex size-4 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)]">
                  <Square className="size-2 fill-current" />
                </span>
                <span className="text-[11.5px] font-medium text-[var(--fg)]">Listening</span>
                <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
                  {formatVoiceClock(elapsedMs)}
                </span>
              </>
            ) : isSent ? (
              <Check className="size-3.5 text-[var(--accent)]" />
            ) : (
              <Mic className="size-4" />
            )}
          </button>
        </Tooltip>
      </div>
    )
  }

  // Variant: Expanding Morph Pill (`voice-input.tsx`)
  if (normalizedVariant === 'morph_voice_pill') {
    const morphBars = previewRecording
      ? MORPH_PREVIEW_WAVE
      : Array.from({ length: MORPH_BAR_COUNT }, (_, i) => {
          const idx = Math.floor((i / MORPH_BAR_COUNT) * activeBins.length)
          return activeBins[idx] ?? MORPH_PREVIEW_WAVE[i]
        })

    return (
      <div
        data-slot="prompt-voice-mic"
        data-mic-variant={normalizedVariant}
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
            onContextMenu={handleContextMenu}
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
                <motion.span
                  className="size-3 rounded-[3px] bg-[var(--accent)]"
                  animate={reduce ? undefined : { rotate: [0, 180, 360] }}
                  transition={{ duration: 2, repeat: Number.POSITIVE_INFINITY, ease: 'easeInOut' }}
                />
              ) : isSent ? (
                <Check className="size-3.5 text-[var(--accent)]" />
              ) : (
                <Mic className="size-4" />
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
                  <span className="flex h-4 items-center gap-[2px]" aria-hidden="true">
                    {morphBars.map((level, i) => (
                      <span
                        key={i}
                        className="w-[2px] rounded-full bg-[var(--accent)] transition-[height] duration-150 motion-reduce:transition-none"
                        style={{ height: `${Math.round(3 + level * 11)}px` }}
                      />
                    ))}
                  </span>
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

  // Breeze Murmur (`@breeze/murmur`): serene acoustic murmur pill with concentric soft halo & cosine waveform
  if (normalizedVariant === 'breeze_murmur') {
    const murmurBars = deterministicWaveArray(9, elapsedMs / 400)
    return (
      <div
        className="inline-flex items-center gap-1"
        data-slot="breeze-murmur"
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
            data-recording={isRecording ? 'true' : undefined}
            onClick={handleToggle}
            onContextMenu={handleContextMenu}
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
                  <span className="absolute inset-0 rounded-full bg-[var(--accent)]/30 animate-ping" />
                  <span className="relative size-2 rounded-full bg-[var(--accent)]" />
                </span>
                <span
                  aria-hidden="true"
                  className="relative z-10 inline-flex h-4 items-center gap-[2px]"
                >
                  {murmurBars.map((amp, i) => {
                    const bell = Math.sin(((i + 0.5) / murmurBars.length) * Math.PI)
                    const hPx = Math.max(3, Math.round((4 + amp * 11) * (0.45 + bell * 0.65)))
                    return (
                      <motion.span
                        key={i}
                        className="w-[2px] rounded-full bg-[var(--accent)]"
                        animate={
                          reduce
                            ? { height: hPx }
                            : { height: [Math.max(3, hPx * 0.55), hPx, Math.max(3, hPx * 0.65)] }
                        }
                        transition={{
                          duration: 0.72 + (i % 3) * 0.14,
                          repeat: Infinity,
                          ease: 'easeInOut',
                          delay: i * 0.04,
                        }}
                      />
                    )
                  })}
                </span>
                <span className="relative z-10 font-mono text-[10.5px] tabular-nums text-[var(--fg)]">
                  {formatVoiceClock(elapsedMs)}
                </span>
                <Square className="relative z-10 size-2.5 fill-current text-[var(--accent)]" />
              </>
            ) : isSent ? (
              <Check className="size-3.5 text-[var(--accent)]" />
            ) : (
              <>
                <Mic className="size-3.5 text-[var(--accent)]" />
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
          data-voice-mode={voiceMode}
          data-recording={isActive ? 'true' : undefined}
          onClick={handleToggle}
          onContextMenu={handleContextMenu}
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
            normalizedVariant === 'composer_deck_recorder' ? (
              <CircleStop className="size-4" />
            ) : (
              <Square className="size-3 fill-current" />
            )
          ) : isSent ? (
            <Check className="size-4 text-[var(--accent)]" />
          ) : (
            <Mic className="size-4" />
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
        data-voice-mode={voiceMode}
        data-recording={isRecording ? 'true' : undefined}
        onClick={handleToggle}
        onContextMenu={handleContextMenu}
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
            <span className="inline-flex h-3 items-end gap-[2px]" aria-hidden="true">
              <span className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]" />
              <span
                className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                style={{ animationDelay: '150ms' }}
              />
              <span
                className="zenko-waveform-bar h-full w-[2px] rounded-full bg-[var(--accent)]"
                style={{ animationDelay: '300ms' }}
              />
            </span>
            <span className="font-mono text-[10.5px] tabular-nums">
              {formatVoiceClock(elapsedMs)}
            </span>
            <Square className="size-2.5 fill-current" />
          </>
        ) : isSent ? (
          <Check className="size-4 text-[var(--accent)]" />
        ) : (
          <>
            <Mic className="size-4" />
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
