//! Deterministic Integer Frame Clock, Seeded SplitMix64 PRNG, Analytical Spring Physics
//! (underdamped / critically damped / overdamped closed-form solver), and Cubic Bezier Easings.
//!
//! Zero wall-clock dependency (`t = frame / fps`): guarantees bit-exact reproducible frames
//! across parallel worker threads.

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
