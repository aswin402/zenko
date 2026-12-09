'use client'

import React, { useEffect, useId, useRef, useState } from 'react'
import {
  animate,
  motion,
  useMotionTemplate,
  useMotionValue,
  useMotionValueEvent,
  useReducedMotion,
  useTransform,
  type MotionStyle,
} from 'motion/react'
import { cn } from '@/lib/utils'

/**
 * ScrubField (adapted verbatim from `@react-bits/ScrubField-TS-TW`).
 * Number chip you drag horizontally to scrub with rubber-band limits, Shift coarse /
 * Alt fine precision modifiers, floating delta badge, and click-to-type input.
 */

export type ScrubFieldSize = 'sm' | 'md' | 'lg'

export interface ScrubFieldProps {
  label?: string
  suffix?: string
  value?: number
  defaultValue?: number
  min?: number
  max?: number
  step?: number
  size?: ScrubFieldSize
  sensitivity?: number
  rubberReach?: number
  returnDuration?: number
  coarseMultiplier?: number
  fineMultiplier?: number
  showDelta?: boolean
  showDirty?: boolean
  showFill?: boolean
  disabled?: boolean
  onChange?: (value: number) => void
  onCommit?: (value: number) => void
  className?: string
}

interface DragState {
  id: number
  x: number
  raw: number
  mult: number
  moved: boolean
  before: number
  slack: number
  left: number
}

type Modifiers = { shiftKey: boolean; altKey: boolean }

const SPRING_UI = { type: 'spring' as const, duration: 0.3, bounce: 0 }
const LEAN = 4
const SIZES: Record<ScrubFieldSize, { height: number; font: number; radius: number; width: number }> = {
  sm: { height: 26, font: 11.5, radius: 7, width: 98 },
  md: { height: 30, font: 12, radius: 8, width: 112 },
  lg: { height: 36, font: 13.5, radius: 9, width: 132 },
}

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))
const decimalsOf = (n: number) => {
  const s = String(n)
  const i = s.indexOf('.')
  return i < 0 ? 0 : s.length - i - 1
}

export function ScrubField({
  label = 'Value',
  suffix = 'px',
  value: valueProp,
  defaultValue = 0,
  min = 0,
  max = 100,
  step = 1,
  size = 'sm',
  sensitivity = 2,
  rubberReach = 8,
  returnDuration = 300,
  coarseMultiplier = 5,
  fineMultiplier = 0.5,
  showDelta = true,
  showDirty = false,
  showFill = true,
  disabled = false,
  onChange,
  onCommit,
  className = '',
}: ScrubFieldProps) {
  const id = useId()
  const reduce = useReducedMotion()
  const controlled = valueProp !== undefined
  const [value, setValue] = useState<number>(controlled ? (valueProp as number) : defaultValue)
  const [dragging, setDragging] = useState(false)
  const [draft, setDraft] = useState<string | null>(null)
  const display = useMotionValue(value)
  const chipRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const ghostRef = useRef<HTMLSpanElement>(null)
  const drag = useRef<DragState | null>(null)
  const valueRef = useRef(value)
  const typingRef = useRef(false)
  const movedRef = useRef(false)
  const endRef = useRef<(cancel?: boolean) => void>(() => {})
  const escRef = useRef<((e: KeyboardEvent) => void) | null>(null)
  const mounted = useRef(false)

  const baseDecimals = decimalsOf(step)
  const fineDecimals = Math.min(4, baseDecimals + decimalsOf(fineMultiplier))
  const preset = SIZES[size] || SIZES.sm

  const fmt = (v: number) => {
    const scaled = v * 10 ** baseDecimals
    return v.toFixed(Math.abs(scaled - Math.round(scaled)) < 1e-6 ? baseDecimals : fineDecimals)
  }
  const signed = (d: number) => (d < 0 ? '−' : '+') + fmt(Math.abs(d))

  const reach = (rubberReach / 100) * Math.max(max - min, Number.EPSILON)
  const bend = (raw: number) =>
    reach ? Math.sign(raw) * reach * Math.log1p(Math.abs(raw) / reach) : 0
  const unbend = (over: number) =>
    reach ? Math.sign(over) * reach * Math.expm1(Math.abs(over) / reach) : 0
  const toShown = (raw: number) => {
    const c = clamp(raw, min, max)
    return c + bend(raw - c)
  }
  const toRaw = (shown: number) => {
    const c = clamp(shown, min, max)
    return c + unbend(shown - c)
  }
  const multiplierOf = (e: Modifiers) =>
    e.shiftKey ? coarseMultiplier : e.altKey ? fineMultiplier : 1

  const commit = (next: number) => {
    const rounded = clamp(Number(next.toFixed(fineDecimals)), min, max)
    if (rounded === valueRef.current) return
    valueRef.current = rounded
    setValue(rounded)
    onChange?.(rounded)
  }

  useMotionValueEvent(display, 'change', (d) => {
    if (!typingRef.current && inputRef.current) inputRef.current.value = fmt(d)
    if (chipRef.current) chipRef.current.dataset.over = d < min || d > max ? 'true' : 'false'
  })

  const lean = useTransform(display, (d) =>
    reduce || !reach ? 0 : clamp((d - clamp(d, min, max)) / reach, -1, 1) * LEAN,
  )
  const chipTransform = useMotionTemplate`translateX(${lean}px)`
  const fill = useTransform(display, (d) => (clamp(d, min, max) - min) / Math.max(max - min, Number.EPSILON))
  const fillTransform = useMotionTemplate`scaleX(${fill})`

  const adopt = (next: number) => {
    valueRef.current = next
    setValue(next)
    display.jump(next)
    if (!typingRef.current && inputRef.current) inputRef.current.value = fmt(next)
  }

  useEffect(() => {
    if (controlled && !drag.current && valueProp !== valueRef.current) {
      adopt(clamp(valueProp as number, min, max))
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [valueProp, min, max])

  useEffect(() => {
    if (!mounted.current) {
      mounted.current = true
      return
    }
    if (!controlled && !drag.current) adopt(clamp(defaultValue, min, max))
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [defaultValue])

  useEffect(() => {
    if (!typingRef.current && inputRef.current) inputRef.current.value = fmt(valueRef.current)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [baseDecimals, fineDecimals])

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled || drag.current || e.button !== 0 || typingRef.current) return
    if (e.pointerType !== 'touch') e.preventDefault()
    display.stop()
    movedRef.current = false
    drag.current = {
      id: e.pointerId,
      x: e.clientX,
      raw: toRaw(display.get()),
      mult: multiplierOf(e),
      moved: false,
      before: valueRef.current,
      slack: e.pointerType === 'touch' ? 8 : 3,
      left: chipRef.current ? chipRef.current.getBoundingClientRect().left : 0,
    }
    try {
      e.currentTarget.setPointerCapture(e.pointerId)
    } catch {
      // Ignore synthetic pointer capture error
    }
    escRef.current = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape') endRef.current(true)
    }
    window.addEventListener('keydown', escRef.current)
  }

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const g = drag.current
    if (!g || e.pointerId !== g.id) return
    if (!g.moved) {
      if (Math.abs(e.clientX - g.x) < g.slack) return
      g.moved = true
      movedRef.current = true
      g.x = e.clientX
      setDragging(true)
      document.documentElement.style.cursor = 'ew-resize'
    }
    const m = multiplierOf(e)
    if (m !== g.mult) {
      g.mult = m
      g.raw = toRaw(display.get())
      g.x = e.clientX
    }
    const raw = g.raw + Math.round((e.clientX - g.x) / sensitivity) * step * m
    const shown = toShown(raw)
    display.set(shown)
    commit(clamp(raw, min, max))
    if (ghostRef.current) {
      ghostRef.current.style.translate = `calc(${e.clientX - g.left}px - 50%) -100%`
      ghostRef.current.textContent = signed(shown - g.before)
    }
  }

  const end = (cancel = false) => {
    const g = drag.current
    if (!g) return
    drag.current = null
    setDragging(false)
    document.documentElement.style.cursor = ''
    if (escRef.current) {
      window.removeEventListener('keydown', escRef.current)
      escRef.current = null
    }
    if (cancel) {
      commit(g.before)
      display.jump(g.before)
      return
    }
    if (!g.moved) {
      inputRef.current?.focus()
      return
    }
    const bound = clamp(display.get(), min, max)
    if (display.get() !== bound) {
      if (reduce) display.jump(bound)
      else animate(display, bound, { ...SPRING_UI, duration: returnDuration / 1000 })
    }
    if (g.moved && valueRef.current !== g.before) onCommit?.(valueRef.current)
  }
  endRef.current = end

  const leaveTyping = () => {
    typingRef.current = false
    setDraft(null)
    if (inputRef.current) inputRef.current.value = fmt(valueRef.current)
  }

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    const typedNumber = draft !== null && draft.trim() !== '' ? Number(draft) : NaN
    const from = Number.isNaN(typedNumber) ? valueRef.current : typedNumber
    const deltas: Record<string, number> = {
      ArrowUp: step * multiplierOf(e),
      ArrowDown: -step * multiplierOf(e),
      PageUp: step * coarseMultiplier,
      PageDown: -step * coarseMultiplier,
    }
    const delta = deltas[e.key]
    if (delta !== undefined || e.key === 'Home' || e.key === 'End') {
      e.preventDefault()
      leaveTyping()
      commit(delta !== undefined ? from + delta : e.key === 'Home' ? min : max)
      display.jump(valueRef.current)
      if (inputRef.current) inputRef.current.value = fmt(valueRef.current)
      onCommit?.(valueRef.current)
    } else if (e.key === 'Enter') {
      e.preventDefault()
      e.currentTarget.blur()
    } else if (e.key === 'Escape') {
      e.preventDefault()
      leaveTyping()
      e.currentTarget.blur()
    }
  }

  const handleFocus = (e: React.FocusEvent<HTMLInputElement>) => {
    typingRef.current = true
    setDraft(e.target.value)
    e.target.select()
  }

  const handleBlur = () => {
    let cleaned = ''
    if (draft !== null) {
      for (let i = 0; i < draft.length; i++) {
        const ch = draft[i]
        if ((ch >= '0' && ch <= '9') || ch === '.' || ch === '-') cleaned += ch
      }
    }
    const n = cleaned ? parseFloat(cleaned) : NaN
    if (!Number.isNaN(n)) {
      commit(n)
      onCommit?.(valueRef.current)
    }
    leaveTyping()
    display.jump(valueRef.current)
  }

  useEffect(
    () => () => {
      document.documentElement.style.cursor = ''
      if (escRef.current) window.removeEventListener('keydown', escRef.current)
    },
    [],
  )

  const dirty = showDirty && value !== defaultValue

  return (
    <motion.div
      ref={chipRef}
      data-slot="scrub-field"
      className={cn(
        'group relative inline-flex shrink-0 items-center gap-1 border border-[var(--border)] bg-[var(--bg)] pl-1.5 pr-2 leading-none text-[var(--fg)] select-none isolate cursor-ew-resize touch-pan-y transition-[background-color,border-color] duration-150 hover:border-[var(--border-strong)] data-[typing=true]:cursor-text data-[typing=true]:border-[var(--accent)] data-[disabled=true]:cursor-default data-[disabled=true]:opacity-50',
        dirty && 'border-[color-mix(in_srgb,var(--accent)_55%,var(--border))]',
        className,
      )}
      data-dirty={dirty ? 'true' : 'false'}
      data-dragging={dragging ? 'true' : 'false'}
      data-typing={draft !== null ? 'true' : 'false'}
      data-disabled={disabled ? 'true' : 'false'}
      aria-disabled={disabled || undefined}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={() => end()}
      onPointerCancel={() => end(true)}
      onLostPointerCapture={() => end()}
      style={
        {
          height: `${preset.height}px`,
          width: `${preset.width}px`,
          fontSize: `${preset.font}px`,
          borderRadius: `${preset.radius}px`,
          transform: chipTransform,
        } as MotionStyle
      }
    >
      {showFill ? (
        <span
          className="pointer-events-none absolute inset-0 -z-10 overflow-hidden rounded-[inherit]"
          aria-hidden="true"
        >
          <motion.span
            className="absolute inset-0 origin-left bg-[color-mix(in_srgb,var(--accent)_16%,transparent)]"
            style={{ transform: fillTransform }}
          />
        </span>
      ) : null}
      {label ? (
        <label
          htmlFor={id}
          className="inline-flex h-full cursor-[inherit] items-center whitespace-nowrap pr-1 text-[11px] font-medium text-[var(--muted)] transition-colors group-hover:text-[var(--fg)]/85 group-data-[dragging=true]:text-[var(--fg)]"
          onClick={(e) => {
            if (movedRef.current) e.preventDefault()
          }}
        >
          {label}
        </label>
      ) : null}
      <input
        ref={inputRef}
        id={id}
        className="m-0 w-full min-w-0 flex-1 cursor-[inherit] border-0 bg-transparent p-0 text-right font-mono font-medium tabular-nums text-[var(--fg)] outline-0 group-data-[typing=true]:cursor-text"
        type="text"
        inputMode="decimal"
        role="spinbutton"
        aria-valuenow={value}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuetext={`${fmt(value)}${suffix ? ` ${suffix}` : ''}`}
        defaultValue={fmt(value)}
        disabled={disabled}
        onFocus={handleFocus}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={handleKeyDown}
        onBlur={handleBlur}
      />
      {suffix ? (
        <span className="font-mono text-[10.5px] font-medium text-[var(--muted)]" aria-hidden="true">
          {suffix}
        </span>
      ) : null}
      {showDelta ? (
        <span
          ref={ghostRef}
          className="pointer-events-none absolute -top-1.5 left-0 origin-bottom whitespace-nowrap rounded-full bg-[var(--accent)] px-1.5 py-0.5 font-mono text-[10.5px] leading-[1.3] font-semibold tabular-nums text-[var(--primary-fg)] opacity-0 transition-opacity duration-150 group-data-[dragging=true]:opacity-100"
          aria-hidden="true"
        />
      ) : null}
    </motion.div>
  )
}

export default ScrubField
