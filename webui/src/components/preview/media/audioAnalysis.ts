/**
 * Zero-dependency Web Audio Broadcast Analysis & Canvas2D Renderers for Zenko's
 * Audio Studio Inspector (peaks, K-weighted LUFS estimate, peak/crest telemetry,
 * HiDPI waveform scrubbing, and live logarithmic FFT spectrum + stereo VU meters).
 * Strictly inherits Zenko's 60/30/10 CSS theme tokens.
 */

import { readCssThemeToken } from './types'

export interface DecodedAudioSummary {
  sampleRate: number
  channels: number
  durationSec: number
  peakDbfs: number
  integratedLufs: number
  crestDb: number
  /** Interleaved `[min, max, rms]` triplets across `bucketCount` columns for instant rendering. */
  peaks: Float32Array
  bucketCount: number
}

const DEFAULT_WAVEFORM_BUCKETS = 720
const MAX_DECODE_AUDIO_BYTES = 64 * 1024 * 1024

/**
 * Computes broadcast loudness & waveform peaks from a Web Audio `AudioBuffer`.
 * Uses 400 ms gating blocks approximating ITU-R BS.1770-4 integrated LUFS.
 */
export function summarizeAudioBuffer(
  buffer: AudioBuffer,
  buckets: number = DEFAULT_WAVEFORM_BUCKETS,
): DecodedAudioSummary {
  const sr = buffer.sampleRate || 48000
  const channels = Math.max(1, buffer.numberOfChannels)
  const len = buffer.length
  const ch0 = buffer.getChannelData(0)
  const ch1 = channels > 1 ? buffer.getChannelData(1) : ch0

  let peakLin = 0
  let sumSqTotal = 0

  // 1. Build waveform peak/RMS summary buckets
  const count = Math.max(64, Math.min(2048, buckets))
  const peaks = new Float32Array(count * 3)
  const samplesPerBucket = Math.max(1, len / count)

  for (let b = 0; b < count; b++) {
    const start = Math.floor(b * samplesPerBucket)
    const end = Math.min(len, Math.max(start + 1, Math.floor((b + 1) * samplesPerBucket)))
    const stride = Math.max(1, Math.floor((end - start) / 256))
    let lo = 0
    let hi = 0
    let sq = 0
    let n = 0
    for (let i = start; i < end; i += stride) {
      const s = channels > 1 ? 0.5 * (ch0[i] + ch1[i]) : ch0[i]
      if (s < lo) lo = s
      if (s > hi) hi = s
      sq += s * s
      n++
    }
    peaks[b * 3] = lo
    peaks[b * 3 + 1] = hi
    peaks[b * 3 + 2] = n > 0 ? Math.sqrt(sq / n) : 0
  }

  // 2. 400 ms BS.1770-style gated block loudness + exact sample peak
  const blockSamples = Math.max(1, Math.round(sr * 0.4))
  const hopSamples = Math.max(1, Math.round(sr * 0.1))
  const blockMeans: number[] = []

  // Simple 1-pole high-pass ~60 Hz pre-emphasis proxy for client-side K-weighting
  const rc = 1 / (2 * Math.PI * 60)
  const alphaHp = rc / (rc + 1 / sr)
  let prevX0 = 0
  let prevY0 = 0
  let prevX1 = 0
  let prevY1 = 0

  const sampleStride = len > 48000 * 60 ? 2 : 1
  const weightedSq = new Float32Array(Math.ceil(len / sampleStride))
  let wIdx = 0
  for (let i = 0; i < len; i += sampleStride) {
    const x0 = ch0[i]
    const x1 = ch1[i]
    const a0 = Math.abs(x0)
    const a1 = Math.abs(x1)
    if (a0 > peakLin) peakLin = a0
    if (a1 > peakLin) peakLin = a1
    sumSqTotal += 0.5 * (x0 * x0 + x1 * x1)

    const y0 = alphaHp * (prevY0 + x0 - prevX0)
    prevX0 = x0
    prevY0 = y0
    const y1 = alphaHp * (prevY1 + x1 - prevX1)
    prevX1 = x1
    prevY1 = y1
    // Stage-1 high-shelf proxy (~+1.6 dB broadband weighting)
    weightedSq[wIdx++] = (channels > 1 ? y0 * y0 + y1 * y1 : y0 * y0) * 1.42
  }

  const effBlock = Math.max(1, Math.round(blockSamples / sampleStride))
  const effHop = Math.max(1, Math.round(hopSamples / sampleStride))
  for (let pos = 0; pos + effBlock <= wIdx; pos += effHop) {
    let acc = 0
    for (let k = 0; k < effBlock; k++) acc += weightedSq[pos + k]
    const mean = acc / effBlock
    const lufs = mean > 1e-12 ? -0.691 + 10 * Math.log10(mean) : -99
    if (lufs > -70) blockMeans.push(mean)
  }

  let integratedLufs = -70
  if (blockMeans.length > 0) {
    const absMean = blockMeans.reduce((a, b) => a + b, 0) / blockMeans.length
    const relThresh = absMean * 0.1 // -10 LU relative gate
    const gated = blockMeans.filter((m) => m >= relThresh)
    const finalMean =
      gated.length > 0 ? gated.reduce((a, b) => a + b, 0) / gated.length : absMean
    integratedLufs = finalMean > 1e-12 ? -0.691 + 10 * Math.log10(finalMean) : -70
  }

  const peakDbfs = peakLin > 1e-9 ? 20 * Math.log10(peakLin) : -96
  const rmsAll = wIdx > 0 ? Math.sqrt(sumSqTotal / wIdx) : 0
  const rmsDbfs = rmsAll > 1e-9 ? 20 * Math.log10(rmsAll) : -96
  const crestDb = Math.max(0, peakDbfs - rmsDbfs)

  return {
    sampleRate: sr,
    channels,
    durationSec: buffer.duration || len / sr,
    peakDbfs,
    integratedLufs,
    crestDb,
    peaks,
    bucketCount: count,
  }
}

/** Fetches and decodes an audio URL with an upper memory guard so multi-hundred-MB files gracefully stream instead of spiking RAM. */
export async function decodeAudioSummaryFromUrl(
  src: string,
  signal?: AbortSignal,
): Promise<DecodedAudioSummary | null> {
  const resp = await fetch(src, { signal })
  if (!resp.ok) return null
  const contentLen = Number(resp.headers.get('content-length') || '0')
  if (contentLen > MAX_DECODE_AUDIO_BYTES) return null

  const arrayBuf = await resp.arrayBuffer()
  if (arrayBuf.byteLength > MAX_DECODE_AUDIO_BYTES) return null

  const AudioCtx =
    window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext
  if (!AudioCtx) return null
  const ctx = new AudioCtx()
  try {
    const decoded = await ctx.decodeAudioData(arrayBuf.slice(0))
    return summarizeAudioBuffer(decoded)
  } catch {
    return null
  } finally {
    void ctx.close().catch(() => {})
  }
}

export interface WaveformDrawOptions {
  summary: DecodedAudioSummary | null
  progress: number
  hoverFrac: number | null
  loopInFrac: number | null
  loopOutFrac: number | null
  loopEnabled: boolean
  zoom: number
}

/** Draws a crisp HiDPI 60/30/10 mirrored Peak + RMS waveform with playhead, hover cursor, and A/B loop overlay. */
export function drawWaveformCanvas(canvas: HTMLCanvasElement, opts: WaveformDrawOptions): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = canvas.getBoundingClientRect()
  const cssW = Math.max(120, Math.round(rect.width))
  const cssH = Math.max(80, Math.round(rect.height))
  if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
    canvas.width = Math.round(cssW * dpr)
    canvas.height = Math.round(cssH * dpr)
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.save()
  ctx.scale(dpr, dpr)

  const bg = readCssThemeToken('--bg', '#0a0a0b')
  const surface = readCssThemeToken('--surface', '#141417')
  const fg = readCssThemeToken('--fg', '#f5f5f6')
  const muted = readCssThemeToken('--muted', '#9ca3af')
  const border = readCssThemeToken('--border', '#27272a')
  const accent = readCssThemeToken('--accent', '#ea5829')

  ctx.fillStyle = bg
  ctx.fillRect(0, 0, cssW, cssH)

  const midY = cssH * 0.5
  const maxAmp = cssH * 0.42

  // Subtle horizontal reference grid (-6 dB / 0 dB center)
  ctx.strokeStyle = border
  ctx.lineWidth = 1
  ctx.globalAlpha = 0.55
  ctx.beginPath()
  ctx.moveTo(0, midY)
  ctx.lineTo(cssW, midY)
  ctx.moveTo(0, midY - maxAmp * 0.5)
  ctx.lineTo(cssW, midY - maxAmp * 0.5)
  ctx.moveTo(0, midY + maxAmp * 0.5)
  ctx.lineTo(cssW, midY + maxAmp * 0.5)
  ctx.stroke()
  ctx.globalAlpha = 1

  const zoom = Math.max(1, opts.zoom)
  const viewSpan = 1 / zoom
  const viewStart = Math.max(0, Math.min(1 - viewSpan, opts.progress - viewSpan * 0.5))
  const fracToX = (f: number) => ((f - viewStart) / viewSpan) * cssW

  // A/B Loop Region Shading
  if (opts.loopInFrac !== null && opts.loopOutFrac !== null && opts.loopOutFrac > opts.loopInFrac) {
    const x0 = Math.max(0, fracToX(opts.loopInFrac))
    const x1 = Math.min(cssW, fracToX(opts.loopOutFrac))
    if (x1 > x0) {
      ctx.fillStyle = accent
      ctx.globalAlpha = opts.loopEnabled ? 0.14 : 0.06
      ctx.fillRect(x0, 0, x1 - x0, cssH)
      ctx.globalAlpha = opts.loopEnabled ? 0.85 : 0.4
      ctx.fillRect(x0, 0, 1.5, cssH)
      ctx.fillRect(x1 - 1.5, 0, 1.5, cssH)
      ctx.globalAlpha = 1
    }
  }

  // Waveform Bars (Mirrored Peak Envelope + Inner RMS Body)
  if (opts.summary) {
    const { peaks, bucketCount } = opts.summary
    const barStep = 3
    const barWidth = 2
    for (let x = 0; x < cssW; x += barStep) {
      const frac = viewStart + (x / cssW) * viewSpan
      if (frac < 0 || frac > 1) continue
      const b = Math.min(bucketCount - 1, Math.floor(frac * bucketCount))
      const lo = peaks[b * 3]
      const hi = peaks[b * 3 + 1]
      const rms = peaks[b * 3 + 2]
      const peakH = Math.max(1.5, Math.max(Math.abs(lo), Math.abs(hi)) * maxAmp)
      const rmsH = Math.max(1, rms * maxAmp)
      const played = frac <= opts.progress

      ctx.fillStyle = played ? accent : muted
      ctx.globalAlpha = played ? 0.42 : 0.28
      ctx.fillRect(x, midY - peakH, barWidth, peakH * 2)

      ctx.fillStyle = played ? accent : fg
      ctx.globalAlpha = played ? 0.92 : 0.55
      ctx.fillRect(x, midY - rmsH, barWidth, rmsH * 2)
    }
    ctx.globalAlpha = 1
  } else {
    ctx.fillStyle = surface
    ctx.fillRect(16, midY - 1, cssW - 32, 2)
  }

  // Hover scrub crosshair
  if (opts.hoverFrac !== null) {
    const hx = fracToX(opts.hoverFrac)
    if (hx >= 0 && hx <= cssW) {
      ctx.strokeStyle = fg
      ctx.globalAlpha = 0.35
      ctx.lineWidth = 1
      ctx.beginPath()
      ctx.moveTo(hx, 0)
      ctx.lineTo(hx, cssH)
      ctx.stroke()
      ctx.globalAlpha = 1
    }
  }

  // Active Playhead
  const px = fracToX(opts.progress)
  if (px >= 0 && px <= cssW) {
    ctx.fillStyle = accent
    ctx.fillRect(px - 1, 0, 2, cssH)
    ctx.beginPath()
    ctx.arc(px, 6, 3.5, 0, Math.PI * 2)
    ctx.fill()
  }

  ctx.restore()
}

/** Draws live logarithmic 48-bar FFT Spectrum + right-hand Stereo Peak/RMS VU Meter in 60/30/10 theme tokens. */
export function drawSpectrumCanvas(
  canvas: HTMLCanvasElement,
  freqData: Uint8Array | null,
  timeData: Uint8Array | null,
  peakHoldRef: { current: number },
): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = canvas.getBoundingClientRect()
  const cssW = Math.max(120, Math.round(rect.width))
  const cssH = Math.max(72, Math.round(rect.height))
  if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
    canvas.width = Math.round(cssW * dpr)
    canvas.height = Math.round(cssH * dpr)
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.save()
  ctx.scale(dpr, dpr)

  const bg = readCssThemeToken('--bg', '#0a0a0b')
  const surface = readCssThemeToken('--surface', '#141417')
  const fg = readCssThemeToken('--fg', '#f5f5f6')
  const muted = readCssThemeToken('--muted', '#9ca3af')
  const border = readCssThemeToken('--border', '#27272a')
  const accent = readCssThemeToken('--accent', '#ea5829')

  ctx.fillStyle = bg
  ctx.fillRect(0, 0, cssW, cssH)

  const vuWidth = 26
  const specW = Math.max(60, cssW - vuWidth - 10)
  const padY = 8
  const usableH = cssH - padY * 2 - 12

  // Frequency grid lines
  ctx.strokeStyle = border
  ctx.globalAlpha = 0.45
  ctx.lineWidth = 1
  for (let g = 0; g <= 3; g++) {
    const gy = padY + (usableH * g) / 3
    ctx.beginPath()
    ctx.moveTo(0, gy)
    ctx.lineTo(specW, gy)
    ctx.stroke()
  }
  ctx.globalAlpha = 1

  // Logarithmic 48-band spectrum bars
  const bars = 48
  const gap = 2
  const barW = Math.max(2, (specW - gap * (bars - 1)) / bars)
  const binCount = freqData ? freqData.length : 0

  for (let i = 0; i < bars; i++) {
    let mag = 0
    if (freqData && binCount > 4) {
      const f0 = Math.pow(binCount, i / bars)
      const f1 = Math.pow(binCount, (i + 1) / bars)
      const b0 = Math.max(1, Math.min(binCount - 1, Math.floor(f0)))
      const b1 = Math.max(b0 + 1, Math.min(binCount, Math.ceil(f1)))
      let peak = 0
      for (let b = b0; b < b1; b++) {
        if (freqData[b] > peak) peak = freqData[b]
      }
      mag = peak / 255
    }
    const bh = Math.max(2, mag * usableH)
    const x = i * (barW + gap)
    const y = padY + usableH - bh
    ctx.fillStyle = mag > 0.72 ? accent : fg
    ctx.globalAlpha = mag > 0.72 ? 0.92 : 0.35 + mag * 0.5
    ctx.fillRect(x, y, barW, bh)
  }
  ctx.globalAlpha = 1

  // Frequency legend
  ctx.fillStyle = muted
  ctx.font = '10px ui-monospace, SFMono-Regular, Menlo, monospace'
  const labels: readonly [string, number][] = [
    ['60Hz', 4],
    ['250Hz', specW * 0.24],
    ['1kHz', specW * 0.5],
    ['4kHz', specW * 0.74],
    ['16k', specW - 22],
  ]
  for (const [text, lx] of labels) {
    ctx.fillText(text, lx, cssH - 4)
  }

  // Right-hand Live RMS/Peak VU Meter
  let rms = 0
  let peak = 0
  if (timeData && timeData.length > 0) {
    let sq = 0
    for (let i = 0; i < timeData.length; i++) {
      const v = (timeData[i] - 128) / 128
      const av = Math.abs(v)
      if (av > peak) peak = av
      sq += v * v
    }
    rms = Math.sqrt(sq / timeData.length)
  }
  peakHoldRef.current = Math.max(peak, peakHoldRef.current * 0.96)

  const vx = specW + 8
  ctx.fillStyle = surface
  ctx.fillRect(vx, padY, vuWidth - 4, usableH)
  ctx.strokeStyle = border
  ctx.strokeRect(vx, padY, vuWidth - 4, usableH)

  const meterH = Math.min(1, rms * 2.2) * usableH
  ctx.fillStyle = peak > 0.88 ? accent : fg
  ctx.globalAlpha = 0.82
  ctx.fillRect(vx + 2, padY + usableH - meterH, vuWidth - 8, meterH)
  ctx.globalAlpha = 1

  // Peak-hold hairline in Zenko accent
  if (peakHoldRef.current > 0.02) {
    const py = padY + usableH - Math.min(1, peakHoldRef.current) * usableH
    ctx.fillStyle = accent
    ctx.fillRect(vx + 1, py, vuWidth - 6, 2)
  }

  ctx.fillStyle = muted
  ctx.fillText('VU', vx + 4, cssH - 4)
  ctx.restore()
}
