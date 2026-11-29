"use client";

import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { cn } from "@/lib/utils";

/**
 * Interior TaskSteps — Zero-shift pre-mounted step list with shimmering active label,
 * underdamped spring tick/cross pop, and mono aside metadata.
 * Adapted from https://www.interior.dev/docs/task-steps (MIT) to strictly inherit Zenko's
 * 60/30/10 CSS theme tokens.
 */

const POP = { type: "spring", stiffness: 640, damping: 22, mass: 0.7 } as const;
const CELL = { type: "spring", stiffness: 520, damping: 34, mass: 0.45 } as const;
const STILL = { duration: 0 } as const;

export type TaskStepStatus = "pending" | "active" | "done" | "error";

export type TaskStep = {
  id: string;
  label: string;
  meta?: string;
  /** Optional explicit status override for non-linear DAG tasks. */
  status?: TaskStepStatus;
};

export type UseTaskStepsOptions = {
  steps: TaskStep[];
  current: number;
  failed?: boolean;
};

export function useTaskSteps({ steps, current, failed = false }: UseTaskStepsOptions) {
  const rows = steps.map((step, i) => ({
    ...step,
    status: (step.status ??
      (i < current
        ? "done"
        : i === current && failed
          ? "error"
          : i === current && current < steps.length
            ? "active"
            : "pending")) as TaskStepStatus,
  }));

  const hasError = failed || rows.some((r) => r.status === "error");
  const complete = !hasError && rows.length > 0 && rows.every((r) => r.status === "done");
  const activeIdx = rows.findIndex((r) => r.status === "active");
  const active = activeIdx >= 0 ? rows[activeIdx] : undefined;

  const sentence = hasError
    ? `Failed at ${rows.find((r) => r.status === "error")?.label ?? "step"}`
    : complete
      ? `All ${steps.length} steps complete`
      : active
        ? `${active.label}, step ${activeIdx + 1} of ${steps.length}`
        : "";

  return { rows, complete, failed: hasError, sentence };
}

const Tick = (
  <svg viewBox="0 0 256 256" width="11" height="11" fill="none" aria-hidden>
    <polyline
      points="216 72 104 184 48 128"
      stroke="currentColor"
      strokeWidth="26"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

const Cross = (
  <svg viewBox="0 0 256 256" width="10" height="10" fill="none" aria-hidden>
    <path
      d="M200 56 56 200 M56 56l144 144"
      stroke="currentColor"
      strokeWidth="26"
      strokeLinecap="round"
    />
  </svg>
);

const Arc = ({ spin }: { spin: boolean }) => (
  <motion.svg
    viewBox="0 0 16 16"
    className="size-3"
    aria-hidden
    animate={spin ? { rotate: 360 } : { rotate: 0 }}
    transition={spin ? { duration: 0.8, ease: "linear", repeat: Infinity } : STILL}
  >
    <circle
      cx="8"
      cy="8"
      r="6"
      fill="none"
      stroke="currentColor"
      strokeOpacity="0.25"
      strokeWidth="2"
    />
    <path
      d="M8 2 a6 6 0 0 1 6 6"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
    />
  </motion.svg>
);

export type TaskStepsProps = UseTaskStepsOptions & {
  title?: string;
  label?: string;
  className?: string;
};

export function InteriorTaskSteps({
  steps,
  current,
  failed = false,
  title,
  label = "Task progress",
  className = "",
}: TaskStepsProps) {
  const { rows, complete, failed: isFailed, sentence } = useTaskSteps({
    steps,
    current,
    failed,
  });
  const reduced = useReducedMotion() === true;

  const [spoken, setSpoken] = useState("");
  useEffect(() => {
    if (!sentence) return;
    const t = setTimeout(() => setSpoken(sentence), 500);
    return () => clearTimeout(t);
  }, [sentence]);

  const doneCount = rows.filter((r) => r.status === "done").length;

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
            {doneCount}/{rows.length}
          </span>
        </div>
      ) : null}
      <ol aria-label={label} className="space-y-0.5">
        {rows.map((row) => {
          const tone =
            row.status === "done"
              ? "text-[var(--muted)]"
              : row.status === "active"
                ? "font-medium text-[var(--fg)]"
                : row.status === "error"
                  ? "font-medium text-[var(--destructive)]"
                  : "text-[var(--muted)]/60";

          return (
            <li
              key={row.id}
              aria-current={row.status === "active" ? "step" : undefined}
              className="flex h-7 items-center gap-2.5 px-1"
            >
              <span className="relative grid size-4 shrink-0 place-items-center">
                <AnimatePresence initial={false}>
                  {row.status === "done" ? (
                    <motion.span
                      key="done"
                      className="col-start-1 row-start-1 grid size-4 place-items-center rounded-[5px] text-[var(--accent)]"
                      style={{
                        backgroundColor: "color-mix(in srgb, var(--accent) 16%, transparent)",
                      }}
                      initial={reduced ? { opacity: 0 } : { opacity: 0, scale: 0.4 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, transition: STILL }}
                      transition={reduced ? STILL : POP}
                    >
                      {Tick}
                    </motion.span>
                  ) : row.status === "error" ? (
                    <motion.span
                      key="error"
                      className="col-start-1 row-start-1 grid size-4 place-items-center rounded-[5px] text-[var(--destructive)]"
                      style={{
                        backgroundColor: "color-mix(in srgb, var(--destructive) 14%, transparent)",
                      }}
                      initial={reduced ? { opacity: 0 } : { opacity: 0, scale: 0.4 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, transition: STILL }}
                      transition={reduced ? STILL : POP}
                    >
                      {Cross}
                    </motion.span>
                  ) : row.status === "active" ? (
                    <motion.span
                      key="active"
                      className="col-start-1 row-start-1 text-[var(--accent)]"
                      initial={{ opacity: 0 }}
                      animate={{ opacity: 1 }}
                      exit={{ opacity: 0, transition: STILL }}
                      transition={reduced ? STILL : CELL}
                    >
                      <Arc spin={!reduced} />
                    </motion.span>
                  ) : (
                    <motion.span
                      key="pending"
                      className="col-start-1 row-start-1 size-[5px] rounded-[2px] bg-[var(--border)]"
                      initial={{ opacity: 0 }}
                      animate={{ opacity: 1 }}
                      exit={{ opacity: 0, transition: STILL }}
                      transition={STILL}
                    />
                  )}
                </AnimatePresence>
              </span>

              {row.status === "active" && !reduced ? (
                <motion.span
                  className="min-w-0 flex-1 truncate bg-clip-text text-[12.5px] font-medium text-transparent [background-size:220%_100%]"
                  style={{
                    backgroundImage:
                      "linear-gradient(90deg, var(--muted) 36%, var(--fg) 50%, var(--muted) 64%)",
                  }}
                  animate={{ backgroundPosition: ["120% 0", "-120% 0"] }}
                  transition={{ duration: 1.6, ease: "linear", repeat: Infinity }}
                >
                  {row.label}
                </motion.span>
              ) : (
                <span
                  className={cn(
                    "min-w-0 flex-1 truncate text-[12.5px] transition-colors duration-200",
                    tone,
                  )}
                >
                  {row.label}
                </span>
              )}

              {row.meta ? (
                <span
                  className={cn(
                    "shrink-0 font-mono text-[10.5px] tabular-nums transition-opacity duration-200",
                    row.status === "done" || row.status === "active"
                      ? "text-[var(--muted)] opacity-100"
                      : "opacity-0",
                  )}
                  aria-hidden={row.status !== "done" && row.status !== "active"}
                >
                  {row.meta}
                </span>
              ) : null}
            </li>
          );
        })}
      </ol>
      <span role="status" className="sr-only">
        {spoken}
      </span>
      <span className="sr-only" aria-live={complete || isFailed ? "polite" : "off"}>
        {complete ? "Run complete" : isFailed ? "Run failed" : ""}
      </span>
    </div>
  );
}

export { InteriorTaskSteps as TaskSteps };
