/**
 * Declarative classification & metadata descriptors for live image, SVG, and video
 * generation surfaces across ZStudio, third-party/MCP media tools, and multimodal models.
 * Zero ad-hoc regexes; single source of truth shared by Chat, Tool Traces, Markdown, and Studio.
 */

import { baseNameFromPath, extFromPath, normalizeZCraftAction } from '@/lib/zcraft-links'
import { getComponentChrome, hasCustomChrome, resolveComponentChrome } from '@/lib/chrome'
import type { ComponentSlots } from '@/lib/types'

export type ImageGenAnimationVariant =
  | 'beui_dither'
  | 'diffusion_veil'
  | 'laser_scanline'
  | 'pixel_matrix'
  | 'aurora_shimmer'

export type VideoGenAnimationVariant =
  | 'beui_cinema_dither'
  | 'filmstrip_frames'
  | 'timeline_waveform'
  | 'shutter_aperture'
  | 'scan_reel'

export type MediaGenSizePreset = 'compact' | 'balanced' | 'fluid'
export type MediaBadgeVisibility = 'hover_only' | 'always' | 'hidden'
export type VideoPlayerStyle = 'floating_pill' | 'minimal_bar' | 'cinema_dock'
export type MediaGenKind = 'image' | 'svg' | 'video'

export interface MediaGenerationDescriptor {
  kind: MediaGenKind
  action: string
  prompt?: string
  resolution: string
  aspectRatio: string
  fps?: number
  formatHint?: string
  outputPath?: string
}

interface PresetSpec {
  width: number
  height: number
  aspect: string
}

const CANVAS_PRESET_MAP: Readonly<Record<string, PresetSpec>> = {
  og_card: { width: 1200, height: 630, aspect: '1200 / 630' },
  twitter_card: { width: 1200, height: 675, aspect: '16 / 9' },
  hd_1080p: { width: 1920, height: 1080, aspect: '16 / 9' },
  hd_720p: { width: 1280, height: 720, aspect: '16 / 9' },
  youtube_thumb: { width: 1280, height: 720, aspect: '16 / 9' },
  slide_16_9: { width: 1280, height: 720, aspect: '16 / 9' },
  square: { width: 1080, height: 1080, aspect: '1 / 1' },
  instagram_post: { width: 1080, height: 1080, aspect: '1 / 1' },
  avatar: { width: 512, height: 512, aspect: '1 / 1' },
  portrait_reel: { width: 1080, height: 1920, aspect: '9 / 16' },
  story: { width: 1080, height: 1920, aspect: '9 / 16' },
  diagram: { width: 1200, height: 760, aspect: '1200 / 760' },
  banner: { width: 1500, height: 500, aspect: '3 / 1' },
  card: { width: 1080, height: 720, aspect: '3 / 2' },
}

const ZSTUDIO_ACTION_MEDIA_KIND: Readonly<Record<string, MediaGenKind>> = {
  create_image: 'image',
  create_3d: 'image',
  edit_image: 'image',
  patch_project: 'image',
  render_template: 'image',
  render_storyboard: 'image',
  snapshot_frames: 'image',
  compare_renders: 'image',
  render_html: 'image',
  create_svg: 'svg',
  create_diagram: 'svg',
  create_animation: 'video',
  create_video: 'video',
  edit_video: 'video',
  deck_to_video: 'video',
  render_recipe: 'video',
  website_to_video: 'video',
}

/** Diagnostic QA actions suppressed from final output gallery when real deliverables exist. */
export const ZSTUDIO_DIAGNOSTIC_QA_ACTIONS: ReadonlySet<string> = new Set([
  'render_storyboard',
  'snapshot_frames',
  'compare_renders',
])

const VIDEO_FORMAT_EXTS: ReadonlySet<string> = new Set([
  'mp4',
  'm4v',
  'webm',
  'mov',
  'gif',
  'apng',
  'animated_svg',
])

const SVG_FORMAT_EXTS: ReadonlySet<string> = new Set(['svg'])

const IMAGE_FORMAT_EXTS: ReadonlySet<string> = new Set(['png', 'webp', 'jpg', 'jpeg'])

const EXTERNAL_VIDEO_TOOL_SEGMENTS: readonly string[] = [
  'generate_video',
  'create_video',
  'edit_video',
  'video_gen',
  'video_generation',
  'text_to_video',
  'image_to_video',
  'render_video',
  'make_video',
  'sora',
  'veo',
  'runway',
  'kling',
  'luma',
]

const EXTERNAL_SVG_TOOL_SEGMENTS: readonly string[] = [
  'generate_svg',
  'create_svg',
  'render_svg',
  'svg_gen',
  'svg_diagram',
]

const EXTERNAL_IMAGE_TOOL_SEGMENTS: readonly string[] = [
  'generate_image',
  'image_gen',
  'image_generation',
  'create_image',
  'text_to_image',
  'edit_image',
  'render_image',
  'make_image',
  'nano_banana',
  'dall_e',
  'dalle',
  'imagen',
  'flux',
  'midjourney',
  'ideogram',
  'recraft',
  'stable_diffusion',
  'sdxl',
]

const VIDEO_MODEL_TOKENS: readonly string[] = [
  'veo',
  'sora',
  'kling',
  'runway',
  'gen-3',
  'gen-4',
  'luma-ray',
  'dream-machine',
  'minimax-video',
  'hailuo',
  'wan-2',
  'hunyuan-video',
  'ltx-video',
  'pika',
]

const IMAGE_MODEL_TOKENS: readonly string[] = [
  'dall-e',
  'gpt-image',
  'imagen',
  'flux',
  'nano-banana',
  'gemini-2.0-flash-exp-image',
  'gemini-2.5-flash-image',
  'image-preview',
  'image-generation',
  'ideogram',
  'midjourney',
  'stable-diffusion',
  'sdxl',
  'sd3',
  'recraft',
  'seedream',
  'playground-v',
  'kolors',
  'qwen-image',
  'hidream',
]

export const MEDIA_GEN_IMAGE_PREVIEW_EXTS: ReadonlySet<string> = new Set([
  'png',
  'webp',
  'jpg',
  'jpeg',
  'svg',
  'gif',
  'apng',
])

export const MEDIA_GEN_VIDEO_PREVIEW_EXTS: ReadonlySet<string> = new Set([
  'mp4',
  'm4v',
  'webm',
  'mov',
])

function pickFirstString(
  obj: Record<string, unknown>,
  keys: readonly string[],
): string | undefined {
  for (const k of keys) {
    const v = obj[k]
    if (typeof v === 'string' && v.trim().length > 0) return v.trim()
  }
  return undefined
}

function pickNumber(obj: Record<string, unknown>, key: string): number | undefined {
  const v = obj[key]
  return typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : undefined
}

function simplifyRatio(w: number, h: number): string {
  const rw = Math.round(w)
  const rh = Math.round(h)
  if (rw <= 0 || rh <= 0) return '16 / 9'
  const ratio = rw / rh
  if (Math.abs(ratio - 16 / 9) < 0.04) return '16 / 9'
  if (Math.abs(ratio - 9 / 16) < 0.04) return '9 / 16'
  if (Math.abs(ratio - 1) < 0.03) return '1 / 1'
  if (Math.abs(ratio - 4 / 3) < 0.04) return '4 / 3'
  if (Math.abs(ratio - 3 / 2) < 0.04) return '3 / 2'
  return `${rw} / ${rh}`
}

function parseAspectAndResolution(
  args: Record<string, unknown>,
  kind: MediaGenKind,
): { aspectRatio: string; resolution: string } {
  const explicitW = pickNumber(args, 'width')
  const explicitH = pickNumber(args, 'height')
  if (explicitW && explicitH) {
    return {
      aspectRatio: simplifyRatio(explicitW, explicitH),
      resolution: `${Math.round(explicitW)} × ${Math.round(explicitH)}`,
    }
  }

  const presetKey = pickFirstString(args, ['preset'])?.toLowerCase()
  if (presetKey && CANVAS_PRESET_MAP[presetKey]) {
    const p = CANVAS_PRESET_MAP[presetKey]
    return { aspectRatio: p.aspect, resolution: `${p.width} × ${p.height}` }
  }

  const sizeStr = pickFirstString(args, ['size', 'resolution'])
  if (sizeStr) {
    const cleaned = sizeStr.toLowerCase().replace('×', 'x')
    const parts = cleaned.split('x')
    if (parts.length === 2) {
      const w = Number.parseInt(parts[0].trim(), 10)
      const h = Number.parseInt(parts[1].trim(), 10)
      if (Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0) {
        return { aspectRatio: simplifyRatio(w, h), resolution: `${w} × ${h}` }
      }
    }
  }

  const aspectRaw = pickFirstString(args, ['aspect_ratio', 'aspectRatio'])
  if (aspectRaw && aspectRaw.includes(':')) {
    const [a, b] = aspectRaw.split(':').map((s) => Number.parseFloat(s.trim()))
    if (Number.isFinite(a) && Number.isFinite(b) && a > 0 && b > 0) {
      return {
        aspectRatio: `${a} / ${b}`,
        resolution: kind === 'video' ? `HD · ${a}:${b}` : `${a}:${b}`,
      }
    }
  }

  if (kind === 'video') {
    return { aspectRatio: '16 / 9', resolution: '1280 × 720' }
  }
  if (kind === 'svg') {
    return { aspectRatio: '16 / 10', resolution: 'SVG · Vector' }
  }
  return { aspectRatio: '16 / 10', resolution: '1200 × 750' }
}

function extractPromptSummary(args: Record<string, unknown>, action: string): string | undefined {
  const direct = pickFirstString(args, [
    'prompt',
    'title',
    'description',
    'recipe',
    'template',
    'kind',
    'url',
    'output',
    'path',
  ])
  if (direct) return direct.length > 96 ? `${direct.slice(0, 93)}…` : direct
  const data = args.data && typeof args.data === 'object' ? (args.data as Record<string, unknown>) : null
  if (data) {
    const nested = pickFirstString(data, ['title', 'headline', 'subtitle', 'prompt'])
    if (nested) return nested.length > 96 ? `${nested.slice(0, 93)}…` : nested
  }
  return action ? action.replace(/_/g, ' ') : undefined
}

const FILE_WRITE_MEDIA_TOOLS: ReadonlySet<string> = new Set([
  'write_file',
  'hash_edit',
  'edit_file',
])

const SHELL_RENDER_TOOLS: ReadonlySet<string> = new Set([
  'shell_exec',
  'script_block',
  'bash',
  'run_command',
])

const READ_ONLY_MEDIA_PROBES: readonly string[] = [
  'ffprobe',
  'mediainfo',
  'identify',
  'exiftool',
  'file ',
  'stat ',
  'ls ',
  'ls\t',
  'rm ',
  'cat ',
  'head ',
  'tail ',
  'sed ',
  'rg ',
  'grep ',
  'wc ',
  'du ',
  'find ',
  'echo ',
  'printf ',
  'ldconfig',
  'command -v',
  'which ',
  'md5sum',
  'sha256sum',
]

const FFMPEG_READONLY_ANALYZE_FLAGS: readonly string[] = [
  '-f null',
  'silencedetect',
  'volumedetect',
  'ebur128',
  'astats',
  'showinfo',
  'ssim',
  'psnr',
]

const MEDIA_RENDER_PRODUCER_CUES: readonly string[] = [
  'ffmpeg',
  'melt ',
  'manim',
  'moviepy',
  'videowriter',
  'write_videofile',
  'imageio',
  'mimsave',
  'imwrite',
  'savefig',
  'matplotlib',
  'pyplot',
  'pillow',
  'from pil',
  'import pil',
  'image.new',
  '.save(',
  'svgwrite',
  'cairosvg',
  'rsvg-convert',
  'inkscape',
  'magick ',
  'convert ',
  'graphviz',
  'mmdc ',
  'blender',
  'write_text',
  'write_bytes',
  'fs.writefile',
  'writefilesync',
  'open(',
  ' > ',
  '>>',
  'tee ',
  '<<',
  '<svg',
]

function isMediaDelim(ch: string): boolean {
  return (
    ch === ' ' ||
    ch === '\t' ||
    ch === '\n' ||
    ch === '\r' ||
    ch === '"' ||
    ch === "'" ||
    ch === '`' ||
    ch === '(' ||
    ch === ')' ||
    ch === '[' ||
    ch === ']' ||
    ch === '{' ||
    ch === '}' ||
    ch === ',' ||
    ch === ';' ||
    ch === '=' ||
    ch === '<' ||
    ch === '>' ||
    ch === '|'
  )
}

/**
 * Normalizes a rendered media file path into a Zenko-servable path:
 * - Strips outer quotes/punctuation
 * - Maps `/.../zenko_hub/<rel>`, `~/zenko_hub/<rel>`, `$HOME/zenko_hub/<rel>` -> `hub:<rel>`
 */
export function normalizeRenderedMediaPath(raw: string): string {
  let s = raw.trim()
  while (
    s.length > 0 &&
    (s[0] === '"' || s[0] === "'" || s[0] === '`' || s[0] === '(' || s[0] === '[')
  ) {
    s = s.slice(1)
  }
  while (
    s.length > 0 &&
    (s[s.length - 1] === '"' ||
      s[s.length - 1] === "'" ||
      s[s.length - 1] === '`' ||
      s[s.length - 1] === ')' ||
      s[s.length - 1] === ']' ||
      s[s.length - 1] === ',' ||
      s[s.length - 1] === ';' ||
      s[s.length - 1] === ':')
  ) {
    s = s.slice(0, -1)
  }
  if (!s) return ''
  if (s.startsWith('hub:')) return s
  const hubMarker = 'zenko_hub/'
  const hubIdx = s.indexOf(hubMarker)
  if (hubIdx >= 0) {
    const rel = s.slice(hubIdx + hubMarker.length).replace(/^\/+/, '')
    if (rel) return `hub:${rel}`
  }
  return s
}

function isPlausibleMediaToken(token: string): boolean {
  if (!token || token.length > 260) return false
  if (
    token.startsWith('http://') ||
    token.startsWith('https://') ||
    token.startsWith('data:') ||
    token.startsWith('--') ||
    token.startsWith('*.')
  ) {
    return false
  }
  const ext = extFromPath(token)
  if (!mediaKindFromExt(ext)) return false
  // Ignore bare extension fragments like ".png" or "foo.svg" only if base name is empty
  const base = baseNameFromPath(token)
  const dotIdx = base.lastIndexOf('.')
  if (dotIdx <= 0) return false
  return true
}

function scanMediaTokensFromText(text: string): string[] {
  const found: string[] = []
  let start = -1
  for (let i = 0; i <= text.length; i++) {
    const endOfStr = i === text.length
    const delim = endOfStr || isMediaDelim(text[i])
    if (delim) {
      if (start >= 0) {
        const raw = text.slice(start, i)
        const norm = normalizeRenderedMediaPath(raw)
        if (isPlausibleMediaToken(norm)) {
          found.push(norm)
        }
        start = -1
      }
    } else if (start < 0) {
      start = i
    }
  }

  // Reconstruct Python Path.home() / 'zenko_hub' / 'media' / 'file.svg' chains deterministically
  const low = text.toLowerCase()
  let searchPos = 0
  while (searchPos < low.length) {
    const idx = low.indexOf('zenko_hub', searchPos)
    if (idx < 0) break
    const snippet = text.slice(idx, Math.min(text.length, idx + 220))
    const segments: string[] = []
    let qStart = -1
    let qChar = ''
    for (let j = 0; j < snippet.length; j++) {
      const ch = snippet[j]
      if (ch === '\n' || ch === '\r' || ch === ';') break
      if (qStart < 0) {
        if (ch === "'" || ch === '"') {
          qStart = j + 1
          qChar = ch
        }
      } else if (ch === qChar) {
        const seg = snippet.slice(qStart, j).trim()
        qStart = -1
        if (seg && seg !== 'zenko_hub') {
          segments.push(seg.replace(/^\/+|\/+$/g, ''))
          if (mediaKindFromExt(extFromPath(seg))) {
            const joined = `hub:${segments.join('/')}`
            if (isPlausibleMediaToken(joined)) {
              found.push(joined)
            }
            break
          }
        }
      }
    }
    searchPos = idx + 9
  }

  return found
}

/**
 * Splits a shell command line into top-level segments separated by `&&`, `||`, or `;` while
 * preserving quoted strings and heredoc scripts intact (zero regex).
 */
function splitShellTopSegments(command: string): string[] {
  const hasHeredoc = command.includes('<<')
  if (hasHeredoc) return [command.trim()]
  const segments: string[] = []
  let quote = ''
  let start = 0
  for (let i = 0; i < command.length; i++) {
    const ch = command[i]
    if (quote) {
      if (ch === '\\' && quote === '"' && i + 1 < command.length) {
        i++
        continue
      }
      if (ch === quote) quote = ''
      continue
    }
    if (ch === "'" || ch === '"') {
      quote = ch
      continue
    }
    const two = command.slice(i, i + 2)
    if (ch === ';' || ch === '\n' || two === '&&' || two === '||') {
      const seg = command.slice(start, i).trim()
      if (seg) segments.push(seg)
      if (two === '&&' || two === '||') i++
      start = i + 1
    }
  }
  const tail = command.slice(start).trim()
  if (tail) segments.push(tail)
  return segments
}

function isReadOnlyOrVerifyShellSegment(segment: string): boolean {
  const low = segment.trim().toLowerCase()
  if (!low) return true
  if (READ_ONLY_MEDIA_PROBES.some((prefix) => low.startsWith(prefix))) {
    return true
  }
  // Reject read-only `ffmpeg -i file.mp4 -f null -` or audio/video inspection passes.
  if (
    (low.startsWith('ffmpeg ') || low.startsWith('ffmpeg\t')) &&
    FFMPEG_READONLY_ANALYZE_FLAGS.some((flag) => low.includes(flag))
  ) {
    return true
  }
  return false
}

function isMediaProducingCommand(command: string): boolean {
  const trimmed = command.trim()
  if (!trimmed) return false
  const segments = splitShellTopSegments(trimmed)
  for (const seg of segments) {
    if (isReadOnlyOrVerifyShellSegment(seg)) continue
    const low = seg.toLowerCase()
    if (MEDIA_RENDER_PRODUCER_CUES.some((cue) => low.includes(cue))) {
      return true
    }
  }
  return false
}

/**
 * Canonicalizes equivalent paths (`hub:media/x.mp4`, `/home/user/zenko_hub/media/x.mp4`,
 * `$HOME/zenko_hub/media/x.mp4`, `~/zenko_hub/zstudio/x.mp4`) into one stable dedup key.
 */
export function canonicalMediaPathKey(rawPath: string): string {
  let clean = rawPath.trim().replace(/\\/g, '/')
  while (clean.startsWith('./')) clean = clean.slice(2)
  const low = clean.toLowerCase()
  const hubMarker = 'zenko_hub/'
  const hubIdx = low.indexOf(hubMarker)
  if (hubIdx >= 0) {
    return `hub:${low.slice(hubIdx + hubMarker.length).replace(/^\/+/, '')}`
  }
  if (low.startsWith('hub:')) {
    return `hub:${low.slice(4).replace(/^\/+/, '')}`
  }
  return low
}

/**
 * Extracts canonical media keys + basenames explicitly referenced in an assistant's final answer.
 */
export function extractReferencedMediaKeysFromText(text: string): Set<string> {
  const keys = new Set<string>()
  if (!text || !text.trim()) return keys
  for (const tok of scanMediaTokensFromText(text)) {
    const canon = canonicalMediaPathKey(tok)
    if (canon) {
      keys.add(canon)
      const base = baseNameFromPath(canon).toLowerCase()
      if (base) keys.add(base)
    }
  }
  return keys
}

/**
 * Collects media paths consumed as inputs by a media-producing tool step so earlier scratch or
 * intermediate files (e.g. a voice-source clip or raw NLE clip merged into a final video) can
 * be pruned from the final chat output gallery.
 */
export function extractConsumedInputMediaKeys(
  rawToolName: string,
  args: Record<string, unknown>,
  ownOutputPath: string,
): Set<string> {
  const consumed = new Set<string>()
  const ownCanon = canonicalMediaPathKey(ownOutputPath)
  const ownBase = baseNameFromPath(ownCanon).toLowerCase()
  const addInput = (raw: unknown) => {
    if (typeof raw !== 'string' || !raw.trim()) return
    const canon = canonicalMediaPathKey(raw)
    const base = baseNameFromPath(canon).toLowerCase()
    if (!canon || canon === ownCanon || (ownBase && base === ownBase)) return
    consumed.add(canon)
    if (base) consumed.add(base)
  }

  const lower = rawToolName.trim().toLowerCase()
  if (lower === 'zstudio') {
    addInput(args.path)
    addInput(args.bgm_path)
    addInput(args.screenshot_path)
    if (Array.isArray(args.clips)) {
      for (const clip of args.clips) {
        if (clip && typeof clip === 'object') {
          addInput((clip as Record<string, unknown>).path)
        }
      }
    }
    if (Array.isArray(args.overlays)) {
      for (const ov of args.overlays) {
        if (ov && typeof ov === 'object') {
          addInput((ov as Record<string, unknown>).path)
        }
      }
    }
    if (Array.isArray(args.ops)) {
      for (const op of args.ops) {
        if (op && typeof op === 'object') {
          addInput((op as Record<string, unknown>).path)
        }
      }
    }
    return consumed
  }

  if (SHELL_RENDER_TOOLS.has(lower)) {
    const cmd = pickFirstString(args, ['command', 'cmd', 'script', 'code']) ?? ''
    if (cmd) {
      for (const tok of scanMediaTokensFromText(cmd)) {
        addInput(tok)
      }
    }
  }
  return consumed
}

/**
 * Deterministically extracts a rendered image/SVG/video output path from a `shell_exec` or
 * `script_block` invocation (e.g. Python PIL/matplotlib/SVG script, FFmpeg, ImageMagick, Graphviz).
 * Returns `null` for read-only probe commands or non-media scripts.
 */
export function extractMediaFilePathFromCommand(
  command: string,
  stdout?: string,
): string | null {
  if (!isMediaProducingCommand(command)) return null

  // Prefer explicit media paths emitted in stdout when completed (exact resolved path),
  // falling back to paths parsed from the command/script while still running.
  if (stdout && stdout.trim().length > 0) {
    const outPaths = scanMediaTokensFromText(stdout)
    for (let i = outPaths.length - 1; i >= 0; i--) {
      if (outPaths[i].includes('/') || outPaths[i].startsWith('hub:')) {
        return outPaths[i]
      }
    }
    if (outPaths.length > 0) return outPaths[outPaths.length - 1]
  }

  const cmdPaths = scanMediaTokensFromText(command)
  for (let i = cmdPaths.length - 1; i >= 0; i--) {
    if (cmdPaths[i].includes('/') || cmdPaths[i].startsWith('hub:')) {
      return cmdPaths[i]
    }
  }
  return cmdPaths.length > 0 ? cmdPaths[cmdPaths.length - 1] : null
}

/**
 * Classifies a tool invocation (`zstudio`, `write_file`, `shell_exec`, `script_block`,
 * `mcp__*`, or third-party image/video tool) into a declarative `MediaGenerationDescriptor`,
 * or returns `null` for non-media tools.
 */
export function classifyMediaGenerationTool(
  rawToolName: string,
  args: Record<string, unknown>,
  rawOut?: Record<string, unknown>,
  rawContent?: string,
): MediaGenerationDescriptor | null {
  const lower = rawToolName.trim().toLowerCase()
  if (!lower) return null

  // 1. Native Zenko ZStudio tool (and ZData `visualize` -> ZStudio media renders)
  if (lower === 'zstudio' || lower === 'zdata') {
    const rawAction = pickFirstString(args, ['action']) ?? ''
    const action = normalizeZCraftAction(rawAction)
    let kind: MediaGenKind | undefined =
      lower === 'zdata'
        ? action === 'visualize'
          ? 'image'
          : undefined
        : ZSTUDIO_ACTION_MEDIA_KIND[action]
    if (!kind) return null

    const fmtHint = (
      pickFirstString(args, ['format']) ??
      (rawOut ? pickFirstString(rawOut, ['format']) : undefined) ??
      extFromPath(
        pickFirstString(args, ['output']) ??
          (rawOut ? pickFirstString(rawOut, ['output', 'vault_path']) : undefined) ??
          '',
      )
    )
      ?.trim()
      .toLowerCase()

    if (fmtHint === 'pdf') return null
    if (fmtHint) {
      if (VIDEO_FORMAT_EXTS.has(fmtHint)) kind = 'video'
      else if (SVG_FORMAT_EXTS.has(fmtHint)) kind = 'svg'
      else if (IMAGE_FORMAT_EXTS.has(fmtHint) && kind === 'svg') kind = 'image'
    } else if (action === 'render_html') {
      const html = typeof args.html === 'string' ? args.html.toLowerCase() : ''
      if (html.includes('data-scene') || html.includes('data-duration=') || args.duration_sec) {
        kind = 'video'
      }
    }

    const { aspectRatio, resolution } = parseAspectAndResolution(args, kind)
    const fps = pickNumber(args, 'fps') ?? (rawOut ? pickNumber(rawOut, 'fps') : undefined)
    const prompt = extractPromptSummary(args, action)
    const outPath =
      (rawOut ? pickFirstString(rawOut, ['output', 'vault_path']) : undefined) ??
      pickFirstString(args, ['output'])
    return {
      kind,
      action,
      prompt,
      resolution:
        kind === 'video' && fps && !resolution.includes('FPS')
          ? `${resolution} · ${Math.round(fps)} FPS`
          : resolution,
      aspectRatio,
      fps,
      formatHint: fmtHint,
      outputPath: outPath ? normalizeRenderedMediaPath(outPath) : undefined,
    }
  }

  // 2. Direct file write / edit creating an SVG, image, or video artifact (e.g. write_file("hub:media/cat.svg"))
  if (FILE_WRITE_MEDIA_TOOLS.has(lower)) {
    const rawPath =
      pickFirstString(args, ['path', 'file_path', 'output']) ??
      (rawOut ? pickFirstString(rawOut, ['path', 'output', 'vault_path']) : undefined)
    if (!rawPath) return null
    const normPath = normalizeRenderedMediaPath(rawPath)
    const ext = extFromPath(normPath)
    const kind = mediaKindFromExt(ext)
    if (!kind) return null
    const { aspectRatio, resolution } = parseAspectAndResolution(args, kind)
    return {
      kind,
      action: lower,
      prompt: baseNameFromPath(normPath),
      resolution,
      aspectRatio,
      formatHint: ext,
      outputPath: normPath,
    }
  }

  // 3. Python / FFmpeg / ImageMagick / Node shell or script renders producing SVG, image, or video files
  if (SHELL_RENDER_TOOLS.has(lower)) {
    const cmd = pickFirstString(args, ['command', 'cmd', 'script', 'code']) ?? ''
    if (!cmd) return null
    const stdoutText =
      (rawOut ? pickFirstString(rawOut, ['stdout', 'output', 'result']) : undefined) ?? rawContent
    const mediaPath = extractMediaFilePathFromCommand(cmd, stdoutText)
    if (!mediaPath) return null
    const ext = extFromPath(mediaPath)
    const kind = mediaKindFromExt(ext)
    if (!kind) return null
    const { aspectRatio, resolution } = parseAspectAndResolution(args, kind)
    return {
      kind,
      action: lower,
      prompt: baseNameFromPath(mediaPath),
      resolution,
      aspectRatio,
      formatHint: ext,
      outputPath: mediaPath,
    }
  }

  // 4. External / MCP / custom image, SVG, or video generation tools
  const normTool = lower.replace(/-/g, '_')
  let extKind: MediaGenKind | null = null
  if (EXTERNAL_VIDEO_TOOL_SEGMENTS.some((seg) => normTool.includes(seg))) {
    extKind = 'video'
  } else if (EXTERNAL_SVG_TOOL_SEGMENTS.some((seg) => normTool.includes(seg))) {
    extKind = 'svg'
  } else if (EXTERNAL_IMAGE_TOOL_SEGMENTS.some((seg) => normTool.includes(seg))) {
    extKind = 'image'
  }
  if (!extKind) return null

  const { aspectRatio, resolution } = parseAspectAndResolution(args, extKind)
  return {
    kind: extKind,
    action: normTool,
    prompt: extractPromptSummary(args, normTool),
    resolution,
    aspectRatio,
    fps: pickNumber(args, 'fps'),
  }
}

/**
 * Resolves independent Image/SVG vs Video animation toggle from `chatSlot` with backward-compatible
 * fallback to legacy `chatcn_media_gen_enabled`.
 */
export function resolveMediaGenEnabled(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  kind: MediaGenKind,
): boolean {
  if (!chatSlot) return true
  if (kind === 'video') {
    if (typeof chatSlot.chatcn_video_gen_enabled === 'boolean') {
      return chatSlot.chatcn_video_gen_enabled
    }
    return chatSlot.chatcn_media_gen_enabled !== false
  }
  if (typeof chatSlot.chatcn_image_gen_enabled === 'boolean') {
    return chatSlot.chatcn_image_gen_enabled
  }
  return chatSlot.chatcn_media_gen_enabled !== false
}

/**
 * Resolves independent frame chrome (`border`, `radius`, `bg`, `opacity`) for Image/SVG vs Video
 * cards, falling back to legacy `chatcn_media_generation` only if the dedicated key has no override.
 */
export function resolveMediaGenChrome(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  kind: MediaGenKind,
): string {
  if (!chatSlot) return ''
  const dedicatedKey = kind === 'video' ? 'chatcn_video_generation' : 'chatcn_image_generation'
  if (hasCustomChrome(getComponentChrome(chatSlot, dedicatedKey))) {
    return resolveComponentChrome(chatSlot, dedicatedKey)
  }
  return resolveComponentChrome(chatSlot, 'chatcn_media_generation')
}

export function resolveMediaGenOptions(
  chatSlot: ComponentSlots['chat_page'] | undefined,
  kind: MediaGenKind,
): {
  enabled: boolean
  imageVariant: ImageGenAnimationVariant
  videoVariant: VideoGenAnimationVariant
  videoPlayerStyle: VideoPlayerStyle
  size: MediaGenSizePreset
  badgeVisibility: MediaBadgeVisibility
  interactive: boolean
  showPrompt: boolean
  chromeClass: string
} {
  const isVideo = kind === 'video'
  const size =
    ((isVideo ? chatSlot?.chatcn_video_gen_size : chatSlot?.chatcn_image_gen_size) as
      | MediaGenSizePreset
      | undefined) ??
    (chatSlot?.chatcn_media_gen_size as MediaGenSizePreset | undefined) ??
    'balanced'
  const badgeVisibility =
    ((isVideo
      ? chatSlot?.chatcn_video_gen_badge_visibility
      : chatSlot?.chatcn_image_gen_badge_visibility) as MediaBadgeVisibility | undefined) ??
    'hover_only'
  const interactive = isVideo
    ? (chatSlot?.chatcn_video_gen_interactive ?? chatSlot?.chatcn_media_gen_interactive) !== false
    : (chatSlot?.chatcn_image_gen_interactive ?? chatSlot?.chatcn_media_gen_interactive) !== false
  const showPrompt = isVideo
    ? (chatSlot?.chatcn_video_gen_show_prompt ?? chatSlot?.chatcn_media_gen_show_prompt) !== false
    : (chatSlot?.chatcn_image_gen_show_prompt ?? chatSlot?.chatcn_media_gen_show_prompt) !== false
  return {
    enabled: resolveMediaGenEnabled(chatSlot, kind),
    imageVariant:
      (chatSlot?.chatcn_image_gen_variant as ImageGenAnimationVariant) || 'beui_dither',
    videoVariant:
      (chatSlot?.chatcn_video_gen_variant as VideoGenAnimationVariant) || 'beui_cinema_dither',
    videoPlayerStyle:
      (chatSlot?.chatcn_video_player_style as VideoPlayerStyle) || 'floating_pill',
    size,
    badgeVisibility,
    interactive,
    showPrompt,
    chromeClass: resolveMediaGenChrome(chatSlot, kind),
  }
}

/**
 * Classifies an active chat model ID as an image-generation or video-generation model
 * so direct multimodal generation turns show the progressive animation while streaming.
 */
export function classifyMediaGenerationModel(modelId?: string | null): MediaGenKind | null {
  if (!modelId) return null
  const low = modelId.trim().toLowerCase()
  if (!low) return null
  if (VIDEO_MODEL_TOKENS.some((tok) => low.includes(tok))) return 'video'
  if (IMAGE_MODEL_TOKENS.some((tok) => low.includes(tok))) return 'image'
  return null
}

export function mediaKindFromExt(ext: string): MediaGenKind | null {
  const low = ext.trim().toLowerCase()
  if (MEDIA_GEN_VIDEO_PREVIEW_EXTS.has(low) || low === 'gif' || low === 'apng') return 'video'
  if (low === 'svg') return 'svg'
  if (MEDIA_GEN_IMAGE_PREVIEW_EXTS.has(low)) return 'image'
  return null
}
