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

export function tokenize(code: string, language?: string): ChatcnTokenLine[] | null {
  const id = resolveLanguage(language)
  const grammar = Prism.languages[id]
  if (!grammar) return null
  const raw = Prism.tokenize(code, grammar)
  const flat: ChatcnToken[] = []
  flattenPrismTokens(raw as Array<string | Prism.Token>, 'plain', flat)
  return splitTokensIntoLines(flat)
}

export function createLineTokenizer(language?: string) {
  return {
    update(code: string): ChatcnTokenLine[] | null {
      return tokenize(code, language)
    },
  }
}
