//! Deterministic 3D linear algebra, linear/sRGB color utilities, Frisvad orthonormal bases,
//! Catmull-Rom 3D camera splines, and low-discrepancy Halton quasi-random sequences.

use crate::constants::Rgba8;
use zenko_zcraft::constants::DocumentTheme;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    pub const ONE: Self = Self {
        x: 1.0,
        y: 1.0,
        z: 1.0,
    };
    pub const UP: Self = Self {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v }
    }
    #[inline]
    pub const fn from_array(a: [f32; 3]) -> Self {
        Self {
            x: a[0],
            y: a[1],
            z: a[2],
        }
    }
    #[inline]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    #[inline]
    pub fn axis(self, idx: usize) -> f32 {
        match idx {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    pub fn mul(self, o: Self) -> Self {
        Self::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }
    #[inline]
    pub fn length(self) -> f32 {
        self.len_sq().sqrt()
    }
    #[inline]
    pub fn abs(self) -> Self {
        Self::new(self.x.abs(), self.y.abs(), self.z.abs())
    }
    #[inline]
    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > 1e-7 {
            self.scale(1.0 / len)
        } else {
            Self::UP
        }
    }
    #[inline]
    pub fn reflect(self, normal: Self) -> Self {
        self.sub(normal.scale(2.0 * self.dot(normal)))
    }
    #[inline]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
    #[inline]
    pub fn min(self, o: Self) -> Self {
        Self::new(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    #[inline]
    pub fn max(self, o: Self) -> Self {
        Self::new(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    #[inline]
    pub fn clamp01(self) -> Self {
        Self::new(
            self.x.clamp(0.0, 1.0),
            self.y.clamp(0.0, 1.0),
            self.z.clamp(0.0, 1.0),
        )
    }
    #[inline]
    pub fn exp(self) -> Self {
        Self::new(self.x.exp(), self.y.exp(), self.z.exp())
    }
    #[inline]
    pub fn luminance(self) -> f32 {
        0.2126 * self.x + 0.7152 * self.y + 0.0722 * self.z
    }
}

/// Column-major 4x4 matrix (`m[col][row]`).
#[derive(Debug, Clone, Copy)]
pub struct Mat4 {
    pub m: [[f32; 4]; 4],
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn from_translation(t: Vec3) -> Self {
        let mut r = Self::IDENTITY;
        r.m[3][0] = t.x;
        r.m[3][1] = t.y;
        r.m[3][2] = t.z;
        r
    }

    pub fn from_scale(s: Vec3) -> Self {
        Self {
            m: [
                [s.x, 0.0, 0.0, 0.0],
                [0.0, s.y, 0.0, 0.0],
                [0.0, 0.0, s.z, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn from_rot_x(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            m: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, c, s, 0.0],
                [0.0, -s, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn from_rot_y(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            m: [
                [c, 0.0, -s, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [s, 0.0, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn from_rot_z(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            m: [
                [c, s, 0.0, 0.0],
                [-s, c, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn from_trs(pos: Vec3, rot_deg: Vec3, scale: Vec3) -> Self {
        let t = Self::from_translation(pos);
        let rx = Self::from_rot_x(rot_deg.x.to_radians());
        let ry = Self::from_rot_y(rot_deg.y.to_radians());
        let rz = Self::from_rot_z(rot_deg.z.to_radians());
        let s = Self::from_scale(scale);
        t.mul(rz).mul(ry).mul(rx).mul(s)
    }

    /// Builds a TRS transform rotating & scaling around a local hinge `pivot`:
    /// `T(pos + pivot) * Rz * Ry * Rx * S(scale) * T(-pivot)`.
    pub fn from_trs_pivot(pos: Vec3, rot_deg: Vec3, scale: Vec3, pivot: Vec3) -> Self {
        if pivot.len_sq() <= 1e-10 {
            return Self::from_trs(pos, rot_deg, scale);
        }
        Self::from_trs(pos.add(pivot), rot_deg, scale)
            .mul(Self::from_translation(pivot.scale(-1.0)))
    }

    /// Converts intrinsic XYZ (`Rz * Ry * Rx`, matching `Mat4::from_trs`) Euler angles in degrees
    /// into a normalized glTF 2.0 `[x, y, z, w]` quaternion.
    pub fn euler_deg_to_quat(rot_deg: Vec3) -> [f32; 4] {
        let (sx, cx) = (rot_deg.x.to_radians() * 0.5).sin_cos();
        let (sy, cy) = (rot_deg.y.to_radians() * 0.5).sin_cos();
        let (sz, cz) = (rot_deg.z.to_radians() * 0.5).sin_cos();
        // q = qz * qy * qx
        let x = cz * cy * sx - sz * sy * cx;
        let y = cz * sy * cx + sz * cy * sx;
        let z = sz * cy * cx - cz * sy * sx;
        let w = cz * cy * cx + sz * sy * sx;
        let len = (x * x + y * y + z * z + w * w).sqrt();
        if len > 1e-7 {
            [x / len, y / len, z / len, w / len]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    }

    /// Converts a unit `[x, y, z, w]` quaternion back to intrinsic XYZ (`Rz * Ry * Rx`) Euler degrees.
    pub fn quat_to_euler_deg(q: [f32; 4]) -> [f32; 3] {
        let [x, y, z, w] = q;
        let sinr_cosp = 2.0 * (w * x + y * z);
        let cosr_cosp = 1.0 - 2.0 * (x * x + y * y);
        let roll = sinr_cosp.atan2(cosr_cosp);

        let sinp = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0);
        let pitch = sinp.asin();

        let siny_cosp = 2.0 * (w * z + x * y);
        let cosy_cosp = 1.0 - 2.0 * (y * y + z * z);
        let yaw = siny_cosp.atan2(cosy_cosp);

        [roll.to_degrees(), pitch.to_degrees(), yaw.to_degrees()]
    }

    /// Decomposes an affine TRS matrix into `(translation, unit_quat_xyzw, scale)` using
    /// Shepperd's branch-stable rotation-matrix-to-quaternion conversion (glTF 2.0 compatible).
    pub fn decompose_trs(self) -> (Vec3, [f32; 4], Vec3) {
        let t = Vec3::new(self.m[3][0], self.m[3][1], self.m[3][2]);
        let c0 = Vec3::new(self.m[0][0], self.m[0][1], self.m[0][2]);
        let c1 = Vec3::new(self.m[1][0], self.m[1][1], self.m[1][2]);
        let c2 = Vec3::new(self.m[2][0], self.m[2][1], self.m[2][2]);

        let mut sx = c0.length();
        let sy = c1.length();
        let sz = c2.length();
        if c0.cross(c1).dot(c2) < 0.0 {
            sx = -sx;
        }
        let r0 = if sx.abs() > 1e-7 { c0.scale(1.0 / sx) } else { Vec3::new(1.0, 0.0, 0.0) };
        let r1 = if sy.abs() > 1e-7 { c1.scale(1.0 / sy) } else { Vec3::new(0.0, 1.0, 0.0) };
        let r2 = if sz.abs() > 1e-7 { c2.scale(1.0 / sz) } else { Vec3::new(0.0, 0.0, 1.0) };

        // Column-major entries: m00=r0.x, m01=r0.y, m02=r0.z, m10=r1.x, ...
        let trace = r0.x + r1.y + r2.z;
        let (x, y, z, w) = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            (
                (r1.z - r2.y) / s,
                (r2.x - r0.z) / s,
                (r0.y - r1.x) / s,
                0.25 * s,
            )
        } else if r0.x > r1.y && r0.x > r2.z {
            let s = (1.0 + r0.x - r1.y - r2.z).max(1e-8).sqrt() * 2.0;
            (
                0.25 * s,
                (r0.y + r1.x) / s,
                (r2.x + r0.z) / s,
                (r1.z - r2.y) / s,
            )
        } else if r1.y > r2.z {
            let s = (1.0 + r1.y - r0.x - r2.z).max(1e-8).sqrt() * 2.0;
            (
                (r0.y + r1.x) / s,
                0.25 * s,
                (r1.z + r2.y) / s,
                (r2.x - r0.z) / s,
            )
        } else {
            let s = (1.0 + r2.z - r0.x - r1.y).max(1e-8).sqrt() * 2.0;
            (
                (r2.x + r0.z) / s,
                (r1.z + r2.y) / s,
                0.25 * s,
                (r0.y - r1.x) / s,
            )
        };
        let qlen = (x * x + y * y + z * z + w * w).sqrt();
        let quat = if qlen > 1e-7 {
            [x / qlen, y / qlen, z / qlen, w / qlen]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        (t, quat, Vec3::new(sx, sy, sz))
    }

    /// Builds a column-major 4x4 matrix from a 16-element glTF column-major array.
    pub fn from_cols_array(c: [f32; 16]) -> Self {
        Self {
            m: [
                [c[0], c[1], c[2], c[3]],
                [c[4], c[5], c[6], c[7]],
                [c[8], c[9], c[10], c[11]],
                [c[12], c[13], c[14], c[15]],
            ],
        }
    }

    /// Exports this column-major 4x4 matrix as a flat 16-element glTF array.
    pub const fn to_cols_array(self) -> [f32; 16] {
        [
            self.m[0][0], self.m[0][1], self.m[0][2], self.m[0][3],
            self.m[1][0], self.m[1][1], self.m[1][2], self.m[1][3],
            self.m[2][0], self.m[2][1], self.m[2][2], self.m[2][3],
            self.m[3][0], self.m[3][1], self.m[3][2], self.m[3][3],
        ]
    }

    /// Builds a TRS transform from translation, unit quaternion `[x, y, z, w]`, scale, and local pivot.
    pub fn from_trs_quat_pivot(pos: Vec3, quat: [f32; 4], scale: Vec3, pivot: Vec3) -> Self {
        let base = Self::from_translation(pos.add(pivot))
            .mul(Self::from_quat(quat))
            .mul(Self::from_scale(scale));
        if pivot.len_sq() <= 1e-10 {
            base
        } else {
            base.mul(Self::from_translation(pivot.scale(-1.0)))
        }
    }

    /// Computes the general 4x4 matrix inverse via 2x2 sub-determinants (`None` if singular).
    pub fn inverse(self) -> Option<Self> {
        let a = self.to_cols_array();
        let b00 = a[0] * a[5] - a[1] * a[4];
        let b01 = a[0] * a[6] - a[2] * a[4];
        let b02 = a[0] * a[7] - a[3] * a[4];
        let b03 = a[1] * a[6] - a[2] * a[5];
        let b04 = a[1] * a[7] - a[3] * a[5];
        let b05 = a[2] * a[7] - a[3] * a[6];
        let b06 = a[8] * a[13] - a[9] * a[12];
        let b07 = a[8] * a[14] - a[10] * a[12];
        let b08 = a[8] * a[15] - a[11] * a[12];
        let b09 = a[9] * a[14] - a[10] * a[13];
        let b10 = a[9] * a[15] - a[11] * a[13];
        let b11 = a[10] * a[15] - a[11] * a[14];

        let det = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06;
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = 1.0 / det;
        Some(Self::from_cols_array([
            (a[5] * b11 - a[6] * b10 + a[7] * b09) * inv,
            (a[2] * b10 - a[1] * b11 - a[3] * b09) * inv,
            (a[13] * b05 - a[14] * b04 + a[15] * b03) * inv,
            (a[10] * b04 - a[9] * b05 - a[11] * b03) * inv,
            (a[6] * b08 - a[4] * b11 - a[7] * b07) * inv,
            (a[0] * b11 - a[2] * b08 + a[3] * b07) * inv,
            (a[14] * b02 - a[12] * b05 - a[15] * b01) * inv,
            (a[8] * b05 - a[10] * b02 + a[11] * b01) * inv,
            (a[4] * b10 - a[5] * b08 + a[7] * b06) * inv,
            (a[1] * b08 - a[0] * b10 - a[3] * b06) * inv,
            (a[12] * b04 - a[13] * b02 + a[15] * b00) * inv,
            (a[9] * b02 - a[8] * b04 - a[11] * b00) * inv,
            (a[5] * b07 - a[4] * b09 - a[6] * b06) * inv,
            (a[0] * b09 - a[1] * b07 + a[2] * b06) * inv,
            (a[13] * b01 - a[12] * b03 - a[14] * b00) * inv,
            (a[8] * b03 - a[9] * b01 + a[10] * b00) * inv,
        ]))
    }

    /// Builds a rotation matrix from a glTF `[x, y, z, w]` quaternion.
    pub fn from_quat(q: [f32; 4]) -> Self {
        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        let (x, y, z, w) = if len > 1e-7 {
            (q[0] / len, q[1] / len, q[2] / len, q[3] / len)
        } else {
            (0.0, 0.0, 0.0, 1.0)
        };
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        Self {
            m: [
                [1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0],
                [2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx), 0.0],
                [2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn mul(self, rhs: Self) -> Self {
        let mut out = [[0.0_f32; 4]; 4];
        for col in 0..4 {
            for row in 0..4 {
                out[col][row] = self.m[0][row] * rhs.m[col][0]
                    + self.m[1][row] * rhs.m[col][1]
                    + self.m[2][row] * rhs.m[col][2]
                    + self.m[3][row] * rhs.m[col][3];
            }
        }
        Self { m: out }
    }

    #[inline]
    pub fn transform_point(self, p: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0][0] * p.x + self.m[1][0] * p.y + self.m[2][0] * p.z + self.m[3][0],
            self.m[0][1] * p.x + self.m[1][1] * p.y + self.m[2][1] * p.z + self.m[3][1],
            self.m[0][2] * p.x + self.m[1][2] * p.y + self.m[2][2] * p.z + self.m[3][2],
        )
    }

    #[inline]
    pub fn transform_vec(self, v: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0][0] * v.x + self.m[1][0] * v.y + self.m[2][0] * v.z,
            self.m[0][1] * v.x + self.m[1][1] * v.y + self.m[2][1] * v.z,
            self.m[0][2] * v.x + self.m[1][2] * v.y + self.m[2][2] * v.z,
        )
    }

    /// Exact normal transform under arbitrary non-uniform scale via adjugate-transpose.
    pub fn transform_normal(self, n: Vec3) -> Vec3 {
        let c0 = Vec3::new(self.m[0][0], self.m[0][1], self.m[0][2]);
        let c1 = Vec3::new(self.m[1][0], self.m[1][1], self.m[1][2]);
        let c2 = Vec3::new(self.m[2][0], self.m[2][1], self.m[2][2]);
        let r0 = c1.cross(c2);
        let r1 = c2.cross(c0);
        let r2 = c0.cross(c1);
        let det = c0.dot(r0);
        if det.abs() < 1e-8 {
            return self.transform_vec(n).normalize();
        }
        let inv_det = 1.0 / det;
        Vec3::new(
            r0.x * n.x + r1.x * n.y + r2.x * n.z,
            r0.y * n.x + r1.y * n.y + r2.y * n.z,
            r0.z * n.x + r1.z * n.y + r2.z * n.z,
        )
        .scale(inv_det)
        .normalize()
    }

    #[inline]
    pub fn project_point(self, p: Vec3) -> [f32; 4] {
        [
            self.m[0][0] * p.x + self.m[1][0] * p.y + self.m[2][0] * p.z + self.m[3][0],
            self.m[0][1] * p.x + self.m[1][1] * p.y + self.m[2][1] * p.z + self.m[3][1],
            self.m[0][2] * p.x + self.m[1][2] * p.y + self.m[2][2] * p.z + self.m[3][2],
            self.m[0][3] * p.x + self.m[1][3] * p.y + self.m[2][3] * p.z + self.m[3][3],
        ]
    }

    pub fn look_at_rh(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let f = target.sub(eye).normalize();
        let up_safe = if f.cross(up).len_sq() < 1e-6 {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            up
        };
        let s = f.cross(up_safe).normalize();
        let u = s.cross(f);
        Self {
            m: [
                [s.x, u.x, -f.x, 0.0],
                [s.y, u.y, -f.y, 0.0],
                [s.z, u.z, -f.z, 0.0],
                [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0],
            ],
        }
    }

    pub fn perspective_rh(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fov_y_rad.clamp(0.08, 2.8) * 0.5).tan();
        let denom = if (near - far).abs() < 1e-6 { -1e-6 } else { near - far };
        let nf = 1.0 / denom;
        Self {
            m: [
                [f / aspect.max(0.05), 0.0, 0.0, 0.0],
                [0.0, f, 0.0, 0.0],
                [0.0, 0.0, (far + near) * nf, -1.0],
                [0.0, 0.0, (2.0 * far * near) * nf, 0.0],
            ],
        }
    }

    pub fn orthographic_rh(
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        near: f32,
        far: f32,
    ) -> Self {
        let rl = (right - left).max(1e-4);
        let tb = (top - bottom).max(1e-4);
        let fn_d = (far - near).max(1e-4);
        Self {
            m: [
                [2.0 / rl, 0.0, 0.0, 0.0],
                [0.0, 2.0 / tb, 0.0, 0.0],
                [0.0, 0.0, -2.0 / fn_d, 0.0],
                [
                    -(right + left) / rl,
                    -(top + bottom) / tb,
                    -(far + near) / fn_d,
                    1.0,
                ],
            ],
        }
    }
}

/// Rodrigues rotation around unit axis `k` by `angle` radians.
#[inline]
pub fn rotate_around_axis(v: Vec3, k: Vec3, angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    v.scale(c)
        .add(k.cross(v).scale(s))
        .add(k.scale(k.dot(v) * (1.0 - c)))
}

/// Duff/Frisvad revised branchless orthonormal basis `(tangent, bitangent)` for unit normal `n`.
#[inline]
pub fn build_onb(n: Vec3) -> (Vec3, Vec3) {
    let sign = if n.z >= 0.0 { 1.0_f32 } else { -1.0_f32 };
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    let t = Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x);
    let bt = Vec3::new(b, sign + n.y * n.y * a, -n.y);
    (t, bt)
}

/// Evaluates a smooth Centripetal/Uniform Catmull-Rom 3D spline at normalized `t in [0, 1]`.
pub fn eval_catmull_rom_3d(points: &[[f32; 3]], t: f32, closed: bool) -> Vec3 {
    let n = points.len();
    if n == 0 {
        return Vec3::ZERO;
    }
    if n == 1 {
        return Vec3::from_array(points[0]);
    }
    let segs = if closed { n } else { n - 1 };
    let scaled = if closed {
        t.rem_euclid(1.0) * (segs as f32)
    } else {
        t.clamp(0.0, 1.0) * (segs as f32)
    };
    let seg = (scaled.floor() as usize).min(segs - 1);
    let u = (scaled - (seg as f32)).clamp(0.0, 1.0);

    let idx = |offset: isize| -> Vec3 {
        let raw = (seg as isize) + offset;
        let i = if closed {
            raw.rem_euclid(n as isize) as usize
        } else {
            raw.clamp(0, (n - 1) as isize) as usize
        };
        Vec3::from_array(points[i])
    };

    let p0 = idx(-1);
    let p1 = idx(0);
    let p2 = idx(1);
    let p3 = idx(2);
    let u2 = u * u;
    let u3 = u2 * u;

    // 0.5 * ((2*p1) + (-p0 + p2)*u + (2*p0 - 5*p1 + 4*p2 - p3)*u2 + (-p0 + 3*p1 - 3*p2 + p3)*u3)
    let c0 = p1.scale(2.0);
    let c1 = p2.sub(p0);
    let c2 = p0
        .scale(2.0)
        .sub(p1.scale(5.0))
        .add(p2.scale(4.0))
        .sub(p3);
    let c3 = p1
        .scale(3.0)
        .sub(p0)
        .sub(p2.scale(3.0))
        .add(p3);
    c0.add(c1.scale(u))
        .add(c2.scale(u2))
        .add(c3.scale(u3))
        .scale(0.5)
}

/// Deterministic Halton quasi-random sequence in `[0, 1)` for low-variance raytracing/RTAO.
#[inline]
pub fn halton(mut index: u32, base: u32) -> f32 {
    let b = base.max(2);
    let mut f = 1.0_f32;
    let mut r = 0.0_f32;
    let inv_b = 1.0 / (b as f32);
    while index > 0 {
        f *= inv_b;
        r += f * ((index % b) as f32);
        index /= b;
    }
    r
}

/// Deterministic spatial hash in `u32` (PCG-style) for zero-flicker per-pixel quasi-Monte Carlo jitter.
#[inline]
pub fn hash_pixel_seed(x: u32, y: u32, sample: u32) -> u32 {
    let mut h = x
        .wrapping_mul(0x27D4_EB2D)
        .xor_shift_mix(y.wrapping_mul(0x1656_67B1))
        .wrapping_add(sample.wrapping_mul(0x9E37_79B9));
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^ (h >> 16)
}

trait U32Mix {
    fn xor_shift_mix(self, rhs: u32) -> u32;
}
impl U32Mix for u32 {
    #[inline]
    fn xor_shift_mix(self, rhs: u32) -> u32 {
        (self ^ rhs).rotate_left(13)
    }
}

#[inline]
pub fn edge_fn_2d(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f32 {
    crate::darkroom::srgb_u8_to_linear(v)
}

#[inline]
pub fn linear_to_srgb_u8(v: f32) -> u8 {
    crate::darkroom::linear_to_srgb_u8(v)
}

pub fn resolve_linear_rgb(token: &str, theme: &DocumentTheme, fallback: Vec3) -> Vec3 {
    Rgba8::resolve(token, theme)
        .map(|c| {
            Vec3::new(
                srgb_u8_to_linear(c.r),
                srgb_u8_to_linear(c.g),
                srgb_u8_to_linear(c.b),
            )
        })
        .unwrap_or(fallback)
}
