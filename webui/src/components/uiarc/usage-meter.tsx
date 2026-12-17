"use client";

import { useMemo } from "react";
import { motion, useReducedMotion } from "motion/react";
import { Activity, Cpu, Gauge, Layers, Sparkles } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * Compact Precision Telemetry Instrument for Zenko Dashboard ("Runtime & Budget Usage").
 * Strictly adheres to Zenko's 60/30/10 CSS theme tokens (`--accent`, `--fg`, `--muted`,
 * `--border`, `--surface`, `--card`) with a tight ticked arc gauge, flat hairline-divided
 * metric rows (no nested box-in-box clutter or vertical whitespace bloat), and a compact
 * horizontal runtime footer strip.
 */

export interface UsageMeterSegment {
  id: string;
  label: string;
  valueLabel: string;
  pct: number;
  hint?: string;
}

export interface UsageSummaryPill {
  label: string;
  value: string;
}

const SEGMENT_ICON_MAP = {
  spend: Activity,
  kv_cache: Sparkles,
  memory_rss: Cpu,
  skills: Layers,
} as const;

export function UiArcUsageMeter({
  title = "Runtime & Budget Usage",
  subtitle = "Daily spend cap, KV prompt reuse & daemon memory headroom",
  primaryValue,
  primaryCaption,
  primaryPct,
  secondaryBadge,
  segments,
  summaryPills,
  compact = false,
  className,
}: {
  title?: string;
  subtitle?: string;
  primaryValue: string;
  primaryCaption: string;
  primaryPct: number;
  secondaryBadge?: string;
  segments: readonly UsageMeterSegment[];
  summaryPills?: readonly UsageSummaryPill[];
  compact?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  const clamped = Math.max(0, Math.min(100, Number.isFinite(primaryPct) ? primaryPct : 0));

  const size = compact ? 118 : 144;
  const stroke = compact ? 8 : 10;
  const r = (size - stroke) / 2 - 4;
  const cx = size / 2;
  const cy = size / 2;
  const startAngle = 160;
  const sweepAngle = 220;

  const { arcPath, ticks } = useMemo(() => {
    const toRad = (deg: number) => (deg * Math.PI) / 180;
    const x1 = cx + r * Math.cos(toRad(startAngle));
    const y1 = cy + r * Math.sin(toRad(startAngle));
    const x2 = cx + r * Math.cos(toRad(startAngle + sweepAngle));
    const y2 = cy + r * Math.sin(toRad(startAngle + sweepAngle));
    const path = `M ${x1} ${y1} A ${r} ${r} 0 1 1 ${x2} ${y2}`;

    const tickCount = 24;
    const tickList = Array.from({ length: tickCount + 1 }, (_, i) => {
      const ratio = i / tickCount;
      const deg = startAngle + ratio * sweepAngle;
      const rad = toRad(deg);
      const major = i % 6 === 0;
      const innerR = r - stroke / 2 - (major ? 6 : 3.5);
      const outerR = r - stroke / 2 - 1.5;
      return {
        i,
        major,
        active: ratio * 100 <= clamped + 0.5,
        x1: cx + innerR * Math.cos(rad),
        y1: cy + innerR * Math.sin(rad),
        x2: cx + outerR * Math.cos(rad),
        y2: cy + outerR * Math.sin(rad),
      };
    });
    return { arcPath: path, ticks: tickList };
  }, [cx, cy, r, stroke, clamped]);

  const arcLength = (2 * Math.PI * r * sweepAngle) / 360;
  const dashOffset = arcLength * (1 - clamped / 100);
  const headroomPct = Math.max(0, 100 - clamped);

  return (
    <div
      data-slot="runtime-budget-cockpit"
      className={cn("z-surface-card flex flex-col gap-3.5", compact && "!p-3 gap-2.5", className)}
    >
      {/* Header */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2.5">
          <span
            className="flex size-7 shrink-0 items-center justify-center rounded-[8px] border"
            style={{
              color: "var(--accent)",
              borderColor: "color-mix(in srgb, var(--accent) 34%, var(--border))",
              backgroundColor: "color-mix(in srgb, var(--accent) 10%, var(--surface))",
            }}
          >
            <Gauge size={14} />
          </span>
          <div className="min-w-0">
            <h2 className={cn("truncate font-semibold text-[var(--fg)]", compact ? "text-[12.5px]" : "text-[14px]")}>
              {title}
            </h2>
            {!compact && subtitle ? (
              <p className="truncate font-mono text-[11px] text-[var(--muted)]">{subtitle}</p>
            ) : null}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {secondaryBadge ? (
            <span className="hidden rounded-full border border-[var(--border)] bg-[var(--surface)]/80 px-2 py-0.5 font-mono text-[10px] tabular-nums text-[var(--muted)] sm:inline-flex">
              {secondaryBadge}
            </span>
          ) : null}
          <span
            className="rounded-full border px-2 py-0.5 font-mono text-[10px] tabular-nums"
            style={{
              color: "var(--accent)",
              borderColor: "color-mix(in srgb, var(--accent) 38%, var(--border))",
              backgroundColor: "color-mix(in srgb, var(--accent) 9%, transparent)",
            }}
          >
            {Math.round(clamped)}% used
          </span>
        </div>
      </div>

      {/* Main Split Telemetry: Frameless Precision Dial + Dense Hairline-Divided Metric Stack */}
      <div
        className={cn(
          "grid items-center gap-3.5",
          compact ? "grid-cols-[120px_1fr]" : "grid-cols-1 sm:grid-cols-[152px_1fr]",
        )}
      >
        {/* Frameless Ticked Arc Dial */}
        <div className="flex flex-col items-center justify-center py-0.5">
          <div className="relative flex items-center justify-center" style={{ width: size, height: size * 0.74 }}>
            <svg
              width={size}
              height={size}
              viewBox={`0 0 ${size} ${size}`}
              className="overflow-visible"
              aria-label={`${title}: ${primaryValue} (${Math.round(clamped)}%)`}
            >
              {ticks.map((t) => (
                <line
                  key={t.i}
                  x1={t.x1}
                  y1={t.y1}
                  x2={t.x2}
                  y2={t.y2}
                  stroke={t.active ? "var(--accent)" : "var(--border)"}
                  strokeWidth={t.major ? 1.35 : 0.85}
                  strokeLinecap="round"
                  opacity={t.active ? 0.9 : 0.6}
                />
              ))}
              <path
                d={arcPath}
                fill="none"
                stroke="color-mix(in srgb, var(--border) 90%, transparent)"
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
            <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pt-5 text-center">
              <span
                className={cn(
                  "font-mono font-semibold tracking-tight tabular-nums text-[var(--fg)]",
                  compact ? "text-[15px]" : "text-[19px]",
                )}
              >
                {primaryValue}
              </span>
              <span className="mt-0.5 max-w-[110px] truncate font-mono text-[9.5px] text-[var(--muted)]">
                {primaryCaption}
              </span>
            </div>
          </div>
          {!compact ? (
            <div className="mt-1 inline-flex items-center gap-1.5 rounded-full border border-[var(--border)]/70 bg-[var(--surface)]/55 px-2.5 py-0.5 font-mono text-[10px] text-[var(--muted)]">
              <span>Headroom</span>
              <span className="font-semibold tabular-nums text-[var(--fg)]">
                {headroomPct.toFixed(0)}%
              </span>
            </div>
          ) : null}
        </div>

        {/* Dense Hairline-Divided Metric Stack */}
        <div className="divide-y divide-[var(--border)]/50 overflow-hidden rounded-[10px] border border-[var(--border)]/70 bg-[var(--surface)]/45">
          {segments.map((seg, idx) => {
            const p = Math.max(0, Math.min(100, Number.isFinite(seg.pct) ? seg.pct : 0));
            const SegIcon = SEGMENT_ICON_MAP[seg.id as keyof typeof SEGMENT_ICON_MAP] ?? Gauge;
            const barColor =
              idx === 0
                ? "var(--accent)"
                : idx === 1
                  ? "color-mix(in srgb, var(--accent) 72%, var(--fg))"
                  : "color-mix(in srgb, var(--fg) 58%, var(--muted))";
            return (
              <div
                key={seg.id}
                className={cn("flex flex-col gap-1.5", compact ? "px-2.5 py-1.5" : "px-3 py-2")}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium text-[var(--fg)]/88">
                    <SegIcon
                      size={12}
                      className="shrink-0"
                      style={{ color: idx < 2 ? "var(--accent)" : "var(--muted)" }}
                    />
                    <span className="truncate">{seg.label}</span>
                  </span>
                  <div className="flex shrink-0 items-baseline gap-1.5 font-mono">
                    <span className="text-[12px] font-semibold tabular-nums text-[var(--fg)]">
                      {seg.valueLabel}
                    </span>
                    {seg.hint && !compact ? (
                      <span className="text-[10px] text-[var(--muted)]">/ {seg.hint}</span>
                    ) : null}
                    <span className="w-8 text-right text-[10px] tabular-nums text-[var(--muted)]">
                      {Math.round(p)}%
                    </span>
                  </div>
                </div>
                <div className="h-1 w-full overflow-hidden rounded-full bg-[var(--border)]/65">
                  <motion.div
                    className="h-full rounded-full"
                    style={{ backgroundColor: barColor }}
                    initial={reduced ? false : { width: 0 }}
                    animate={{ width: `${p > 0 ? Math.max(2, p) : 0}%` }}
                    transition={
                      reduced
                        ? { duration: 0 }
                        : { duration: 0.36, delay: idx * 0.04, ease: [0.22, 1, 0.36, 1] }
                    }
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Compact Horizontal Hairline Footer Strip */}
      {!compact && summaryPills && summaryPills.length > 0 ? (
        <div className="grid grid-cols-2 divide-y divide-[var(--border)]/50 overflow-hidden rounded-[9px] border border-[var(--border)]/65 bg-[var(--surface)]/40 font-mono sm:grid-cols-4 sm:divide-x sm:divide-y-0">
          {summaryPills.map((pill) => (
            <div key={pill.label} className="flex items-center justify-between gap-2 px-3 py-2 sm:flex-col sm:items-start sm:gap-0.5">
              <span className="text-[9.5px] uppercase tracking-wider text-[var(--muted)]">
                {pill.label}
              </span>
              <span className="truncate text-[12px] font-semibold tabular-nums text-[var(--fg)]">
                {pill.value}
              </span>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}
