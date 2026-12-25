import { useSyncExternalStore } from 'react'

/**
 * Pure damped-harmonic oscillator solver generating native CSS `linear(...)` timing curves.
 * WebKitGTK & Chromium offload `linear()` curves on `transform`/`opacity` 100% to the GPU
 * compositor thread (immune to React main-thread commits and 0 KB JS animation runtime).
 */
export function buildLinearSpringEasing(
  stiffness: number,
  damping: number,
  mass = 1,
  samples = 28,
): { durationMs: number; easing: string } {
  const omega0 = Math.sqrt(stiffness / mass)
  const zeta = damping / (2 * Math.sqrt(stiffness * mass))
  const dt = 0.004
  const maxSecs = 1.4
  const points: Array<[number, number]> = [[0, 0]]
  let settledTime = 0.35

  let pos = 0
  let vel = 0
  for (let t = dt; t <= maxSecs; t += dt) {
    // Semi-implicit Euler integration of x'' + 2*zeta*omega0*x' + omega0^2*(x - 1) = 0
    const acc = -omega0 * omega0 * (pos - 1) - 2 * zeta * omega0 * vel
    vel += acc * dt
    pos += vel * dt
    points.push([t, pos])
    if (Math.abs(1 - pos) < 0.002 && Math.abs(vel) < 0.01) {
      settledTime = t
      break
    }
  }

  const out: string[] = []
  for (let i = 0; i <= samples; i++) {
    const targetT = (i / samples) * settledTime
    const idx = Math.min(points.length - 1, Math.round(targetT / dt))
    const val = i === 0 ? 0 : i === samples ? 1 : points[idx][1]
    out.push(val.toFixed(4).replace(/0+$/, '').replace(/\.$/, ''))
  }

  return {
    durationMs: Math.max(120, Math.round(settledTime * 1000)),
    easing: `linear(${out.join(', ')})`,
  }
}

export const CSS_SPRING_PRESS = buildLinearSpringEasing(520, 34, 0.75)
export const CSS_SPRING_SNAPPY = buildLinearSpringEasing(440, 32, 0.85)
export const CSS_SPRING_PANEL = buildLinearSpringEasing(380, 34, 0.9)

// ─── Shared Singleton Reduced-Motion Store (1 matchMedia listener app-wide) ──

let cachedReducedMotion = false
let reducedListeners: Set<() => void> | null = null
let reducedMediaBound = false

function subscribeReducedMotion(cb: () => void): () => void {
  if (!reducedListeners) reducedListeners = new Set()
  reducedListeners.add(cb)
  if (!reducedMediaBound && typeof window !== 'undefined' && window.matchMedia) {
    reducedMediaBound = true
    const mql = window.matchMedia('(prefers-reduced-motion: reduce)')
    cachedReducedMotion = mql.matches
    const onChange = (ev: MediaQueryListEvent) => {
      cachedReducedMotion = ev.matches
      reducedListeners?.forEach((fn) => fn())
    }
    mql.addEventListener('change', onChange)
  }
  return () => {
    reducedListeners?.delete(cb)
  }
}

function getReducedMotionSnapshot(): boolean {
  if (!reducedMediaBound && typeof window !== 'undefined' && window.matchMedia) {
    cachedReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  }
  return cachedReducedMotion
}

export function useSharedReducedMotion(): boolean {
  return useSyncExternalStore(subscribeReducedMotion, getReducedMotionSnapshot, () => false)
}

// ─── Shared Singleton 30s Clock Store (1 interval app-wide for relative times) ──

let sharedClockNow = Date.now()
const clockListeners = new Set<() => void>()
let clockIntervalId: number | null = null

function subscribeSharedClock(cb: () => void): () => void {
  clockListeners.add(cb)
  if (clockIntervalId === null && typeof window !== 'undefined') {
    sharedClockNow = Date.now()
    clockIntervalId = window.setInterval(() => {
      sharedClockNow = Date.now()
      clockListeners.forEach((fn) => fn())
    }, 30_000)
  }
  return () => {
    clockListeners.delete(cb)
    if (clockListeners.size === 0 && clockIntervalId !== null && typeof window !== 'undefined') {
      window.clearInterval(clockIntervalId)
      clockIntervalId = null
    }
  }
}

export function useSharedClockNow(): number {
  return useSyncExternalStore(subscribeSharedClock, () => sharedClockNow, () => sharedClockNow)
}

// ─── Isolated Composer Draft External Store (Zero App.tsx Re-Renders on Typing) ──

let composerDraft = ''
const composerDraftListeners = new Set<() => void>()

export function getComposerDraft(): string {
  return composerDraft
}

export function setComposerDraft(next: string | ((prev: string) => string)): void {
  const resolved = typeof next === 'function' ? next(composerDraft) : next
  if (resolved === composerDraft) return
  composerDraft = resolved
  composerDraftListeners.forEach((fn) => fn())
}

function subscribeComposerDraft(cb: () => void): () => void {
  composerDraftListeners.add(cb)
  return () => {
    composerDraftListeners.delete(cb)
  }
}

export function useComposerDraft(): string {
  return useSyncExternalStore(subscribeComposerDraft, getComposerDraft, () => '')
}
