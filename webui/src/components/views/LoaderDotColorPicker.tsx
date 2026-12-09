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

const ACTIVE_DOT_SWATCHES: ReadonlyArray<{ id: string; label: string; preview: string }> = [
  { id: '', label: 'Theme Accent', preview: 'var(--accent)' },
  { id: '#f5f5f6', label: 'Pure Ink', preview: '#f5f5f6' },
  { id: '#ea5829', label: 'Vermilion', preview: '#ea5829' },
  { id: '#10b981', label: 'Emerald', preview: '#10b981' },
  { id: '#06b6d4', label: 'Cyan', preview: '#06b6d4' },
  { id: '#818cf8', label: 'Indigo', preview: '#818cf8' },
  { id: '#f59e0b', label: 'Amber', preview: '#f59e0b' },
]

const BASE_DOT_SWATCHES: ReadonlyArray<{ id: string; label: string; preview: string }> = [
  { id: '', label: 'Theme Muted', preview: 'color-mix(in srgb, var(--muted) 38%, transparent)' },
  { id: '#1c1c22', label: 'Obsidian Dim', preview: '#1c1c22' },
  { id: '#3f3f46', label: 'Graphite', preview: '#3f3f46' },
  { id: '#52525b', label: 'Slate', preview: '#52525b' },
  { id: 'rgba(234,88,41,0.22)', label: 'Warm Ember', preview: 'rgba(234,88,41,0.32)' },
]

const CUSTOM_HEX_PRESETS = [
  '#ea5829',
  '#f5f5f6',
  '#10b981',
  '#06b6d4',
  '#818cf8',
  '#a855f7',
  '#f59e0b',
  '#e11d48',
  '#3f3f46',
]

export interface LoaderDotColorPickerProps {
  controlPath: string
  label: string
  description: string
  options: readonly StudioOption[]
  tone: string
  activeColor?: string
  baseColor?: string
  highlighted?: boolean
  onSelectTone: (tone: string) => void
  onChangeActiveColor: (color: string | undefined) => void
  onChangeBaseColor: (color: string | undefined) => void
  onReset: () => void
}

/**
 * Interactive Dot & Progress Bar Color Customizer for Thinking Loader & Progress Bar.
 * Supports curated 1-click tone presets plus independent Active Dot / Bar Fill and
 * Resting Dot / Track custom hex pickers.
 */
export const LoaderDotColorPicker = memo(function LoaderDotColorPicker({
  controlPath,
  label,
  description,
  options,
  tone,
  activeColor = '',
  baseColor = '',
  highlighted = false,
  onSelectTone,
  onChangeActiveColor,
  onChangeBaseColor,
  onReset,
}: LoaderDotColorPickerProps) {
  const isCustom = tone !== 'theme_accent' || Boolean(activeColor) || Boolean(baseColor)

  return (
    <div
      data-studio-control={controlPath}
      data-slot="loader-dot-color-picker"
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

      {/* Curated Dot Tone Presets */}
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

      {/* Active Dot / Progress Fill Color */}
      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
        <span className="text-[11px] text-[var(--muted)]">Active dots / bar fill</span>
        <div className="flex flex-wrap items-center gap-1.5">
          {ACTIVE_DOT_SWATCHES.map((sw) => {
            const selected = activeColor === sw.id
            return (
              <button
                key={sw.label}
                type="button"
                title={sw.label}
                aria-label={`Active dot color ${sw.label}`}
                onClick={() => {
                  onChangeActiveColor(sw.id || undefined)
                  if (sw.id) onSelectTone('custom')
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
            value={activeColor.startsWith('#') ? activeColor : '#ea5829'}
            onValueChange={(hex) => {
              onChangeActiveColor(hex)
              onSelectTone('custom')
            }}
          >
            <ColorPickerTrigger
              className={cn(
                'h-5 cursor-pointer rounded-full border px-2 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]',
                activeColor.startsWith('#')
                  ? 'border-[var(--accent)] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--bg)]',
              )}
            >
              {activeColor.startsWith('#') ? activeColor : 'Custom'}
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

      {/* Resting / Inactive Dot Color */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-[11px] text-[var(--muted)]">Resting dots / track</span>
        <div className="flex flex-wrap items-center gap-1.5">
          {BASE_DOT_SWATCHES.map((sw) => {
            const selected = baseColor === sw.id
            return (
              <button
                key={sw.label}
                type="button"
                title={sw.label}
                aria-label={`Resting dot color ${sw.label}`}
                onClick={() => {
                  onChangeBaseColor(sw.id || undefined)
                  if (sw.id) onSelectTone('custom')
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
            value={baseColor.startsWith('#') ? baseColor : '#2a2a33'}
            onValueChange={(hex) => {
              onChangeBaseColor(hex)
              onSelectTone('custom')
            }}
          >
            <ColorPickerTrigger
              className={cn(
                'h-5 cursor-pointer rounded-full border px-2 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]',
                baseColor.startsWith('#')
                  ? 'border-[var(--accent)] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--bg)]',
              )}
            >
              {baseColor.startsWith('#') ? baseColor : 'Custom'}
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
