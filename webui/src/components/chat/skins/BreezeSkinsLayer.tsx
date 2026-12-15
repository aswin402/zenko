import { memo } from 'react'
import { cn } from '@/lib/utils'

export type BreezeSkinId =
  | 'breeze_waves'
  | 'breeze_lagoon'
  | 'breeze_smoke'
  | 'breeze_silk'
  | 'breeze_sky'
  | 'breeze_afterglow'

/**
 * Pure CSS + crisp SVG atmospheric background skins inspired by Breeze UI
 * (`@breeze/waves`, `@breeze/lagoon`, `@breeze/smoke`, `@breeze/silk`,
 * `@breeze/sky`, `@breeze/afterglow`). Strictly inherits Zenko's active
 * global 60/30/10 CSS variables (`--bg`, `--surface`, `--accent`, `--fg`).
 */
export const BreezeSkinsLayer = memo(function BreezeSkinsLayer({
  skin,
  opacity,
  paused,
}: {
  skin: BreezeSkinId
  opacity: number
  paused: boolean
}) {
  if (skin === 'breeze_waves') {
    return (
      <div
        data-slot="breeze-skin-layer"
        data-breeze-skin="breeze_waves"
        className="absolute inset-0 overflow-hidden"
        style={{ opacity }}
      >
        <div
          className="absolute inset-0"
          style={{
            background:
              'radial-gradient(80% 55% at 50% 100%, color-mix(in srgb, var(--accent) 18%, transparent), transparent 72%)',
          }}
        />
        <svg
          viewBox="0 0 1440 420"
          preserveAspectRatio="none"
          className={cn(
            'absolute -left-[8%] bottom-0 h-[58%] w-[116%]',
            !paused && 'zenko-skin-wave',
          )}
        >
          <path
            d="M0 190 Q240 110 480 185 T960 175 T1440 195 L1440 420 L0 420 Z"
            fill="color-mix(in srgb, var(--accent) 16%, transparent)"
          />
          <path
            d="M0 245 Q300 175 600 245 T1200 235 T1440 250 L1440 420 L0 420 Z"
            fill="color-mix(in srgb, var(--fg) 7%, transparent)"
          />
          <path
            d="M0 295 Q360 235 720 292 T1440 285 L1440 420 L0 420 Z"
            fill="color-mix(in srgb, var(--accent) 10%, transparent)"
          />
          <path
            d="M0 190 Q240 110 480 185 T960 175 T1440 195"
            fill="none"
            stroke="color-mix(in srgb, var(--accent) 36%, transparent)"
            strokeWidth="1.4"
          />
        </svg>
      </div>
    )
  }

  if (skin === 'breeze_lagoon') {
    return (
      <div
        data-slot="breeze-skin-layer"
        data-breeze-skin="breeze_lagoon"
        className="absolute inset-0 overflow-hidden"
        style={{ opacity }}
      >
        <div
          className={cn(
            'absolute -left-24 top-[8%] h-[62%] w-[64%] rounded-full blur-[78px]',
            !paused && 'zenko-skin-float-a',
          )}
          style={{
            background:
              'radial-gradient(circle, color-mix(in srgb, var(--accent) 30%, transparent) 0%, color-mix(in srgb, var(--fg) 8%, transparent) 46%, transparent 72%)',
          }}
        />
        <div
          className={cn(
            'absolute -right-24 bottom-[4%] h-[58%] w-[62%] rounded-full blur-[84px]',
            !paused && 'zenko-skin-float-b',
          )}
          style={{
            background:
              'radial-gradient(circle, color-mix(in srgb, var(--fg) 16%, transparent) 0%, color-mix(in srgb, var(--accent) 14%, transparent) 44%, transparent 72%)',
          }}
        />
        <svg
          viewBox="0 0 800 500"
          preserveAspectRatio="xMidYMid slice"
          className={cn('absolute inset-0 h-full w-full', !paused && 'zenko-skin-breathe')}
        >
          {[0, 1, 2, 3, 4].map((idx) => (
            <ellipse
              key={idx}
              cx={260 + idx * 75}
              cy={260 + (idx % 2 === 0 ? -38 : 42)}
              rx={120 + idx * 34}
              ry={44 + idx * 14}
              fill="none"
              stroke={
                idx % 2 === 0
                  ? 'color-mix(in srgb, var(--accent) 22%, transparent)'
                  : 'color-mix(in srgb, var(--fg) 10%, transparent)'
              }
              strokeWidth="1.1"
            />
          ))}
        </svg>
      </div>
    )
  }

  if (skin === 'breeze_smoke') {
    return (
      <div
        data-slot="breeze-skin-layer"
        data-breeze-skin="breeze_smoke"
        className="absolute inset-0 overflow-hidden"
        style={{ opacity }}
      >
        <div
          className={cn(
            'absolute -left-20 bottom-[-14%] h-[78%] w-[62%] rounded-[44%] blur-[88px]',
            !paused && 'zenko-skin-float-a',
          )}
          style={{
            background:
              'radial-gradient(ellipse at 45% 55%, color-mix(in srgb, var(--fg) 18%, transparent), color-mix(in srgb, var(--accent) 14%, transparent) 52%, transparent 76%)',
          }}
        />
        <div
          className={cn(
            'absolute right-[-14%] top-[-12%] h-[72%] w-[58%] rounded-[48%] blur-[92px]',
            !paused && 'zenko-skin-float-b',
          )}
          style={{
            background:
              'radial-gradient(ellipse at 55% 45%, color-mix(in srgb, var(--accent) 20%, transparent), color-mix(in srgb, var(--fg) 10%, transparent) 50%, transparent 76%)',
          }}
        />
        <div
          className={cn(
            'absolute left-[22%] top-[18%] h-[56%] w-[56%] rounded-full blur-[100px]',
            !paused && 'zenko-skin-breathe',
          )}
          style={{
            background:
              'radial-gradient(circle, color-mix(in srgb, var(--fg) 12%, transparent), transparent 68%)',
          }}
        />
      </div>
    )
  }

  if (skin === 'breeze_silk') {
    return (
      <div
        data-slot="breeze-skin-layer"
        data-breeze-skin="breeze_silk"
        className="absolute inset-0 overflow-hidden"
        style={{ opacity }}
      >
        <div
          className={cn(
            'absolute -inset-[22%] rotate-[-11deg] blur-[46px]',
            !paused && 'zenko-skin-aurora',
          )}
          style={{
            background:
              'repeating-linear-gradient(108deg, transparent 0%, color-mix(in srgb, var(--fg) 10%, transparent) 8%, color-mix(in srgb, var(--accent) 22%, transparent) 16%, transparent 26%, color-mix(in srgb, var(--fg) 8%, transparent) 34%, transparent 44%)',
          }}
        />
        <div
          className="absolute inset-0"
          style={{
            background:
              'linear-gradient(180deg, color-mix(in srgb, var(--bg) 25%, transparent), transparent 36%, color-mix(in srgb, var(--bg) 40%, transparent) 100%)',
          }}
        />
      </div>
    )
  }

  if (skin === 'breeze_sky') {
    return (
      <div
        data-slot="breeze-skin-layer"
        data-breeze-skin="breeze_sky"
        className="absolute inset-0 overflow-hidden"
        style={{ opacity }}
      >
        <div
          className="absolute inset-0"
          style={{
            background:
              'linear-gradient(180deg, color-mix(in srgb, var(--accent) 18%, var(--surface)) 0%, color-mix(in srgb, var(--fg) 7%, var(--bg)) 48%, transparent 100%)',
          }}
        />
        <div
          className={cn(
            'absolute -left-24 top-[14%] h-[28%] w-[72%] rounded-full blur-[66px]',
            !paused && 'zenko-skin-wave',
          )}
          style={{
            background:
              'radial-gradient(ellipse, color-mix(in srgb, var(--fg) 16%, transparent) 0%, transparent 72%)',
          }}
        />
        <div
          className={cn(
            'absolute -right-24 top-[32%] h-[24%] w-[64%] rounded-full blur-[72px]',
            !paused && 'zenko-skin-float-b',
          )}
          style={{
            background:
              'radial-gradient(ellipse, color-mix(in srgb, var(--accent) 20%, transparent) 0%, transparent 72%)',
          }}
        />
      </div>
    )
  }

  // breeze_afterglow
  return (
    <div
      data-slot="breeze-skin-layer"
      data-breeze-skin="breeze_afterglow"
      className="absolute inset-0 overflow-hidden"
      style={{ opacity }}
    >
      <div
        className={cn(
          'absolute inset-x-[-18%] bottom-[-24%] h-[74%] rounded-[50%] blur-[74px]',
          !paused && 'zenko-skin-breathe',
        )}
        style={{
          background:
            'radial-gradient(ellipse at 50% 78%, color-mix(in srgb, var(--accent) 44%, transparent) 0%, color-mix(in srgb, var(--accent) 18%, transparent) 42%, transparent 74%)',
        }}
      />
      <div
        className={cn(
          'absolute inset-x-0 bottom-[18%] h-[2px]',
          !paused && 'zenko-skin-breathe',
        )}
        style={{
          background:
            'linear-gradient(90deg, transparent 5%, color-mix(in srgb, var(--accent) 48%, transparent) 50%, transparent 95%)',
          filter: 'blur(3px)',
        }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            'radial-gradient(80% 60% at 50% 0%, color-mix(in srgb, var(--fg) 6%, transparent), transparent 65%)',
        }}
      />
    </div>
  )
})
