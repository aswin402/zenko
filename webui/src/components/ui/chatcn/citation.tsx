"use client"

// Radix variant of registry/ui/citation.tsx, written by hand: Radix HoverCard does not open on
// keyboard focus, so this drives a Radix Popover from hover and focus with the same delays
// (200 ms open, 100 ms close) and the same look as the Base UI PreviewCard version.

import { Popover as PopoverPrimitive } from "radix-ui"
import * as React from "react"
import { buttonVariants } from "@/components/ui/chatcn/button"
import { CopyButton } from "@/components/ui/chatcn/copy-button"
import { getSourceDomain, type Source, SourceTile } from "@/components/ui/chatcn/sources"
import { ExternalLinkIcon } from "@/lib/chatcn-icons"
import { cn } from "@/lib/utils"

interface CitationSource extends Source {
  /** The exact passage that supports the claim. Highlighted inside `snippet` when found there. */
  quote?: string
}

interface CitationProps extends Omit<React.ComponentProps<"a">, "href" | "children"> {
  /** The number shown, matching the position in `Sources`. */
  index: number
  source: CitationSource
  /** `inline` is a small pill on the baseline; `superscript` is a raised number. */
  variant?: "inline" | "superscript"
  open?: boolean
  defaultOpen?: boolean
  onOpenChange?: (open: boolean) => void
}

/** Splits the snippet around the quote so the supporting passage can be highlighted. */
function highlight(snippet: string, quote?: string): React.ReactNode {
  if (!quote) return snippet
  const at = snippet.toLowerCase().indexOf(quote.toLowerCase())
  if (at < 0) return snippet
  return (
    <>
      {snippet.slice(0, at)}
      <mark className="bg-chatcn-fill-active text-chatcn-fg rounded-chatcn-xs box-decoration-clone px-0.5 py-px">
        {snippet.slice(at, at + quote.length)}
      </mark>
      {snippet.slice(at + quote.length)}
    </>
  )
}

function useCoarsePointer() {
  const [coarse, setCoarse] = React.useState(false)
  React.useEffect(() => {
    const mq = window.matchMedia("(pointer: coarse)")
    const update = () => setCoarse(mq.matches)
    update()
    mq.addEventListener("change", update)
    return () => mq.removeEventListener("change", update)
  }, [])
  return coarse
}

/**
 * An inline numbered source. Hover or focus opens a card with the title, the site and the
 * supporting excerpt highlighted. Pointer opens animate (180 ms from the pill); keyboard focus
 * opens instantly. On touch, the first tap opens the card instead of leaving the page.
 */
function Citation({
  index,
  source,
  variant = "inline",
  open: openProp,
  defaultOpen = false,
  onOpenChange,
  className,
  onClick,
  onPointerEnter,
  onPointerLeave,
  onFocus,
  onBlur,
  ...props
}: CitationProps) {
  const [openState, setOpenState] = React.useState(defaultOpen)
  const open = openProp ?? openState
  const [instant, setInstant] = React.useState(false)
  const timer = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  const setOpen = React.useCallback(
    (next: boolean) => {
      clearTimeout(timer.current)
      if (openProp === undefined) setOpenState(next)
      onOpenChange?.(next)
    },
    [openProp, onOpenChange],
  )
  React.useEffect(() => () => clearTimeout(timer.current), [])
  /** Same timing as the Base UI trigger: open after 200 ms, close after 100 ms. */
  const schedule = (next: boolean) => {
    clearTimeout(timer.current)
    if (next === open) return
    timer.current = setTimeout(() => setOpen(next), next ? 200 : 100)
  }
  const hover = {
    onPointerEnter: (event: React.PointerEvent) => {
      if (event.pointerType === "touch") return
      setInstant(false)
      schedule(true)
    },
    onPointerLeave: (event: React.PointerEvent) => {
      if (event.pointerType !== "touch") schedule(false)
    },
  }
  const coarse = useCoarsePointer()
  const domain = source.domain ?? getSourceDomain(source.url)
  const title = source.title ?? domain

  const trigger = (
    <PopoverPrimitive.Anchor asChild>
      <a
        href={source.url}
        target="_blank"
        rel="noreferrer"
        aria-label={`Source ${index}: ${title}`}
        data-slot="citation"
        data-variant={variant}
        data-popup-open={open ? "" : undefined}
        onPointerEnter={(event) => {
          onPointerEnter?.(event)
          hover.onPointerEnter(event)
        }}
        onPointerLeave={(event) => {
          onPointerLeave?.(event)
          hover.onPointerLeave(event)
        }}
        onFocus={(event) => {
          onFocus?.(event)
          // Keyboard focus opens at once, without animation.
          if (event.currentTarget.matches(":focus-visible")) {
            setInstant(true)
            setOpen(true)
          }
        }}
        onBlur={(event) => {
          onBlur?.(event)
          const next = event.relatedTarget as Node | null
          if (!next || !document.querySelector('[data-slot="citation-card"]')?.contains(next)) {
            schedule(false)
          }
        }}
        onClick={(event) => {
          onClick?.(event)
          if (coarse && !open) {
            event.preventDefault()
            setInstant(false)
            setOpen(true)
          }
        }}
        className={cn(
          "chatcn-focus relative tabular-nums no-underline select-none",
          "ease-chatcn-standard transition-[color,background-color] duration-150",
          // Extends the hit area to 24 px without changing the line box.
          "after:absolute after:-inset-1 after:content-[''] pointer-coarse:after:-inset-3",
          variant === "inline"
            ? cn(
                "rounded-chatcn-xs bg-chatcn-fill text-chatcn-fg-muted ms-1 inline-flex h-[1.125rem] min-w-[1.125rem] items-center justify-center px-1",
                "chatcn-text-12 relative -top-px align-baseline leading-none font-medium",
                "hover:bg-chatcn-fill-active hover:text-chatcn-fg data-[popup-open]:bg-chatcn-fill-active data-[popup-open]:text-chatcn-fg",
              )
            : cn(
                "rounded-chatcn-xs chatcn-text-12 text-chatcn-fg-subtle ms-px px-px leading-none font-medium",
                "hover:text-chatcn-fg data-[popup-open]:text-chatcn-fg",
              ),
          className,
        )}
        {...props}
      >
        {index}
      </a>
    </PopoverPrimitive.Anchor>
  )

  return (
    <PopoverPrimitive.Root open={open} onOpenChange={setOpen}>
      {variant === "superscript" ? <sup className="top-[-0.4em]">{trigger}</sup> : trigger}
      <PopoverPrimitive.Portal>
        <PopoverPrimitive.Content
          data-slot="citation-card"
          data-instant={instant ? "" : undefined}
          side="top"
          sideOffset={6}
          collisionPadding={8}
          // A preview card never takes focus from the text the reader is in.
          onOpenAutoFocus={(event) => event.preventDefault()}
          onCloseAutoFocus={(event) => event.preventDefault()}
          onPointerEnter={hover.onPointerEnter}
          onPointerLeave={hover.onPointerLeave}
          onBlur={(event) => {
            const next = event.relatedTarget as Node | null
            if (!next || !event.currentTarget.contains(next)) schedule(false)
          }}
          className={cn(
            "rounded-chatcn-lg bg-chatcn-surface shadow-chatcn-md z-50 w-80 max-w-[calc(100vw-1rem)] origin-(--radix-popover-content-transform-origin) p-3",
            "ease-chatcn-out transition-[opacity,scale] duration-180",
            "starting:scale-96 starting:opacity-0",
            "data-[state=closed]:scale-98 data-[state=closed]:opacity-0 data-[state=closed]:duration-140",
            // Radix unmounts at once unless an animation runs; this keyframe holds the exit.
            "data-[state=closed]:animate-[chatcn-shimmer_var(--tw-duration,150ms)]",
            // Opened by keyboard focus: no animation.
            "data-[instant]:animate-none data-[instant]:transition-none motion-reduce:transition-opacity",
          )}
        >
          <div className="flex min-w-0 items-center gap-2">
            <SourceTile source={source} className="size-4" />
            <span className="chatcn-text-12 text-chatcn-fg-subtle min-w-0 flex-1 truncate">
              {domain}
            </span>
            <span className="chatcn-text-12 text-chatcn-fg-subtle font-medium tabular-nums">
              {index}
            </span>
          </div>
          <p className="chatcn-text-14 text-chatcn-fg mt-2 line-clamp-2 font-medium text-balance">
            {title}
          </p>
          {source.snippet ? (
            <p className="chatcn-text-13 text-chatcn-fg-muted mt-1 line-clamp-4 text-pretty">
              {highlight(source.snippet, source.quote)}
            </p>
          ) : null}
          <div className="border-chatcn-border -mx-1.5 mt-3 -mb-1.5 flex items-center gap-1 border-t pt-1.5">
            <a
              href={source.url}
              target="_blank"
              rel="noreferrer"
              className={cn(buttonVariants({ variant: "ghost", size: "xs" }), "me-auto")}
            >
              <ExternalLinkIcon />
              Open source
            </a>
            <CopyButton value={source.url} label="Copy link" size="icon-xs" />
          </div>
        </PopoverPrimitive.Content>
      </PopoverPrimitive.Portal>
    </PopoverPrimitive.Root>
  )
}

export type { CitationProps, CitationSource }
export { Citation }
