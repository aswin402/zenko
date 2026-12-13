"use client";

import { useMemo, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { Check, ChevronDown, FileCode2, Sparkles } from "lucide-react";
import { formatCompactTokens } from "@/lib/api";
import { parseUnifiedDiff } from "@/lib/elements";
import { CompactScrollArea } from "@/components/ui/CompactScrollArea";
import { cn } from "@/lib/utils";
import {
  CONTEXT_METER_CHROME_CLASS,
  type ContextMeterChrome,
} from "@/components/smoothui/ai-context-meter";

/**
 * BeUI Pro Component Pack for Zenko (strictly inheriting 60/30/10 CSS theme tokens):
 * - BeuiProThinkingLoader (`@beui-pro/ai-thinking-loader`)
 * - BeuiProContextMeter (`@beui-pro/context-window-meter`) — autonomous/read-only telemetry
 * - BeuiProDiffReviewFiles (`@beui-pro/diff-review-files`)
 * - BeuiProQuestionnaire (`@beui-pro/questionnaire`)
 */

export function BeuiProThinkingLoader({
  label = "Thinking…",
  elapsedLabel,
  active = true,
  className,
}: {
  label?: string;
  elapsedLabel?: string;
  active?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  return (
    <div
      className={cn(
        "inline-flex items-center gap-2.5 rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-3 py-1.5 text-[12.5px]",
        className,
      )}
    >
      <span className="relative grid size-4 shrink-0 place-items-center">
        <motion.span
          aria-hidden="true"
          className="absolute inset-0 rounded-full border-[1.5px] border-[var(--border)] border-t-[var(--accent)]"
          animate={active && !reduced ? { rotate: 360 } : { rotate: 0 }}
          transition={
            active && !reduced
              ? { duration: 0.9, ease: "linear", repeat: Infinity }
              : { duration: 0 }
          }
        />
        <span
          aria-hidden="true"
          className="size-1.5 rounded-full"
          style={{ backgroundColor: "var(--accent)" }}
        />
      </span>
      <span className="flex items-center gap-1.5 font-medium text-[var(--fg)]">
        <Sparkles size={12} style={{ color: "var(--accent)" }} className="shrink-0 opacity-90" />
        <span className="truncate">{label}</span>
      </span>
      {active && !reduced ? (
        <span className="inline-flex items-end gap-[2px]" aria-hidden="true">
          {[0, 1, 2].map((bar) => (
            <motion.span
              key={bar}
              className="w-[2px] rounded-full bg-[var(--accent)]/85"
              animate={{ height: [4, 11, 4] }}
              transition={{
                duration: 0.85,
                delay: bar * 0.14,
                repeat: Infinity,
                ease: "easeInOut",
              }}
            />
          ))}
        </span>
      ) : null}
      {elapsedLabel ? (
        <span className="border-l border-[var(--border)] pl-2 font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {elapsedLabel}
        </span>
      ) : null}
    </div>
  );
}

export interface BeuiContextSegment {
  id: string;
  label: string;
  tokens: number;
}

export function BeuiProContextMeter({
  used,
  limit,
  segments,
  compactAt = 0.85,
  chrome = "bordered_filled",
  className,
}: {
  used: number;
  limit: number;
  segments: readonly BeuiContextSegment[];
  compactAt?: number;
  chrome?: ContextMeterChrome;
  className?: string;
}) {
  const safeLimit = Math.max(1, limit);
  const pct = Math.min(100, Math.max(0, (used / safeLimit) * 100));
  const triggerPct = Math.min(96, Math.max(20, Math.round(compactAt * 100)));
  const chromeClass =
    CONTEXT_METER_CHROME_CLASS[chrome] || CONTEXT_METER_CHROME_CLASS.bordered_filled;

  const segmentWidths = useMemo(() => {
    const totalSeg = segments.reduce((a, b) => a + Math.max(0, b.tokens), 0);
    const denom = Math.max(safeLimit, totalSeg, 1);
    return segments.map((s, idx) => ({
      ...s,
      pct: Math.min(100, (Math.max(0, s.tokens) / denom) * 100),
      opacity: Math.max(0.35, 1 - idx * 0.2),
    }));
  }, [segments, safeLimit]);

  return (
    <span
      className={cn(
        "inline-flex cursor-pointer items-center gap-2 font-mono text-[11px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]",
        chromeClass,
        className,
      )}
    >
      <span className="relative flex h-2 w-16 overflow-hidden rounded-full bg-[var(--border)]/85">
        {segmentWidths.map((seg) => (
          <span
            key={seg.id}
            style={{
              width: `${seg.pct}%`,
              backgroundColor: "var(--accent)",
              opacity: seg.opacity,
            }}
            className="h-full transition-all duration-300"
          />
        ))}
        <span
          aria-hidden="true"
          title={`Auto-compaction threshold: ${triggerPct}%`}
          className="pointer-events-none absolute bottom-0 top-0 w-px bg-[var(--fg)]/55"
          style={{ left: `${triggerPct}%` }}
        />
      </span>
      <span className="tabular-nums text-[var(--fg)]/90">{Math.round(pct)}%</span>
      <span className="hidden tabular-nums text-[var(--muted)] sm:inline">
        {formatCompactTokens(used)}/{formatCompactTokens(safeLimit)}
      </span>
    </span>
  );
}

interface ParsedFileDiff {
  filename: string;
  additions: number;
  deletions: number;
  lines: ReturnType<typeof parseUnifiedDiff>["lines"];
}

function splitMultiFileDiff(diffText: string, fallbackName: string): ParsedFileDiff[] {
  const chunks = diffText.split(/(?=^diff --git )/m).filter((c) => c.trim().length > 0);
  if (chunks.length <= 1) {
    const single = parseUnifiedDiff(diffText, fallbackName);
    return [single];
  }
  return chunks.map((chunk, idx) => parseUnifiedDiff(chunk, `${fallbackName}#${idx + 1}`));
}

export function BeuiProDiffReviewFiles({
  diff,
  fallbackName = "changes.diff",
  className,
}: {
  diff: string;
  fallbackName?: string;
  className?: string;
}) {
  const files = useMemo(() => splitMultiFileDiff(diff, fallbackName), [diff, fallbackName]);
  const [expanded, setExpanded] = useState<Record<string, boolean>>(() =>
    Object.fromEntries(files.map((f, i) => [f.filename, i === 0])),
  );
  const [viewed, setViewed] = useState<Record<string, boolean>>({});
  const totalAdd = files.reduce((a, f) => a + f.additions, 0);
  const totalDel = files.reduce((a, f) => a + f.deletions, 0);
  const viewedCount = files.filter((f) => viewed[f.filename]).length;

  return (
    <div
      className={cn(
        "flex w-full flex-col overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/90",
        className,
      )}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/70 px-3 py-2 font-mono text-[11px]">
        <div className="flex items-center gap-2 text-[var(--fg)]">
          <FileCode2 size={13} style={{ color: "var(--accent)" }} />
          <span className="font-medium">
            {files.length} {files.length === 1 ? "file" : "files"} changed
          </span>
          <span className="text-[var(--accent)]">+{totalAdd}</span>
          <span className="text-[var(--muted)]">−{totalDel}</span>
        </div>
        <span className="tabular-nums text-[10.5px] text-[var(--muted)]">
          {viewedCount}/{files.length} reviewed
        </span>
      </div>

      <div className="divide-y divide-[var(--border)]/70">
        {files.map((file) => {
          const isOpen = expanded[file.filename] ?? false;
          const isViewed = viewed[file.filename] ?? false;
          return (
            <div key={file.filename} className="flex flex-col">
              <div className="flex items-center justify-between gap-2 px-3 py-2 text-[11.5px]">
                <button
                  type="button"
                  onClick={() =>
                    setExpanded((prev) => ({ ...prev, [file.filename]: !isOpen }))
                  }
                  className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
                >
                  <ChevronDown
                    size={13}
                    className={cn(
                      "shrink-0 text-[var(--muted)] transition-transform duration-150",
                      !isOpen && "-rotate-90",
                    )}
                  />
                  <span className="truncate font-mono text-[var(--fg)]">{file.filename}</span>
                  <span className="shrink-0 font-mono text-[10.5px] text-[var(--accent)]">
                    +{file.additions}
                  </span>
                  <span className="shrink-0 font-mono text-[10.5px] text-[var(--muted)]">
                    −{file.deletions}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() =>
                    setViewed((prev) => ({ ...prev, [file.filename]: !isViewed }))
                  }
                  className={cn(
                    "inline-flex h-6 shrink-0 cursor-pointer items-center gap-1 rounded-[var(--radius-sm)] border px-2 font-mono text-[10px] transition-colors",
                    isViewed
                      ? "border-[var(--accent)]/55 bg-[var(--bg)] text-[var(--accent)]"
                      : "border-[var(--border)] bg-[var(--bg)]/60 text-[var(--muted)] hover:text-[var(--fg)]",
                  )}
                >
                  <Check size={10.5} />
                  <span>{isViewed ? "Viewed" : "Mark viewed"}</span>
                </button>
              </div>
              <AnimatePresence initial={false}>
                {isOpen ? (
                  <motion.div
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: "auto", opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={{ duration: 0.16 }}
                    className="overflow-hidden border-t border-[var(--border)]/60 bg-[var(--bg)]/80"
                  >
                    <div className="max-h-64 overflow-auto py-1 font-mono text-[11px] leading-[1.55]">
                      {file.lines.slice(0, 140).map((line, li) => (
                        <div
                          key={li}
                          className={cn(
                            "flex gap-2 px-3 whitespace-pre",
                            line.kind === "added" &&
                              "bg-[color-mix(in_srgb,var(--accent)_11%,transparent)] text-[var(--fg)]",
                            line.kind === "removed" &&
                              "bg-[color-mix(in_srgb,var(--destructive)_10%,transparent)] text-[var(--muted)] line-through decoration-[var(--destructive)]/50",
                            line.kind === "context" && "text-[var(--muted)]",
                          )}
                        >
                          <span className="w-3 shrink-0 select-none opacity-70">
                            {line.kind === "added" ? "+" : line.kind === "removed" ? "−" : " "}
                          </span>
                          <span className="min-w-0 flex-1 overflow-x-auto">{line.text}</span>
                        </div>
                      ))}
                    </div>
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export interface QuestionnaireOption {
  id: string;
  label: string;
  description?: string;
  recommended?: boolean;
}

export function BeuiProQuestionnaire({
  title,
  question,
  context,
  options,
  multiple = false,
  allowCustom = false,
  stepLabel,
  onSubmit,
  className,
}: {
  title?: string;
  question: string;
  context?: string;
  options: readonly QuestionnaireOption[];
  multiple?: boolean;
  allowCustom?: boolean;
  stepLabel?: string;
  onSubmit: (selectedIds: string[], customNote?: string) => void;
  className?: string;
}) {
  const [selected, setSelected] = useState<string[]>(() =>
    options.filter((o) => o.recommended).slice(0, 1).map((o) => o.id),
  );
  const [note, setNote] = useState("");

  const toggle = (id: string) => {
    if (multiple) {
      setSelected((prev) =>
        prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
      );
    } else {
      setSelected([id]);
    }
  };

  const canConfirm = selected.length > 0 || (allowCustom && note.trim().length > 0);

  return (
    <div
      className={cn(
        "flex w-full flex-col gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/92 p-4 shadow-sm",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="font-mono text-[10.5px] uppercase tracking-wider text-[var(--accent)]">
          {title || "Questionnaire"}
        </span>
        {stepLabel ? (
          <span className="rounded-full border border-[var(--border)] bg-[var(--bg)] px-2 py-0.5 font-mono text-[10px] text-[var(--muted)]">
            {stepLabel}
          </span>
        ) : null}
      </div>

      <div className="flex flex-col gap-1">
        <p className="text-[14px] font-medium leading-snug text-[var(--fg)]">{question}</p>
        {context ? <p className="text-[12px] text-[var(--muted)]">{context}</p> : null}
      </div>

      <div className="flex flex-col gap-1.5">
        {options.map((opt, idx) => {
          const isPicked = selected.includes(opt.id);
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => toggle(opt.id)}
              className={cn(
                "flex w-full cursor-pointer items-start gap-2.5 rounded-[var(--radius-sm)] border px-3 py-2 text-left transition-colors",
                isPicked
                  ? "border-[var(--accent)]/60 bg-[color-mix(in_srgb,var(--accent)_9%,var(--card))]"
                  : "border-[var(--border)] bg-[var(--bg)]/70 hover:border-[var(--muted)]/55",
              )}
            >
              <kbd
                className={cn(
                  "mt-0.5 grid size-5 shrink-0 place-items-center rounded border font-mono text-[10px]",
                  isPicked
                    ? "border-[var(--accent)] bg-[var(--accent)] text-[var(--primary-fg)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--muted)]",
                )}
              >
                {idx + 1}
              </kbd>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="text-[12.5px] font-medium text-[var(--fg)]">{opt.label}</span>
                  {opt.recommended ? (
                    <span className="rounded bg-[var(--surface)] px-1.5 py-px font-mono text-[9.5px] text-[var(--accent)]">
                      Recommended
                    </span>
                  ) : null}
                </div>
                {opt.description ? (
                  <p className="mt-0.5 text-[11.5px] text-[var(--muted)]">{opt.description}</p>
                ) : null}
              </div>
              {isPicked ? <Check size={14} className="mt-0.5 shrink-0 text-[var(--accent)]" /> : null}
            </button>
          );
        })}
      </div>

      <div className="flex items-center gap-2 pt-0.5">
        <input
          value={note}
          onChange={(e) => setNote(e.target.value)}
          placeholder={allowCustom ? "Optional note or custom answer..." : "Optional context..."}
          className="h-8 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
        />
        <button
          type="button"
          disabled={!canConfirm}
          onClick={() => onSubmit(selected, note.trim() || undefined)}
          className="z-btn z-btn-primary z-btn-sm shrink-0 text-[12px]"
        >
          Confirm
        </button>
      </div>
    </div>
  );
}

/* ── 5. BeUI Pro Agent Chat Credits (`@beui-pro/agent-chat-credits`) ─────── */

export interface BeuiProCreditSegment {
  id: string;
  label: string;
  tokens: number;
  costUsd: number;
}

export function BeuiProAgentChatCredits({
  totalCostUsd,
  budgetUsd = 1.0,
  model = "MiniMax-M3.1-Flash",
  segments = [],
  className,
}: {
  totalCostUsd: number;
  budgetUsd?: number;
  model?: string;
  segments?: readonly BeuiProCreditSegment[];
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const pct = Math.min(100, Math.round((totalCostUsd / Math.max(0.0001, budgetUsd)) * 100));

  return (
    <div
      data-slot="beui-pro-agent-chat-credits"
      className={cn(
        "inline-flex flex-col overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/85",
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex cursor-pointer items-center gap-2.5 px-3 py-1.5 text-left text-[11.5px] transition-colors hover:bg-[var(--card)]/70"
      >
        <span className="size-2 shrink-0 rounded-full bg-[var(--accent)]" />
        <span className="font-mono font-medium tabular-nums text-[var(--fg)]">
          ${totalCostUsd.toFixed(4)}
        </span>
        <span className="h-1.5 w-14 overflow-hidden rounded-full bg-[var(--card)]">
          <span
            className="block h-full rounded-full bg-[var(--accent)] transition-all"
            style={{ width: `${Math.max(4, pct)}%` }}
          />
        </span>
        <span className="font-mono text-[10.5px] text-[var(--muted)]">{model}</span>
        <ChevronDown
          size={12}
          className={cn("ml-auto text-[var(--muted)] transition-transform", open && "rotate-180")}
        />
      </button>
      {open && segments.length > 0 ? (
        <div className="flex flex-col gap-1 border-t border-[var(--border)]/65 px-3 py-2 font-mono text-[11px]">
          {segments.map((s) => (
            <div key={s.id} className="flex items-center justify-between gap-4 text-[var(--muted)]">
              <span className="truncate">{s.label}</span>
              <span className="shrink-0 tabular-nums text-[var(--fg)]/85">
                {formatCompactTokens(s.tokens)} · ${s.costUsd.toFixed(4)}
              </span>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

/* ── 6. BeUI Pro Model Picker (`@beui-pro/model-picker`) ─────────────────── */

export interface BeuiProModelOption {
  id: string;
  label: string;
  provider: string;
  contextWindow?: string;
  badge?: string;
}

export function BeuiProModelPicker({
  models,
  selectedId,
  onSelect,
  className,
}: {
  models: readonly BeuiProModelOption[];
  selectedId: string;
  onSelect?: (id: string) => void;
  className?: string;
}) {
  const [query, setQuery] = useState("");
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return models;
    return models.filter(
      (m) =>
        m.label.toLowerCase().includes(q) ||
        m.provider.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q),
    );
  }, [models, query]);

  return (
    <div
      data-slot="beui-pro-model-picker"
      className={cn(
        "flex w-full flex-col overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/92",
        className,
      )}
    >
      <div className="border-b border-[var(--border)]/65 px-2.5 py-2">
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Filter models & providers…"
          className="h-7 w-full rounded-md border border-[var(--border)] bg-[var(--bg)] px-2.5 font-mono text-[11.5px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
        />
      </div>
      <CompactScrollArea
        autoHeight
        minThumbPx={10}
        maxThumbPx={18}
        insetPx={6}
        viewportClassName="max-h-[210px] p-1.5 pr-3"
      >
        <div className="flex flex-col gap-0.5">
        {filtered.map((m) => {
          const active = m.id === selectedId;
          return (
            <button
              key={m.id}
              type="button"
              onClick={() => onSelect?.(m.id)}
              className={cn(
                "flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition-colors",
                active
                  ? "bg-[color-mix(in_srgb,var(--accent)_13%,var(--card))] text-[var(--fg)]"
                  : "text-[var(--muted)] hover:bg-[var(--card)]/70 hover:text-[var(--fg)]",
              )}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <span className="truncate text-[12px] font-medium text-[var(--fg)]">{m.label}</span>
                  {m.badge ? (
                    <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--card)] px-1.5 py-px font-mono text-[9.5px] text-[var(--accent)]">
                      {m.badge}
                    </span>
                  ) : null}
                </div>
                <div className="font-mono text-[10px] text-[var(--muted)]/80">
                  {m.provider}
                  {m.contextWindow ? ` · ${m.contextWindow}` : ""}
                </div>
              </div>
              {active ? <Check size={13} className="shrink-0 text-[var(--accent)]" /> : null}
            </button>
          );
        })}
        </div>
      </CompactScrollArea>
    </div>
  );
}
