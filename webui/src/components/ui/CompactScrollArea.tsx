import {
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import type Lenis from 'lenis'
import { cn } from '@/lib/utils'
import { isZenkoDesktop } from '@/lib/desktop'
import { useSharedReducedMotion } from '@/lib/linear-spring'
import { ScrollEffectsOverlay } from '@/components/skiperui/scroll-effects'

const MIN_THUMB_PX = 12
const MAX_THUMB_PX = 20
const TRACK_INSET_PX = 8
const EASE_SCROLL = (t: number) => Math.min(1, 1.001 - 2 ** (-10 * t))

function readScopedThumbHeightPx(el: HTMLElement | null, fallbackMax: number): number {
  if (typeof window === 'undefined') return fallbackMax
  try {
    const raw = getComputedStyle(el || document.documentElement)
      .getPropertyValue('--scrollbar-thumb-height')
      .trim()
    const parsed = Number.parseFloat(raw)
    if (Number.isFinite(parsed) && parsed >= 8) {
      return Math.max(10, Math.min(64, Math.round(parsed)))
    }
  } catch {
    // SSR / detached node fallback
  }
  return fallbackMax
}

/**
 * Universal compact overlay scroll container with a short, slightly wider rounded pill thumb
 * tinted by the active global theme (`--scrollbar-thumb` / `--accent`).
 * Hides native browser scrollbars, supports smooth pointer dragging, optional Lenis smooth wheel
 * scrolling (`smooth`), auto-height bounded containers (`autoHeight`), and streaming bottom-stick (`stickToBottom`).
 */
export function CompactScrollArea({
  children,
  className,
  viewportClassName,
  smooth = false,
  autoHeight = false,
  stickToBottom = false,
  minThumbPx = MIN_THUMB_PX,
  maxThumbPx = MAX_THUMB_PX,
  insetPx = TRACK_INSET_PX,
}: {
  children: ReactNode
  className?: string
  viewportClassName?: string
  smooth?: boolean
  autoHeight?: boolean
  stickToBottom?: boolean
  minThumbPx?: number
  maxThumbPx?: number
  insetPx?: number
}) {
  const reduceMotion = useSharedReducedMotion()
  const viewportRef = useRef<HTMLDivElement>(null)
  const contentRef = useRef<HTMLDivElement>(null)
  const lenisRef = useRef<Lenis | null>(null)
  const wakeLenisRef = useRef<(() => void) | null>(null)
  const pinnedBottomRef = useRef(true)
  const globalThumbHeightRef = useRef<number>(maxThumbPx)
  const scrollRafRef = useRef<number>(0)
  const [metrics, setMetrics] = useState({
    overflow: false,
    thumbHeight: maxThumbPx,
    thumbTop: insetPx,
    progress: 0,
    atTop: true,
    atBottom: true,
  })
  const [dragging, setDragging] = useState(false)
  const [scrolling, setScrolling] = useState(false)
  const hideTimerRef = useRef<number | undefined>(undefined)
  const dragStateRef = useRef<{
    pointerId: number
    startY: number
    startScrollTop: number
    maxScroll: number
    travel: number
  } | null>(null)

  const syncMetrics = useCallback(() => {
    const el = viewportRef.current
    if (!el) return
    const { scrollTop, scrollHeight, clientHeight } = el
    const maxScroll = Math.max(0, scrollHeight - clientHeight)
    if (stickToBottom && !dragStateRef.current) {
      pinnedBottomRef.current = maxScroll - scrollTop < 28
    }
    if (maxScroll <= 1 || clientHeight <= insetPx * 2) {
      setMetrics((prev) =>
        prev.overflow
          ? {
              overflow: false,
              thumbHeight: maxThumbPx,
              thumbTop: insetPx,
              progress: 0,
              atTop: true,
              atBottom: true,
            }
          : prev,
      )
      return
    }
    const trackHeight = Math.max(20, clientHeight - insetPx * 2)
    const globalHeight = globalThumbHeightRef.current
    const effectiveMax = Math.min(trackHeight, globalHeight)
    const effectiveMin = Math.max(8, Math.min(effectiveMax, Math.min(minThumbPx, Math.round(globalHeight * 0.65))))
    const proportional = Math.round((clientHeight / scrollHeight) * trackHeight)
    const thumbHeight = Math.max(effectiveMin, Math.min(effectiveMax, proportional))
    const travel = Math.max(1, trackHeight - thumbHeight)
    const progress = Math.max(0, Math.min(1, scrollTop / maxScroll))
    const thumbTop = insetPx + progress * travel
    const atTop = scrollTop <= 4
    const atBottom = maxScroll - scrollTop <= 4
    setMetrics((prev) =>
      prev.overflow &&
      prev.thumbHeight === thumbHeight &&
      Math.abs(prev.thumbTop - thumbTop) < 0.5 &&
      prev.atTop === atTop &&
      prev.atBottom === atBottom
        ? prev
        : { overflow: true, thumbHeight, thumbTop, progress, atTop, atBottom },
    )
  }, [stickToBottom, minThumbPx, maxThumbPx, insetPx])

  // Optional Lenis smooth wheel scrolling — dynamically imported ONLY in browser mode
  // (0 KB cost on Zenko Desktop where native WebKitGTK C++ smooth scrolling is used).
  useEffect(() => {
    if (!smooth || reduceMotion || isZenkoDesktop()) {
      lenisRef.current = null
      wakeLenisRef.current = null
      return
    }
    const wrapper = viewportRef.current
    const content = contentRef.current
    if (!wrapper || !content) return

    let disposed = false
    let cleanupLenis: (() => void) | null = null

    void import('lenis').then(({ default: LenisCtor }) => {
      if (disposed) return
      const lenis = new LenisCtor({
        wrapper,
        content,
        lerp: 0.1,
        duration: 1.1,
        smoothWheel: true,
        syncTouch: false,
        easing: EASE_SCROLL,
      })
      lenisRef.current = lenis

      let rafId = 0
      let idleFrames = 0
      const tick = (time: number) => {
        lenis.raf(time)
        const moving =
          Boolean(lenis.isScrolling) ||
          Math.abs(lenis.velocity) > 0.01 ||
          Math.abs(lenis.targetScroll - lenis.animatedScroll) > 0.5
        if (moving) {
          idleFrames = 0
          rafId = requestAnimationFrame(tick)
        } else if (idleFrames < 4) {
          idleFrames += 1
          rafId = requestAnimationFrame(tick)
        } else {
          rafId = 0
        }
      }
      const wake = () => {
        idleFrames = 0
        if (!rafId) {
          rafId = requestAnimationFrame(tick)
        }
      }
      wakeLenisRef.current = wake

      wrapper.addEventListener('wheel', wake, { passive: true })
      wrapper.addEventListener('touchstart', wake, { passive: true })
      wrapper.addEventListener('scroll', wake, { passive: true })

      cleanupLenis = () => {
        wrapper.removeEventListener('wheel', wake)
        wrapper.removeEventListener('touchstart', wake)
        wrapper.removeEventListener('scroll', wake)
        if (rafId) cancelAnimationFrame(rafId)
        wakeLenisRef.current = null
        lenis.destroy()
        lenisRef.current = null
      }
    })

    return () => {
      disposed = true
      cleanupLenis?.()
    }
  }, [smooth, reduceMotion])

  useLayoutEffect(() => {
    const el = viewportRef.current
    const content = contentRef.current
    if (!el) return
    globalThumbHeightRef.current = readScopedThumbHeightPx(el, maxThumbPx)
    syncMetrics()

    let pendingRaf = 0
    const runChange = () => {
      pendingRaf = 0
      if (stickToBottom && pinnedBottomRef.current && !dragStateRef.current) {
        el.scrollTop = el.scrollHeight
      }
      lenisRef.current?.resize()
      syncMetrics()
    }
    const scheduleChange = () => {
      if (!pendingRaf) {
        pendingRaf = requestAnimationFrame(runChange)
      }
    }
    const onScrollbarUpdated = () => {
      globalThumbHeightRef.current = readScopedThumbHeightPx(el, maxThumbPx)
      scheduleChange()
    }

    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(scheduleChange) : null
    ro?.observe(el)
    if (content) ro?.observe(content)
    window.addEventListener('zenko-scrollbar-updated', onScrollbarUpdated)

    return () => {
      window.removeEventListener('zenko-scrollbar-updated', onScrollbarUpdated)
      if (pendingRaf) cancelAnimationFrame(pendingRaf)
      ro?.disconnect()
    }
  }, [syncMetrics, stickToBottom, maxThumbPx])

  useEffect(
    () => () => {
      if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
      if (scrollRafRef.current) cancelAnimationFrame(scrollRafRef.current)
    },
    [],
  )

  const handleScroll = () => {
    if (!scrollRafRef.current) {
      scrollRafRef.current = requestAnimationFrame(() => {
        scrollRafRef.current = 0
        syncMetrics()
      })
    }
    setScrolling(true)
    if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
    hideTimerRef.current = window.setTimeout(() => setScrolling(false), 900)
  }

  const scrollToOffset = (top: number, immediate: boolean) => {
    const el = viewportRef.current
    if (!el) return
    const clamped = Math.max(0, Math.min(top, Math.max(0, el.scrollHeight - el.clientHeight)))
    if (lenisRef.current) {
      lenisRef.current.scrollTo(clamped, { immediate })
      wakeLenisRef.current?.()
    } else if (immediate) {
      el.scrollTop = clamped
    } else {
      el.scrollTo({ top: clamped, behavior: 'smooth' })
    }
  }

  return (
    <div className={cn('group/scroll relative min-h-0 overflow-hidden', className)}>
      <div
        ref={viewportRef}
        onScroll={handleScroll}
        className={cn(
          'scrollbar-hide w-full overflow-y-auto overscroll-contain',
          !autoHeight && 'h-full',
          viewportClassName,
        )}
      >
        <div ref={contentRef} className="min-w-0">
          {children}
        </div>
      </div>

      <ScrollEffectsOverlay metrics={metrics} scrolling={scrolling || dragging} />

      {metrics.overflow && (
        <div
          aria-hidden="true"
          onPointerDown={(e) => {
            if (e.target !== e.currentTarget) return
            const el = viewportRef.current
            if (!el) return
            const rect = e.currentTarget.getBoundingClientRect()
            const clickY = e.clientY - rect.top - insetPx - metrics.thumbHeight / 2
            const trackHeight = Math.max(20, el.clientHeight - insetPx * 2)
            const travel = Math.max(1, trackHeight - metrics.thumbHeight)
            const ratio = Math.max(0, Math.min(1, clickY / travel))
            scrollToOffset(ratio * (el.scrollHeight - el.clientHeight), false)
          }}
          className="absolute inset-y-0 right-0 z-10 w-2.5 select-none"
        >
          <div
            onPointerDown={(e) => {
              e.preventDefault()
              e.stopPropagation()
              const el = viewportRef.current
              if (!el) return
              const trackHeight = Math.max(20, el.clientHeight - insetPx * 2)
              const travel = Math.max(1, trackHeight - metrics.thumbHeight)
              dragStateRef.current = {
                pointerId: e.pointerId,
                startY: e.clientY,
                startScrollTop: el.scrollTop,
                maxScroll: Math.max(1, el.scrollHeight - el.clientHeight),
                travel,
              }
              setDragging(true)
              e.currentTarget.setPointerCapture(e.pointerId)
            }}
            onPointerMove={(e) => {
              const drag = dragStateRef.current
              if (!drag || drag.pointerId !== e.pointerId) return
              const deltaY = e.clientY - drag.startY
              scrollToOffset(drag.startScrollTop + (deltaY / drag.travel) * drag.maxScroll, true)
            }}
            onPointerUp={(e) => {
              if (dragStateRef.current?.pointerId === e.pointerId) {
                dragStateRef.current = null
                setDragging(false)
                if (e.currentTarget.hasPointerCapture?.(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId)
                }
              }
            }}
            onPointerCancel={() => {
              dragStateRef.current = null
              setDragging(false)
            }}
            style={{
              height: metrics.thumbHeight,
              width: dragging
                ? 'calc(max(2px, var(--scrollbar-size, 4px)) + 1px)'
                : 'max(2px, var(--scrollbar-size, 4px))',
              transform: `translateY(${metrics.thumbTop}px)`,
              backgroundColor: dragging
                ? 'var(--scrollbar-thumb-hover, var(--accent))'
                : 'var(--scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent))',
            }}
            className={cn(
              'mx-auto rounded-full transition-[width,opacity,background-color] duration-150',
              dragging
                ? 'opacity-100 cursor-grabbing'
                : scrolling
                  ? 'opacity-88 cursor-grab hover:opacity-100'
                  : 'opacity-55 cursor-grab group-hover/scroll:opacity-85 hover:opacity-100',
            )}
          />
        </div>
      )}
    </div>
  )
}
