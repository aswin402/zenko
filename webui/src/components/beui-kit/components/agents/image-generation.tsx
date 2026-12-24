"use client";
// Official @beui/image-generation component (beui.dev/components/agents/image-generation)
// Adapted cleanly to Zenko's beui-kit paths and 60/30/10 CSS theme tokens.

import { Check, CircleAlert, RotateCcw } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import type { CSSProperties, ReactNode } from "react";
import { useEffect, useRef } from "react";
import { IconSwap } from "@/components/beui-kit/components/agents/icon-swap";
import { EASE_IN_OUT, EASE_OUT, SPRING_PRESS } from "@/components/beui-kit/lib/ease";
import { useHoverCapable } from "@/components/beui-kit/lib/hooks/use-hover-capable";
import { useMessages } from "@/components/beui-kit/lib/i18n";
import { cn } from "@/lib/utils";

export type ImageGenerationStatus =
  | "queued"
  | "generating"
  | "refining"
  | "complete"
  | "error";

export type ImageBadgeVisibility = "hover_only" | "always" | "hidden";

export interface ImageGenerationProps {
  /** The completed media. Pass an img, canvas, video, or custom preview. */
  children?: ReactNode;
  /** Generation stage. Sets the dither overlay, media blur and status line. Default: "generating" */
  status?: ImageGenerationStatus;
  /** Accessible description. Defaults to a description derived from prompt. */
  label?: string;
  /** The prompt, shown in quotes under the status line. */
  prompt?: string;
  /** Badge in the top left corner. Default: "1024 × 1024" */
  resolution?: string;
  /** Controls resolution badge visibility: "hover_only" (default), "always", or "hidden". */
  badgeVisibility?: ImageBadgeVisibility;
  /** CSS aspect ratio reserved before generated media is available. */
  aspectRatio?: CSSProperties["aspectRatio"];
  /** "compact" caps the width at 208px, "fluid" fills the container. Default: "compact" */
  size?: "compact" | "fluid";
  /** Lets the active dither cluster follow fine-pointer movement. */
  interactive?: boolean;
  /** Replaces the built-in status line text for the current status. */
  statusText?: string;
  /** Shows the status line under the media. Default: true */
  showStatus?: boolean;
  /** Called from the retry button, which shows only when status is "error". */
  onRetry?: () => void;
  /** Override any built-in string. `{status}` and `{prompt}` fill `labelWithPrompt`; `{prompt}` fills `quotedPrompt`. */
  labels?: Partial<ImageGenerationMessages>;
  /** Classes merged onto the root element. */
  className?: string;
  /** Classes merged directly onto the visual media frame (borders, corner radius, background). */
  frameClassName?: string;
  /** Classes merged onto the layer that holds the media. */
  mediaClassName?: string;
  /** Classes merged onto the status line. */
  statusClassName?: string;
  /** Optional corner controls rendered over the media frame (e.g. preview/download actions). */
  actionsSlot?: ReactNode;
}

/** English defaults. Override per instance with `labels`, or app-wide with `LocaleProvider`. */
export const imageGenerationMessages = {
  queued: "Waiting to generate",
  generating: "Generating image",
  refining: "Refining details",
  complete: "Image ready",
  error: "Generation failed",
  labelWithPrompt: "{status}: {prompt}",
  quotedPrompt: "“{prompt}”",
  retry: "Try again",
};

export type ImageGenerationMessages = typeof imageGenerationMessages;

export const IMAGE_GEN_MEDIA_STATE: Record<
  ImageGenerationStatus,
  { filter: string; opacity: number; scale: number }
> = {
  queued: { filter: "blur(4px) saturate(0.75)", opacity: 0, scale: 1.02 },
  generating: { filter: "blur(3px) saturate(0.85)", opacity: 0, scale: 1.015 },
  refining: { filter: "blur(1.5px) saturate(0.95)", opacity: 0.62, scale: 1.005 },
  complete: { filter: "blur(0px) saturate(1)", opacity: 1, scale: 1 },
  error: { filter: "blur(2px) saturate(0.5)", opacity: 0.28, scale: 1 },
};

export const IMAGE_GEN_OVERLAY_OPACITY: Record<ImageGenerationStatus, number> = {
  queued: 1,
  generating: 1,
  refining: 0.48,
  complete: 0,
  error: 0,
};

const DOT_GAP = 10;
const TWO_PI = Math.PI * 2;

export function BeuiDitherMark({
  status,
  reduce,
}: {
  status: ImageGenerationStatus;
  reduce: boolean;
}) {
  if (status === "complete") {
    return <Check aria-hidden="true" className="size-3.5 text-[var(--accent)]" />;
  }

  if (status === "error") {
    return <CircleAlert aria-hidden="true" className="size-3.5" />;
  }

  return (
    <motion.span
      aria-hidden="true"
      animate={reduce ? undefined : { rotate: 360 }}
      transition={{
        duration: 2.4,
        ease: EASE_IN_OUT,
        repeat: Number.POSITIVE_INFINITY,
      }}
      className="grid size-3.5 grid-cols-2 place-items-center gap-0.5 text-[var(--accent)]"
    >
      <span className="size-1 rounded-[1px] bg-current" />
      <span className="size-1 rounded-[1px] bg-current opacity-55" />
      <span className="size-1 rounded-[1px] bg-current opacity-55" />
      <span className="size-1 rounded-[1px] bg-current" />
    </motion.span>
  );
}

export function BeuiDitherField({
  interactive,
  reduce,
  status,
  accentCluster = false,
}: {
  interactive: boolean;
  reduce: boolean;
  status: ImageGenerationStatus;
  accentCluster?: boolean;
}) {
  const canHover = useHoverCapable();
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;

    let frame = 0;
    let width = 0;
    let height = 0;
    let dotColor = "currentColor";
    let accentColor = "currentColor";
    const pointer = {
      x: 0,
      y: 0,
      targetX: 0,
      targetY: 0,
      inside: false,
    };
    const pointerEnabled = interactive && canHover && !reduce;

    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      width = rect.width || canvas.clientWidth || 208;
      height = rect.height || canvas.clientHeight || 208;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);

      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
      context.setTransform(dpr, 0, 0, dpr, 0, 0);
      const cs = window.getComputedStyle(canvas);
      dotColor = cs.color || "#f5f5f6";
      const rootAccent = window
        .getComputedStyle(document.documentElement)
        .getPropertyValue("--accent")
        .trim();
      accentColor = rootAccent || dotColor;
      pointer.x = width / 2;
      pointer.y = height / 2;
      pointer.targetX = pointer.x;
      pointer.targetY = pointer.y;
      if (reduce) draw(0);
    };

    const draw = (time: number) => {
      context.clearRect(0, 0, width, height);

      if (!pointer.inside) {
        pointer.targetX =
          width / 2 + (reduce ? 0 : Math.sin(time / 1700) * width * 0.14);
        pointer.targetY =
          height / 2 + (reduce ? 0 : Math.cos(time / 2100) * height * 0.12);
      }

      const follow = reduce ? 1 : pointer.inside ? 0.16 : 0.045;
      pointer.x += (pointer.targetX - pointer.x) * follow;
      pointer.y += (pointer.targetY - pointer.y) * follow;

      const radius = Math.min(width, height) * 0.38;
      const columns = Math.ceil(width / DOT_GAP) + 1;
      const rows = Math.ceil(height / DOT_GAP) + 1;
      const offsetX = (width - (columns - 1) * DOT_GAP) / 2;
      const offsetY = (height - (rows - 1) * DOT_GAP) / 2;

      for (let row = 0; row < rows; row += 1) {
        for (let column = 0; column < columns; column += 1) {
          const anchorX = offsetX + column * DOT_GAP;
          const anchorY = offsetY + row * DOT_GAP;
          const deltaX = anchorX - pointer.x;
          const deltaY = anchorY - pointer.y;
          const distance = Math.hypot(deltaX, deltaY);
          const proximity = Math.max(0, 1 - distance / radius);
          const influence = proximity * proximity * (3 - 2 * proximity);
          const displacement = influence * influence * 9;
          const directionX = distance > 0 ? deltaX / distance : 0;
          const directionY = distance > 0 ? deltaY / distance : 0;
          const x = anchorX + directionX * displacement;
          const y = anchorY + directionY * displacement;
          const dotRadius = 0.65 + influence * 0.9;

          context.fillStyle = accentCluster && influence > 0.45 ? accentColor : dotColor;
          context.globalAlpha = 0.16 + influence * 0.72;
          context.beginPath();
          context.arc(x, y, dotRadius, 0, TWO_PI);
          context.fill();
        }
      }

      context.globalAlpha = 1;
      if (!reduce) frame = window.requestAnimationFrame(draw);
    };

    const handlePointerMove = (event: PointerEvent) => {
      if (!pointerEnabled) return;
      const rect = canvas.getBoundingClientRect();
      pointer.inside = true;
      pointer.targetX = event.clientX - rect.left;
      pointer.targetY = event.clientY - rect.top;
    };

    const handlePointerLeave = () => {
      pointer.inside = false;
    };

    const resizeObserver =
      typeof ResizeObserver === "undefined"
        ? null
        : new ResizeObserver(resize);

    resize();
    resizeObserver?.observe(canvas);
    canvas.addEventListener("pointermove", handlePointerMove, { passive: true });
    canvas.addEventListener("pointerleave", handlePointerLeave);
    draw(0);

    return () => {
      if (frame) window.cancelAnimationFrame(frame);
      resizeObserver?.disconnect();
      canvas.removeEventListener("pointermove", handlePointerMove);
      canvas.removeEventListener("pointerleave", handlePointerLeave);
    };
  }, [accentCluster, canHover, interactive, reduce]);

  return (
    <motion.div
      aria-hidden="true"
      initial={false}
      animate={{ opacity: IMAGE_GEN_OVERLAY_OPACITY[status] }}
      transition={{ duration: reduce ? 0 : 0.4, ease: EASE_OUT }}
      className="absolute inset-0 overflow-hidden bg-transparent"
    >
      <canvas
        ref={canvasRef}
        className="absolute inset-0 size-full text-[var(--fg)]"
      />
    </motion.div>
  );
}

const BADGE_VISIBILITY_CLASS: Readonly<Record<ImageBadgeVisibility, string>> = {
  hover_only:
    "opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-within:opacity-100",
  always: "opacity-100",
  hidden: "hidden",
};

export function ImageGeneration({
  children,
  status = "generating",
  label,
  prompt,
  resolution = "1024 × 1024",
  badgeVisibility = "hover_only",
  aspectRatio = "1 / 1",
  size = "compact",
  interactive = true,
  statusText,
  showStatus = true,
  onRetry,
  labels,
  className,
  frameClassName,
  mediaClassName,
  statusClassName,
  actionsSlot,
}: ImageGenerationProps) {
  const reduce = useReducedMotion() ?? false;
  const t = useMessages("imageGeneration", imageGenerationMessages, labels);
  const active =
    status === "queued" || status === "generating" || status === "refining";
  const mediaState = IMAGE_GEN_MEDIA_STATE[status];
  const resolvedStatusText = statusText ?? t(status);
  const resolvedLabel =
    label ??
    (prompt
      ? t("labelWithPrompt", { status: resolvedStatusText, prompt })
      : resolvedStatusText);

  return (
    <div
      data-slot="image-generation"
      data-state={status}
      aria-busy={active}
      className={cn("w-full", className)}
    >
      <div className={cn("w-full", size === "compact" && "max-w-60")}>
        <div
          role="img"
          aria-label={resolvedLabel}
          style={{ aspectRatio }}
          className={cn(
            "group relative isolate w-full overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface)]",
            frameClassName,
          )}
        >
          <motion.div
            aria-hidden={children ? undefined : true}
            initial={false}
            animate={
              reduce
                ? { opacity: mediaState.opacity }
                : {
                    filter: mediaState.filter,
                    opacity: mediaState.opacity,
                    scale: mediaState.scale,
                  }
            }
            transition={
              reduce ? { duration: 0 } : { duration: 0.4, ease: EASE_OUT }
            }
            className={cn(
              "absolute inset-0 [&>*]:size-full [&>*]:object-cover [&_img]:size-full [&_img]:object-cover",
              mediaClassName,
            )}
          >
            {children}
          </motion.div>

          <AnimatePresence initial={false}>
            {active ? (
              <motion.div
                key="dither-field"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: reduce ? 0 : 0.25, ease: EASE_OUT }}
                className="absolute inset-0"
              >
                <BeuiDitherField
                  interactive={interactive}
                  reduce={reduce}
                  status={status}
                  accentCluster={true}
                />
              </motion.div>
            ) : null}
          </AnimatePresence>

          {resolution && badgeVisibility !== "hidden" ? (
            <span
              className={cn(
                "pointer-events-none absolute top-2.5 left-2.5 z-10 rounded-full border border-[var(--border)]/80 bg-[var(--bg)]/82 px-2 py-0.5 font-mono text-[10.5px] tabular-nums text-[var(--muted)] backdrop-blur-sm",
                BADGE_VISIBILITY_CLASS[badgeVisibility],
              )}
            >
              {resolution}
            </span>
          ) : null}

          {actionsSlot}
        </div>

        {showStatus || prompt ? (
          <div className="mt-2.5 text-left">
            {showStatus ? (
              <div
                aria-live="polite"
                className={cn(
                  "flex min-h-5 items-center gap-2 text-[13px] font-medium text-[var(--fg)]",
                  status === "error" && "text-[var(--accent)]",
                  statusClassName,
                )}
              >
                <IconSwap id={active ? "active" : status}>
                  <BeuiDitherMark status={status} reduce={reduce} />
                </IconSwap>
                <AnimatePresence mode="popLayout" initial={false}>
                  <motion.span
                    key={resolvedStatusText}
                    initial={reduce ? false : { opacity: 0, y: 4 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={reduce ? undefined : { opacity: 0, y: -4 }}
                    transition={{
                      duration: reduce ? 0 : 0.15,
                      ease: EASE_OUT,
                    }}
                  >
                    {resolvedStatusText}
                  </motion.span>
                </AnimatePresence>
              </div>
            ) : null}
            {prompt ? (
              <p className="mt-0.5 truncate text-[11.5px] text-[var(--muted)]">
                {t("quotedPrompt", { prompt })}
              </p>
            ) : null}
          </div>
        ) : null}

        {status === "error" && onRetry ? (
          <motion.button
            type="button"
            onClick={onRetry}
            whileTap={reduce ? undefined : { scale: 0.96 }}
            transition={SPRING_PRESS}
            className="mt-2.5 inline-flex min-h-8 items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-3 text-[12px] font-medium text-[var(--fg)] outline-none transition-colors hover:border-[var(--accent)]/60"
          >
            <RotateCcw aria-hidden="true" className="size-3.5" />
            {t("retry")}
          </motion.button>
        ) : null}
      </div>
    </div>
  );
}
