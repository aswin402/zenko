import { Suspense, lazy, memo, type CSSProperties } from 'react'
import type { ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'
import type { ReactBitsSkinId } from '@/components/chat/skins/ReactBitsSkinsCanvas'
import type { BreezeSkinId } from '@/components/chat/skins/BreezeSkinsLayer'

const ReactBitsSkinsCanvas = lazy(() =>
  import('@/components/chat/skins/ReactBitsSkinsCanvas').then((m) => ({
    default: m.ReactBitsSkinsCanvas,
  })),
)
const BreezeSkinsLayer = lazy(() =>
  import('@/components/chat/skins/BreezeSkinsLayer').then((m) => ({
    default: m.BreezeSkinsLayer,
  })),
)

export type ChatBackgroundSkinId = NonNullable<ComponentSlots['chat_page']['background_skin']>

const SPEED_DURATION_SECS: Readonly<Record<string, number>> = {
  calm: 28,
  slow: 18,
  normal: 11,
  paused: 0,
}

const REACTBITS_SKINS = new Set<string>([
  'rb_gradient_ascii',
  'rb_topography',
  'rb_light_tunnel',
  'rb_scanner',
  'rb_antigravity',
  'rb_pixel_blast',
  'rb_color_bends',
  'rb_particles',
  'rb_pixel_snow',
  'rb_lightning',
  'rb_galaxy',
  'rb_dither',
  'rb_letter_glitch',
])

const BREEZE_SKINS = new Set<string>([
  'breeze_waves',
  'breeze_lagoon',
  'breeze_smoke',
  'breeze_silk',
  'breeze_sky',
  'breeze_afterglow',
])

/** Maps any pre-v0.1.188 persisted skin key smoothly to the closest new Breeze / React Bits skin. */
const LEGACY_SKIN_MIGRATION: Readonly<Record<string, ChatBackgroundSkinId>> = {
  odysseus_nebula: 'breeze_afterglow',
  aurora_silk: 'breeze_silk',
  starlight_drift: 'rb_galaxy',
  mesh_breathe: 'breeze_lagoon',
  topo_contours: 'rb_topography',
  ember_bokeh: 'rb_particles',
  mono_grain: 'rb_dither',
  horizon_wave: 'breeze_waves',
}

export function normalizeChatBackgroundSkin(raw?: string | null): ChatBackgroundSkinId {
  if (!raw || raw === 'none') return 'none'
  if (raw === 'custom_image' || REACTBITS_SKINS.has(raw) || BREEZE_SKINS.has(raw)) {
    return raw as ChatBackgroundSkinId
  }
  return LEGACY_SKIN_MIGRATION[raw] || 'none'
}

/**
 * Full Chat Page background skins layer featuring 13 React Bits generative Canvas2D skins,
 * 6 Breeze atmospheric skins, and local Custom Image wallpaper mode. Strictly inherits
 * Zenko's global 60/30/10 CSS tokens and respects `prefers-reduced-motion`.
 */
export const ChatBackgroundSkin = memo(function ChatBackgroundSkin({
  chatSlot,
  className,
}: {
  chatSlot?: ComponentSlots['chat_page']
  className?: string
}) {
  const skin = normalizeChatBackgroundSkin(chatSlot?.background_skin)
  if (skin === 'none') return null

  const rawOpacity = Number(chatSlot?.background_opacity ?? 55)
  const opacity = Math.max(0.05, Math.min(1, rawOpacity / 100))
  const blurPx = Math.max(0, Math.min(28, Number(chatSlot?.background_blur_px ?? 0)))
  const scrimPct = Math.max(0, Math.min(85, Number(chatSlot?.background_scrim ?? 45)))
  const speedKey = chatSlot?.background_motion_speed || 'slow'
  const durSecs = SPEED_DURATION_SECS[speedKey] ?? 18
  const paused = durSecs === 0
  const imageUrl = (chatSlot?.background_image_url || '').trim()

  const animVarStyle = {
    '--zenko-skin-dur': `${durSecs || 18}s`,
    '--zenko-skin-opacity': String(opacity),
  } as CSSProperties

  return (
    <div
      aria-hidden="true"
      data-slot="chat-background-skin"
      data-skin={skin}
      data-skin-speed={speedKey}
      data-skin-paused={paused ? 'true' : undefined}
      style={animVarStyle}
      className={cn(
        'zenko-bg-skin pointer-events-none absolute inset-0 z-0 overflow-hidden select-none',
        className,
      )}
    >
      {skin === 'custom_image' ? (
        imageUrl ? (
          <img
            src={imageUrl}
            alt=""
            data-slot="chat-background-image"
            className="h-full w-full object-cover transition-[opacity,filter] duration-300"
            style={{
              opacity,
              filter: blurPx > 0 ? `blur(${blurPx}px)` : undefined,
              transform: blurPx > 0 ? 'scale(1.06)' : undefined,
            }}
          />
        ) : (
          <div
            data-slot="chat-background-image-empty"
            className="h-full w-full"
            style={{
              opacity: opacity * 0.45,
              background:
                'radial-gradient(65% 55% at 50% 42%, color-mix(in srgb, var(--accent) 16%, transparent), transparent 72%)',
            }}
          />
        )
      ) : REACTBITS_SKINS.has(skin) ? (
        <Suspense fallback={null}>
          <ReactBitsSkinsCanvas
            skin={skin as ReactBitsSkinId}
            speedKey={speedKey}
            opacity={opacity}
          />
        </Suspense>
      ) : BREEZE_SKINS.has(skin) ? (
        <Suspense fallback={null}>
          <BreezeSkinsLayer
            skin={skin as BreezeSkinId}
            opacity={opacity}
            paused={paused}
          />
        </Suspense>
      ) : null}

      {/* Theme-matched readability scrim keeping transcript contrast crisp */}
      {scrimPct > 0 ? (
        <div
          data-slot="chat-background-scrim"
          className="absolute inset-0"
          style={{
            background: `linear-gradient(180deg, color-mix(in srgb, var(--bg) ${Math.round(
              scrimPct * 0.78,
            )}%, transparent) 0%, color-mix(in srgb, var(--bg) ${scrimPct}%, transparent) 46%, color-mix(in srgb, var(--bg) ${Math.min(
              92,
              Math.round(scrimPct * 1.15),
            )}%, transparent) 100%)`,
          }}
        />
      ) : null}
    </div>
  )
})
