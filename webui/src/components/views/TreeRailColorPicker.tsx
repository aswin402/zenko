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

const RAIL_SWATCHES: ReadonlyArray<{ id: string; label: string; preview: string }> = [
  { id: '', label: 'Theme Border', preview: 'var(--border-strong)' },
  { id: 'var(--accent)', label: 'Theme Accent', preview: 'var(--accent)' },
  { id: '#ea5829', label: 'Vermilion', preview: '#ea5829' },
  { id: '#f5f5f6', label: 'Pure Ink', preview: '#f5f5f6' },
  { id: '#10b981', label: 'Emerald', preview: '#10b981' },
  { id: '#06b6d4', label: 'Arctic Cyan', preview: '#06b6d4' },
  { id: '#818cf8', label: 'Indigo', preview: '#818cf8' },
  { id: '#f59e0b', label: 'Amber', preview: '#f59e0b' },
]

const CUSTOM_HEX_PRESETS = [
  '#ea5829',
  '#f5f5f6',
  '#71717a',
  '#10b981',
  '#06b6d4',
  '#818cf8',
  '#a855f7',
  '#f59e0b',
  '#e11d48',
]

export interface TreeRailColorPickerProps {
  controlPath: string
  label: string
  description: string
  options: readonly StudioOption[]
  tone: string
  customColor?: string
  highlighted?: boolean
  onSelectTone: (tone: string) => void
  onChangeCustomColor: (color: string | undefined) => void
  onReset: () => void
}

/**
 * Interactive Connector Line Color Customizer for Agent Tree Rail & Steps.
 * Supports 1-click tone presets plus quick swatches and custom hex picking.
 */
export const TreeRailColorPicker = memo(function TreeRailColorPicker({
  controlPath,
  label,
  description,
  options,
  tone,
  customColor = '',
  highlighted = false,
  onSelectTone,
  onChangeCustomColor,
  onReset,
}: TreeRailColorPickerProps) {
  const isCustom = tone !== 'theme_border' || Boolean(customColor)

  return (
    <div
      data-studio-control={controlPath}
      data-slot="tree-rail-color-picker"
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

      {/* Curated Rail Tone Presets */}
      <div className="flex flex-wrap items-center gap-1.5">
        {options.map((opt) => {
          const active = tone === opt.value
          return (
            <button
              key={opt.value}
              type="button"
              title={opt.hint}
              onClick={() => onSelectTone(opt.value)}
              className={cn(
                'cursor-pointer rounded-full border px-2.5 py-1 text-[11.5px] transition-colors duration-150',
                active
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_13%,var(--bg))] font-medium text-[var(--fg)]'
                  : 'border-[var(--border)]/70 bg-transparent text-[var(--muted)] hover:border-[var(--border-strong)] hover:text-[var(--fg)]',
              )}
            >
              {opt.label}
            </button>
          )
        })}
      </div>

      {/* Quick Swatches + Custom Hex Picker */}
      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
        <span className="text-[11px] text-[var(--muted)]">Connector line color</span>
        <div className="flex flex-wrap items-center gap-1.5">
          {RAIL_SWATCHES.map((sw) => {
            const selected =
              sw.id === ''
                ? tone === 'theme_border' && !customColor
                : sw.id === 'var(--accent)'
                  ? tone === 'theme_accent' && !customColor
                  : customColor === sw.id
            return (
              <button
                key={sw.label}
                type="button"
                title={sw.label}
                aria-label={`Rail line color ${sw.label}`}
                onClick={() => {
                  if (sw.id === '') {
                    onChangeCustomColor(undefined)
                    onSelectTone('theme_border')
                  } else if (sw.id === 'var(--accent)') {
                    onChangeCustomColor(undefined)
                    onSelectTone('theme_accent')
                  } else {
                    onChangeCustomColor(sw.id)
                    onSelectTone('custom')
                  }
                }}
                className={cn(
                  'size-5 cursor-pointer rounded-full border transition-transform hover:scale-110',
                  selected
                    ? 'border-[var(--accent)] ring-2 ring-[var(--accent)]/40'
                    : 'border-[var(--border-strong)]',
                )}
                style={{ backgroundColor: sw.preview }}
              />
            )
          })}
          <ColorPicker
            value={customColor.startsWith('#') ? customColor : '#ea5829'}
            onValueChange={(hex) => {
              onChangeCustomColor(hex)
              onSelectTone('custom')
            }}
          >
            <ColorPickerTrigger
              className={cn(
                'h-5 cursor-pointer rounded-full border px-2 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]',
                customColor.startsWith('#')
                  ? 'border-[var(--accent)] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--bg)]',
              )}
            >
              {customColor.startsWith('#') ? customColor : 'Custom'}
            </ColorPickerTrigger>
            <ColorPickerContent>
              <ColorPickerArea />
              <ColorPickerHue />
              <div className="flex items-center gap-1.5">
                <ColorPickerEyeDropper />
                <ColorPickerHexInput />
              </div>
              <ColorPickerChannels />
              <ColorPickerPresets>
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
