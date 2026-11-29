"use client";

import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { cn } from "@/lib/utils";

/**
 * Web-native Dissolve TaskCheck adapted for React 19 + Motion + Tailwind CSS v4.
 * Preserves the signature micro-interaction: spring-filled box, 220ms SVG path-drawn
 * checkmark, animated strike-through sweep across text, muted transition, click-to-undo
 * before settle, and optional dust-dissolve particle collapse strictly using theme tokens.
 */

const BOX_SPRING = { type: "spring", stiffness: 520, damping: 24, mass: 0.7 } as const;
const DUST_PARTICLES = [
  { x: 18, y: -10, s: 2.5, d: 0 },
  { x: 42, y: -14, s: 2, d: 0.03 },
  { x: 68, y: 8, s: 2.5, d: 0.06 },
  { x: 96, y: -8, s: 2, d: 0.09 },
  { x: 128, y: 10, s: 3, d: 0.12 },
  { x: 160, y: -12, s: 2, d: 0.15 },
  { x: 194, y: 6, s: 2.5, d: 0.18 },
] as const;

export interface DissolveTaskCheckProps {
  label: string;
  description?: string;
  checked: boolean;
  active?: boolean;
  failed?: boolean;
  after?: "move" | "dissolve" | "none";
  settleDelayMs?: number;
  interactive?: boolean;
  onCheckedChange?: (checked: boolean) => void;
  onSettled?: () => void;
  className?: string;
}

export function TaskCheck({
  label,
  description,
  checked,
  active = false,
  failed = false,
  after = "move",
  settleDelayMs = 900,
  interactive = false,
  onCheckedChange,
  onSettled,
  className,
}: DissolveTaskCheckProps) {
  const reduced = useReducedMotion() === true;
  const [dissolving, setDissolving] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (!checked || after === "none") {
      setDissolving(false);
      return;
    }
    if (after === "dissolve" && onSettled) {
      timerRef.current = window.setTimeout(() => {
        setDissolving(true);
        timerRef.current = window.setTimeout(() => onSettled(), reduced ? 0 : 420);
      }, settleDelayMs);
    } else if (after === "move" && onSettled) {
      timerRef.current = window.setTimeout(() => onSettled(), settleDelayMs);
    }
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [checked, after, settleDelayMs, onSettled, reduced]);

  const handleToggle = () => {
    if (!interactive && !onCheckedChange) return;
    if (dissolving) setDissolving(false);
    onCheckedChange?.(!checked);
  };

  return (
    <motion.div
      layout={!reduced}
      initial={false}
      animate={
        dissolving
          ? { opacity: 0, filter: "blur(4px)", x: 10, height: 0, marginBottom: 0 }
          : { opacity: 1, filter: "blur(0px)", x: 0, height: "auto" }
      }
      transition={{ duration: reduced ? 0 : 0.36, ease: [0.22, 1, 0.36, 1] }}
      className={cn(
        "relative flex items-start gap-2.5 overflow-hidden rounded-[var(--radius-sm)] px-2 py-1.5 transition-colors",
        (interactive || onCheckedChange) && "cursor-pointer hover:bg-[var(--card)]/65",
        active && !checked && "bg-[var(--card)]/55",
        className,
      )}
      role={interactive || onCheckedChange ? "checkbox" : undefined}
      aria-checked={interactive || onCheckedChange ? checked : undefined}
      tabIndex={interactive || onCheckedChange ? 0 : undefined}
      onClick={handleToggle}
      onKeyDown={(e) => {
        if ((interactive || onCheckedChange) && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          handleToggle();
        }
      }}
    >
      {/* Spring checkbox + 220ms SVG drawn checkmark */}
      <motion.span
        animate={{
          scale: checked ? [1, 1.14, 1] : 1,
          backgroundColor: checked
            ? "var(--accent)"
            : failed
              ? "color-mix(in srgb, var(--destructive) 16%, transparent)"
              : "transparent",
          borderColor: checked
            ? "var(--accent)"
            : active
              ? "var(--accent)"
              : failed
                ? "var(--destructive)"
                : "var(--border)",
        }}
        transition={reduced ? { duration: 0 } : BOX_SPRING}
        className="mt-0.5 relative grid size-4 shrink-0 place-items-center rounded-[5px] border-[1.5px]"
      >
        <svg viewBox="0 0 16 16" className="size-3 overflow-visible" fill="none" aria-hidden>
          <motion.path
            d="M3.2 8.4 L6.5 11.6 L12.8 4.6"
            stroke="var(--primary-fg)"
            strokeWidth="2.1"
            strokeLinecap="round"
            strokeLinejoin="round"
            initial={false}
            animate={{ pathLength: checked ? 1 : 0, opacity: checked ? 1 : 0 }}
            transition={{ duration: reduced ? 0 : 0.22, ease: [0.22, 1, 0.36, 1] }}
          />
        </svg>
        {active && !checked && !failed ? (
          <motion.span
            aria-hidden
            className="absolute inset-0 rounded-[4px] border border-[var(--accent)]"
            animate={reduced ? undefined : { opacity: [0.35, 1, 0.35] }}
            transition={{ duration: 1.4, repeat: Infinity, ease: "easeInOut" }}
          />
        ) : null}
      </motion.span>

      {/* Text + animated strike-through sweep */}
      <div className="min-w-0 flex-1">
        <span
          className={cn(
            "relative inline-block text-[12.5px] leading-snug transition-colors duration-200",
            checked
              ? "text-[var(--muted)]"
              : failed
                ? "font-medium text-[var(--destructive)]"
                : active
                  ? "font-medium text-[var(--fg)]"
                  : "text-[var(--fg)]/88",
          )}
        >
          {label}
          <motion.span
            aria-hidden
            initial={false}
            animate={{ scaleX: checked ? 1 : 0, opacity: checked ? 0.72 : 0 }}
            transition={{ duration: reduced ? 0 : 0.26, delay: checked && !reduced ? 0.08 : 0 }}
            className="pointer-events-none absolute left-0 right-0 top-1/2 h-[1.25px] origin-left -translate-y-1/2 rounded-full bg-[var(--muted)]"
          />
        </span>
        {description ? (
          <p className="mt-0.5 truncate font-mono text-[10.5px] text-[var(--muted)]/85">
            {description}
          </p>
        ) : null}
      </div>

      {/* Subtle dust particles when dissolving */}
      <AnimatePresence>
        {dissolving && !reduced
          ? DUST_PARTICLES.map((p, idx) => (
              <motion.span
                key={idx}
                aria-hidden
                initial={{ opacity: 0.75, x: p.x, y: 10, scale: 1 }}
                animate={{ opacity: 0, x: p.x + 22, y: 10 + p.y, scale: 0.2 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.36, delay: p.d, ease: "easeOut" }}
                className="pointer-events-none absolute left-6 top-1 rounded-full bg-[var(--accent)]/60"
                style={{ width: p.s, height: p.s }}
              />
            ))
          : null}
      </AnimatePresence>
    </motion.div>
  );
}

export interface DissolveTaskListItem {
  id: string;
  text: string;
  status: "pending" | "active" | "done" | "failed" | "cancelled";
  description?: string;
}

export function DissolveTaskList({
  title,
  items,
  interactive = false,
  className,
}: {
  title?: string;
  items: readonly DissolveTaskListItem[];
  interactive?: boolean;
  className?: string;
}) {
  const [localDone, setLocalDone] = useState<Record<string, boolean>>({});
  const doneCount = items.filter((i) => (localDone[i.id] ?? (i.status === "done"))).length;

  return (
    <div
      className={cn(
        "w-full rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/85 p-3",
        className,
      )}
    >
      {title ? (
        <div className="mb-2 flex items-center justify-between gap-2 px-1">
          <span className="truncate text-[12.5px] font-medium text-[var(--fg)]">{title}</span>
          <span className="shrink-0 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
            {doneCount}/{items.length}
          </span>
        </div>
      ) : null}
      <div className="flex flex-col gap-0.5">
        {items.map((item) => {
          const isChecked = localDone[item.id] ?? item.status === "done";
          return (
            <TaskCheck
              key={item.id}
              label={item.text}
              description={item.description}
              checked={isChecked}
              active={item.status === "active"}
              failed={item.status === "failed"}
              after="none"
              interactive={interactive}
              onCheckedChange={
                interactive
                  ? (next) => setLocalDone((prev) => ({ ...prev, [item.id]: next }))
                  : undefined
              }
            />
          );
        })}
      </div>
    </div>
  );
}
