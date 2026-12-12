"use client"

import * as React from "react"
import { Button } from "@/components/ui/chatcn/button"
import { ShimmerText } from "@/components/ui/chatcn/shimmer-text"
import { Tooltip } from "@/components/ui/chatcn/tooltip"
import {
  type ReadAloudStatus,
  splitSentences,
  type UseChatcnReadAloudOptions,
  useChatcnReadAloud,
} from "@/hooks/use-chatcn-read-aloud"
import {
  CircleAlertIcon,
  PauseIcon,
  PlayIcon,
  RotateCcwIcon,
  SquareIcon,
  Volume2Icon,
  XIcon,
} from "@/lib/chatcn-icons"
import { cn } from "@/lib/utils"

/* -------------------------------------------------------------------------------------------------
 * Helpers & Variant Table
 * -----------------------------------------------------------------------------------------------*/

const DEFAULT_RATES = [1, 1.25, 1.5, 2]
const TIMES = "×"

export type ReadAloudVariant = "icon_button" | "pill_player" | "waveform_mini" | "minimal_label"

interface ReadAloudIdleSpec {
  className: string
  showLabel: boolean
  showMiniBars: boolean
}

const READ_ALOUD_IDLE_SPECS: Readonly<Record<ReadAloudVariant, ReadAloudIdleSpec>> = {
  icon_button: {
    className:
      "size-7 rounded-full text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
    showLabel: false,
    showMiniBars: false,
  },
  pill_player: {
    className:
      "h-7 rounded-full border border-[var(--border)] bg-[var(--surface)]/90 px-2.5 gap-1.5 text-[11.5px] font-medium text-[var(--fg)]/85 hover:border-[var(--accent)]/55 hover:text-[var(--fg)]",
    showLabel: true,
    showMiniBars: false,
  },
  waveform_mini: {
    className:
      "h-7 rounded-full border border-[color-mix(in_srgb,var(--accent)_36%,var(--border))] bg-[color-mix(in_srgb,var(--accent)_9%,var(--surface))] px-2.5 gap-1.5 text-[11.5px] font-medium text-[var(--accent)] hover:bg-[color-mix(in_srgb,var(--accent)_16%,var(--surface))]",
    showLabel: false,
    showMiniBars: true,
  },
  minimal_label: {
    className:
      "h-7 rounded-full border-0 bg-transparent px-1.5 gap-1.5 text-[11.5px] text-[var(--muted)] hover:text-[var(--fg)]",
    showLabel: true,
    showMiniBars: false,
  },
}

const EQ_BAR_PRESETS: ReadonlyArray<{ delayMs: number; durMs: number; restPct: number }> = [
  { delayMs: 0, durMs: 780, restPct: 38 },
  { delayMs: 140, durMs: 640, restPct: 72 },
  { delayMs: 260, durMs: 880, restPct: 95 },
  { delayMs: 110, durMs: 700, restPct: 62 },
  { delayMs: 220, durMs: 820, restPct: 44 },
]

function normalizeReadAloudVariant(variant?: string): ReadAloudVariant {
  if (variant && Object.prototype.hasOwnProperty.call(READ_ALOUD_IDLE_SPECS, variant)) {
    return variant as ReadAloudVariant
  }
  return "icon_button"
}

function formatTime(seconds: number) {
  const total = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0))
  const m = Math.floor(total / 60)
  return `${m}:${String(total % 60).padStart(2, "0")}`
}

const iconButton = cn(
  "chatcn-focus relative grid shrink-0 cursor-pointer place-items-center rounded-full select-none",
  "ease-chatcn-standard transition-[background-color,color,scale] duration-150 active:scale-(--chatcn-press-scale-icon) active:duration-100",
  "pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5 pointer-coarse:after:content-['']",
)

/**
 * Animated 5-bar soundwave equalizer replacing the legacy static progress line.
 * Strictly inherits active global theme tokens (`var(--accent)`, `var(--muted)`).
 */
function ReadAloudWave({ status }: { status: "loading" | "playing" | "paused" }) {
  return (
    <span
      data-slot="read-aloud-wave"
      data-wave-state={status}
      aria-hidden="true"
      className="ms-1 inline-flex h-3.5 items-center gap-[2.5px] px-0.5"
    >
      {EQ_BAR_PRESETS.map((bar, idx) => (
        <span
          key={idx}
          className={cn(
            "h-full w-[2.5px] rounded-full transition-colors duration-150",
            status === "playing" && "zenko-ra-eq-bar bg-[var(--accent)]",
            status === "loading" && "zenko-ra-prep-bar bg-[var(--accent)]/75",
            status === "paused" && "bg-[var(--muted)]/55",
          )}
          style={
            status === "paused"
              ? { transform: "scaleY(0.28)" }
              : ({
                  animationDelay: `${bar.delayMs}ms`,
                  ["--ra-dur" as string]: `${bar.durMs}ms`,
                } as React.CSSProperties)
          }
        />
      ))}
    </span>
  )
}

/* -------------------------------------------------------------------------------------------------
 * ReadAloudPlayer
 * -----------------------------------------------------------------------------------------------*/

interface ReadAloudPlayerProps
  extends Omit<React.ComponentProps<"div">, "children" | "onToggle" | "onRateChange"> {
  status: Exclude<ReadAloudStatus, "idle">
  /** 0 to 1. */
  progress?: number
  /** Seconds read so far. */
  elapsed?: number
  /** Total seconds, when known. */
  duration?: number
  /** Zero-based index of the sentence currently being spoken. */
  sentenceIndex?: number
  /** Total speakable sentences extracted from output markdown. */
  sentenceCount?: number
  rate?: number
  /** Speeds the speed button cycles through. Default 1, 1.25, 1.5 and 2. */
  rates?: number[]
  onRateChange?: (rate: number) => void
  onToggle?: () => void
  onStop?: () => void
  onRetry?: () => void
  /** Shown on `error`. Say how to fix it. */
  errorText?: React.ReactNode
  /** Skip the enter transition, for players opened from the keyboard. */
  instant?: boolean
}

/**
 * Compact animated Read Aloud player capsule: Play/Pause, live animated soundwave equalizer
 * (no horizontal progress bar line), live sentence counter (`1/5`), elapsed timer, speed cycle,
 * and Stop button. Keeps a 28 px height so message action rows never shift.
 */
function ReadAloudPlayer({
  status,
  elapsed = 0,
  duration,
  sentenceIndex = -1,
  sentenceCount = 0,
  rate = 1,
  rates = DEFAULT_RATES,
  onRateChange,
  onToggle,
  onStop,
  onRetry,
  errorText,
  instant = false,
  className,
  ...props
}: ReadAloudPlayerProps) {
  const playing = status === "playing"
  const loading = status === "loading"
  const nextRate = rates[(rates.indexOf(rate) + 1) % rates.length] ?? rates[0] ?? 1
  const rateChars = Math.max(...[...rates, rate].map((r) => `${r}${TIMES}`.length)) - 0.5
  const showSentenceCounter = sentenceCount > 1 && sentenceIndex >= 0

  const surface = cn(
    "inline-flex h-7 max-w-full min-w-0 items-center gap-1 rounded-full border bg-[var(--surface)] ps-0.5 pe-1 text-[var(--fg)] transition-colors duration-150",
    playing || loading
      ? "border-[color-mix(in_srgb,var(--accent)_48%,var(--border))]"
      : "border-[var(--border)]",
    !instant && "duration-150",
    className,
  )

  if (status === "error")
    return (
      <div
        role="alert"
        data-slot="read-aloud-player"
        data-read-aloud-state="error"
        className={cn(surface, "gap-1.5 ps-2.5")}
        {...props}
      >
        <CircleAlertIcon aria-hidden="true" className="size-3.5 shrink-0 text-[var(--accent)]" />
        <span className="chatcn-text-12 min-w-0 truncate text-[var(--muted)]">
          {errorText ?? "Audio could not load. Retry, or check Settings -> Text-to-Speech."}
        </span>
        {onRetry ? (
          <Button size="xs" onClick={onRetry} className="h-6 rounded-full px-2 text-[var(--fg)]">
            <RotateCcwIcon />
            Retry
          </Button>
        ) : null}
        {onStop ? (
          <button
            type="button"
            aria-label="Close player"
            onClick={onStop}
            className={cn(
              iconButton,
              "size-6 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] [&_svg]:size-3.5",
            )}
          >
            <XIcon />
          </button>
        ) : null}
      </div>
    )

  return (
    <div
      role="group"
      aria-label="Read aloud"
      data-slot="read-aloud-player"
      data-read-aloud-state={status}
      className={surface}
      {...props}
    >
      <Tooltip content={loading ? "Cancel speech" : playing ? "Pause" : "Resume"}>
        <button
          type="button"
          aria-label={loading ? "Cancel" : playing ? "Pause" : "Resume"}
          onClick={onToggle}
          className={cn(
            iconButton,
            "size-6 [&_svg]:size-3",
            playing || loading
              ? "bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90"
              : "bg-[var(--fg)] text-[var(--bg)] hover:opacity-90",
          )}
        >
          <span
            key={loading ? "loading" : playing ? "pause" : "play"}
            className="grid place-items-center"
          >
            {loading ? (
              <Volume2Icon className="size-3 animate-pulse" />
            ) : playing ? (
              <PauseIcon className="fill-current" />
            ) : (
              <PlayIcon className="fill-current ltr:translate-x-px rtl:-translate-x-px rtl:-scale-x-100" />
            )}
          </span>
        </button>
      </Tooltip>

      <ReadAloudWave status={status} />

      {loading ? (
        <ShimmerText active className="chatcn-text-12 ms-1 shrink-0 whitespace-nowrap">
          {showSentenceCounter ? `Preparing ${sentenceIndex + 1}/${sentenceCount}` : "Preparing…"}
        </ShimmerText>
      ) : (
        <span
          data-slot="read-aloud-time"
          className="chatcn-text-12 ms-1 inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap font-mono text-[11px] tabular-nums text-[var(--muted)]"
        >
          {showSentenceCounter ? (
            <span data-slot="read-aloud-sentence-counter" className="text-[var(--fg)]/85">
              {`${sentenceIndex + 1}/${sentenceCount}`}
            </span>
          ) : null}
          <span>
            {formatTime(elapsed)}
            {duration ? (
              <span className="opacity-65">
                <span aria-hidden="true"> / </span>
                <span className="sr-only"> of </span>
                {formatTime(duration)}
              </span>
            ) : null}
          </span>
        </span>
      )}

      <Tooltip content={`Playback speed ${rate}${TIMES} (click for ${nextRate}${TIMES})`}>
        <button
          type="button"
          aria-label={`Speed ${rate}${TIMES}. Change to ${nextRate}${TIMES}`}
          onClick={() => onRateChange?.(nextRate)}
          disabled={!onRateChange}
          style={{ minWidth: `calc(${rateChars}ch + 0.5rem)` }}
          className={cn(
            iconButton,
            "chatcn-text-12 h-6 px-1 font-mono text-[11px] font-medium tabular-nums text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
            "disabled:pointer-events-none disabled:opacity-50",
          )}
        >
          <span dir="ltr">{`${rate}${TIMES}`}</span>
        </button>
      </Tooltip>

      <Tooltip content="Stop reading">
        <button
          type="button"
          aria-label="Stop reading"
          onClick={onStop}
          className={cn(
            iconButton,
            "size-6 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] [&_svg]:size-2.5",
          )}
        >
          <SquareIcon className="fill-current" />
        </button>
      </Tooltip>

      <span aria-live="polite" className="sr-only">
        {loading ? "Preparing speech" : playing ? "Reading aloud" : "Paused"}
      </span>
    </div>
  )
}

/* -------------------------------------------------------------------------------------------------
 * ReadAloud
 * -----------------------------------------------------------------------------------------------*/

interface ReadAloudProps
  extends UseChatcnReadAloudOptions,
    Omit<React.ComponentProps<"div">, "children" | "onError" | "onRateChange" | "lang"> {
  /** Visual trigger variant from Appearance Studio (`icon_button`, `pill_player`, `waveform_mini`, `minimal_label`). */
  variant?: ReadAloudVariant | string
  /** Speeds the speed button cycles through. Default 1, 1.25, 1.5 and 2. */
  rates?: number[]
  /** Tooltip and accessible name of the idle button. Default "Read aloud". */
  label?: string
  disabled?: boolean
}

/**
 * Sentence-by-sentence Read Aloud control for assistant output markdown.
 * Idle button adapts to the selected Appearance Studio variant and smoothly opens
 * into the live animated equalizer player capsule when clicked.
 */
function ReadAloud({
  text,
  src,
  timings,
  onSynthesize,
  speech,
  lang,
  voice,
  rate,
  defaultRate,
  onRateChange,
  onSentenceChange,
  onEnd,
  onError,
  variant = "icon_button",
  rates = DEFAULT_RATES,
  label = "Read aloud",
  disabled = false,
  className,
  ...props
}: ReadAloudProps) {
  const reader = useChatcnReadAloud({
    text,
    src,
    timings,
    onSynthesize,
    speech,
    lang,
    voice,
    rate,
    defaultRate,
    onRateChange,
    onSentenceChange,
    onEnd,
    onError,
  })
  const [instant, setInstant] = React.useState(false)
  const idleRef = React.useRef<HTMLButtonElement>(null)
  const wrapRef = React.useRef<HTMLDivElement>(null)
  const wasOpen = React.useRef(false)

  const normalizedVariant = normalizeReadAloudVariant(variant)
  const idleSpec = READ_ALOUD_IDLE_SPECS[normalizedVariant]
  const open = reader.status !== "idle"

  React.useEffect(() => {
    if (wasOpen.current && !open && wrapRef.current?.contains(document.activeElement))
      idleRef.current?.focus()
    if (!wasOpen.current && open && instant)
      wrapRef.current?.querySelector<HTMLButtonElement>("button")?.focus()
    wasOpen.current = open
  })
  const focusWithin = () => wrapRef.current?.contains(document.activeElement) ?? false

  return (
    <div
      ref={wrapRef}
      data-slot="read-aloud"
      data-read-aloud-variant={normalizedVariant}
      data-read-aloud-state={reader.status}
      className="inline-flex min-w-0 items-center"
      {...props}
    >
      {open ? (
        <ReadAloudPlayer
          status={reader.status as Exclude<ReadAloudStatus, "idle">}
          progress={reader.progress}
          elapsed={reader.elapsed}
          duration={reader.duration}
          sentenceIndex={reader.sentence}
          sentenceCount={reader.sentenceCount}
          rate={reader.rate}
          rates={rates}
          onRateChange={reader.setRate}
          onToggle={reader.toggle}
          onStop={() => {
            const keep = focusWithin()
            reader.stop()
            if (keep) requestAnimationFrame(() => idleRef.current?.focus())
          }}
          onRetry={reader.retry}
          errorText={reader.error}
          instant={instant}
          className={className}
        />
      ) : (
        <Tooltip
          content={reader.supported ? label : "Read aloud needs a voice engine in Settings -> Text-to-Speech"}
        >
          <button
            ref={idleRef}
            type="button"
            aria-label={label}
            aria-disabled={!reader.supported || disabled || undefined}
            data-slot="read-aloud-button"
            onClick={(event) => {
              if (!reader.supported || disabled) return
              setInstant(event.detail === 0)
              reader.play()
            }}
            className={cn(
              "chatcn-focus inline-flex shrink-0 cursor-pointer items-center justify-center transition-all select-none outline-none",
              idleSpec.className,
              (!reader.supported || disabled) && "cursor-default opacity-45 hover:bg-transparent",
              className,
            )}
          >
            <Volume2Icon className="size-3.5 shrink-0 rtl:-scale-x-100" />
            {idleSpec.showMiniBars ? (
              <span aria-hidden="true" className="inline-flex h-2.5 items-end gap-[2px] opacity-80">
                <span className="h-[45%] w-[2px] rounded-full bg-current" />
                <span className="h-[90%] w-[2px] rounded-full bg-current" />
                <span className="h-[58%] w-[2px] rounded-full bg-current" />
              </span>
            ) : null}
            {idleSpec.showLabel ? <span>Listen</span> : null}
          </button>
        </Tooltip>
      )}
    </div>
  )
}

/* -------------------------------------------------------------------------------------------------
 * ReadAloudText
 * -----------------------------------------------------------------------------------------------*/

interface ReadAloudTextProps extends Omit<React.ComponentProps<"p">, "children"> {
  text: string
  /** Index of the sentence being read, from `onSentenceChange`. -1 for none. */
  active?: number
  lang?: string
}

/**
 * Plain text split into the same sentences the reader uses, with the one being read marked by a
 * light accent tint. The marking changes instantly: it follows speech, not the eye.
 */
function ReadAloudText({ text, active = -1, lang, className, ...props }: ReadAloudTextProps) {
  const sentences = React.useMemo(() => splitSentences(text, lang), [text, lang])
  const parts: React.ReactNode[] = []
  let cursor = 0
  sentences.forEach((s, i) => {
    if (s.start > cursor) parts.push(text.slice(cursor, s.start))
    parts.push(
      <span
        key={i}
        data-reading={i === active ? "" : undefined}
        className="data-[reading]:bg-chatcn-accent/12 data-[reading]:text-chatcn-fg rounded-[3px] [box-decoration-break:clone]"
      >
        {s.text}
      </span>,
    )
    cursor = s.end
  })
  if (cursor < text.length) parts.push(text.slice(cursor))

  return (
    <p data-slot="read-aloud-text" className={cn("whitespace-pre-wrap", className)} {...props}>
      {parts}
    </p>
  )
}

export type { ReadAloudPlayerProps, ReadAloudProps, ReadAloudTextProps }
export { ReadAloud, ReadAloudPlayer, ReadAloudText, ReadAloudWave }
