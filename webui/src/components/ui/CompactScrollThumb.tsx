'use client'

import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/utils'

interface CompactScrollOverlayProps {
  /** Scrollable element whose vertical scroll progress drives the compact pill thumb. */
  targetRef: RefObject<HTMLElement | null>
  /** Minimum pill thumb height in px. */
  minThumbPx?: number
  /** Maximum pill thumb height in px (keeps the thumb compact even on modest overflow). */
  maxThumbPx?: number
  /** Top/bottom inset along the track in px. */
  insetPx?: number
  /** Top offset in px (e.g. below a sticky table header). */
  topOffsetPx?: number
  /** Use chat-scoped scrollbar CSS variables (`--chat-scrollbar-*`) instead of global `--scrollbar-*`. */
  chatScoped?: boolean
  /** Edge placement for vertical scrollbar (`right` default, or `left`). */
  side?: 'right' | 'left'
  /** Visual scrollbar presentation (`accent_thin`, `muted_thin`, `minimal`, `beui_message_scroller`). */
  scrollerStyle?: string
  /** Strictly cap thumb height to `maxThumbPx` even when global `--scrollbar-thumb-height` is taller. */
  strictMax?: boolean
  className?: string
}

function readGlobalThumbHeightPx(el: HTMLElement | null, fallbackMax: number): number {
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
 * Reusable zero-idle-CPU compact vertical scrollbar pill overlay.
 * Obeys global `--scrollbar-size`, `--scrollbar-thumb-height`, and `--scrollbar-thumb` tokens
 * everywhere across the website (while `[data-scrollbar-scope="right-dock"]` overrides them locally).
 */
export function CompactScrollOverlay({
  targetRef,
  minThumbPx = 12,
  maxThumbPx = 20,
  insetPx = 8,
  topOffsetPx = 0,
  chatScoped = false,
  side = 'right',
  scrollerStyle,
  strictMax,
  className,
}: CompactScrollOverlayProps) {
  const enforceStrictMax = strictMax ?? chatScoped
  const [metrics, setMetrics] = useState({
    overflow: false,
    thumbHeight: maxThumbPx,
    thumbTop: insetPx,
  })
  const [dragging, setDragging] = useState(false)
  const [scrolling, setScrolling] = useState(false)
  const hideTimerRef = useRef<number | undefined>(undefined)
  const globalThumbHeightRef = useRef<number>(maxThumbPx)
  const dragStateRef = useRef<{
    pointerId: number
    startY: number
    startScrollTop: number
    maxScroll: number
    travel: number
  } | null>(null)

  const syncMetrics = useCallback(() => {
    const el = targetRef.current
    if (!el) return
    const { scrollTop, scrollHeight, clientHeight } = el
    const maxScroll = Math.max(0, scrollHeight - clientHeight)
    const usableHeight = Math.max(0, clientHeight - topOffsetPx)
    if (maxScroll <= 1 || usableHeight <= insetPx * 2 + 12) {
      setMetrics((prev) =>
        prev.overflow
          ? { overflow: false, thumbHeight: maxThumbPx, thumbTop: insetPx }
          : prev,
      )
      return
    }
    const trackHeight = Math.max(20, usableHeight - insetPx * 2)
    const globalHeight = globalThumbHeightRef.current
    const effectiveMax = enforceStrictMax
      ? Math.min(trackHeight, maxThumbPx, globalHeight)
      : Math.min(trackHeight, globalHeight)
    const effectiveMin = Math.max(
      8,
      Math.min(effectiveMax, Math.min(minThumbPx, Math.round(effectiveMax * 0.72))),
    )
    const proportional = Math.round((clientHeight / scrollHeight) * trackHeight)
    const thumbHeight = Math.max(effectiveMin, Math.min(effectiveMax, proportional))
    const travel = Math.max(1, trackHeight - thumbHeight)
    const progress = Math.max(0, Math.min(1, scrollTop / maxScroll))
    const thumbTop = insetPx + progress * travel
    setMetrics((prev) =>
      prev.overflow &&
      prev.thumbHeight === thumbHeight &&
      Math.abs(prev.thumbTop - thumbTop) < 0.5
        ? prev
        : { overflow: true, thumbHeight, thumbTop },
    )
  }, [targetRef, minThumbPx, maxThumbPx, insetPx, topOffsetPx, enforceStrictMax])

  useLayoutEffect(() => {
    const el = targetRef.current
    if (!el) return
    globalThumbHeightRef.current = readGlobalThumbHeightPx(el, maxThumbPx)
    syncMetrics()

    let pendingRaf = 0
    const schedule = () => {
      if (!pendingRaf) {
        pendingRaf = requestAnimationFrame(() => {
          pendingRaf = 0
          syncMetrics()
        })
      }
    }

    const onScrollbarUpdated = () => {
      globalThumbHeightRef.current = readGlobalThumbHeightPx(el, maxThumbPx)
      schedule()
    }

    const onScroll = () => {
      schedule()
      setScrolling(true)
      if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
      hideTimerRef.current = window.setTimeout(() => setScrolling(false), 900)
    }

    el.addEventListener('scroll', onScroll, { passive: true })
    window.addEventListener('zenko-scrollbar-updated', onScrollbarUpdated)
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null
    ro?.observe(el)
    if (el.firstElementChild) ro?.observe(el.firstElementChild)

    return () => {
      el.removeEventListener('scroll', onScroll)
      window.removeEventListener('zenko-scrollbar-updated', onScrollbarUpdated)
      if (pendingRaf) cancelAnimationFrame(pendingRaf)
      ro?.disconnect()
    }
  }, [targetRef, maxThumbPx, syncMetrics])

  useEffect(
    () => () => {
      if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
    },
    [],
  )

  if (!metrics.overflow) return null

  const effectiveStyle =
    scrollerStyle ||
    (typeof document !== 'undefined'
      ? (chatScoped
          ? document.documentElement.dataset.chatScrollbar
          : document.documentElement.dataset.scrollbar) || 'accent_thin'
      : 'accent_thin')
  const isBeuiScroller = effectiveStyle === 'beui_message_scroller'

  const thumbColor = dragging
    ? chatScoped
      ? 'var(--chat-scrollbar-thumb-hover, var(--scrollbar-thumb-hover, var(--accent)))'
      : 'var(--scrollbar-thumb-hover, var(--accent))'
    : chatScoped
      ? 'var(--chat-scrollbar-thumb, var(--scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent)))'
      : 'var(--scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent))'

  const thumbWidthVar = chatScoped
    ? 'max(2px, var(--chat-scrollbar-size, var(--scrollbar-size, 4px)))'
    : 'max(2px, var(--scrollbar-size, 4px))'

  return (
    <div
      aria-hidden="true"
      data-slot="compact-scroll-overlay"
      data-scrollbar-side={side}
      data-scroller-style={effectiveStyle}
      style={{ top: topOffsetPx }}
      onPointerDown={(e) => {
        if (e.target !== e.currentTarget) return
        const el = targetRef.current
        if (!el) return
        const rect = e.currentTarget.getBoundingClientRect()
        const clickY = e.clientY - rect.top - insetPx - metrics.thumbHeight / 2
        const trackHeight = Math.max(20, rect.height - insetPx * 2)
        const travel = Math.max(1, trackHeight - metrics.thumbHeight)
        const ratio = Math.max(0, Math.min(1, clickY / travel))
        el.scrollTo({
          top: ratio * Math.max(0, el.scrollHeight - el.clientHeight),
          behavior: 'smooth',
        })
      }}
      className={cn(
        'pointer-events-auto absolute bottom-0 z-20 w-3.5 select-none',
        side === 'left' ? 'left-1' : 'right-1',
        className,
      )}
    >
      {isBeuiScroller ? (
        <span
          aria-hidden="true"
          data-slot="beui-scroller-rail"
          className="pointer-events-none absolute inset-y-2 left-1/2 w-[5px] -translate-x-1/2 rounded-full border border-[var(--border)]/55 bg-[var(--surface)]/70 backdrop-blur-sm"
        />
      ) : null}
      <div
        role="presentation"
        data-slot="compact-scroll-thumb"
        onPointerDown={(e) => {
          e.stopPropagation()
          const el = targetRef.current
          if (!el) return
          const maxScroll = Math.max(0, el.scrollHeight - el.clientHeight)
          const usableHeight = Math.max(20, el.clientHeight - topOffsetPx)
          const trackHeight = Math.max(20, usableHeight - insetPx * 2)
          const travel = Math.max(1, trackHeight - metrics.thumbHeight)
          dragStateRef.current = {
            pointerId: e.pointerId,
            startY: e.clientY,
            startScrollTop: el.scrollTop,
            maxScroll,
            travel,
          }
          setDragging(true)
          e.currentTarget.setPointerCapture(e.pointerId)
        }}
        onPointerMove={(e) => {
          const st = dragStateRef.current
          const el = targetRef.current
          if (!st || !el || st.pointerId !== e.pointerId) return
          const dy = e.clientY - st.startY
          const next = st.startScrollTop + (dy / st.travel) * st.maxScroll
          el.scrollTop = Math.max(0, Math.min(st.maxScroll, next))
        }}
        onPointerUp={(e) => {
          if (dragStateRef.current?.pointerId === e.pointerId) {
            dragStateRef.current = null
            setDragging(false)
            if (e.currentTarget.hasPointerCapture(e.pointerId)) {
              e.currentTarget.releasePointerCapture(e.pointerId)
            }
          }
        }}
        onPointerCancel={(e) => {
          if (dragStateRef.current?.pointerId === e.pointerId) {
            dragStateRef.current = null
            setDragging(false)
          }
        }}
        style={{
          height: `${metrics.thumbHeight}px`,
          width: isBeuiScroller ? `max(5px, ${thumbWidthVar})` : thumbWidthVar,
          transform: `translate3d(0, ${metrics.thumbTop}px, 0)`,
          backgroundColor: isBeuiScroller ? 'var(--accent)' : thumbColor,
          boxShadow:
            isBeuiScroller && (dragging || scrolling)
              ? '0 0 10px color-mix(in srgb, var(--accent) 55%, transparent)'
              : undefined,
        }}
        className={cn(
          'relative mx-auto cursor-grab rounded-full transition-[opacity,background-color,box-shadow] duration-200 active:cursor-grabbing',
          isBeuiScroller
            ? dragging || scrolling
              ? 'opacity-100'
              : 'opacity-70 hover:opacity-100'
            : dragging || scrolling
              ? 'opacity-95'
              : 'opacity-45 hover:opacity-90',
        )}
      />
    </div>
  )
}

interface CompactHorizontalScrollOverlayProps {
  /** Scrollable element whose horizontal scroll progress drives the compact pill thumb. */
  targetRef: RefObject<HTMLElement | null>
  /** Minimum pill thumb width in px. */
  minThumbPx?: number
  /** Fallback maximum pill thumb width in px when `--scrollbar-h-thumb-width` is unset. */
  maxThumbPx?: number
  /** Left/right inset along the horizontal track in px. */
  insetPx?: number
  className?: string
}

function readGlobalHorizontalThumbWidthPx(el: HTMLElement | null, fallbackMax: number): number {
  if (typeof window === 'undefined') return fallbackMax
  try {
    const raw = getComputedStyle(el || document.documentElement)
      .getPropertyValue('--scrollbar-h-thumb-width')
      .trim()
    const parsed = Number.parseFloat(raw)
    if (Number.isFinite(parsed) && parsed >= 14) {
      return Math.max(16, Math.min(120, Math.round(parsed)))
    }
  } catch {
    // SSR / detached node fallback
  }
  return fallbackMax
}

/**
 * Reusable zero-idle-CPU compact horizontal scrollbar pill overlay for Code Blocks, Tables,
 * and Command Snippets. Obeys global `--scrollbar-size`, `--scrollbar-h-thumb-width`, and
 * `--scrollbar-thumb` tokens cleanly with click-to-jump and pointer drag scrubbing.
 */
export function CompactHorizontalScrollOverlay({
  targetRef,
  minThumbPx = 16,
  maxThumbPx = 36,
  insetPx = 10,
  className,
}: CompactHorizontalScrollOverlayProps) {
  const [metrics, setMetrics] = useState({
    overflow: false,
    thumbWidth: maxThumbPx,
    thumbLeft: insetPx,
  })
  const [dragging, setDragging] = useState(false)
  const [scrolling, setScrolling] = useState(false)
  const hideTimerRef = useRef<number | undefined>(undefined)
  const dragStateRef = useRef<{
    pointerId: number
    startX: number
    startScrollLeft: number
    maxScroll: number
    travel: number
  } | null>(null)

  const syncMetrics = useCallback(() => {
    const el = targetRef.current
    if (!el) return
    const { scrollLeft, scrollWidth, clientWidth } = el
    const maxScroll = Math.max(0, scrollWidth - clientWidth)
    if (maxScroll <= 1 || clientWidth <= insetPx * 2 + 20) {
      setMetrics((prev) =>
        prev.overflow
          ? { overflow: false, thumbWidth: maxThumbPx, thumbLeft: insetPx }
          : prev,
      )
      return
    }
    const trackWidth = Math.max(24, clientWidth - insetPx * 2)
    const globalWidth = readGlobalHorizontalThumbWidthPx(el, maxThumbPx)
    const effectiveMax = Math.min(trackWidth, globalWidth)
    const effectiveMin = Math.max(14, Math.min(effectiveMax, Math.min(minThumbPx, Math.round(globalWidth * 0.7))))
    const proportional = Math.round((clientWidth / scrollWidth) * trackWidth)
    const thumbWidth = Math.max(effectiveMin, Math.min(effectiveMax, proportional))
    const travel = Math.max(1, trackWidth - thumbWidth)
    const progress = Math.max(0, Math.min(1, Math.abs(scrollLeft) / maxScroll))
    const thumbLeft = insetPx + progress * travel
    setMetrics((prev) =>
      prev.overflow &&
      prev.thumbWidth === thumbWidth &&
      Math.abs(prev.thumbLeft - thumbLeft) < 0.5
        ? prev
        : { overflow: true, thumbWidth, thumbLeft },
    )
  }, [targetRef, minThumbPx, maxThumbPx, insetPx])

  useLayoutEffect(() => {
    const el = targetRef.current
    if (!el) return
    syncMetrics()

    let pendingRaf = 0
    const schedule = () => {
      if (!pendingRaf) {
        pendingRaf = requestAnimationFrame(() => {
          pendingRaf = 0
          syncMetrics()
        })
      }
    }

    const onScroll = () => {
      syncMetrics()
      setScrolling(true)
      if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
      hideTimerRef.current = window.setTimeout(() => setScrolling(false), 900)
    }

    el.addEventListener('scroll', onScroll, { passive: true })
    window.addEventListener('zenko-scrollbar-updated', schedule)
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null
    ro?.observe(el)
    if (el.firstElementChild) ro?.observe(el.firstElementChild)
    const mo = typeof MutationObserver !== 'undefined' ? new MutationObserver(schedule) : null
    mo?.observe(el, { childList: true, subtree: true })

    return () => {
      el.removeEventListener('scroll', onScroll)
      window.removeEventListener('zenko-scrollbar-updated', schedule)
      if (pendingRaf) cancelAnimationFrame(pendingRaf)
      ro?.disconnect()
      mo?.disconnect()
    }
  }, [targetRef, syncMetrics])

  useEffect(
    () => () => {
      if (hideTimerRef.current) window.clearTimeout(hideTimerRef.current)
    },
    [],
  )

  if (!metrics.overflow) return null

  const thumbColor = dragging
    ? 'var(--scrollbar-thumb-hover, var(--accent))'
    : 'var(--scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent))'

  const thumbHeightVar = 'max(2px, var(--scrollbar-size, 4px))'

  return (
    <div
      aria-hidden="true"
      data-slot="compact-h-scroll-overlay"
      onPointerDown={(e) => {
        if (e.target !== e.currentTarget) return
        const el = targetRef.current
        if (!el) return
        const rect = e.currentTarget.getBoundingClientRect()
        const clickX = e.clientX - rect.left - insetPx - metrics.thumbWidth / 2
        const trackWidth = Math.max(24, rect.width - insetPx * 2)
        const travel = Math.max(1, trackWidth - metrics.thumbWidth)
        const ratio = Math.max(0, Math.min(1, clickX / travel))
        el.scrollTo({
          left: ratio * Math.max(0, el.scrollWidth - el.clientWidth),
          behavior: 'smooth',
        })
      }}
      className={cn(
        'pointer-events-auto absolute inset-x-0 bottom-1 z-20 flex h-3 items-center select-none',
        className,
      )}
    >
      <div
        role="presentation"
        data-slot="compact-h-scroll-thumb"
        onPointerDown={(e) => {
          e.stopPropagation()
          const el = targetRef.current
          if (!el) return
          const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth)
          const trackWidth = Math.max(24, el.clientWidth - insetPx * 2)
          const travel = Math.max(1, trackWidth - metrics.thumbWidth)
          dragStateRef.current = {
            pointerId: e.pointerId,
            startX: e.clientX,
            startScrollLeft: el.scrollLeft,
            maxScroll,
            travel,
          }
          setDragging(true)
          e.currentTarget.setPointerCapture(e.pointerId)
        }}
        onPointerMove={(e) => {
          const st = dragStateRef.current
          const el = targetRef.current
          if (!st || !el || st.pointerId !== e.pointerId) return
          const dx = e.clientX - st.startX
          const next = st.startScrollLeft + (dx / st.travel) * st.maxScroll
          el.scrollLeft = Math.max(0, Math.min(st.maxScroll, next))
        }}
        onPointerUp={(e) => {
          if (dragStateRef.current?.pointerId === e.pointerId) {
            dragStateRef.current = null
            setDragging(false)
            if (e.currentTarget.hasPointerCapture(e.pointerId)) {
              e.currentTarget.releasePointerCapture(e.pointerId)
            }
          }
        }}
        onPointerCancel={(e) => {
          if (dragStateRef.current?.pointerId === e.pointerId) {
            dragStateRef.current = null
            setDragging(false)
          }
        }}
        style={{
          width: `${metrics.thumbWidth}px`,
          height: thumbHeightVar,
          transform: `translate3d(${metrics.thumbLeft}px, 0, 0)`,
          backgroundColor: thumbColor,
        }}
        className={cn(
          'cursor-grab rounded-full transition-[opacity,background-color] duration-200 active:cursor-grabbing',
          dragging || scrolling
            ? 'opacity-95'
            : 'opacity-45 hover:opacity-90',
        )}
      />
    </div>
  )
}
