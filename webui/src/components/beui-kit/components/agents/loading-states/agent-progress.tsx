"use client";
// beui.dev/components/agents/loading-states/agent-progress

import { motion, useReducedMotion } from "motion/react";
import { useEffect, useState } from "react";
import { EASE_IN_OUT } from "@/components/beui-kit/lib/ease";
import { useLocale, useMessages } from "@/components/beui-kit/lib/i18n";
import { cn } from "@/lib/utils";
import { type LoadingStatesMessages, loadingStatesMessages } from "./messages";

const GRID_CELL_IDS = [
  "top-left",
  "top-center",
  "top-right",
  "middle-left",
  "middle-center",
  "middle-right",
  "bottom-left",
  "bottom-center",
  "bottom-right",
] as const;

const PHASE_GRID_PATTERNS: Readonly<
  Record<string, { pattern: string; delays: readonly number[]; duration: number }>
> = {
  thinking: {
    pattern: "diagonal_wave",
    delays: [0, 0.14, 0.28, 0.14, 0.28, 0.42, 0.28, 0.42, 0.56],
    duration: 1.55,
  },
  planning: {
    pattern: "row_scan",
    delays: [0, 0.06, 0.12, 0.34, 0.4, 0.46, 0.68, 0.74, 0.8],
    duration: 1.45,
  },
  searching: {
    pattern: "perimeter_orbit",
    delays: [0, 0.11, 0.22, 0.77, 0.44, 0.33, 0.66, 0.55, 0.44],
    duration: 1.35,
  },
  reading: {
    pattern: "column_sweep",
    delays: [0, 0.3, 0.6, 0.08, 0.38, 0.68, 0.16, 0.46, 0.76],
    duration: 1.5,
  },
  editing: {
    pattern: "center_pulse",
    delays: [0.38, 0.18, 0.38, 0.18, 0, 0.18, 0.38, 0.18, 0.38],
    duration: 1.3,
  },
  running: {
    pattern: "rapid_twinkle",
    delays: [0, 0.44, 0.14, 0.58, 0.24, 0.72, 0.32, 0.84, 0.48],
    duration: 1.15,
  },
  analyzing: {
    pattern: "cross_lattice",
    delays: [0, 0.46, 0.06, 0.4, 0.12, 0.52, 0.08, 0.58, 0.04],
    duration: 1.4,
  },
  working: {
    pattern: "serpentine",
    delays: [0, 0.12, 0.24, 0.6, 0.48, 0.36, 0.72, 0.84, 0.96],
    duration: 1.45,
  },
  writing: {
    pattern: "rising_cascade",
    delays: [0.54, 0.42, 0.3, 0.36, 0.24, 0.14, 0.16, 0.08, 0],
    duration: 1.4,
  },
};

export interface AgentProgressProps {
  /** Verb describing the agent's current activity. */
  label?: string;
  /** Active work phase controlling the 3x3 matrix animation pattern. */
  phase?: string;
  /** Optional cycle speed override in milliseconds. */
  cycleMs?: number;
  /** Render only the animated 3x3 matrix + optional elapsed counter without a text verb. */
  hideLabel?: boolean;
  /** Show or hide the elapsed seconds readout. */
  showElapsed?: boolean;
  /** Controlled elapsed time in seconds. */
  elapsedSeconds?: number;
  /** Starting time for the internal timer, in seconds. */
  initialSeconds?: number;
  /** Whether the internal timer should advance. Ignored when elapsedSeconds is provided. */
  running?: boolean;
  /** Override any built-in string. `{label}` fills `inProgress`. */
  labels?: Partial<LoadingStatesMessages>;
  /** Classes merged onto the root element. */
  className?: string;
}

function formatElapsed(totalSeconds: number, locale?: string) {
  const safeSeconds = Math.max(0, totalSeconds);
  const minutes = Math.floor(safeSeconds / 60);
  const remainder = safeSeconds % 60;

  // Without a locale keep the exact English text so server and client match.
  if (!locale) {
    const seconds = remainder.toFixed(1);
    return minutes > 0 ? `${minutes}m ${seconds}s` : `${seconds}s`;
  }

  const seconds = new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "second",
    unitDisplay: "narrow",
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(remainder);
  if (minutes === 0) return seconds;
  const minuteText = new Intl.NumberFormat(locale, {
    style: "unit",
    unit: "minute",
    unitDisplay: "narrow",
  }).format(minutes);
  return `${minuteText} ${seconds}`;
}

export function AgentProgress({
  label: labelProp,
  phase = "thinking",
  cycleMs,
  hideLabel = false,
  showElapsed = true,
  elapsedSeconds,
  initialSeconds = 0,
  running = true,
  labels,
  className,
}: AgentProgressProps) {
  const t = useMessages("loadingStates", loadingStatesMessages, labels);
  const { locale } = useLocale();
  const label = labelProp ?? t("churning");
  const reduce = useReducedMotion() ?? false;
  const [internalSeconds, setInternalSeconds] = useState(initialSeconds);
  const choreo = PHASE_GRID_PATTERNS[phase] || PHASE_GRID_PATTERNS.thinking;
  const speedScale = cycleMs ? Math.max(0.55, Math.min(1.65, cycleMs / 1200)) : 1;

  useEffect(() => {
    if (elapsedSeconds !== undefined || !running) return;

    const startedAt = performance.now() - initialSeconds * 1000;
    const timer = window.setInterval(() => {
      setInternalSeconds((performance.now() - startedAt) / 1000);
    }, 100);

    return () => window.clearInterval(timer);
  }, [elapsedSeconds, initialSeconds, running]);

  const elapsed = elapsedSeconds ?? internalSeconds;

  return (
    <span
      role="status"
      aria-label={t("inProgress", { label })}
      data-beui-phase={phase}
      data-beui-pattern={choreo.pattern}
      className={cn(
        "inline-flex items-center gap-3 font-mono text-sm text-muted-foreground",
        className,
      )}
    >
      <span
        aria-hidden="true"
        className="grid size-5 shrink-0 grid-cols-3 gap-[2px]"
      >
        {GRID_CELL_IDS.map((id, idx) => (
          <motion.span
            key={`${choreo.pattern}-${id}`}
            className="rounded-[1px] bg-current"
            animate={
              reduce
                ? { opacity: [0.35, 0.8, 0.35] }
                : {
                    opacity: [0.24, 1, 0.24],
                    scale: [0.68, 1.04, 0.68],
                  }
            }
            transition={{
              duration: choreo.duration * speedScale,
              ease: EASE_IN_OUT,
              repeat: Infinity,
              delay: (choreo.delays[idx] ?? 0) * speedScale,
            }}
          />
        ))}
      </span>
      {!hideLabel ? <span className="font-sans font-medium">{label}</span> : null}
      {showElapsed ? (
        <span
          aria-hidden="true"
          className="tabular-nums text-muted-foreground/70"
        >
          {formatElapsed(elapsed, locale)}
        </span>
      ) : null}
    </span>
  );
}
