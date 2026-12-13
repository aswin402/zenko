import type { TargetAndTransition, Transition } from 'motion/react'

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
    blur_rise: {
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
    gooey_morph: {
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
