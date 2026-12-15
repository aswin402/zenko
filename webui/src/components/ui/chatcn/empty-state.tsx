"use client"

import * as React from "react"
import { Suggestion, Suggestions } from "@/components/ui/chatcn/suggestions"
import {
  BreezeGreetingText,
  type EmptyGreetingAnimationId,
} from "@/components/breeze/GreetingTextAnimations"
import { cn } from "@/lib/utils"

const ROTATING_SUBTITLE_HINTS: readonly string[] = [
  "Ask Zenko anything — code, debug, research, or orchestrate tasks.",
  "Drop files, search workspace folders, or paste screenshots with Ctrl+V.",
  "Synthesize research, inspect architecture graphs, or ship verified fixes.",
  "Run multi-agent workflows, manage memory, or automate recurring checks.",
]

type EmptySubtitleVariant =
  | "classic"
  | "persona_dynamic"
  | "minimal_mono"
  | "status_pill"
  | "editorial_italic"
  | "rotating_hints"
  | "hidden"

interface EmptyStateSuggestion {
  label: string
  /** The full prompt, when it differs from the label. */
  prompt?: string
  icon?: React.ReactNode
}

interface EmptyStateProps extends Omit<React.ComponentProps<"div">, "title"> {
  /** The greeting: "Good evening, Daniel". */
  title: React.ReactNode
  /** One line under the greeting. */
  description?: React.ReactNode
  /** Visual presentation style for the subtitle beneath the greeting. */
  subtitleVariant?: EmptySubtitleVariant
  /** Optional kinetic Breeze text animation applied when title is a text string. */
  greetingAnimation?: EmptyGreetingAnimationId
  /** Optional small persona/agent badge label when subtitleVariant is `persona_dynamic`. */
  personaBadge?: string
  /** The composer. Rendered between the greeting and the suggestions. */
  composer?: React.ReactNode
  /** Up to four starters. More are ignored: a long menu is a worse start than a blank field. */
  suggestions?: EmptyStateSuggestion[]
  onSuggestion?: (prompt: string) => void
  /** `center` sits in the middle of the space, `top` starts a third of the way down, aligned to the start. */
  align?: "center" | "top"
}

/**
 * The first screen of a chat: a greeting, one line, the composer and up to four suggestions.
 * No illustration and no logo. The greeting fades in once; suggestions stagger once.
 */
function EmptyState({
  title,
  description,
  subtitleVariant = "classic",
  greetingAnimation = "none",
  personaBadge,
  composer,
  suggestions = [],
  onSuggestion,
  align = "center",
  className,
  children,
  ...props
}: EmptyStateProps) {
  const centered = align === "center"
  const items = suggestions.slice(0, 4)
  const [hintIdx, setHintIdx] = React.useState(0)

  React.useEffect(() => {
    if (subtitleVariant !== "rotating_hints") return
    const timer = window.setInterval(() => {
      setHintIdx((idx) => (idx + 1) % ROTATING_SUBTITLE_HINTS.length)
    }, 4500)
    return () => window.clearInterval(timer)
  }, [subtitleVariant])

  const effectiveDesc =
    subtitleVariant === "hidden"
      ? null
      : subtitleVariant === "rotating_hints"
        ? hintIdx === 0 && description
          ? description
          : ROTATING_SUBTITLE_HINTS[hintIdx]
        : description

  return (
    <div
      data-slot="empty-state"
      data-align={align}
      className={cn(
        "mx-auto flex w-full max-w-[720px] flex-1 flex-col px-4 sm:px-6",
        // Optical center: 24 px above the true middle, where a centered block looks centered.
        centered
          ? "items-center justify-center pt-12 pb-24 text-center"
          : "items-start pt-[14vh] pb-12",
        className,
      )}
      {...props}
    >
      <div
        className={cn(
          "flex flex-col gap-2",
          centered && "items-center",
          "ease-chatcn-out transition-[opacity,translate] duration-300 starting:translate-y-1 starting:opacity-0",
          "motion-reduce:starting:translate-y-0",
        )}
      >
        <h2
          data-slot="empty-state-title"
          data-greeting-animation={greetingAnimation}
          className="chatcn-text-24 sm:chatcn-text-32 text-chatcn-fg font-medium text-balance"
        >
          {typeof title === "string" ? (
            <BreezeGreetingText text={title} animation={greetingAnimation} />
          ) : (
            title
          )}
        </h2>
        {effectiveDesc ? (
          subtitleVariant === "status_pill" ? (
            <div
              data-slot="empty-state-subtitle"
              data-subtitle-variant={subtitleVariant}
              className="mt-1 inline-flex max-w-[56ch] items-center gap-2 rounded-full border border-[var(--border)]/75 bg-[var(--surface)]/72 px-3 py-1 text-[12.5px] text-[var(--muted)] backdrop-blur-sm"
            >
              <span
                aria-hidden="true"
                className="size-1.5 shrink-0 rounded-full bg-[var(--accent)]"
              />
              <span className="truncate">{effectiveDesc}</span>
            </div>
          ) : subtitleVariant === "persona_dynamic" ? (
            <p
              data-slot="empty-state-subtitle"
              data-subtitle-variant={subtitleVariant}
              className="inline-flex max-w-[56ch] flex-wrap items-center justify-center gap-2 text-[14px] text-[var(--muted)] text-pretty"
            >
              {personaBadge ? (
                <span className="inline-flex items-center gap-1 rounded-full border border-[var(--accent)]/35 bg-[color-mix(in_srgb,var(--accent)_10%,var(--surface))] px-2 py-0.5 font-mono text-[10px] font-medium text-[var(--accent)]">
                  <span aria-hidden="true" className="size-1.5 rounded-full bg-[var(--accent)]" />
                  <span>{personaBadge}</span>
                </span>
              ) : null}
              <span>{effectiveDesc}</span>
            </p>
          ) : subtitleVariant === "minimal_mono" ? (
            <p
              data-slot="empty-state-subtitle"
              data-subtitle-variant={subtitleVariant}
              className="max-w-[58ch] font-mono text-[12.5px] tracking-[-0.01em] text-[var(--muted)]/85 text-pretty"
            >
              {effectiveDesc}
            </p>
          ) : subtitleVariant === "editorial_italic" ? (
            <p
              data-slot="empty-state-subtitle"
              data-subtitle-variant={subtitleVariant}
              className="max-w-[52ch] text-[15px] italic tracking-[0.01em] text-[var(--muted)]/90 text-pretty"
            >
              {effectiveDesc}
            </p>
          ) : (
            <p
              data-slot="empty-state-subtitle"
              data-subtitle-variant={subtitleVariant}
              className="chatcn-text-15 text-chatcn-fg-muted max-w-[52ch] text-pretty transition-opacity duration-200"
            >
              {effectiveDesc}
            </p>
          )
        ) : null}
      </div>

      {composer ? <div className="mt-8 w-full text-start">{composer}</div> : null}

      {items.length > 0 ? (
        <Suggestions
          variant={centered ? "chips" : "rows"}
          className={cn(
            composer ? "mt-4" : "mt-8",
            centered ? "items-center [&>[role=group]]:justify-center" : "w-full",
          )}
        >
          {items.map((item) => (
            <Suggestion
              key={item.label}
              icon={item.icon}
              value={item.prompt ?? item.label}
              onSelect={onSuggestion}
            >
              {item.label}
            </Suggestion>
          ))}
        </Suggestions>
      ) : null}

      {children}
    </div>
  )
}

export type { EmptyStateProps, EmptyStateSuggestion, EmptySubtitleVariant }
export { EmptyState }
