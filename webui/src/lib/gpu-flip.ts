import { useEffect, useLayoutEffect, useRef, type RefObject } from 'react'

export const GPU_EASE_CSS = 'cubic-bezier(0.22, 1, 0.36, 1)'
export const GPU_GLIDE_MS = 230

/**
 * Single-shot GPU FLIP horizontal glide (`transform: translate3d` ONLY — zero per-frame layout).
 * Measures the element's horizontal center before/after a layout key change (e.g. Left Sidebar
 * or Right Preview Sidebar toggling), inverts the exact pixel delta, and lets the compositor
 * thread glide smoothly to `translate3d(0, 0, 0)` at locked display refresh rate.
 */
export function useGpuHorizontalGlide(
  ref: RefObject<HTMLElement | null>,
  layoutKey: string,
  durationMs = GPU_GLIDE_MS,
) {
  const prevCenterRef = useRef<number | null>(null)
  const prevKeyRef = useRef<string>(layoutKey)
  const timerRef = useRef<number | null>(null)

  useEffect(() => {
    const onResize = () => {
      prevCenterRef.current = null
    }
    window.addEventListener('resize', onResize, { passive: true })
    return () => window.removeEventListener('resize', onResize)
  }, [])

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return

    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches

    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current)
      timerRef.current = null
    }
    el.style.transition = ''
    el.style.transform = ''
    el.style.willChange = ''

    const rect = el.getBoundingClientRect()
    const nextCenter = rect.left + rect.width / 2
    const prevCenter = prevCenterRef.current
    const keyChanged = prevKeyRef.current !== layoutKey

    prevCenterRef.current = nextCenter
    prevKeyRef.current = layoutKey

    if (!keyChanged || prevCenter === null || reduced || durationMs <= 0) {
      return
    }

    const dx = prevCenter - nextCenter
    if (Math.abs(dx) < 2) return

    el.style.willChange = 'transform'
    el.style.transition = 'none'
    el.style.transform = `translate3d(${dx.toFixed(1)}px, 0, 0)`

    // Flush inverted transform once so the compositor picks up the exact start keyframe
    void el.offsetWidth

    el.style.transition = `transform ${durationMs}ms ${GPU_EASE_CSS}`
    el.style.transform = 'translate3d(0, 0, 0)'

    const cleanup = () => {
      el.style.transition = ''
      el.style.transform = ''
      el.style.willChange = ''
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current)
        timerRef.current = null
      }
    }

    const onEnd = (ev: TransitionEvent) => {
      if (ev.target === el && ev.propertyName === 'transform') {
        el.removeEventListener('transitionend', onEnd)
        cleanup()
      }
    }
    el.addEventListener('transitionend', onEnd)
    timerRef.current = window.setTimeout(() => {
      el.removeEventListener('transitionend', onEnd)
      cleanup()
    }, durationMs + 50)

    return () => {
      el.removeEventListener('transitionend', onEnd)
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current)
        timerRef.current = null
      }
    }
  }, [ref, layoutKey, durationMs])
}

/**
 * Pure GPU compositor entrance glide (`transform: translate3d` + `opacity` ONLY)
 * whenever a sidebar switches between collapsed and expanded states without animating `width`.
 */
export function useGpuEdgeGlide(
  ref: RefObject<HTMLElement | null>,
  collapsed: boolean,
  durationMs = 210,
) {
  const mountedRef = useRef(false)
  const prevCollapsedRef = useRef(collapsed)
  const timerRef = useRef<number | null>(null)

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    if (!mountedRef.current) {
      mountedRef.current = true
      prevCollapsedRef.current = collapsed
      return
    }
    if (prevCollapsedRef.current === collapsed) return
    prevCollapsedRef.current = collapsed

    const reduced =
      typeof window !== 'undefined' &&
      window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
    if (reduced || durationMs <= 0) return

    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current)
      timerRef.current = null
    }

    const startX = collapsed ? 14 : -18
    el.style.willChange = 'transform, opacity'
    el.style.transition = 'none'
    el.style.transform = `translate3d(${startX}px, 0, 0)`
    el.style.opacity = '0.78'
    void el.offsetWidth

    el.style.transition = `transform ${durationMs}ms ${GPU_EASE_CSS}, opacity ${Math.round(durationMs * 0.85)}ms ease-out`
    el.style.transform = 'translate3d(0, 0, 0)'
    el.style.opacity = '1'

    const cleanup = () => {
      el.style.transition = ''
      el.style.transform = ''
      el.style.opacity = ''
      el.style.willChange = ''
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current)
        timerRef.current = null
      }
    }

    const onEnd = (ev: TransitionEvent) => {
      if (ev.target === el && ev.propertyName === 'transform') {
        el.removeEventListener('transitionend', onEnd)
        cleanup()
      }
    }
    el.addEventListener('transitionend', onEnd)
    timerRef.current = window.setTimeout(() => {
      el.removeEventListener('transitionend', onEnd)
      cleanup()
    }, durationMs + 50)

    return () => {
      el.removeEventListener('transitionend', onEnd)
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current)
        timerRef.current = null
      }
    }
  }, [ref, collapsed, durationMs])
}
