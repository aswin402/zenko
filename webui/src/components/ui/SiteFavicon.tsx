'use client'

import { useState } from 'react'
import {
  extractFaviconHost,
  getFallbackFaviconUrl,
  getFaviconUrl,
} from '@/components/beui-kit/lib/favicon'
import { cn } from '@/lib/utils'

export interface SiteFaviconProps {
  url?: string
  domain?: string
  favicon?: string
  size?: number
  className?: string
}

/**
 * Shared website favicon renderer with automatic 3-stage resolution:
 * 1. Explicit `favicon` or Google S2 sharp 32px site favicon
 * 2. DuckDuckGo ip3 favicon mirror on primary error
 * 3. Calm single-letter monogram fallback if offline/unreachable
 */
export function SiteFavicon({
  url,
  domain,
  favicon,
  size = 16,
  className,
}: SiteFaviconProps) {
  const [stage, setStage] = useState<0 | 1 | 2>(0)
  const host = extractFaviconHost(url || domain) || (domain || '').replace(/^www\./i, '')
  const primarySrc = favicon || getFaviconUrl(url || domain)
  const fallbackSrc = getFallbackFaviconUrl(url || domain)
  const activeSrc = stage === 0 ? primarySrc : stage === 1 ? fallbackSrc : null
  const letter = (host.replace(/^[^a-z0-9]+/i, '').charAt(0) || '?').toUpperCase()

  return (
    <span
      data-slot="site-favicon"
      data-favicon-host={host || undefined}
      aria-hidden="true"
      className={cn(
        'relative inline-grid shrink-0 place-items-center overflow-hidden rounded-full border-0 ring-0 font-mono text-[9.5px] font-semibold text-[var(--fg)]/80 select-none',
        activeSrc ? 'bg-transparent' : 'bg-[var(--card)]',
        className,
      )}
      style={{ width: size, height: size }}
    >
      {activeSrc ? (
        <img
          src={activeSrc}
          alt=""
          width={size}
          height={size}
          loading="lazy"
          referrerPolicy="no-referrer"
          onError={() => setStage((s) => (s === 0 ? 1 : 2))}
          className="size-full rounded-full object-cover"
        />
      ) : (
        letter
      )}
    </span>
  )
}
