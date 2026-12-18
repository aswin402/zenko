'use client'

import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  type CSSProperties,
  type HTMLAttributes,
  type ReactNode,
} from 'react'
import { cn } from '@/lib/utils'

export type HeroScrollShadowOrientation = 'vertical' | 'horizontal'
export type HeroScrollShadowVisibility =
  | 'auto'
  | 'both'
  | 'top'
  | 'bottom'
  | 'left'
  | 'right'
  | 'none'

export interface HeroScrollShadowProps extends HTMLAttributes<HTMLDivElement> {
  children: ReactNode
  /** Scroll axis (`vertical` | `horizontal`). Default: `vertical`. */
  orientation?: HeroScrollShadowOrientation
  /** Shadow edge fade depth in pixels. Default: `40`. */
  size?: number
  /** Threshold in pixels before an edge shadow activates. Default: `0`. */
  offset?: number
  /** Automatic scroll-position detection or forced shadow visibility. Default: `auto`. */
  visibility?: HeroScrollShadowVisibility
  /** Hide native scrollbars while preserving wheel/touch scrolling. Default: `false`. */
  hideScrollBar?: boolean
  /** Disable dynamic overflow detection & edge masks when false. Default: `true`. */
  isEnabled?: boolean
  /** Callback invoked when active edge visibility changes. */
  onVisibilityChange?: (visibility: HeroScrollShadowVisibility) => void
}

function computeMaskImage(
  orientation: HeroScrollShadowOrientation,
  vis: HeroScrollShadowVisibility,
  size: number,
): string | undefined {
  if (vis === 'none' || size <= 0) return undefined
  const px = `${Math.max(8, size)}px`
  if (orientation === 'horizontal') {
    if (vis === 'left') return `linear-gradient(to right, transparent 0px, black ${px}, black 100%)`
    if (vis === 'right') return `linear-gradient(to left, transparent 0px, black ${px}, black 100%)`
    if (vis === 'both') {
      return `linear-gradient(to right, transparent 0px, black ${px}, black calc(100% - ${px}), transparent 100%)`
    }
    return undefined
  }
  if (vis === 'top') return `linear-gradient(to bottom, transparent 0px, black ${px}, black 100%)`
  if (vis === 'bottom') return `linear-gradient(to top, transparent 0px, black ${px}, black 100%)`
  if (vis === 'both') {
    return `linear-gradient(to bottom, transparent 0px, black ${px}, black calc(100% - ${px}), transparent 100%)`
  }
  return undefined
}

/**
 * HeroUI v3 `ScrollShadow` primitive adapted for Zenko's React 19 + Tailwind v4 theme.
 * Automatically tracks scroll overflow along vertical or horizontal axes and applies
 * background-agnostic CSS linear-gradient edge masks plus documented `data-*-scroll` attributes.
 */
export const HeroScrollShadow = forwardRef<HTMLDivElement, HeroScrollShadowProps>(
  function HeroScrollShadow(
    {
      children,
      orientation = 'vertical',
      size = 40,
      offset = 0,
      visibility = 'auto',
      hideScrollBar = false,
      isEnabled = true,
      onVisibilityChange,
      className,
      style,
      onScroll,
      ...props
    },
    forwardedRef,
  ) {
    const innerRef = useRef<HTMLDivElement>(null)
    useImperativeHandle(forwardedRef, () => innerRef.current as HTMLDivElement)

    const [detected, setDetected] = useState<HeroScrollShadowVisibility>(() =>
      visibility === 'auto' ? (orientation === 'horizontal' ? 'right' : 'bottom') : visibility,
    )

    const measure = useCallback(() => {
      if (!isEnabled || visibility !== 'auto') return
      const el = innerRef.current
      if (!el) return
      let next: HeroScrollShadowVisibility = 'none'
      if (orientation === 'horizontal') {
        const hasLeft = el.scrollLeft > offset + 1
        const hasRight = el.scrollLeft + el.clientWidth < el.scrollWidth - offset - 1
        next = hasLeft && hasRight ? 'both' : hasLeft ? 'left' : hasRight ? 'right' : 'none'
      } else {
        const hasTop = el.scrollTop > offset + 1
        const hasBottom = el.scrollTop + el.clientHeight < el.scrollHeight - offset - 1
        next = hasTop && hasBottom ? 'both' : hasTop ? 'top' : hasBottom ? 'bottom' : 'none'
      }
      setDetected((prev) => {
        if (prev !== next) onVisibilityChange?.(next)
        return next
      })
    }, [isEnabled, visibility, orientation, offset, onVisibilityChange])

    useEffect(() => {
      measure()
      const el = innerRef.current
      if (!el || typeof ResizeObserver === 'undefined') return
      const ro = new ResizeObserver(measure)
      ro.observe(el)
      if (el.firstElementChild) ro.observe(el.firstElementChild)
      const mo =
        typeof MutationObserver !== 'undefined'
          ? new MutationObserver(() => {
              if (el.firstElementChild) ro.observe(el.firstElementChild)
              measure()
            })
          : null
      mo?.observe(el, { childList: true })
      return () => {
        mo?.disconnect()
        ro.disconnect()
      }
    }, [measure])

    const activeVisibility: HeroScrollShadowVisibility = !isEnabled
      ? 'none'
      : visibility === 'auto'
        ? detected
        : visibility

    const maskImage = computeMaskImage(orientation, activeVisibility, size)

    return (
      <div
        {...props}
        ref={innerRef}
        data-slot="heroui-scroll-shadow"
        data-orientation={orientation}
        data-top-scroll={orientation === 'vertical' && activeVisibility === 'top' ? 'true' : undefined}
        data-bottom-scroll={orientation === 'vertical' && activeVisibility === 'bottom' ? 'true' : undefined}
        data-top-bottom-scroll={orientation === 'vertical' && activeVisibility === 'both' ? 'true' : undefined}
        data-left-scroll={orientation === 'horizontal' && activeVisibility === 'left' ? 'true' : undefined}
        data-right-scroll={orientation === 'horizontal' && activeVisibility === 'right' ? 'true' : undefined}
        data-left-right-scroll={orientation === 'horizontal' && activeVisibility === 'both' ? 'true' : undefined}
        onScroll={(e) => {
          measure()
          onScroll?.(e)
        }}
        className={cn(
          orientation === 'horizontal' ? 'overflow-x-auto overflow-y-hidden' : 'overflow-y-auto overflow-x-hidden',
          hideScrollBar && 'scrollbar-hide',
          className,
        )}
        style={
          {
            '--scroll-shadow-size': `${size}px`,
            maskImage,
            WebkitMaskImage: maskImage,
            ...style,
          } as CSSProperties
        }
      >
        {children}
      </div>
    )
  },
)
