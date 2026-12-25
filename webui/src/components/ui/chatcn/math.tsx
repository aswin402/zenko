"use client"

import * as React from "react"
import { Eye, FileCode2 } from "lucide-react"
import { CopyButton } from "@/components/ui/chatcn/copy-button"
import { Tooltip } from "@/components/ui/chatcn/tooltip"
import { CircleAlertIcon } from "@/lib/chatcn-icons"
import { cn } from "@/lib/utils"

/* -------------------------------------------------------------------------------------------------
 * KaTeX, loaded on first use
 * -----------------------------------------------------------------------------------------------*/

type Katex = typeof import("katex")["default"]

let stylesheet: string | false | undefined
let katexTask: Promise<{ katex: Katex; styled: boolean }> | undefined
let resolvedKatex: { katex: Katex; styled: boolean } | undefined

/**
 * Where KaTeX's stylesheet comes from. By default chatcn adds it from jsDelivr, pinned to the
 * installed KaTeX version, the first time math renders, unless the page already has it. Pass a
 * URL to self-host, or `false` when you import `katex/dist/katex.min.css` yourself.
 */
function configureMath(options: { stylesheet?: string | false }) {
  stylesheet = options.stylesheet
}

/** True when KaTeX's CSS is already on the page (imported by the app or added earlier). */
function hasKatexStyles() {
  const probe = document.createElement("span")
  probe.className = "katex"
  probe.style.visibility = "hidden"
  const inner = document.createElement("span")
  inner.className = "katex-mathml"
  probe.appendChild(inner)
  document.body.appendChild(probe)
  const present = getComputedStyle(inner).position === "absolute"
  probe.remove()
  return present
}

/** Resolves true when KaTeX's CSS is on the page, false when it could not be loaded. */
function ensureStyles(version: string): Promise<boolean> {
  if (stylesheet === false || typeof document === "undefined") return Promise.resolve(true)
  const existing = document.querySelector<HTMLLinkElement>("link[data-chatcn-katex]")
  if (!existing && hasKatexStyles()) return Promise.resolve(true)
  const link =
    existing ??
    Object.assign(document.createElement("link"), {
      rel: "stylesheet",
      href: stylesheet ?? `https://cdn.jsdelivr.net/npm/katex@${version}/dist/katex.min.css`,
      crossOrigin: "anonymous",
    })
  if (!existing) {
    link.dataset.chatcnKatex = ""
    document.head.appendChild(link)
  }
  if (link.sheet) return Promise.resolve(true)
  // Rendered HTML math without its CSS shows every formula twice. Wait for the sheet, but never
  // forever: when it fails (offline, a CSP, a blocked CDN) formulas render as native MathML.
  return new Promise((resolve) => {
    link.addEventListener("load", () => resolve(true), { once: true })
    link.addEventListener("error", () => resolve(false), { once: true })
    window.setTimeout(() => resolve(hasKatexStyles()), 3000)
  })
}

/** Loads the fonts most formulas use before the first render, so glyphs do not swap and reflow. */
function preloadFonts(): Promise<void> {
  if (typeof document === "undefined" || !document.fonts) return Promise.resolve()
  const faces = ["1em KaTeX_Main", "italic 1em KaTeX_Math", "1em KaTeX_Size1", "1em KaTeX_Size2"]
  const loading = Promise.all(faces.map((f) => document.fonts.load(f).catch(() => []))).then(
    () => {},
  )
  return Promise.race([loading, new Promise<void>((r) => window.setTimeout(r, 1500))])
}

function loadKatex() {
  katexTask ??= Promise.all([
    import("katex"),
    import("katex/dist/katex.min.css"),
  ]).then(async ([mod]) => {
    const katex = mod.default
    await preloadFonts()
    resolvedKatex = { katex, styled: true }
    return resolvedKatex
  })
  return katexTask
}

function renderKatexSync(
  loaded: { katex: Katex; styled: boolean },
  tex: string,
  display: boolean,
): RenderResult {
  try {
    const html = loaded.katex.renderToString(tex, {
      displayMode: display,
      throwOnError: true,
      strict: "ignore",
      trust: false,
      output: loaded.styled ? "htmlAndMathml" : "mathml",
    })
    return { html }
  } catch (error) {
    return { error: error instanceof Error ? error.message : String(error) }
  }
}

type RenderResult = { html: string } | { error: string }

/** Typeset output takes the source's place with a short fade, in the same footprint. */
const arrive = "ease-chatcn-out transition-opacity duration-150 starting:opacity-0"

function useKatex(tex: string, display: boolean, enabled: boolean) {
  const syncResult = React.useMemo(
    () => (enabled && resolvedKatex ? renderKatexSync(resolvedKatex, tex, display) : undefined),
    [tex, display, enabled],
  )
  const [asyncResult, setAsyncResult] = React.useState<RenderResult>()
  React.useEffect(() => {
    if (!enabled || syncResult) return
    let alive = true
    loadKatex()
      .then((loaded) => {
        if (!alive) return
        setAsyncResult(renderKatexSync(loaded, tex, display))
      })
      .catch(() => alive && setAsyncResult({ error: "KaTeX could not be loaded." }))
    return () => {
      alive = false
    }
  }, [tex, display, enabled, syncResult])
  return enabled ? (syncResult ?? asyncResult) : undefined
}

/* -------------------------------------------------------------------------------------------------
 * MathFormula
 * -----------------------------------------------------------------------------------------------*/

interface MathProps extends Omit<React.ComponentProps<"span">, "children"> {
  /** TeX source, without delimiters. */
  tex: string
  /** Display (block) math, centered on its own line. Inline otherwise. */
  display?: boolean
  /** True while the formula is still arriving: shows the source until it is complete. */
  streaming?: boolean
  /** Copy LaTeX button on display math. On by default. */
  copyable?: boolean
  /** Visual presentation variant (`clean_block`, `aui_math_block`, `card_framed`, `accent_rail`, `centered_paper`). */
  variant?: string
}

/**
 * KaTeX math, inline or display. KaTeX loads the first time a formula appears. Until it is ready,
 * and while a formula streams, the TeX source holds the space so the line does not jump.
 */
function MathFormula({
  tex,
  display = false,
  streaming = false,
  copyable = true,
  variant,
  className,
  ...props
}: MathProps) {
  const source = tex.trim()
  const [showRawSource, setShowRawSource] = React.useState(false)
  const resolvedVariant =
    variant || ((props as Record<string, unknown>)["data-math-variant"] as string | undefined) || "clean_block"
  // Render completed formulas immediately even while the surrounding message is still streaming
  // (KaTeX's throwOnError cleanly falls back to source if an expression is momentarily mid-token).
  const result = useKatex(source, display, source.length > 0)
  const html = result && "html" in result ? result.html : undefined
  const error = result && "error" in result ? result.error : undefined

  const fallback = (
    <span
      className={cn(
        "text-chatcn-fg-muted font-mono text-[0.9em] [overflow-wrap:anywhere]",
        // Centred like the typeset formula, so finishing never moves it sideways.
        display && "w-full text-center text-balance whitespace-pre-wrap",
      )}
    >
      {display ? source : `$${source}$`}
    </span>
  )

  if (!display) {
    return (
      <span
        data-slot="math"
        data-display="inline"
        data-math-state={html ? "rendered" : error ? "error" : "pending"}
        className={cn("[&_.katex]:text-[1.06em]", className)}
        {...props}
      >
        {html ? (
          <span className={arrive} dangerouslySetInnerHTML={{ __html: html }} />
        ) : error ? (
          <Tooltip content="Could not render this formula">{fallback}</Tooltip>
        ) : (
          fallback
        )}
      </span>
    )
  }

  if (resolvedVariant === "aui_math_block") {
    return (
      <span
        data-slot="math"
        data-display="block"
        data-math-variant="aui_math_block"
        data-math-state={html ? "rendered" : error ? "error" : "pending"}
        className={cn(
          "group/math relative block overflow-hidden rounded-[var(--radius)] border border-[var(--border)] bg-[var(--surface)]/80",
          className,
        )}
        {...props}
      >
        <span className="flex items-center justify-between gap-2 border-b border-[var(--border)]/70 bg-[var(--card)]/70 px-3 py-1.5">
          <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] font-medium uppercase tracking-wider text-[var(--muted)]">
            <span className="size-1.5 rounded-full bg-[var(--accent)]" />
            <span>LaTeX</span>
          </span>
          <span className="inline-flex items-center gap-1">
            {!streaming ? (
              <button
                type="button"
                data-slot="math-source-toggle"
                onClick={() => setShowRawSource((v) => !v)}
                className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md px-2 font-mono text-[10.5px] text-[var(--muted)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--fg)]"
              >
                {showRawSource ? (
                  <>
                    <Eye className="size-3" />
                    <span>Rendered</span>
                  </>
                ) : (
                  <>
                    <FileCode2 className="size-3" />
                    <span>Source</span>
                  </>
                )}
              </button>
            ) : null}
            {copyable && !streaming ? (
              <CopyButton value={source} label="Copy LaTeX" size="icon-xs" />
            ) : null}
          </span>
        </span>
        <span
          className={cn(
            "chatcn-scroll flex min-h-18 items-center justify-center overflow-x-auto overflow-y-hidden px-5 py-4",
            "[&_.katex]:text-[1.15em] [&_.katex-display]:m-0 [&_.katex-display]:w-full",
          )}
        >
          {showRawSource ? (
            <code className="w-full whitespace-pre-wrap font-mono text-[12px] text-[var(--fg)]/90">
              {source}
            </code>
          ) : html ? (
            <span className={cn("w-full", arrive)} dangerouslySetInnerHTML={{ __html: html }} />
          ) : (
            fallback
          )}
        </span>
        {error && !showRawSource ? (
          <span className="chatcn-text-12 text-chatcn-fg-subtle flex items-center justify-center gap-1.5 pb-2">
            <CircleAlertIcon aria-hidden="true" className="text-chatcn-red size-3.5" />
            Could not render this formula. Showing the source.
          </span>
        ) : null}
      </span>
    )
  }

  return (
    <span
      data-slot="math"
      data-display="block"
      data-math-state={html ? "rendered" : error ? "error" : "pending"}
      className={cn("group/math relative block", className)}
      {...props}
    >
      <span
        className={cn(
          // Reserves the height of a typical one-line formula, so rendering never moves the text below.
          "chatcn-scroll flex min-h-18 items-center justify-center overflow-x-auto overflow-y-hidden px-10 py-2",
          "[&_.katex]:text-[1.15em] [&_.katex-display]:m-0 [&_.katex-display]:w-full",
        )}
      >
        {html ? (
          <span className={cn("w-full", arrive)} dangerouslySetInnerHTML={{ __html: html }} />
        ) : (
          fallback
        )}
      </span>
      {error ? (
        <span className="chatcn-text-12 text-chatcn-fg-subtle flex items-center justify-center gap-1.5 pb-1">
          <CircleAlertIcon aria-hidden="true" className="text-chatcn-red size-3.5" />
          Could not render this formula. Showing the source.
        </span>
      ) : null}
      {copyable && !streaming ? (
        <span
          className={cn(
            "absolute end-0 top-2 flex",
            "pointer-fine:opacity-0 pointer-fine:group-focus-within/math:opacity-100 pointer-fine:group-hover/math:opacity-100",
          )}
        >
          <CopyButton value={source} label="Copy LaTeX" size="icon-xs" />
        </span>
      ) : null}
    </span>
  )
}

export type { MathProps }
export { configureMath, MathFormula }
