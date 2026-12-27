'use client'

import type { TtsPipelineStatus } from '@/lib/tts-pipeline'

export interface ActiveReadAloudHandle {
  id: string
  status: TtsPipelineStatus
  sentenceIndex: number
  sentenceCount: number
  currentSentenceText: string
  elapsed: number
  duration?: number
  progress: number
  rate: number
  providerLabel: string
  getAudioLevels: () => number[]
  toggle: () => void
  stop: (smoothFade?: boolean) => void
  setRate: (rate: number) => void
  seekSentence: (delta: number) => void
}

type BusListener = (active: ActiveReadAloudHandle | null) => void

let currentActive: ActiveReadAloudHandle | null = null
const busListeners = new Set<BusListener>()

function notifyBus() {
  for (const fn of busListeners) {
    try {
      fn(currentActive)
    } catch {
      // ignore listener errors
    }
  }
}

export function subscribeReadAloudBus(fn: BusListener): () => void {
  busListeners.add(fn)
  fn(currentActive)
  return () => busListeners.delete(fn)
}

export function getActiveReadAloud(): ActiveReadAloudHandle | null {
  return currentActive
}

/**
 * Claims exclusive Read Aloud playback for `handle.id`, smoothly fading out any
 * previously playing message so two responses never talk over each other.
 */
export function claimReadAloud(handle: ActiveReadAloudHandle) {
  if (currentActive && currentActive.id !== handle.id) {
    const prev = currentActive
    currentActive = handle
    prev.stop(true)
  } else {
    currentActive = handle
  }
  notifyBus()
}

export function updateReadAloud(handle: ActiveReadAloudHandle) {
  if (!currentActive || currentActive.id !== handle.id) return
  currentActive = handle
  notifyBus()
}

export function releaseReadAloud(id: string) {
  if (!currentActive || currentActive.id !== id) return
  currentActive = null
  notifyBus()
}

/**
 * Instant click-free barge-in: smoothly fades out (40ms) and stops any active Read Aloud
 * playback or browser SpeechSynthesis when the user starts speaking or invokes Voice Mode.
 */
export function bargeInStopAll() {
  if (currentActive) {
    const prev = currentActive
    currentActive = null
    prev.stop(true)
    notifyBus()
  }
  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    try {
      window.speechSynthesis.cancel()
    } catch {
      // ignore
    }
  }
}
