//! Deterministic Integer Frame Clock, Seeded SplitMix64 PRNG, Analytical Spring Physics
//! (underdamped / critically damped / overdamped closed-form solver), Cubic Bezier Easings,
//! Perceptual Oklab Color Interpolation, and Deterministic 2D/3D Simplex Noise.
//!
//! Zero wall-clock dependency (`t = frame / fps`): guarantees bit-exact reproducible frames
//! across parallel worker threads.

use crate::constants::Rgba8;
use serde::{Deserialize, Serialize};

/// Discrete integer frame clock (`t = frame / fps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameClock {
    pub fps: u16,
    pub total_frames: u32,
}

impl FrameClock {
    pub fn new(fps: u16, total_frames: u32) -> Self {
        Self {
            fps: fps.max(1),
            total_frames: total_frames.max(1),
        }
    }

    #[inline]
    pub fn time_sec(self, frame: u32) -> f64 {
        f64::from(frame) / f64::from(self.fps)
    }

    #[inline]
    pub fn duration_sec(self) -> f64 {
        f64::from(self.total_frames) / f64::from(self.fps)
    }

    #[inline]
    pub fn sec_to_frame(self, sec: f64) -> u32 {
        (sec.max(0.0) * f64::from(self.fps)).round() as u32
    }
}

/// Deterministic seeded SplitMix64 PRNG (eliminates `Math.random()` flicker across frames).
#[derive(Debug, Clone, Copy)]
pub struct StudioRng {
    state: u64,
}

impl StudioRng {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic float uniformly distributed in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

/// Analytical spring physical parameters (`m*x'' + c*x' + k*(x - 1) = 0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringConfig {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
}

impl SpringConfig {
    pub const SNAPPY: Self = Self {
        stiffness: 320.0,
        damping: 28.0,
        mass: 1.0,
    };
    pub const GENTLE: Self = Self {
        stiffness: 140.0,
        damping: 20.0,
        mass: 1.0,
    };
    pub const BOUNCY: Self = Self {
        stiffness: 260.0,
        damping: 14.0,
        mass: 1.0,
    };
    pub const STIFF: Self = Self {
        stiffness: 460.0,
        damping: 38.0,
        mass: 1.0,
    };
}

/// Evaluates the exact closed-form spring response `x(t)` starting at `x(0)=0, x'(0)=0`
/// converging toward `1.0` in O(1) time (exact to floating-point precision).
pub fn eval_spring(t_sec: f64, cfg: SpringConfig) -> f64 {
    if t_sec <= 0.0 {
        return 0.0;
    }
    let k = cfg.stiffness.max(1.0);
    let m = cfg.mass.max(0.05);
    let c = cfg.damping.max(0.1);

    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    let val = if (zeta - 1.0).abs() < 1e-6 {
        // Critically damped
        1.0 - (-omega0 * t_sec).exp() * (1.0 + omega0 * t_sec)
    } else if zeta < 1.0 {
        // Underdamped
        let s = (1.0 - zeta * zeta).sqrt();
        let wd = omega0 * s;
        let decay = (-zeta * omega0 * t_sec).exp();
        1.0 - decay * ((wd * t_sec).cos() + (zeta / s) * (wd * t_sec).sin())
    } else {
        // Overdamped
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - s);
        let r2 = -omega0 * (zeta + s);
        let c1 = r2 / (r2 - r1);
        let c2 = -r1 / (r2 - r1);
        1.0 - (c1 * (r1 * t_sec).exp() + c2 * (r2 * t_sec).exp())
    };
    if (1.0 - val).abs() < 1e-4 && t_sec > 0.25 {
        1.0
    } else {
        val
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EasingKind {
    Linear,
    EaseIn,
    EaseOut,
    #[default]
    EaseInOut,
    EaseOutCubic,
    EaseOutExpo,
    EaseOutBack,
    SpringSnappy,
    SpringGentle,
    SpringBouncy,
    SpringStiff,
}

impl EasingKind {
    /// Evaluates the easing at normalized progress `u` in `[0.0, 1.0]` over `duration_sec`.
    pub fn eval(self, u: f64, duration_sec: f64) -> f64 {
        let t = u.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t * t,
            Self::EaseOut => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseOutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - 2.0_f64.powf(-10.0 * t)
                }
            }
            Self::EaseOutBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Self::SpringSnappy => eval_spring(t * duration_sec.max(0.35), SpringConfig::SNAPPY),
            Self::SpringGentle => eval_spring(t * duration_sec.max(0.5), SpringConfig::GENTLE),
            Self::SpringBouncy => eval_spring(t * duration_sec.max(0.55), SpringConfig::BOUNCY),
            Self::SpringStiff => eval_spring(t * duration_sec.max(0.3), SpringConfig::STIFF),
        }
    }
}

/// Evaluates an exact CSS `cubic-bezier(x1, y1, x2, y2)` curve at horizontal fraction `x` in `[0, 1]`.
pub fn eval_cubic_bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let target = x.clamp(0.0, 1.0);
    if target <= 0.0 {
        return 0.0;
    }
    if target >= 1.0 {
        return 1.0;
    }
    let sample_x = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * x1 + 3.0 * inv * u * u * x2 + u * u * u
    };
    let sample_dx = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * x1 + 6.0 * inv * u * (x2 - x1) + 3.0 * u * u * (1.0 - x2)
    };
    let sample_y = |u: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
    };

    // Newton-Raphson with safe bisection fallback
    let mut u = target;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..8 {
        let err = sample_x(u) - target;
        if err.abs() < 1e-6 {
            return sample_y(u);
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let dx = sample_dx(u);
        if dx.abs() > 1e-6 {
            let next = u - err / dx;
            u = if next > lo && next < hi {
                next
            } else {
                0.5 * (lo + hi)
            };
        } else {
            u = 0.5 * (lo + hi);
        }
    }
    sample_y(u)
}

/// Remotion-style clamped range interpolation with easing.
pub fn interpolate_clamped(
    time_sec: f64,
    start_sec: f64,
    duration_sec: f64,
    from: f32,
    to: f32,
    easing: EasingKind,
) -> f32 {
    if duration_sec <= 1e-6 {
        return if time_sec >= start_sec { to } else { from };
    }
    if time_sec <= start_sec {
        return from;
    }
    let u = ((time_sec - start_sec) / duration_sec).clamp(0.0, 1.0);
    let eased = easing.eval(u, duration_sec) as f32;
    from + (to - from) * eased
}

/// Resolves effective local track time supporting Remotion-style `<Loop>` and `<Freeze>` modifiers.
pub fn eval_track_local_time(
    time_sec: f64,
    start_sec: f64,
    loop_duration_sec: Option<f64>,
    freeze_at_sec: Option<f64>,
) -> f64 {
    if let Some(frozen) = freeze_at_sec {
        return frozen.max(0.0);
    }
    if let Some(period) = loop_duration_sec
        && period > 1e-4
        && time_sec >= start_sec
    {
        let rel = (time_sec - start_sec).rem_euclid(period);
        return start_sec + rel;
    }
    time_sec
}

// ── Perceptual Oklab Color Interpolation (Björn Ottosson) ────────────────────

#[inline]
fn srgb_u8_to_linear(c: u8) -> f32 {
    let x = f32::from(c) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_u8(x: f32) -> u8 {
    let c = x.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn rgba_to_oklab(c: Rgba8) -> (f32, f32, f32) {
    let r = srgb_u8_to_linear(c.r);
    let g = srgb_u8_to_linear(c.g);
    let b = srgb_u8_to_linear(c.b);

    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();

    let ok_l = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let ok_a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let ok_b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (ok_l, ok_a, ok_b)
}

#[inline]
fn oklab_to_rgba(ok_l: f32, ok_a: f32, ok_b: f32, alpha: u8) -> Rgba8 {
    let l_ = ok_l + 0.396_337_78 * ok_a + 0.215_803_76 * ok_b;
    let m_ = ok_l - 0.105_561_346 * ok_a - 0.063_854_17 * ok_b;
    let s_ = ok_l - 0.089_484_18 * ok_a - 1.291_485_5 * ok_b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

    Rgba8::new(
        linear_to_srgb_u8(r),
        linear_to_srgb_u8(g),
        linear_to_srgb_u8(b),
        alpha,
    )
}

/// Interpolates between two `Rgba8` colors through the perceptually uniform `Oklab` space
/// (eliminates muddy gray midpoints produced by naive sRGB interpolation).
pub fn interpolate_rgba_oklab(a: Rgba8, b: Rgba8, t: f32) -> Rgba8 {
    let u = t.clamp(0.0, 1.0);
    if u <= 0.0 {
        return a;
    }
    if u >= 1.0 {
        return b;
    }
    let (l0, a0, b0) = rgba_to_oklab(a);
    let (l1, a1, b1) = rgba_to_oklab(b);
    let alpha = (f32::from(a.a) + (f32::from(b.a) - f32::from(a.a)) * u).round() as u8;
    oklab_to_rgba(
        l0 + (l1 - l0) * u,
        a0 + (a1 - a0) * u,
        b0 + (b1 - b0) * u,
        alpha,
    )
}

// ── Deterministic Pure-Rust 2D & 3D Simplex Noise ────────────────────────────

const GRAD2: &[(f64, f64)] = &[
    (1.0, 1.0),
    (-1.0, 1.0),
    (1.0, -1.0),
    (-1.0, -1.0),
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
];

const GRAD3: &[(f64, f64, f64)] = &[
    (1.0, 1.0, 0.0),
    (-1.0, 1.0, 0.0),
    (1.0, -1.0, 0.0),
    (-1.0, -1.0, 0.0),
    (1.0, 0.0, 1.0),
    (-1.0, 0.0, 1.0),
    (1.0, 0.0, -1.0),
    (-1.0, 0.0, -1.0),
    (0.0, 1.0, 1.0),
    (0.0, -1.0, 1.0),
    (0.0, 1.0, -1.0),
    (0.0, -1.0, -1.0),
];

#[inline]
fn hash_grid_2d(seed: u64, x: i32, y: i32) -> usize {
    let mut h = seed
        ^ (u64::from(x as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ (u64::from(y as u32).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    h = (h ^ (h >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h as usize) % GRAD2.len()
}

#[inline]
fn hash_grid_3d(seed: u64, x: i32, y: i32, z: i32) -> usize {
    let mut h = seed
        ^ (u64::from(x as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ (u64::from(y as u32).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        ^ (u64::from(z as u32).wrapping_mul(0x94D0_49BB_1331_11EB));
    h = (h ^ (h >> 27)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 31;
    (h as usize) % GRAD3.len()
}

/// Deterministic pure-Rust 2D Simplex noise returning smooth values in `[-1.0, 1.0]`.
pub fn noise_2d(seed: u64, x: f64, y: f64) -> f64 {
    const F2: f64 = 0.366_025_403_784_438_6; // 0.5 * (sqrt(3) - 1)
    const G2: f64 = 0.211_324_865_405_187_13; // (3 - sqrt(3)) / 6

    let s = (x + y) * F2;
    let i = (x + s).floor() as i32;
    let j = (y + s).floor() as i32;
    let t = f64::from(i + j) * G2;
    let x0 = x - (f64::from(i) - t);
    let y0 = y - (f64::from(j) - t);

    let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
    let x1 = x0 - f64::from(i1) + G2;
    let y1 = y0 - f64::from(j1) + G2;
    let x2 = x0 - 1.0 + 2.0 * G2;
    let y2 = y0 - 1.0 + 2.0 * G2;

    let contrib = |gx: i32, gy: i32, dx: f64, dy: f64| -> f64 {
        let t = 0.5 - dx * dx - dy * dy;
        if t < 0.0 {
            0.0
        } else {
            let t2 = t * t;
            let (vx, vy) = GRAD2[hash_grid_2d(seed, gx, gy)];
            t2 * t2 * (vx * dx + vy * dy)
        }
    };

    let n0 = contrib(i, j, x0, y0);
    let n1 = contrib(i + i1, j + j1, x1, y1);
    let n2 = contrib(i + 1, j + 1, x2, y2);
    (70.0 * (n0 + n1 + n2)).clamp(-1.0, 1.0)
}

/// Deterministic pure-Rust 3D Simplex noise returning smooth values in `[-1.0, 1.0]`.
pub fn noise_3d(seed: u64, x: f64, y: f64, z: f64) -> f64 {
    const F3: f64 = 1.0 / 3.0;
    const G3: f64 = 1.0 / 6.0;

    let s = (x + y + z) * F3;
    let i = (x + s).floor() as i32;
    let j = (y + s).floor() as i32;
    let k = (z + s).floor() as i32;
    let t = f64::from(i + j + k) * G3;
    let x0 = x - (f64::from(i) - t);
    let y0 = y - (f64::from(j) - t);
    let z0 = z - (f64::from(k) - t);

    let (i1, j1, k1, i2, j2, k2) = if x0 >= y0 {
        if y0 >= z0 {
            (1, 0, 0, 1, 1, 0)
        } else if x0 >= z0 {
            (1, 0, 0, 1, 0, 1)
        } else {
            (0, 0, 1, 1, 0, 1)
        }
    } else if y0 < z0 {
        (0, 0, 1, 0, 1, 1)
    } else if x0 < z0 {
        (0, 1, 0, 0, 1, 1)
    } else {
        (0, 1, 0, 1, 1, 0)
    };

    let x1 = x0 - f64::from(i1) + G3;
    let y1 = y0 - f64::from(j1) + G3;
    let z1 = z0 - f64::from(k1) + G3;
    let x2 = x0 - f64::from(i2) + 2.0 * G3;
    let y2 = y0 - f64::from(j2) + 2.0 * G3;
    let z2 = z0 - f64::from(k2) + 2.0 * G3;
    let x3 = x0 - 1.0 + 3.0 * G3;
    let y3 = y0 - 1.0 + 3.0 * G3;
    let z3 = z0 - 1.0 + 3.0 * G3;

    let contrib = |gx: i32, gy: i32, gz: i32, dx: f64, dy: f64, dz: f64| -> f64 {
        let t = 0.6 - dx * dx - dy * dy - dz * dz;
        if t < 0.0 {
            0.0
        } else {
            let t2 = t * t;
            let (vx, vy, vz) = GRAD3[hash_grid_3d(seed, gx, gy, gz)];
            t2 * t2 * (vx * dx + vy * dy + vz * dz)
        }
    };

    let n0 = contrib(i, j, k, x0, y0, z0);
    let n1 = contrib(i + i1, j + j1, k + k1, x1, y1, z1);
    let n2 = contrib(i + i2, j + j2, k + k2, x2, y2, z2);
    let n3 = contrib(i + 1, j + 1, k + 1, x3, y3, z3);
    (32.0 * (n0 + n1 + n2 + n3)).clamp(-1.0, 1.0)
}

/// Multi-octave Fractional Brownian Motion over deterministic 2D Simplex noise (`[-1.0, 1.0]`).
pub fn fbm_2d(seed: u64, x: f64, y: f64, octaves: u8) -> f64 {
    let count = octaves.clamp(1, 6);
    let mut total = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for oct in 0..count {
        total += noise_2d(seed.wrapping_add(u64::from(oct) * 97), x * freq, y * freq) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    if norm > 1e-9 {
        (total / norm).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}
