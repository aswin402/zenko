"use client"

import * as React from "react"
import {
  ArrowDown,
  ChevronDown,
  ChevronsDown,
  CornerRightDown,
  MoveDown,
  type LucideIcon,
} from "lucide-react"
import { useConversation } from "@/components/ui/chatcn/conversation"
import { cn } from "@/lib/utils"

type ScrollToBottomStyle =
  | "floating_circle"
  | "pill_label"
  | "minimal_glass"
  | "accent_ring"
  | "compact_square"
  | "shadow_drop"

type ScrollToBottomIconKey =
  | "arrow_down"
  | "chevron_down"
  | "chevrons_down"
  | "corner_down"
  | "move_down"

type ScrollToBottomPosition = "center" | "left" | "right"

const SCROLL_ICON_MAP: Readonly<Record<ScrollToBottomIconKey, LucideIcon>> = {
  arrow_down: ArrowDown,
  chevron_down: ChevronDown,
  chevrons_down: ChevronsDown,
  corner_down: CornerRightDown,
  move_down: MoveDown,
}

const SCROLL_STYLE_CLASS: Readonly<Record<ScrollToBottomStyle, string>> = {
  floating_circle:
    "h-8 rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] shadow-chatcn-md px-2 hover:border-[var(--border-strong)] hover:text-[var(--fg)]",
  pill_label:
    "h-8 rounded-full border border-[var(--border)] bg-[var(--card)] text-[var(--fg)]/85 shadow-chatcn-md px-3 gap-1.5 hover:border-[var(--border-strong)] hover:text-[var(--fg)]",
  minimal_glass:
    "h-8 rounded-full border border-[var(--border)]/70 bg-[color-mix(in_srgb,var(--surface)_74%,transparent)] backdrop-blur-md text-[var(--fg)]/85 shadow-sm px-2.5 hover:text-[var(--fg)]",
  accent_ring:
    "h-8 rounded-full border border-[color-mix(in_srgb,var(--accent)_52%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_10%,var(--card))] text-[var(--accent)] shadow-[0_6px_20px_-8px_color-mix(in_srgb,var(--accent)_45%,transparent)] px-2.5 hover:bg-[color-mix(in_srgb,var(--accent)_16%,var(--card))]",
  compact_square:
    "h-8 rounded-[9px] border border-[var(--border)] bg-[var(--card)] text-[var(--muted)] shadow-sm px-2 hover:border-[var(--border-strong)] hover:text-[var(--fg)]",
  shadow_drop:
    "h-9 rounded-full border border-[var(--border-strong)]/70 bg-[var(--card)] text-[var(--fg)] shadow-[0_12px_28px_-6px_rgba(0,0,0,0.55)] px-2.5 hover:bg-[var(--surface)]",
}

const SCROLL_POSITION_CLASS: Readonly<Record<ScrollToBottomPosition, string>> = {
  center: "inset-x-0 mx-auto",
  left: "left-5 sm:left-14 md:left-16",
  right: "right-5 sm:right-14 md:right-16",
}

interface ScrollToBottomButtonProps extends Omit<React.ComponentProps<"button">, "children"> {
  buttonStyle?: ScrollToBottomStyle
  iconKey?: ScrollToBottomIconKey
  unreadCount?: number
  staticPreview?: boolean
}

function ScrollToBottomButton({
  buttonStyle = "floating_circle",
  iconKey = "arrow_down",
  unreadCount = 0,
  staticPreview = false,
  className,
  ...props
}: ScrollToBottomButtonProps) {
  const Icon = SCROLL_ICON_MAP[iconKey] || ArrowDown
  const showTextLabel = buttonStyle === "pill_label"
  const [shown, setShown] = React.useState(unreadCount)
  if (unreadCount > 0 && unreadCount !== shown) setShown(unreadCount)

  return (
    <button
      type="button"
      data-slot="scroll-to-bottom"
      data-scroll-style={buttonStyle}
      data-scroll-icon={iconKey}
      className={cn(
        "chatcn-focus flex w-fit cursor-pointer items-center justify-center chatcn-text-13 font-medium tabular-nums select-none",
        "active:scale-(--chatcn-press-scale) [&_svg]:size-4 [&_svg]:shrink-0",
        "ease-chatcn-out transition-[opacity,translate,color,scale,background-color,border-color] duration-150",
        "pointer-coarse:after:absolute pointer-coarse:after:-inset-1.5 pointer-coarse:after:content-['']",
        SCROLL_STYLE_CLASS[buttonStyle] || SCROLL_STYLE_CLASS.floating_circle,
        staticPreview && "relative",
        className,
      )}
      {...props}
    >
      <Icon aria-hidden="true" />
      {showTextLabel && unreadCount === 0 ? (
        <span className="whitespace-nowrap text-[12px]">Jump to latest</span>
      ) : null}
      <span
        aria-hidden="true"
        data-slot="scroll-to-bottom-count"
        data-open={unreadCount > 0 ? "" : undefined}
        className={cn(
          "grid grid-cols-[0fr] opacity-0 data-[open]:grid-cols-[1fr] data-[open]:opacity-100",
          "ease-chatcn-out transition-[grid-template-columns,opacity] duration-200",
          "motion-reduce:transition-opacity",
        )}
      >
        <span className="overflow-hidden whitespace-nowrap">
          <span className="ps-1.5 pe-0.5 text-[12px]">{shown > 99 ? "99+" : shown} new</span>
        </span>
      </span>
    </button>
  )
}

interface ScrollToBottomProps extends Omit<React.ComponentProps<"button">, "children"> {
  when?: "far" | "away"
  showUnread?: boolean
  visible?: boolean
  buttonStyle?: ScrollToBottomStyle
  iconKey?: ScrollToBottomIconKey
  position?: ScrollToBottomPosition
}

function ScrollToBottom({
  when = "far",
  showUnread = true,
  visible,
  buttonStyle = "floating_circle",
  iconKey = "arrow_down",
  position = "center",
  className,
  onClick,
  ...props
}: ScrollToBottomProps) {
  const ctx = useConversation()
  if (!ctx) throw new Error("ScrollToBottom must be used inside Conversation.")
  const { isAtBottom, isFar, unread, scrollToBottom } = ctx
  const show = visible ?? (when === "away" ? !isAtBottom : isFar || (!isAtBottom && unread > 0))
  const count = showUnread && unread > 0 ? unread : 0
  const label = count
    ? `${count} new ${count === 1 ? "message" : "messages"}, scroll to latest`
    : "Scroll to latest"

  return (
    <ScrollToBottomButton
      aria-label={label}
      aria-hidden={show ? undefined : true}
      tabIndex={show ? undefined : -1}
      data-visible={show ? "" : undefined}
      data-scroll-position={position}
      buttonStyle={buttonStyle}
      iconKey={iconKey}
      unreadCount={count}
      onClick={(event) => {
        onClick?.(event)
        if (!event.defaultPrevented) scrollToBottom({ behavior: "smooth" })
      }}
      className={cn(
        "absolute bottom-4 z-10",
        SCROLL_POSITION_CLASS[position] || SCROLL_POSITION_CLASS.center,
        show
          ? "translate-y-0 opacity-100"
          : "pointer-events-none translate-y-1 opacity-0 duration-110",
        "motion-reduce:translate-y-0 motion-reduce:transition-opacity",
        className,
      )}
      {...props}
    />
  )
}

export type {
  ScrollToBottomButtonProps,
  ScrollToBottomIconKey,
  ScrollToBottomPosition,
  ScrollToBottomProps,
  ScrollToBottomStyle,
}
export { ScrollToBottom, ScrollToBottomButton }
