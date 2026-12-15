"use client";

import { useReducedMotion, type Transition } from "motion/react";

export type OrbSpringPreset = "base" | "layout" | "snappy" | "gentle";

const SPRING_PRESETS: Readonly<Record<OrbSpringPreset, Transition>> = {
  base: { type: "spring", stiffness: 360, damping: 32, mass: 0.9 },
  layout: { type: "spring", stiffness: 260, damping: 28, mass: 0.95 },
  snappy: { type: "spring", stiffness: 460, damping: 34, mass: 0.8 },
  gentle: { type: "spring", stiffness: 200, damping: 26, mass: 1.0 },
};

export function useMotion() {
  const reduce = Boolean(useReducedMotion());
  return {
    reduce,
    spring(preset: OrbSpringPreset = "base"): Transition {
      if (reduce) return { duration: 0 };
      return SPRING_PRESETS[preset] ?? SPRING_PRESETS.base;
    },
  };
}
