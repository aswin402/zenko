'use client'

import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type CSSProperties,
  type TextareaHTMLAttributes,
} from 'react'
import { motion, useMotionValue, useReducedMotion, useSpring } from 'motion/react'
import { cn } from '@/lib/utils'

export type ComposerCursorStyle =
  | 'native'
  | 'skiper106_smooth'
  | 'block_glide'
  | 'underline_glide'
  | 'beam_pulse'

export type ComposerCursorSpeed = 'snappy' | 'smooth' | 'elastic'

export type ComposerInputAnimation =
  | 'none'
  | 'skiper106_focus'
  | 'keystroke_bloom'
  | 'placeholder_slide'

export type ComposerAutocompleteStyle =
  | 'muted_ghost'
  | 'italic_whisper'
  | 'accent_tint'
  | 'shimmer_hint'
  | 'underline_draft'

export type ComposerAutocompleteHint = 'tab_pill' | 'arrow_pill' | 'source_pill' | 'hidden'

const GHOST_SOURCE_LABELS: Readonly<Record<string, string>> = {
  history: 'History',
  workspace_slot: 'Workspace',
  phrase_graph: 'Suggest',
  fast_ai: 'AI',
}

const CURSOR_SPRING_PRESETS: Readonly<
  Record<ComposerCursorSpeed, { stiffness: number; damping: number; mass: number }>
> = {
  snappy: { stiffness: 760, damping: 42, mass: 0.4 },
  smooth: { stiffness: 500, damping: 30, mass: 0.5 },
  elastic: { stiffness: 420, damping: 22, mass: 0.55 },
}

const REDUCED_SPRING = { stiffness: 10000, damping: 100, mass: 0.1 } as const

const MIRROR_STYLE_PROPS = [
  'boxSizing',
  'width',
  'fontStyle',
  'fontWeight',
  'fontSize',
  'lineHeight',
  'fontFamily',
  'letterSpacing',
  'textTransform',
  'wordSpacing',
  'paddingTop',
  'paddingRight',
  'paddingBottom',
  'paddingLeft',
  'borderTopWidth',
  'borderRightWidth',
  'borderBottomWidth',
  'borderLeftWidth',
  'whiteSpace',
  'wordBreak',
  'overflowWrap',
  'tabSize',
] as const

export interface SmoothCaretTextareaProps
  extends Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, 'value'> {
  value: string
  cursorStyle?: ComposerCursorStyle
  cursorSpeed?: ComposerCursorSpeed
  inputAnimation?: ComposerInputAnimation
  wrapperClassName?: string
  /** Inline ghost-text autocomplete suffix rendered seamlessly after the caret. */
  ghostText?: string
  ghostSource?: string
  ghostStyle?: ComposerAutocompleteStyle
  ghostOpacity?: number
  ghostHintBadge?: ComposerAutocompleteHint
  ghostBadgeChrome?: string
  /** Forces ghost overlay visibility even when unfocused (for Appearance Studio preview). */
  ghostPreviewForce?: boolean
  onAcceptGhostFull?: () => void
  onAcceptGhostWord?: () => void
  onDismissGhost?: () => void
}

/**
 * Multiline Skiper106-inspired physics-sprung smooth caret + keystroke animation engine
 * for Zenko's Prompt Composer & Appearance Studio live preview.
 *
 * Uses a hidden mirror `div` + marker `span` to measure exact `(x, y)` caret coordinates
 * across wrapped lines and vertical scrolling, driving `useMotionValue` + `useSpring`
 * with zero re-renders per keystroke and full `prefers-reduced-motion` safety.
 */
export const SmoothCaretTextarea = forwardRef<HTMLTextAreaElement, SmoothCaretTextareaProps>(
  function SmoothCaretTextarea(
    {
      value,
      cursorStyle = 'native',
      cursorSpeed = 'smooth',
      inputAnimation = 'none',
      className,
      wrapperClassName,
      ghostText = '',
      ghostSource = 'history',
      ghostStyle = 'muted_ghost',
      ghostOpacity = 48,
      ghostHintBadge = 'tab_pill',
      ghostBadgeChrome,
      ghostPreviewForce = false,
      onAcceptGhostFull,
      onAcceptGhostWord,
      onDismissGhost,
      onChange,
      onFocus,
      onBlur,
      onKeyDown,
      onKeyUp,
      onScroll,
      onClick,
      onSelect,
      placeholder,
      style,
      ...props
    },
    forwardedRef,
  ) {
    const innerRef = useRef<HTMLTextAreaElement>(null)
    const mirrorRef = useRef<HTMLDivElement>(null)
    const ghostOverlayRef = useRef<HTMLDivElement>(null)
    const prefersReducedMotion = useReducedMotion() === true

    useImperativeHandle(forwardedRef, () => innerRef.current as HTMLTextAreaElement)

    const [focused, setFocused] = useState(false)
    const [caretAtEnd, setCaretAtEnd] = useState(true)
    const [bloomTick, setBloomTick] = useState(0)
    const [caretHeight, setCaretHeight] = useState(18)

    const syncCaretEnd = useCallback((ta: HTMLTextAreaElement | null) => {
      if (!ta) return
      const s = ta.selectionStart ?? ta.value.length
      const e = ta.selectionEnd ?? ta.value.length
      setCaretAtEnd(s === e && e === ta.value.length)
      if (ghostOverlayRef.current) {
        ghostOverlayRef.current.scrollTop = ta.scrollTop
        ghostOverlayRef.current.scrollLeft = ta.scrollLeft
      }
    }, [])

    const caretX = useMotionValue(0)
    const caretY = useMotionValue(0)
    const caretOpacity = useMotionValue(0)

    const springCfg = prefersReducedMotion
      ? REDUCED_SPRING
      : CURSOR_SPRING_PRESETS[cursorSpeed] || CURSOR_SPRING_PRESETS.smooth

    const springX = useSpring(caretX, springCfg)
    const springY = useSpring(caretY, springCfg)

    const isCustomCursor = cursorStyle !== 'native'

    const syncCaret = useCallback(
      (ta: HTMLTextAreaElement | null) => {
        if (!ta || !isCustomCursor || typeof window === 'undefined') {
          caretOpacity.set(0)
          return
        }
        const mirror = mirrorRef.current
        if (!mirror) return

        const selStart = ta.selectionStart ?? 0
        const selEnd = ta.selectionEnd ?? 0
        if (selStart !== selEnd || document.activeElement !== ta) {
          caretOpacity.set(0)
          return
        }

        const cs = window.getComputedStyle(ta)
        for (const prop of MIRROR_STYLE_PROPS) {
          mirror.style[prop] = cs[prop]
        }
        mirror.style.width = `${ta.clientWidth}px`

        const prefix = ta.value.slice(0, selStart)
        const suffix = ta.value.slice(selStart) || '\u200b'

        mirror.textContent = ''
        const beforeNode = document.createTextNode(prefix)
        const marker = document.createElement('span')
        marker.textContent = suffix[0] || '\u200b'
        const afterNode = document.createTextNode(suffix.slice(1))
        mirror.appendChild(beforeNode)
        mirror.appendChild(marker)
        mirror.appendChild(afterNode)

        const rawX = marker.offsetLeft - ta.scrollLeft
        const rawY = marker.offsetTop - ta.scrollTop
        const lineH = parseFloat(cs.lineHeight) || parseFloat(cs.fontSize) * 1.4 || 20
        const padTop = parseFloat(cs.paddingTop) || 0
        const padLeft = parseFloat(cs.paddingLeft) || 0
        const padRight = parseFloat(cs.paddingRight) || 0

        const clampedX = Math.max(padLeft - 1, Math.min(rawX, Math.max(padLeft, ta.clientWidth - padRight)))
        const visibleY = rawY >= padTop - lineH && rawY <= ta.clientHeight + 4

        setCaretHeight(Math.max(14, Math.round(lineH * 0.88)))
        caretX.set(clampedX)
        caretY.set(rawY + Math.max(1, (lineH - lineH * 0.88) / 2))
        caretOpacity.set(visibleY ? 1 : 0)
      },
      [isCustomCursor, caretX, caretY, caretOpacity],
    )

    useEffect(() => {
      if (!isCustomCursor) {
        caretOpacity.set(0)
        return
      }
      const ta = innerRef.current
      if (!ta) return

      const update = () => {
        requestAnimationFrame(() => syncCaret(innerRef.current))
      }

      document.addEventListener('selectionchange', update)
      ta.addEventListener('scroll', update)
      const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(update) : null
      ro?.observe(ta)
      update()

      return () => {
        document.removeEventListener('selectionchange', update)
        ta.removeEventListener('scroll', update)
        ro?.disconnect()
      }
    }, [isCustomCursor, syncCaret, value, caretOpacity])

    const showSlidePlaceholder =
      inputAnimation === 'placeholder_slide' && value.length === 0 && Boolean(placeholder)
    const showGhost =
      Boolean(ghostText) &&
      value.length > 0 &&
      (ghostPreviewForce || (focused && caretAtEnd))
    const ghostSourceLabel = GHOST_SOURCE_LABELS[ghostSource] || 'Suggest'
    const ghostAlpha = Math.max(0.2, Math.min(0.85, (ghostOpacity ?? 48) / 100))

    return (
      <div
        data-slot="smooth-caret-wrap"
        data-cursor-style={cursorStyle}
        data-input-animation={inputAnimation}
        data-focused={focused ? 'true' : undefined}
        data-has-ghost={showGhost ? 'true' : undefined}
        className={cn(
          'relative w-full transition-[transform,box-shadow] duration-200',
          wrapperClassName,
        )}
      >
        {showGhost ? (
          <div
            ref={ghostOverlayRef}
            aria-hidden="true"
            data-slot="composer-ghost-overlay"
            className={cn(
              'pointer-events-none absolute inset-0 z-0 overflow-hidden whitespace-pre-wrap [overflow-wrap:anywhere] select-none',
              className,
            )}
          >
            <span className="invisible">{value}</span>
            <span
              data-slot="composer-ghost-text"
              data-ghost-style={ghostStyle}
              data-ghost-source={ghostSource}
              style={{ opacity: ghostAlpha }}
              className={cn(
                'transition-opacity duration-150',
                ghostStyle === 'italic_whisper' && 'italic text-[var(--muted)]',
                ghostStyle === 'accent_tint' && 'text-[var(--accent)]',
                ghostStyle === 'shimmer_hint' && 'zenko-ghost-shimmer',
                ghostStyle === 'underline_draft' &&
                  'text-[var(--muted)] underline decoration-dashed decoration-[var(--accent)]/60 underline-offset-4',
                ghostStyle === 'muted_ghost' && 'text-[var(--muted)]',
              )}
            >
              {ghostText}
            </span>
            {ghostHintBadge !== 'hidden' ? (
              <span
                data-slot="composer-ghost-hint"
                data-hint-style={ghostHintBadge}
                className={cn(
                  'ml-1.5 inline-flex align-baseline items-center rounded border border-[var(--border)] bg-[var(--surface)]/92 px-1.5 py-0.5 font-mono text-[9.5px] leading-none text-[var(--muted)]',
                  ghostBadgeChrome,
                )}
              >
                {ghostHintBadge === 'arrow_pill'
                  ? '→'
                  : ghostHintBadge === 'source_pill'
                    ? `Tab · ${ghostSourceLabel}`
                    : 'Tab'}
              </span>
            ) : null}
          </div>
        ) : null}
        {inputAnimation === 'keystroke_bloom' && bloomTick > 0 && !prefersReducedMotion ? (
          <motion.span
            key={bloomTick}
            aria-hidden="true"
            initial={{ opacity: 0.22, scaleX: 0.82 }}
            animate={{ opacity: 0, scaleX: 1 }}
            transition={{ duration: 0.36, ease: [0.16, 1, 0.3, 1] }}
            className="pointer-events-none absolute inset-x-2 bottom-0 h-[1.5px] origin-left rounded-full bg-[var(--accent)]"
          />
        ) : null}

        {showSlidePlaceholder ? (
          <motion.span
            aria-hidden="true"
            initial={false}
            animate={{
              x: focused ? 6 : 0,
              opacity: focused ? 0.55 : 0.42,
            }}
            transition={prefersReducedMotion ? { duration: 0 } : { duration: 0.22, ease: [0.16, 1, 0.3, 1] }}
            className="pointer-events-none absolute inset-0 select-none overflow-hidden text-ellipsis whitespace-nowrap px-4 pt-3.5 text-[14.5px] leading-6 text-[var(--muted)]"
          >
            {placeholder}
          </motion.span>
        ) : null}

        <textarea
          {...props}
          ref={innerRef}
          value={value}
          placeholder={showSlidePlaceholder ? '' : placeholder}
          style={
            {
              ...style,
              caretColor: isCustomCursor ? 'transparent' : 'var(--accent)',
            } as CSSProperties
          }
          className={cn('relative z-10', className)}
          onChange={(e) => {
            onChange?.(e)
            if (inputAnimation === 'keystroke_bloom') setBloomTick((t) => t + 1)
            syncCaretEnd(e.target)
            requestAnimationFrame(() => syncCaret(e.target))
          }}
          onKeyDown={(e) => {
            if (showGhost && !e.nativeEvent.isComposing) {
              if (e.key === 'Tab' && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
                e.preventDefault()
                onAcceptGhostFull?.()
                return
              }
              if (
                e.key === 'ArrowRight' &&
                !e.shiftKey &&
                (e.altKey || e.ctrlKey || e.metaKey || caretAtEnd)
              ) {
                e.preventDefault()
                onAcceptGhostWord?.()
                return
              }
              if (e.key === 'Escape') {
                e.preventDefault()
                onDismissGhost?.()
                return
              }
            }
            onKeyDown?.(e)
          }}
          onFocus={(e) => {
            setFocused(true)
            syncCaretEnd(e.target)
            onFocus?.(e)
            requestAnimationFrame(() => syncCaret(e.target))
          }}
          onBlur={(e) => {
            setFocused(false)
            caretOpacity.set(0)
            onBlur?.(e)
          }}
          onScroll={(e) => {
            if (ghostOverlayRef.current) {
              ghostOverlayRef.current.scrollTop = e.currentTarget.scrollTop
              ghostOverlayRef.current.scrollLeft = e.currentTarget.scrollLeft
            }
            onScroll?.(e)
          }}
          onKeyUp={(e) => {
            onKeyUp?.(e)
            syncCaretEnd(e.currentTarget)
            syncCaret(e.currentTarget)
          }}
          onClick={(e) => {
            onClick?.(e)
            syncCaretEnd(e.currentTarget)
            syncCaret(e.currentTarget)
          }}
          onSelect={(e) => {
            onSelect?.(e)
            syncCaretEnd(e.currentTarget)
            syncCaret(e.currentTarget)
          }}
        />

        {isCustomCursor ? (
          <>
            <div
              ref={mirrorRef}
              aria-hidden="true"
              className="pointer-events-none invisible absolute top-0 left-0 -z-10 overflow-hidden whitespace-pre-wrap break-words"
            />
            <motion.span
              aria-hidden="true"
              data-slot="smooth-caret-glyph"
              data-caret-variant={cursorStyle}
              className={cn(
                'pointer-events-none absolute top-0 left-0 z-20',
                cursorStyle === 'skiper106_smooth' && 'w-[2px] rounded-full bg-[var(--accent)]',
                cursorStyle === 'block_glide' &&
                  'w-[0.58em] rounded-[3px] bg-[color-mix(in_srgb,var(--accent)_36%,transparent)] ring-1 ring-[var(--accent)]/75',
                cursorStyle === 'underline_glide' && 'h-[2px] w-[0.68em] rounded-full bg-[var(--accent)]',
                cursorStyle === 'beam_pulse' &&
                  'w-[2.5px] rounded-full bg-[var(--accent)] zenko-caret-pulse',
              )}
              style={{
                x: springX,
                y: cursorStyle === 'underline_glide' ? undefined : springY,
                top: cursorStyle === 'underline_glide' ? caretHeight : 0,
                height: cursorStyle === 'underline_glide' ? 2 : caretHeight,
                opacity: caretOpacity,
                translateY: cursorStyle === 'underline_glide' ? springY : undefined,
              }}
            />
          </>
        ) : null}
      </div>
    )
  },
)
