/**
 * Deterministic, zero-regex Markdown prompt-card detector & remark AST plugin.
 *
 * Promotes two clean patterns into Zenko's ChatGPT-style `<PromptCard>`:
 * 1. Explicit fenced blocks: ```` ```prompt title="My Prompt" ```` (and aliases
 *    `canvas`, `draft`, `template`, `doc`, `document`).
 * 2. Prompt-handoff callouts: a lead-in paragraph or heading such as
 *    `"Once you're in, you can paste this prompt:"` immediately followed by a
 *    Markdown `blockquote` or plain-text fenced block.
 *
 * Pure mdast tree walking + lowercase phrase scanning (zero ad-hoc regex).
 */

export const PROMPT_FENCE_LANGS = new Set([
  'prompt',
  'canvas',
  'draft',
  'template',
  'doc',
  'document',
])

const PROMOTABLE_CODE_LANGS = new Set([
  '',
  'text',
  'txt',
  'plain',
  'plaintext',
  'markdown',
  'md',
])

const PROMPT_HANDOFF_PHRASES: readonly string[] = [
  'paste this prompt',
  'copy this prompt',
  'use this prompt',
  'try this prompt',
  'paste the prompt',
  'copy the prompt',
  'use the prompt',
  'following prompt',
  'this prompt',
  'the prompt',
  'here is a prompt',
  'here is your prompt',
  'here is the prompt',
  "here's a prompt",
  "here's your prompt",
  "here's the prompt",
  'ready-to-paste prompt',
  'ready to paste prompt',
  'master prompt',
  'system prompt',
  'prompt template',
  'video prompt',
  'image prompt',
  'prompt below',
  'prompt you can',
  'prompt:',
]

const NAMED_PROMPT_LABELS: ReadonlyArray<{ cue: string; label: string }> = [
  { cue: 'master prompt', label: 'Master Prompt' },
  { cue: 'system prompt', label: 'System Prompt' },
  { cue: 'prompt template', label: 'Prompt Template' },
  { cue: 'video prompt', label: 'Video Prompt' },
  { cue: 'image prompt', label: 'Image Prompt' },
]

interface MdastNode {
  type: string
  value?: string
  lang?: string | null
  meta?: string | null
  depth?: number
  ordered?: boolean
  start?: number | null
  url?: string
  children?: MdastNode[]
  data?: {
    hName?: string
    hProperties?: Record<string, string>
  }
}

function normalizeSmartPunctuation(input: string): string {
  let out = ''
  for (let i = 0; i < input.length; i++) {
    const code = input.charCodeAt(i)
    if (code === 0x2018 || code === 0x2019) {
      out += "'"
    } else if (code === 0x201c || code === 0x201d) {
      out += '"'
    } else {
      out += input[i]
    }
  }
  return out
}

function collapseSpaces(input: string): string {
  let out = ''
  let prevSpace = false
  for (let i = 0; i < input.length; i++) {
    const c = input.charCodeAt(i)
    const isWs = c === 32 || c === 9 || c === 10 || c === 13
    if (isWs) {
      if (!prevSpace && out.length > 0) out += ' '
      prevSpace = true
    } else {
      out += input[i]
      prevSpace = false
    }
  }
  return out.endsWith(' ') ? out.slice(0, -1) : out
}

/**
 * Deterministically parses a fenced code block's info-string `meta` into an
 * optional card title (`title="My Prompt"`, `title='My Prompt'`, `title=Foo`,
 * or bare title text after the language token). Zero regex.
 */
export function parsePromptFenceMeta(meta?: string | null): string | undefined {
  if (!meta) return undefined
  const trimmed = meta.trim()
  if (!trimmed) return undefined

  const lower = trimmed.toLowerCase()
  const titleIdx = lower.indexOf('title=')
  if (titleIdx >= 0) {
    let pos = titleIdx + 6
    if (pos >= trimmed.length) return undefined
    const quote = trimmed[pos]
    if (quote === '"' || quote === "'") {
      pos += 1
      let out = ''
      while (pos < trimmed.length) {
        const ch = trimmed[pos]
        if (ch === '\\' && pos + 1 < trimmed.length) {
          out += trimmed[pos + 1]
          pos += 2
          continue
        }
        if (ch === quote) break
        out += ch
        pos += 1
      }
      const clean = out.trim()
      return clean || undefined
    }
    let end = pos
    while (end < trimmed.length && trimmed.charCodeAt(end) > 32) end += 1
    const clean = trimmed.slice(pos, end).trim()
    return clean || undefined
  }

  // Bare descriptive title after ```prompt (e.g. ```prompt Google Flow Video Prompt)
  if (!trimmed.includes('=')) {
    return trimmed.length > 110 ? `${trimmed.slice(0, 109)}…` : trimmed
  }
  return undefined
}

function extractInlinePlainText(node: MdastNode): string {
  if (typeof node.value === 'string') return node.value
  if (!Array.isArray(node.children)) return ''
  let out = ''
  for (const child of node.children) {
    if (child.type === 'break') {
      out += '\n'
    } else {
      out += extractInlinePlainText(child)
    }
  }
  return out
}

function serializeInlineNode(node: MdastNode): string {
  switch (node.type) {
    case 'text':
      return node.value ?? ''
    case 'inlineCode':
      return `\`${node.value ?? ''}\``
    case 'strong':
      return `**${(node.children ?? []).map(serializeInlineNode).join('')}**`
    case 'emphasis':
      return `*${(node.children ?? []).map(serializeInlineNode).join('')}*`
    case 'delete':
      return `~~${(node.children ?? []).map(serializeInlineNode).join('')}~~`
    case 'break':
      return '  \n'
    case 'link': {
      const label = (node.children ?? []).map(serializeInlineNode).join('')
      return node.url ? `[${label}](${node.url})` : label
    }
    default:
      if (typeof node.value === 'string') return node.value
      return (node.children ?? []).map(serializeInlineNode).join('')
  }
}

function serializeBlockNodes(nodes: readonly MdastNode[]): string {
  const parts: string[] = []
  for (const node of nodes) {
    switch (node.type) {
      case 'heading': {
        const hashes = '#'.repeat(Math.max(1, Math.min(6, node.depth ?? 2)))
        const text = (node.children ?? []).map(serializeInlineNode).join('').trim()
        if (text) parts.push(`${hashes} ${text}`)
        break
      }
      case 'paragraph': {
        const text = (node.children ?? []).map(serializeInlineNode).join('').trim()
        if (text) parts.push(text)
        break
      }
      case 'list': {
        const items = (node.children ?? []).map((item, idx) => {
          const prefix = node.ordered ? `${(node.start ?? 1) + idx}. ` : '- '
          const body = serializeBlockNodes(item.children ?? [])
            .split('\n')
            .map((line, lineIdx) => (lineIdx === 0 ? `${prefix}${line}` : `  ${line}`))
            .join('\n')
          return body
        })
        if (items.length > 0) parts.push(items.join('\n'))
        break
      }
      case 'blockquote': {
        const inner = serializeBlockNodes(node.children ?? [])
          .split('\n')
          .map((line) => (line ? `> ${line}` : '>'))
          .join('\n')
        if (inner) parts.push(inner)
        break
      }
      case 'code': {
        const lang = node.lang ?? ''
        parts.push(`\`\`\`${lang}\n${node.value ?? ''}\n\`\`\``)
        break
      }
      case 'thematicBreak':
        parts.push('---')
        break
      default: {
        const fallback = extractInlinePlainText(node).trim()
        if (fallback) parts.push(fallback)
      }
    }
  }
  return parts.join('\n\n')
}

function stripLeadingMarkdownPrefix(line: string): string {
  let s = line.trim()
  while (s.startsWith('#')) s = s.slice(1).trimStart()
  if (s.startsWith('**') && s.endsWith('**') && s.length > 4) {
    s = s.slice(2, -2).trim()
  }
  return s
}

/**
 * Derives a concise, readable header title for a PromptCard without regex.
 */
export function derivePromptTitle(
  explicitTitle: string | undefined,
  leadText: string | undefined,
  leadWasHeading: boolean,
  bodyText: string,
): string {
  if (explicitTitle?.trim()) return explicitTitle.trim()

  // 1. Check first non-empty line for an explicit heading or `TITLE:` / `PROJECT:` marker
  const lines = bodyText.split('\n')
  for (const raw of lines) {
    const trimmed = raw.trim()
    if (!trimmed) continue
    if (trimmed.startsWith('#')) {
      const cleaned = stripLeadingMarkdownPrefix(trimmed)
      if (cleaned.length >= 3 && cleaned.length <= 104) return cleaned
    }
    const upper = trimmed.toUpperCase()
    for (const marker of ['TITLE:', 'PROMPT:', 'PROJECT:']) {
      if (upper.startsWith(marker)) {
        const rest = stripLeadingMarkdownPrefix(trimmed.slice(marker.length))
        if (rest.length >= 3 && rest.length <= 104) return rest
      }
    }
    break
  }

  // 2. Use heading text directly if the lead node was a heading
  if (leadWasHeading && leadText) {
    const cleanLead = leadText.replace(/:+$/, '').trim()
    if (cleanLead.length >= 3 && cleanLead.length <= 96) return cleanLead
  }

  // 3. Check named prompt cues in lead paragraph (e.g. "Master Prompt", "System Prompt")
  if (leadText) {
    const normLead = normalizeSmartPunctuation(leadText).toLowerCase()
    for (const item of NAMED_PROMPT_LABELS) {
      if (normLead.includes(item.cue)) return item.label
    }
  }

  return 'Prompt'
}

function matchesPromptHandoffText(rawText: string, isHeading: boolean): boolean {
  const clean = collapseSpaces(normalizeSmartPunctuation(rawText)).toLowerCase()
  if (clean.length < 6 || clean.length > 240) return false
  if (!isHeading && !clean.endsWith(':') && !clean.endsWith('prompt')) {
    return false
  }
  for (const phrase of PROMPT_HANDOFF_PHRASES) {
    if (clean.includes(phrase)) return true
  }
  return false
}

/**
 * Streaming-splitter helper: returns true when a completed paragraph chunk ends
 * with a prompt-handoff cue so `splitStreamingMarkdownBlocks` keeps the lead
 * paragraph attached to the blockquote/code block that immediately follows it.
 */
export function endsWithPromptHandoffCue(markdownChunk: string): boolean {
  const trimmed = markdownChunk.trim()
  if (!trimmed) return false
  const lastBlank = trimmed.lastIndexOf('\n\n')
  const tail = (lastBlank >= 0 ? trimmed.slice(lastBlank + 2) : trimmed).trim()
  if (!tail || tail.startsWith('>') || tail.startsWith('```') || tail.startsWith('~~~')) {
    return false
  }
  const isHeading = tail.startsWith('#')
  const text = isHeading ? stripLeadingMarkdownPrefix(tail) : tail
  return matchesPromptHandoffText(text, isHeading)
}

function transformChildren(children: MdastNode[]): void {
  for (let i = 0; i < children.length; i++) {
    const node = children[i]

    // 1. Explicit ```prompt / ```canvas / ```draft / ```template / ```doc fences
    if (node.type === 'code' && typeof node.lang === 'string') {
      const langLower = node.lang.trim().toLowerCase()
      if (PROMPT_FENCE_LANGS.has(langLower)) {
        const metaTitle = parsePromptFenceMeta(node.meta)
        const title = derivePromptTitle(metaTitle, undefined, false, node.value ?? '')
        node.data = {
          ...node.data,
          hProperties: {
            ...(node.data?.hProperties ?? {}),
            'data-prompt-card': 'true',
            'data-prompt-title': title,
          },
        }
        continue
      }
    }

    // 2. Prompt-handoff paragraph/heading + immediate blockquote or plain code block
    if (
      (node.type === 'paragraph' || node.type === 'heading') &&
      i + 1 < children.length
    ) {
      const leadText = extractInlinePlainText(node).trim()
      const isHeading = node.type === 'heading'
      if (matchesPromptHandoffText(leadText, isHeading)) {
        const next = children[i + 1]
        if (next.type === 'blockquote' && Array.isArray(next.children) && next.children.length > 0) {
          const body = serializeBlockNodes(next.children).trim()
          if (body.length >= 20) {
            const title = derivePromptTitle(undefined, leadText, isHeading, body)
            children[i + 1] = {
              type: 'code',
              lang: 'prompt',
              value: body,
              data: {
                hProperties: {
                  'data-prompt-card': 'true',
                  'data-prompt-title': title,
                },
              },
            }
            i += 1
            continue
          }
        } else if (next.type === 'code') {
          const nextLang = (next.lang ?? '').trim().toLowerCase()
          const body = (next.value ?? '').trim()
          if (PROMOTABLE_CODE_LANGS.has(nextLang) && body.length >= 20) {
            const metaTitle = parsePromptFenceMeta(next.meta)
            const title = derivePromptTitle(metaTitle, leadText, isHeading, body)
            children[i + 1] = {
              ...next,
              lang: 'prompt',
              data: {
                ...next.data,
                hProperties: {
                  ...(next.data?.hProperties ?? {}),
                  'data-prompt-card': 'true',
                  'data-prompt-title': title,
                },
              },
            }
            i += 1
            continue
          }
        }
      }
    }

    // Recurse into container children (e.g. list items)
    if (Array.isArray(node.children) && node.children.length > 0) {
      transformChildren(node.children)
    }
  }
}

export function remarkZenkoPromptCards() {
  return (tree: MdastNode) => {
    if (Array.isArray(tree.children)) {
      transformChildren(tree.children)
    }
  }
}
