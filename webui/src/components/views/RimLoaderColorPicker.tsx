'use client'

import { memo } from 'react'
import { RotateCcw } from 'lucide-react'
import type { StudioOption } from '@/lib/types'
import { cn } from '@/lib/utils'
import {
  ColorPicker,
  ColorPickerArea,
  ColorPickerChannels,
  ColorPickerContent,
  ColorPickerEyeDropper,
  ColorPickerHexInput,
  ColorPickerHue,
  ColorPickerPreset,
  ColorPickerPresets,
  ColorPickerTrigger,
} from '@/components/motion/color-picker'

const TONE_PREVIEW_GRADIENT: Readonly<Record<string, string>> = {
  theme_accent: 'linear-gradient(90deg, var(--accent), color-mix(in srgb, var(--accent) 50%, var(--fg)))',
  border_strong: 'linear-gradient(90deg, var(--border-strong), var(--muted))',
  foreground: 'linear-gradient(90deg, var(--fg), color-mix(in srgb, var(--fg) 58%, var(--muted)))',
  iridescent: 'linear-gradient(90deg, #5eead4, #46baec, #e633a4, #00faa7)',
  vermilion_ember: 'linear-gradient(90deg, #f97316, #ea5829, #ef4444, #fbbf24)',
  ocean: 'linear-gradient(90deg, #22d3ee, #38bdf8, #6366f1)',
  sunset: 'linear-gradient(90deg, #fbbf24, #fb7185, #e879f9)',
  emerald: 'linear-gradient(90deg, #34d399, #10b981, #2dd4bf)',
  mono: 'linear-gradient(90deg, #71717a, #f5f5f6, #a1a1aa)',
  custom: 'linear-gradient(90deg, var(--accent), #38bdf8)',
}

const CUSTOM_HEX_PRESETS = [
  '#ea5829',
  '#f97316',
  '#fbbf24',
  '#10b981',
  '#06b6d4',
  '#38bdf8',
  '#6366f1',
  '#e633a4',
  '#f5f5f6',
]

export interface RimLoaderColorPickerProps {
  controlPath: string
  label: string
  description: string
  options: readonly StudioOption[]
  tone: string
  primaryColor?: string
  secondaryColor?: string
  primaryLabel?: string
  secondaryLabel?: string
  highlighted?: boolean
  onSelectTone: (tone: string) => void
  onChangePrimaryColor: (color: string | undefined) => void
  onChangeSecondaryColor: (color: string | undefined) => void
  onReset: () => void
}

/**
 * Interactive Rim Color Palette & Dual-Hex Customizer for the Active Rim Loader.
 */
export const RimLoaderColorPicker = memo(function RimLoaderColorPicker({
  controlPath,
  label,
  description,
  options,
  tone,
  primaryColor = '#ea5829',
  secondaryColor = '#38bdf8',
  primaryLabel = 'Primary rim',
  secondaryLabel = 'Secondary rim',
  highlighted = false,
  onSelectTone,
  onChangePrimaryColor,
  onChangeSecondaryColor,
  onReset,
}: RimLoaderColorPickerProps) {
  const isCustom = tone !== 'theme_accent'

  return (
    <div
      data-studio-control={controlPath}
      data-slot="rim-loader-color-picker"
      className={cn(
        'flex flex-col gap-3 px-4 py-3.5 transition-colors',
        highlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13px] font-medium text-[var(--fg)]">{label}</div>
          <p className="mt-0.5 text-[11.5px] leading-snug text-[var(--muted)]">{description}</p>
        </div>
        {isCustom ? (
          <button
            type="button"
            onClick={onReset}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] px-2 py-0.5 text-[11px] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
          >
            <RotateCcw className="size-3" />
            <span>Reset</span>
          </button>
        ) : null}
      </div>

      {/* Curated Spectrum Pills */}
      <div className="flex flex-wrap items-center gap-1.5">
        {options.map((opt) => {
          const active = tone === opt.value
          const gradient =
            opt.value === 'custom'
              ? `linear-gradient(90deg, ${primaryColor || '#ea5829'}, ${secondaryColor || '#38bdf8'})`
              : TONE_PREVIEW_GRADIENT[opt.value] || TONE_PREVIEW_GRADIENT.theme_accent
          return (
            <button
              key={opt.value}
              type="button"
              title={opt.hint}
              onClick={() => onSelectTone(opt.value)}
              className={cn(
                'inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11.5px] transition-colors duration-150',
                active
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--bg))] font-medium text-[var(--fg)]'
                  : 'border-[var(--border)]/70 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
              )}
            >
              <span
                aria-hidden="true"
                className="h-2.5 w-4 shrink-0 rounded-full border border-white/15"
                style={{ background: gradient }}
              />
              <span>{opt.label}</span>
            </button>
          )
        })}
      </div>

      {/* Custom Primary + Secondary Hex Pickers */}
      <div className="flex flex-wrap items-center gap-4 pt-0.5">
        <div className="flex items-center gap-2">
          <span className="text-[11px] text-[var(--muted)]">{primaryLabel}</span>
          <ColorPicker
            value={primaryColor || '#ea5829'}
            onValueChange={(hex) => {
              onChangePrimaryColor(hex)
              if (tone !== 'custom') onSelectTone('custom')
            }}
          >
            <ColorPickerTrigger className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 font-mono text-[11px] text-[var(--fg)] hover:border-[var(--border-strong)]">
              <span
                className="size-3.5 rounded-full border border-white/15"
                style={{ backgroundColor: primaryColor || '#ea5829' }}
              />
              <span>{(primaryColor || '#ea5829').toUpperCase()}</span>
            </ColorPickerTrigger>
            <ColorPickerContent className="w-60">
              <ColorPickerArea />
              <div className="mt-2 flex items-center gap-2">
                <ColorPickerEyeDropper />
                <ColorPickerHue className="flex-1" />
              </div>
              <div className="mt-2 flex items-center gap-2">
                <ColorPickerHexInput />
                <ColorPickerChannels />
              </div>
              <ColorPickerPresets className="mt-2">
                {CUSTOM_HEX_PRESETS.map((hex) => (
                  <ColorPickerPreset key={hex} value={hex} />
                ))}
              </ColorPickerPresets>
            </ColorPickerContent>
          </ColorPicker>
        </div>

        <div className="flex items-center gap-2">
          <span className="text-[11px] text-[var(--muted)]">{secondaryLabel}</span>
          <ColorPicker
            value={secondaryColor || '#38bdf8'}
            onValueChange={(hex) => {
              onChangeSecondaryColor(hex)
              if (tone !== 'custom') onSelectTone('custom')
            }}
          >
            <ColorPickerTrigger className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 font-mono text-[11px] text-[var(--fg)] hover:border-[var(--border-strong)]">
              <span
                className="size-3.5 rounded-full border border-white/15"
                style={{ backgroundColor: secondaryColor || '#38bdf8' }}
              />
              <span>{(secondaryColor || '#38bdf8').toUpperCase()}</span>
            </ColorPickerTrigger>
            <ColorPickerContent className="w-60">
              <ColorPickerArea />
              <div className="mt-2 flex items-center gap-2">
                <ColorPickerEyeDropper />
                <ColorPickerHue className="flex-1" />
              </div>
              <div className="mt-2 flex items-center gap-2">
                <ColorPickerHexInput />
                <ColorPickerChannels />
              </div>
              <ColorPickerPresets className="mt-2">
                {CUSTOM_HEX_PRESETS.map((hex) => (
                  <ColorPickerPreset key={hex} value={hex} />
                ))}
              </ColorPickerPresets>
            </ColorPickerContent>
          </ColorPicker>
        </div>
      </div>
    </div>
  )
})
