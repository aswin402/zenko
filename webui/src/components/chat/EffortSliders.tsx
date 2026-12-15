'use client'

import React, { memo, useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import { Flame, Info } from 'lucide-react'
import { motion, useReducedMotion } from 'motion/react'
import type { ReasoningEffort, ThinkingLevelDescriptor } from '@/lib/types'
import { cn } from '@/lib/utils'
import { MagneticSlider } from '@/components/sliders/MagneticSlider'

/**
 * Effort Sliders for Zenko's Model Thinking / Reasoning Effort controls:
 * 1. `MagneticTickEffortSlider` (Precision calibrated tick ruler + magnetic needle thumb)
 * 2. `ThermalFlameEffortSlider` (Dynamic thermal pill capsule slate -> amber -> flame on Max)
 * 3. `TransitionsMagneticEffortSlider` (Transitions.dev magnetic-slider stop track)
 *
 * All three use pointer-capture 1:1 tracking with magnetic spring snapping on release,
 * full keyboard arrow support, reduced-motion safety, and strict 60/30/10 theme tokens.
 */

export interface EffortSliderProps {
  levels: readonly ThinkingLevelDescriptor[]
  value: ReasoningEffort | null
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void
  compact?: boolean
  innerClassName?: string
}

const SNAP_SPRING = { type: 'spring' as const, stiffness: 460, damping: 32, mass: 0.8 }
const MINOR_TICKS_PER_SEGMENT = 5

function splitEffortLevels(levels: readonly ThinkingLevelDescriptor[]) {
  const autoLevel = levels.find((l) => l.effort === null || l.id === 'auto') ?? null
  const stops = levels.filter((l) => l.effort !== null && l.id !== 'auto')
  return { autoLevel, stops: stops.length > 0 ? stops : levels }
}

function EffortHeader({
  current,
  isAuto,
  autoLevel,
  onToggleAuto,
}: {
  current: ThinkingLevelDescriptor
  isAuto: boolean
  autoLevel: ThinkingLevelDescriptor | null
  onToggleAuto?: () => void
}) {
  const [showTip, setShowTip] = useState(false)
  const tipId = useId()

  return (
    <div className="flex items-center justify-between gap-2">
      <div className="relative inline-flex items-center gap-1.5">
        <span className="text-[13px] font-medium tracking-tight text-[var(--fg)]">Effort</span>
        <button
          type="button"
          aria-label="Reasoning effort information"
          aria-describedby={showTip ? tipId : undefined}
          onMouseEnter={() => setShowTip(true)}
          onMouseLeave={() => setShowTip(false)}
          onFocus={() => setShowTip(true)}
          onBlur={() => setShowTip(false)}
          onClick={(e) => {
            e.stopPropagation()
            setShowTip((v) => !v)
          }}
          className="inline-flex size-4 cursor-pointer items-center justify-center rounded-full text-[var(--muted)] transition-colors hover:text-[var(--fg)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50"
        >
          <Info className="size-3.5" />
        </button>
        {showTip ? (
          <div
            id={tipId}
            role="tooltip"
            className="pointer-events-none absolute bottom-full left-0 z-40 mb-1.5 w-56 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-2.5 py-2 text-[11px] leading-snug text-[var(--fg)] shadow-xl"
          >
            <div className="font-medium text-[var(--fg)]">{current.label}</div>
            <div className="mt-0.5 text-[var(--muted)]">{current.description || current.tagline}</div>
          </div>
        ) : null}
      </div>

      {autoLevel && onToggleAuto ? (
        <button
          type="button"
          onMouseDown={(e) => e.preventDefault()}
          onClick={onToggleAuto}
          className={cn(
            'cursor-pointer rounded-full border px-2 py-0.5 font-mono text-[10px] transition-colors',
            isAuto
              ? 'border-[var(--accent)]/55 bg-[color-mix(in_srgb,var(--accent)_14%,var(--card))] font-medium text-[var(--accent)]'
              : 'border-[var(--border)]/70 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
          )}
          title="Let Zenko automatically adapt reasoning effort per turn"
        >
          Auto
        </button>
      ) : null}
    </div>
  )
}

/**
 * Image 1 — Calibrated Precision Tick Ruler with Magnetic Needle Thumb.
 * Major ticks align with Fast / Balanced / Deep / Max, separated by 5 fine minor ticks,
 * with pointer-driven 1:1 tracking and magnetic spring snap on release.
 */
export const MagneticTickEffortSlider = memo(function MagneticTickEffortSlider({
  levels,
  value,
  onChange,
  compact = false,
  innerClassName,
}: EffortSliderProps) {
  const reduce = useReducedMotion() ?? false
  const { autoLevel, stops } = useMemo(() => splitEffortLevels(levels), [levels])
  const last = Math.max(1, stops.length - 1)
  const isAuto = value === null && autoLevel !== null
  const recommendedIdx = useMemo(() => {
    const idx = stops.findIndex((s) => s.id === 'high' || s.effort === 'high')
    return idx >= 0 ? idx : Math.min(2, last)
  }, [stops, last])

  const selectedIdx = useMemo(() => {
    if (isAuto) return recommendedIdx
    const idx = stops.findIndex((s) => s.effort === value || s.id === value)
    return idx >= 0 ? idx : 0
  }, [isAuto, recommendedIdx, stops, value])

  const trackRef = useRef<HTMLDivElement>(null)
  const draggingRef = useRef(false)
  const [ratio, setRatio] = useState(selectedIdx / last)
  const [grabbed, setGrabbed] = useState(false)

  useEffect(() => {
    if (!draggingRef.current) {
      setRatio(selectedIdx / last)
    }
  }, [selectedIdx, last])

  const ratioFromPointer = useCallback((clientX: number) => {
    const el = trackRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    const pad = 10
    const usable = Math.max(1, rect.width - pad * 2)
    return Math.max(0, Math.min(1, (clientX - rect.left - pad) / usable))
  }, [])

  const commitIndex = useCallback(
    (idx: number) => {
      const clamped = Math.max(0, Math.min(last, idx))
      setRatio(clamped / last)
      const target = stops[clamped]
      if (target) {
        void onChange?.(target.effort)
      }
    },
    [last, stops, onChange],
  )

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = trackRef.current
    if (!el) return
    draggingRef.current = true
    setGrabbed(true)
    try {
      el.setPointerCapture(e.pointerId)
    } catch {
      // Synthetic pointer events in tests
    }
    const nextRatio = ratioFromPointer(e.clientX)
    setRatio(nextRatio)
    const nearest = Math.round(nextRatio * last)
    const target = stops[nearest]
    if (target && target.effort !== value) {
      void onChange?.(target.effort)
    }
  }

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    const nextRatio = ratioFromPointer(e.clientX)
    setRatio(nextRatio)
    const nearest = Math.round(nextRatio * last)
    const target = stops[nearest]
    if (target && target.effort !== value) {
      void onChange?.(target.effort)
    }
  }

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    draggingRef.current = false
    setGrabbed(false)
    const nearest = Math.round(ratioFromPointer(e.clientX) * last)
    commitIndex(nearest)
  }

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const delta =
      e.key === 'ArrowRight' || e.key === 'ArrowUp'
        ? 1
        : e.key === 'ArrowLeft' || e.key === 'ArrowDown'
          ? -1
          : 0
    if (!delta) return
    e.preventDefault()
    commitIndex(selectedIdx + delta)
  }

  const totalTicks = last * (MINOR_TICKS_PER_SEGMENT + 1) + 1
  const current = isAuto && autoLevel ? autoLevel : stops[selectedIdx] ?? stops[0]
  const liveIdx = Math.round(ratio * last)

  return (
    <div
      data-slot="effort-magnetic-tick"
      className={cn(
        'flex w-full min-w-0 flex-col gap-2.5 select-none',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
      )}
    >
      <div className={cn('flex flex-col gap-2.5 rounded-xl px-1 py-1', innerClassName)}>
        <EffortHeader
          current={current}
          isAuto={isAuto}
          autoLevel={autoLevel}
          onToggleAuto={
            autoLevel
              ? () => void onChange?.(isAuto ? (stops[recommendedIdx]?.effort ?? 'high') : null)
              : undefined
          }
        />

        {/* Calibrated Precision Tick Ruler */}
        <div
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label="Reasoning effort"
          aria-valuemin={1}
          aria-valuemax={stops.length}
          aria-valuenow={liveIdx + 1}
          aria-valuetext={current?.label || ''}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onKeyDown={handleKeyDown}
          className="relative flex h-9 w-full cursor-pointer touch-none items-center px-[10px] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/50 rounded-lg"
        >
          <div className="relative flex w-full items-center justify-between">
            {Array.from({ length: totalTicks }, (_, tickIdx) => {
              const isMajor = tickIdx % (MINOR_TICKS_PER_SEGMENT + 1) === 0
              const tickRatio = tickIdx / Math.max(1, totalTicks - 1)
              const dist = Math.abs(tickRatio - ratio)
              const proximity = Math.max(0, 1 - dist * 5.2)
              return (
                <span
                  key={tickIdx}
                  aria-hidden="true"
                  className="pointer-events-none block w-[1.5px] rounded-full transition-[height,background-color,opacity] duration-150"
                  style={{
                    height: isMajor ? 16 + proximity * 3 : 8 + proximity * 4,
                    backgroundColor:
                      proximity > 0.55
                        ? 'var(--accent)'
                        : isMajor
                          ? 'color-mix(in srgb, var(--muted) 72%, var(--fg))'
                          : 'color-mix(in srgb, var(--muted) 42%, transparent)',
                    opacity: isMajor ? 0.92 : 0.7 + proximity * 0.3,
                  }}
                />
              )
            })}
          </div>

          {/* Magnetic Translucent Capsule Needle Thumb */}
          <motion.span
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 flex h-7 w-4 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-[var(--border-strong)]/80 bg-[color-mix(in_srgb,var(--card)_82%,transparent)] shadow-[0_2px_10px_rgba(0,0,0,0.35)] backdrop-blur-sm"
            style={{
              left: `calc(10px + (100% - 20px) * ${ratio.toFixed(4)})`,
            }}
            animate={{
              scale: grabbed && !reduce ? 1.1 : 1,
              borderColor: grabbed ? 'var(--accent)' : undefined,
            }}
            transition={reduce ? { duration: 0 } : SNAP_SPRING}
          >
            <span
              className="block h-3.5 w-[2px] rounded-full"
              style={{
                backgroundColor: 'var(--accent)',
                boxShadow: '0 0 8px color-mix(in srgb, var(--accent) 75%, transparent)',
              }}
            />
          </motion.span>
        </div>

        {/* Bottom Stop Labels */}
        <div className="flex items-center justify-between gap-1 px-0.5 text-[12px]">
          {stops.map((lvl, idx) => {
            const active = !isAuto && idx === liveIdx
            const isDefaultDot = idx === recommendedIdx
            return (
              <button
                key={lvl.id}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => commitIndex(idx)}
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1.5 transition-colors',
                  idx === 0 && 'justify-start',
                  idx === last && 'justify-end',
                  active
                    ? 'font-medium text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                <span>{lvl.short_label || lvl.label}</span>
                {isDefaultDot ? (
                  <span
                    aria-hidden="true"
                    className="inline-block size-1.5 rounded-full"
                    style={{ backgroundColor: 'var(--accent)' }}
                  />
                ) : null}
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
})

/**
 * Image 2 — Thermal Flame Effort Capsule with Magnetic Detent Physics.
 * Full pill track sweeps dynamically from cool slate -> warm gold -> amber -> blazing vermilion
 * with inner detent dots and an animated rising ember/flame cap when Max effort is active.
 */
export const ThermalFlameEffortSlider = memo(function ThermalFlameEffortSlider({
  levels,
  value,
  onChange,
  compact = false,
  innerClassName,
}: EffortSliderProps) {
  const reduce = useReducedMotion() ?? false
  const { autoLevel, stops } = useMemo(() => splitEffortLevels(levels), [levels])
  const last = Math.max(1, stops.length - 1)
  const isAuto = value === null && autoLevel !== null
  const recommendedIdx = useMemo(() => {
    const idx = stops.findIndex((s) => s.id === 'high' || s.effort === 'high')
    return idx >= 0 ? idx : Math.min(2, last)
  }, [stops, last])

  const selectedIdx = useMemo(() => {
    if (isAuto) return recommendedIdx
    const idx = stops.findIndex((s) => s.effort === value || s.id === value)
    return idx >= 0 ? idx : 0
  }, [isAuto, recommendedIdx, stops, value])

  const trackRef = useRef<HTMLDivElement>(null)
  const draggingRef = useRef(false)
  const [ratio, setRatio] = useState(selectedIdx / last)
  const [grabbed, setGrabbed] = useState(false)

  useEffect(() => {
    if (!draggingRef.current) {
      setRatio(selectedIdx / last)
    }
  }, [selectedIdx, last])

  const ratioFromPointer = useCallback((clientX: number) => {
    const el = trackRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    const pad = 18
    const usable = Math.max(1, rect.width - pad * 2)
    return Math.max(0, Math.min(1, (clientX - rect.left - pad) / usable))
  }, [])

  const commitIndex = useCallback(
    (idx: number) => {
      const clamped = Math.max(0, Math.min(last, idx))
      setRatio(clamped / last)
      const target = stops[clamped]
      if (target) {
        void onChange?.(target.effort)
      }
    },
    [last, stops, onChange],
  )

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const el = trackRef.current
    if (!el) return
    draggingRef.current = true
    setGrabbed(true)
    try {
      el.setPointerCapture(e.pointerId)
    } catch {
      // Synthetic event fallback
    }
    const nextRatio = ratioFromPointer(e.clientX)
    setRatio(nextRatio)
    const nearest = Math.round(nextRatio * last)
    const target = stops[nearest]
    if (target && target.effort !== value) {
      void onChange?.(target.effort)
    }
  }

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    const nextRatio = ratioFromPointer(e.clientX)
    setRatio(nextRatio)
    const nearest = Math.round(nextRatio * last)
    const target = stops[nearest]
    if (target && target.effort !== value) {
      void onChange?.(target.effort)
    }
  }

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return
    draggingRef.current = false
    setGrabbed(false)
    const nearest = Math.round(ratioFromPointer(e.clientX) * last)
    commitIndex(nearest)
  }

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const delta =
      e.key === 'ArrowRight' || e.key === 'ArrowUp'
        ? 1
        : e.key === 'ArrowLeft' || e.key === 'ArrowDown'
          ? -1
          : 0
    if (!delta) return
    e.preventDefault()
    commitIndex(selectedIdx + delta)
  }

  const liveIdx = Math.round(ratio * last)
  const isMax = liveIdx === last
  const current = isAuto && autoLevel ? autoLevel : stops[selectedIdx] ?? stops[0]

  // Fill width spans from left edge across the active thumb center so gradient heats up smoothly
  const fillPct = Math.max(12, Math.min(100, 8 + ratio * 92))
  const thermalGradient =
    'linear-gradient(90deg, color-mix(in srgb, var(--muted) 72%, var(--surface)) 0%, var(--warning) 36%, var(--accent) 68%, var(--destructive) 100%)'

  return (
    <div
      data-slot="effort-thermal-flame"
      className={cn(
        'flex w-full min-w-0 flex-col gap-2.5 select-none',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
      )}
    >
      <div className={cn('relative flex flex-col gap-2.5 rounded-xl px-1 py-1', innerClassName)}>
        <EffortHeader
          current={current}
          isAuto={isAuto}
          autoLevel={autoLevel}
          onToggleAuto={
            autoLevel
              ? () => void onChange?.(isAuto ? (stops[recommendedIdx]?.effort ?? 'high') : null)
              : undefined
          }
        />

        {/* Thermal Capsule Track + Animated Flame Bloom on Max */}
        <div className="relative pt-1">
          {isMax ? (
            <motion.div
              aria-hidden="true"
              className="pointer-events-none absolute -top-5 -right-1 h-14 w-16 rounded-full blur-md"
              style={{
                background:
                  'radial-gradient(ellipse at 55% 75%, color-mix(in srgb, var(--warning) 82%, transparent) 0%, color-mix(in srgb, var(--accent) 56%, transparent) 42%, color-mix(in srgb, var(--destructive) 18%, transparent) 72%, transparent 100%)',
              }}
              animate={
                reduce
                  ? undefined
                  : {
                      scaleY: [0.92, 1.14, 0.98, 1.1, 0.92],
                      scaleX: [1, 0.94, 1.05, 0.97, 1],
                      opacity: [0.78, 1, 0.86, 0.96, 0.78],
                    }
              }
              transition={{ duration: 1.8, repeat: Number.POSITIVE_INFINITY, ease: 'easeInOut' }}
            />
          ) : null}

          <div
            ref={trackRef}
            role="slider"
            tabIndex={0}
            aria-label="Reasoning effort thermal slider"
            aria-valuemin={1}
            aria-valuemax={stops.length}
            aria-valuenow={liveIdx + 1}
            aria-valuetext={current?.label || ''}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onPointerCancel={handlePointerUp}
            onKeyDown={handleKeyDown}
            className="relative flex h-10 w-full cursor-pointer touch-none items-center overflow-hidden rounded-full border border-[var(--border)]/80 bg-[var(--card)] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/60"
            style={{
              boxShadow: isMax
                ? '0 0 22px -2px color-mix(in srgb, var(--accent) 45%, transparent), inset 0 1px 0 color-mix(in srgb, var(--fg) 12%, transparent)'
                : 'inset 0 1px 0 color-mix(in srgb, var(--fg) 6%, transparent)',
            }}
          >
            {/* Dynamic Thermal Fill */}
            <motion.span
              aria-hidden="true"
              className="pointer-events-none absolute inset-y-0 left-0 rounded-full"
              style={{
                backgroundImage: thermalGradient,
                backgroundSize: '100% 100%',
              }}
              animate={{
                width: `${fillPct}%`,
              }}
              transition={grabbed || reduce ? { duration: 0 } : SNAP_SPRING}
            />

            {/* Detent Dots & Flame Cap */}
            <div className="relative z-10 flex w-full items-center justify-between px-4">
              {stops.map((lvl, idx) => {
                const isLastStop = idx === last
                const passed = idx <= liveIdx
                if (isLastStop) {
                  return (
                    <motion.span
                      key={lvl.id}
                      aria-hidden="true"
                      className="inline-flex size-6 items-center justify-center"
                      animate={
                        isMax && !reduce
                          ? { scale: [1, 1.12, 1], y: [0, -1, 0] }
                          : { scale: isMax ? 1.05 : 0.9, y: 0 }
                      }
                      transition={
                        isMax && !reduce
                          ? { duration: 1.4, repeat: Number.POSITIVE_INFINITY, ease: 'easeInOut' }
                          : { duration: 0.16 }
                      }
                    >
                      <Flame
                        className={cn(
                          'size-5 transition-all duration-200',
                          isMax
                            ? 'fill-[var(--primary-fg)] text-[var(--primary-fg)] drop-shadow-[0_0_8px_color-mix(in_srgb,var(--primary-fg)_80%,transparent)]'
                            : 'text-[var(--muted)]/60',
                        )}
                      />
                    </motion.span>
                  )
                }
                return (
                  <span
                    key={lvl.id}
                    aria-hidden="true"
                    className="size-1.5 rounded-full transition-transform duration-150"
                    style={{
                      backgroundColor: passed
                        ? 'rgba(18, 18, 22, 0.62)'
                        : 'color-mix(in srgb, var(--muted) 55%, transparent)',
                      transform: idx === liveIdx ? 'scale(1.35)' : 'scale(1)',
                    }}
                  />
                )
              })}
            </div>
          </div>
        </div>

        {/* Bottom Labels */}
        <div className="flex items-center justify-between gap-1 px-0.5 text-[12px]">
          {stops.map((lvl, idx) => {
            const active = !isAuto && idx === liveIdx
            const isDefaultDot = idx === recommendedIdx
            const isLastStop = idx === last
            return (
              <button
                key={lvl.id}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => commitIndex(idx)}
                className={cn(
                  'inline-flex cursor-pointer items-center gap-1 transition-colors',
                  active
                    ? 'font-medium text-[var(--fg)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {isLastStop ? (
                  <Flame
                    className={cn(
                      'size-3.5 transition-colors',
                      isMax ? 'fill-[var(--accent)] text-[var(--accent)]' : 'text-[var(--muted)]/75',
                    )}
                  />
                ) : null}
                <span>{lvl.short_label || lvl.label}</span>
                {isDefaultDot ? (
                  <span
                    aria-hidden="true"
                    className="inline-block size-1.5 rounded-full bg-[var(--muted)]/80"
                  />
                ) : null}
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
})

/**
 * Transitions.dev Magnetic Slider wired cleanly for Reasoning Effort selection.
 */
export const TransitionsMagneticEffortSlider = memo(function TransitionsMagneticEffortSlider({
  levels,
  value,
  onChange,
  compact = false,
  innerClassName,
}: EffortSliderProps) {
  const activeId = value ?? 'auto'
  const current = levels.find((l) => l.id === activeId) ?? levels[0]

  return (
    <div
      data-slot="effort-transitions-magnetic"
      className={cn(
        'flex w-full min-w-0 flex-col gap-2 select-none',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
      )}
    >
      <div className={cn('flex flex-col gap-2 rounded-xl px-1 py-1', innerClassName)}>
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12.5px] font-medium text-[var(--fg)]">Effort</span>
          <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
            <span className="text-[var(--accent)]">{current.label}</span>
            {!compact && current.tagline ? <span className="opacity-75"> · {current.tagline}</span> : null}
          </span>
        </div>
        <MagneticSlider
          ariaLabel="Reasoning effort magnetic slider"
          stops={levels.map((l) => ({ value: l.id, label: l.short_label || l.label }))}
          value={activeId}
          onChange={(nextId) => {
            const found = levels.find((l) => l.id === nextId)
            void onChange?.(found ? found.effort : null)
          }}
        />
      </div>
    </div>
  )
})

/**
 * Breeze UI Dot Slider (`@breeze/dot-slider`) wired cleanly for Reasoning Effort selection:
 * 3-row × 36-column rounded-square LED dot-matrix capsule lit in Zenko's active theme accent
 * with subtle per-cell luminosity texture and clickable Auto/Fast/Balanced/Deep/Max stops below.
 */
const BREEZE_MATRIX_ROWS = 3
const BREEZE_MATRIX_COLS = 36

function breezeCellLuma(row: number, col: number): number {
  // Deterministic micro-shimmer variance (0.70..1.0) matching authentic @breeze/dot-slider LEDs
  const hash = (row * 17 + col * 31 + row * col * 7) % 11
  return 0.7 + (hash / 10) * 0.3
}

export const BreezeDotEffortSlider = memo(function BreezeDotEffortSlider({
  levels,
  value,
  onChange,
  compact = false,
  innerClassName,
}: EffortSliderProps) {
  const trackRef = useRef<HTMLDivElement>(null)
  const draggingRef = useRef(false)
  const stops = levels.length > 0 ? levels : []
  const last = Math.max(1, stops.length - 1)
  const activeId = value ?? 'auto'
  const selectedIdx = Math.max(
    0,
    stops.findIndex((l) => l.id === activeId),
  )
  const [liveIdx, setLiveIdx] = useState(selectedIdx)
  const [dragCol, setDragCol] = useState<number | null>(null)

  useEffect(() => {
    if (!draggingRef.current) {
      setLiveIdx(selectedIdx)
      setDragCol(null)
    }
  }, [selectedIdx])

  const ratioFromPointer = useCallback((clientX: number) => {
    const el = trackRef.current
    if (!el) return 0
    const rect = el.getBoundingClientRect()
    const pad = 12
    const usable = Math.max(1, rect.width - pad * 2)
    return Math.max(0, Math.min(1, (clientX - rect.left - pad) / usable))
  }, [])

  const commitIdx = useCallback(
    (idx: number) => {
      const clamped = Math.max(0, Math.min(last, idx))
      setLiveIdx(clamped)
      setDragCol(null)
      const target = stops[clamped]
      if (target) void onChange?.(target.effort)
    },
    [last, stops, onChange],
  )

  const current = stops[liveIdx] ?? stops[0]
  // Stop 0 (Auto) lights 20%, Fast 40%, Balanced 60%, Deep 80%, Max 100% — clean visual progression
  const stopLitCols = Math.max(
    4,
    Math.round(((liveIdx + 1) / Math.max(1, stops.length)) * BREEZE_MATRIX_COLS),
  )
  const litCols = dragCol !== null ? dragCol : stopLitCols

  return (
    <div
      data-slot="breeze-dot-slider"
      data-dot-matrix={`${BREEZE_MATRIX_ROWS}x${BREEZE_MATRIX_COLS}`}
      data-effort-value={activeId}
      className={cn(
        'flex w-full min-w-0 flex-col gap-2 select-none',
        compact ? 'pt-1.5' : 'mt-2 border-t border-[var(--border)] pt-2.5',
      )}
    >
      <div className={cn('flex flex-col gap-2 rounded-xl px-1 py-1', innerClassName)}>
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12.5px] font-medium text-[var(--fg)]">Effort</span>
          <span className="truncate font-mono text-[10.5px] text-[var(--muted)]">
            <span className="font-medium text-[var(--accent)]">{current?.label || 'Auto'}</span>
            {!compact && current?.tagline ? <span className="opacity-75"> · {current.tagline}</span> : null}
          </span>
        </div>

        {/* Breeze 3-row × 36-column LED dot-matrix slider capsule */}
        <div
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label="Reasoning effort dot matrix slider"
          aria-valuemin={1}
          aria-valuemax={stops.length}
          aria-valuenow={liveIdx + 1}
          aria-valuetext={current?.label || 'Auto'}
          onPointerDown={(e) => {
            draggingRef.current = true
            try {
              trackRef.current?.setPointerCapture(e.pointerId)
            } catch {
              // synthetic events
            }
            const r = ratioFromPointer(e.clientX)
            setDragCol(Math.max(2, Math.round(r * BREEZE_MATRIX_COLS)))
            const nearest = Math.round(r * last)
            setLiveIdx(nearest)
            const target = stops[nearest]
            if (target && target.effort !== value) void onChange?.(target.effort)
          }}
          onPointerMove={(e) => {
            if (!draggingRef.current) return
            const r = ratioFromPointer(e.clientX)
            setDragCol(Math.max(2, Math.round(r * BREEZE_MATRIX_COLS)))
            const nearest = Math.round(r * last)
            setLiveIdx(nearest)
            const target = stops[nearest]
            if (target && target.effort !== value) void onChange?.(target.effort)
          }}
          onPointerUp={(e) => {
            if (!draggingRef.current) return
            draggingRef.current = false
            const nearest = Math.round(ratioFromPointer(e.clientX) * last)
            commitIdx(nearest)
          }}
          onPointerCancel={() => {
            draggingRef.current = false
            setDragCol(null)
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowRight' || e.key === 'ArrowUp') {
              e.preventDefault()
              commitIdx(liveIdx + 1)
            } else if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') {
              e.preventDefault()
              commitIdx(liveIdx - 1)
            }
          }}
          className="relative flex w-full cursor-pointer touch-none items-center rounded-[14px] border border-[var(--border)]/80 bg-[color-mix(in_srgb,var(--surface)_92%,var(--bg))] px-3 py-2.5 shadow-[inset_0_1px_0_color-mix(in_srgb,var(--fg)_5%,transparent)] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]/45"
        >
          <div
            data-slot="breeze-dot-matrix-grid"
            className="grid w-full gap-[3px]"
            style={{
              gridTemplateColumns: `repeat(${BREEZE_MATRIX_COLS}, minmax(0, 1fr))`,
            }}
          >
            {Array.from({ length: BREEZE_MATRIX_ROWS * BREEZE_MATRIX_COLS }, (_, cellIdx) => {
              const row = Math.floor(cellIdx / BREEZE_MATRIX_COLS)
              const col = cellIdx % BREEZE_MATRIX_COLS
              const lit = col < litCols
              const isEdge = col === litCols - 1
              const luma = breezeCellLuma(row, col)
              return (
                <span
                  key={cellIdx}
                  aria-hidden="true"
                  data-lit={lit ? 'true' : 'false'}
                  className="aspect-square w-full rounded-[2px] transition-[background-color,opacity,box-shadow] duration-150"
                  style={{
                    backgroundColor: lit
                      ? isEdge
                        ? 'color-mix(in srgb, var(--fg) 18%, var(--accent))'
                        : 'var(--accent)'
                      : 'color-mix(in srgb, var(--fg) 11%, var(--card))',
                    opacity: lit ? luma : 0.72,
                    boxShadow: lit && isEdge
                      ? '0 0 6px color-mix(in srgb, var(--accent) 65%, transparent)'
                      : undefined,
                  }}
                />
              )
            })}
          </div>
        </div>

        {/* Bottom Stop Labels (Auto / Fast / Balanced / Deep / Max) */}
        <div
          data-slot="breeze-dot-slider-labels"
          className="flex items-center justify-between gap-1 px-0.5 text-[11px]"
        >
          {stops.map((lvl, idx) => {
            const active = idx === liveIdx
            return (
              <button
                key={lvl.id}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => commitIdx(idx)}
                className={cn(
                  'cursor-pointer font-mono text-[10.5px] transition-colors',
                  active
                    ? 'font-semibold text-[var(--accent)]'
                    : 'text-[var(--muted)] hover:text-[var(--fg)]',
                )}
              >
                {lvl.short_label || lvl.label}
              </button>
            )
          })}
        </div>
      </div>
    </div>
  )
})
