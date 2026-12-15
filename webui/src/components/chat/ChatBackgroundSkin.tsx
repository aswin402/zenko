import { memo, type CSSProperties } from 'react'
import type { ComponentSlots } from '@/lib/types'
import { cn } from '@/lib/utils'

export type ChatBackgroundSkinId = NonNullable<ComponentSlots['chat_page']['background_skin']>

const SPEED_DURATION_SECS: Readonly<Record<string, number>> = {
  calm: 28,
  slow: 18,
  normal: 11,
  paused: 0,
}

const STAR_SEEDS: ReadonlyArray<{ x: number; y: number; r: number; o: number; d: number }> = [
  { x: 8, y: 14, r: 1.1, o: 0.55, d: 0 },
  { x: 18, y: 62, r: 0.9, o: 0.4, d: 2 },
  { x: 26, y: 28, r: 1.3, o: 0.65, d: 4 },
  { x: 34, y: 78, r: 1.0, o: 0.45, d: 1 },
  { x: 42, y: 19, r: 0.85, o: 0.35, d: 3 },
  { x: 51, y: 52, r: 1.4, o: 0.7, d: 5 },
  { x: 59, y: 84, r: 0.9, o: 0.4, d: 2 },
  { x: 67, y: 31, r: 1.2, o: 0.58, d: 6 },
  { x: 74, y: 66, r: 1.0, o: 0.48, d: 1 },
  { x: 82, y: 22, r: 1.35, o: 0.62, d: 4 },
  { x: 91, y: 48, r: 0.9, o: 0.42, d: 3 },
  { x: 14, y: 88, r: 1.1, o: 0.5, d: 5 },
  { x: 47, y: 92, r: 1.0, o: 0.4, d: 0 },
  { x: 79, y: 89, r: 1.25, o: 0.55, d: 2 },
  { x: 63, y: 12, r: 0.95, o: 0.45, d: 4 },
  { x: 29, y: 46, r: 0.85, o: 0.38, d: 6 },
]

const BOKEH_MOTES: ReadonlyArray<{ left: string; top: string; size: number; delay: string; accent: boolean }> = [
  { left: '12%', top: '18%', size: 180, delay: '0s', accent: true },
  { left: '76%', top: '14%', size: 220, delay: '-5s', accent: false },
  { left: '48%', top: '58%', size: 240, delay: '-9s', accent: true },
  { left: '18%', top: '72%', size: 170, delay: '-3s', accent: false },
  { left: '82%', top: '74%', size: 190, delay: '-7s', accent: true },
]

/**
 * Odysseus-inspired minimal aesthetic animated background skins + custom wallpaper image layer.
 * Strictly tinted with Zenko's global 60/30/10 CSS tokens (`--bg`, `--surface`, `--accent`, `--fg`),
 * GPU-light (pure CSS + crisp inline SVG), and respects `prefers-reduced-motion`.
 */
export const ChatBackgroundSkin = memo(function ChatBackgroundSkin({
  chatSlot,
  className,
}: {
  chatSlot?: ComponentSlots['chat_page']
  className?: string
}) {
  const skin: ChatBackgroundSkinId = chatSlot?.background_skin || 'none'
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
      ) : null}

      {skin === 'odysseus_nebula' ? (
        <div className="absolute inset-0" style={{ opacity }}>
          <div
            className={cn(
              'absolute -left-24 -top-24 h-[58%] w-[58%] rounded-full blur-[72px]',
              !paused && 'zenko-skin-float-a',
            )}
            style={{
              background:
                'radial-gradient(circle, color-mix(in srgb, var(--accent) 34%, transparent) 0%, transparent 68%)',
            }}
          />
          <div
            className={cn(
              'absolute -bottom-24 -right-24 h-[62%] w-[62%] rounded-full blur-[84px]',
              !paused && 'zenko-skin-float-b',
            )}
            style={{
              background:
                'radial-gradient(circle, color-mix(in srgb, var(--fg) 14%, var(--surface)) 0%, color-mix(in srgb, var(--accent) 16%, transparent) 44%, transparent 72%)',
            }}
          />
          <div className="zenko-skin-grain absolute inset-0 opacity-[0.06]" />
        </div>
      ) : null}

      {skin === 'aurora_silk' ? (
        <div className="absolute inset-0" style={{ opacity }}>
          <div
            className={cn(
              'absolute -inset-x-24 -top-1/3 h-[90%] rotate-[-11deg] blur-[60px]',
              !paused && 'zenko-skin-aurora',
            )}
            style={{
              background:
                'linear-gradient(105deg, transparent 14%, color-mix(in srgb, var(--accent) 26%, transparent) 38%, color-mix(in srgb, var(--fg) 12%, transparent) 56%, color-mix(in srgb, var(--accent) 18%, transparent) 74%, transparent 90%)',
            }}
          />
          <div
            className={cn(
              'absolute -inset-x-20 bottom-[-38%] h-[72%] rotate-[8deg] blur-[68px]',
              !paused && 'zenko-skin-aurora-rev',
            )}
            style={{
              background:
                'linear-gradient(85deg, transparent 20%, color-mix(in srgb, var(--accent) 18%, transparent) 52%, transparent 82%)',
            }}
          />
        </div>
      ) : null}

      {skin === 'starlight_drift' ? (
        <div className="absolute inset-0" style={{ opacity }}>
          <div
            className="absolute inset-0"
            style={{
              background:
                'radial-gradient(80% 60% at 50% 0%, color-mix(in srgb, var(--accent) 10%, transparent), transparent 68%)',
            }}
          />
          <svg
            className={cn('h-full w-full', !paused && 'zenko-skin-stars')}
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
          >
            {STAR_SEEDS.map((s, idx) => (
              <circle
                key={idx}
                cx={s.x}
                cy={s.y}
                r={s.r * 0.24}
                fill={idx % 4 === 0 ? 'var(--accent)' : 'var(--fg)'}
                fillOpacity={s.o}
                className={!paused ? 'zenko-skin-twinkle' : undefined}
                style={{ animationDelay: `${s.d * 0.7}s` }}
              />
            ))}
          </svg>
        </div>
      ) : null}

      {skin === 'mesh_breathe' ? (
        <div
          className={cn('absolute -inset-16 blur-[64px]', !paused && 'zenko-skin-mesh')}
          style={{
            opacity,
            background:
              'radial-gradient(42% 42% at 22% 24%, color-mix(in srgb, var(--accent) 30%, transparent), transparent 72%), radial-gradient(46% 46% at 80% 30%, color-mix(in srgb, var(--fg) 13%, transparent), transparent 74%), radial-gradient(48% 44% at 48% 82%, color-mix(in srgb, var(--accent) 20%, transparent), transparent 72%)',
          }}
        />
      ) : null}

      {skin === 'topo_contours' ? (
        <svg
          className={cn('h-full w-full', !paused && 'zenko-skin-topo')}
          viewBox="0 0 800 500"
          preserveAspectRatio="xMidYMid slice"
          style={{ opacity: opacity * 0.55 }}
        >
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <ellipse
              key={i}
              cx={400 + (i % 2 === 0 ? -35 : 40)}
              cy={255 + (i - 2.5) * 14}
              rx={110 + i * 74}
              ry={64 + i * 44}
              fill="none"
              stroke={i === 1 ? 'var(--accent)' : 'var(--border-strong)'}
              strokeOpacity={i === 1 ? 0.45 : 0.42 - i * 0.04}
              strokeWidth={i === 1 ? 1.1 : 0.85}
            />
          ))}
        </svg>
      ) : null}

      {skin === 'ember_bokeh' ? (
        <div className="absolute inset-0" style={{ opacity }}>
          {BOKEH_MOTES.map((m, idx) => (
            <div
              key={idx}
              className={cn(
                'absolute rounded-full blur-[54px]',
                !paused && 'zenko-skin-float-a',
              )}
              style={{
                left: m.left,
                top: m.top,
                width: m.size,
                height: m.size,
                animationDelay: m.delay,
                background: m.accent
                  ? 'radial-gradient(circle, color-mix(in srgb, var(--accent) 28%, transparent), transparent 70%)'
                  : 'radial-gradient(circle, color-mix(in srgb, var(--fg) 11%, transparent), transparent 70%)',
              }}
            />
          ))}
        </div>
      ) : null}

      {skin === 'mono_grain' ? (
        <div className="absolute inset-0" style={{ opacity }}>
          <div
            className="absolute inset-0"
            style={{
              background:
                'radial-gradient(75% 45% at 50% 0%, color-mix(in srgb, var(--fg) 8%, transparent), transparent 70%)',
            }}
          />
          <div className="zenko-skin-grain absolute inset-0 opacity-[0.11]" />
        </div>
      ) : null}

      {skin === 'horizon_wave' ? (
        <div className="absolute inset-0 overflow-hidden" style={{ opacity }}>
          <svg
            className={cn(
              'absolute bottom-0 left-[-15%] h-[42%] w-[130%]',
              !paused && 'zenko-skin-wave',
            )}
            viewBox="0 0 1200 240"
            preserveAspectRatio="none"
          >
            <path
              d="M0,150 C240,80 420,210 660,135 C880,68 1040,175 1200,120 L1200,240 L0,240 Z"
              fill="var(--accent)"
              fillOpacity="0.14"
            />
            <path
              d="M0,175 C260,120 480,220 740,155 C940,108 1080,190 1200,150 L1200,240 L0,240 Z"
              fill="var(--fg)"
              fillOpacity="0.06"
            />
          </svg>
        </div>
      ) : null}

      {/* Contrast Readability Scrim — guarantees crisp chat prose legibility over any skin or photo */}
      {scrimPct > 0 ? (
        <div
          data-slot="chat-background-scrim"
          className="absolute inset-0"
          style={{
            backgroundColor: `color-mix(in srgb, var(--bg) ${scrimPct}%, transparent)`,
          }}
        />
      ) : null}
    </div>
  )
})
