import { memo } from "react";
import { Brain, Check } from "lucide-react";
import type { ComponentSlots, ReasoningEffort, ThinkingLevelDescriptor } from "@/lib/types";
import { cn } from "@/lib/utils";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/motion/popover";
import { ZenkoTooltip } from "@/components/ui/Tooltip";
import { UiStacksEffortHeat, UiStacksEffortSlider } from "@/components/uistacks";
import { ChatCnReasoningEffort } from "@/components/chatcn";
import { EffortDial } from "@/components/ui/chatcn/effort-dial";
import {
  MagneticTickEffortSlider,
  ThermalFlameEffortSlider,
  TransitionsMagneticEffortSlider,
} from "@/components/chat/EffortSliders";
import { AiCssReasoningEffort } from "@/components/aicss/AiCssKit";

export const FALLBACK_THINKING_LEVELS: readonly ThinkingLevelDescriptor[] = [
  {
    id: "auto",
    effort: null,
    label: "Auto",
    short_label: "Auto",
    tagline: "Adaptive per turn",
    description: "Orchestrator dynamically selects Fast, Balanced, or Deep from task complexity.",
  },
  {
    id: "low",
    effort: "low",
    label: "Fast",
    short_label: "Fast",
    tagline: "Low latency · light thinking",
    description: "Minimal reasoning overhead for quick replies, small edits, and fast iteration.",
  },
  {
    id: "medium",
    effort: "medium",
    label: "Balanced",
    short_label: "Balanced",
    tagline: "Everyday engineering depth",
    description: "Steady multi-step reasoning balancing quality, speed, and token efficiency.",
  },
  {
    id: "high",
    effort: "high",
    label: "Deep",
    short_label: "Deep",
    tagline: "Thorough architectural reasoning",
    description: "Extended thinking depth for multi-file refactors, debugging, and design specs.",
  },
  {
    id: "max",
    effort: "max",
    label: "Max",
    short_label: "Max",
    tagline: "Maximum thinking budget",
    description: "Highest reasoning effort (xhigh/max) and output headroom for hardest tasks.",
  },
];

const DEPTH_BARS: Record<string, number> = {
  auto: 2,
  low: 1,
  medium: 2,
  high: 3,
  max: 4,
};

export function DepthSignalBars({ levelId, active }: { levelId: string; active: boolean }) {
  const filled = DEPTH_BARS[levelId] ?? 2;
  return (
    <span className="inline-flex items-end gap-[2px]" aria-hidden="true">
      {[1, 2, 3, 4].map((n) => (
        <span
          key={n}
          className="w-[2.5px] rounded-full transition-colors"
          style={{
            height: 4 + n * 2,
            backgroundColor:
              n <= filled
                ? active
                  ? "var(--accent)"
                  : "var(--fg)"
                : "var(--border)",
            opacity: n <= filled ? (active ? 1 : 0.72) : 0.7,
          }}
        />
      ))}
    </span>
  );
}

/**
 * Compact inline Model Thinking Depth selector rendered INSIDE the Select Model menu
 * (`Auto` | `Fast` | `Balanced` | `Deep` | `Max`), keeping the composer toolbar uncluttered.
 */
export const ThinkingDepthInlineSection = memo(function ThinkingDepthInlineSection({
  levels = [],
  value = null,
  onChange,
  compact = false,
  selectorStyle = "grid_pills",
  innerClassName,
}: {
  levels?: readonly ThinkingLevelDescriptor[];
  value?: ReasoningEffort | null;
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void;
  compact?: boolean;
  selectorStyle?: ComponentSlots["composer"]["thinking_selector_style"];
  innerClassName?: string;
}) {
  const list = levels.length > 0 ? levels : FALLBACK_THINKING_LEVELS;

  if (selectorStyle === "magnetic_tick_slider") {
    return (
      <MagneticTickEffortSlider
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "thermal_flame_slider") {
    return (
      <ThermalFlameEffortSlider
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "transitions_magnetic_slider") {
    return (
      <TransitionsMagneticEffortSlider
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "chatcn_effort_dial") {
    return (
      <div
        className={cn(
          "flex flex-col gap-1.5",
          compact ? "pt-1.5" : "mt-2 border-t border-[var(--border)] pt-2",
        )}
      >
        <EffortDial
          label="Reasoning Effort"
          value={value ?? "auto"}
          options={list.map((l) => ({ value: l.id, label: l.label, description: l.tagline }))}
          onValueChange={(nextId) => {
            const found = list.find((l) => l.id === nextId);
            void onChange?.(found ? found.effort : null);
          }}
          className={cn("w-full justify-center rounded-xl px-3 py-2", innerClassName)}
        />
      </div>
    );
  }

  if (selectorStyle === "aicss_reasoning_effort") {
    return (
      <AiCssReasoningEffort
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "chatcn_reasoning_effort") {
    return (
      <ChatCnReasoningEffort
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "uistacks_effort_slider") {
    return (
      <UiStacksEffortSlider
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  if (selectorStyle === "uistacks_effort_heat") {
    return (
      <UiStacksEffortHeat
        levels={list}
        value={value}
        onChange={onChange}
        compact={compact}
        innerClassName={innerClassName}
      />
    );
  }

  const activeId = value ?? "auto";
  const current = list.find((l) => l.id === activeId) || list[0];

  return (
    <div
      className={cn(
        "flex flex-col gap-1.5",
        compact ? "pt-1.5" : "mt-2 border-t border-[var(--border)] pt-2",
      )}
    >
      <div className="flex items-center justify-between gap-2 px-1">
        <span className="inline-flex items-center gap-1.5 font-mono text-[10px] font-semibold uppercase tracking-wider text-[var(--muted)]">
          <Brain size={11.5} style={{ color: value ? "var(--accent)" : "var(--muted)" }} />
          <span>Model Thinking</span>
        </span>
        <span className="truncate font-mono text-[10px] text-[var(--muted)]">
          <span className="text-[var(--accent)]">{current.label}</span>
          {!compact && <span className="opacity-75"> · {current.tagline}</span>}
        </span>
      </div>
      <div className="grid grid-cols-5 gap-1">
        {list.map((lvl) => {
          const selected = lvl.id === activeId;
          return (
            <button
              key={lvl.id}
              type="button"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => onChange?.(lvl.effort)}
              title={`${lvl.label} — ${lvl.tagline}`}
              className={cn(
                "flex cursor-pointer flex-col items-center justify-center gap-1 rounded-lg border px-1 py-1.5 text-[10.5px] font-medium transition-colors",
                selected
                  ? "border-[var(--accent)]/55 text-[var(--fg)]"
                  : "border-[var(--border)]/80 bg-[var(--bg)]/60 text-[var(--muted)] hover:border-[var(--muted)]/50 hover:text-[var(--fg)]",
                innerClassName,
              )}
              style={
                selected
                  ? { backgroundColor: "color-mix(in srgb, var(--accent) 13%, var(--card))" }
                  : undefined
              }
            >
              <DepthSignalBars levelId={lvl.id} active={selected} />
              <span className="truncate leading-none">{lvl.short_label}</span>
            </button>
          );
        })}
      </div>
    </div>
  );
});

/**
 * Interactive Model Thinking Depth selector (`Auto` | `Fast` | `Balanced` | `Deep` | `Max`)
 * inside Zenko's Prompt Composer, strictly inheriting the active 60/30/10 theme tokens.
 */
export const ThinkingControl = memo(function ThinkingControl({
  levels = [],
  value = null,
  onChange,
  pillClass,
  popoverStyle = "gooey",
  open,
  onOpenChange,
}: {
  levels?: readonly ThinkingLevelDescriptor[];
  value?: ReasoningEffort | null;
  onChange?: (effort: ReasoningEffort | null) => Promise<void> | void;
  pillClass: string;
  popoverStyle?: "gooey" | "crisp";
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const list = levels.length > 0 ? levels : FALLBACK_THINKING_LEVELS;
  const activeId = value ?? "auto";
  const current = list.find((l) => l.id === activeId) || list[0];
  const isPinned = value !== null;

  return (
    <ZenkoTooltip
      label={`Thinking depth: ${current.label} (${current.tagline})`}
      side="top"
      disabled={open}
    >
      <Popover
        open={open}
        onOpenChange={onOpenChange}
        side="top"
        align="start"
        sideOffset={10}
        panelRadius={14}
        gooStrength={popoverStyle === "gooey" ? 7 : 0}
      >
        <PopoverTrigger>
          <button
            type="button"
            aria-label={`Model thinking depth: ${current.label}`}
            className={cn(
              "inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full px-2.5 text-[11.5px] font-medium transition-colors",
              pillClass,
              isPinned && "border-[var(--accent)]/45 text-[var(--fg)]",
            )}
          >
            <Brain
              size={12}
              className="shrink-0"
              style={{ color: isPinned ? "var(--accent)" : "var(--muted)" }}
            />
            <span>{current.short_label}</span>
            <DepthSignalBars levelId={current.id} active={isPinned} />
          </button>
        </PopoverTrigger>
        <PopoverContent className="w-64 rounded-[14px] border border-[var(--border)] bg-[var(--surface)] p-1.5 shadow-2xl">
          <div className="mb-1 flex items-center justify-between px-2 py-1 font-mono text-[10px] uppercase tracking-wider text-[var(--muted)]">
            <span>Model Thinking</span>
            <span className="text-[var(--accent)]">{current.label}</span>
          </div>
          <div className="flex flex-col gap-0.5">
            {list.map((lvl) => {
              const selected = lvl.id === activeId;
              return (
                <button
                  key={lvl.id}
                  type="button"
                  onClick={() => {
                    onChange?.(lvl.effort);
                    onOpenChange(false);
                  }}
                  className={cn(
                    "flex w-full cursor-pointer items-start gap-2.5 rounded-[10px] px-2.5 py-2 text-left transition-colors hover:bg-[var(--card)]",
                    selected && "bg-[var(--card)]",
                  )}
                >
                  <div className="mt-1 shrink-0">
                    <DepthSignalBars levelId={lvl.id} active={selected} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between gap-2 text-[12px] font-medium text-[var(--fg)]">
                      <span>{lvl.label}</span>
                      {selected ? (
                        <Check size={12.5} style={{ color: "var(--accent)" }} />
                      ) : null}
                    </div>
                    <div className="text-[10.5px] leading-snug text-[var(--muted)]">
                      {lvl.tagline}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </PopoverContent>
      </Popover>
    </ZenkoTooltip>
  );
});
