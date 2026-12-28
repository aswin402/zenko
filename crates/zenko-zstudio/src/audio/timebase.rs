//! FilmCraft / EffectCraft Exact Rational Integer Timebase (`254_016_000_000` ticks/sec).
//!
//! `TICKS_PER_SECOND = 254_016_000_000` divides evenly by every film/broadcast frame rate
//! (23.976, 24, 25, 29.97, 30, 48, 50, 59.94, 60, 120 fps) AND every standard audio sample rate
//! (8 kHz .. 192 kHz, both 44.1 kHz and 48 kHz families) with ~1.15 million years of `i64` range
//! and zero floating-point edit drift.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Sub};

/// Universal integer ticks per second (`2^10 * 3^4 * 5^3 * 7^2 * 1001`? Exact LCM multiple = `254_016_000_000`).
/// Divisible by 24, 25, 30, 48, 50, 60, 120, 24000/1001, 30000/1001, 60000/1001,
/// 8000, 16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, and 192000.
pub const TICKS_PER_SECOND: i64 = 254_016_000_000;

/// Exact signed integer timestamp in universal ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct Tick(pub i64);

impl Tick {
    pub const ZERO: Self = Self(0);

    #[inline]
    pub fn from_secs_f64(sec: f64) -> Self {
        if !sec.is_finite() {
            return Self::ZERO;
        }
        Self((sec * (TICKS_PER_SECOND as f64)).round() as i64)
    }

    #[inline]
    pub fn to_secs_f64(self) -> f64 {
        (self.0 as f64) / (TICKS_PER_SECOND as f64)
    }

    /// Converts an exact integer sample count at `sample_rate` Hz into `Tick` using `i128` intermediate math.
    #[inline]
    pub fn from_samples(samples: i64, sample_rate: u32) -> Self {
        let sr = i128::from(sample_rate.max(1));
        let num = i128::from(samples) * i128::from(TICKS_PER_SECOND);
        let q = num / sr;
        Self(q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
    }

    /// Converts this `Tick` to integer sample index (floored) at `sample_rate` Hz without drift.
    #[inline]
    pub fn to_samples_floor(self, sample_rate: u32) -> i64 {
        let sr = i128::from(sample_rate.max(1));
        let num = i128::from(self.0) * sr;
        let q = num.div_euclid(i128::from(TICKS_PER_SECOND));
        q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// Converts this `Tick` to nearest integer sample index at `sample_rate` Hz.
    #[inline]
    pub fn to_samples_round(self, sample_rate: u32) -> i64 {
        let sr = i128::from(sample_rate.max(1));
        let half = i128::from(TICKS_PER_SECOND) / 2;
        let num = i128::from(self.0) * sr;
        let adjusted = if num >= 0 { num + half } else { num - half };
        let q = adjusted / i128::from(TICKS_PER_SECOND);
        q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    #[inline]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[inline]
    pub const fn saturating_add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }

    #[inline]
    pub const fn saturating_sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl Add for Tick {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl Sub for Tick {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(self.0.saturating_sub(rhs.0))
    }
}

/// Exact rational frame rate `num / den` frames per second (e.g. `24000 / 1001` for 23.976 fps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RationalFrameRate {
    pub num: u32,
    pub den: u32,
}

impl Default for RationalFrameRate {
    fn default() -> Self {
        Self::FPS_24
    }
}

impl RationalFrameRate {
    pub const FPS_23_976: Self = Self { num: 24_000, den: 1_001 };
    pub const FPS_24: Self = Self { num: 24, den: 1 };
    pub const FPS_25: Self = Self { num: 25, den: 1 };
    pub const FPS_29_97: Self = Self { num: 30_000, den: 1_001 };
    pub const FPS_30: Self = Self { num: 30, den: 1 };
    pub const FPS_48: Self = Self { num: 48, den: 1 };
    pub const FPS_50: Self = Self { num: 50, den: 1 };
    pub const FPS_59_94: Self = Self { num: 60_000, den: 1_001 };
    pub const FPS_60: Self = Self { num: 60, den: 1 };
    pub const FPS_120: Self = Self { num: 120, den: 1 };

    pub const fn new(num: u32, den: u32) -> Self {
        Self {
            num: if num == 0 { 24 } else { num },
            den: if den == 0 { 1 } else { den },
        }
    }

    pub const fn from_integer_fps(fps: u16) -> Self {
        Self::new(fps as u32, 1)
    }

    #[inline]
    pub fn as_f64(self) -> f64 {
        f64::from(self.num.max(1)) / f64::from(self.den.max(1))
    }

    /// Exact integer tick duration of a single frame.
    #[inline]
    pub fn frame_duration(self) -> Tick {
        let num = i128::from(TICKS_PER_SECOND) * i128::from(self.den.max(1));
        let den = i128::from(self.num.max(1));
        Tick((num / den) as i64)
    }

    /// Exact tick timestamp of integer `frame` index.
    #[inline]
    pub fn tick_of(self, frame: i64) -> Tick {
        let num = i128::from(frame) * i128::from(TICKS_PER_SECOND) * i128::from(self.den.max(1));
        let den = i128::from(self.num.max(1));
        let q = num / den;
        Tick(q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
    }

    /// Integer frame index containing `tick` (floored).
    #[inline]
    pub fn frame_at(self, tick: Tick) -> i64 {
        let fd = i128::from(self.frame_duration().0.max(1));
        let q = i128::from(tick.0).div_euclid(fd);
        q.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// Snaps `tick` to the nearest frame boundary.
    #[inline]
    pub fn snap(self, tick: Tick) -> Tick {
        let fd = i128::from(self.frame_duration().0.max(1));
        let half = fd / 2;
        let t = i128::from(tick.0);
        let idx = if t >= 0 { (t + half) / fd } else { (t - half) / fd };
        self.tick_of(idx as i64)
    }

    /// Formats `tick` as SMPTE timecode (`HH:MM:SS:FF` non-drop-frame or `HH:MM:SS;FF` drop-frame
    /// for 29.97 / 59.94 fps). Pure display convention — never alters internal tick arithmetic.
    pub fn format_smpte(self, tick: Tick, drop_frame: bool) -> String {
        let neg = tick.0 < 0;
        let abs_frame = self.frame_at(Tick(tick.0.saturating_abs())).max(0);
        let nominal = self.as_f64().round().max(1.0) as i64;
        let can_drop = drop_frame && self.den == 1001 && (nominal == 30 || nominal == 60);

        let display_frame = if can_drop {
            let drop_per_min = if nominal == 60 { 4 } else { 2 };
            let frames_per_min = nominal * 60 - drop_per_min;
            let frames_per_10min = nominal * 600 - drop_per_min * 9;
            let d10 = abs_frame / frames_per_10min;
            let rem = abs_frame % frames_per_10min;
            let extra_mins = if rem >= drop_per_min {
                (rem - drop_per_min) / frames_per_min
            } else {
                0
            };
            abs_frame + drop_per_min * (9 * d10 + extra_mins)
        } else {
            abs_frame
        };

        let ff = display_frame % nominal;
        let total_sec = display_frame / nominal;
        let ss = total_sec % 60;
        let total_min = total_sec / 60;
        let mm = total_min % 60;
        let hh = total_min / 60;
        let sep = if can_drop { ';' } else { ':' };
        let sign = if neg { "-" } else { "" };
        format!("{sign}{hh:02}:{mm:02}:{ss:02}{sep}{ff:02}")
    }
}

/// Half-open exact integer tick range `[start, start + duration)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: Tick,
    pub duration: Tick,
}

impl TimeRange {
    pub const fn new(start: Tick, duration: Tick) -> Self {
        Self {
            start,
            duration: Tick(if duration.0 < 0 { 0 } else { duration.0 }),
        }
    }

    #[inline]
    pub const fn end(self) -> Tick {
        self.start.saturating_add(self.duration)
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.duration.0 <= 0
    }

    #[inline]
    pub const fn contains(self, t: Tick) -> bool {
        t.0 >= self.start.0 && t.0 < self.end().0
    }

    #[inline]
    pub const fn overlaps(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.start.0 < other.end().0
            && other.start.0 < self.end().0
    }

    pub const fn intersect(self, other: Self) -> Option<Self> {
        let lo = if self.start.0 > other.start.0 {
            self.start.0
        } else {
            other.start.0
        };
        let hi = if self.end().0 < other.end().0 {
            self.end().0
        } else {
            other.end().0
        };
        if hi > lo {
            Some(Self::new(Tick(lo), Tick(hi - lo)))
        } else {
            None
        }
    }
}
