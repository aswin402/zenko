"use client";

import { useEffect, useMemo, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import { cn } from "@/lib/utils";

export type EmptyGreetingAnimationId =
  | "none"
  | "breeze_shapeshift"
  | "breeze_swarm"
  | "breeze_blur_reveal"
  | "breeze_blueprint"
  | "breeze_resolve"
  | "breeze_roll_reveal"
  | "breeze_typewriter";

const SHAPESHIFT_GLYPHS = "◈◇○□△▽◆●■▲";
const RESOLVE_GLYPHS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/+-*";

function detOffset(seed: number, range: number): number {
  const s = Math.sin(seed * 78.233 + 12.9898) * 43758.5453;
  return (s - Math.floor(s) - 0.5) * 2 * range;
}

/**
 * Breeze kinetic typography renderer for Empty State Greeting headlines.
 * Implements all 7 requested Breeze animations (`@breeze/shapeshift`, `@breeze/swarm`,
 * `@breeze/blur-reveal`, `@breeze/blueprint`, `@breeze/resolve`, `@breeze/roll-reveal`,
 * `@breeze/typewriter`), SSR-safe and honoring `prefers-reduced-motion`.
 */
export function BreezeGreetingText({
  text,
  animation = "none",
  className,
}: {
  text: string;
  animation?: EmptyGreetingAnimationId;
  className?: string;
}) {
  const reduceMotion = Boolean(useReducedMotion());
  const [displayText, setDisplayText] = useState(text);
  const [caretVisible, setCaretVisible] = useState(false);

  const chars = useMemo(() => Array.from(text), [text]);
  const words = useMemo(() => text.split(/(\s+)/), [text]);

  useEffect(() => {
    setDisplayText(text);
    setCaretVisible(false);
    if (reduceMotion) return;

    if (animation === "breeze_shapeshift" || animation === "breeze_resolve") {
      const alphabet = animation === "breeze_shapeshift" ? SHAPESHIFT_GLYPHS : RESOLVE_GLYPHS;
      const target = Array.from(text);
      let frame = 0;
      const totalFrames = Math.max(14, Math.min(28, target.length + 8));
      const timer = window.setInterval(() => {
        frame += 1;
        const settled = Math.floor((frame / totalFrames) * target.length);
        const next = target
          .map((ch, idx) => {
            if (ch === " " || idx < settled) return ch;
            const pick = Math.abs(frame * 7 + idx * 13) % alphabet.length;
            return alphabet[pick];
          })
          .join("");
        setDisplayText(next);
        if (frame >= totalFrames) {
          window.clearInterval(timer);
          setDisplayText(text);
        }
      }, 34);
      return () => window.clearInterval(timer);
    }

    if (animation === "breeze_typewriter") {
      const target = Array.from(text);
      let pos = 0;
      setDisplayText("");
      setCaretVisible(true);
      const timer = window.setInterval(() => {
        pos += 1;
        setDisplayText(target.slice(0, pos).join(""));
        if (pos >= target.length) {
          window.clearInterval(timer);
          window.setTimeout(() => setCaretVisible(false), 750);
        }
      }, 36);
      return () => window.clearInterval(timer);
    }

    return undefined;
  }, [text, animation, reduceMotion]);

  if (animation === "none" || reduceMotion) {
    return (
      <span
        data-slot="greeting-animated-text"
        data-greeting-animation={animation}
        className={className}
      >
        {text}
      </span>
    );
  }

  if (animation === "breeze_shapeshift" || animation === "breeze_resolve") {
    return (
      <motion.span
        key={`${animation}:${text}`}
        data-slot="greeting-animated-text"
        data-greeting-animation={animation}
        initial={{ opacity: 0.65, letterSpacing: "0.025em" }}
        animate={{ opacity: 1, letterSpacing: "0em" }}
        transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
        className={cn("inline-block", className)}
      >
        {displayText}
      </motion.span>
    );
  }

  if (animation === "breeze_typewriter") {
    return (
      <span
        data-slot="greeting-animated-text"
        data-greeting-animation="breeze_typewriter"
        className={cn("inline-flex items-baseline", className)}
      >
        <span>{displayText}</span>
        {caretVisible ? (
          <span
            aria-hidden="true"
            className="ml-0.5 inline-block h-[0.92em] w-[2px] animate-pulse rounded-full bg-[var(--accent)] align-middle"
          />
        ) : null}
      </span>
    );
  }

  if (animation === "breeze_swarm") {
    return (
      <span
        key={`swarm:${text}`}
        data-slot="greeting-animated-text"
        data-greeting-animation="breeze_swarm"
        className={cn("inline-block", className)}
      >
        {chars.map((ch, idx) =>
          ch === " " ? (
            <span key={idx}> </span>
          ) : (
            <motion.span
              key={idx}
              className="inline-block"
              initial={{
                opacity: 0,
                x: detOffset(idx + 1, 22),
                y: detOffset(idx + 97, 16),
                scale: 0.72,
              }}
              animate={{ opacity: 1, x: 0, y: 0, scale: 1 }}
              transition={{
                type: "spring",
                stiffness: 320,
                damping: 26,
                delay: Math.min(0.42, idx * 0.016),
              }}
            >
              {ch}
            </motion.span>
          ),
        )}
      </span>
    );
  }

  if (animation === "breeze_blur_reveal") {
    return (
      <span
        key={`blur:${text}`}
        data-slot="greeting-animated-text"
        data-greeting-animation="breeze_blur_reveal"
        className={cn("inline-block", className)}
      >
        {words.map((token, idx) =>
          /^\s+$/.test(token) ? (
            <span key={idx}>{token}</span>
          ) : (
            <motion.span
              key={idx}
              className="inline-block"
              initial={{ opacity: 0, y: 8, filter: "blur(8px)" }}
              animate={{ opacity: 1, y: 0, filter: "blur(0px)" }}
              transition={{
                duration: 0.52,
                delay: idx * 0.045,
                ease: [0.16, 1, 0.3, 1],
              }}
            >
              {token}
            </motion.span>
          ),
        )}
      </span>
    );
  }

  if (animation === "breeze_blueprint") {
    return (
      <span
        key={`blueprint:${text}`}
        data-slot="greeting-animated-text"
        data-greeting-animation="breeze_blueprint"
        className={cn("relative inline-block overflow-hidden pb-0.5", className)}
      >
        <motion.span
          className="inline-block"
          initial={{ opacity: 0.25, clipPath: "inset(0 100% 0 0)" }}
          animate={{ opacity: 1, clipPath: "inset(0 0% 0 0)" }}
          transition={{ duration: 0.68, ease: [0.22, 1, 0.36, 1] }}
        >
          {text}
        </motion.span>
        <motion.span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 h-[1.5px] origin-left bg-[var(--accent)]/75"
          initial={{ scaleX: 0, opacity: 0.9 }}
          animate={{ scaleX: [0, 1, 1], opacity: [0.9, 0.75, 0] }}
          transition={{ duration: 0.95, times: [0, 0.65, 1], ease: [0.22, 1, 0.36, 1] }}
        />
      </span>
    );
  }

  // breeze_roll_reveal
  return (
    <span
      key={`roll:${text}`}
      data-slot="greeting-animated-text"
      data-greeting-animation="breeze_roll_reveal"
      className={cn("inline-flex flex-wrap items-baseline justify-center", className)}
    >
      {words.map((token, idx) =>
        /^\s+$/.test(token) ? (
          <span key={idx}>&nbsp;</span>
        ) : (
          <span key={idx} className="inline-block overflow-hidden align-bottom">
            <motion.span
              className="inline-block"
              initial={{ y: "105%", opacity: 0 }}
              animate={{ y: "0%", opacity: 1 }}
              transition={{
                type: "spring",
                stiffness: 340,
                damping: 30,
                delay: idx * 0.04,
              }}
            >
              {token}
            </motion.span>
          </span>
        ),
      )}
    </span>
  );
}
