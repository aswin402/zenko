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
import { ChevronLeft, ChevronRight } from "lucide-react"
import { subscribeReadAloudBus, type ActiveReadAloudHandle } from "@/lib/voice-bus"
import { cn } from "@/lib/utils"

/* -------------------------------------------------------------------------------------------------
 * Helpers & Variant Table
 * -----------------------------------------------------------------------------------------------*/

const DEFAULT_RATES = [1, 1.25, 1.5, 1.75, 2, 0.85]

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

const iconButton = cn(
  "chatcn-focus relative grid shrink-0 cursor-pointer place-items-center rounded-full select-none",
  "ease-chatcn-standard transition-[background-color,color,scale] duration-150 active:scale-(--chatcn-press-scale-icon) active:duration-100",
  "pointer-coarse:after:absolute pointer-coarse:after:-inset-2.5 pointer-coarse:after:content-['']",
)

/**
 * Audio-reactive 5-bar soundwave equalizer driven by real WebAudio `AnalyserNode` levels
 * at 60fps via direct compositor `transform: scaleY(...)` (zero React re-renders per frame).
 * Falls back cleanly to calm CSS keyframes when no live analyser is attached.
 */
function ReadAloudWave({
  status,
  getAudioLevels,
  barCount = 5,
}: {
  status: "loading" | "playing" | "paused"
  getAudioLevels?: (bins?: number) => number[]
  barCount?: number
}) {
  const barRefs = React.useRef<Array<HTMLSpanElement | null>>([])
  const useLiveLevels = status === "playing" && Boolean(getAudioLevels)

  React.useEffect(() => {
    if (!useLiveLevels || !getAudioLevels) return
    let raf = 0
    const reduce =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    if (reduce) return

    const tick = () => {
      const levels = getAudioLevels(barCount)
      for (let i = 0; i < barCount; i++) {
        const el = barRefs.current[i]
        if (!el) continue
        const v = Math.max(0.2, Math.min(1, levels[i] ?? 0.25))
        el.style.transform = `scaleY(${v.toFixed(3)})`
      }
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [barCount, getAudioLevels, useLiveLevels])

  const presets = EQ_BAR_PRESETS.slice(0, barCount)
  while (presets.length < barCount) {
    presets.push(EQ_BAR_PRESETS[presets.length % EQ_BAR_PRESETS.length])
  }

  return (
    <span
      data-slot="read-aloud-wave"
      data-wave-state={status}
      aria-hidden="true"
      className="ms-1 inline-flex h-3.5 items-center gap-[2.5px] px-0.5"
    >
      {presets.map((bar, idx) => (
        <span
          key={idx}
          ref={(el) => {
            barRefs.current[idx] = el
          }}
          className={cn(
            "h-full w-[2.5px] origin-center rounded-full transition-colors duration-150 will-change-transform",
            status === "playing" && !useLiveLevels && "zenko-ra-eq-bar bg-[var(--accent)]",
            status === "playing" && useLiveLevels && "bg-[var(--accent)]",
            status === "loading" && "zenko-ra-prep-bar bg-[var(--accent)]/75",
            status === "paused" && "bg-[var(--muted)]/55",
          )}
          style={
            status === "paused"
              ? { transform: "scaleY(0.28)" }
              : useLiveLevels
                ? { transform: "scaleY(0.32)" }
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
  /** Speeds the speed button cycles through. Default 1, 1.25, 1.5, 1.75, 2, 0.85. */
  rates?: number[]
  onRateChange?: (rate: number) => void
  onSeekSentence?: (delta: number) => void
  getAudioLevels?: (bins?: number) => number[]
  onToggle?: () => void
  onStop?: () => void
  onRetry?: () => void
  /** Shown on `error`. Say how to fix it. */
  errorText?: React.ReactNode
  /** Skip the enter transition, for players opened from the keyboard. */
  instant?: boolean
}

function nextRateInCycle(current: number, rates: number[]): number {
  const list = rates.length > 0 ? rates : DEFAULT_RATES
  const idx = list.findIndex((r) => Math.abs(r - current) < 0.04)
  return list[(idx + 1) % list.length]
}

/**
 * Compact audio-reactive Read Aloud player capsule: Play/Pause, real-time WebAudio spectrum
 * bars, prev/next sentence skip, sentence counter, speaking speed cycle, and click-free Stop.
 * Keeps a 28 px height so message action rows never shift.
 */
function ReadAloudPlayer({
  status,
  progress: _progress,
  elapsed: _elapsed,
  duration: _duration,
  sentenceIndex = -1,
  sentenceCount = 0,
  rate = 1,
  rates = DEFAULT_RATES,
  onRateChange,
  onSeekSentence,
  getAudioLevels,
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
  const showSentenceCounter = sentenceCount > 1 && sentenceIndex >= 0

  const surface = cn(
    "inline-flex h-7 max-w-full min-w-0 items-center gap-0.5 rounded-full border bg-[var(--surface)] ps-0.5 pe-1 text-[var(--fg)] transition-colors duration-150",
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

      {loading ? (
        <ShimmerText active className="chatcn-text-12 ms-1.5 me-0.5 shrink-0 whitespace-nowrap">
          {showSentenceCounter ? `Preparing ${sentenceIndex + 1}/${sentenceCount}` : "Preparing…"}
        </ShimmerText>
      ) : (
        <ReadAloudWave status={status} getAudioLevels={getAudioLevels} />
      )}

      {showSentenceCounter && onSeekSentence ? (
        <span className="ms-0.5 inline-flex items-center gap-0.5">
          <Tooltip content="Previous sentence">
            <button
              type="button"
              aria-label="Previous sentence"
              onClick={() => onSeekSentence(-1)}
              className={cn(
                iconButton,
                "size-5 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
              )}
            >
              <ChevronLeft className="size-3" />
            </button>
          </Tooltip>
          <span className="font-mono text-[10px] tabular-nums text-[var(--muted)] select-none">
            {sentenceIndex + 1}/{sentenceCount}
          </span>
          <Tooltip content="Next sentence">
            <button
              type="button"
              aria-label="Next sentence"
              onClick={() => onSeekSentence(1)}
              className={cn(
                iconButton,
                "size-5 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
              )}
            >
              <ChevronRight className="size-3" />
            </button>
          </Tooltip>
        </span>
      ) : null}

      {onRateChange ? (
        <Tooltip content="Change speaking speed">
          <button
            type="button"
            aria-label={`Speaking speed ${rate}x`}
            onClick={() => onRateChange(nextRateInCycle(rate, rates))}
            className="ms-0.5 inline-flex h-5 cursor-pointer items-center rounded-full px-1.5 font-mono text-[10px] font-medium tabular-nums text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
          >
            {Number.isInteger(rate) ? `${rate}×` : `${rate.toFixed(2).replace(/0$/, "")}×`}
          </button>
        </Tooltip>
      ) : null}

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
  provider,
  useAdaptivePipeline,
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
    provider,
    useAdaptivePipeline,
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
          onSeekSentence={reader.seekSentence}
          getAudioLevels={reader.getAudioLevels}
          onToggle={reader.toggle}
          onStop={() => {
            const keep = focusWithin()
            reader.stop(true)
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

/**
 * Persistent compact 60/30/10 Floating Read Aloud Dock rendered smoothly above the composer
 * while any message is reading aloud — keeps real-time waveform, live sentence snippet,
 * prev/next skip, speed toggle, play/pause, and click-free stop always reachable.
 */
function FloatingReadAloudDock({ className }: { className?: string }) {
  const [active, setActive] = React.useState<ActiveReadAloudHandle | null>(null)

  React.useEffect(() => subscribeReadAloudBus(setActive), [])

  if (!active || active.status === "idle" || active.status === "error") return null

  const playing = active.status === "playing"
  const loading = active.status === "loading"
  const pct = Math.max(0, Math.min(100, Math.round(active.progress * 100)))

  return (
    <div
      role="region"
      aria-label="Active read aloud player"
      data-slot="floating-read-aloud-dock"
      className={cn(
        "relative mx-auto mb-2 flex w-full max-w-[min(640px,100%)] items-center gap-2 overflow-hidden rounded-full border border-[color-mix(in_srgb,var(--accent)_42%,var(--border))] bg-[var(--surface)]/95 px-2 py-1 text-[var(--fg)] shadow-sm backdrop-blur-md transition-opacity duration-200",
        className,
      )}
    >
      {/* Subtle 1.5px bottom progress hair-line strictly using active accent */}
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-3 bottom-0 h-[1.5px] origin-left rounded-full bg-[var(--accent)]/75 transition-transform duration-150 will-change-transform"
        style={{ transform: `scaleX(${(pct / 100).toFixed(3)})` }}
      />

      <Tooltip content={loading ? "Cancel" : playing ? "Pause" : "Resume"}>
        <button
          type="button"
          aria-label={loading ? "Cancel" : playing ? "Pause" : "Resume"}
          onClick={active.toggle}
          className={cn(
            iconButton,
            "size-6.5 [&_svg]:size-3",
            playing || loading
              ? "bg-[var(--accent)] text-[var(--primary-fg)] hover:opacity-90"
              : "bg-[var(--fg)] text-[var(--bg)] hover:opacity-90",
          )}
        >
          {loading ? (
            <Volume2Icon className="size-3 animate-pulse" />
          ) : playing ? (
            <PauseIcon className="fill-current" />
          ) : (
            <PlayIcon className="fill-current translate-x-px" />
          )}
        </button>
      </Tooltip>

      <ReadAloudWave
        status={active.status}
        getAudioLevels={active.getAudioLevels}
        barCount={7}
      />

      <span className="min-w-0 flex-1 truncate text-[11.5px] text-[var(--fg)]/85">
        {loading ? (
          <ShimmerText active className="text-[11.5px]">
            Synthesizing speech…
          </ShimmerText>
        ) : (
          active.currentSentenceText || "Reading aloud…"
        )}
      </span>

      {active.sentenceCount > 1 ? (
        <span className="hidden shrink-0 items-center gap-0.5 sm:inline-flex">
          <Tooltip content="Previous sentence">
            <button
              type="button"
              aria-label="Previous sentence"
              onClick={() => active.seekSentence(-1)}
              className={cn(
                iconButton,
                "size-5.5 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
              )}
            >
              <ChevronLeft className="size-3" />
            </button>
          </Tooltip>
          <span className="font-mono text-[10px] tabular-nums text-[var(--muted)]">
            {active.sentenceIndex + 1}/{active.sentenceCount}
          </span>
          <Tooltip content="Next sentence">
            <button
              type="button"
              aria-label="Next sentence"
              onClick={() => active.seekSentence(1)}
              className={cn(
                iconButton,
                "size-5.5 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)]",
              )}
            >
              <ChevronRight className="size-3" />
            </button>
          </Tooltip>
        </span>
      ) : null}

      <Tooltip content="Change speaking speed">
        <button
          type="button"
          aria-label={`Speaking speed ${active.rate}x`}
          onClick={() => active.setRate(nextRateInCycle(active.rate, DEFAULT_RATES))}
          className="inline-flex h-5.5 shrink-0 cursor-pointer items-center rounded-full px-1.5 font-mono text-[10.5px] font-medium tabular-nums text-[var(--muted)] transition-colors hover:bg-[var(--card)] hover:text-[var(--fg)]"
        >
          {Number.isInteger(active.rate)
            ? `${active.rate}×`
            : `${active.rate.toFixed(2).replace(/0$/, "")}×`}
        </button>
      </Tooltip>

      <Tooltip content="Stop reading">
        <button
          type="button"
          aria-label="Stop reading"
          onClick={() => active.stop(true)}
          className={cn(
            iconButton,
            "size-6 text-[var(--muted)] hover:bg-[var(--card)] hover:text-[var(--fg)] [&_svg]:size-3",
          )}
        >
          <XIcon />
        </button>
      </Tooltip>
    </div>
  )
}

export type { ReadAloudPlayerProps, ReadAloudProps, ReadAloudTextProps }
export { FloatingReadAloudDock, ReadAloud, ReadAloudPlayer, ReadAloudText, ReadAloudWave }
