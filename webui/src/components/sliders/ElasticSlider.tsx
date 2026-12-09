'use client'

import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { animate, motion, useMotionValue, useReducedMotion, useSpring, useTransform } from 'motion/react'
import { cn } from '@/lib/utils'

/**
 * Elastic Slider (adapted from `uibrik.com/r/elastic-slider.json`).
 * Stretches rubber-band style past min/max ends and springs back smoothly.
 * Responsive to container width via ResizeObserver and strictly styled with
 * Zenko's theme tokens (`--surface`, `--card`, `--border`, `--fg`, `--muted`, `--accent`).
 */

const THUMB_SIZE = 18
const REST = 26

function rubberband(x: number, min: number, max: number): number {
  if (x >= min && x <= max) return x
  const dim = Math.max(1, max - min)
  if (x < min) {
    const d = min - x
    return min - d / (1 + d / (dim * 0.55))
  }
  const d = x - max
  return max + d / (1 + d / (dim * 0.55))
}

function clamp(x: number, a: number, b: number): number {
  return Math.max(a, Math.min(b, x))
}

function decimalsOf(step: number): number {
  const s = String(step)
  const idx = s.indexOf('.')
  return idx < 0 ? 0 : s.length - idx - 1
}

const SPRING_SNAPPY = { stiffness: 500, damping: 30, mass: 0.6 }
const SPRING_GENTLE = { stiffness: 280, damping: 26, mass: 0.8 }

export interface ElasticSliderProps {
  label?: string
  value?: number
  defaultValue?: number
  min?: number
  max?: number
  step?: number
  unit?: string
  formatValue?: (v: number) => string
  disabled?: boolean
  onChange?: (value: number) => void
  onCommit?: (value: number) => void
  className?: string
  compact?: boolean
}

export function ElasticSlider({
  label,
  value: controlledValue,
  defaultValue = 0,
  min = 0,
  max = 100,
  step = 1,
  unit = '',
  formatValue,
  disabled = false,
  onChange,
  onCommit,
  className,
  compact = false,
}: ElasticSliderProps) {
  const reduce = useReducedMotion() === true
  const isControlled = controlledValue !== undefined
  const [internalVal, setInternalVal] = useState(
    clamp(isControlled ? (controlledValue as number) : defaultValue, min, max),
  )
  const currentVal = isControlled ? clamp(controlledValue as number, min, max) : internalVal

  const outerRef = useRef<HTMLDivElement>(null)
  const [trackW, setTrackW] = useState(240)
  const trackWRef = useRef(240)
  const isDragging = useRef(false)
  const hasMoved = useRef(false)
  const lastCommittedRef = useRef(currentVal)
  const [dragging, setDragging] = useState(false)
  const [hovered, setHovered] = useState(false)

  const dec = decimalsOf(step)
  const snapStep = useCallback(
    (raw: number) => {
      const snapped = min + Math.round((raw - min) / step) * step
      return clamp(Number(snapped.toFixed(dec)), min, max)
    },
    [min, max, step, dec],
  )

  const valueToPx = useCallback(
    (v: number, w = trackWRef.current) => {
      const usable = Math.max(1, w - REST)
      const ratio = max > min ? (clamp(v, min, max) - min) / (max - min) : 0
      return REST + ratio * usable
    },
    [min, max],
  )

  const pxToValue = useCallback(
    (px: number, w = trackWRef.current) => {
      const usable = Math.max(1, w - REST)
      const ratio = clamp((px - REST) / usable, 0, 1)
      return snapStep(min + ratio * (max - min))
    },
    [min, max, snapStep],
  )

  const displayX = useMotionValue(valueToPx(currentVal, trackW))

  useLayoutEffect(() => {
    const el = outerRef.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const measure = () => {
      const nextW = Math.max(96, Math.round(el.getBoundingClientRect().width))
      if (nextW !== trackWRef.current) {
        trackWRef.current = nextW
        setTrackW(nextW)
        if (!isDragging.current) {
          displayX.jump(valueToPx(currentVal, nextW))
        }
      }
    }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [currentVal, displayX, valueToPx])

  useEffect(() => {
    if (!isDragging.current) {
      const target = valueToPx(currentVal, trackWRef.current)
      if (reduce) {
        displayX.jump(target)
      } else {
        animate(displayX, target, { type: 'spring', stiffness: 380, damping: 32 })
      }
    }
  }, [currentVal, displayX, reduce, valueToPx])

  const emitChange = useCallback(
    (next: number) => {
      if (!isControlled) setInternalVal(next)
      if (next !== lastCommittedRef.current) {
        lastCommittedRef.current = next
        onChange?.(next)
      }
    },
    [isControlled, onChange],
  )

  const trackShiftX = useTransform(displayX, (dx) => Math.min(0, dx - REST))
  const trackPillW = useTransform(displayX, (dx) => {
    const w = trackWRef.current
    const ls = Math.max(0, REST - dx)
    const rs = Math.max(0, dx - w)
    return w + ls + rs
  })
  const fillW = useTransform(displayX, (dx) => Math.max(REST, dx))
  const thumbX = useTransform(displayX, (dx) => dx - 12)

  const thumbScaleX = useTransform(displayX, (dx) => {
    if (reduce) return 1
    const w = trackWRef.current
    const stretch = (Math.max(0, REST - dx) + Math.max(0, dx - w)) / Math.max(1, w)
    return 1 + clamp(stretch * 1.15, 0, 0.3)
  })
  const thumbScaleY = useTransform(displayX, (dx) => {
    if (reduce) return 1
    const w = trackWRef.current
    const stretch = (Math.max(0, REST - dx) + Math.max(0, dx - w)) / Math.max(1, w)
    return 1 - clamp(stretch * 0.6, 0, 0.2)
  })

  const trackScaleRaw = useMotionValue(1)
  const trackScale = useSpring(trackScaleRaw, SPRING_SNAPPY)
  const thumbHeightRaw = useMotionValue(compact ? 14 : 18)
  const thumbHeight = useSpring(thumbHeightRaw, SPRING_SNAPPY)
  const thumbOpacityRaw = useMotionValue(0.95)
  const thumbOpacity = useSpring(thumbOpacityRaw, SPRING_GENTLE)

  const applyState = useCallback(
    (h: boolean, d: boolean) => {
      if (reduce) return
      if (d) {
        trackScaleRaw.set(0.985)
        thumbHeightRaw.set(compact ? 12 : 15)
        thumbOpacityRaw.set(0.8)
      } else if (h) {
        trackScaleRaw.set(1)
        thumbHeightRaw.set(compact ? 17 : 21)
        thumbOpacityRaw.set(1)
      } else {
        trackScaleRaw.set(1)
        thumbHeightRaw.set(compact ? 14 : 18)
        thumbOpacityRaw.set(0.95)
      }
    },
    [compact, reduce, thumbHeightRaw, thumbOpacityRaw, trackScaleRaw],
  )

  const getTrackPx = (e: React.PointerEvent) => {
    const rect = outerRef.current?.getBoundingClientRect()
    return rect ? e.clientX - rect.left : REST
  }

  const onPointerDown = useCallback(
    (e: React.PointerEvent) => {
      if (disabled) return
      try {
        e.currentTarget.setPointerCapture(e.pointerId)
      } catch {
        // Ignore capture errors in synthetic events
      }
      isDragging.current = true
      hasMoved.current = false
      setDragging(true)
      applyState(true, true)
      const px = getTrackPx(e)
      const w = trackWRef.current
      displayX.set(reduce ? clamp(px, REST, w) : rubberband(px, REST, w))
      emitChange(pxToValue(clamp(px, REST, w), w))
    },
    [applyState, disabled, displayX, emitChange, pxToValue, reduce],
  )

  const onPointerMove = useCallback(
    (e: React.PointerEvent) => {
      if (!isDragging.current || disabled) return
      hasMoved.current = true
      const px = getTrackPx(e)
      const w = trackWRef.current
      displayX.set(reduce ? clamp(px, REST, w) : rubberband(px, REST, w))
      emitChange(pxToValue(clamp(px, REST, w), w))
    },
    [disabled, displayX, emitChange, pxToValue, reduce],
  )

  const onPointerUp = useCallback(() => {
    if (!isDragging.current) return
    isDragging.current = false
    setDragging(false)
    applyState(hovered, false)
    const w = trackWRef.current
    const dx = displayX.get()
    const nextVal = pxToValue(clamp(dx, REST, w), w)
    const target = valueToPx(nextVal, w)
    if (reduce) {
      displayX.jump(target)
    } else {
      animate(displayX, target, {
        type: 'spring',
        stiffness: hasMoved.current ? 340 : 210,
        damping: 24,
        mass: 0.9,
      })
    }
    onCommit?.(nextVal)
  }, [applyState, displayX, hovered, onCommit, pxToValue, reduce, valueToPx])

  const onKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (disabled) return
      let next = currentVal
      if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = snapStep(currentVal + step)
      else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = snapStep(currentVal - step)
      else if (e.key === 'Home') next = min
      else if (e.key === 'End') next = max
      if (next !== currentVal) {
        e.preventDefault()
        emitChange(next)
        onCommit?.(next)
      }
    },
    [currentVal, disabled, emitChange, max, min, onCommit, snapStep, step],
  )

  const shownLabel = formatValue
    ? formatValue(currentVal)
    : `${dec > 0 ? currentVal.toFixed(dec) : Math.round(currentVal)}${unit}`

  const trackH = compact ? 26 : 30

  return (
    <div
      data-slot="elastic-slider"
      className={cn('flex w-full min-w-0 flex-col gap-1.5 select-none', disabled && 'opacity-50', className)}
    >
      {label ? (
        <div className="flex items-center justify-between gap-2 text-[12px]">
          <span className="font-medium text-[var(--fg)]">{label}</span>
          <span
            className={cn(
              'font-mono text-[11.5px] font-medium tabular-nums text-[var(--muted)] transition-opacity',
              dragging && 'text-[var(--accent)]',
            )}
          >
            {shownLabel}
          </span>
        </div>
      ) : null}

      <motion.div style={{ scale: trackScale }} className="w-full min-w-0">
        <div
          ref={outerRef}
          role="slider"
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={currentVal}
          aria-valuetext={shownLabel}
          aria-label={label || 'Elastic slider'}
          tabIndex={disabled ? -1 : 0}
          onPointerEnter={() => {
            setHovered(true)
            applyState(true, isDragging.current)
          }}
          onPointerLeave={() => {
            setHovered(false)
            if (!isDragging.current) applyState(false, false)
          }}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
          onKeyDown={onKeyDown}
          className="relative w-full outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/40 rounded-lg"
          style={{
            height: trackH,
            overflow: 'visible',
            touchAction: 'none',
            cursor: disabled ? 'default' : dragging ? 'grabbing' : 'grab',
          }}
        >
          {/* Elastic track pill */}
          <motion.div
            style={{
              position: 'absolute',
              top: '50%',
              translateY: '-50%',
              height: trackH,
              x: trackShiftX,
              width: trackPillW,
              overflow: 'hidden',
              pointerEvents: 'none',
            }}
            className="rounded-lg border border-[var(--border)] bg-[var(--bg)]"
          >
            <motion.div
              style={{
                position: 'absolute',
                top: 0,
                left: 0,
                bottom: 0,
                width: fillW,
              }}
              className="rounded-lg bg-[color-mix(in_srgb,var(--accent)_22%,var(--surface))]"
            />
          </motion.div>

          {/* Vertical bar thumb */}
          <motion.div
            style={{
              position: 'absolute',
              top: '50%',
              translateY: '-50%',
              left: 0,
              x: thumbX,
              width: 3.5,
              height: thumbHeight,
              borderRadius: 999,
              scaleX: thumbScaleX,
              scaleY: thumbScaleY,
              transformOrigin: 'center center',
              pointerEvents: 'none',
              opacity: thumbOpacity,
            }}
            className="bg-[var(--accent)] shadow-xs"
          />
        </div>
      </motion.div>
    </div>
  )
}
