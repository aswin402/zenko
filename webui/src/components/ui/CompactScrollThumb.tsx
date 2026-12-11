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
  className?: string
}

/**
 * Reusable zero-idle-CPU compact vertical scrollbar pill overlay.
 * Pair with `scrollbar-hide` on the scroll viewport so native browser scrollbars never stretch
 * across 70-85% of the viewport height on modest overflow.
 */
export function CompactScrollOverlay({
  targetRef,
  minThumbPx = 26,
  maxThumbPx = 42,
  insetPx = 8,
  topOffsetPx = 0,
  chatScoped = true,
  className,
}: CompactScrollOverlayProps) {
  const [metrics, setMetrics] = useState({
    overflow: false,
    thumbHeight: maxThumbPx,
    thumbTop: insetPx,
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
    const proportional = Math.round((clientHeight / scrollHeight) * trackHeight)
    const thumbHeight = Math.max(minThumbPx, Math.min(maxThumbPx, Math.min(trackHeight, proportional)))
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
  }, [targetRef, minThumbPx, maxThumbPx, insetPx, topOffsetPx])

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
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null
    ro?.observe(el)
    if (el.firstElementChild) ro?.observe(el.firstElementChild)
    const mo = typeof MutationObserver !== 'undefined' ? new MutationObserver(schedule) : null
    mo?.observe(el, { childList: true, subtree: true })

    return () => {
      el.removeEventListener('scroll', onScroll)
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
    ? chatScoped
      ? 'var(--chat-scrollbar-thumb-hover, var(--accent))'
      : 'var(--scrollbar-thumb-hover, var(--accent))'
    : chatScoped
      ? 'var(--chat-scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent))'
      : 'var(--scrollbar-thumb, color-mix(in srgb, var(--accent) 55%, transparent))'

  const thumbWidthVar = chatScoped
    ? 'max(4px, var(--chat-scrollbar-size, 5px))'
    : 'max(4px, var(--scrollbar-size, 5px))'

  return (
    <div
      aria-hidden="true"
      data-slot="compact-scroll-overlay"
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
        'pointer-events-auto absolute bottom-0 right-1 z-20 w-3 select-none',
        className,
      )}
    >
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
          width: thumbWidthVar,
          transform: `translate3d(0, ${metrics.thumbTop}px, 0)`,
          backgroundColor: thumbColor,
        }}
        className={cn(
          'mx-auto cursor-grab rounded-full transition-[opacity,background-color] duration-200 active:cursor-grabbing',
          dragging || scrolling
            ? 'opacity-95'
            : 'opacity-45 hover:opacity-90',
        )}
      />
    </div>
  )
}
