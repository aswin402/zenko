"use client";

import { useMemo, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import {
  Brain,
  Check,
  ChevronDown,
  Copy,
  ListChecks,
  WrapText,
} from "lucide-react";
import { CompactHorizontalScrollOverlay, CompactScrollOverlay } from "@/components/ui/CompactScrollThumb";
import { cn } from "@/lib/utils";

/**
 * Kobra UI Component Pack for Zenko (strictly 60/30/10 theme-native):
 * - KobraStreamingText (`@kobra/streaming-text`)
 * - KobraCodeBlock (`@kobra/code-block`)
 * - KobraTaskList (`@kobra/task-list`)
 * - KobraPlanCard (`@kobra/plan-card`)
 * - KobraQuestionCard (`@kobra/question-card`)
 * - KobraReasoningSteps (`@kobra/reasoning-steps`)
 * - KobraMarker (`@kobra/marker`)
 */

export function KobraStreamingText({
  text,
  streaming = false,
  className,
}: {
  text: string;
  streaming?: boolean;
  className?: string;
}) {
  const reduced = useReducedMotion() === true;
  return (
    <div className={cn("relative text-[14.5px] leading-relaxed whitespace-pre-wrap text-[var(--fg)]", className)}>
      <span>{text}</span>
      {streaming ? (
        <motion.span
          aria-hidden="true"
          className="ml-0.5 inline-block h-[1.05em] w-[3px] rounded-full bg-[var(--accent)] align-[-0.18em]"
          animate={reduced ? { opacity: 1 } : { opacity: [1, 0.2, 1] }}
          transition={{ duration: 0.72, repeat: Infinity, ease: "easeInOut" }}
        />
      ) : null}
    </div>
  );
}

export function KobraCodeBlock({
  code,
  language = "text",
  showLineNumbers = true,
  className,
}: {
  code: string;
  language?: string;
  showLineNumbers?: boolean;
  className?: string;
}) {
  const [copied, setCopied] = useState(false);
  const [wrap, setWrap] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const lines = useMemo(() => code.replace(/\n$/, "").split("\n"), [code]);

  const handleCopy = () => {
    navigator.clipboard?.writeText(code).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div
      className={cn(
        "my-2.5 overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--card)]/75 px-3 py-1.5 font-mono text-[10.5px]">
        <div className="flex items-center gap-2">
          <span
            aria-hidden="true"
            className="size-1.5 rounded-full"
            style={{ backgroundColor: "var(--accent)" }}
          />
          <span className="uppercase tracking-wider text-[var(--fg)]/85">{language || "code"}</span>
          <span className="text-[var(--muted)]">{lines.length}L</span>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setWrap((w) => !w)}
            aria-label="Toggle line wrap"
            className={cn(
              "inline-flex h-6 cursor-pointer items-center gap-1 rounded px-1.5 text-[10px] transition-colors",
              wrap ? "text-[var(--accent)]" : "text-[var(--muted)] hover:text-[var(--fg)]",
            )}
          >
            <WrapText size={11.5} />
          </button>
          <button
            type="button"
            onClick={handleCopy}
            className="inline-flex h-6 cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg)]/80 px-2 text-[10px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/45 hover:text-[var(--fg)]"
          >
            {copied ? (
              <>
                <Check size={11} style={{ color: "var(--accent)" }} />
                <span className="text-[var(--fg)]">Copied</span>
              </>
            ) : (
              <>
                <Copy size={11} />
                <span>Copy</span>
              </>
            )}
          </button>
        </div>
      </div>
      <div className="relative">
        <div
          ref={scrollRef}
          className="scrollbar-hide max-h-[420px] overflow-auto bg-[var(--bg)]/75 px-3 py-2.5 pb-4 font-mono text-[12px] leading-[1.6]"
        >
          {lines.map((line, i) => (
            <div key={i} className="flex gap-3">
              {showLineNumbers ? (
                <span className="w-6 shrink-0 select-none text-right tabular-nums text-[var(--muted)]/45">
                  {i + 1}
                </span>
              ) : null}
              <code
                className={cn(
                  "min-w-0 flex-1 text-[var(--fg)]/92",
                  wrap ? "whitespace-pre-wrap break-all" : "whitespace-pre",
                )}
              >
                {line || " "}
              </code>
            </div>
          ))}
        </div>
        <CompactScrollOverlay targetRef={scrollRef} insetPx={8} />
        <CompactHorizontalScrollOverlay targetRef={scrollRef} insetPx={10} />
      </div>
    </div>
  );
}

export interface KobraTaskItem {
  id: string;
  text: string;
  status: "pending" | "active" | "done" | "failed" | "cancelled";
  description?: string;
}

export function KobraTaskList({
  title = "Tasks",
  items,
  className,
}: {
  title?: string;
  items: readonly KobraTaskItem[];
  className?: string;
}) {
  const doneCount = items.filter((i) => i.status === "done").length;
  const pct = items.length > 0 ? Math.round((doneCount / items.length) * 100) : 0;

  return (
    <div
      className={cn(
        "w-full rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/90 p-3",
        className,
      )}
    >
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--fg)]">
          <ListChecks size={13.5} style={{ color: "var(--accent)" }} />
          <span className="truncate">{title}</span>
        </div>
        <span className="font-mono text-[10.5px] tabular-nums text-[var(--muted)]">
          {doneCount}/{items.length} · {pct}%
        </span>
      </div>
      <div className="mb-2.5 h-1 w-full overflow-hidden rounded-full bg-[var(--border)]">
        <div
          className="h-full rounded-full transition-all duration-300"
          style={{ width: `${pct}%`, backgroundColor: "var(--accent)" }}
        />
      </div>
      <ol className="flex flex-col gap-1">
        {items.map((item, idx) => (
          <li
            key={item.id}
            className={cn(
              "flex items-start gap-2 rounded-[var(--radius-sm)] border px-2.5 py-1.5 text-[12px]",
              item.status === "active"
                ? "border-[var(--accent)]/45 bg-[color-mix(in_srgb,var(--accent)_8%,var(--card))]"
                : "border-transparent bg-[var(--bg)]/55",
            )}
          >
            <span
              className={cn(
                "mt-0.5 grid size-4 shrink-0 place-items-center rounded font-mono text-[9.5px] font-semibold",
                item.status === "done"
                  ? "bg-[var(--accent)] text-[var(--primary-fg)]"
                  : item.status === "active"
                    ? "border border-[var(--accent)] text-[var(--accent)]"
                    : item.status === "failed"
                      ? "bg-[var(--destructive)] text-[var(--primary-fg)]"
                      : "border border-[var(--border)] text-[var(--muted)]",
              )}
            >
              {item.status === "done" ? <Check size={10} strokeWidth={2.8} /> : idx + 1}
            </span>
            <div className="min-w-0 flex-1">
              <div
                className={cn(
                  "leading-snug",
                  item.status === "done"
                    ? "text-[var(--muted)] line-through decoration-[var(--muted)]/55"
                    : item.status === "failed"
                      ? "font-medium text-[var(--destructive)]"
                      : "font-medium text-[var(--fg)]",
                )}
              >
                {item.text}
              </div>
              {item.description ? (
                <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--muted)]">
                  {item.description}
                </div>
              ) : null}
            </div>
            <span
              className={cn(
                "shrink-0 rounded px-1.5 py-px font-mono text-[9px] uppercase",
                item.status === "active"
                  ? "bg-[var(--accent)]/15 text-[var(--accent)]"
                  : item.status === "done"
                    ? "text-[var(--muted)]"
                    : item.status === "failed"
                      ? "text-[var(--destructive)]"
                      : "text-[var(--muted)]/70",
              )}
            >
              {item.status}
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
}

export function KobraPlanCard({
  goal,
  items,
  className,
}: {
  goal: string;
  items: readonly KobraTaskItem[];
  className?: string;
}) {
  const [open, setOpen] = useState(true);
  const doneCount = items.filter((i) => i.status === "done").length;
  const activeTask = items.find((i) => i.status === "active");

  return (
    <div
      className={cn(
        "w-full overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]/90",
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 border-b border-[var(--border)]/70 bg-[var(--surface)]/80 px-3.5 py-2.5 text-left"
      >
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span
              className="rounded px-1.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase"
              style={{
                color: "var(--accent)",
                backgroundColor: "color-mix(in srgb, var(--accent) 14%, transparent)",
              }}
            >
              PLAN
            </span>
            <span className="truncate text-[12.5px] font-semibold text-[var(--fg)]">{goal}</span>
          </div>
          {activeTask ? (
            <p className="mt-0.5 truncate font-mono text-[10.5px] text-[var(--muted)]">
              Current: {activeTask.text}
            </p>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2 font-mono text-[10.5px] text-[var(--muted)]">
          <span className="tabular-nums">
            {doneCount}/{items.length}
          </span>
          <ChevronDown size={13} className={cn("transition-transform", !open && "-rotate-90")} />
        </div>
      </button>
      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.16 }}
            className="overflow-hidden p-2.5"
          >
            <ol className="relative ml-2 border-l border-[var(--border)] pl-3.5">
              {items.map((step, idx) => (
                <li key={step.id} className="relative pb-2 last:pb-0">
                  <span
                    aria-hidden="true"
                    className={cn(
                      "absolute -left-[19px] top-1 size-2.5 rounded-full border-2",
                      step.status === "done"
                        ? "border-[var(--accent)] bg-[var(--accent)]"
                        : step.status === "active"
                          ? "border-[var(--accent)] bg-[var(--bg)]"
                          : "border-[var(--border)] bg-[var(--bg)]",
                    )}
                  />
                  <div className="flex items-baseline justify-between gap-2 text-[12px]">
                    <span
                      className={cn(
                        step.status === "done"
                          ? "text-[var(--muted)] line-through"
                          : step.status === "active"
                            ? "font-semibold text-[var(--fg)]"
                            : "text-[var(--fg)]/85",
                      )}
                    >
                      {idx + 1}. {step.text}
                    </span>
                    <span className="shrink-0 font-mono text-[9.5px] uppercase text-[var(--muted)]">
                      {step.status === "active" ? "current" : step.status}
                    </span>
                  </div>
                  {step.description ? (
                    <p className="mt-0.5 font-mono text-[10px] text-[var(--muted)]">
                      {step.description}
                    </p>
                  ) : null}
                </li>
              ))}
            </ol>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}

export function KobraQuestionCard({
  title,
  question,
  context,
  options,
  multiple = false,
  allowCustom = false,
  onSubmit,
  className,
}: {
  title?: string;
  question: string;
  context?: string;
  options: readonly { id: string; label: string; description?: string; recommended?: boolean }[];
  multiple?: boolean;
  allowCustom?: boolean;
  onSubmit: (selectedIds: string[], customNote?: string) => void;
  className?: string;
}) {
  const [selected, setSelected] = useState<string[]>([]);
  const [custom, setCustom] = useState("");
  const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

  const toggle = (id: string) => {
    if (multiple) {
      setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
    } else {
      setSelected([id]);
    }
  };

  return (
    <div
      className={cn(
        "flex w-full flex-col gap-3 rounded-[var(--radius)] border border-[var(--border)] bg-[var(--card)]/90 p-4",
        className,
      )}
    >
      <div className="flex items-center gap-2 font-mono text-[10.5px] uppercase tracking-wider text-[var(--muted)]">
        <span className="size-1.5 rounded-full bg-[var(--accent)]" />
        <span>{title || "Decision Required"}</span>
      </div>
      <div>
        <h4 className="text-[14px] font-semibold text-[var(--fg)]">{question}</h4>
        {context ? <p className="mt-1 text-[12px] text-[var(--muted)]">{context}</p> : null}
      </div>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        {options.map((opt, idx) => {
          const picked = selected.includes(opt.id);
          return (
            <button
              key={opt.id}
              type="button"
              onClick={() => toggle(opt.id)}
              className={cn(
                "flex cursor-pointer flex-col gap-1 rounded-[var(--radius-sm)] border p-2.5 text-left transition-colors",
                picked
                  ? "border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))]"
                  : "border-[var(--border)] bg-[var(--surface)]/75 hover:border-[var(--muted)]/55",
              )}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--fg)]">
                  <span
                    className={cn(
                      "grid size-4.5 place-items-center rounded font-mono text-[10px]",
                      picked
                        ? "bg-[var(--accent)] text-[var(--primary-fg)]"
                        : "border border-[var(--border)] bg-[var(--bg)] text-[var(--muted)]",
                    )}
                  >
                    {letters[idx % letters.length]}
                  </span>
                  {opt.label}
                </span>
                {opt.recommended ? (
                  <span className="font-mono text-[9.5px] text-[var(--accent)]">★ rec</span>
                ) : null}
              </div>
              {opt.description ? (
                <p className="pl-6 text-[11px] leading-relaxed text-[var(--muted)]">
                  {opt.description}
                </p>
              ) : null}
            </button>
          );
        })}
      </div>
      <div className="flex items-center gap-2">
        {allowCustom ? (
          <input
            value={custom}
            onChange={(e) => setCustom(e.target.value)}
            placeholder="Custom instruction or constraint..."
            className="h-8 flex-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg)] px-2.5 text-[12px] text-[var(--fg)] placeholder:text-[var(--muted)]/60 focus:border-[var(--accent)] focus:outline-none"
          />
        ) : (
          <div className="flex-1" />
        )}
        <button
          type="button"
          disabled={selected.length === 0 && !custom.trim()}
          onClick={() => onSubmit(selected, custom.trim() || undefined)}
          className="z-btn z-btn-primary z-btn-sm text-[12px]"
        >
          Continue
        </button>
      </div>
    </div>
  );
}

export function KobraReasoningSteps({
  thinking,
  durationLabel,
  defaultOpen = false,
  className,
}: {
  thinking: string;
  durationLabel?: string;
  defaultOpen?: boolean;
  className?: string;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const steps = useMemo(() => {
    const raw = thinking
      .split(/\n{2,}/)
      .map((s) => s.trim())
      .filter(Boolean);
    return raw.length > 0 ? raw : [thinking.trim()].filter(Boolean);
  }, [thinking]);

  if (steps.length === 0) return null;

  return (
    <div
      className={cn(
        "w-full overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/75",
        className,
      )}
    >
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-[12px] text-[var(--muted)] transition-colors hover:text-[var(--fg)]"
      >
        <span className="flex items-center gap-2">
          <Brain size={13} style={{ color: "var(--accent)" }} />
          <span className="font-medium text-[var(--fg)]">
            Reasoning · {steps.length} {steps.length === 1 ? "step" : "steps"}
          </span>
          {durationLabel ? (
            <span className="rounded bg-[var(--bg)] px-1.5 py-px font-mono text-[10px] tabular-nums text-[var(--muted)]">
              {durationLabel}
            </span>
          ) : null}
        </span>
        <ChevronDown size={13} className={cn("transition-transform", open && "rotate-180")} />
      </button>
      <AnimatePresence initial={false}>
        {open ? (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.16 }}
            className="overflow-hidden border-t border-[var(--border)]/60 px-3.5 py-2.5"
          >
            <ol className="relative ml-1.5 space-y-2 border-l border-[var(--border)] pl-3.5">
              {steps.map((chunk, i) => (
                <li key={i} className="relative font-mono text-[11.5px] leading-relaxed text-[var(--muted)]">
                  <span
                    aria-hidden="true"
                    className="absolute -left-[18px] top-1.5 size-2 rounded-full bg-[var(--accent)]/80"
                  />
                  <span className="whitespace-pre-wrap">{chunk}</span>
                </li>
              ))}
            </ol>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}

export function KobraMarker({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <mark
      className={cn(
        "rounded-[4px] border-b-2 border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] px-1 py-px font-semibold text-[var(--fg)]",
        className,
      )}
    >
      {children}
    </mark>
  );
}
