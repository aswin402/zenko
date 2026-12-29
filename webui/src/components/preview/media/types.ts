/**
 * Centralized declarative types, descriptors, and SMPTE/timecode helpers for Zenko's
 * Zero-Dependency Video & Audio Studio Inspectors (strict 60/30/10 theme adherence).
 */

import type { ScopeMode } from '../image/types'

export type VideoSafeZoneMode =
  | 'none'
  | 'action_title'
  | 'vertical_9x16'
  | 'square_1x1'
  | 'rule_of_thirds'

export type VideoScopeHudMode = 'off' | ScopeMode

export type VideoTrimExportFormat = 'mp4' | 'webm' | 'edl' | 'fcpxml' | 'otio'

export interface VideoTrimExportDescriptor {
  id: VideoTrimExportFormat
  label: string
}

export interface SceneCutMarker {
  time_sec: number
  frame_index: number
  score: number
}

export type AudioVisualizerMode = 'waveform' | 'spectrum' | 'spectrogram' | 'goniometer' | 'dual'

export interface SafeZoneDescriptor {
  id: VideoSafeZoneMode
  label: string
  shortLabel: string
}

export interface LoudnessTargetDescriptor {
  id: string
  label: string
  targetLufs: number
}

export const STUDIO_FPS_PRESETS: readonly number[] = [24, 25, 30, 60]
export const STUDIO_PLAYBACK_SPEEDS: readonly number[] = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2]
export const AUDIO_PLAYBACK_SPEEDS: readonly number[] = [0.5, 0.75, 1, 1.25, 1.5, 2]
export const AUDIO_WAVEFORM_ZOOMS: readonly number[] = [1, 2, 4, 8]

export const VIDEO_SAFE_ZONE_DESCRIPTORS: readonly SafeZoneDescriptor[] = [
  { id: 'none', label: 'No Guide', shortLabel: 'Off' },
  { id: 'action_title', label: 'Action / Title Safe (90% / 80%)', shortLabel: 'Safe' },
  { id: 'vertical_9x16', label: '9:16 Reels / Shorts Crop', shortLabel: '9:16' },
  { id: 'square_1x1', label: '1:1 Square Crop', shortLabel: '1:1' },
  { id: 'rule_of_thirds', label: 'Rule of Thirds Grid', shortLabel: '3×3' },
]

export const VIDEO_TRIM_EXPORT_DESCRIPTORS: readonly VideoTrimExportDescriptor[] = [
  { id: 'mp4', label: 'MP4 Trim' },
  { id: 'webm', label: 'WebM Trim' },
  { id: 'edl', label: 'CMX 3600 EDL' },
  { id: 'fcpxml', label: 'FCPXML 1.11' },
  { id: 'otio', label: 'OpenTimelineIO' },
]

export const AUDIO_VISUALIZER_DESCRIPTORS: readonly {
  id: AudioVisualizerMode
  label: string
}[] = [
  { id: 'waveform', label: 'Wave' },
  { id: 'spectrum', label: 'FFT' },
  { id: 'spectrogram', label: 'Spectro' },
  { id: 'goniometer', label: 'Phase' },
  { id: 'dual', label: 'Dual' },
]

export const AUDIO_LOUDNESS_TARGETS: readonly LoudnessTargetDescriptor[] = [
  { id: 'web', label: '-16 LUFS', targetLufs: -16 },
  { id: 'stream', label: '-14 LUFS', targetLufs: -14 },
  { id: 'ebu', label: '-23 LUFS', targetLufs: -23 },
]

export function formatSmpteTimecode(seconds: number, fps: number): string {
  const safeFps = Math.max(1, Math.round(fps))
  if (!Number.isFinite(seconds) || seconds <= 0) return '00:00:00:00'
  const totalFrames = Math.floor(seconds * safeFps + 1e-4)
  const frames = totalFrames % safeFps
  const totalSec = Math.floor(totalFrames / safeFps)
  const secs = totalSec % 60
  const totalMin = Math.floor(totalSec / 60)
  const mins = totalMin % 60
  const hrs = Math.floor(totalMin / 60)
  return `${String(hrs).padStart(2, '0')}:${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}:${String(frames).padStart(2, '0')}`
}

export function formatAudioClock(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '00:00.00'
  const whole = Math.floor(seconds)
  const mins = Math.floor(whole / 60)
  const secs = whole % 60
  const centis = Math.floor((seconds - whole) * 100)
  return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}.${String(centis).padStart(2, '0')}`
}

export function formatMediaBytes(bytes?: number): string | null {
  if (!bytes || bytes <= 0) return null
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function readCssThemeToken(name: string, fallback: string): string {
  if (typeof window === 'undefined') return fallback
  const val = getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  return val || fallback
}
