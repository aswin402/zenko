/**
 * Synchronous, zero-WASM syntax tokenizer backing ChatCN `CodeBlock` and `DiffViewer`
 * via Zenko's already-bundled `prism-react-renderer` (`Prism`) and `--chatcn-syntax-*`
 * theme variables (100% bound to the active global 60/30/10 theme).
 */
import { Prism } from 'prism-react-renderer'

export type ChatcnTokenRole =
  | 'plain'
  | 'keyword'
  | 'comment'
  | 'string'
  | 'constant'
  | 'function'
  | 'type'
  | 'tag'
  | 'attribute'
  | 'punctuation'

export interface ChatcnToken {
  content: string
  role: ChatcnTokenRole
}

export type ChatcnTokenLine = ChatcnToken[]

export const chatcnTokenClass: Record<ChatcnTokenRole, string> = {
  plain: 'text-chatcn-syntax-plain',
  keyword: 'text-chatcn-syntax-keyword',
  comment: 'text-chatcn-syntax-comment',
  string: 'text-chatcn-syntax-string',
  constant: 'text-chatcn-syntax-constant',
  function: 'text-chatcn-syntax-function',
  type: 'text-chatcn-syntax-type',
  tag: 'text-chatcn-syntax-tag',
  attribute: 'text-chatcn-syntax-attribute',
  punctuation: 'text-chatcn-syntax-punctuation',
}

const LANG_ALIASES: Readonly<Record<string, string>> = {
  ts: 'typescript',
  tsx: 'tsx',
  js: 'javascript',
  jsx: 'jsx',
  py: 'python',
  rs: 'rust',
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  yml: 'yaml',
  md: 'markdown',
  text: 'plain',
  txt: 'plain',
}

const LANG_LABELS: Readonly<Record<string, string>> = {
  typescript: 'TypeScript',
  tsx: 'TSX',
  javascript: 'JavaScript',
  jsx: 'JSX',
  rust: 'Rust',
  python: 'Python',
  bash: 'Bash',
  json: 'JSON',
  yaml: 'YAML',
  toml: 'TOML',
  sql: 'SQL',
  css: 'CSS',
  html: 'HTML',
  diff: 'Diff',
  markdown: 'Markdown',
  go: 'Go',
  plain: 'Plain text',
}

const PRISM_TYPE_ROLE: Readonly<Record<string, ChatcnTokenRole>> = {
  comment: 'comment',
  prolog: 'comment',
  doctype: 'comment',
  cdata: 'comment',
  string: 'string',
  char: 'string',
  'template-string': 'string',
  regex: 'string',
  keyword: 'keyword',
  operator: 'keyword',
  builtin: 'keyword',
  number: 'constant',
  boolean: 'constant',
  constant: 'constant',
  symbol: 'constant',
  function: 'function',
  'class-name': 'type',
  'maybe-class-name': 'type',
  tag: 'tag',
  'attr-name': 'attribute',
  property: 'attribute',
  punctuation: 'punctuation',
}

export function resolveLanguage(language?: string): string {
  const raw = (language ?? '').trim().toLowerCase()
  if (!raw) return 'plain'
  return LANG_ALIASES[raw] ?? raw
}

export function languageLabel(language?: string): string {
  const id = resolveLanguage(language)
  return LANG_LABELS[id] ?? (id === 'plain' ? 'Text' : id.toUpperCase())
}

export function isLanguageReady(language?: string): boolean {
  const id = resolveLanguage(language)
  return id !== 'plain' && Boolean(Prism.languages[id])
}

export async function loadLanguage(_language?: string): Promise<void> {
  // Prism grammars are bundled synchronously — nothing async to fetch.
}

export function plainLines(code: string): ChatcnTokenLine[] {
  return code.split('\n').map((line) => (line ? [{ content: line, role: 'plain' }] : []))
}

function flattenPrismTokens(
  tokens: Array<string | Prism.Token>,
  inherited: ChatcnTokenRole,
  out: ChatcnToken[],
) {
  for (const tok of tokens) {
    if (typeof tok === 'string') {
      if (tok) out.push({ content: tok, role: inherited })
      continue
    }
    const role = PRISM_TYPE_ROLE[tok.type] ?? inherited
    if (typeof tok.content === 'string') {
      if (tok.content) out.push({ content: tok.content, role })
    } else if (Array.isArray(tok.content)) {
      flattenPrismTokens(tok.content as Array<string | Prism.Token>, role, out)
    } else {
      flattenPrismTokens([tok.content as Prism.Token], role, out)
    }
  }
}

function splitTokensIntoLines(flat: ChatcnToken[]): ChatcnTokenLine[] {
  const lines: ChatcnTokenLine[] = [[]]
  for (const tok of flat) {
    const parts = tok.content.split('\n')
    for (let i = 0; i < parts.length; i++) {
      if (i > 0) lines.push([])
      const seg = parts[i]
      if (seg) lines[lines.length - 1]!.push({ content: seg, role: tok.role })
    }
  }
  return lines
}

const TOKENIZE_LRU_MAX = 128
const tokenizeLru = new Map<string, ChatcnTokenLine[]>()

export function tokenize(code: string, language?: string): ChatcnTokenLine[] | null {
  const id = resolveLanguage(language)
  const grammar = Prism.languages[id]
  if (!grammar) return null
  const cacheKey = `${id}\0${code.length}\0${code}`
  const hit = tokenizeLru.get(cacheKey)
  if (hit) {
    tokenizeLru.delete(cacheKey)
    tokenizeLru.set(cacheKey, hit)
    return hit
  }
  const raw = Prism.tokenize(code, grammar)
  const flat: ChatcnToken[] = []
  flattenPrismTokens(raw as Array<string | Prism.Token>, 'plain', flat)
  const lines = splitTokensIntoLines(flat)
  if (code.length <= 64_000) {
    tokenizeLru.set(cacheKey, lines)
    while (tokenizeLru.size > TOKENIZE_LRU_MAX) {
      const oldest = tokenizeLru.keys().next().value
      if (oldest !== undefined) tokenizeLru.delete(oldest)
      else break
    }
  }
  return lines
}

function hasMultilineBoundaryToken(line: string): boolean {
  return (
    line.includes('/*') ||
    line.includes('*/') ||
    line.includes('"""') ||
    line.includes("'''") ||
    line.includes('`') ||
    line.includes('<!--') ||
    line.includes('-->')
  )
}

/**
 * True incremental line-cached tokenizer for streaming code blocks:
 * re-tokenizes ONLY the dirty trailing line(s) in O(tail) whenever preceding lines are
 * immutable and free of unclosed multi-line delimiters, falling back to full tokenize safely.
 */
export function createLineTokenizer(language?: string) {
  const id = resolveLanguage(language)
  let prevLines: string[] = []
  let prevTokens: ChatcnTokenLine[] | null = null
  let prevSafePrefix = 0

  return {
    update(code: string): ChatcnTokenLine[] | null {
      const grammar = Prism.languages[id]
      if (!grammar) return null
      const nextLines = code.split('\n')

      // Fast incremental path: reuse already-tokenized immutable prefix lines
      if (prevTokens && prevLines.length > 1 && nextLines.length >= prevLines.length) {
        let common = 0
        const maxCommon = Math.min(prevLines.length - 1, nextLines.length - 1, prevSafePrefix)
        while (common < maxCommon && prevLines[common] === nextLines[common]) {
          common += 1
        }
        if (common > 0) {
          const tailSlice = nextLines.slice(common)
          const tailUnsafe = tailSlice.some(hasMultilineBoundaryToken)
          if (!tailUnsafe) {
            const rawTail = Prism.tokenize(tailSlice.join('\n'), grammar)
            const flatTail: ChatcnToken[] = []
            flattenPrismTokens(rawTail as Array<string | Prism.Token>, 'plain', flatTail)
            const tailTokens = splitTokensIntoLines(flatTail)
            const merged = prevTokens.slice(0, common).concat(tailTokens)
            prevLines = nextLines
            prevTokens = merged
            // Advance safe prefix across newly completed single-line entries
            prevSafePrefix = Math.max(common, nextLines.length - 1)
            return merged
          }
        }
      }

      const full = tokenize(code, id)
      prevLines = nextLines
      prevTokens = full
      // Compute longest prefix free of multi-line delimiter boundaries
      let safe = 0
      for (let i = 0; i < nextLines.length - 1; i++) {
        if (hasMultilineBoundaryToken(nextLines[i]!)) break
        safe = i + 1
      }
      prevSafePrefix = safe
      return full
    },
  }
}
