"use client";

import { useMemo } from "react";
import { motion, useReducedMotion } from "motion/react";
import { cn } from "@/lib/utils";

/**
 * UiArc-inspired precision Usage Meter for Zenko Dashboard.
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens (`--accent`, `--fg`, `--muted`, `--border`)
 * with animated arc sweep, tabular numbers, and breakdown segments.
 */

export interface UsageMeterSegment {
  id: string;
  label: string;
  valueLabel: string;
  pct: number;
  hint?: string;
}

export function UiArcUsageMeter({
  title = "Runtime & Budget Usage",
  subtitle = "Live daily spend, KV prompt cache efficiency & memory headroom",
  primaryValue,
  primaryCaption,
  primaryPct,
  segments,
  compact = false,
  className,
}: {
  title?: string;
  subtitle?: string;
  primaryValue: string;
  primaryCaption: string;
  primaryPct: number;
  segments: readonly UsageMeterSegment[];
  compact?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const clamped = Math.max(0, Math.min(100, Number.isFinite(primaryPct) ? primaryPct : 0));

  // 220-degree precision arc gauge geometry
  const size = compact ? 132 : 164;
  const stroke = compact ? 9 : 11;
  const r = (size - stroke) / 2;
  const cx = size / 2;
  const cy = size / 2;
  const startAngle = 160;
  const sweepAngle = 220;

  const arcPath = useMemo(() => {
    const toRad = (deg: number) => (deg * Math.PI) / 180;
    const x1 = cx + r * Math.cos(toRad(startAngle));
    const y1 = cy + r * Math.sin(toRad(startAngle));
    const x2 = cx + r * Math.cos(toRad(startAngle + sweepAngle));
    const y2 = cy + r * Math.sin(toRad(startAngle + sweepAngle));
    return `M ${x1} ${y1} A ${r} ${r} 0 1 1 ${x2} ${y2}`;
  }, [cx, cy, r]);

  const arcLength = (2 * Math.PI * r * sweepAngle) / 360;
  const dashOffset = arcLength * (1 - clamped / 100);

  return (
    <div className={cn("z-surface-card flex flex-col gap-3", compact && "!p-3", className)}>
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className={cn("font-semibold text-[var(--fg)]", compact ? "text-[12.5px]" : "text-[14px]")}>
            {title}
          </h2>
          {!compact && subtitle ? (
            <p className="font-mono text-[11px] text-[var(--muted)]">{subtitle}</p>
          ) : null}
        </div>
        <span
          className="shrink-0 rounded-full border px-2 py-0.5 font-mono text-[10px] tabular-nums"
          style={{
            color: "var(--accent)",
            borderColor: "color-mix(in srgb, var(--accent) 40%, var(--border))",
            backgroundColor: "color-mix(in srgb, var(--accent) 9%, transparent)",
          }}
        >
          {Math.round(clamped)}% used
        </span>
      </div>

      <div
        className={cn(
          "grid items-center gap-4",
          compact ? "grid-cols-[124px_1fr]" : "grid-cols-1 sm:grid-cols-[176px_1fr]",
        )}
      >
        {/* Precision Arc Dial */}
        <div className="relative mx-auto flex items-center justify-center" style={{ width: size, height: size * 0.82 }}>
          <svg
            width={size}
            height={size}
            viewBox={`0 0 ${size} ${size}`}
            className="overflow-visible"
            aria-label={`${title}: ${primaryValue} (${Math.round(clamped)}%)`}
          >
            <path
              d={arcPath}
              fill="none"
              stroke="var(--border)"
              strokeWidth={stroke}
              strokeLinecap="round"
            />
            <motion.path
              d={arcPath}
              fill="none"
              stroke="var(--accent)"
              strokeWidth={stroke}
              strokeLinecap="round"
              strokeDasharray={arcLength}
              initial={{ strokeDashoffset: reduced ? dashOffset : arcLength }}
              animate={{ strokeDashoffset: dashOffset }}
              transition={
                reduced
                  ? { duration: 0 }
                  : { type: "spring", stiffness: 120, damping: 22, mass: 0.9 }
              }
            />
          </svg>
          <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pt-3 text-center">
            <span
              className={cn(
                "font-mono font-semibold tracking-tight tabular-nums text-[var(--fg)]",
                compact ? "text-[16px]" : "text-[20px]",
              )}
            >
              {primaryValue}
            </span>
            <span className="mt-0.5 font-mono text-[10px] text-[var(--muted)]">
              {primaryCaption}
            </span>
          </div>
        </div>

        {/* Segmented Telemetry Breakdown */}
        <div className="flex flex-col gap-2.5">
          {segments.map((seg, idx) => {
            const p = Math.max(0, Math.min(100, Number.isFinite(seg.pct) ? seg.pct : 0));
            return (
              <div key={seg.id} className="flex flex-col gap-1">
                <div className="flex items-center justify-between gap-2 font-mono text-[11px]">
                  <span className="truncate text-[var(--fg)]/88">{seg.label}</span>
                  <span className="shrink-0 tabular-nums text-[var(--muted)]">
                    <strong className="font-medium text-[var(--fg)]">{seg.valueLabel}</strong>
                    {seg.hint ? ` · ${seg.hint}` : ""}
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--border)]/80">
                  <motion.div
                    className="h-full rounded-full"
                    style={{
                      backgroundColor:
                        idx === 0
                          ? "var(--accent)"
                          : idx === 1
                            ? "color-mix(in srgb, var(--accent) 72%, var(--fg))"
                            : "color-mix(in srgb, var(--fg) 56%, var(--muted))",
                    }}
                    initial={{ width: reduced ? `${p}%` : "0%" }}
                    animate={{ width: `${p}%` }}
                    transition={
                      reduced
                        ? { duration: 0 }
                        : { duration: 0.45, delay: idx * 0.05, ease: [0.22, 1, 0.36, 1] }
                    }
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
