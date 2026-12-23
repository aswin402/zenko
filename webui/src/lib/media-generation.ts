/**
 * Declarative classification & metadata descriptors for live image, SVG, and video
 * generation surfaces across ZStudio, third-party/MCP media tools, and multimodal models.
 * Zero ad-hoc regexes; single source of truth shared by Chat, Tool Traces, Markdown, and Studio.
 */

import { extFromPath, normalizeZCraftAction } from '@/lib/zcraft-links'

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
export type MediaGenKind = 'image' | 'svg' | 'video'

export interface MediaGenerationDescriptor {
  kind: MediaGenKind
  action: string
  prompt?: string
  resolution: string
  aspectRatio: string
  fps?: number
  formatHint?: string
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
  render_template: 'image',
  render_storyboard: 'image',
  snapshot_frames: 'image',
  compare_renders: 'image',
  render_html: 'image',
  create_svg: 'svg',
  create_diagram: 'svg',
  create_animation: 'video',
  create_video: 'video',
  deck_to_video: 'video',
  render_recipe: 'video',
  website_to_video: 'video',
}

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

/**
 * Classifies a tool invocation (`zstudio`, `mcp__*`, or third-party image/video tool)
 * into a declarative `MediaGenerationDescriptor`, or returns `null` for non-media tools.
 */
export function classifyMediaGenerationTool(
  rawToolName: string,
  args: Record<string, unknown>,
  rawOut?: Record<string, unknown>,
): MediaGenerationDescriptor | null {
  const lower = rawToolName.trim().toLowerCase()
  if (!lower) return null

  // 1. Native Zenko ZStudio tool
  if (lower === 'zstudio') {
    const rawAction = pickFirstString(args, ['action']) ?? ''
    const action = normalizeZCraftAction(rawAction)
    let kind: MediaGenKind | undefined = ZSTUDIO_ACTION_MEDIA_KIND[action]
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
    }
  }

  // 2. External / MCP / custom image, SVG, or video generation tools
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
