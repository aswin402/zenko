"use client";

import { useMemo } from "react";
import { motion, useReducedMotion } from "motion/react";
import { Activity, Cpu, Gauge, Layers, Sparkles } from "lucide-react";
import { cn } from "@/lib/utils";

/**
 * High-density Runtime & Budget Telemetry Cockpit for Zenko Dashboard.
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens (`--accent`, `--fg`, `--muted`, `--border`, `--surface`, `--card`)
 * with a ticked radial budget gauge, tactile 2×2 metric KPI tiles, proportional resource strip,
 * and live runtime headroom pills — zero wasted whitespace.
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
  subtitle = "Live daily spend, KV prompt cache efficiency & memory headroom",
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

  // 220-degree precision ticked arc gauge geometry
  const size = compact ? 132 : 168;
  const stroke = compact ? 9 : 11;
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
      const innerR = r - stroke / 2 - (major ? 7 : 4);
      const outerR = r - stroke / 2 - 2;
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
      className={cn("z-surface-card flex h-full flex-col justify-between gap-4", compact && "!p-3", className)}
    >
      {/* Top Header */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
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
            <span className="hidden rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-2 py-0.5 font-mono text-[10px] tabular-nums text-[var(--muted)] sm:inline-flex">
              {secondaryBadge}
            </span>
          ) : null}
          <span
            className="rounded-full border px-2 py-0.5 font-mono text-[10px] tabular-nums"
            style={{
              color: "var(--accent)",
              borderColor: "color-mix(in srgb, var(--accent) 40%, var(--border))",
              backgroundColor: "color-mix(in srgb, var(--accent) 9%, transparent)",
            }}
          >
            {Math.round(clamped)}% used
          </span>
        </div>
      </div>

      {/* Main Telemetry Body: Radial Gauge + 2x2 KPI Cards */}
      <div
        className={cn(
          "grid items-center gap-4",
          compact ? "grid-cols-[124px_1fr]" : "grid-cols-1 xl:grid-cols-[182px_1fr]",
        )}
      >
        {/* Precision Ticked Arc Dial */}
        <div
          className="relative mx-auto flex flex-col items-center justify-center rounded-[14px] border border-[var(--border)]/70 bg-[var(--surface)]/55 px-3 py-3"
          style={{ width: compact ? size + 8 : 182 }}
        >
          <div className="relative flex items-center justify-center" style={{ width: size, height: size * 0.78 }}>
            <svg
              width={size}
              height={size}
              viewBox={`0 0 ${size} ${size}`}
              className="overflow-visible"
              aria-label={`${title}: ${primaryValue} (${Math.round(clamped)}%)`}
            >
              {/* Scale ticks */}
              {ticks.map((t) => (
                <line
                  key={t.i}
                  x1={t.x1}
                  y1={t.y1}
                  x2={t.x2}
                  y2={t.y2}
                  stroke={t.active ? "var(--accent)" : "var(--border)"}
                  strokeWidth={t.major ? 1.4 : 0.9}
                  strokeLinecap="round"
                  opacity={t.active ? 0.9 : 0.65}
                />
              ))}
              {/* Track */}
              <path
                d={arcPath}
                fill="none"
                stroke="color-mix(in srgb, var(--border) 90%, transparent)"
                strokeWidth={stroke}
                strokeLinecap="round"
              />
              {/* Active sweep */}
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
            <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center pt-4 text-center">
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

          {!compact ? (
            <div className="mt-1.5 flex w-full items-center justify-between border-t border-[var(--border)]/60 pt-2 font-mono text-[10px] text-[var(--muted)]">
              <span>Headroom</span>
              <span className="font-semibold tabular-nums text-[var(--fg)]">
                {headroomPct.toFixed(0)}% free
              </span>
            </div>
          ) : null}
        </div>

        {/* 2x2 Tactile Telemetry Metric Grid */}
        <div className={cn("grid gap-2.5", compact ? "grid-cols-1" : "grid-cols-1 sm:grid-cols-2")}>
          {segments.map((seg, idx) => {
            const p = Math.max(0, Math.min(100, Number.isFinite(seg.pct) ? seg.pct : 0));
            const SegIcon =
              SEGMENT_ICON_MAP[seg.id as keyof typeof SEGMENT_ICON_MAP] ?? Gauge;
            const segColor =
              idx === 0
                ? "var(--accent)"
                : idx === 1
                  ? "color-mix(in srgb, var(--accent) 72%, var(--fg))"
                  : "color-mix(in srgb, var(--fg) 62%, var(--muted))";
            const totalTicks = 12;
            const litTicks = Math.max(p > 0 ? 1 : 0, Math.round((p / 100) * totalTicks));
            return (
              <div
                key={seg.id}
                className="z-card-item flex flex-col justify-between gap-2 p-3"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex min-w-0 items-center gap-1.5 text-[11px] font-medium text-[var(--muted)]">
                    <SegIcon
                      size={12}
                      className="shrink-0"
                      style={{ color: idx < 2 ? "var(--accent)" : "var(--muted)" }}
                    />
                    <span className="truncate">{seg.label}</span>
                  </span>
                  <span className="shrink-0 font-mono text-[10px] tabular-nums text-[var(--muted)]">
                    {Math.round(p)}%
                  </span>
                </div>

                <div className="flex items-baseline justify-between gap-2 font-mono">
                  <span className="text-[15px] font-semibold tracking-tight tabular-nums text-[var(--fg)]">
                    {seg.valueLabel}
                  </span>
                  {seg.hint ? (
                    <span className="truncate text-[10px] text-[var(--muted)]">
                      {seg.hint}
                    </span>
                  ) : null}
                </div>

                {/* Segmented LED-style Telemetry Bar */}
                <div className="grid grid-cols-12 gap-1" aria-hidden="true">
                  {Array.from({ length: totalTicks }, (_, i) => {
                    const active = i < litTicks;
                    return (
                      <motion.span
                        key={i}
                        className="h-1.5 rounded-[2px]"
                        style={{
                          backgroundColor: active
                            ? segColor
                            : "color-mix(in srgb, var(--border) 85%, transparent)",
                          opacity: active ? 0.92 : 0.45,
                        }}
                        initial={reduced ? false : { scaleY: 0.4, opacity: 0.25 }}
                        animate={{ scaleY: 1, opacity: active ? 0.92 : 0.45 }}
                        transition={
                          reduced
                            ? { duration: 0 }
                            : { duration: 0.28, delay: idx * 0.04 + i * 0.015 }
                        }
                      />
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Bottom Runtime Summary Telemetry Strip */}
      {!compact && summaryPills && summaryPills.length > 0 ? (
        <div className="grid grid-cols-2 gap-2 border-t border-[var(--border)]/65 pt-3 sm:grid-cols-4">
          {summaryPills.map((pill) => (
            <div
              key={pill.label}
              className="flex flex-col gap-0.5 rounded-[9px] border border-[var(--border)]/65 bg-[var(--surface)]/55 px-2.5 py-2 font-mono"
            >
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
