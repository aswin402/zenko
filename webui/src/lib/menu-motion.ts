import type { TargetAndTransition, Transition } from 'motion/react'
import { isZenkoDesktop } from '@/lib/desktop'

export type MenuOpenAnimationKey =
  | 'transitions_dropdown'
  | 'spring_pop'
  | 'blur_rise'
  | 'gooey_morph'
  | 'slide_glide'
  | 'unfold_clip'
  | 'instant'

export type MenuSide = 'top' | 'bottom' | 'left' | 'right' | 'inline-end'
export type MenuAlign = 'start' | 'center' | 'end'

export interface MenuMotionRecipe {
  initial: TargetAndTransition
  animate: TargetAndTransition
  transition: Transition
}

const SIDE_TRAVEL_VECTORS: Readonly<Record<MenuSide, { x: number; y: number; clipFrom: string }>> = {
  top: { x: 0, y: 12, clipFrom: 'inset(100% 0% 0% 0% round 12px)' },
  bottom: { x: 0, y: -12, clipFrom: 'inset(0% 0% 100% 0% round 12px)' },
  left: { x: 12, y: 0, clipFrom: 'inset(0% 0% 0% 100% round 12px)' },
  right: { x: -12, y: 0, clipFrom: 'inset(0% 100% 0% 0% round 12px)' },
  'inline-end': { x: -12, y: 0, clipFrom: 'inset(0% 100% 0% 0% round 12px)' },
}

const ALIGN_ORIGIN_X: Readonly<Record<MenuAlign, string>> = {
  start: '0%',
  center: '50%',
  end: '100%',
}

const ALIGN_ORIGIN_Y: Readonly<Record<MenuAlign, string>> = {
  start: '0%',
  center: '50%',
  end: '100%',
}

/** Resolves a deterministic CSS `transform-origin` anchored at the trigger edge. */
export function resolveMenuTransformOrigin(
  side: MenuSide = 'bottom',
  align: MenuAlign = 'start',
): string {
  if (side === 'top') return `${ALIGN_ORIGIN_X[align]} 100%`
  if (side === 'bottom') return `${ALIGN_ORIGIN_X[align]} 0%`
  if (side === 'left') return `100% ${ALIGN_ORIGIN_Y[align]}`
  return `0% ${ALIGN_ORIGIN_Y[align]}`
}

/**
 * Declarative Framer Motion (`motion/react`) opening choreography for every global menu/popover
 * animation preset. Runs directly via JS/WAAPI on mount so Radix Popper's initial
 * `style={{ animation: !isPositioned ? 'none' : undefined }}` can never cancel or swallow it.
 */
export function resolveMenuOpenMotion(
  animKey: string | undefined,
  side: MenuSide = 'bottom',
  reducedMotion = false,
): MenuMotionRecipe {
  const key = (animKey || 'transitions_dropdown') as MenuOpenAnimationKey
  if (key === 'instant') {
    return {
      initial: { opacity: 1 },
      animate: { opacity: 1 },
      transition: { duration: 0 },
    }
  }
  if (reducedMotion) {
    return {
      initial: { opacity: 0 },
      animate: { opacity: 1 },
      transition: { duration: 0.12, ease: 'easeOut' },
    }
  }

  const vec = SIDE_TRAVEL_VECTORS[side] || SIDE_TRAVEL_VECTORS.bottom

  const RECIPES: Record<Exclude<MenuOpenAnimationKey, 'instant'>, MenuMotionRecipe> = {
    // Transitions.dev Menu Dropdown: origin-anchored grow from trigger edge with crisp ease-smooth-out
    transitions_dropdown: {
      initial: {
        opacity: 0,
        scale: 0.9,
        x: Math.round(vec.x * 0.75),
        y: Math.round(vec.y * 0.85),
        filter: 'blur(2px)',
      },
      animate: {
        opacity: 1,
        scale: 1,
        x: 0,
        y: 0,
        filter: 'blur(0px)',
      },
      transition: {
        duration: 0.26,
        ease: [0.22, 1, 0.36, 1],
      },
    },
    spring_pop: {
      initial: {
        opacity: 0,
        scale: 0.84,
        x: vec.x,
        y: Math.round(vec.y * 1.15),
      },
      animate: {
        opacity: 1,
        scale: 1,
        x: 0,
        y: 0,
      },
      transition: {
        type: 'spring',
        stiffness: 460,
        damping: 24,
        mass: 0.82,
      },
    },
    blur_rise: isZenkoDesktop()
      ? {
          initial: {
            opacity: 0,
            scale: 0.96,
            x: Math.round(vec.x * 1.1),
            y: Math.round(vec.y * 1.25),
          },
          animate: {
            opacity: 1,
            scale: 1,
            x: 0,
            y: 0,
          },
          transition: {
            duration: 0.2,
            ease: [0.22, 1, 0.36, 1],
          },
        }
      : {
          initial: {
            opacity: 0,
            scale: 0.95,
            x: Math.round(vec.x * 1.1),
            y: Math.round(vec.y * 1.35),
            filter: 'blur(10px)',
          },
          animate: {
            opacity: 1,
            scale: 1,
            x: 0,
            y: 0,
            filter: 'blur(0px)',
          },
          transition: {
            duration: 0.28,
            ease: [0.22, 1, 0.36, 1],
          },
        },
    gooey_morph: isZenkoDesktop()
      ? {
          initial: {
            opacity: 0,
            scale: 0.94,
            x: vec.x,
            y: Math.round(vec.y * 1.1),
          },
          animate: {
            opacity: 1,
            scale: 1,
            x: 0,
            y: 0,
          },
          transition: {
            duration: 0.2,
            ease: [0.22, 1, 0.36, 1],
          },
        }
      : {
          initial: {
            opacity: 0,
            scaleX: 0.88,
            scaleY: 0.76,
            x: vec.x,
            y: Math.round(vec.y * 1.15),
            filter: 'blur(7px)',
          },
          animate: {
            opacity: 1,
            scaleX: 1,
            scaleY: 1,
            x: 0,
            y: 0,
            filter: 'blur(0px)',
          },
          transition: {
            type: 'spring',
            stiffness: 380,
            damping: 23,
            mass: 0.88,
          },
        },
    slide_glide: {
      initial: {
        opacity: 0,
        x: Math.round(vec.x * 1.5),
        y: Math.round(vec.y * 1.5),
      },
      animate: {
        opacity: 1,
        x: 0,
        y: 0,
      },
      transition: {
        duration: 0.23,
        ease: [0.16, 1, 0.3, 1],
      },
    },
    unfold_clip: {
      initial: {
        opacity: 0.25,
        clipPath: vec.clipFrom,
      },
      animate: {
        opacity: 1,
        clipPath: 'inset(0% 0% 0% 0% round 12px)',
      },
      transition: {
        duration: 0.26,
        ease: [0.22, 1, 0.36, 1],
      },
    },
  }

  return RECIPES[key] || RECIPES.transitions_dropdown
}

export interface DrawerMotionRecipe {
  readonly transformOrigin: string
  readonly outerInitial: TargetAndTransition
  readonly outerAnimate: TargetAndTransition
  readonly outerExit: TargetAndTransition
  readonly outerTransition: Transition
  readonly innerInitial: TargetAndTransition
  readonly innerAnimate: TargetAndTransition
  readonly innerExit: TargetAndTransition
  readonly innerTransition: Transition
  readonly bodyTransition: Transition
  readonly slotInitial: TargetAndTransition
  readonly slotAnimate: TargetAndTransition
  readonly slotExit: TargetAndTransition
  readonly slotTransition: Transition
}

/**
 * Declarative open, close, collapse/expand, and slot-switch choreography for the
 * top-docked `ComposerActionDrawer`, sharing the exact same 7 transition presets as
 * chat box UI menus (`transitions_dropdown`, `spring_pop`, `blur_rise`, `gooey_morph`,
 * `slide_glide`, `unfold_clip`, `instant`).
 */
export function resolveDrawerMotion(
  animKey: string | undefined,
  reducedMotion = false,
): DrawerMotionRecipe {
  const key = (animKey || 'transitions_dropdown') as MenuOpenAnimationKey
  const transformOrigin = resolveMenuTransformOrigin('top', 'center')

  if (key === 'instant') {
    return {
      transformOrigin,
      outerInitial: { height: 'auto', opacity: 1 },
      outerAnimate: { height: 'auto', opacity: 1 },
      outerExit: { height: 0, opacity: 0 },
      outerTransition: { duration: 0 },
      innerInitial: { opacity: 1 },
      innerAnimate: { opacity: 1 },
      innerExit: { opacity: 0 },
      innerTransition: { duration: 0 },
      bodyTransition: { duration: 0 },
      slotInitial: { opacity: 1 },
      slotAnimate: { opacity: 1 },
      slotExit: { opacity: 0 },
      slotTransition: { duration: 0 },
    }
  }

  if (reducedMotion) {
    return {
      transformOrigin,
      outerInitial: { height: 0, opacity: 0 },
      outerAnimate: { height: 'auto', opacity: 1 },
      outerExit: { height: 0, opacity: 0 },
      outerTransition: { duration: 0.14, ease: 'easeOut' },
      innerInitial: { opacity: 0 },
      innerAnimate: { opacity: 1 },
      innerExit: { opacity: 0 },
      innerTransition: { duration: 0.12, ease: 'easeOut' },
      bodyTransition: { duration: 0.12, ease: 'easeOut' },
      slotInitial: { opacity: 0 },
      slotAnimate: { opacity: 1 },
      slotExit: { opacity: 0 },
      slotTransition: { duration: 0.1, ease: 'easeOut' },
    }
  }

  const EASE_SMOOTH: [number, number, number, number] = [0.22, 1, 0.36, 1]
  const EASE_GLIDE: [number, number, number, number] = [0.16, 1, 0.3, 1]

  const baseOuter = {
    outerInitial: { height: 0, opacity: 0 },
    outerAnimate: { height: 'auto', opacity: 1 },
    outerExit: { height: 0, opacity: 0 },
    outerTransition: { duration: 0.28, ease: EASE_SMOOTH } as Transition,
    bodyTransition: { duration: 0.24, ease: EASE_SMOOTH } as Transition,
    slotInitial: { opacity: 0, y: 5, filter: 'blur(2px)' },
    slotAnimate: { opacity: 1, y: 0, filter: 'blur(0px)' },
    slotExit: { opacity: 0, y: -4, filter: 'blur(2px)' },
    slotTransition: { duration: 0.18, ease: EASE_SMOOTH } as Transition,
  }

  const DRAWER_RECIPES: Readonly<
    Record<
      Exclude<MenuOpenAnimationKey, 'instant'>,
      Pick<DrawerMotionRecipe, 'innerInitial' | 'innerAnimate' | 'innerExit' | 'innerTransition'>
    >
  > = {
    transitions_dropdown: {
      innerInitial: { opacity: 0, scale: 0.96, y: 10, filter: 'blur(3px)' },
      innerAnimate: { opacity: 1, scale: 1, y: 0, filter: 'blur(0px)' },
      innerExit: { opacity: 0, scale: 0.96, y: 8, filter: 'blur(3px)' },
      innerTransition: { duration: 0.26, ease: EASE_SMOOTH },
    },
    spring_pop: {
      innerInitial: { opacity: 0, scale: 0.92, y: 14 },
      innerAnimate: { opacity: 1, scale: 1, y: 0 },
      innerExit: { opacity: 0, scale: 0.94, y: 10 },
      innerTransition: { type: 'spring', stiffness: 420, damping: 28, mass: 0.84 },
    },
    blur_rise: {
      innerInitial: { opacity: 0, scale: 0.97, y: 14, filter: 'blur(10px)' },
      innerAnimate: { opacity: 1, scale: 1, y: 0, filter: 'blur(0px)' },
      innerExit: { opacity: 0, scale: 0.97, y: 10, filter: 'blur(8px)' },
      innerTransition: { duration: 0.28, ease: EASE_SMOOTH },
    },
    gooey_morph: {
      innerInitial: { opacity: 0, scaleX: 0.94, scaleY: 0.82, y: 12, filter: 'blur(7px)' },
      innerAnimate: { opacity: 1, scaleX: 1, scaleY: 1, y: 0, filter: 'blur(0px)' },
      innerExit: { opacity: 0, scaleX: 0.95, scaleY: 0.86, y: 10, filter: 'blur(6px)' },
      innerTransition: { type: 'spring', stiffness: 360, damping: 26, mass: 0.9 },
    },
    slide_glide: {
      innerInitial: { opacity: 0, y: 16 },
      innerAnimate: { opacity: 1, y: 0 },
      innerExit: { opacity: 0, y: 12 },
      innerTransition: { duration: 0.24, ease: EASE_GLIDE },
    },
    unfold_clip: {
      innerInitial: { opacity: 0.2, clipPath: 'inset(100% 0% 0% 0% round 14px 14px 0 0)' },
      innerAnimate: { opacity: 1, clipPath: 'inset(0% 0% 0% 0% round 14px 14px 0 0)' },
      innerExit: { opacity: 0.15, clipPath: 'inset(100% 0% 0% 0% round 14px 14px 0 0)' },
      innerTransition: { duration: 0.26, ease: EASE_SMOOTH },
    },
  }

  const inner = DRAWER_RECIPES[key] || DRAWER_RECIPES.transitions_dropdown
  return {
    transformOrigin,
    ...baseOuter,
    ...inner,
  }
}
