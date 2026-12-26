import type { ReactNode } from 'react'
import { cn } from '@/lib/utils'

/**
 * Crisp monochrome (`currentColor`) geometric SVG brand marks for every Zenko LLM
 * and voice provider. 100% offline/embedded, zero external CDN requests, adapts
 * automatically to every Zenko light/dark/custom 60/30/10 theme.
 */

type LogoRenderer = () => ReactNode

const PROVIDER_MARKS: Readonly<Record<string, LogoRenderer>> = {
  // OpenRouter: iconic branching router arrows
  openrouter: () => (
    <>
      <path
        d="M3 12h4.2c2.1 0 3.3-1.2 4.6-3.2C13 6.8 14.3 6 16.5 6H20"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M17.5 3.5L20.5 6l-3 2.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M3 12h4.2c2.1 0 3.3 1.2 4.6 3.2 1.2 2 2.5 2.8 4.7 2.8H20"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M17.5 15.5l3 2.5-3 2.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </>
  ),

  // OpenAI: iconic 6-petal interlocking hexagonal blossom
  openai: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round">
      <path d="M12 3.2a3.8 3.8 0 0 1 3.5 2.3l2.1 1.2a3.8 3.8 0 0 1 1.4 5.2l-.4.7a3.8 3.8 0 0 1-1.4 5.2l-2.1 1.2a3.8 3.8 0 0 1-5.2-1.4l-.4-.7" />
      <path d="M12 20.8a3.8 3.8 0 0 1-3.5-2.3l-2.1-1.2a3.8 3.8 0 0 1-1.4-5.2l.4-.7a3.8 3.8 0 0 1 1.4-5.2l2.1-1.2a3.8 3.8 0 0 1 5.2 1.4l.4.7" />
      <polygon points="12,8.4 15.1,10.2 15.1,13.8 12,15.6 8.9,13.8 8.9,10.2" />
      <path d="M12 8.4V4.1M15.1 10.2l3.7-2.1M15.1 13.8l3.7 2.1M12 15.6v4.3M8.9 13.8l-3.7 2.1M8.9 10.2L5.2 8.1" />
    </g>
  ),
  openai_codex: () => PROVIDER_MARKS.openai(),

  // Google Gemini: iconic 4-point concave sparkle star
  gemini: () => (
    <path
      d="M12 2.2c.9 5.3 4.5 8.9 9.8 9.8-5.3.9-8.9 4.5-9.8 9.8-.9-5.3-4.5-8.9-9.8-9.8 5.3-.9 8.9-4.5 9.8-9.8Z"
      fill="currentColor"
    />
  ),

  // Groq: bold geometric chip-ring G mark
  groq: () => (
    <g fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
      <path d="M18.6 8.2A7.8 7.8 0 1 0 19.8 12h-6.6" />
      <circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none" />
    </g>
  ),

  // Mistral AI: signature 5-row geometric pixel M
  mistral: () => (
    <g fill="currentColor">
      <rect x="3" y="4" width="3.2" height="3.2" rx="0.4" />
      <rect x="17.8" y="4" width="3.2" height="3.2" rx="0.4" />
      <rect x="3" y="7.5" width="6.7" height="3.2" rx="0.4" />
      <rect x="14.3" y="7.5" width="6.7" height="3.2" rx="0.4" />
      <rect x="3" y="11" width="18" height="3.2" rx="0.4" />
      <rect x="3" y="14.5" width="3.2" height="3.2" rx="0.4" />
      <rect x="10.4" y="14.5" width="3.2" height="3.2" rx="0.4" />
      <rect x="17.8" y="14.5" width="3.2" height="3.2" rx="0.4" />
      <rect x="2" y="18" width="5.2" height="2.6" rx="0.4" />
      <rect x="16.8" y="18" width="5.2" height="2.6" rx="0.4" />
    </g>
  ),

  // MiniMax: signature rhythmic sound-wave capsule bars
  minimax: () => (
    <g fill="currentColor">
      <rect x="3" y="9" width="2.8" height="6" rx="1.4" />
      <rect x="7.4" y="5" width="2.8" height="14" rx="1.4" />
      <rect x="11.8" y="7.5" width="2.8" height="9" rx="1.4" />
      <rect x="16.2" y="4" width="2.8" height="16" rx="1.4" />
      <rect x="20.6" y="9.5" width="2.2" height="5" rx="1.1" />
    </g>
  ),

  // OpenCode Zen: zen enso circle framing an open terminal/code square
  opencode_zen: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <path d="M19.8 8.3A8.6 8.6 0 1 0 20.6 12" />
      <rect x="8.3" y="8.3" width="7.4" height="7.4" rx="1.5" />
      <circle cx="19.8" cy="12" r="1.1" fill="currentColor" stroke="none" />
    </g>
  ),

  // DeepSeek: sleek minimalist whale silhouette
  deepseek: () => (
    <path
      d="M21 9.5c-1.8.4-3.3 1.4-4.2 2.8-1-2.6-3.7-4.5-7-4.5C5.9 7.8 3 10.6 3 14c0 2.9 2.3 5 6.4 5 4.4 0 7.4-2.2 8.7-5.5 1.1-.4 2.1-1.3 2.9-2.5-.6-.4-1.3-.8-1.9-1 .7-.3 1.3-.3 1.9-.5ZM8.2 13.8a1.1 1.1 0 1 1 0-2.2 1.1 1.1 0 0 1 0 2.2Z"
      fill="currentColor"
    />
  ),

  // xAI: sharp diagonal slash X mark
  xai: () => (
    <g fill="currentColor">
      <path d="M18.3 3.2h3.1L9.5 20.8H6.4L18.3 3.2Z" />
      <path d="M3.2 4.2h3.4l4.2 6.1-1.8 2.5L3.2 4.2Z" />
      <path d="M14.9 13.6l1.8-2.5 4.1 5.9v3.8l-5.9-7.2Z" />
    </g>
  ),

  // Ollama: signature minimalist llama silhouette
  ollama: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8.5 9V4.8c0-1 .8-1.8 1.8-1.8s1.7.8 1.7 1.8V8h0V4.8c0-1 .8-1.8 1.8-1.8s1.7.8 1.7 1.8V9" />
      <path d="M7 9.5c-1.1 1-1.8 2.5-1.8 4.2 0 3.7 3 6.8 6.8 6.8s6.8-3.1 6.8-6.8c0-1.7-.7-3.2-1.8-4.2" />
      <circle cx="9.8" cy="13.5" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="14.2" cy="13.5" r="0.9" fill="currentColor" stroke="none" />
      <path d="M10.7 16.3c.7.6 1.9.6 2.6 0" />
    </g>
  ),

  // llama.cpp: geometric GGUF tensor chip + double-plus (`++`) mark
  llama_cpp: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <rect x="3.5" y="4.5" width="17" height="15" rx="3" />
      <path d="M7.5 12h4M9.5 10v4" />
      <path d="M13.5 12h4M15.5 10v4" />
      <path d="M8 2.5v2M12 2.5v2M16 2.5v2M8 19.5v2M12 19.5v2M16 19.5v2" />
    </g>
  ),

  // Cloudflare: iconic layered geometric cloud mark
  cloudflare: () => (
    <path
      d="M17.8 17.5H6.4a3.6 3.6 0 0 1-.4-7.2 5.2 5.2 0 0 1 10-1.1 3.7 3.7 0 0 1 1.8 8.3Z"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  ),

  // NVIDIA: iconic spiral eye-loop vortex
  nvidia: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
      <path d="M2.8 12.2C5.2 7.8 9.2 5.8 13.5 6.4c3.9.5 6.7 3.2 7.7 5.6-1.7 3.4-5.1 5.8-9.2 5.6-3.7-.2-6.5-2.6-6.7-5.4-.2-2.4 1.6-4.4 4.2-4.4 2.2 0 3.8 1.5 3.8 3.4 0 1.6-1.3 2.7-2.8 2.5-1.1-.1-1.8-1-1.6-2" />
    </g>
  ),

  // Cohere: iconic asymmetric pill + dual pebble triad
  cohere: () => (
    <g fill="currentColor">
      <rect x="3.5" y="4.5" width="17" height="6.2" rx="3.1" />
      <rect x="3.5" y="12.8" width="9.8" height="6.4" rx="3.2" />
      <circle cx="17.3" cy="16" r="3.2" />
    </g>
  ),

  // SambaNova: interlocking dual S-wave ribbons
  sambanova: () => (
    <g fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round">
      <path d="M17.5 6.8c-1.2-1.8-3.6-2.5-6-2-2.6.5-4.3 2.3-4.3 4.4 0 2.5 2.4 3.4 5 4 2.6.6 4.8 1.5 4.8 3.9 0 2.3-2 4-4.8 4.2-2.5.2-4.7-.7-5.8-2.4" />
      <circle cx="17.8" cy="7.1" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="6.2" cy="18.7" r="1.4" fill="currentColor" stroke="none" />
    </g>
  ),

  // Cerebras: concentric wafer C-ring with core dot
  cerebras: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
      <path d="M18.2 6.5A8.2 8.2 0 1 0 18.2 17.5" />
      <path d="M15.4 9A4.4 4.4 0 1 0 15.4 15" />
      <circle cx="12.2" cy="12" r="1.5" fill="currentColor" stroke="none" />
    </g>
  ),

  // Scaleway: hexagonal isometric layered prism
  scaleway: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
      <polygon points="12,3 20,7.5 20,16.5 12,21 4,16.5 4,7.5" />
      <path d="M12 3v9m0 0l8 4.5M12 12L4 16.5" />
    </g>
  ),

  // Hugging Face: cheerful smiling face with open hug hands
  huggingface: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="11.2" r="7.5" />
      <circle cx="9.4" cy="9.8" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="14.6" cy="9.8" r="0.9" fill="currentColor" stroke="none" />
      <path d="M9.2 13.1c.8 1.3 2 2 2.8 2s2-.7 2.8-2" />
      <path d="M5.2 15.8c-.8.8-1 2.2-.2 3 .9.9 2.6.6 3.5-.3" />
      <path d="M18.8 15.8c.8.8 1 2.2.2 3-.9.9-2.6.6-3.5-.3" />
    </g>
  ),

  // Fireworks AI: crisp 8-point starburst spark
  fireworks: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.95" strokeLinecap="round">
      <path d="M12 2.8v5.4M12 15.8v5.4M2.8 12h5.4M15.8 12h5.4" />
      <path d="M5.5 5.5l3.6 3.6M14.9 14.9l3.6 3.6M18.5 5.5l-3.6 3.6M9.1 14.9l-3.6 3.6" />
      <circle cx="12" cy="12" r="1.6" fill="currentColor" stroke="none" />
    </g>
  ),

  // Together AI: connected 4-node constellation cluster
  together: () => (
    <g>
      <path
        d="M8.5 8.5l7 7M15.5 8.5l-7 7"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        opacity="0.55"
      />
      <circle cx="7.5" cy="7.5" r="2.7" fill="currentColor" />
      <circle cx="16.5" cy="7.5" r="2.7" fill="currentColor" />
      <circle cx="7.5" cy="16.5" r="2.7" fill="currentColor" />
      <circle cx="16.5" cy="16.5" r="2.7" fill="currentColor" />
    </g>
  ),

  // Z.ai (Zhipu GLM): bold architectural geometric Z ribbon
  zai: () => (
    <path
      d="M5 5.2h14v2.8L8.8 16H19v2.8H5V16L15.2 8H5V5.2Z"
      fill="currentColor"
    />
  ),

  // Anthropic (available if ever referenced)
  anthropic: () => (
    <g fill="currentColor">
      <path d="M13.8 4.5h2.8l4.7 15h-2.9l-4.6-15Z" />
      <path d="M7.6 4.5h2.9l4.7 15h-2.9l-1-3.4H6.8l-1 3.4H2.9l4.7-15Zm1.4 4.1-1.5 5h3l-1.5-5Z" />
    </g>
  ),

  // Voice & Local providers (reusable across TTS / STT)
  cartesia: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="2.2" fill="currentColor" stroke="none" />
      <path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7" />
      <path d="M5.6 5.6a9 9 0 0 0 0 12.8M18.4 5.6a9 9 0 0 1 0 12.8" />
    </g>
  ),

  elevenlabs: () => (
    <g fill="currentColor">
      <rect x="7" y="4.5" width="3.5" height="15" rx="1" />
      <rect x="13.5" y="4.5" width="3.5" height="15" rx="1" />
    </g>
  ),

  deepgram: () => (
    <g fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M6 5h5.5a6.5 6.5 0 0 1 0 13H6V5Z" />
      <path d="M10 9.5v4M13 8.2v6.6" />
    </g>
  ),

  sarvam: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
      <path d="M12 3.2c2.8 3.2 2.8 7 0 10.2-2.8-3.2-2.8-7 0-10.2Z" />
      <path d="M12 13.4c3.4-1.8 6.4-.8 7.8 2.2-3.4 1.6-6.2.6-7.8-2.2Z" />
      <path d="M12 13.4c-3.4-1.8-6.4-.8-7.8 2.2 3.4 1.6 6.2.6 7.8-2.2Z" />
      <circle cx="12" cy="18.2" r="1.4" fill="currentColor" stroke="none" />
    </g>
  ),

  native_rust: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <rect x="4" y="4" width="16" height="16" rx="4" />
      <path d="M8.5 12h1.5l1.3-3.5 1.8 7 1.4-3.5H16" />
    </g>
  ),

  edge_tts: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4.5 12a7.5 7.5 0 0 1 13.6-4.4" />
      <path d="M19.5 12a7.5 7.5 0 0 1-13.6 4.4" />
      <circle cx="12" cy="12" r="2.6" />
    </g>
  ),

  browser: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.8 12h16.4M12 3.5a13 13 0 0 1 0 17M12 3.5a13 13 0 0 0 0 17" />
    </g>
  ),

  local_server: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.85" strokeLinecap="round" strokeLinejoin="round">
      <rect x="4" y="4.5" width="16" height="6" rx="1.8" />
      <rect x="4" y="13.5" width="16" height="6" rx="1.8" />
      <circle cx="8" cy="7.5" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="8" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
    </g>
  ),

  // Custom / fallback OpenAI-compatible endpoint
  custom: () => (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 7h10M18 7h2M4 17h4M12 17h8" />
      <circle cx="16" cy="7" r="2" />
      <circle cx="10" cy="17" r="2" />
    </g>
  ),
}

export function ProviderLogo({
  id,
  size = 16,
  className,
}: {
  id: string
  size?: number
  className?: string
}) {
  const key = id.toLowerCase().trim()
  const renderMark = PROVIDER_MARKS[key] || PROVIDER_MARKS.custom
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      aria-hidden="true"
      className={cn('shrink-0', className)}
    >
      {renderMark()}
    </svg>
  )
}
