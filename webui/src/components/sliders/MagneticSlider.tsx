'use client'

import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/utils'

/**
 * Magnetic Slider (from `transitions.dev/detail.html?t=magnetic-slider` / `38-magnetic-slider.md`).
 * Backed by verbatim `.t-mslider*` CSS motion tokens in `index.css`.
 * While held, thumb and clip-path fill track the pointer 1:1; on release they fly together
 * to the nearest named stop with a magnetic spring overshoot.
 */

export interface MagneticSliderStop {
  value: string
  label: string
}

export interface MagneticSliderProps {
  stops: readonly MagneticSliderStop[]
  value: string
  onChange: (value: string) => void
  ariaLabel?: string
  showStopLabels?: boolean
  className?: string
}

export function MagneticSlider({
  stops,
  value,
  onChange,
  ariaLabel = 'Magnetic slider',
  showStopLabels = true,
  className,
}: MagneticSliderProps) {
  const sliderRef = useRef<HTMLDivElement>(null)
  const draggingRef = useRef(false)
  const snapTimerRef = useRef<number | null>(null)
  const last = Math.max(1, stops.length - 1)
  const resolvedIdx = Math.max(
    0,
    stops.findIndex((s) => s.value === value),
  )
  const [liveIdx, setLiveIdx] = useState(resolvedIdx)

  useEffect(() => {
    if (!draggingRef.current) setLiveIdx(resolvedIdx)
  }, [resolvedIdx])

  const paintRatio = useCallback((ratio: number) => {
    const el = sliderRef.current
    if (!el) return
    const rect = el.getBoundingClientRect()
    const w = rect.width
    if (w <= 0) return
    const style = getComputedStyle(el)
    const thumb = parseFloat(style.getPropertyValue('--mslider-thumb')) || 22
    const inset = parseFloat(style.getPropertyValue('--mslider-inset')) || 2
    const travel = Math.max(1, w - thumb - inset * 2)
    const clamped = Math.max(0, Math.min(1, ratio))
    const x = travel * clamped
    const centre = inset + x + thumb / 2
    el.style.setProperty('--x', `${x.toFixed(2)}px`)
    el.style.setProperty('--cut', `${(100 - (centre / w) * 100).toFixed(2)}%`)
    el.classList.toggle('is-min', clamped <= 0.0005)
  }, [])

  useLayoutEffect(() => {
    if (!draggingRef.current) {
      paintRatio(resolvedIdx / last)
    }
  }, [resolvedIdx, last, paintRatio])

  useEffect(() => {
    const el = sliderRef.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const ro = new ResizeObserver(() => {
      if (!draggingRef.current) paintRatio(resolvedIdx / last)
    })
    ro.observe(el)
    return () => {
      ro.disconnect()
      if (snapTimerRef.current !== null) window.clearTimeout(snapTimerRef.current)
    }
  }, [resolvedIdx, last, paintRatio])

  const ratioFromEvent = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = sliderRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    const style = getComputedStyle(el)
    const thumb = parseFloat(style.getPropertyValue('--mslider-thumb')) || 22
    const inset = parseFloat(style.getPropertyValue('--mslider-inset')) || 2
    const travel = Math.max(1, rect.width - thumb - inset * 2)
    const x = e.clientX - rect.left - inset - thumb / 2
    return Math.max(0, Math.min(1, x / travel))
  }

  const triggerSnap = (idx: number) => {
    const el = sliderRef.current
    const bounded = Math.max(0, Math.min(last, idx))
    setLiveIdx(bounded)
    if (el) {
      el.classList.remove('is-grabbed')
      el.classList.add('is-snapping')
      paintRatio(bounded / last)
      if (snapTimerRef.current !== null) window.clearTimeout(snapTimerRef.current)
      snapTimerRef.current = window.setTimeout(() => {
        el.classList.remove('is-snapping')
      }, 420)
    }
    const target = stops[bounded]
    if (target && target.value !== value) {
      onChange(target.value)
    }
  }

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = sliderRef.current
    if (!el) return
    draggingRef.current = true
    try {
      el.setPointerCapture(e.pointerId)
    } catch {
      // Ignore synthetic events
    }
    el.classList.remove('is-snapping')
    el.classList.add('is-grabbed')
    const ratio = ratioFromEvent(e)
    paintRatio(ratio)
    const nearest = Math.round(ratio * last)
    setLiveIdx(nearest)
    const nextStop = stops[nearest]
    if (nextStop && nextStop.value !== value) onChange(nextStop.value)
  }

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    const ratio = ratioFromEvent(e)
    paintRatio(ratio)
    const nearest = Math.round(ratio * last)
    if (nearest !== liveIdx) {
      setLiveIdx(nearest)
      const nextStop = stops[nearest]
      if (nextStop && nextStop.value !== value) onChange(nextStop.value)
    }
  }

  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    draggingRef.current = false
    const nearest = Math.round(ratioFromEvent(e) * last)
    triggerSnap(nearest)
  }

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step =
      e.key === 'ArrowRight' || e.key === 'ArrowUp'
        ? 1
        : e.key === 'ArrowLeft' || e.key === 'ArrowDown'
          ? -1
          : 0
    if (!step) return
    e.preventDefault()
    triggerSnap(resolvedIdx + step)
  }

  const activeStop = stops[liveIdx] || stops[0]

  return (
    <div data-slot="magnetic-slider" className={cn('flex w-full min-w-0 flex-col gap-1.5 select-none', className)}>
      <div
        ref={sliderRef}
        role="slider"
        tabIndex={0}
        aria-label={ariaLabel}
        aria-valuemin={1}
        aria-valuemax={stops.length}
        aria-valuenow={liveIdx + 1}
        aria-valuetext={activeStop?.label || ''}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        onKeyDown={onKeyDown}
        className="t-mslider w-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/45 rounded-full"
      >
        <div className="t-mslider-track">
          <span className="t-mslider-dots">
            {stops.map((s) => (
              <i key={s.value} className="t-mslider-dot" />
            ))}
          </span>
          <span className="t-mslider-fill" />
          <span className="t-mslider-dots t-mslider-dots--on">
            {stops.map((s) => (
              <i key={s.value} className="t-mslider-dot" />
            ))}
          </span>
        </div>
        <span className="t-mslider-thumb" />
      </div>

      {showStopLabels ? (
        <div className="flex items-center justify-between gap-1 px-0.5">
          {stops.map((s, idx) => {
            const isCurrent = idx === liveIdx
            return (
              <span
                key={s.value}
                onClick={() => triggerSnap(idx)}
                className={cn(
                  'cursor-pointer truncate text-[10.5px] transition-colors',
                  isCurrent
                    ? 'font-medium text-[var(--accent)]'
                    : 'text-[var(--muted)]/75 hover:text-[var(--fg)]',
                )}
              >
                {s.label}
              </span>
            )
          })}
        </div>
      ) : null}
    </div>
  )
}
