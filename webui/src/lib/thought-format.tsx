import type { ReactNode } from 'react'

/**
 * Deterministic, zero-regex inline formatter for model reasoning summaries.
 *
 * OpenAI Codex / Responses models emit reasoning summaries with Markdown bold
 * section headers (`**Calculating split ratios**`) and inline code spans
 * (`` `Cargo.toml` ``). Rendering them cleanly keeps every reasoning viewport
 * (Vertical Stream, BeUI Activity, Transitions, AICSS, Worked For) readable
 * without heavy full-markdown re-parsing on every streaming token.
 */
export function renderThoughtInline(text: ReactNode): ReactNode {
  if (typeof text !== 'string' || !text || (!text.includes('**') && !text.includes('`'))) {
    return text
  }

  const out: ReactNode[] = []
  let buf = ''
  let i = 0
  let key = 0

  const flush = () => {
    if (buf.length > 0) {
      out.push(buf)
      buf = ''
    }
  }

  while (i < text.length) {
    const ch = text[i]

    // Inline code span: `code` (same line only)
    if (ch === '`') {
      const nl = text.indexOf('\n', i + 1)
      const close = text.indexOf('`', i + 1)
      if (close > i + 1 && (nl === -1 || close < nl)) {
        const inner = text.slice(i + 1, close)
        if (inner.length > 0) {
          flush()
          out.push(
            <code
              key={`c-${key++}`}
              className="rounded bg-[var(--card)]/85 px-1 py-px font-mono text-[0.94em] text-[var(--fg)]/85"
            >
              {inner}
            </code>,
          )
          i = close + 1
          continue
        }
      }
    }

    // Bold span: **heading or emphasis** (same line only)
    if (ch === '*' && text[i + 1] === '*') {
      const nl = text.indexOf('\n', i + 2)
      const close = text.indexOf('**', i + 2)
      if (close > i + 2 && (nl === -1 || close < nl)) {
        const inner = text.slice(i + 2, close)
        if (inner.trim().length > 0) {
          flush()
          out.push(
            <strong key={`b-${key++}`} className="font-semibold text-[var(--fg)]/88">
              {inner}
            </strong>,
          )
          i = close + 2
          continue
        }
      }
    }

    buf += ch
    i += 1
  }

  flush()
  return out
}
