"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { Brain, ChevronDown } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { CompactScrollOverlay } from "@/components/ui/CompactScrollThumb";
import { cn } from "@/lib/utils";
import { renderThoughtInline } from "@/lib/thought-format";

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

export type ThinkingSwapStyle = "blur_vertical" | "slide_horizontal" | "focus_scale" | "word_flip";

/** Thinking States (28-thinking-states.md): shimmers current state & swaps smoothly through blur/slide/scale/flip. */
export function TransitionsThinkingStates({
  label,
  states,
  elapsedLabel,
  showBuiltInLoader = false,
  transitionStyle = "blur_vertical",
  className,
}: {
  label: string;
  states?: readonly string[];
  elapsedLabel?: string;
  showBuiltInLoader?: boolean;
  transitionStyle?: ThinkingSwapStyle;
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
      <span className="t-think text-left font-medium" data-swap-style={transitionStyle} role="status">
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

/**
 * Reasoning Stream (29-reasoning-stream.md): single-copy smooth masked viewport
 * while streaming (no duplicated text copies or jerky infinite looping), collapsing
 * cleanly to a calm disclosure button once complete.
 */
export function TransitionsReasoningStream({
  text,
  streaming = false,
  title,
  durationLabel,
  headerNode,
  defaultOpen,
  autoOpenOnStream = true,
  open: controlledOpen,
  onOpenChange,
  hideHeader = false,
  flush = false,
  hideIcon = false,
  height = 104,
  className,
}: {
  text: string;
  streaming?: boolean;
  title?: string;
  durationLabel?: string;
  headerNode?: React.ReactNode;
  defaultOpen?: boolean;
  autoOpenOnStream?: boolean;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  hideHeader?: boolean;
  flush?: boolean;
  hideIcon?: boolean;
  height?: number;
  className?: string;
}) {
  const reduce = useReducedMotion() ?? false;
  const scrollRef = useRef<HTMLDivElement>(null);
  const contentRef = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);
  const [localOpen, setLocalOpen] = useState<boolean>(
    defaultOpen !== undefined ? defaultOpen : autoOpenOnStream && streaming,
  );
  const open = controlledOpen !== undefined ? controlledOpen : localOpen;
  const toggleOpen = () => {
    const next = !open;
    if (controlledOpen === undefined) setLocalOpen(next);
    onOpenChange?.(next);
  };

  useEffect(() => {
    if (controlledOpen !== undefined) return;
    if (streaming && autoOpenOnStream) setLocalOpen(true);
    else if (!streaming && defaultOpen === undefined) setLocalOpen(false);
  }, [streaming, defaultOpen, autoOpenOnStream, controlledOpen]);

  useEffect(() => {
    if (!open || !streaming) return;
    const el = scrollRef.current;
    if (!el || !pinnedRef.current) return;
    el.scrollTop = el.scrollHeight;
    const raf = window.requestAnimationFrame(() => {
      if (scrollRef.current && pinnedRef.current) {
        scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
      }
    });
    return () => window.cancelAnimationFrame(raf);
  }, [text, open, streaming]);

  useEffect(() => {
    if (!open || !streaming || typeof ResizeObserver === "undefined") return;
    const inner = contentRef.current;
    if (!inner) return;
    const ro = new ResizeObserver(() => {
      const el = scrollRef.current;
      if (el && pinnedRef.current) {
        el.scrollTop = el.scrollHeight;
      }
    });
    ro.observe(inner);
    return () => ro.disconnect();
  }, [open, streaming]);

  const heading = title ?? (streaming ? "Thinking" : "Thought process");
  const hasBody = text.trim().length > 0;

  if (hideHeader && !hasBody) {
    return null;
  }

  return (
    <div
      data-slot="transitions-reasoning-stream"
      data-streaming={streaming ? "true" : undefined}
      data-scrollable="true"
      data-flush={flush ? "true" : undefined}
      data-external-header={hideHeader ? "true" : undefined}
      className={cn(
        hideHeader || flush
          ? "w-full min-w-0 overflow-hidden"
          : "w-full min-w-0 overflow-hidden rounded-[var(--radius)] border border-[var(--border)]/75 bg-[var(--surface)]/65",
        className,
      )}
    >
      {!hideHeader ? (
        <button
          type="button"
          onClick={toggleOpen}
          aria-expanded={open}
          className={cn(
            "flex w-full cursor-pointer items-center justify-between gap-2 text-left transition-colors",
            flush
              ? "px-0 py-0.5 text-[13px] leading-5 text-[var(--muted)] hover:text-[var(--fg)]"
              : "px-3 py-1.5 text-[12.5px] hover:bg-[var(--card)]/65",
          )}
        >
          {headerNode ? (
            <span className="min-w-0 flex-1">{headerNode}</span>
          ) : (
            <span className="inline-flex min-w-0 items-center gap-2">
              {!hideIcon ? (
                <Brain
                  aria-hidden="true"
                  className={cn(
                    "size-3.5 shrink-0",
                    streaming ? "animate-pulse text-[var(--accent)]" : "text-[var(--muted)]",
                  )}
                />
              ) : null}
              <span className={cn("truncate", flush ? "font-normal" : "font-medium", streaming ? "text-[var(--fg)]" : "text-[var(--muted)]")}>
                {heading}
              </span>
              {durationLabel ? (
                <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--muted)]/75">
                  {durationLabel}
                </span>
              ) : null}
            </span>
          )}
          <ChevronDown
            aria-hidden="true"
            className={cn(
              "size-3.5 shrink-0 text-[var(--muted)]/75 transition-transform duration-200",
              open && "rotate-180",
            )}
          />
        </button>
      ) : null}

      <AnimatePresence initial={false}>
        {open && hasBody ? (
          <motion.div
            key="transitions-reasoning-body"
            initial={reduce ? false : { opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={reduce ? { opacity: 0 } : { opacity: 0, height: 0 }}
            transition={{
              height: { duration: reduce ? 0 : 0.24, ease: [0.22, 1, 0.36, 1] },
              opacity: { duration: reduce ? 0 : 0.18, ease: [0.22, 1, 0.36, 1] },
            }}
            className="overflow-hidden will-change-[height,opacity]"
          >
            <div className={cn("relative", hideHeader || flush ? "py-1 pl-1" : "px-3 pb-2 pt-0.5")}>
              <div
                ref={scrollRef}
                onScroll={() => {
                  const el = scrollRef.current;
                  if (!el) return;
                  pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 24;
                }}
                data-slot="transitions-reasoning-scroll"
                data-visible-lines="5"
                className="scrollbar-hide overflow-y-auto border-l border-[var(--accent)]/45 pl-2.5 pr-3 pb-2 font-mono text-[11.5px] leading-[1.6] whitespace-pre-wrap text-[var(--muted)]"
                style={{
                  minHeight: streaming ? 68 : undefined,
                  maxHeight: height,
                  maskImage:
                    "linear-gradient(to bottom, transparent 0px, black 10px, black calc(100% - 6px), transparent 100%)",
                  WebkitMaskImage:
                    "linear-gradient(to bottom, transparent 0px, black 10px, black calc(100% - 6px), transparent 100%)",
                }}
              >
                <div ref={contentRef} className="min-w-0">
                  {renderThoughtInline(text)}
                </div>
              </div>
              <CompactScrollOverlay
                targetRef={scrollRef}
                minThumbPx={10}
                maxThumbPx={18}
                insetPx={6}
                chatScoped={true}
              />
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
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
