"use client";

import { motion } from "motion/react";
import { AnimatedNumber } from "@/components/orbui/animated-number";
import { useMotion } from "@/lib/motion";
import { cn } from "@/lib/utils";

export type ContextMeterProps = {
  /** Tokens used so far. */
  used: number;
  /** Context window size. */
  total: number;
  label?: string;
  /** Ratio at which the meter turns to warning (default 0.7) and danger (0.9). */
  thresholds?: [warning: number, danger: number];
  className?: string;
};

const compact = (n: number) =>
  n >= 1000 ? `${Math.round(n / 1000)}k` : String(n);

export function ContextMeter({ used, total, label = "Context", thresholds = [0.7, 0.9], className }: ContextMeterProps) {
  const m = useMotion();
  const safeTotal = Math.max(1, total);
  const ratio = Math.min(1, Math.max(0, used / safeTotal));
  const tone = ratio >= thresholds[1] ? "danger" : ratio >= thresholds[0] ? "warning" : "ok";

  return (
    <div
      role="meter"
      data-slot="orbui-context-meter"
      data-tone={tone}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={safeTotal}
      aria-valuenow={used}
      className={cn("inline-flex items-center gap-3 rounded-card border border-card-line bg-card py-2.5 pl-2.5 pr-4 shadow-card", className)}
    >
      <svg viewBox="0 0 40 40" className="size-10 -rotate-90">
        <circle cx="20" cy="20" r="16" fill="none" stroke="var(--meter-track)" strokeWidth="4" />
        <motion.circle
          cx="20"
          cy="20"
          r="16"
          fill="none"
          strokeWidth="4"
          strokeLinecap="round"
          className={cn(
            "[transition:stroke_var(--motion-duration-slow)_var(--motion-ease-out)]",
            tone === "danger" ? "stroke-danger" : tone === "warning" ? "stroke-warning" : "stroke-meter-fill",
          )}
          initial={{ pathLength: 0 }}
          animate={{ pathLength: Math.max(ratio, 0.001) }}
          transition={m.spring("layout")}
        />
      </svg>
      <div className="text-sm">
        <div className="flex items-baseline gap-1 font-medium text-fg">
          <span className="inline-flex items-baseline">
            <AnimatedNumber value={Math.round(ratio * 100)} />
            <span className="text-fg-muted">%</span>
          </span>
          <span className="ml-1 font-normal text-fg-muted">{label}</span>
        </div>
        <div className="mt-0.5 text-xs tabular-nums text-fg-muted">
          {compact(used)} / {compact(safeTotal)} tokens
        </div>
      </div>
    </div>
  );
}
