'use client'

import { useCallback, useEffect, useRef, useState } from 'react'
import { Mic, MicOff, Send, Square, Volume2, X } from 'lucide-react'
import { AdaptiveTtsPlayer } from '@/lib/tts-pipeline'
import {
  extractSpokenMarkdown,
  getCachedVoiceConfig,
  getTtsPlaybackProfile,
  loadVoiceConfig,
  polishDictationChunk,
  subscribeVoiceConfig,
  type VoiceConfigState,
} from '@/lib/voice'
import { bargeInStopAll } from '@/lib/voice-bus'
import { useVoiceFlow } from '@/components/chat/voice/useVoiceFlow'
import { cn } from '@/lib/utils'

export type LiveVoicePhase = 'listening' | 'thinking' | 'speaking' | 'muted'

interface LiveVoiceOverlayProps {
  open: boolean
  onClose: () => void
  /** True while the active Zenko agent session is generating/streaming a reply. */
  isAgentRunning: boolean
  /** Latest completed or streaming assistant message markdown in the active session. */
  latestAssistantText: string
  /** Latest assistant message unique key so we only speak fresh replies once. */
  latestAssistantKey: string
  /** Dispatches the user's spoken turn to the active session. */
  onSubmitTurn: (text: string) => void
  /** Interrupts an in-flight agent turn if the user barges in while thinking. */
  onStopAgent?: () => void
  onNotify?: (msg: string, tone?: 'info' | 'success' | 'error') => void
}

const AUTO_SEND_SETTLE_MS = 850
const ORB_BAR_COUNT = 12

const PHASE_LABELS: Readonly<Record<LiveVoicePhase, { title: string; hint: string }>> = {
  listening: {
    title: 'Listening',
    hint: 'Speak naturally — pauses auto-send, or press Enter',
  },
  thinking: {
    title: 'Thinking',
    hint: 'Zenko is composing a response…',
  },
  speaking: {
    title: 'Speaking',
    hint: 'Tap the orb or press Space anytime to interrupt',
  },
  muted: {
    title: 'Mic paused',
    hint: 'Tap the orb or press Space to resume listening',
  },
}

/**
 * Gemini Live / Apple Siri-inspired full-duplex Conversational Voice Mode overlay.
 *
 * Uses a native top-layer `<dialog>` (Escape + focus management + zero z-index fights),
 * strictly follows Zenko's 60/30/10 active theme tokens (`var(--bg)`, `var(--surface)`,
 * `var(--fg)`, `var(--accent)`), and drives its concentric acoustic orb directly at 60fps
 * from real WebAudio `AnalyserNode` levels via compositor-only `transform`/`opacity`.
 */
export function LiveVoiceOverlay({
  open,
  onClose,
  isAgentRunning,
  latestAssistantText,
  latestAssistantKey,
  onSubmitTurn,
  onStopAgent,
  onNotify,
}: LiveVoiceOverlayProps) {
  const dialogRef = useRef<HTMLDialogElement | null>(null)
  const coreRef = useRef<HTMLDivElement | null>(null)
  const ring1Ref = useRef<HTMLDivElement | null>(null)
  const ring2Ref = useRef<HTMLDivElement | null>(null)
  const ring3Ref = useRef<HTMLDivElement | null>(null)
  const barRefs = useRef<Array<HTMLSpanElement | null>>([])

  const [voiceCfg, setVoiceCfg] = useState<VoiceConfigState>(getCachedVoiceConfig)
  const [phase, setPhase] = useState<LiveVoicePhase>('listening')
  const [draftTranscript, setDraftTranscript] = useState('')
  const [spokenSubtitle, setSpokenSubtitle] = useState('')
  const [muted, setMuted] = useState(false)

  const draftRef = useRef('')
  draftRef.current = draftTranscript
  const phaseRef = useRef<LiveVoicePhase>(phase)
  phaseRef.current = phase
  const awaitingReplyRef = useRef(false)
  const baselineAssistantKeyRef = useRef(latestAssistantKey)
  const spokenKeyRef = useRef(latestAssistantKey)
  const ttsPlayerRef = useRef<AdaptiveTtsPlayer | null>(null)
  const autoSendTimerRef = useRef<number | undefined>(undefined)

  useEffect(() => {
    const unsub = subscribeVoiceConfig(setVoiceCfg)
    void loadVoiceConfig()
    return unsub
  }, [])

  const clearAutoSendTimer = useCallback(() => {
    if (autoSendTimerRef.current !== undefined) {
      window.clearTimeout(autoSendTimerRef.current)
      autoSendTimerRef.current = undefined
    }
  }, [])

  const stopTts = useCallback((smoothFade = true) => {
    if (ttsPlayerRef.current) {
      ttsPlayerRef.current.stop(smoothFade)
      ttsPlayerRef.current.dispose()
      ttsPlayerRef.current = null
    }
    setSpokenSubtitle('')
  }, [])

  const handleCommitDelta = useCallback((delta: string) => {
    setDraftTranscript((prev) => {
      const polished = polishDictationChunk(prev, delta)
      if (!polished) return prev
      return prev.trim() ? `${prev.trimEnd()} ${polished}` : polished
    })
  }, [])

  const voiceFlow = useVoiceFlow({
    disabled: !open,
    onCommitDelta: handleCommitDelta,
    onBargeIn: () => {
      if (phaseRef.current === 'speaking') {
        enterListening()
      }
    },
    onNotify,
  })

  useEffect(() => {
    voiceFlow.setAssistantPlaying(open && phase === 'speaking')
  }, [open, phase, voiceFlow])

  const voiceFlowRef = useRef(voiceFlow)
  voiceFlowRef.current = voiceFlow

  const enterListening = useCallback(() => {
    clearAutoSendTimer()
    stopTts(true)
    setMuted(false)
    setDraftTranscript('')
    draftRef.current = ''
    setPhase('listening')
    if (!voiceFlowRef.current.isActive) {
      void voiceFlowRef.current.start()
    }
  }, [clearAutoSendTimer, stopTts])

  const submitSpokenPrompt = useCallback(
    (explicitText?: string) => {
      clearAutoSendTimer()
      const combined = (
        explicitText ??
        [draftRef.current.trim(), voiceFlowRef.current.interimText.trim()]
          .filter(Boolean)
          .join(' ')
      ).trim()
      if (!combined) return
      voiceFlowRef.current.stop(true)
      setDraftTranscript(combined)
      baselineAssistantKeyRef.current = latestAssistantKey
      awaitingReplyRef.current = true
      setPhase('thinking')
      onSubmitTurn(combined)
    },
    [clearAutoSendTimer, latestAssistantKey, onSubmitTurn],
  )

  // Manage native top-layer <dialog> lifecycle
  useEffect(() => {
    const dlg = dialogRef.current
    if (!dlg) return
    if (open) {
      bargeInStopAll()
      baselineAssistantKeyRef.current = latestAssistantKey
      spokenKeyRef.current = latestAssistantKey
      awaitingReplyRef.current = false
      if (!dlg.open) {
        try {
          dlg.showModal()
        } catch {
          // already open
        }
      }
      enterListening()
    } else {
      clearAutoSendTimer()
      voiceFlowRef.current.stop(true)
      stopTts(true)
      awaitingReplyRef.current = false
      if (dlg.open) dlg.close()
    }
  }, [clearAutoSendTimer, enterListening, latestAssistantKey, open, stopTts])

  // Auto-submit once user finishes a natural utterance in Voice Flow
  useEffect(() => {
    if (!open || phase !== 'listening' || muted) return
    if (voiceFlow.utteranceEndCount === 0) return
    const textNow = draftRef.current.trim()
    if (!textNow) return
    clearAutoSendTimer()
    autoSendTimerRef.current = window.setTimeout(() => {
      if (phaseRef.current === 'listening' && draftRef.current.trim()) {
        submitSpokenPrompt(draftRef.current.trim())
      }
    }, AUTO_SEND_SETTLE_MS)
    return clearAutoSendTimer
  }, [clearAutoSendTimer, muted, open, phase, submitSpokenPrompt, voiceFlow.utteranceEndCount])

  // Speak fresh assistant reply automatically once agent finishes streaming
  useEffect(() => {
    if (!open || !awaitingReplyRef.current) return
    if (isAgentRunning) return
    if (!latestAssistantText.trim()) return
    if (
      latestAssistantKey === baselineAssistantKeyRef.current ||
      latestAssistantKey === spokenKeyRef.current
    ) {
      return
    }

    awaitingReplyRef.current = false
    spokenKeyRef.current = latestAssistantKey

    const cleaned = extractSpokenMarkdown(latestAssistantText)
    if (!cleaned) {
      enterListening()
      return
    }

    let cancelled = false
    setPhase('speaking')
    setSpokenSubtitle(cleaned.slice(0, 180))

    void (async () => {
      const cfg = await loadVoiceConfig()
      if (cancelled || !open) return
      const provider = cfg.tts_provider === 'browser' ? 'edge_tts' : cfg.tts_provider
      const profile = getTtsPlaybackProfile(provider)
      const player = new AdaptiveTtsPlayer({
        markdown: latestAssistantText,
        profile,
        provider,
        voice: cfg.tts_voice_en,
        rate: cfg.tts_rate || 1,
        callbacks: {
          onStatusChange: (st) => {
            if (cancelled) return
            if (st === 'playing') setPhase('speaking')
          },
          onProgress: ({ sentenceIndex }) => {
            if (cancelled) return
            const chunk = player.chunks.find(
              (c) => sentenceIndex >= c.sentenceStart && sentenceIndex <= c.sentenceEnd,
            )
            if (chunk?.text) setSpokenSubtitle(chunk.text)
          },
          onEnd: () => {
            if (cancelled) return
            ttsPlayerRef.current?.dispose()
            ttsPlayerRef.current = null
            setSpokenSubtitle('')
            if (open) enterListening()
          },
          onError: (msg) => {
            if (cancelled) return
            onNotify?.(msg, 'error')
            ttsPlayerRef.current?.dispose()
            ttsPlayerRef.current = null
            if (open) enterListening()
          },
        },
      })
      ttsPlayerRef.current = player
      await player.play()
    })()

    return () => {
      cancelled = true
    }
  }, [
    enterListening,
    isAgentRunning,
    latestAssistantKey,
    latestAssistantText,
    onNotify,
    open,
  ])

  // 60fps GPU-composited audio-reactive orb loop (zero React state churn!)
  useEffect(() => {
    if (!open) return
    const reduce =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
    let raf = 0
    let smoothLevel = 0.12
    const t0 = performance.now()

    const tick = (now: number) => {
      const elapsed = (now - t0) / 1000
      let targetLevel = 0.12
      let bins: number[] = Array.from({ length: ORB_BAR_COUNT }, () => 0.18)

      if (phaseRef.current === 'listening') {
        const micBins = voiceFlowRef.current.bins
        targetLevel = Math.max(0.14, voiceFlowRef.current.level)
        bins = Array.from({ length: ORB_BAR_COUNT }, (_, i) => {
          const idx = Math.floor((i / ORB_BAR_COUNT) * micBins.length)
          return Math.max(0.16, Math.min(1, micBins[idx] ?? 0.2))
        })
      } else if (phaseRef.current === 'speaking' && ttsPlayerRef.current) {
        const outBins = ttsPlayerRef.current.getOutputLevels(ORB_BAR_COUNT)
        const avg = outBins.reduce((s, v) => s + v, 0) / Math.max(1, outBins.length)
        targetLevel = Math.max(0.18, Math.min(1, avg))
        bins = outBins
      } else if (phaseRef.current === 'thinking') {
        targetLevel = 0.24 + Math.sin(elapsed * 2.8) * 0.1
        bins = Array.from({ length: ORB_BAR_COUNT }, (_, i) => {
          const wave = 0.32 + 0.24 * Math.sin(elapsed * 3.4 + i * 0.55)
          return Math.max(0.18, Math.min(0.85, wave))
        })
      }

      smoothLevel = smoothLevel * 0.78 + targetLevel * 0.22
      const breathe = reduce ? 0 : Math.sin(elapsed * 2.1) * 0.028

      if (coreRef.current) {
        const s = 1 + (reduce ? 0 : smoothLevel * 0.22 + breathe)
        coreRef.current.style.transform = `scale(${s.toFixed(4)})`
      }
      if (ring1Ref.current) {
        const s = 1.08 + (reduce ? 0 : smoothLevel * 0.34 + breathe * 1.2)
        ring1Ref.current.style.transform = `scale(${s.toFixed(4)})`
        ring1Ref.current.style.opacity = `${(0.24 + smoothLevel * 0.42).toFixed(3)}`
      }
      if (ring2Ref.current) {
        const s = 1.22 + (reduce ? 0 : smoothLevel * 0.52 - breathe)
        ring2Ref.current.style.transform = `scale(${s.toFixed(4)})`
        ring2Ref.current.style.opacity = `${(0.14 + smoothLevel * 0.28).toFixed(3)}`
      }
      if (ring3Ref.current) {
        const s = 1.38 + (reduce ? 0 : smoothLevel * 0.72)
        ring3Ref.current.style.transform = `scale(${s.toFixed(4)})`
        ring3Ref.current.style.opacity = `${(0.06 + smoothLevel * 0.18).toFixed(3)}`
      }
      for (let i = 0; i < ORB_BAR_COUNT; i++) {
        const el = barRefs.current[i]
        if (!el) continue
        const v = reduce ? 0.35 : Math.max(0.18, Math.min(1, bins[i] ?? 0.2))
        el.style.transform = `scaleY(${v.toFixed(3)})`
      }
      raf = requestAnimationFrame(tick)
    }

    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [open])

  // Keyboard ergonomics inside Live Voice Mode: Space = barge-in / toggle mic, Enter = send now
  useEffect(() => {
    if (!open) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === ' ') {
        e.preventDefault()
        if (phaseRef.current === 'speaking') {
          enterListening()
        } else if (phaseRef.current === 'thinking') {
          onStopAgent?.()
          awaitingReplyRef.current = false
          enterListening()
        } else if (phaseRef.current === 'muted') {
          enterListening()
        } else {
          voiceFlowRef.current.stop(true)
          setMuted(true)
          setPhase('muted')
        }
      } else if (e.key === 'Enter' && phaseRef.current === 'listening') {
        e.preventDefault()
        submitSpokenPrompt()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [enterListening, onStopAgent, open, submitSpokenPrompt])

  const handleOrbClick = () => {
    if (phase === 'speaking') {
      enterListening()
    } else if (phase === 'thinking') {
      onStopAgent?.()
      awaitingReplyRef.current = false
      enterListening()
    } else if (phase === 'muted') {
      enterListening()
    } else if (draftTranscript.trim() || voiceFlow.interimText.trim()) {
      submitSpokenPrompt()
    } else {
      voiceFlow.stop(true)
      setMuted(true)
      setPhase('muted')
    }
  }

  const handleToggleMute = () => {
    if (phase === 'muted') {
      enterListening()
    } else {
      clearAutoSendTimer()
      voiceFlow.stop(true)
      stopTts(true)
      setMuted(true)
      setPhase('muted')
    }
  }

  const meta = PHASE_LABELS[phase]
  const liveLine =
    phase === 'speaking'
      ? spokenSubtitle
      : [draftTranscript.trim(), voiceFlow.interimText.trim()].filter(Boolean).join(' ')
  const modelPill =
    voiceCfg.stt_provider === 'native_rust' || voiceCfg.tts_provider === 'native_rust'
      ? `${voiceCfg.active_local_stt_model} · ${voiceCfg.active_local_tts_model}`
      : `${voiceCfg.stt_provider} · ${voiceCfg.tts_provider}`

  return (
    <dialog
      ref={dialogRef}
      aria-label="Zenko Live Voice Mode"
      data-slot="live-voice-overlay"
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
      onClick={(e) => {
        if (e.target === dialogRef.current) onClose()
      }}
      className="zenko-live-voice-dialog fixed inset-0 m-0 h-dvh w-screen max-h-none max-w-none border-0 bg-transparent p-0 text-[var(--fg)] backdrop:bg-[var(--bg)]/85 backdrop:backdrop-blur-xl"
    >
      <div className="flex h-full w-full flex-col items-center justify-between px-6 py-7">
        {/* Top bar: active local/cloud models & exit */}
        <div className="flex w-full max-w-2xl items-center justify-between gap-3">
          <div className="inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)]/90 px-3 py-1 text-[11.5px] text-[var(--muted)]">
            <span
              className={cn(
                'size-2 rounded-full transition-colors',
                phase === 'muted' ? 'bg-[var(--muted)]/50' : 'bg-[var(--accent)]',
              )}
            />
            <span className="font-medium text-[var(--fg)]">Zenko Live</span>
            <span className="opacity-40">·</span>
            <span className="max-w-[260px] truncate font-mono text-[10.5px]">{modelPill}</span>
          </div>

          <button
            type="button"
            onClick={onClose}
            aria-label="Exit Live Voice Mode"
            className="grid size-9 cursor-pointer place-items-center rounded-full border border-[var(--border)] bg-[var(--surface)] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]"
          >
            <X className="size-4" />
          </button>
        </div>

        {/* Center: Audio-Reactive 60/30/10 Acoustic Orb */}
        <div className="flex flex-col items-center gap-7">
          <button
            type="button"
            onClick={handleOrbClick}
            aria-label={
              phase === 'speaking'
                ? 'Interrupt and listen'
                : phase === 'muted'
                  ? 'Resume listening'
                  : 'Send or pause'
            }
            className="group relative grid size-52 cursor-pointer place-items-center rounded-full outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
          >
            <div
              ref={ring3Ref}
              aria-hidden="true"
              className="pointer-events-none absolute inset-0 rounded-full border border-[var(--accent)]/30 will-change-transform"
              style={{
                background:
                  'radial-gradient(circle, color-mix(in srgb, var(--accent) 16%, transparent) 0%, transparent 72%)',
              }}
            />
            <div
              ref={ring2Ref}
              aria-hidden="true"
              className="pointer-events-none absolute inset-4 rounded-full border border-[var(--accent)]/45 will-change-transform"
              style={{
                background:
                  'radial-gradient(circle, color-mix(in srgb, var(--accent) 22%, transparent) 0%, transparent 72%)',
              }}
            />
            <div
              ref={ring1Ref}
              aria-hidden="true"
              className="pointer-events-none absolute inset-8 rounded-full border border-[var(--accent)]/60 will-change-transform"
            />
            <div
              ref={coreRef}
              className={cn(
                'relative grid size-32 place-items-center rounded-full border transition-colors duration-300 will-change-transform',
                phase === 'muted'
                  ? 'border-[var(--border)] bg-[var(--surface)]'
                  : 'border-[color-mix(in_srgb,var(--accent)_75%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_18%,var(--surface))] shadow-[0_0_48px_-12px_color-mix(in_srgb,var(--accent)_75%,transparent)]',
              )}
            >
              {/* 12-bar live audio spectrum inside the orb */}
              <div
                aria-hidden="true"
                className="flex h-10 items-center gap-[3.5px]"
              >
                {Array.from({ length: ORB_BAR_COUNT }, (_, idx) => (
                  <span
                    key={idx}
                    ref={(el) => {
                      barRefs.current[idx] = el
                    }}
                    className={cn(
                      'h-full w-[3px] origin-center rounded-full transition-colors will-change-transform',
                      phase === 'muted'
                        ? 'bg-[var(--muted)]/40'
                        : phase === 'speaking'
                          ? 'bg-[var(--accent)]'
                          : 'bg-[var(--fg)]/90',
                    )}
                    style={{ transform: 'scaleY(0.24)' }}
                  />
                ))}
              </div>
            </div>
          </button>

          <div className="flex max-w-xl flex-col items-center gap-2 text-center">
            <span className="text-[15px] font-medium tracking-tight text-[var(--fg)]">
              {meta.title}
            </span>
            <p className="min-h-[3.25rem] max-w-lg text-[14px] leading-relaxed text-[var(--fg)]/85">
              {liveLine ? (
                <span>
                  {draftTranscript && phase === 'listening' ? draftTranscript : liveLine}
                  {phase === 'listening' && voiceFlow.interimText ? (
                    <span className="text-[var(--muted)]">
                      {draftTranscript ? ' ' : ''}
                      {voiceFlow.interimText}
                    </span>
                  ) : null}
                </span>
              ) : (
                <span className="text-[var(--muted)]">{meta.hint}</span>
              )}
            </p>
          </div>
        </div>

        {/* Bottom Dock: Mute, Send/Interrupt, End */}
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={handleToggleMute}
            className={cn(
              'inline-flex h-11 cursor-pointer items-center gap-2 rounded-full border px-4 text-[12.5px] font-medium transition-colors',
              phase === 'muted'
                ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--surface))] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] hover:border-[var(--accent)]/55',
            )}
          >
            {phase === 'muted' ? <MicOff className="size-4" /> : <Mic className="size-4" />}
            <span>{phase === 'muted' ? 'Resume mic' : 'Pause mic'}</span>
          </button>

          {phase === 'listening' && (draftTranscript.trim() || voiceFlow.interimText.trim()) ? (
            <button
              type="button"
              onClick={() => submitSpokenPrompt()}
              className="inline-flex h-11 cursor-pointer items-center gap-2 rounded-full bg-[var(--accent)] px-5 text-[12.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              <Send className="size-3.5" />
              <span>Send now</span>
            </button>
          ) : phase === 'speaking' ? (
            <button
              type="button"
              onClick={enterListening}
              className="inline-flex h-11 cursor-pointer items-center gap-2 rounded-full bg-[var(--accent)] px-5 text-[12.5px] font-medium text-[var(--primary-fg)] transition-opacity hover:opacity-90"
            >
              <Volume2 className="size-4" />
              <span>Interrupt</span>
            </button>
          ) : null}

          <button
            type="button"
            onClick={onClose}
            className="inline-flex h-11 cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface)] px-4 text-[12.5px] font-medium text-[var(--muted)] transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]"
          >
            <Square className="size-3 fill-current" />
            <span>End</span>
          </button>
        </div>
      </div>
    </dialog>
  )
}
