"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { useReducedMotion } from "motion/react";
import { cn } from "@/lib/utils";

/**
 * Transitions.dev React wrappers backed by verbatim `.t-*` CSS motion tokens in `index.css`:
 * - Thinking states (`28-thinking-states.md`)
 * - Reasoning stream (`29-reasoning-stream.md`)
 * - Streaming text (`30-streaming-text.md`)
 * - Matrix dot loader (`31-matrix-loader.md`)
 */

const MATRIX_CORNERS = new Set([0, 3, 12, 15]);
const MATRIX_RING = [1, 2, 7, 11, 14, 13, 8, 4];
const MATRIX_INNER = new Set([5, 6, 9, 10]);
const MATRIX_TWINKLE = [7, 2, 11, 5, 14, 9, 0, 12, 3, 15, 6, 10, 13, 1, 8, 4];

export type MatrixVariant = "scan" | "twinkle" | "orbit" | "pulse";

export function TransitionsMatrixLoader({
  variant = "scan",
  rounded = true,
  cycleMs = 1200,
  className,
}: {
  variant?: MatrixVariant;
  rounded?: boolean;
  cycleMs?: number;
  className?: string;
}) {
  const dots = useMemo(() => {
    return Array.from({ length: 16 }, (_, idx) => {
      const col = idx % 4;
      if (rounded && MATRIX_CORNERS.has(idx)) {
        return { gap: true, delay: 0, steady: false };
      }
      if (variant === "scan") {
        return { gap: false, delay: Math.round(col * (cycleMs / 10)), steady: false };
      }
      if (variant === "twinkle") {
        return { gap: false, delay: Math.round(MATRIX_TWINKLE[idx] * (cycleMs / 16)), steady: false };
      }
      if (variant === "orbit") {
        const k = MATRIX_RING.indexOf(idx);
        return k !== -1
          ? { gap: false, delay: Math.round(k * (cycleMs / 8)), steady: false }
          : { gap: false, delay: 0, steady: true };
      }
      const ring = MATRIX_INNER.has(idx) ? 0 : 1;
      return { gap: false, delay: Math.round(ring * (cycleMs * 0.16)), steady: false };
    });
  }, [variant, rounded, cycleMs]);

  return (
    <div
      className={cn("t-matrix shrink-0", className)}
      data-variant={variant}
      data-rounded={rounded ? "true" : "false"}
      aria-hidden="true"
    >
      {dots.map((d, idx) => (
        <i
          key={idx}
          className={d.gap ? "is-gap" : undefined}
          style={
            d.gap
              ? undefined
              : d.steady
                ? { animation: "none" }
                : ({ "--d": String(d.delay) } as React.CSSProperties)
          }
        />
      ))}
    </div>
  );
}

/** Thinking States (28-thinking-states.md): shimmers current state & swaps vertically through blur. */
export function TransitionsThinkingStates({
  label,
  states,
  elapsedLabel,
  showBuiltInLoader = false,
  className,
}: {
  label: string;
  states?: readonly string[];
  elapsedLabel?: string;
  showBuiltInLoader?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const effectiveStates = useMemo(
    () => (states && states.length > 0 ? states : [label]),
    [states, label],
  );
  const [cycleIdx, setCycleIdx] = useState(0);
  const currentText = states && states.length > 1 ? effectiveStates[cycleIdx % effectiveStates.length] : label;
  const [prevText, setPrevText] = useState<string | null>(null);
  const [entering, setEntering] = useState(false);
  const lastShownRef = useRef(currentText);

  useEffect(() => {
    if (!states || states.length <= 1 || reduced) return;
    const id = window.setInterval(() => setCycleIdx((c) => (c + 1) % states.length), 2000);
    return () => window.clearInterval(id);
  }, [states, reduced]);

  useEffect(() => {
    if (currentText === lastShownRef.current) return;
    const outgoing = lastShownRef.current;
    lastShownRef.current = currentText;
    if (reduced) return;
    setPrevText(outgoing);
    setEntering(true);
    const t1 = window.setTimeout(() => setEntering(false), 50);
    const t2 = window.setTimeout(() => setPrevText(null), 220);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
  }, [currentText, reduced]);

  const longest = useMemo(() => {
    const candidates = [label, ...(states ?? [])];
    return candidates.reduce((a, b) => (b.length > a.length ? b : a), label);
  }, [label, states]);

  return (
    <span className={cn("inline-flex items-center gap-2.5 text-[13px]", className)}>
      {showBuiltInLoader ? <TransitionsMatrixLoader variant="orbit" rounded /> : null}
      <span className="t-think text-left font-medium" role="status">
        <span className="t-think-sizer" aria-hidden="true">
          {longest}
        </span>
        {prevText ? (
          <span className="t-think-text is-exit" data-text={prevText} aria-hidden="true">
            {prevText}
          </span>
        ) : null}
        <span
          className={cn("t-think-text", entering && "is-enter-start")}
          data-text={currentText}
        >
          {currentText}
        </span>
      </span>
      {elapsedLabel ? (
        <span className="font-mono text-[11px] tabular-nums text-[var(--muted)]/80">
          {elapsedLabel}
        </span>
      ) : null}
    </span>
  );
}

/** Reasoning Stream (29-reasoning-stream.md): masked viewport stepping reasoning up 2 lines smoothly. */
export function TransitionsReasoningStream({
  text,
  height = 88,
  className,
}: {
  text: string;
  height?: number;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const scrollRef = useRef<HTMLDivElement>(null);
  const copyRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (reduced) return;
    const scroll = scrollRef.current;
    const copy = copyRef.current;
    if (!scroll || !copy) return;

    let offset = 0;
    let alive = true;
    let t1 = 0;
    let t2 = 0;

    const step = () => {
      if (!alive) return;
      t1 = window.setTimeout(() => {
        if (!alive || !scrollRef.current || !copyRef.current) return;
        const copyH = copyRef.current.offsetHeight;
        if (copyH <= height) return;
        const lineH = parseFloat(getComputedStyle(copyRef.current).lineHeight) || 18;
        offset += lineH * 2;
        scrollRef.current.style.transition = "transform var(--reason-step) var(--reason-ease)";
        scrollRef.current.style.transform = `translateY(${-offset}px)`;
        t2 = window.setTimeout(() => {
          if (!alive || !scrollRef.current || !copyRef.current) return;
          const h = copyRef.current.offsetHeight;
          if (offset >= h && h > 0) {
            offset -= h;
            scrollRef.current.style.transition = "none";
            scrollRef.current.style.transform = `translateY(${-offset}px)`;
            void scrollRef.current.offsetWidth;
          }
          step();
        }, 530);
      }, 900);
    };

    step();
    return () => {
      alive = false;
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
  }, [text, height, reduced]);

  return (
    <div
      className={cn(
        "t-reason w-full rounded-[var(--radius)] border border-[var(--border)]/80 bg-[var(--surface)]/70 px-3",
        className,
      )}
      style={{ height }}
    >
      <div className="t-reason-viewport px-3 py-2">
        <div ref={scrollRef} className="t-reason-scroll px-3">
          <div
            ref={copyRef}
            className="t-reason-text pb-4 font-mono text-[11.5px] leading-[1.6] whitespace-pre-wrap text-[var(--muted)]"
          >
            {text}
          </div>
          {!reduced ? (
            <div
              aria-hidden="true"
              className="t-reason-text pb-4 font-mono text-[11.5px] leading-[1.6] whitespace-pre-wrap text-[var(--muted)]"
            >
              {text}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

/** Streaming Text (30-streaming-text.md): words resolve cleanly through opacity + subtle cross-blur. */
export function TransitionsStreamingText({
  text,
  streaming = true,
  className,
}: {
  text: string;
  streaming?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const words = useMemo(() => text.split(/(\s+)/).filter(Boolean), [text]);
  const [revealed, setRevealed] = useState(() => (reduced || !streaming ? words.length : 0));

  useEffect(() => {
    if (reduced || !streaming) {
      setRevealed(words.length);
      return;
    }
    if (revealed >= words.length) return;
    const id = window.setTimeout(() => {
      setRevealed((r) => Math.min(words.length, r + 2));
    }, 45);
    return () => window.clearTimeout(id);
  }, [words.length, revealed, streaming, reduced]);

  return (
    <div className={cn("t-stream text-[14.5px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]", className)}>
      {words.map((token, idx) =>
        /^\s+$/.test(token) ? (
          <span key={idx}>{token}</span>
        ) : (
          <span
            key={idx}
            className={cn("t-stream-w", (reduced || idx < revealed) && "is-in")}
          >
            {token}
          </span>
        ),
      )}
    </div>
  );
}
