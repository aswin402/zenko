'use client'

import { flushSync } from 'react-dom'
import { isZenkoDesktop } from '@/lib/desktop'

/**
 * Great-UI Theme Transitions (`great-ui.com`):
 * - `instant`: Zero animation, immediate CSS variable swap
 * - `greatui_blur_fade`: Smooth cross-blur fade via View Transitions API
 * - `greatui_circular_reveal`: Expanding circular clip-path reveal from last click coordinate
 * - `greatui_swipe`: Angled directional curtain wipe via View Transitions API
 */
export type ThemeTransitionStyle =
  | 'instant'
  | 'greatui_blur_fade'
  | 'greatui_circular_reveal'
  | 'greatui_swipe'

interface ViewTransitionLike {
  ready: Promise<void>
  finished?: Promise<void>
}

type DocumentWithViewTransition = Omit<Document, 'startViewTransition'> & {
  startViewTransition?: (cb: () => void) => ViewTransitionLike
}

const STYLE_ID = 'zenko-great-ui-view-transition-styles'

let lastPointerOrigin: { x: number; y: number } | null = null
let pointerListenerAttached = false
let activeThemeTransitionPromise: Promise<void> | null = null

export function registerActiveThemeTransition(p: Promise<unknown> | undefined) {
  if (!p) return
  const wrapped = p.then(
    () => {},
    () => {},
  )
  activeThemeTransitionPromise = wrapped
  void wrapped.finally(() => {
    if (activeThemeTransitionPromise === wrapped) {
      activeThemeTransitionPromise = null
    }
  })
}

/** Resolves once any in-flight View Transition finishes so post-API state/toast updates never interrupt mid-reveal. */
export async function waitForActiveThemeTransition(): Promise<void> {
  if (!activeThemeTransitionPromise) return
  await activeThemeTransitionPromise
}

export function trackThemeTransitionPointer() {
  if (typeof window === 'undefined' || pointerListenerAttached) return
  pointerListenerAttached = true
  window.addEventListener(
    'pointerdown',
    (ev) => {
      lastPointerOrigin = { x: ev.clientX, y: ev.clientY }
    },
    { passive: true, capture: true },
  )
}

function ensureViewTransitionBaseStyles() {
  if (typeof document === 'undefined') return
  if (document.getElementById(STYLE_ID)) return
  const styleEl = document.createElement('style')
  styleEl.id = STYLE_ID
  styleEl.textContent = `
    ::view-transition-old(root),
    ::view-transition-new(root) {
      animation: none;
      mix-blend-mode: normal;
      display: block;
    }
    ::view-transition-image-pair(root) {
      isolation: auto;
    }
  `
  document.head.appendChild(styleEl)
}

export function runThemeTransition(
  style: ThemeTransitionStyle | string | undefined,
  applyChange: () => void,
  origin?: { x: number; y: number },
) {
  const mode = (style || 'instant') as ThemeTransitionStyle
  if (typeof window === 'undefined' || typeof document === 'undefined' || mode === 'instant') {
    applyChange()
    return
  }

  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches
  const doc = document as DocumentWithViewTransition
  if (reduced || typeof doc.startViewTransition !== 'function') {
    applyChange()
    return
  }

  ensureViewTransitionBaseStyles()

  const transition = doc.startViewTransition(() => {
    flushSync(() => {
      applyChange()
    })
  })
  registerActiveThemeTransition(transition.finished)

  const desktop = isZenkoDesktop()

  void transition.ready
    .then(() => {
      const root = document.documentElement
      if (mode === 'greatui_blur_fade') {
        root.animate(
          desktop
            ? [{ opacity: 0 }, { opacity: 1 }]
            : [
                { opacity: 0, filter: 'blur(8px)' },
                { opacity: 1, filter: 'blur(0px)' },
              ],
          {
            duration: desktop ? 320 : 380,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
            pseudoElement: '::view-transition-new(root)',
          },
        )
        return
      }

      if (mode === 'greatui_circular_reveal') {
        const pt = origin ?? lastPointerOrigin ?? {
          x: window.innerWidth / 2,
          y: window.innerHeight / 2,
        }
        const maxRadius = Math.hypot(
          Math.max(pt.x, window.innerWidth - pt.x),
          Math.max(pt.y, window.innerHeight - pt.y),
        )
        root.animate(
          {
            clipPath: [
              `circle(0px at ${pt.x}px ${pt.y}px)`,
              `circle(${Math.ceil(maxRadius)}px at ${pt.x}px ${pt.y}px)`,
            ],
          },
          {
            duration: desktop ? 380 : 440,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
            pseudoElement: '::view-transition-new(root)',
          },
        )
        return
      }

      if (mode === 'greatui_swipe') {
        root.animate(
          [
            { clipPath: 'polygon(-14% 0, -14% 0, -28% 100%, -28% 100%)' },
            { clipPath: 'polygon(-14% 0, 118% 0, 104% 100%, -28% 100%)' },
          ],
          {
            duration: desktop ? 360 : 420,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
            pseudoElement: '::view-transition-new(root)',
          },
        )
      }
    })
    .catch(() => {
      /* view transition aborted or unsupported pseudo-element */
    })
}
