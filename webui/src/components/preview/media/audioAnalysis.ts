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
  /** Pre-computed STFT spectrogram magnitudes in `[0..1]`, row-major `[col * specBins + bin]`. */
  spectrogram: Float32Array
  specCols: number
  specBins: number
}

const DEFAULT_WAVEFORM_BUCKETS = 720
const SPEC_FFT_SIZE = 256
const SPEC_COLS = 180
const SPEC_BINS = 36
const MAX_DECODE_AUDIO_BYTES = 64 * 1024 * 1024

/** Minimal pure-TS in-place Radix-2 Cooley-Tukey FFT for offline STFT spectrogram preview. */
function fftRadix2(re: Float32Array, im: Float32Array): void {
  const n = re.length
  let j = 0
  for (let i = 1; i < n; i += 1) {
    let bit = n >> 1
    while (j & bit) {
      j ^= bit
      bit >>= 1
    }
    j ^= bit
    if (i < j) {
      const tr = re[i]
      re[i] = re[j]
      re[j] = tr
      const ti = im[i]
      im[i] = im[j]
      im[j] = ti
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const ang = (-2 * Math.PI) / len
    const wLenRe = Math.cos(ang)
    const wLenIm = Math.sin(ang)
    for (let i = 0; i < n; i += len) {
      let wRe = 1
      let wIm = 0
      const half = len >> 1
      for (let k = 0; k < half; k += 1) {
        const uRe = re[i + k]
        const uIm = im[i + k]
        const vRe = re[i + k + half] * wRe - im[i + k + half] * wIm
        const vIm = re[i + k + half] * wIm + im[i + k + half] * wRe
        re[i + k] = uRe + vRe
        im[i + k] = uIm + vIm
        re[i + k + half] = uRe - vRe
        im[i + k + half] = uIm - vIm
        const nextWRe = wRe * wLenRe - wIm * wLenIm
        wIm = wRe * wLenIm + wIm * wLenRe
        wRe = nextWRe
      }
    }
  }
}

function buildOfflineSpectrogram(
  ch0: Float32Array,
  ch1: Float32Array,
  channels: number,
  len: number,
): Float32Array {
  const out = new Float32Array(SPEC_COLS * SPEC_BINS)
  if (len < SPEC_FFT_SIZE) return out
  const hann = new Float32Array(SPEC_FFT_SIZE)
  for (let i = 0; i < SPEC_FFT_SIZE; i += 1) {
    hann[i] = 0.5 * (1 - Math.cos((2 * Math.PI * i) / (SPEC_FFT_SIZE - 1)))
  }
  const re = new Float32Array(SPEC_FFT_SIZE)
  const im = new Float32Array(SPEC_FFT_SIZE)
  const half = SPEC_FFT_SIZE >> 1

  for (let col = 0; col < SPEC_COLS; col += 1) {
    const start = Math.min(len - SPEC_FFT_SIZE, Math.floor((col / SPEC_COLS) * len))
    for (let i = 0; i < SPEC_FFT_SIZE; i += 1) {
      const s = channels > 1 ? 0.5 * (ch0[start + i] + ch1[start + i]) : ch0[start + i]
      re[i] = s * hann[i]
      im[i] = 0
    }
    fftRadix2(re, im)
    for (let b = 0; b < SPEC_BINS; b += 1) {
      const k0 = Math.max(1, Math.floor(Math.pow(half, b / SPEC_BINS)))
      const k1 = Math.max(k0 + 1, Math.min(half, Math.ceil(Math.pow(half, (b + 1) / SPEC_BINS))))
      let peak = 0
      for (let k = k0; k < k1; k += 1) {
        const m = Math.hypot(re[k], im[k]) / half
        if (m > peak) peak = m
      }
      const db = peak > 1e-6 ? 20 * Math.log10(peak) : -72
      out[col * SPEC_BINS + b] = Math.max(0, Math.min(1, (db + 66) / 60))
    }
  }
  return out
}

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

  const spectrogram = buildOfflineSpectrogram(ch0, ch1, channels, len)

  return {
    sampleRate: sr,
    channels,
    durationSec: buffer.duration || len / sr,
    peakDbfs,
    integratedLufs,
    crestDb,
    peaks,
    bucketCount: count,
    spectrogram,
    specCols: SPEC_COLS,
    specBins: SPEC_BINS,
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

function parseHexColorRgb(hex: string, fallback: [number, number, number]): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '')
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16)
    const g = parseInt(clean[1] + clean[1], 16)
    const b = parseInt(clean[2] + clean[2], 16)
    return Number.isFinite(r + g + b) ? [r, g, b] : fallback
  }
  if (clean.length >= 6) {
    const r = parseInt(clean.slice(0, 2), 16)
    const g = parseInt(clean.slice(2, 4), 16)
    const b = parseInt(clean.slice(4, 6), 16)
    return Number.isFinite(r + g + b) ? [r, g, b] : fallback
  }
  return fallback
}

/**
 * Renders a 60/30/10 theme-aligned Time-Frequency STFT Spectrogram (`var(--bg)` -> `var(--fg)` -> `var(--accent)`)
 * with playhead, hover cursor, zoom window, and A/B loop overlay.
 */
export function drawSpectrogramCanvas(canvas: HTMLCanvasElement, opts: WaveformDrawOptions): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = canvas.getBoundingClientRect()
  const cssW = Math.max(120, Math.round(rect.width))
  const cssH = Math.max(84, Math.round(rect.height))
  if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
    canvas.width = Math.round(cssW * dpr)
    canvas.height = Math.round(cssH * dpr)
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.save()
  ctx.scale(dpr, dpr)

  const bg = readCssThemeToken('--bg', '#0a0a0b')
  const fg = readCssThemeToken('--fg', '#f5f5f6')
  const muted = readCssThemeToken('--muted', '#9ca3af')
  const accent = readCssThemeToken('--accent', '#ea5829')

  const [bgR, bgG, bgB] = parseHexColorRgb(bg, [10, 10, 11])
  const [fgR, fgG, fgB] = parseHexColorRgb(fg, [245, 245, 246])
  const [acR, acG, acB] = parseHexColorRgb(accent, [234, 88, 41])

  ctx.fillStyle = bg
  ctx.fillRect(0, 0, cssW, cssH)

  const zoom = Math.max(1, opts.zoom)
  const viewSpan = 1 / zoom
  const viewStart = Math.max(0, Math.min(1 - viewSpan, opts.progress - viewSpan * 0.5))
  const fracToX = (f: number) => ((f - viewStart) / viewSpan) * cssW

  if (opts.summary && opts.summary.specCols > 0 && opts.summary.specBins > 0) {
    const { spectrogram, specCols, specBins } = opts.summary
    const colStart = Math.floor(viewStart * specCols)
    const colEnd = Math.min(specCols, Math.ceil((viewStart + viewSpan) * specCols))
    const visibleCols = Math.max(1, colEnd - colStart)
    const cellW = Math.ceil(cssW / visibleCols) + 0.5
    const cellH = cssH / specBins

    for (let c = colStart; c < colEnd; c += 1) {
      const x = ((c - colStart) / visibleCols) * cssW
      const base = c * specBins
      for (let b = 0; b < specBins; b += 1) {
        const v = spectrogram[base + b]
        if (v < 0.04) continue
        let r: number
        let g: number
        let bl: number
        if (v < 0.58) {
          const t = v / 0.58
          r = Math.round(bgR + (fgR - bgR) * t * 0.55)
          g = Math.round(bgG + (fgG - bgG) * t * 0.55)
          bl = Math.round(bgB + (fgB - bgB) * t * 0.55)
        } else {
          const t = (v - 0.58) / 0.42
          r = Math.round(bgR * 0.45 + fgR * 0.55 * (1 - t) + acR * t)
          g = Math.round(bgG * 0.45 + fgG * 0.55 * (1 - t) + acG * t)
          bl = Math.round(bgB * 0.45 + fgB * 0.55 * (1 - t) + acB * t)
        }
        ctx.fillStyle = `rgb(${r},${g},${bl})`
        const y = cssH - (b + 1) * cellH
        ctx.fillRect(x, y, cellW, cellH + 0.5)
      }
    }
  }

  // Frequency axis reference markers
  ctx.fillStyle = muted
  ctx.font = '9.5px ui-monospace, SFMono-Regular, Menlo, monospace'
  ctx.fillText('12kHz', 5, 11)
  ctx.fillText('2kHz', 5, cssH * 0.5 + 3)
  ctx.fillText('120Hz', 5, cssH - 5)

  // A/B Loop Region markers
  if (opts.loopInFrac !== null && opts.loopOutFrac !== null && opts.loopOutFrac > opts.loopInFrac) {
    const x0 = Math.max(0, fracToX(opts.loopInFrac))
    const x1 = Math.min(cssW, fracToX(opts.loopOutFrac))
    if (x1 > x0) {
      ctx.fillStyle = accent
      ctx.globalAlpha = opts.loopEnabled ? 0.14 : 0.06
      ctx.fillRect(x0, 0, x1 - x0, cssH)
      ctx.globalAlpha = 0.8
      ctx.fillRect(x0, 0, 1.5, cssH)
      ctx.fillRect(x1 - 1.5, 0, 1.5, cssH)
      ctx.globalAlpha = 1
    }
  }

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

  const px = fracToX(opts.progress)
  if (px >= 0 && px <= cssW) {
    ctx.fillStyle = accent
    ctx.fillRect(px - 1, 0, 2, cssH)
  }
  ctx.restore()
}

/**
 * Renders a broadcast Stereo Phase Goniometer (M/S Lissajous vectorscope) + Pearson Phase
 * Correlation Meter (`-1 .. 0 .. +1`) in strict 60/30/10 theme tokens.
 */
export function drawPhaseGoniometerCanvas(
  canvas: HTMLCanvasElement,
  leftData: Float32Array | null,
  rightData: Float32Array | null,
  corrRef: { current: number },
): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const rect = canvas.getBoundingClientRect()
  const cssW = Math.max(120, Math.round(rect.width))
  const cssH = Math.max(96, Math.round(rect.height))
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

  const meterH = 18
  const plotH = cssH - meterH - 6
  const cx = cssW * 0.5
  const cy = plotH * 0.5 + 2
  const rad = Math.min(cssW * 0.42, plotH * 0.44)

  // Calibrated M/S Goniometer graticule
  ctx.strokeStyle = border
  ctx.lineWidth = 1
  ctx.globalAlpha = 0.65
  ctx.beginPath()
  ctx.arc(cx, cy, rad, 0, Math.PI * 2)
  ctx.stroke()
  // L (+45°) and R (-45°) diagonals + M (vertical) & S (horizontal) axes
  const diag = rad * Math.SQRT1_2
  ctx.beginPath()
  ctx.moveTo(cx, cy - rad)
  ctx.lineTo(cx, cy + rad)
  ctx.moveTo(cx - rad, cy)
  ctx.lineTo(cx + rad, cy)
  ctx.moveTo(cx - diag, cy - diag)
  ctx.lineTo(cx + diag, cy + diag)
  ctx.moveTo(cx + diag, cy - diag)
  ctx.lineTo(cx - diag, cy + diag)
  ctx.stroke()
  ctx.globalAlpha = 1

  ctx.fillStyle = muted
  ctx.font = '9.5px ui-monospace, SFMono-Regular, Menlo, monospace'
  ctx.fillText('M', cx - 3, cy - rad + 10)
  ctx.fillText('L', cx - diag - 9, cy - diag + 4)
  ctx.fillText('R', cx + diag + 3, cy - diag + 4)

  // Compute Pearson stereo phase correlation + Lissajous points
  let sumLR = 0
  let sumLL = 0
  let sumRR = 0
  if (leftData && rightData && leftData.length > 0) {
    const n = Math.min(leftData.length, rightData.length)
    const step = Math.max(1, Math.floor(n / 512))
    ctx.fillStyle = accent
    ctx.globalAlpha = 0.72
    for (let i = 0; i < n; i += step) {
      const l = leftData[i]
      const r = rightData[i]
      sumLR += l * r
      sumLL += l * l
      sumRR += r * r
      const side = (r - l) * Math.SQRT1_2
      const mid = (l + r) * Math.SQRT1_2
      const px = cx + Math.max(-1, Math.min(1, side * 1.45)) * rad
      const py = cy - Math.max(-1, Math.min(1, mid * 1.45)) * rad
      ctx.fillRect(px - 0.9, py - 0.9, 1.8, 1.8)
    }
    ctx.globalAlpha = 1
  }

  const denom = Math.sqrt(sumLL * sumRR)
  const instCorr = denom > 1e-6 ? Math.max(-1, Math.min(1, sumLR / denom)) : 0
  corrRef.current = denom > 1e-6 ? corrRef.current * 0.72 + instCorr * 0.28 : corrRef.current * 0.9

  // Bottom Phase Correlation Meter (`-1 .. 0 .. +1`)
  const barX = 28
  const barW = Math.max(40, cssW - 56)
  const barY = cssH - 13
  ctx.fillStyle = surface
  ctx.fillRect(barX, barY, barW, 6)
  ctx.strokeStyle = border
  ctx.strokeRect(barX, barY, barW, 6)

  const midX = barX + barW * 0.5
  const fillW = (corrRef.current * 0.5) * barW
  ctx.fillStyle = corrRef.current < 0 ? accent : fg
  ctx.globalAlpha = corrRef.current < 0 ? 0.92 : 0.78
  if (fillW >= 0) {
    ctx.fillRect(midX, barY + 1, fillW, 4)
  } else {
    ctx.fillRect(midX + fillW, barY + 1, -fillW, 4)
  }
  ctx.globalAlpha = 1

  ctx.fillStyle = muted
  ctx.fillText('-1', 8, barY + 6)
  ctx.fillText('+1', barX + barW + 5, barY + 6)
  ctx.fillText(`r ${corrRef.current >= 0 ? '+' : ''}${corrRef.current.toFixed(2)}`, cssW - 58, 12)
  ctx.restore()
}

/**
 * Compact dual-channel horizontal stereo audio meter bar for Video Studio Inspector transport.
 */
export function drawMiniAudioStripCanvas(
  canvas: HTMLCanvasElement,
  levelL: number,
  levelR: number,
  peakHold: number,
): void {
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const cssW = canvas.clientWidth || 72
  const cssH = canvas.clientHeight || 16
  if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
    canvas.width = Math.round(cssW * dpr)
    canvas.height = Math.round(cssH * dpr)
  }
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.save()
  ctx.scale(dpr, dpr)

  const bg = readCssThemeToken('--bg', '#0a0a0b')
  const fg = readCssThemeToken('--fg', '#f5f5f6')
  const border = readCssThemeToken('--border', '#27272a')
  const accent = readCssThemeToken('--accent', '#ea5829')

  ctx.fillStyle = bg
  ctx.fillRect(0, 0, cssW, cssH)
  ctx.strokeStyle = border
  ctx.strokeRect(0.5, 0.5, cssW - 1, cssH - 1)

  const innerW = cssW - 4
  const drawTrack = (lvl: number, y: number) => {
    const w = Math.max(0, Math.min(1, lvl * 2.2)) * innerW
    ctx.fillStyle = lvl > 0.85 ? accent : fg
    ctx.globalAlpha = lvl > 0.85 ? 0.95 : 0.72
    ctx.fillRect(2, y, w, 4)
  }
  drawTrack(levelL, 3)
  drawTrack(levelR, 9)
  ctx.globalAlpha = 1

  if (peakHold > 0.02) {
    const px = 2 + Math.min(1, peakHold * 2.2) * innerW
    ctx.fillStyle = accent
    ctx.fillRect(Math.min(cssW - 3, px), 2, 1.5, cssH - 4)
  }
  ctx.restore()
}
