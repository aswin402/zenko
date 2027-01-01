//! Pure-Rust DSP feature extraction for `anandh8x/ATD-Nano`:
//! - Exact 80-bin Slaney Whisper-style log-mel spectrogram over trailing 8.0 s (`[80, 800]`).
//! - Exact 16 causal prosody & pitch features over trailing 2.0 s using 400-pt + 1024-pt FFTs.

use std::f32::consts::TAU;
use std::sync::OnceLock;
use zenko_core::{
    VOICE_ATD_NANO_HOP_SAMPLES, VOICE_ATD_NANO_MEL_BINS, VOICE_ATD_NANO_MEL_FRAMES,
    VOICE_ATD_NANO_MEL_WINDOW_SAMPLES, VOICE_ATD_NANO_N_FFT, VOICE_ATD_NANO_PROSODY_DIM,
    VOICE_ATD_NANO_PROSODY_NFFT, VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES, VOICE_ATD_NANO_SAMPLE_RATE,
};

const MEL_N_FREQS: usize = VOICE_ATD_NANO_N_FFT / 2 + 1; // 201
const PROSODY_LAG_MIN: usize = 40;
const PROSODY_LAG_MAX: usize = 214;


struct AtdDspTables {
    hann400: [f32; VOICE_ATD_NANO_N_FFT],
    dft25_cos: [[f32; 25]; 13],
    dft25_sin: [[f32; 25]; 13],
    tw400_re: [[f32; 25]; 16],
    tw400_im: [[f32; 25]; 16],
    tw16_re: [f32; 8],
    tw16_im: [f32; 8],
    tw1024_re: [f32; VOICE_ATD_NANO_PROSODY_NFFT / 2],
    tw1024_im: [f32; VOICE_ATD_NANO_PROSODY_NFFT / 2],
    mel_filters: Vec<f32>,          // [80 * 201]
    mel_spans: Vec<(usize, usize)>, // non-zero bin span per mel band
    freqs400: [f32; MEL_N_FREQS],
    low_freq_bins: usize, // bins strictly < 500 Hz
}

fn hz_to_mel_slaney(f: f64) -> f64 {
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = 15.0;
    let logstep = 27.0 / 6.4_f64.ln();
    if f >= MIN_LOG_HZ {
        MIN_LOG_MEL + (f.max(1e-10) / MIN_LOG_HZ).ln() * logstep
    } else {
        3.0 * f / 200.0
    }
}

fn mel_to_hz_slaney(m: f64) -> f64 {
    const MIN_LOG_HZ: f64 = 1000.0;
    const MIN_LOG_MEL: f64 = 15.0;
    let logstep = 6.4_f64.ln() / 27.0;
    if m >= MIN_LOG_MEL {
        MIN_LOG_HZ * (logstep * (m - MIN_LOG_MEL)).exp()
    } else {
        200.0 * m / 3.0
    }
}

fn build_slaney_mel_filters() -> (Vec<f32>, Vec<(usize, usize)>) {
    let sr = VOICE_ATD_NANO_SAMPLE_RATE as f64;
    let n_mels = VOICE_ATD_NANO_MEL_BINS;
    let mut fft_freqs = [0.0_f64; MEL_N_FREQS];
    for (k, slot) in fft_freqs.iter_mut().enumerate() {
        *slot = (k as f64) * (sr * 0.5) / ((MEL_N_FREQS - 1) as f64);
    }
    let mel_lo = hz_to_mel_slaney(0.0);
    let mel_hi = hz_to_mel_slaney(sr * 0.5);
    let mut filter_freqs = vec![0.0_f64; n_mels + 2];
    for (i, slot) in filter_freqs.iter_mut().enumerate() {
        let m = mel_lo + (mel_hi - mel_lo) * (i as f64) / ((n_mels + 1) as f64);
        *slot = mel_to_hz_slaney(m);
    }
    let mut fb = vec![0.0_f32; n_mels * MEL_N_FREQS];
    let mut spans = Vec::with_capacity(n_mels);
    for m in 0..n_mels {
        let f_left = filter_freqs[m];
        let f_center = filter_freqs[m + 1];
        let f_right = filter_freqs[m + 2];
        let d_left = (f_center - f_left).max(1e-12);
        let d_right = (f_right - f_center).max(1e-12);
        let enorm = 2.0 / (f_right - f_left).max(1e-12);
        let mut first = MEL_N_FREQS;
        let mut last = 0usize;
        for (k, &f) in fft_freqs.iter().enumerate() {
            let lower = (f - f_left) / d_left;
            let upper = (f_right - f) / d_right;
            let w = lower.min(upper).max(0.0) * enorm;
            if w > 0.0 {
                fb[m * MEL_N_FREQS + k] = w as f32;
                if first == MEL_N_FREQS {
                    first = k;
                }
                last = k + 1;
            }
        }
        if first == MEL_N_FREQS {
            spans.push((0, 0));
        } else {
            spans.push((first, last));
        }
    }
    (fb, spans)
}

fn dsp_tables() -> &'static AtdDspTables {
    static TABLES: OnceLock<AtdDspTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut hann400 = [0.0_f32; VOICE_ATD_NANO_N_FFT];
        for (i, slot) in hann400.iter_mut().enumerate() {
            *slot = 0.5 - 0.5 * (TAU * (i as f32) / (VOICE_ATD_NANO_N_FFT as f32)).cos();
        }
        let mut dft25_cos = [[0.0_f32; 25]; 13];
        let mut dft25_sin = [[0.0_f32; 25]; 13];
        for k2 in 0..13 {
            for n2 in 0..25 {
                let ang = TAU * ((k2 * n2) as f32) / 25.0;
                dft25_cos[k2][n2] = ang.cos();
                dft25_sin[k2][n2] = -ang.sin();
            }
        }
        let mut tw400_re = [[0.0_f32; 25]; 16];
        let mut tw400_im = [[0.0_f32; 25]; 16];
        for n1 in 0..16 {
            for k2 in 0..25 {
                let ang = TAU * ((n1 * k2) as f32) / 400.0;
                tw400_re[n1][k2] = ang.cos();
                tw400_im[n1][k2] = -ang.sin();
            }
        }
        let mut tw16_re = [0.0_f32; 8];
        let mut tw16_im = [0.0_f32; 8];
        for k in 0..8 {
            let ang = TAU * (k as f32) / 16.0;
            tw16_re[k] = ang.cos();
            tw16_im[k] = -ang.sin();
        }
        let mut tw1024_re = [0.0_f32; VOICE_ATD_NANO_PROSODY_NFFT / 2];
        let mut tw1024_im = [0.0_f32; VOICE_ATD_NANO_PROSODY_NFFT / 2];
        for k in 0..(VOICE_ATD_NANO_PROSODY_NFFT / 2) {
            let ang = TAU * (k as f32) / (VOICE_ATD_NANO_PROSODY_NFFT as f32);
            tw1024_re[k] = ang.cos();
            tw1024_im[k] = -ang.sin();
        }
        let (mel_filters, mel_spans) = build_slaney_mel_filters();
        let mut freqs400 = [0.0_f32; MEL_N_FREQS];
        let mut low_freq_bins = 0usize;
        for (k, slot) in freqs400.iter_mut().enumerate() {
            let f = (k as f32) * (VOICE_ATD_NANO_SAMPLE_RATE as f32)
                / (VOICE_ATD_NANO_N_FFT as f32);
            *slot = f;
            if f < 500.0 {
                low_freq_bins = k + 1;
            }
        }
        AtdDspTables {
            hann400,
            dft25_cos,
            dft25_sin,
            tw400_re,
            tw400_im,
            tw16_re,
            tw16_im,
            tw1024_re,
            tw1024_im,
            mel_filters,
            mel_spans,
            freqs400,
            low_freq_bins,
        }
    })
}

#[inline]
fn fft16_inplace(re: &mut [f32; 16], im: &mut [f32; 16], tw_re: &[f32; 8], tw_im: &[f32; 8]) {
    const BITREV: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
    let mut r = [0.0_f32; 16];
    let mut m = [0.0_f32; 16];
    for (dst, &src) in BITREV.iter().enumerate() {
        r[dst] = re[src];
        m[dst] = im[src];
    }
    for (half, step) in [(1usize, 8usize), (2, 4), (4, 2), (8, 1)] {
        let len = half * 2;
        let mut base = 0usize;
        while base < 16 {
            for j in 0..half {
                let wr = tw_re[j * step];
                let wi = tw_im[j * step];
                let i0 = base + j;
                let i1 = i0 + half;
                let tr = wr * r[i1] - wi * m[i1];
                let ti = wr * m[i1] + wi * r[i1];
                r[i1] = r[i0] - tr;
                m[i1] = m[i0] - ti;
                r[i0] += tr;
                m[i0] += ti;
            }
            base += len;
        }
    }
    *re = r;
    *im = m;
}

/// Computes exact one-sided `|rfft(frame, 400)|^2` matching `numpy.fft.rfft` (NO factor of 2).
fn fft400_power_onesided(frame: &[f32; VOICE_ATD_NANO_N_FFT], power_out: &mut [f32; MEL_N_FREQS]) {
    let t = dsp_tables();
    let mut mid_re = [[0.0_f32; 25]; 16];
    let mut mid_im = [[0.0_f32; 25]; 16];

    for n1 in 0..16 {
        let mut col = [0.0_f32; 25];
        for n2 in 0..25 {
            col[n2] = frame[16 * n2 + n1];
        }
        let mut sum0 = 0.0_f32;
        for &v in &col {
            sum0 += v;
        }
        mid_re[n1][0] = sum0;
        mid_im[n1][0] = 0.0;

        for k2 in 1..13 {
            let cos_row = &t.dft25_cos[k2];
            let sin_row = &t.dft25_sin[k2];
            let mut sr = 0.0_f32;
            let mut si = 0.0_f32;
            for n2 in 0..25 {
                let x = col[n2];
                sr += x * cos_row[n2];
                si += x * sin_row[n2];
            }
            let mirror = 25 - k2;
            let wr = t.tw400_re[n1][k2];
            let wi = t.tw400_im[n1][k2];
            mid_re[n1][k2] = sr * wr - si * wi;
            mid_im[n1][k2] = sr * wi + si * wr;

            let mwr = t.tw400_re[n1][mirror];
            let mwi = t.tw400_im[n1][mirror];
            mid_re[n1][mirror] = sr * mwr + si * mwi;
            mid_im[n1][mirror] = sr * mwi - si * mwr;
        }
    }

    for k2 in 0..25 {
        let mut col_re = [0.0_f32; 16];
        let mut col_im = [0.0_f32; 16];
        for n1 in 0..16 {
            col_re[n1] = mid_re[n1][k2];
            col_im[n1] = mid_im[n1][k2];
        }
        fft16_inplace(&mut col_re, &mut col_im, &t.tw16_re, &t.tw16_im);
        for k1 in 0..16 {
            let k = k2 + 25 * k1;
            if k < MEL_N_FREQS {
                power_out[k] = col_re[k1] * col_re[k1] + col_im[k1] * col_im[k1];
            }
        }
    }
}

/// In-place 1024-point radix-2 FFT (forward or inverse).
fn fft1024_inplace(re: &mut [f32; VOICE_ATD_NANO_PROSODY_NFFT], im: &mut [f32; VOICE_ATD_NANO_PROSODY_NFFT], inverse: bool) {
    let t = dsp_tables();
    let n = VOICE_ATD_NANO_PROSODY_NFFT;
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let step = n / len;
        let mut base = 0usize;
        while base < n {
            for k in 0..half {
                let wr = t.tw1024_re[k * step];
                let wi = match inverse {
                    true => -t.tw1024_im[k * step],
                    false => t.tw1024_im[k * step],
                };
                let i0 = base + k;
                let i1 = i0 + half;
                let tr = wr * re[i1] - wi * im[i1];
                let ti = wr * im[i1] + wi * re[i1];
                re[i1] = re[i0] - tr;
                im[i1] = im[i0] - ti;
                re[i0] += tr;
                im[i0] += ti;
            }
            base += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv_n = 1.0_f32 / (n as f32);
        for v in re.iter_mut() {
            *v *= inv_n;
        }
        for v in im.iter_mut() {
            *v *= inv_n;
        }
    }
}

/// Computes ATD-Nano's `[80, 800]` log-mel tensor matching `features.py::smart_turn_log_mel`.
pub fn compute_smart_turn_log_mel(pcm_window: &[f32]) -> Vec<f32> {
    let t = dsp_tables();
    let win_len = VOICE_ATD_NANO_MEL_WINDOW_SAMPLES;
    let pad = VOICE_ATD_NANO_N_FFT / 2; // 200

    // Left-pad or tail-slice to exact 128,000 samples
    let mut x = vec![0.0_f32; win_len];
    if pcm_window.len() >= win_len {
        let start = pcm_window.len() - win_len;
        x.copy_from_slice(&pcm_window[start..]);
    } else if !pcm_window.is_empty() {
        let dst_start = win_len - pcm_window.len();
        x[dst_start..].copy_from_slice(pcm_window);
    }

    // Zero-mean, unit-variance normalization
    let mut sum = 0.0_f64;
    for &v in &x {
        sum += v as f64;
    }
    let mean = (sum / (win_len as f64)) as f32;
    let mut var_sum = 0.0_f64;
    for &v in &x {
        let d = (v - mean) as f64;
        var_sum += d * d;
    }
    let inv_std = 1.0_f32 / (((var_sum / (win_len as f64)) as f32) + 1e-7_f32).sqrt();
    for v in &mut x {
        *v = (*v - mean) * inv_std;
    }

    // Reflect pad by 200 samples on both sides
    let mut padded = vec![0.0_f32; win_len + 2 * pad];
    padded[pad..pad + win_len].copy_from_slice(&x);
    for i in 0..pad {
        padded[pad - 1 - i] = x[i + 1];
        padded[pad + win_len + i] = x[win_len - 2 - i];
    }

    let n_mels = VOICE_ATD_NANO_MEL_BINS;
    let n_frames = VOICE_ATD_NANO_MEL_FRAMES;
    let mut mel_out = vec![0.0_f32; n_mels * n_frames];
    let mut frame_buf = [0.0_f32; VOICE_ATD_NANO_N_FFT];
    let mut power = [0.0_f32; MEL_N_FREQS];
    let mut max_log = f32::NEG_INFINITY;

    for f in 0..n_frames {
        let off = f * VOICE_ATD_NANO_HOP_SAMPLES;
        for j in 0..VOICE_ATD_NANO_N_FFT {
            frame_buf[j] = padded[off + j] * t.hann400[j];
        }
        fft400_power_onesided(&frame_buf, &mut power);

        for m in 0..n_mels {
            let (s, e) = t.mel_spans[m];
            let filt_row = &t.mel_filters[m * MEL_N_FREQS..];
            let mut acc = 0.0_f32;
            for k in s..e {
                acc += filt_row[k] * power[k];
            }
            let log_v = acc.max(1e-10_f32).log10();
            if log_v > max_log {
                max_log = log_v;
            }
            mel_out[m * n_frames + f] = log_v;
        }
    }

    let floor_v = max_log - 8.0_f32;
    for v in &mut mel_out {
        *v = (v.max(floor_v) + 4.0_f32) * 0.25_f32;
    }
    mel_out
}

fn percentile_linear(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let pos = (p / 100.0).clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    let frac = pos - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Computes ATD-Nano's 16 causal prosody features matching `prosody.py::compute_prosody_tick`.
pub fn compute_prosody_tick(pcm_window: &[f32]) -> [f32; VOICE_ATD_NANO_PROSODY_DIM] {
    let t = dsp_tables();
    let win_samples = VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES;
    let win = VOICE_ATD_NANO_N_FFT;
    let hop = VOICE_ATD_NANO_HOP_SAMPLES;

    let mut w = vec![0.0_f32; win_samples];
    if pcm_window.len() >= win_samples {
        let s = pcm_window.len() - win_samples;
        w.copy_from_slice(&pcm_window[s..]);
    } else if !pcm_window.is_empty() {
        let dst = win_samples - pcm_window.len();
        w[dst..].copy_from_slice(pcm_window);
    }

    let n_frames = 1 + (win_samples - win) / hop; // 198
    let base_start = win_samples - n_frames * hop - (win - hop);

    let mut f0_rel = vec![0.0_f64; n_frames];
    let mut vstr = vec![0.0_f64; n_frames];
    let mut rms = vec![0.0_f64; n_frames];
    let mut loge = vec![0.0_f64; n_frames];
    let mut centroids = vec![0.0_f64; n_frames];
    let mut low_ratios = vec![0.5_f64; n_frames];

    let mut frame_buf = [0.0_f32; VOICE_ATD_NANO_N_FFT];
    let mut power = [0.0_f32; MEL_N_FREQS];
    let mut ac_re = [0.0_f32; VOICE_ATD_NANO_PROSODY_NFFT];
    let mut ac_im = [0.0_f32; VOICE_ATD_NANO_PROSODY_NFFT];

    for f in 0..n_frames {
        let start = base_start + f * hop;
        let slice = &w[start..start + win];
        let mut sq_sum = 0.0_f64;
        ac_re.fill(0.0);
        ac_im.fill(0.0);
        for j in 0..win {
            let s = slice[j];
            sq_sum += (s as f64) * (s as f64);
            let ws = s * t.hann400[j];
            frame_buf[j] = ws;
            ac_re[j] = ws;
        }
        let r = (sq_sum / (win as f64)).sqrt();
        rms[f] = r;
        loge[f] = (r + 1e-6).log10().clamp(-6.0, 0.5);

        fft400_power_onesided(&frame_buf, &mut power);
        let mut p_total = 0.0_f64;
        let mut p_weighted = 0.0_f64;
        let mut p_low = 0.0_f64;
        for k in 0..MEL_N_FREQS {
            let pk = power[k] as f64;
            p_total += pk;
            p_weighted += pk * (t.freqs400[k] as f64);
            if k < t.low_freq_bins {
                p_low += pk;
            }
        }
        centroids[f] = p_weighted / (p_total + 1e-12);
        low_ratios[f] = p_low / (p_total + 1e-12);

        // 1024-pt FFT autocorrelation for F0 + voicing strength
        fft1024_inplace(&mut ac_re, &mut ac_im, false);
        for k in 0..VOICE_ATD_NANO_PROSODY_NFFT {
            ac_re[k] = ac_re[k] * ac_re[k] + ac_im[k] * ac_im[k];
            ac_im[k] = 0.0;
        }
        fft1024_inplace(&mut ac_re, &mut ac_im, true);
        let ac0 = (ac_re[0] as f64) + 1e-9;
        let mut best_lag = PROSODY_LAG_MIN;
        let mut best_corr = f64::NEG_INFINITY;
        for lag in PROSODY_LAG_MIN..PROSODY_LAG_MAX {
            let corr = ((ac_re[lag] as f64) / ac0) * ((win as f64) / ((win - lag) as f64));
            if corr > best_corr {
                best_corr = corr;
                best_lag = lag;
            }
        }
        let f0 = (VOICE_ATD_NANO_SAMPLE_RATE as f64) / (best_lag as f64);
        f0_rel[f] = (f0.max(50.0) / 150.0).log2();
        vstr[f] = best_corr;
    }

    let rms_thresh = (percentile_linear(&rms, 25.0) * 2.0).max(2e-4);
    let mut act = vec![false; n_frames];
    let mut voiced = vec![false; n_frames];
    for f in 0..n_frames {
        let is_act = rms[f] > 0.003 && rms[f] > rms_thresh;
        act[f] = is_act;
        voiced[f] = is_act && vstr[f] >= 0.45;
    }

    let last32_s = n_frames.saturating_sub(32);
    let prev32_s = n_frames.saturating_sub(64);
    let prev48_s = n_frames.saturating_sub(48);
    let prev16_e = n_frames.saturating_sub(16);

    let mean_masked = |vals: &[f64], mask: &[bool]| -> Option<f64> {
        let mut sum = 0.0;
        let mut cnt = 0usize;
        for (&v, &m) in vals.iter().zip(mask.iter()) {
            if m {
                sum += v;
                cnt += 1;
            }
        }
        (cnt > 0).then(|| sum / (cnt as f64))
    };

    let f0_now_opt = mean_masked(&f0_rel[last32_s..], &voiced[last32_s..]);
    let f0_m_now = f0_now_opt.unwrap_or(0.0);
    let f0_prev_opt = mean_masked(&f0_rel[prev48_s..prev16_e], &voiced[prev48_s..prev16_e]);
    let f0_m_prev = f0_prev_opt.unwrap_or(f0_m_now);
    let f0_slope = match (f0_now_opt.is_some(), f0_prev_opt.is_some()) {
        (true, true) => f0_m_now - f0_m_prev,
        _ => 0.0,
    };

    let f0_48: Vec<f64> = f0_rel[prev48_s..]
        .iter()
        .zip(voiced[prev48_s..].iter())
        .filter_map(|(&v, &m)| m.then_some(v))
        .collect();
    let f0_std = if f0_48.len() >= 2 {
        let m = f0_48.iter().sum::<f64>() / (f0_48.len() as f64);
        let var = f0_48.iter().map(|&v| (v - m) * (v - m)).sum::<f64>() / (f0_48.len() as f64);
        var.sqrt()
    } else {
        0.0
    };

    let f0_all_v: Vec<f64> = f0_rel
        .iter()
        .zip(voiced.iter())
        .filter_map(|(&v, &m)| m.then_some(v))
        .collect();
    let f0_end_dir = if f0_all_v.len() >= 6 {
        let tail = &f0_all_v[f0_all_v.len() - 3..];
        let tail_mean = tail.iter().sum::<f64>() / 3.0;
        let mid_start = f0_all_v.len().saturating_sub(8);
        let mid_end = f0_all_v.len() - 3;
        let mid_slice = &f0_all_v[mid_start..mid_end];
        let mid_tail = &mid_slice[mid_slice.len().saturating_sub(3)..];
        let mid_mean = mid_tail.iter().sum::<f64>() / (mid_tail.len().max(1) as f64);
        tail_mean - mid_mean
    } else {
        0.0
    };

    let run_act = act.iter().rev().take_while(|&&v| v).count();
    let run_sil = act.iter().rev().take_while(|&&v| !v).count();

    let mut cent_sum = 0.0;
    let mut low_sum = 0.0;
    let mut act_cnt = 0usize;
    for f in last32_s..n_frames {
        if act[f] {
            cent_sum += centroids[f];
            low_sum += low_ratios[f];
            act_cnt += 1;
        }
    }
    let (cent, low_r) = match act_cnt > 0 {
        true => ((cent_sum / (act_cnt as f64)) / 4000.0, low_sum / (act_cnt as f64)),
        false => (0.0, 0.5),
    };

    let mean_bool = |s: &[bool]| -> f64 {
        if s.is_empty() {
            return 0.0;
        }
        s.iter().filter(|&&b| b).count() as f64 / (s.len() as f64)
    };
    let mean_f64 = |s: &[f64]| -> f64 {
        if s.is_empty() {
            return 0.0;
        }
        s.iter().sum::<f64>() / (s.len() as f64)
    };

    let loge_last = mean_f64(&loge[last32_s..]);
    let loge_prev = mean_f64(&loge[prev32_s..last32_s]);
    let peakiness = (percentile_linear(&loge, 95.0) - percentile_linear(&loge, 20.0)) / 40.0;

    [
        f0_m_now as f32,
        f0_slope as f32,
        f0_std as f32,
        f0_end_dir as f32,
        mean_bool(&voiced[last32_s..]) as f32,
        mean_bool(&voiced) as f32,
        mean_masked(&vstr[last32_s..], &act[last32_s..]).unwrap_or(0.0) as f32,
        loge_last as f32,
        (loge_last - loge_prev) as f32,
        mean_bool(&act[last32_s..]) as f32,
        mean_bool(&act[prev32_s..last32_s]) as f32,
        ((run_act as f64 * 0.01).min(2.0) / 2.0) as f32,
        ((run_sil as f64 * 0.01).min(2.0) / 2.0) as f32,
        cent as f32,
        low_r as f32,
        peakiness as f32,
    ]
}

