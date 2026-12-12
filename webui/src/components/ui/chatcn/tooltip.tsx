"use client"

import { Tooltip as TooltipPrimitive } from "radix-ui"
import type * as React from "react"
import { cn } from "@/lib/utils"
import { useZenkoTooltipConfig } from "@/components/ui/Tooltip"

const CHATCN_TOOLTIP_STYLE: Readonly<Record<string, string>> = {
  accent_edge:
    "border border-[color-mix(in_srgb,var(--accent)_36%,var(--border))] bg-[var(--card)]/96 text-[var(--fg)] shadow-chatcn-md backdrop-blur-md",
  shadcn_tooltip:
    "border border-transparent bg-[var(--fg)] text-[var(--bg)] shadow-md",
  chatcn_tooltip:
    "border border-[var(--border)] bg-[var(--card)] text-[var(--fg)] shadow-chatcn-md",
  skiper43_vercel:
    "border border-[color-mix(in_srgb,var(--fg)_18%,transparent)] bg-[var(--fg)] text-[var(--bg)] shadow-chatcn-md tracking-[-0.015em]",
  solid_contrast:
    "border border-transparent bg-[var(--fg)] text-[var(--bg)] shadow-chatcn-md",
  solid_ink:
    "border border-transparent bg-[var(--fg)] text-[var(--bg)] shadow-chatcn-md",
  accent_solid:
    "border border-transparent bg-[var(--accent)] text-[var(--primary-fg)] shadow-chatcn-md",
  soft_card:
    "border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] shadow-chatcn-md",
  quiet_matte:
    "border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)]/90 shadow-chatcn-md",
  minimal_glass:
    "border border-[var(--border)]/70 bg-[var(--surface)]/75 text-[var(--fg)] shadow-chatcn-md backdrop-blur-xl",
  minimal_mono:
    "border border-[var(--border)] bg-[var(--bg)] font-mono text-[11px] text-[var(--fg)] shadow-chatcn-sm",
  kobra_hover_card:
    "border border-[var(--border)] border-l-2 border-l-[var(--accent)] bg-[var(--surface)]/98 text-[var(--fg)] shadow-chatcn-md backdrop-blur-md",
  skiper101_arrow:
    "border border-[var(--border)] bg-[var(--surface)] text-[var(--fg)] shadow-chatcn-md",
  skecher_gooey:
    "border border-transparent bg-[var(--fg)] text-[var(--bg)] shadow-chatcn-md",
}

const CHATCN_TOOLTIP_SHAPE: Readonly<Record<string, string>> = {
  pill: "rounded-full px-2.5 py-1",
  rounded: "rounded-chatcn-sm px-2 py-1",
  sharp: "rounded-[4px] px-2 py-0.5",
}

/**
 * Wrap the app once. After the first tooltip opens, the next ones open instantly, the way
 * native toolbars behave.
 */
function TooltipProvider({
  delayDuration: delay = 500,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Provider>) {
  return <TooltipPrimitive.Provider skipDelayDuration={400} delayDuration={delay} {...props} />
}

interface TooltipProps {
  content: React.ReactNode
  children: React.ReactElement
  side?: "top" | "bottom" | "left" | "right"
  align?: "start" | "center" | "end"
  /** A shortcut hint shown after the label, for example `⌘C`. */
  shortcut?: React.ReactNode
}

const CHATCN_TOOLTIP_ARROW_POS: Readonly<Record<"top" | "bottom" | "left" | "right", string>> = {
  top: "-bottom-[5px] left-1/2 -translate-x-1/2 border-b border-r",
  bottom: "-top-[5px] left-1/2 -translate-x-1/2 border-t border-l",
  left: "-right-[5px] top-1/2 -translate-y-1/2 border-t border-r",
  right: "-left-[5px] top-1/2 -translate-y-1/2 border-b border-l",
}

function Tooltip({ content, children, side = "top", align = "center", shortcut }: TooltipProps) {
  const cfg = useZenkoTooltipConfig()
  if (!cfg.enabled) return children

  const styleCls = CHATCN_TOOLTIP_STYLE[cfg.style] || CHATCN_TOOLTIP_STYLE.accent_edge
  const shapeCls =
    cfg.style === "skiper43_vercel"
      ? "rounded-[7px] px-2.5 py-1"
      : CHATCN_TOOLTIP_SHAPE[cfg.shape] || CHATCN_TOOLTIP_SHAPE.rounded

  return (
    <TooltipPrimitive.Root>
      <TooltipPrimitive.Trigger asChild>{children}</TooltipPrimitive.Trigger>
      <TooltipPrimitive.Portal>
        <TooltipPrimitive.Content
          collisionPadding={5}
          side={side}
          align={align}
          sideOffset={8}
          data-slot="tooltip"
          data-tooltip-style={cfg.style}
          data-tooltip-shape={cfg.shape}
          data-tooltip-motion={cfg.motion}
          className={cn(
            "relative z-[10000]",
            "chatcn-text-12 flex max-w-xs origin-(--radix-tooltip-content-transform-origin) items-center gap-2 font-medium text-pretty",
            shapeCls,
            styleCls,
            cfg.motion === "instant"
              ? "transition-none"
              : "ease-chatcn-out transition-[opacity,scale] duration-125",
            cfg.motion !== "instant" &&
              "data-[state=closed]:scale-97 data-[state=closed]:opacity-0 data-[state=closed]:duration-100 starting:scale-97 starting:opacity-0 data-[state=closed]:animate-[chatcn-exit-hold_var(--tw-duration,150ms)]",
            "data-[state=instant-open]:transition-none motion-reduce:transition-opacity motion-reduce:data-[state=closed]:scale-100 motion-reduce:starting:scale-100",
            cfg.chromeClass,
          )}
        >
          {cfg.style === "skecher_gooey" ? (
            <span
              aria-hidden="true"
              className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]"
            />
          ) : null}
          {content}
          {shortcut ? <span className="font-normal opacity-60">{shortcut}</span> : null}
          {cfg.style === "skiper101_arrow" ? (
            <span
              aria-hidden="true"
              className={cn(
                "pointer-events-none absolute size-2 rotate-45 border-[var(--border)] bg-[var(--surface)]",
                CHATCN_TOOLTIP_ARROW_POS[side],
              )}
            />
          ) : null}
        </TooltipPrimitive.Content>
      </TooltipPrimitive.Portal>
    </TooltipPrimitive.Root>
  )
}

export type { TooltipProps }
export { Tooltip, TooltipProvider }
