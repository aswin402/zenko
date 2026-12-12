'use client'

import { useEffect, useRef, useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { ArrowUp, Check, Loader2, Mic, Pause, Play, Square, Trash2, X } from 'lucide-react'
import { Tooltip } from '@/components/ui/chatcn/tooltip'
import { ShimmerText } from '@/components/ui/chatcn/shimmer-text'
import { cn } from '@/lib/utils'
import {
  deterministicWaveArray,
  formatVoiceClock,
  type VoiceRecorderController,
  type VoiceRecorderPhase,
} from '@/components/chat/voice/useVoiceRecorder'

export type ComposerDeckVoiceVariant =
  | 'beui_voice_note'
  | 'composer_deck_recorder'
  | 'assistant_ui_composer_voice'
  | 'tweenly_ai_recorder'

export interface VoiceDeckProps {
  variant: ComposerDeckVoiceVariant
  phase: VoiceRecorderPhase
  elapsedMs: number
  bins: number[]
  history: number[]
  interimText?: string
  providerLabel?: string
  canPause?: boolean
  reviewUrl?: string | null
  reviewPeaks?: number[]
  reviewDurationMs?: number
  chromeClassName?: string
  className?: string
  /** Studio preview mode — renders interactive scrub/visuals without audio side effects. */
  previewMode?: boolean
  onPause?: () => void
  onResume?: () => void
  onDiscard?: () => void
  onConfirm?: () => void
}

const SPRING_SOFT = { type: 'spring', stiffness: 420, damping: 32 } as const

/**
 * 1. BeUI Voice Note (`@beui/voice-note`) — Spring-unfolding recording bar:
 * Trash2 discard, pulsing accent dot + M:SS timer, left-fading scrolling waveform strip,
 * and accent ArrowUp send/transcribe trigger (Escape discards).
 */
export function BeuiVoiceNoteBar({
  phase,
  elapsedMs,
  history,
  providerLabel,
  chromeClassName,
  className,
  onDiscard,
  onConfirm,
}: Pick<
  VoiceDeckProps,
  'phase' | 'elapsedMs' | 'history' | 'providerLabel' | 'chromeClassName' | 'className' | 'onDiscard' | 'onConfirm'
>) {
  const reduce = useReducedMotion() ?? false
  const isTranscribing = phase === 'transcribing'
  const bars = history.length > 0 ? history : deterministicWaveArray(40, 2.2)

  return (
    <motion.div
      data-slot="beui-voice-note-bar"
      data-voice-phase={phase}
      initial={reduce ? { opacity: 0 } : { opacity: 0, scaleX: 0.88 }}
      animate={{ opacity: 1, scaleX: 1 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, scaleX: 0.92 }}
      transition={SPRING_SOFT}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          onDiscard?.()
        }
      }}
      className={cn(
        'mx-3 my-2 flex h-11 items-center gap-2.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2',
        chromeClassName,
        className,
      )}
    >
      <Tooltip content="Discard recording (Esc)">
        <motion.button
          type="button"
          aria-label="Discard recording"
          disabled={isTranscribing}
          whileTap={reduce ? undefined : { scale: 0.92 }}
          onClick={onDiscard}
          className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] outline-none transition-colors hover:bg-[var(--card)] hover:text-[var(--accent)] disabled:opacity-40"
        >
          <Trash2 className="size-4" />
        </motion.button>
      </Tooltip>

      <span className="flex shrink-0 items-center gap-1.5 font-mono text-xs tabular-nums text-[var(--fg)]">
        {isTranscribing ? (
          <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
        ) : (
          <motion.span
            className="size-1.5 rounded-full bg-[var(--accent)]"
            animate={reduce ? undefined : { opacity: [1, 0.3, 1] }}
            transition={{ duration: 1.15, ease: 'easeInOut', repeat: Number.POSITIVE_INFINITY }}
          />
        )}
        <span>{isTranscribing ? 'Transcribing' : formatVoiceClock(elapsedMs)}</span>
      </span>

      <span
        aria-hidden="true"
        className="flex h-6 min-w-0 flex-1 items-center justify-end gap-[2.5px] overflow-hidden [mask-image:linear-gradient(to_right,transparent,black_28px)]"
      >
        {bars.map((val, idx) => (
          <span
            key={idx}
            className="w-[2.5px] shrink-0 rounded-full bg-[var(--fg)]/70 transition-[height] duration-100 motion-reduce:transition-none"
            style={{
              height: `${Math.round(Math.max(14, Math.min(100, val * 100)))}%`,
            }}
          />
        ))}
      </span>

      {providerLabel ? (
        <span className="hidden shrink-0 font-mono text-[10px] text-[var(--muted)] sm:inline">
          {providerLabel}
        </span>
      ) : null}

      <Tooltip content={isTranscribing ? 'Transcribing…' : 'Transcribe voice note'}>
        <motion.button
          type="button"
          aria-label="Transcribe voice note"
          disabled={isTranscribing}
          whileTap={reduce ? undefined : { scale: 0.92 }}
          onClick={onConfirm}
          className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] outline-none transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          {isTranscribing ? <Loader2 className="size-3.5 animate-spin" /> : <ArrowUp className="size-4" />}
        </motion.button>
      </Tooltip>
    </motion.div>
  )
}

/**
 * 2. Full-Composer Voice Deck (`ai-prompt-box` VoiceRecorder):
 * Swaps into the composer textarea area with a centered pulsing accent dot + MM:SS timer
 * above a full-width 32-bar reactive frequency wave, plus Discard & Stop actions.
 */
export function ComposerDeckRecorderBar({
  phase,
  elapsedMs,
  bins,
  interimText,
  providerLabel,
  chromeClassName,
  className,
  onDiscard,
  onConfirm,
}: Pick<
  VoiceDeckProps,
  'phase' | 'elapsedMs' | 'bins' | 'interimText' | 'providerLabel' | 'chromeClassName' | 'className' | 'onDiscard' | 'onConfirm'
>) {
  const reduce = useReducedMotion() ?? false
  const isTranscribing = phase === 'transcribing'
  const wave = bins.length >= 32 ? bins.slice(0, 32) : deterministicWaveArray(32, 1.8)

  return (
    <motion.div
      data-slot="composer-deck-recorder"
      data-voice-phase={phase}
      initial={reduce ? { opacity: 0 } : { opacity: 0, y: 4 }}
      animate={{ opacity: 1, y: 0 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, y: -4 }}
      transition={{ duration: 0.2 }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          onDiscard?.()
        }
      }}
      className={cn(
        'mx-3 my-2 flex flex-col items-center justify-center rounded-xl border border-[var(--border)]/80 bg-[var(--surface)]/75 px-3 py-3',
        chromeClassName,
        className,
      )}
    >
      <div className="mb-2.5 flex w-full items-center justify-between gap-2">
        <Tooltip content="Discard recording (Esc)">
          <button
            type="button"
            aria-label="Discard recording"
            disabled={isTranscribing}
            onClick={onDiscard}
            className="inline-flex size-7 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-40"
          >
            <X className="size-3.5" />
          </button>
        </Tooltip>

        <div className="flex items-center gap-2">
          {isTranscribing ? (
            <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
          ) : (
            <span className="size-2 animate-pulse rounded-full bg-[var(--accent)]" />
          )}
          <span className="font-mono text-[13px] font-medium tabular-nums text-[var(--fg)]">
            {isTranscribing ? 'Transcribing…' : formatVoiceClock(elapsedMs, true)}
          </span>
          {providerLabel ? (
            <span className="rounded-full border border-[var(--border)] bg-[var(--card)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              {providerLabel}
            </span>
          ) : null}
        </div>

        <Tooltip content="Stop & transcribe">
          <button
            type="button"
            aria-label="Stop and transcribe"
            disabled={isTranscribing}
            onClick={onConfirm}
            className="inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            <Square className="size-2.5 fill-current" />
          </button>
        </Tooltip>
      </div>

      <div className="flex h-10 w-full items-center justify-center gap-1 px-2" aria-hidden="true">
        {wave.map((val, i) => (
          <span
            key={i}
            className="w-[2.5px] rounded-full bg-[var(--accent)]/80 transition-[height] duration-100 motion-reduce:transition-none"
            style={{
              height: `${Math.round(Math.max(16, Math.min(100, (isTranscribing ? 0.22 : val) * 100)))}%`,
            }}
          />
        ))}
      </div>

      {interimText ? (
        <p className="mt-2 max-w-full truncate font-mono text-[11.5px] text-[var(--muted)]">
          “{interimText}”
        </p>
      ) : null}
    </motion.div>
  )
}

/**
 * 3. Assistant-UI Composer Voice (`elements/composer-voice`):
 * Minimal inline composer input replacement (`min-h-11`): pulsing accent dot,
 * 14 crisp vertical amplitude bars, tabular `0:SS` clock while recording or shimmering
 * `Transcribing` label while settling, plus discard & ink-pill stop control.
 */
export function AssistantUiComposerVoiceBar({
  phase,
  elapsedMs,
  bins,
  interimText,
  chromeClassName,
  className,
  onDiscard,
  onConfirm,
}: Pick<
  VoiceDeckProps,
  'phase' | 'elapsedMs' | 'bins' | 'interimText' | 'chromeClassName' | 'className' | 'onDiscard' | 'onConfirm'
>) {
  const isRecording = phase === 'recording'
  const isTranscribing = phase === 'transcribing'
  const barIndices = Array.from({ length: 14 }, (_, i) => i)

  return (
    <div
      data-slot="composer-voice"
      data-recording={isRecording ? 'true' : undefined}
      data-voice-phase={phase}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          onDiscard?.()
        }
      }}
      className={cn(
        'mx-3 my-1.5 flex min-h-11 items-center justify-between gap-3 rounded-xl border border-[var(--border)]/70 bg-[var(--surface)]/65 px-3',
        chromeClassName,
        className,
      )}
    >
      <div className="flex min-w-0 flex-1 items-center gap-3">
        {isRecording ? (
          <span aria-hidden="true" className="size-1.5 shrink-0 animate-pulse rounded-full bg-[var(--accent)]" />
        ) : (
          <Loader2 className="size-3.5 shrink-0 animate-spin text-[var(--accent)]" />
        )}

        <div className="flex h-6 shrink-0 items-center gap-[3px]" aria-hidden="true">
          {barIndices.map((idx) => {
            const sample = bins[Math.floor((idx / 14) * bins.length)] ?? 0.45
            const hPx = isRecording ? Math.round(4 + sample * 16) : 3
            return (
              <span
                key={idx}
                className={cn(
                  'w-0.5 rounded-full transition-[height,background-color] duration-150 motion-reduce:transition-none',
                  isRecording ? 'bg-[var(--fg)]/65' : 'bg-[var(--fg)]/25',
                )}
                style={{ height: `${hPx}px` }}
              />
            )
          })}
        </div>

        {isRecording ? (
          <span className="shrink-0 font-mono text-[12px] tabular-nums text-[var(--muted)]">
            {formatVoiceClock(elapsedMs)}
          </span>
        ) : (
          <ShimmerText active className="text-[13px] text-[var(--muted)]">
            Transcribing…
          </ShimmerText>
        )}

        {interimText && isRecording ? (
          <span className="min-w-0 truncate text-[12.5px] text-[var(--fg)]/80">{interimText}</span>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        <Tooltip content="Cancel dictation (Esc)">
          <button
            type="button"
            aria-label="Cancel dictation"
            disabled={isTranscribing}
            onClick={onDiscard}
            className="grid size-7 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)] disabled:opacity-40"
          >
            <X className="size-3.5" />
          </button>
        </Tooltip>
        <Tooltip content={isTranscribing ? 'Transcribing…' : 'Finish & transcribe'}>
          <button
            type="button"
            aria-label="Stop recording"
            disabled={isTranscribing}
            onClick={onConfirm}
            className="grid size-7 cursor-pointer place-items-center rounded-full bg-[var(--fg)] text-[var(--bg)] transition-opacity hover:opacity-90 disabled:opacity-45"
          >
            <Square className="size-2.5 fill-current" />
          </button>
        </Tooltip>
      </div>
    </div>
  )
}

/**
 * 4. Tweenly AI Recorder (`@tweenly/ai-recorder`):
 * Morphing spring capsule with live waveform, timer, pause/resume, cancel & check,
 * transitioning into a scrubbable waveform playback review row before transcribing.
 */
export function TweenlyAiRecorderBar({
  phase,
  elapsedMs,
  history,
  canPause = true,
  reviewUrl,
  reviewPeaks,
  reviewDurationMs = 4000,
  chromeClassName,
  className,
  previewMode = false,
  onPause,
  onResume,
  onDiscard,
  onConfirm,
}: Pick<
  VoiceDeckProps,
  | 'phase'
  | 'elapsedMs'
  | 'history'
  | 'canPause'
  | 'reviewUrl'
  | 'reviewPeaks'
  | 'reviewDurationMs'
  | 'chromeClassName'
  | 'className'
  | 'previewMode'
  | 'onPause'
  | 'onResume'
  | 'onDiscard'
  | 'onConfirm'
>) {
  const reduce = useReducedMotion() ?? false
  const audioRef = useRef<HTMLAudioElement | null>(null)
  const [playing, setPlaying] = useState(false)
  const [progress, setProgress] = useState(previewMode ? 0.38 : 0)

  const peaks = reviewPeaks && reviewPeaks.length > 0 ? reviewPeaks : deterministicWaveArray(28, 2.7)
  const liveBars = history.slice(-28)
  const isPaused = phase === 'paused'
  const isReview = phase === 'review'
  const isTranscribing = phase === 'transcribing'

  useEffect(() => {
    if (!isReview) {
      setPlaying(false)
      setProgress(previewMode ? 0.38 : 0)
    }
  }, [isReview, previewMode])

  useEffect(() => {
    const audio = audioRef.current
    if (!audio || !playing) return
    const id = window.setInterval(() => {
      if (audio.duration && Number.isFinite(audio.duration)) {
        setProgress(Math.min(1, audio.currentTime / audio.duration))
      }
    }, 60)
    return () => window.clearInterval(id)
  }, [playing])

  const togglePlayback = () => {
    if (previewMode) {
      setPlaying((p) => !p)
      return
    }
    const audio = audioRef.current
    if (!audio) return
    if (playing) {
      audio.pause()
      setPlaying(false)
    } else {
      if (progress >= 0.99) {
        audio.currentTime = 0
        setProgress(0)
      }
      void audio.play().catch(() => {})
      setPlaying(true)
    }
  }

  const seekTo = (frac: number) => {
    const clamped = Math.min(1, Math.max(0, frac))
    setProgress(clamped)
    const audio = audioRef.current
    if (audio && audio.duration && Number.isFinite(audio.duration)) {
      audio.currentTime = clamped * audio.duration
    }
  }

  const playedMs = Math.round(progress * reviewDurationMs)

  return (
    <motion.div
      layout
      data-slot="tweenly-ai-recorder"
      data-voice-phase={phase}
      initial={reduce ? { opacity: 0 } : { opacity: 0, scale: 0.96 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={reduce ? { opacity: 0 } : { opacity: 0, scale: 0.96 }}
      transition={SPRING_SOFT}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault()
          onDiscard?.()
        }
      }}
      className={cn(
        'mx-3 my-2 flex h-11 items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--card)] px-2',
        chromeClassName,
        className,
      )}
    >
      <AnimatePresence mode="wait" initial={false}>
        {isReview ? (
          <motion.div
            key="review"
            initial={reduce ? { opacity: 0 } : { opacity: 0, x: 6 }}
            animate={{ opacity: 1, x: 0 }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, x: -6 }}
            transition={{ duration: 0.16 }}
            className="flex w-full items-center gap-2"
          >
            {reviewUrl ? (
              <audio
                ref={audioRef}
                src={reviewUrl}
                preload="metadata"
                onEnded={() => {
                  setPlaying(false)
                  setProgress(1)
                }}
                className="hidden"
              />
            ) : null}

            <Tooltip content={playing ? 'Pause voice preview' : 'Play voice preview'}>
              <button
                type="button"
                aria-label={playing ? 'Pause playback' : 'Play recording'}
                onClick={togglePlayback}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full bg-[var(--surface)] text-[var(--fg)] transition-colors hover:border-[var(--accent)]"
              >
                {playing ? (
                  <Pause className="size-3.5 fill-current" />
                ) : (
                  <Play className="size-3.5 translate-x-px fill-current" />
                )}
              </button>
            </Tooltip>

            {/* Scrubbable playback waveform with accent progress clip */}
            <div
              role="slider"
              tabIndex={0}
              aria-label="Voice recording playback position"
              aria-valuemin={0}
              aria-valuemax={Math.round(reviewDurationMs / 1000)}
              aria-valuenow={Math.round(playedMs / 1000)}
              onPointerDown={(e) => {
                const rect = e.currentTarget.getBoundingClientRect()
                if (rect.width > 0) seekTo((e.clientX - rect.left) / rect.width)
              }}
              onKeyDown={(e) => {
                if (e.key === 'ArrowRight') seekTo(progress + 0.08)
                else if (e.key === 'ArrowLeft') seekTo(progress - 0.08)
                else if (e.key === ' ') {
                  e.preventDefault()
                  togglePlayback()
                }
              }}
              className="relative flex h-6 min-w-0 flex-1 cursor-pointer items-center select-none outline-none"
            >
              <div className="flex h-full w-full items-center justify-between gap-[2px]" aria-hidden="true">
                {peaks.map((p, idx) => {
                  const pct = (idx + 0.5) / peaks.length
                  const played = pct <= progress
                  return (
                    <span
                      key={idx}
                      className={cn(
                        'w-[2.5px] shrink-0 rounded-full transition-colors',
                        played ? 'bg-[var(--accent)]' : 'bg-[var(--fg)]/25',
                      )}
                      style={{ height: `${Math.round(Math.max(18, p * 100))}%` }}
                    />
                  )
                })}
              </div>
            </div>

            <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]">
              {formatVoiceClock(playing || progress > 0 ? playedMs : reviewDurationMs)}
            </span>

            <Tooltip content="Discard voice note">
              <button
                type="button"
                aria-label="Delete recording"
                onClick={onDiscard}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                <Trash2 className="size-3.5" />
              </button>
            </Tooltip>

            <Tooltip content="Transcribe & insert into composer">
              <button
                type="button"
                aria-label="Transcribe recording"
                onClick={onConfirm}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] transition-opacity hover:opacity-90"
              >
                <Check className="size-4" strokeWidth={2.3} />
              </button>
            </Tooltip>
          </motion.div>
        ) : (
          <motion.div
            key="capture"
            initial={reduce ? { opacity: 0 } : { opacity: 0, x: -6 }}
            animate={{ opacity: 1, x: 0 }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, x: 6 }}
            transition={{ duration: 0.16 }}
            className="flex w-full items-center gap-2"
          >
            <Tooltip content="Cancel recording (Esc)">
              <button
                type="button"
                aria-label="Cancel recording"
                disabled={isTranscribing}
                onClick={onDiscard}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)] disabled:opacity-40"
              >
                <Trash2 className="size-3.5" />
              </button>
            </Tooltip>

            <div className="flex shrink-0 items-center gap-1.5 font-mono text-xs tabular-nums text-[var(--fg)]">
              {isTranscribing ? (
                <Loader2 className="size-3 animate-spin text-[var(--accent)]" />
              ) : (
                <span
                  className={cn(
                    'size-2 rounded-full bg-[var(--accent)]',
                    !isPaused && 'animate-pulse',
                    isPaused && 'opacity-45',
                  )}
                />
              )}
              <span>
                {isTranscribing ? 'Transcribing' : isPaused ? 'Paused' : formatVoiceClock(elapsedMs)}
              </span>
            </div>

            <div
              className="flex h-6 min-w-0 flex-1 items-center justify-end gap-[2.5px] overflow-hidden [mask-image:linear-gradient(to_right,transparent,black_20px)]"
              aria-hidden="true"
            >
              {liveBars.map((val, idx) => (
                <span
                  key={idx}
                  className={cn(
                    'w-[2.5px] shrink-0 rounded-full transition-[height] duration-100 motion-reduce:transition-none',
                    isPaused || isTranscribing ? 'bg-[var(--muted)]/50' : 'bg-[var(--fg)]/75',
                  )}
                  style={{
                    height: `${Math.round(Math.max(15, Math.min(100, (isPaused ? 0.2 : val) * 100)))}%`,
                  }}
                />
              ))}
            </div>

            {canPause && !isTranscribing ? (
              isPaused ? (
                <Tooltip content="Resume recording">
                  <button
                    type="button"
                    aria-label="Resume recording"
                    onClick={onResume}
                    className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                  >
                    <Mic className="size-3.5" />
                  </button>
                </Tooltip>
              ) : (
                <Tooltip content="Pause recording">
                  <button
                    type="button"
                    aria-label="Pause recording"
                    onClick={onPause}
                    className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
                  >
                    <Pause className="size-3.5" />
                  </button>
                </Tooltip>
              )
            ) : null}

            <Tooltip content={isTranscribing ? 'Transcribing…' : 'Stop recording'}>
              <button
                type="button"
                aria-label="Stop and save recording"
                disabled={isTranscribing}
                onClick={onConfirm}
                className="grid size-8 shrink-0 cursor-pointer place-items-center rounded-full bg-[var(--accent)] text-[var(--primary-fg)] transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                {isTranscribing ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <Check className="size-4" strokeWidth={2.4} />
                )}
              </button>
            </Tooltip>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.div>
  )
}

const DECK_RENDERERS: Record<ComposerDeckVoiceVariant, (props: VoiceDeckProps) => React.ReactNode> = {
  beui_voice_note: (p) => <BeuiVoiceNoteBar {...p} />,
  composer_deck_recorder: (p) => <ComposerDeckRecorderBar {...p} />,
  assistant_ui_composer_voice: (p) => <AssistantUiComposerVoiceBar {...p} />,
  tweenly_ai_recorder: (p) => <TweenlyAiRecorderBar {...p} />,
}

/**
 * Renders the active full-composer voice recording/review deck inside `PromptComposer`
 * via declarative dispatch table (zero `if/else` ladders).
 */
export function VoiceComposerDeck({
  variant,
  recorder,
  chromeClassName,
  className,
}: {
  variant: ComposerDeckVoiceVariant
  recorder: VoiceRecorderController
  chromeClassName?: string
  className?: string
}) {
  const renderer = DECK_RENDERERS[variant]
  return (
    <>
      {renderer({
        variant,
        phase: recorder.phase,
        elapsedMs: recorder.elapsedMs,
        bins: recorder.bins,
        history: recorder.history,
        interimText: recorder.interimText,
        providerLabel: recorder.providerLabel,
        canPause: recorder.canPause,
        reviewUrl: recorder.review?.url ?? null,
        reviewPeaks: recorder.review?.peaks,
        reviewDurationMs: recorder.review?.durationMs,
        chromeClassName,
        className,
        onPause: recorder.pause,
        onResume: recorder.resume,
        onDiscard: recorder.discard,
        onConfirm: () => {
          if (recorder.phase === 'review') void recorder.submitReview()
          else recorder.stop(true)
        },
      })}
    </>
  )
}
