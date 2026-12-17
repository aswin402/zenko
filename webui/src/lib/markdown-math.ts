/**
 * Deterministic, zero-regex Markdown math scanner & remark plugin for Zenko.
 *
 * Supports:
 * - Display math: `$$ ... $$` (single-line or multi-line) and `\[ ... \]`
 * - Inline math: `$ ... $` (currency-safe) and `\( ... \)`
 *
 * Strictly skips fenced code blocks (``` / ~~~) and inline code spans (`...`).
 */

interface MdastNode {
  type: string
  value?: string
  children?: MdastNode[]
  data?: {
    hName?: string
    hProperties?: Record<string, string>
  }
}

function isAsciiDigit(ch: string | undefined): boolean {
  if (!ch) return false
  const c = ch.charCodeAt(0)
  return c >= 48 && c <= 57
}

function isWhitespace(ch: string | undefined): boolean {
  return ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r'
}

function isWordBoundarySpace(ch: string | undefined): boolean {
  return ch === undefined || isWhitespace(ch) || ch === '(' || ch === '[' || ch === '{' || ch === ',' || ch === ':' || ch === ';' || ch === '—' || ch === '–'
}

const MATH_SIGNAL_CHARS = new Set([
  '=',
  '+',
  '-',
  '*',
  '/',
  '^',
  '_',
  '\\',
  '{',
  '}',
  '(',
  ')',
  '<',
  '>',
  '|',
  '∑',
  '∫',
  '√',
  'π',
  '∞',
  '±',
  '≤',
  '≥',
  '≠',
  '≈',
  '·',
  '×',
  '÷',
  '′',
  "'",
])

function looksLikeCurrencySpan(inner: string): boolean {
  // Reject prose between two dollar amounts like "$50 for hosting and $20 for storage"
  if (inner.length > 260) return true
  let hasMathSignal = false
  for (let i = 0; i < inner.length; i++) {
    if (MATH_SIGNAL_CHARS.has(inner[i])) {
      hasMathSignal = true
      break
    }
  }
  if (!hasMathSignal && inner.includes(' ') && isAsciiDigit(inner[0])) {
    return true
  }
  // If multiple spaces and no math operator or LaTeX command, likely currency text
  let spaceCount = 0
  for (let i = 0; i < inner.length; i++) {
    if (inner[i] === ' ') spaceCount += 1
  }
  if (!hasMathSignal && spaceCount >= 3) return true
  return false
}

function countLeadingChar(line: string, target: string): number {
  let i = 0
  while (i < line.length && line[i] === ' ') i += 1
  if (i > 3) return 0
  let count = 0
  while (i + count < line.length && line[i + count] === target) count += 1
  return count
}

function isAsciiPunctuation(ch: string | undefined): boolean {
  if (!ch) return false
  const c = ch.charCodeAt(0)
  return (
    (c >= 33 && c <= 47) ||
    (c >= 58 && c <= 64) ||
    (c >= 91 && c <= 96) ||
    (c >= 123 && c <= 126)
  )
}

/**
 * Escapes CommonMark backslash-punctuation sequences and emphasis delimiters inside a
 * protected LaTeX math span so `remark-parse` delivers the exact original TeX string to
 * `remarkZenkoMath` without stripping `\\`, `\{`, `\}`, `\,` or turning `_` / `*` into `<em>`.
 */
function protectInnerLatexForCommonMark(inner: string): string {
  let out = ''
  for (let i = 0; i < inner.length; i++) {
    const ch = inner[i]
    const next = inner[i + 1]
    if (ch === '\\' && next === '\\') {
      // Quadruple so CommonMark unescapes `\\\\` unambiguously back to LaTeX `\\`.
      out += '\\\\\\\\'
      i += 1
      continue
    }
    if (ch === '\\' && isAsciiPunctuation(next)) {
      // Double the backslash so CommonMark unescapes `\\<punct>` back to `\<punct>`.
      out += '\\\\'
      out += next
      i += 1
      continue
    }
    if (ch === '_' || ch === '*' || ch === '~' || ch === '[' || ch === ']') {
      out += '\\'
      out += ch
      continue
    }
    out += ch
  }
  return out
}

/**
 * Protects inline LaTeX delimiters (`\( ... \)` and `\[ ... \]`) outside inline backtick spans
 * from CommonMark backslash-escape stripping before `remark-parse` runs.
 */
function protectInlineLatexDelimiters(line: string): string {
  if (!line.includes('\\(') && !line.includes('\\[')) {
    return line
  }
  let out = ''
  let i = 0
  let activeCodeTicks = 0

  while (i < line.length) {
    const ch = line[i]

    // Track CommonMark inline code spans (`...`, ``...``, etc.)
    if (ch === '`') {
      let run = 1
      while (i + run < line.length && line[i + run] === '`') run += 1
      if (activeCodeTicks === 0) {
        activeCodeTicks = run
      } else if (activeCodeTicks === run) {
        activeCodeTicks = 0
      }
      out += line.slice(i, i + run)
      i += run
      continue
    }

    if (activeCodeTicks === 0 && ch === '\\') {
      const next = line[i + 1]
      if (next === '(' || next === '[') {
        const closeToken = next === '(' ? '\\)' : '\\]'
        const closeIdx = line.indexOf(closeToken, i + 2)
        if (closeIdx > i + 2) {
          const inner = line.slice(i + 2, closeIdx)
          if (inner.trim().length > 0) {
            out += next === '(' ? '\\\\(' : '\\\\['
            out += protectInnerLatexForCommonMark(inner)
            out += next === '(' ? '\\\\)' : '\\\\]'
            i = closeIdx + 2
            continue
          }
        }
      }
    }

    out += ch
    i += 1
  }

  return out
}

/**
 * Pre-pass that lifts standalone display math blocks (`$$ ... $$` and `\[ ... \]`)
 * outside fenced code blocks into ```math fences and protects inline LaTeX delimiters
 * (`\( ... \)` and inline `\[ ... \]`) from CommonMark backslash-escape stripping.
 */
export function normalizeBlockMathFences(markdown: string): string {
  if (
    !markdown.includes('$$') &&
    !markdown.includes('\\[') &&
    !markdown.includes('\\(')
  ) {
    return markdown
  }

  const lines = markdown.split('\n')
  const out: string[] = []
  let activeFenceChar: '`' | '~' | null = null
  let activeFenceLen = 0
  let inMathBlock: '$$' | '\\[' | null = null
  let mathLines: string[] = []

  for (let idx = 0; idx < lines.length; idx++) {
    const line = lines[idx]
    const trimmed = line.trim()

    if (inMathBlock) {
      const closeToken = inMathBlock === '$$' ? '$$' : '\\]'
      if (trimmed === closeToken) {
        out.push('```math')
        out.push(...mathLines)
        out.push('```')
        inMathBlock = null
        mathLines = []
        continue
      }
      if (trimmed.endsWith(closeToken)) {
        const before = trimmed.slice(0, trimmed.length - closeToken.length).trimEnd()
        if (before.length > 0) mathLines.push(before)
        out.push('```math')
        out.push(...mathLines)
        out.push('```')
        inMathBlock = null
        mathLines = []
        continue
      }
      mathLines.push(line)
      continue
    }

    // Track regular fenced code blocks so we never alter math-looking text inside code
    if (activeFenceChar) {
      const len = countLeadingChar(line, activeFenceChar)
      if (len >= activeFenceLen && trimmed.length === len) {
        activeFenceChar = null
        activeFenceLen = 0
      }
      out.push(line)
      continue
    }
    const btCount = countLeadingChar(line, '`')
    if (btCount >= 3) {
      activeFenceChar = '`'
      activeFenceLen = btCount
      out.push(line)
      continue
    }
    const tildeCount = countLeadingChar(line, '~')
    if (tildeCount >= 3) {
      activeFenceChar = '~'
      activeFenceLen = tildeCount
      out.push(line)
      continue
    }

    // Single-line standalone display math: `$$ ... $$`
    if (trimmed.startsWith('$$') && trimmed.endsWith('$$') && trimmed.length > 4) {
      const inner = trimmed.slice(2, -2).trim()
      if (inner.length > 0 && !inner.includes('$$')) {
        out.push('```math')
        out.push(inner)
        out.push('```')
        continue
      }
    }

    // Single-line standalone display math: `\[ ... \]`
    if (trimmed.startsWith('\\[') && trimmed.endsWith('\\]') && trimmed.length > 4) {
      const inner = trimmed.slice(2, -2).trim()
      if (inner.length > 0) {
        out.push('```math')
        out.push(inner)
        out.push('```')
        continue
      }
    }

    // Multi-line display math opener: `$$` or `$$ expr...`
    if (trimmed === '$$' || (trimmed.startsWith('$$') && !trimmed.slice(2).includes('$$'))) {
      inMathBlock = '$$'
      mathLines = []
      const rest = trimmed.slice(2).trim()
      if (rest.length > 0) mathLines.push(rest)
      continue
    }

    // Multi-line display math opener: `\[` or `\[ expr...`
    if (trimmed === '\\[' || (trimmed.startsWith('\\[') && !trimmed.includes('\\]'))) {
      inMathBlock = '\\['
      mathLines = []
      const rest = trimmed.slice(2).trim()
      if (rest.length > 0) mathLines.push(rest)
      continue
    }

    out.push(protectInlineLatexDelimiters(line))
  }

  // Unclosed streaming math block: emit as math fence so MathFormula renders gracefully
  if (inMathBlock) {
    out.push('```math')
    out.push(...mathLines)
    out.push('```')
  }

  return out.join('\n')
}

interface TextMathSegment {
  kind: 'text' | 'inline' | 'block'
  value: string
}

/** Deterministic character-level scanner splitting a plain text string into text + math segments. */
export function scanInlineMathSegments(text: string): TextMathSegment[] | null {
  if (
    !text.includes('$') &&
    !text.includes('\\(') &&
    !text.includes('\\[')
  ) {
    return null
  }

  const segments: TextMathSegment[] = []
  let buf = ''
  let i = 0
  let foundMath = false

  const flushText = () => {
    if (buf.length > 0) {
      segments.push({ kind: 'text', value: buf })
      buf = ''
    }
  }

  while (i < text.length) {
    const ch = text[i]
    const next = text[i + 1]

    // Escaped dollar `\$` -> literal `$`
    if (ch === '\\' && next === '$') {
      buf += '$'
      i += 2
      continue
    }

    // LaTeX inline `\( ... \)`
    if (ch === '\\' && next === '(') {
      const closeIdx = text.indexOf('\\)', i + 2)
      if (closeIdx > i + 2) {
        const tex = text.slice(i + 2, closeIdx).trim()
        if (tex.length > 0) {
          flushText()
          segments.push({ kind: 'inline', value: tex })
          foundMath = true
          i = closeIdx + 2
          continue
        }
      }
    }

    // LaTeX display `\[ ... \]`
    if (ch === '\\' && next === '[') {
      const closeIdx = text.indexOf('\\]', i + 2)
      if (closeIdx > i + 2) {
        const tex = text.slice(i + 2, closeIdx).trim()
        if (tex.length > 0) {
          flushText()
          segments.push({ kind: 'block', value: tex })
          foundMath = true
          i = closeIdx + 2
          continue
        }
      }
    }

    // Inline display math `$$ ... $$`
    if (ch === '$' && next === '$') {
      const closeIdx = text.indexOf('$$', i + 2)
      if (closeIdx > i + 2) {
        const tex = text.slice(i + 2, closeIdx).trim()
        if (tex.length > 0) {
          flushText()
          segments.push({ kind: 'block', value: tex })
          foundMath = true
          i = closeIdx + 2
          continue
        }
      }
    }

    // Single-dollar inline math `$ ... $` (currency-safe)
    if (ch === '$' && next !== '$' && !isWhitespace(next)) {
      const prev = i > 0 ? text[i - 1] : undefined
      // Don't trigger mid-identifier (e.g. `foo$bar`)
      const prevAlphaNum =
        prev !== undefined &&
        ((prev >= 'a' && prev <= 'z') ||
          (prev >= 'A' && prev <= 'Z') ||
          isAsciiDigit(prev))
      if (!prevAlphaNum || isWordBoundarySpace(prev)) {
        // Scan forward for matching unescaped `$` on the same line
        let j = i + 1
        let closeIdx = -1
        while (j < text.length) {
          const c = text[j]
          if (c === '\n') break
          if (c === '\\' && j + 1 < text.length) {
            j += 2
            continue
          }
          if (c === '$') {
            const beforeClose = text[j - 1]
            const afterClose = text[j + 1]
            if (!isWhitespace(beforeClose) && !isAsciiDigit(afterClose) && afterClose !== '$') {
              closeIdx = j
              break
            }
          }
          j += 1
        }
        if (closeIdx > i + 1) {
          const tex = text.slice(i + 1, closeIdx)
          if (tex.trim().length > 0 && !looksLikeCurrencySpan(tex)) {
            flushText()
            segments.push({ kind: 'inline', value: tex.trim() })
            foundMath = true
            i = closeIdx + 1
            continue
          }
        }
      }
    }

    buf += ch
    i += 1
  }

  if (!foundMath) return null
  flushText()
  return segments
}

const SKIP_NODE_TYPES = new Set(['code', 'inlineCode', 'html'])

function transformMathTree(node: MdastNode): void {
  if (!node.children || SKIP_NODE_TYPES.has(node.type)) return

  const nextChildren: MdastNode[] = []
  let mutated = false

  for (const child of node.children) {
    if (child.type === 'text' && typeof child.value === 'string') {
      const segs = scanInlineMathSegments(child.value)
      if (segs) {
        mutated = true
        for (const seg of segs) {
          if (seg.kind === 'text') {
            nextChildren.push({ type: 'text', value: seg.value })
          } else {
            nextChildren.push({
              type: 'zenkoMath',
              data: {
                hName: 'span',
                hProperties: {
                  'data-zenko-math': seg.kind,
                  'data-tex': seg.value,
                },
              },
            })
          }
        }
        continue
      }
    } else {
      transformMathTree(child)
    }
    nextChildren.push(child)
  }

  if (mutated) {
    node.children = nextChildren
  }
}

/** Remark plugin converting inline `$...$`, `\( ... \)`, `$$...$$`, and `\[...\]` into math nodes. */
export function remarkZenkoMath() {
  return (tree: MdastNode) => {
    transformMathTree(tree)
  }
}
