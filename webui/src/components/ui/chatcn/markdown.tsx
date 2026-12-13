"use client"

import * as React from "react"
import ReactMarkdown, { type Components } from "react-markdown"
import remarkGfm from "remark-gfm"
import { normalizeBlockMathFences, remarkZenkoMath } from "@/lib/markdown-math"
import { CodeBlock, type CodeBlockOptions } from "@/components/ui/chatcn/code-block"
import { CodeBlock as BeuiCodeBlock } from "@/components/beui-kit/components/agents/code-block"
import { CodeBlock as RareUiCodeBlock } from "@/components/rareui/code-block"
import { CopyCommand } from "@/components/aimran/copy-command"
import { ShadcnCodeBlock } from "@/components/ui/shadcn-variants"
import { InlineCode } from "@/components/ui/chatcn/inline-code"
import { Table } from "@/components/ui/chatcn/table"
import { DataTable as AuiDataTable } from "@/components/assistant-ui/elements/data-table"
import { HalaskaCopyInput, HalaskaTable } from "@/components/halaska/halaska-kit"
import { UiStacksStreamingTable } from "@/components/uistacks"
import {
  Table as EaseTable,
  TableBody as EaseTableBody,
  TableCell as EaseTableCell,
  TableHead as EaseTableHead,
  TableHeader as EaseTableHeader,
  TableRow as EaseTableRow,
} from "@/components/easeui/table"
import { KobraCodeBlock } from "@/components/kobra"
import { CodeBlock as EaseCodeBlock } from "@/components/easeui/code-block"
import { extractMarkdownTableData } from "@/lib/elements"
import { MathFormula } from "@/components/ui/chatcn/math"
import { Mermaid } from "@/components/ui/chatcn/mermaid"
import { JsonViewer } from "@/components/ui/chatcn/json-viewer"
import { AnsiOutput } from "@/components/ui/chatcn/ansi-output"
import { Snippet } from "@/components/ui/chatcn/snippet"
import { AiElementsSnippet } from "@/components/ai-elements"
import { useChatcnAnnounce } from "@/hooks/use-chatcn-announce"
import { useChatcnCadence } from "@/hooks/use-chatcn-cadence"
import { CheckIcon } from "@/lib/chatcn-icons"
import { safeHref } from "@/components/assistant-ui/utils/href"
import { cn } from "@/lib/utils"
import { SiteFavicon } from "@/components/ui/SiteFavicon"
import { UiStacksCitation } from "@/components/uistacks"
import {
  ANSI_OUTPUT_VARIANT_CLASS,
  JSON_VIEWER_VARIANT_CLASS,
  MATH_VARIANT_CLASS,
  MERMAID_VARIANT_CLASS,
} from "@/lib/variant-styles"

interface MarkdownRichOptions {
  enableMath?: boolean
  enableMermaid?: boolean
  enableJsonViewer?: boolean
  enableAnsi?: boolean
  mathVariant?: string
  mermaidVariant?: string
  jsonVariant?: string
  ansiVariant?: string
  mathChrome?: string
  mermaidChrome?: string
  jsonChrome?: string
  ansiChrome?: string
}

interface MarkdownTableOptions {
  variant?: string
  chromeClass?: string
}

interface MarkdownSettings {
  codeBlock: Pick<CodeBlockOptions, "showLineNumbers" | "collapseAfter" | "defaultWrap"> & {
    style?: string
    chromeClass?: string
  }
  table: MarkdownTableOptions
  richBlocks: MarkdownRichOptions
  inlineCodeVariant?: string
  inlineCodeChrome?: string
  snippetVariant?: string
  snippetChrome?: string
  linkHoverStyle?: string
  linkHoverChrome?: string
  checkboxStyle?: string
  checkboxChrome?: string
  citationsStyle?: string
  citationsChrome?: string
  streaming: boolean
}

const SettingsContext = React.createContext<MarkdownSettings>({
  codeBlock: {},
  table: {},
  richBlocks: {},
  streaming: false,
})

function tryParseStructuredJson(code: string): unknown | undefined {
  const trimmed = code.trim()
  if (!trimmed || (trimmed[0] !== "{" && trimmed[0] !== "[")) return undefined
  try {
    return JSON.parse(trimmed)
  } catch {
    return undefined
  }
}

type FenceRenderer = (code: string, settings: MarkdownSettings) => React.ReactNode | null

function renderConfiguredSnippet(code: string, settings: MarkdownSettings, fallbackChrome?: string) {
  const variant = settings.snippetVariant || "chatcn"
  const chrome = cn(settings.snippetChrome || fallbackChrome)
  if (variant === "aimran_copy_command") {
    return (
      <div className="my-4" data-chatcn-snippet-variant="aimran_copy_command">
        <CopyCommand command={code} fullWidth className={chrome} />
      </div>
    )
  }
  if (variant === "halaska_copy_input") {
    return (
      <div className="my-4" data-chatcn-snippet-variant="halaska_copy_input">
        <HalaskaCopyInput value={code} className={chrome} />
      </div>
    )
  }
  if (variant === "ai_elements_snippet") {
    return (
      <div className="my-4" data-chatcn-snippet-variant="ai_elements_snippet">
        <AiElementsSnippet code={code} prefix="$" className={chrome} />
      </div>
    )
  }
  return (
    <Snippet
      code={code}
      data-chatcn-snippet-variant="chatcn"
      className={cn("my-4", chrome)}
    />
  )
}

const SPECIALIZED_FENCE_RENDERERS: Readonly<Record<string, FenceRenderer>> = {
  mermaid: (code, s) =>
    s.richBlocks.enableMermaid === false ? null : (
      <Mermaid
        chart={code}
        streaming={s.streaming}
        data-mermaid-variant={s.richBlocks.mermaidVariant || "card_toolbar"}
        className={cn(
          "my-5",
          MERMAID_VARIANT_CLASS[s.richBlocks.mermaidVariant || "card_toolbar"],
          s.richBlocks.mermaidChrome,
        )}
      />
    ),
  math: (code, s) =>
    s.richBlocks.enableMath === false ? null : (
      <MathFormula
        tex={code}
        display
        streaming={s.streaming}
        data-math-variant={s.richBlocks.mathVariant || "clean_block"}
        className={cn(
          "my-5",
          MATH_VARIANT_CLASS[s.richBlocks.mathVariant || "clean_block"],
          s.richBlocks.mathChrome,
        )}
      />
    ),
  latex: (code, s) =>
    s.richBlocks.enableMath === false ? null : (
      <MathFormula
        tex={code}
        display
        streaming={s.streaming}
        data-math-variant={s.richBlocks.mathVariant || "clean_block"}
        className={cn(
          "my-5",
          MATH_VARIANT_CLASS[s.richBlocks.mathVariant || "clean_block"],
          s.richBlocks.mathChrome,
        )}
      />
    ),
  tex: (code, s) =>
    s.richBlocks.enableMath === false ? null : (
      <MathFormula
        tex={code}
        display
        streaming={s.streaming}
        data-math-variant={s.richBlocks.mathVariant || "clean_block"}
        className={cn(
          "my-5",
          MATH_VARIANT_CLASS[s.richBlocks.mathVariant || "clean_block"],
          s.richBlocks.mathChrome,
        )}
      />
    ),
  ansi: (code, s) =>
    s.richBlocks.enableAnsi === false ? null : (
      <AnsiOutput
        text={code}
        streaming={s.streaming}
        data-ansi-variant={s.richBlocks.ansiVariant || "terminal_card"}
        className={cn(
          "my-5",
          ANSI_OUTPUT_VARIANT_CLASS[s.richBlocks.ansiVariant || "terminal_card"],
          s.richBlocks.ansiChrome,
        )}
      />
    ),
  terminal: (code, s) =>
    s.richBlocks.enableAnsi === false ? null : (
      <AnsiOutput
        text={code}
        streaming={s.streaming}
        data-ansi-variant={s.richBlocks.ansiVariant || "terminal_card"}
        className={cn(
          "my-5",
          ANSI_OUTPUT_VARIANT_CLASS[s.richBlocks.ansiVariant || "terminal_card"],
          s.richBlocks.ansiChrome,
        )}
      />
    ),
  console: (code, s) =>
    s.richBlocks.enableAnsi === false ? null : (
      <AnsiOutput
        text={code}
        streaming={s.streaming}
        data-ansi-variant={s.richBlocks.ansiVariant || "terminal_card"}
        className={cn(
          "my-5",
          ANSI_OUTPUT_VARIANT_CLASS[s.richBlocks.ansiVariant || "terminal_card"],
          s.richBlocks.ansiChrome,
        )}
      />
    ),
  json: (code, s) => {
    if (s.richBlocks.enableJsonViewer === false || s.streaming) return null
    const parsed = tryParseStructuredJson(code)
    return parsed !== undefined ? (
      <JsonViewer
        data={parsed}
        data-json-variant={s.richBlocks.jsonVariant || "tree_card"}
        className={cn(
          "my-5",
          JSON_VIEWER_VARIANT_CLASS[s.richBlocks.jsonVariant || "tree_card"],
          s.richBlocks.jsonChrome,
        )}
      />
    ) : null
  },
  snippet: (code, s) => {
    const trimmed = code.trim()
    // Multi-line command sequences belong in the full multi-line CodeBlock, never a single-line pill
    if (trimmed.includes("\n")) return null
    return renderConfiguredSnippet(trimmed, s)
  },
}

const heading = "font-semibold text-balance scroll-mt-20"

function textOf(children: React.ReactNode): string | null {
  if (typeof children === "string") return children
  if (Array.isArray(children) && children.every((c) => typeof c === "string")) {
    return children.join("")
  }
  if (React.isValidElement<{ children?: React.ReactNode }>(children)) {
    return textOf(children.props.children)
  }
  return null
}

const SHELL_SNIPPET_LANGS = new Set(["sh", "bash", "zsh", "shell", "console", "cmd", "ps1", "powershell", "snippet"])

function isShellSnippetFence(language: string | undefined, code: string): boolean {
  if (code.includes("\n")) return false
  if (language) return SHELL_SNIPPET_LANGS.has(language.toLowerCase())
  const t = code.trim()
  return (
    t.startsWith("$ ") ||
    t.startsWith("npm ") ||
    t.startsWith("pnpm ") ||
    t.startsWith("bun ") ||
    t.startsWith("bunx ") ||
    t.startsWith("npx ") ||
    t.startsWith("cargo ") ||
    t.startsWith("git ") ||
    t.startsWith("curl ") ||
    t.startsWith("just ") ||
    t.startsWith("docker ") ||
    t.startsWith("uv ") ||
    t.startsWith("pip ")
  )
}

function MarkdownSpan({
  children,
  ...rest
}: React.ComponentProps<"span"> & {
  node?: unknown
  "data-zenko-math"?: string
  "data-tex"?: string
}) {
  const settings = React.useContext(SettingsContext)
  const mathKind = rest["data-zenko-math"]
  const tex = rest["data-tex"]
  if (mathKind && typeof tex === "string") {
    if (settings.richBlocks.enableMath === false) {
      return <span>{mathKind === "block" ? `$$${tex}$$` : `$${tex}$`}</span>
    }
    const display = mathKind === "block"
    const variant = settings.richBlocks.mathVariant || "clean_block"
    return (
      <MathFormula
        tex={tex}
        display={display}
        streaming={settings.streaming}
        data-math-variant={variant}
        className={cn(
          display && "my-5",
          display && MATH_VARIANT_CLASS[variant],
          display && settings.richBlocks.mathChrome,
        )}
      />
    )
  }
  const { node: _node, ...spanProps } = rest
  return <span {...spanProps}>{children}</span>
}

const INLINE_CODE_VARIANT_CLASS: Readonly<Record<string, string>> = {
  pill: "rounded-[5px] border border-[var(--border)] bg-[var(--surface)]/85 px-1.5 py-[0.1rem] text-[var(--fg)] shadow-none",
  accent: "rounded-[5px] border border-[color-mix(in_srgb,var(--accent)_30%,transparent)] bg-[color-mix(in_srgb,var(--accent)_13%,transparent)] px-1.5 py-[0.1rem] text-[var(--accent)] shadow-none",
  accent_solid: "rounded-[5px] border border-[var(--accent)] bg-[var(--accent)] px-1.5 py-[0.1rem] font-medium text-[var(--bg)] shadow-none",
  outline_chip: "rounded-full border border-[var(--border)] bg-transparent px-2 py-[0.08rem] text-[var(--fg)] shadow-none",
  plain: "rounded-none border-0 bg-transparent px-0.5 py-0 text-[var(--fg)] shadow-none",
}

function MarkdownCode({
  className,
  children,
}: React.ComponentProps<"code"> & { node?: unknown }) {
  const settings = React.useContext(SettingsContext)
  const raw = textOf(children) ?? String(children ?? "")
  const langMatch = /language-([^\s]+)/.exec(className ?? "")
  const isBlock = Boolean(langMatch) || raw.includes("\n")

  if (!isBlock) {
    const icVar = settings.inlineCodeVariant || "pill"
    const icClass = INLINE_CODE_VARIANT_CLASS[icVar] ?? INLINE_CODE_VARIANT_CLASS.pill
    return (
      <InlineCode
        data-inline-code-variant={icVar}
        className={cn(icClass, settings.inlineCodeChrome)}
      >
        {children}
      </InlineCode>
    )
  }

  const language = langMatch?.[1] || undefined
  const code = raw.replace(/\n$/, "")
  const specialized = language ? SPECIALIZED_FENCE_RENDERERS[language.toLowerCase()] : undefined
  const customBlock = specialized?.(code, settings)
  if (customBlock) return <>{customBlock}</>

  const effectiveLanguage =
    language?.toLowerCase() === "snippet" ? "bash" : language

  if (settings.codeBlock.style === "rareui_code_block") {
    return (
      <RareUiCodeBlock
        code={code}
        language={effectiveLanguage || "text"}
        showLineNumbers={settings.codeBlock.showLineNumbers}
        className={cn("my-5", settings.codeBlock.chromeClass)}
      />
    )
  }

  if (settings.codeBlock.style === "aimran_copy_command" && isShellSnippetFence(language, code)) {
    return (
      <div className="my-4">
        <CopyCommand
          command={code}
          fullWidth
          className={settings.codeBlock.chromeClass}
        />
      </div>
    )
  }

  if (settings.codeBlock.style === "shadcn_code_block") {
    return (
      <ShadcnCodeBlock
        code={code}
        language={effectiveLanguage || "text"}
        showLineNumbers={settings.codeBlock.showLineNumbers}
        defaultWrap={settings.codeBlock.defaultWrap}
        className={cn("my-5", settings.codeBlock.chromeClass)}
      />
    )
  }

  if (settings.codeBlock.style === "beui_code_block") {
    return (
      <BeuiCodeBlock
        code={code}
        language={effectiveLanguage || "text"}
        status={settings.streaming ? "streaming" : "complete"}
        showLineNumbers={settings.codeBlock.showLineNumbers}
        className={cn("my-5", settings.codeBlock.chromeClass)}
      />
    )
  }

  if (settings.codeBlock.style === "kobra_code_block" || settings.codeBlock.style === "kobra_code") {
    return (
      <KobraCodeBlock
        code={code}
        language={effectiveLanguage || "text"}
        className={cn("my-5", settings.codeBlock.chromeClass)}
      />
    )
  }

  if (settings.codeBlock.style === "easeui_code_block" || settings.codeBlock.style === "easeui_code") {
    return (
      <EaseCodeBlock
        code={code}
        label={effectiveLanguage || "code"}
        className={cn("my-5", settings.codeBlock.chromeClass)}
      />
    )
  }

  if (settings.codeBlock.style === "halaska_copy_input" && isShellSnippetFence(language, code)) {
    return (
      <div className="my-4">
        <HalaskaCopyInput
          value={code}
          className={settings.codeBlock.chromeClass}
        />
      </div>
    )
  }

  if (settings.codeBlock.style === "chatcn_snippet" && isShellSnippetFence(language, code)) {
    return renderConfiguredSnippet(code, settings, settings.codeBlock.chromeClass)
  }

  return (
    <CodeBlock
      code={code}
      language={effectiveLanguage}
      streaming={settings.streaming}
      showLineNumbers={settings.codeBlock.showLineNumbers}
      collapseAfter={settings.codeBlock.collapseAfter}
      defaultWrap={settings.codeBlock.defaultWrap}
      className={cn("my-5", settings.codeBlock.chromeClass)}
    />
  )
}

function parseInlineCitationIndex(label: string | null): number | null {
  if (!label) return null
  let s = label.trim()
  if (s.startsWith("[") && s.endsWith("]")) s = s.slice(1, -1).trim()
  if (s.length === 0 || s.length > 2) return null
  for (let i = 0; i < s.length; i++) {
    const code = s.charCodeAt(i)
    if (code < 48 || code > 57) return null
  }
  const n = Number.parseInt(s, 10)
  return Number.isFinite(n) && n > 0 ? n : null
}

function extractHostForCitation(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "")
  } catch {
    return url
  }
}

function formatCitationLabelFromUrl(url: string, host: string): string {
  try {
    const parsed = new URL(url)
    const seg = parsed.pathname.split("/").filter(Boolean).slice(-1)[0]
    if (!seg) return host
    const clean = decodeURIComponent(seg).replace(/[-_]+/g, " ").trim()
    return clean.length > 2 ? clean.slice(0, 64) : host
  } catch {
    return host
  }
}

interface InlineCitationRenderProps {
  index: number
  href: string
  host: string
  title: string
  chrome?: string
}

const INLINE_CITATION_STYLE_RENDERERS: Readonly<
  Record<string, (p: InlineCitationRenderProps) => React.ReactNode>
> = {
  uistacks_citation: ({ index, href, host, title, chrome }) => (
    <span data-slot="inline-citation" data-citation-style="uistacks_citation" className="inline-flex align-baseline">
      <UiStacksCitation
        index={index}
        title={title}
        domain={host}
        href={href}
        className={chrome}
      />
    </span>
  ),
  kokonut_citations: ({ index, href, host, title, chrome }) => (
    <a
      data-slot="inline-citation"
      data-citation-style="kokonut_citations"
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      title={`${title} · ${host}`}
      className={cn(
        "group/kcit relative mx-0.5 inline-flex items-center gap-1 align-baseline rounded-full border border-[var(--border)] bg-[var(--card)]/90 px-1.5 py-0.5 font-mono text-[10.5px] leading-none text-[var(--fg)]/85 no-underline transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]",
        chrome,
      )}
    >
      <SiteFavicon url={href} domain={host} size={12} />
      <span className="font-semibold text-[var(--accent)] tabular-nums">{index}</span>
      <span className="max-w-[84px] truncate text-[10px] text-[var(--muted)]">{host}</span>
    </a>
  ),
  beui_inline_badge: ({ index, href, host, title, chrome }) => (
    <a
      data-slot="inline-citation"
      data-citation-style="beui_inline_badge"
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      title={`${title} · ${host}`}
      className={cn(
        "mx-0.5 inline-flex items-center gap-1 align-baseline rounded-md border border-[var(--border)] bg-[var(--card)] px-1.5 py-0.5 font-mono text-[10.5px] leading-none font-semibold text-[var(--fg)]/85 no-underline transition-colors hover:border-[var(--accent)]/60",
        chrome,
      )}
    >
      <SiteFavicon url={href} domain={host} size={11} />
      <span className="text-[var(--accent)] tabular-nums">{index}</span>
    </a>
  ),
  minimal_pills: ({ href, host, title, chrome }) => (
    <a
      data-slot="inline-citation"
      data-citation-style="minimal_pills"
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      title={`${title} · ${host}`}
      className={cn(
        "mx-0.5 inline-flex items-center gap-1 align-baseline rounded-full border border-[var(--border)]/75 bg-transparent px-2 py-0.5 font-mono text-[10.5px] leading-none text-[var(--muted)] no-underline transition-colors hover:border-[var(--accent)]/55 hover:text-[var(--fg)]",
        chrome,
      )}
    >
      <SiteFavicon url={href} domain={host} size={12} />
      <span className="max-w-[100px] truncate">{host}</span>
    </a>
  ),
  aicss_inline_citations: ({ index, href, host, title, chrome }) => (
    <a
      data-slot="inline-citation"
      data-citation-style="aicss_inline_citations"
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      title={`${title} · ${host}`}
      className={cn(
        "mx-0.5 inline-flex items-center gap-1 align-baseline rounded-full border border-[var(--border)] bg-[var(--surface)]/85 px-1.5 py-0.5 font-mono text-[10.5px] leading-none text-[var(--muted)] no-underline transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]",
        chrome,
      )}
    >
      <SiteFavicon url={href} domain={host} size={12} />
      <span className="font-semibold text-[var(--accent)] tabular-nums">[{index}]</span>
      <span className="max-w-[96px] truncate">{host}</span>
    </a>
  ),
}

function MarkdownLink({
  href,
  children,
  className,
}: React.ComponentProps<"a"> & { node?: unknown }) {
  const settings = React.useContext(SettingsContext)
  const cleanHref = safeHref(href)
  const linkClass = cn(
    "text-chatcn-fg decoration-chatcn-border-strong underline decoration-1 underline-offset-[0.22em]",
    "ease-chatcn-standard hover:decoration-chatcn-accent transition-[text-decoration-color] duration-150",
    "chatcn-focus rounded-[2px] [overflow-wrap:anywhere]",
    settings.linkHoverStyle && settings.linkHoverStyle !== "plain" && `zenko-link-${settings.linkHoverStyle}`,
    settings.linkHoverChrome,
    className,
  )
  if (!cleanHref) {
    return <span className={cn(linkClass, "decoration-dotted")}>{children}</span>
  }
  const external = /^https?:\/\//i.test(cleanHref)
  const citationIndex = external ? parseInlineCitationIndex(textOf(children)) : null
  if (citationIndex !== null) {
    const host = extractHostForCitation(cleanHref)
    const cStyle = settings.citationsStyle || "aicss_inline_citations"
    const renderer =
      INLINE_CITATION_STYLE_RENDERERS[cStyle] ?? INLINE_CITATION_STYLE_RENDERERS.aicss_inline_citations
    return (
      <>
        {renderer({
          index: citationIndex,
          href: cleanHref,
          host,
          title: formatCitationLabelFromUrl(cleanHref, host),
          chrome: settings.citationsChrome,
        })}
      </>
    )
  }
  return (
    <a
      data-slot="markdown-link"
      data-link-hover={settings.linkHoverStyle || "zenko_underline"}
      href={cleanHref}
      className={linkClass}
      {...(external ? { target: "_blank", rel: "noopener noreferrer" } : {})}
    >
      {children}
      {external ? <span className="sr-only"> (opens in a new tab)</span> : null}
    </a>
  )
}

function MarkdownInput({
  className,
  type,
  checked,
}: React.ComponentProps<"input"> & { node?: unknown }) {
  const settings = React.useContext(SettingsContext)
  if (type !== "checkbox") return <input type={type} className={className} readOnly />
  const cbStyle = settings.checkboxStyle || "beui_checkbox"
  const shapeCls =
    cbStyle === "rounded_pill" || cbStyle === "soft_circle"
      ? "rounded-full"
      : cbStyle === "native_crisp" || cbStyle === "crisp_square"
        ? "rounded-[2px]"
        : "rounded-[4px]"
  return (
    <span
      data-slot="markdown-task"
      data-checkbox-style={cbStyle}
      className={cn(
        "relative me-2 inline-grid size-3.5 place-items-center align-[-0.125em]",
        settings.checkboxChrome,
      )}
    >
      <input
        type="checkbox"
        checked={Boolean(checked)}
        aria-label={checked ? "Done" : "To do"}
        disabled
        readOnly
        className={cn(
          "peer absolute inset-0 m-0 appearance-none transition-transform duration-150",
          shapeCls,
          "shadow-[inset_0_0_0_1px_var(--chatcn-border-strong)]",
          "checked:bg-chatcn-accent checked:shadow-none forced-colors:appearance-auto",
          className,
        )}
      />
      <CheckIcon
        aria-hidden="true"
        strokeWidth={2}
        className="text-chatcn-accent-fg pointer-events-none relative size-3 opacity-0 peer-checked:opacity-100 forced-colors:hidden"
      />
    </span>
  )
}

function MarkdownTable({ children }: { children?: React.ReactNode }) {
  const settings = React.useContext(SettingsContext)
  const variant = settings.table.variant || "default"
  const chrome = settings.table.chromeClass

  if (
    variant === "aui_data_table" ||
    variant === "halaska_table" ||
    variant === "uistacks_streaming_table" ||
    variant === "easeui_table"
  ) {
    const extracted = extractMarkdownTableData(children)
    if (extracted && extracted.columns.length > 0) {
      if (variant === "aui_data_table") {
        return (
          <div className="my-5" data-chatcn-table-variant="aui_data_table">
            <AuiDataTable
              columns={extracted.columns}
              rows={extracted.rows}
              className={chrome}
            />
          </div>
        )
      }
      if (variant === "halaska_table") {
        const colLabels = extracted.columns.map((c) => c.label)
        const matrixRows = extracted.rows.map((r) =>
          extracted.columns.map((c) => String(r[c.key] ?? "")),
        )
        return (
          <div className="my-5" data-chatcn-table-variant="halaska_table">
            <HalaskaTable columns={colLabels} rows={matrixRows} className={chrome} />
          </div>
        )
      }
      if (variant === "uistacks_streaming_table") {
        const colLabels = extracted.columns.map((c) => c.label)
        const matrixRows = extracted.rows.map((r) =>
          extracted.columns.map((c) => String(r[c.key] ?? "")),
        )
        return (
          <div className="my-5" data-chatcn-table-variant="uistacks_streaming_table">
            <UiStacksStreamingTable
              columns={colLabels}
              rows={matrixRows}
              className={chrome}
            />
          </div>
        )
      }
      if (variant === "easeui_table") {
        return (
          <div className="my-5" data-chatcn-table-variant="easeui_table">
            <EaseTable className={chrome}>
              <EaseTableHeader>
                <EaseTableRow>
                  {extracted.columns.map((c) => (
                    <EaseTableHead key={c.key}>{c.label}</EaseTableHead>
                  ))}
                </EaseTableRow>
              </EaseTableHeader>
              <EaseTableBody>
                {extracted.rows.map((r, rIdx) => (
                  <EaseTableRow key={rIdx}>
                    {extracted.columns.map((c) => (
                      <EaseTableCell key={c.key}>{String(r[c.key] ?? "")}</EaseTableCell>
                    ))}
                  </EaseTableRow>
                ))}
              </EaseTableBody>
            </EaseTable>
          </div>
        )
      }
    }
  }

  const chatcnVariant: "default" | "striped" | "bordered" =
    variant === "striped" || variant === "bordered" ? variant : "default"

  return (
    <div className="my-5" data-chatcn-table-variant={chatcnVariant}>
      <Table variant={chatcnVariant} className={chrome}>
        {children}
      </Table>
    </div>
  )
}

const baseComponents: Components = {
  h1: ({ children }) => <h1 className={cn(heading, "chatcn-text-24 mt-8 mb-4")}>{children}</h1>,
  h2: ({ children }) => <h2 className={cn(heading, "chatcn-text-20 mt-8 mb-3")}>{children}</h2>,
  h3: ({ children }) => <h3 className={cn(heading, "chatcn-text-16 mt-7 mb-2")}>{children}</h3>,
  h4: ({ children }) => <h4 className={cn(heading, "chatcn-text-15 mt-6 mb-2")}>{children}</h4>,
  h5: ({ children }) => <h5 className={cn(heading, "chatcn-text-15 mt-6 mb-2")}>{children}</h5>,
  h6: ({ children }) => (
    <h6 className={cn(heading, "chatcn-text-15 text-chatcn-fg-muted mt-6 mb-2")}>{children}</h6>
  ),
  p: ({ children }) => <p className="my-4 text-pretty">{children}</p>,
  a: MarkdownLink,
  strong: ({ children }) => <strong className="font-semibold">{children}</strong>,
  em: ({ children }) => <em className="italic">{children}</em>,
  del: ({ children }) => (
    <del className="text-chatcn-fg-subtle decoration-chatcn-fg-subtle">{children}</del>
  ),
  ul: ({ children }) => (
    <ul className="my-4 list-disc ps-6 marker:text-chatcn-fg-subtle [&_ol]:my-1.5 [&_ul]:my-1.5 [&_ul]:list-[circle]">
      {children}
    </ul>
  ),
  ol: ({ children }) => (
    <ol className="my-4 list-decimal ps-6 marker:text-chatcn-fg-subtle marker:tabular-nums [&_ol]:my-1.5 [&_ul]:my-1.5">
      {children}
    </ol>
  ),
  li: ({ children }) => (
    <li className="my-1.5 ps-1 [&>p]:my-2 has-[>[data-slot=markdown-task]]:list-none has-[>[data-slot=markdown-task]]:-ms-5">
      {children}
    </li>
  ),
  blockquote: ({ children }) => (
    <blockquote className="border-chatcn-border-strong text-chatcn-fg-muted my-5 border-s ps-4 [&>p]:my-2">
      {children}
    </blockquote>
  ),
  hr: () => <hr className="border-chatcn-border my-8 border-0 border-t" />,
  pre: ({ children }) => <>{children}</>,
  code: MarkdownCode,
  span: MarkdownSpan,
  input: MarkdownInput,
  table: MarkdownTable,
}

const caretRoot = "[data-slot=markdown][data-caret] > [data-slot=markdown-content]"
const caretCss = `
${caretRoot} > :is(p, h1, h2, h3, h4, h5, h6):last-child::after,
${caretRoot} > :is(ul, ol):last-child > li:last-child::after,
${caretRoot} > blockquote:last-child > p:last-child::after {
  content: "";
  display: inline-block;
  inline-size: 0.52em;
  block-size: 0.52em;
  margin-inline-start: 0.2rem;
  border-radius: 9999px;
  background-color: var(--chatcn-fg-subtle);
  vertical-align: baseline;
  translate: 0 -0.04em;
}
[data-slot=markdown][data-caret=waiting] > [data-slot=markdown-content] > :last-child::after,
[data-slot=markdown][data-caret=waiting] > [data-slot=markdown-content] > :last-child > :last-child::after {
  animation: chatcn-caret-blink 1.2s steps(1, end) infinite;
}
@media (prefers-reduced-motion: reduce) {
  [data-slot=markdown] [data-slot=markdown-content] *::after { animation: none; }
}
`

interface MarkdownProps extends Omit<React.ComponentProps<"div">, "children"> {
  children: string
  streaming?: boolean
  cadence?: boolean | { charsPerSecond?: number; maxLagMs?: number }
  caret?: boolean
  caretStyle?: string
  announce?: boolean
  codeBlock?: Pick<CodeBlockOptions, "showLineNumbers" | "collapseAfter" | "defaultWrap"> & {
    style?: string
    chromeClass?: string
  }
  table?: MarkdownTableOptions
  richBlocks?: MarkdownRichOptions
  density?: "default" | "comfortable"
  markdownStyle?: string
  headingStyle?: string
  emphasisStyle?: string
  proseDensity?: string
  inlineCodeVariant?: string
  inlineCodeChrome?: string
  snippetVariant?: string
  snippetChrome?: string
  linkHoverStyle?: string
  linkHoverChrome?: string
  checkboxStyle?: string
  checkboxChrome?: string
  citationsStyle?: string
  citationsChrome?: string
  components?: Components
}

function Markdown({
  children,
  streaming = false,
  cadence = false,
  caret = true,
  caretStyle = "pulse_dot",
  announce = true,
  codeBlock,
  table,
  richBlocks,
  density = "default",
  markdownStyle = "default",
  headingStyle,
  emphasisStyle,
  proseDensity,
  inlineCodeVariant,
  inlineCodeChrome,
  snippetVariant,
  snippetChrome,
  linkHoverStyle,
  linkHoverChrome,
  checkboxStyle,
  checkboxChrome,
  citationsStyle,
  citationsChrome,
  components: overrides,
  className,
  ...props
}: MarkdownProps) {
  const ref = React.useRef<HTMLDivElement>(null)
  const pace = typeof cadence === "object" ? cadence : {}
  const shown = useChatcnCadence(children, { streaming, enabled: cadence !== false, ...pace })
  const live = shown.revealing
  const message = useChatcnAnnounce(
    live,
    () => ref.current?.querySelector("[data-slot=markdown-content]")?.textContent,
    { enabled: announce },
  )

  const [waiting, setWaiting] = React.useState(false)
  React.useEffect(() => {
    setWaiting(false)
    if (!live) return
    const id = window.setTimeout(() => setWaiting(true), 600)
    return () => window.clearTimeout(id)
  }, [shown.text, live])

  const settings = React.useMemo<MarkdownSettings>(
    () => ({
      codeBlock: codeBlock ?? {},
      table: table ?? {},
      richBlocks: richBlocks ?? {},
      inlineCodeVariant,
      inlineCodeChrome,
      snippetVariant,
      snippetChrome,
      linkHoverStyle,
      linkHoverChrome,
      checkboxStyle,
      checkboxChrome,
      citationsStyle,
      citationsChrome,
      streaming: live,
    }),
    [
      codeBlock,
      table,
      richBlocks,
      inlineCodeVariant,
      inlineCodeChrome,
      snippetVariant,
      snippetChrome,
      linkHoverStyle,
      linkHoverChrome,
      checkboxStyle,
      checkboxChrome,
      citationsStyle,
      citationsChrome,
      live,
    ],
  )
  const merged = React.useMemo(
    () => (overrides ? { ...baseComponents, ...overrides } : baseComponents),
    [overrides],
  )
  const preparedMarkdown = React.useMemo(
    () =>
      richBlocks?.enableMath === false
        ? shown.text
        : normalizeBlockMathFences(shown.text),
    [shown.text, richBlocks?.enableMath],
  )
  const remarkPlugins = React.useMemo(
    () => (richBlocks?.enableMath === false ? [remarkGfm] : [remarkGfm, remarkZenkoMath]),
    [richBlocks?.enableMath],
  )
  const empty = shown.text.trim().length === 0

  const useClassicZenkoTheme = markdownStyle !== "chatcn_markdown"

  return (
    <SettingsContext.Provider value={settings}>
      <div
        ref={ref}
        data-slot="markdown"
        data-markdown-style={markdownStyle}
        data-heading-style={headingStyle}
        data-emphasis-style={emphasisStyle}
        data-prose-density={proseDensity}
        data-streaming={live ? "" : undefined}
        data-caret={live && caret ? (waiting ? "waiting" : "streaming") : undefined}
        data-caret-style={caretStyle}
        aria-busy={live || undefined}
        className={cn(
          "text-chatcn-fg min-w-0 break-words",
          useClassicZenkoTheme && "zenko-prose",
          density === "comfortable" ? "chatcn-text-16 leading-[1.625rem]" : "chatcn-text-15",
          className,
        )}
        {...props}
      >
        <style href="chatcn-markdown-caret" precedence="default">
          {caretCss}
        </style>
        {empty && live && caret ? (
          <span
            aria-hidden="true"
            data-slot="markdown-caret"
            data-caret-style={caretStyle}
            className={cn(
              "zenko-stream-caret",
              waiting && "motion-reduce:animate-none",
            )}
          />
        ) : (
          <div
            data-slot="markdown-content"
            className="space-y-0 [&>*:first-child]:mt-0 [&>*:last-child]:mb-0"
          >
            <ReactMarkdown remarkPlugins={remarkPlugins} components={merged}>
              {preparedMarkdown}
            </ReactMarkdown>
          </div>
        )}
        <span aria-live="polite" aria-atomic="true" className="sr-only">
          {message}
        </span>
      </div>
    </SettingsContext.Provider>
  )
}

export type { MarkdownProps }
export { Markdown }
