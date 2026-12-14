'use client'

import { memo } from 'react'
import { RotateCcw } from 'lucide-react'
import type { SurfaceChromeOverride } from '@/lib/types'
import { hasCustomChrome } from '@/lib/chrome'
import { cn } from '@/lib/utils'
import { ElasticSlider } from '@/components/sliders/ElasticSlider'
import { ScrubField } from '@/components/sliders/ScrubField'
import { MagneticSlider, type MagneticSliderStop } from '@/components/sliders/MagneticSlider'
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

const BORDER_STOPS: readonly MagneticSliderStop[] = [
  { value: 'inherit', label: 'Default' },
  { value: 'none', label: 'None' },
  { value: 'ultra_thin', label: 'Very Thin' },
  { value: 'hairline', label: 'Hairline' },
  { value: 'crisp', label: 'Crisp' },
  { value: 'bold', label: 'Bold' },
  { value: 'dashed', label: 'Dashed' },
  { value: 'accent_edge', label: 'Accent' },
]

const BORDER_PRESET_DEFAULT_WIDTH: Readonly<Record<string, number>> = {
  inherit: 1,
  none: 0,
  ultra_thin: 0.5,
  hairline: 1,
  crisp: 1.5,
  bold: 2,
  dashed: 1,
  accent_edge: 1,
  accent_left: 2,
  top_rule: 1,
}

const BG_STOPS: readonly MagneticSliderStop[] = [
  { value: 'inherit', label: 'Default' },
  { value: 'transparent', label: 'Clear' },
  { value: 'canvas', label: 'Canvas' },
  { value: 'surface', label: 'Surface' },
  { value: 'card', label: 'Card' },
  { value: 'glass', label: 'Glass' },
  { value: 'accent_tint', label: 'Tint' },
]

const RADIUS_PRESET_TO_PX: Readonly<Record<string, number>> = {
  none: 0,
  sharp: 4,
  subtle: 8,
  rounded: 12,
  soft: 16,
  pill: 999,
}

const BORDER_COLOR_SWATCHES: ReadonlyArray<{ id: string; label: string; preview: string }> = [
  { id: '', label: 'Default', preview: 'var(--border)' },
  { id: 'transparent', label: 'Transparent', preview: 'transparent' },
  { id: 'var(--border-strong)', label: 'Strong', preview: 'var(--border-strong)' },
  { id: 'var(--accent)', label: 'Accent', preview: 'var(--accent)' },
  { id: 'var(--fg)', label: 'Ink', preview: 'var(--fg)' },
]

const BG_COLOR_SWATCHES: ReadonlyArray<{ id: string; label: string; preview: string }> = [
  { id: '', label: 'Default', preview: 'var(--surface)' },
  { id: 'transparent', label: 'Transparent', preview: 'transparent' },
  { id: 'var(--bg)', label: 'Canvas', preview: 'var(--bg)' },
  { id: 'var(--surface)', label: 'Surface', preview: 'var(--surface)' },
  { id: 'var(--card)', label: 'Card', preview: 'var(--card)' },
  { id: 'var(--accent)', label: 'Accent', preview: 'var(--accent)' },
]

const CUSTOM_HEX_PRESETS = [
  '#0a0a0b',
  '#141417',
  '#1e1e24',
  '#2a2a33',
  '#ea5829',
  '#10b981',
  '#06b6d4',
  '#818cf8',
  '#f5f5f6',
]

export interface ComponentChromePanelProps {
  chrome: SurfaceChromeOverride
  onChange: (next: SurfaceChromeOverride) => void
  highlighted?: boolean
  controlPath: string
}

/**
 * Tactile per-component visual chrome editor for **Border**, **Corner Radius**, and **Background**.
 * Powered by `MagneticSlider` (transitions.dev), `ElasticSlider` (uibrik), and `ScrubField` (React Bits).
 * Operates strictly on this single component without modifying global styles.
 */
export const ComponentChromePanel = memo(function ComponentChromePanel({
  chrome,
  onChange,
  highlighted = false,
  controlPath,
}: ComponentChromePanelProps) {
  const borderPreset = chrome.border || 'inherit'
  const effectiveBorderWidth =
    typeof chrome.border_width_px === 'number'
      ? chrome.border_width_px
      : BORDER_PRESET_DEFAULT_WIDTH[borderPreset] ?? 1
  const borderColor = chrome.border_color || ''
  const borderCustomized =
    borderPreset !== 'inherit' ||
    chrome.border_width_px !== undefined ||
    Boolean(chrome.border_color)

  const radiusPxRaw =
    typeof chrome.radius_px === 'number'
      ? chrome.radius_px
      : chrome.radius && chrome.radius !== 'inherit'
        ? RADIUS_PRESET_TO_PX[chrome.radius] ?? 10
        : 10
  const isPill = radiusPxRaw >= 999
  const sliderRadiusVal = isPill ? 32 : Math.max(0, Math.min(32, radiusPxRaw))
  const radiusCustomized =
    chrome.radius_px !== undefined || (Boolean(chrome.radius) && chrome.radius !== 'inherit')

  const bgPreset = chrome.bg || 'inherit'
  const bgColor = chrome.bg_color || ''
  const bgOpacity =
    typeof chrome.bg_opacity === 'number'
      ? chrome.bg_opacity
      : bgPreset === 'transparent' || bgColor === 'transparent'
        ? 0
        : bgPreset === 'glass'
          ? 72
          : 100
  const bgCustomized =
    bgPreset !== 'inherit' ||
    Boolean(chrome.bg_color) ||
    chrome.bg_opacity !== undefined

  const patch = (delta: Partial<SurfaceChromeOverride>) => {
    onChange({
      border: chrome.border || 'inherit',
      radius: chrome.radius || 'inherit',
      bg: chrome.bg || 'inherit',
      border_width_px: chrome.border_width_px,
      border_color: chrome.border_color,
      radius_px: chrome.radius_px,
      bg_color: chrome.bg_color,
      bg_opacity: chrome.bg_opacity,
      ...delta,
    })
  }

  const resetAll = () =>
    onChange({
      border: 'inherit',
      radius: 'inherit',
      bg: 'inherit',
    })

  return (
    <div
      data-studio-control={controlPath}
      data-slot="component-chrome-panel"
      className={cn(
        'flex flex-col divide-y divide-[var(--border)]/50 transition-colors',
        highlighted && 'bg-[color-mix(in_srgb,var(--accent)_7%,transparent)]',
      )}
    >
      {/* ── 1. BORDER ─────────────────────────────────────────────────────── */}
      <div className="flex flex-col gap-3 px-4 py-3.5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[13px] font-medium text-[var(--fg)]">Border</span>
            <span className="font-mono text-[11px] text-[var(--muted)]">
              {!borderCustomized
                ? 'Default'
                : effectiveBorderWidth <= 0 || borderPreset === 'none'
                  ? 'Borderless'
                  : `${effectiveBorderWidth}px ${borderPreset === 'dashed' ? 'dashed' : 'solid'}`}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <ScrubField
              label="W"
              suffix="px"
              size="sm"
              min={0}
              max={4}
              step={0.5}
              value={effectiveBorderWidth}
              onChange={(w) =>
                patch({
                  border: w <= 0 ? 'none' : borderPreset === 'inherit' || borderPreset === 'none' ? 'hairline' : borderPreset,
                  border_width_px: w,
                })
              }
            />
            {borderCustomized ? (
              <button
                type="button"
                title="Reset border to component default"
                onClick={() =>
                  patch({
                    border: 'inherit',
                    border_width_px: undefined,
                    border_color: undefined,
                  })
                }
                className="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-md border border-[var(--border)] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw className="size-3" />
              </button>
            ) : null}
          </div>
        </div>

        <MagneticSlider
          ariaLabel="Border style"
          stops={BORDER_STOPS}
          value={BORDER_STOPS.some((s) => s.value === borderPreset) ? borderPreset : 'hairline'}
          onChange={(nextStop) =>
            patch({
              border: nextStop,
              border_width_px:
                nextStop === 'inherit'
                  ? undefined
                  : BORDER_PRESET_DEFAULT_WIDTH[nextStop] ?? 1,
              border_color: nextStop === 'inherit' ? undefined : chrome.border_color,
            })
          }
        />

        <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
          <span className="text-[11px] text-[var(--muted)]">Border color</span>
          <div className="flex flex-wrap items-center gap-1.5">
            {BORDER_COLOR_SWATCHES.map((sw) => {
              const active = borderColor === sw.id
              return (
                <button
                  key={sw.label}
                  type="button"
                  title={sw.label}
                  aria-label={`Border color ${sw.label}`}
                  onClick={() =>
                    patch({
                      border_color: sw.id || undefined,
                      border:
                        sw.id && borderPreset === 'inherit'
                          ? sw.id === 'transparent'
                            ? 'none'
                            : 'hairline'
                          : borderPreset,
                    })
                  }
                  className={cn(
                    'relative size-5 cursor-pointer rounded-full border transition-transform hover:scale-110',
                    active
                      ? 'border-[var(--accent)] ring-2 ring-[var(--accent)]/40'
                      : 'border-[var(--border-strong)]',
                  )}
                  style={{
                    backgroundColor: sw.preview === 'transparent' ? 'var(--bg)' : sw.preview,
                    backgroundImage:
                      sw.preview === 'transparent'
                        ? 'linear-gradient(135deg, transparent 45%, var(--destructive) 45%, var(--destructive) 55%, transparent 55%)'
                        : undefined,
                  }}
                />
              )
            })}
            <ColorPicker
              value={borderColor.startsWith('#') ? borderColor : '#ea5829'}
              onValueChange={(hex) =>
                patch({
                  border_color: hex,
                  border: borderPreset === 'inherit' || borderPreset === 'none' ? 'hairline' : borderPreset,
                  border_width_px: effectiveBorderWidth <= 0 ? 1 : chrome.border_width_px,
                })
              }
            >
              <ColorPickerTrigger
                className={cn(
                  'h-5 cursor-pointer rounded-full border px-2 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]',
                  borderColor.startsWith('#')
                    ? 'border-[var(--accent)] text-[var(--fg)]'
                    : 'border-[var(--border)] bg-[var(--bg)]',
                )}
              >
                {borderColor.startsWith('#') ? borderColor : 'Custom'}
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

      {/* ── 2. CORNER RADIUS ──────────────────────────────────────────────── */}
      <div className="flex flex-col gap-3 px-4 py-3.5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[13px] font-medium text-[var(--fg)]">Corner Radius</span>
            <span className="font-mono text-[11px] text-[var(--muted)]">
              {!radiusCustomized ? 'Default' : isPill ? 'Pill' : `${radiusPxRaw}px`}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <ScrubField
              label="R"
              suffix="px"
              size="sm"
              min={0}
              max={48}
              step={1}
              value={isPill ? 48 : Math.min(48, radiusPxRaw)}
              onChange={(px) => patch({ radius: 'inherit', radius_px: Math.round(px) })}
            />
            <button
              type="button"
              onClick={() =>
                patch({
                  radius: isPill ? 'inherit' : 'pill',
                  radius_px: isPill ? 12 : 999,
                })
              }
              className={cn(
                'h-6.5 cursor-pointer rounded-md border px-2 font-mono text-[10.5px] transition-colors',
                isPill
                  ? 'border-[var(--accent)] bg-[color-mix(in_srgb,var(--accent)_14%,var(--bg))] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--bg)] text-[var(--muted)] hover:text-[var(--fg)]',
              )}
            >
              Pill
            </button>
            {radiusCustomized ? (
              <button
                type="button"
                title="Reset corner radius to component default"
                onClick={() => patch({ radius: 'inherit', radius_px: undefined })}
                className="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-md border border-[var(--border)] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw className="size-3" />
              </button>
            ) : null}
          </div>
        </div>

        <ElasticSlider
          compact
          min={0}
          max={32}
          step={1}
          unit="px"
          value={sliderRadiusVal}
          onChange={(px) => patch({ radius: 'inherit', radius_px: Math.round(px) })}
        />
      </div>

      {/* ── 3. BACKGROUND ─────────────────────────────────────────────────── */}
      <div className="flex flex-col gap-3 px-4 py-3.5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[13px] font-medium text-[var(--fg)]">Background</span>
            <span className="font-mono text-[11px] text-[var(--muted)]">
              {!bgCustomized
                ? 'Default'
                : bgOpacity <= 0 || bgPreset === 'transparent'
                  ? 'Transparent'
                  : `${bgOpacity}%`}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <ScrubField
              label="Op"
              suffix="%"
              size="sm"
              min={0}
              max={100}
              step={5}
              value={bgOpacity}
              onChange={(op) =>
                patch({
                  bg: op <= 0 ? 'transparent' : bgPreset === 'inherit' || bgPreset === 'transparent' ? 'surface' : bgPreset,
                  bg_opacity: Math.round(op),
                })
              }
            />
            {bgCustomized ? (
              <button
                type="button"
                title="Reset background to component default"
                onClick={() =>
                  patch({
                    bg: 'inherit',
                    bg_color: undefined,
                    bg_opacity: undefined,
                  })
                }
                className="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-md border border-[var(--border)] text-[var(--muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)]"
              >
                <RotateCcw className="size-3" />
              </button>
            ) : null}
          </div>
        </div>

        <MagneticSlider
          ariaLabel="Background surface preset"
          stops={BG_STOPS}
          value={BG_STOPS.some((s) => s.value === bgPreset) ? bgPreset : 'surface'}
          onChange={(nextStop) =>
            patch({
              bg: nextStop,
              bg_color: nextStop === 'inherit' || nextStop === 'transparent' ? undefined : chrome.bg_color,
              bg_opacity:
                nextStop === 'inherit'
                  ? undefined
                  : nextStop === 'transparent'
                    ? 0
                    : nextStop === 'glass'
                      ? 72
                      : 100,
            })
          }
        />

        <ElasticSlider
          compact
          min={0}
          max={100}
          step={5}
          unit="%"
          value={bgOpacity}
          onChange={(op) =>
            patch({
              bg: op <= 0 ? 'transparent' : bgPreset === 'inherit' || bgPreset === 'transparent' ? 'surface' : bgPreset,
              bg_opacity: Math.round(op),
            })
          }
        />

        <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
          <span className="text-[11px] text-[var(--muted)]">Fill color</span>
          <div className="flex flex-wrap items-center gap-1.5">
            {BG_COLOR_SWATCHES.map((sw) => {
              const active = bgColor === sw.id
              return (
                <button
                  key={sw.label}
                  type="button"
                  title={sw.label}
                  aria-label={`Background color ${sw.label}`}
                  onClick={() =>
                    patch({
                      bg_color: sw.id || undefined,
                      bg:
                        sw.id === 'transparent'
                          ? 'transparent'
                          : sw.id
                            ? bgPreset === 'inherit' || bgPreset === 'transparent'
                              ? 'card'
                              : bgPreset
                            : bgPreset,
                      bg_opacity:
                        sw.id === 'transparent'
                          ? 0
                          : sw.id && bgOpacity <= 0
                            ? 100
                            : chrome.bg_opacity,
                    })
                  }
                  className={cn(
                    'relative size-5 cursor-pointer rounded-full border transition-transform hover:scale-110',
                    active
                      ? 'border-[var(--accent)] ring-2 ring-[var(--accent)]/40'
                      : 'border-[var(--border-strong)]',
                  )}
                  style={{
                    backgroundColor: sw.preview === 'transparent' ? 'var(--bg)' : sw.preview,
                    backgroundImage:
                      sw.preview === 'transparent'
                        ? 'linear-gradient(135deg, transparent 45%, var(--destructive) 45%, var(--destructive) 55%, transparent 55%)'
                        : undefined,
                  }}
                />
              )
            })}
            <ColorPicker
              value={bgColor.startsWith('#') ? bgColor : '#141417'}
              onValueChange={(hex) =>
                patch({
                  bg_color: hex,
                  bg: bgPreset === 'inherit' || bgPreset === 'transparent' ? 'card' : bgPreset,
                  bg_opacity: bgOpacity <= 0 ? 100 : chrome.bg_opacity,
                })
              }
            >
              <ColorPickerTrigger
                className={cn(
                  'h-5 cursor-pointer rounded-full border px-2 font-mono text-[10px] text-[var(--muted)] hover:text-[var(--fg)]',
                  bgColor.startsWith('#')
                    ? 'border-[var(--accent)] text-[var(--fg)]'
                    : 'border-[var(--border)] bg-[var(--bg)]',
                )}
              >
                {bgColor.startsWith('#') ? bgColor : 'Custom'}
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

            {hasCustomChrome(chrome) ? (
              <button
                type="button"
                onClick={resetAll}
                className="ml-1 h-5 cursor-pointer rounded-full border border-[var(--border)] px-2 font-mono text-[10px] text-[var(--muted)] transition-colors hover:border-[var(--accent)]/60 hover:text-[var(--fg)]"
              >
                Reset all
              </button>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  )
})
