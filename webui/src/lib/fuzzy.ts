/**
 * Deterministic, zero-regex fuzzy matcher for Global Quick Search & Sidebar Chat Search.
 * Ranks subsequence matches with prefix, word-boundary, and contiguous-run bonuses.
 */

export interface FuzzyMatchResult {
  score: number
  indices: number[]
}

const isWordBoundary = (text: string, idx: number): boolean => {
  if (idx === 0) return true
  const prev = text.charCodeAt(idx - 1)
  return (
    prev === 32 || // space
    prev === 45 || // -
    prev === 95 || // _
    prev === 47 || // /
    prev === 46 || // .
    prev === 58 // :
  )
}

function matchSingleToken(tokenLower: string, target: string, targetLower: string): FuzzyMatchResult | null {
  const tLen = tokenLower.length
  const sLen = targetLower.length
  if (tLen === 0) return { score: 0, indices: [] }
  if (tLen > sLen) return null

  // Fast exact-substring preference check for highest precision
  const exactIdx = targetLower.indexOf(tokenLower)
  if (exactIdx !== -1) {
    const indices: number[] = []
    for (let i = 0; i < tLen; i += 1) indices.push(exactIdx + i)
    let score = 40 + tLen * 6
    if (exactIdx === 0) score += 35
    else if (isWordBoundary(target, exactIdx)) score += 20
    score -= exactIdx * 0.15 + sLen * 0.04
    return { score, indices }
  }

  // Greedy forward subsequence with boundary/continuity scoring
  const indices: number[] = []
  let qi = 0
  let score = 0
  let prevIdx = -2

  for (let si = 0; si < sLen && qi < tLen; si += 1) {
    if (targetLower.charCodeAt(si) === tokenLower.charCodeAt(qi)) {
      indices.push(si)
      score += 4
      if (si === 0 && qi === 0) score += 18
      else if (isWordBoundary(target, si)) score += 12
      if (si === prevIdx + 1) score += 8
      else if (prevIdx >= 0) score -= Math.min(6, (si - prevIdx - 1) * 0.4)
      prevIdx = si
      qi += 1
    }
  }

  if (qi !== tLen) return null
  score -= sLen * 0.04
  return { score, indices }
}

/**
 * Matches a multi-word query against a primary string and optional secondary metadata strings.
 * Returns `null` if any query word fails to match across the combined candidate fields.
 */
export function fuzzyMatch(
  query: string,
  primary: string,
  extraFields: readonly string[] = [],
): FuzzyMatchResult | null {
  const trimmed = query.trim().toLowerCase()
  if (!trimmed) return { score: 0, indices: [] }

  const tokens = trimmed.split(/\s+/).filter(Boolean)
  const primaryLower = primary.toLowerCase()
  const extraLowers = extraFields.map((f) => ({ raw: f, lower: f.toLowerCase() }))

  let totalScore = 0
  const indexSet = new Set<number>()

  for (const tok of tokens) {
    const primaryHit = matchSingleToken(tok, primary, primaryLower)
    if (primaryHit) {
      totalScore += primaryHit.score * 1.4
      for (const idx of primaryHit.indices) indexSet.add(idx)
      continue
    }

    let bestExtra = -Infinity
    for (const ex of extraLowers) {
      const hit = matchSingleToken(tok, ex.raw, ex.lower)
      if (hit && hit.score > bestExtra) {
        bestExtra = hit.score
      }
    }
    if (bestExtra === -Infinity) return null
    totalScore += bestExtra * 0.75
  }

  return {
    score: totalScore,
    indices: Array.from(indexSet).sort((a, b) => a - b),
  }
}

export interface TextSegment {
  text: string
  highlighted: boolean
}

export function splitFuzzySegments(text: string, indices: readonly number[]): TextSegment[] {
  if (indices.length === 0) return [{ text, highlighted: false }]
  const hitSet = new Set(indices)
  const out: TextSegment[] = []
  let curText = ''
  let curHit = hitSet.has(0)

  for (let i = 0; i < text.length; i += 1) {
    const isHit = hitSet.has(i)
    if (isHit === curHit) {
      curText += text[i]
    } else {
      if (curText) out.push({ text: curText, highlighted: curHit })
      curText = text[i]
      curHit = isHit
    }
  }
  if (curText) out.push({ text: curText, highlighted: curHit })
  return out
}
