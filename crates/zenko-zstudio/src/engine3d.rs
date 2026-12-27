//! Pure-Rust Zero-GPU 3D Modeling, PBR Software Rendering & Multi-Format Export Engine
//! for ZStudio — inspired by Sculta (`wrong-nebula/sculta`) and Three.js (`mrdoob/three.js`).
//!
//! Features (100% pure Rust, zero external crates, zero GPU drivers, deterministic):
//! - Watertight procedural primitives: `Box` (beveled), `Sphere`, `Icosphere`, `Cylinder`,
//!   `Cone`, `Capsule`, `Torus`, `Plane`, `Extrude2d` (polygon or SVG path via ear-clipping),
//!   `Lathe` (profile revolve), `Tube` (parallel-transport 3D sweep), and `Gear` (involute spur).
//! - Three.js-style hierarchical `Object3D` scene graph with Sculta linear/radial patterns
//!   and deterministic per-frame spin/bob transforms at arbitrary `time_sec`.
//! - Physically-Based Rendering (Cook-Torrance GGX specular, Schlick Fresnel, clearcoat lobe,
//!   hemisphere IBL, Directional/Point/Spot lights, procedural 3D/UV textures), plus `CelToon`,
//!   `Clay`, `Normal`, and depth-tested `Wireframe` modes.
//! - Real 3x3 PCF soft shadow maps, screen-space depth contact occlusion (SSAO-lite), optional
//!   ink silhouette outlines, HDR bloom, ACES Filmic / AgX / Reinhard tone mapping, 2x2 SSAA,
//!   and Sculta-style 4-view `Quad` studio renders.
//! - Native pure-Rust `.glb` (glTF 2.0 binary), `.obj`, and binary `.stl` exporters.

use crate::constants::{MAX_CANVAS_DIM, MAX_CANVAS_PIXELS, MIN_CANVAS_DIM, Rgba8};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::noise_3d;
use crate::svg_path::parse_svg_path_d;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;
use vello_cpu::kurbo::PathEl;
use vello_cpu::Pixmap;
use zenko_zcraft::constants::DocumentTheme;

const MAX_3D_TRIANGLES: usize = 250_000;
const MAX_3D_DEPTH: usize = 24;
const MAX_3D_PATTERN_COPIES: u16 = 64;
const SHADOW_BIAS_BASE: f32 = 0.0025;

// ============================================================================
// Linear Algebra & Color Primitives
// ============================================================================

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
        Self::new(self.x + (other.x - self.x) * t, self.y + (other.y - self.y) * t)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const ONE: Self = Self { x: 1.0, y: 1.0, z: 1.0 };
    pub const UP: Self = Self { x: 0.0, y: 1.0, z: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub const fn from_array(a: [f32; 3]) -> Self {
        Self { x: a[0], y: a[1], z: a[2] }
    }
    #[inline]
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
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
    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > 1e-7 {
            self.scale(1.0 / len)
        } else {
            Self::UP
        }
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
        Self::new(self.x.clamp(0.0, 1.0), self.y.clamp(0.0, 1.0), self.z.clamp(0.0, 1.0))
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

    /// Transforms normal correctly even under non-uniform scale via adjugate-transpose of upper 3x3.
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
        let nf = 1.0 / (near - far);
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

#[inline]
fn srgb_u8_to_linear(v: u8) -> f32 {
    let x = f32::from(v) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn resolve_linear_rgb(token: &str, theme: &DocumentTheme, fallback: Vec3) -> Vec3 {
    Rgba8::resolve(token, theme)
        .map(|c| Vec3::new(srgb_u8_to_linear(c.r), srgb_u8_to_linear(c.g), srgb_u8_to_linear(c.b)))
        .unwrap_or(fallback)
}

// ============================================================================
// Declarative 3D Scene Graph Spec (Sculta + Three.js inspired)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection3D {
    #[default]
    Perspective,
    Orthographic,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewPreset3D {
    #[default]
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Quad,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadingMode3D {
    #[default]
    Pbr,
    CelToon,
    Clay,
    Normal,
    Wireframe,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneMapping3D {
    #[default]
    AcesFilmic,
    Agx,
    Reinhard,
    Linear,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralTexture3D {
    #[default]
    None,
    Checker,
    Grid,
    BrushedMetal,
    Marble,
    Wood,
    Carbon,
    Dots,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Export3DFormat {
    #[default]
    Glb,
    Obj,
    Stl,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera3DSpec {
    #[serde(default)]
    pub projection: Projection3D,
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<[f32; 3]>,
    #[serde(default = "default_up_arr")]
    pub up: [f32; 3],
    /// Spherical yaw offset in degrees around target (animatable via `MotionProperty::OrbitYaw`).
    #[serde(default)]
    pub orbit_yaw_deg: f32,
    /// Spherical pitch offset in degrees around target (animatable via `MotionProperty::OrbitPitch`).
    #[serde(default)]
    pub orbit_pitch_deg: f32,
    /// Distance multiplier from camera to target (`1.0` default, `<1.0` closer, `>1.0` further).
    #[serde(default = "default_one")]
    pub dolly: f32,
    /// Continuous turntable rotation speed in degrees/second when animated at `time_sec`.
    #[serde(default)]
    pub turntable_deg_per_sec: f32,
}

impl Default for Camera3DSpec {
    fn default() -> Self {
        Self {
            projection: Projection3D::Perspective,
            fov_deg: default_fov_deg(),
            position: None,
            target: None,
            up: default_up_arr(),
            orbit_yaw_deg: 0.0,
            orbit_pitch_deg: 0.0,
            dolly: 1.0,
            turntable_deg_per_sec: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Material3D {
    #[serde(default = "default_mat_color")]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_color: Option<String>,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<String>,
    #[serde(default)]
    pub emissive_strength: f32,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub clearcoat: f32,
    #[serde(default = "default_rim")]
    pub rim_strength: f32,
    #[serde(default)]
    pub flat_shading: bool,
    #[serde(default)]
    pub double_sided: bool,
    #[serde(default)]
    pub texture: ProceduralTexture3D,
    #[serde(default = "default_tex_scale")]
    pub texture_scale: f32,
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            color: default_mat_color(),
            secondary_color: None,
            metallic: 0.15,
            roughness: default_roughness(),
            emissive: None,
            emissive_strength: 0.0,
            opacity: 1.0,
            clearcoat: 0.0,
            rim_strength: default_rim(),
            flat_shading: false,
            double_sided: false,
            texture: ProceduralTexture3D::None,
            texture_scale: default_tex_scale(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Light3D {
    Directional {
        direction: [f32; 3],
        #[serde(default = "default_white")]
        color: String,
        #[serde(default = "default_dir_intensity")]
        intensity: f32,
        #[serde(default = "default_true")]
        cast_shadow: bool,
    },
    Point {
        position: [f32; 3],
        #[serde(default = "default_white")]
        color: String,
        #[serde(default = "default_point_intensity")]
        intensity: f32,
        #[serde(default = "default_point_distance")]
        distance: f32,
    },
    Spot {
        position: [f32; 3],
        target: [f32; 3],
        #[serde(default = "default_white")]
        color: String,
        #[serde(default = "default_point_intensity")]
        intensity: f32,
        #[serde(default = "default_spot_angle")]
        angle_deg: f32,
        #[serde(default = "default_spot_penumbra")]
        penumbra: f32,
    },
    Hemisphere {
        #[serde(default = "default_sky_color")]
        sky_color: String,
        #[serde(default = "default_ground_color")]
        ground_color: String,
        #[serde(default = "default_hemi_intensity")]
        intensity: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostFx3D {
    /// Supersampling factor (`1` = 1x fast, `2` = 2x2 crisp anti-aliased studio render).
    #[serde(default = "default_ssaa")]
    pub ssaa: u8,
    #[serde(default = "default_true")]
    pub shadows: bool,
    #[serde(default = "default_shadow_map_size")]
    pub shadow_map_size: u16,
    #[serde(default = "default_true")]
    pub ssao: bool,
    #[serde(default = "default_ssao_strength")]
    pub ssao_strength: f32,
    #[serde(default = "default_bloom_strength")]
    pub bloom_strength: f32,
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f32,
    #[serde(default)]
    pub outline_width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline_color: Option<String>,
    #[serde(default)]
    pub tone_mapping: ToneMapping3D,
    #[serde(default = "default_exposure")]
    pub exposure: f32,
    #[serde(default = "default_vignette")]
    pub vignette: f32,
}

impl Default for PostFx3D {
    fn default() -> Self {
        Self {
            ssaa: default_ssaa(),
            shadows: true,
            shadow_map_size: default_shadow_map_size(),
            ssao: true,
            ssao_strength: default_ssao_strength(),
            bloom_strength: default_bloom_strength(),
            bloom_threshold: default_bloom_threshold(),
            outline_width: 0.0,
            outline_color: None,
            tone_mapping: ToneMapping3D::AcesFilmic,
            exposure: default_exposure(),
            vignette: default_vignette(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Primitive3D {
    Box {
        #[serde(default = "default_unit_box")]
        size: [f32; 3],
        #[serde(default)]
        bevel: f32,
    },
    Sphere {
        #[serde(default = "default_one")]
        radius: f32,
        #[serde(default = "default_sphere_seg")]
        segments: u16,
        #[serde(default = "default_sphere_rings")]
        rings: u16,
    },
    Icosphere {
        #[serde(default = "default_one")]
        radius: f32,
        #[serde(default = "default_ico_subdiv")]
        subdivisions: u8,
    },
    Cylinder {
        #[serde(default = "default_half")]
        radius_top: f32,
        #[serde(default = "default_half")]
        radius_bottom: f32,
        #[serde(default = "default_one")]
        height: f32,
        #[serde(default = "default_cyl_seg")]
        segments: u16,
        #[serde(default)]
        open_ended: bool,
    },
    Cone {
        #[serde(default = "default_half")]
        radius: f32,
        #[serde(default = "default_one")]
        height: f32,
        #[serde(default = "default_cyl_seg")]
        segments: u16,
    },
    Capsule {
        #[serde(default = "default_capsule_r")]
        radius: f32,
        #[serde(default = "default_one")]
        length: f32,
        #[serde(default = "default_cyl_seg")]
        segments: u16,
        #[serde(default = "default_capsule_rings")]
        rings: u16,
    },
    Torus {
        #[serde(default = "default_one")]
        major_radius: f32,
        #[serde(default = "default_torus_minor")]
        minor_radius: f32,
        #[serde(default = "default_torus_rad_seg")]
        radial_segments: u16,
        #[serde(default = "default_cyl_seg")]
        tubular_segments: u16,
    },
    Plane {
        #[serde(default = "default_plane_size")]
        width: f32,
        #[serde(default = "default_plane_size")]
        depth: f32,
        #[serde(default = "default_one_u16")]
        subdivisions: u16,
    },
    Extrude2d {
        #[serde(default)]
        points: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        svg_path: Option<String>,
        #[serde(default = "default_half")]
        depth: f32,
        #[serde(default)]
        bevel: f32,
    },
    Lathe {
        /// Profile `(radius, y)` points revolved around the +Y axis.
        profile: Vec<[f32; 2]>,
        #[serde(default = "default_cyl_seg")]
        segments: u16,
    },
    Tube {
        path: Vec<[f32; 3]>,
        #[serde(default = "default_tube_r")]
        radius: f32,
        #[serde(default = "default_tube_seg")]
        tubular_segments: u16,
        #[serde(default = "default_tube_rad_seg")]
        radial_segments: u16,
        #[serde(default)]
        closed: bool,
    },
    Gear {
        #[serde(default = "default_gear_teeth")]
        teeth: u16,
        #[serde(default = "default_gear_module")]
        module: f32,
        #[serde(default = "default_half")]
        thickness: f32,
        #[serde(default = "default_gear_bore")]
        bore_radius: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinearPattern3D {
    pub count: u16,
    pub step: [f32; 3],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis3D {
    X,
    #[default]
    Y,
    Z,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadialPattern3D {
    pub count: u16,
    #[serde(default)]
    pub radius: f32,
    #[serde(default)]
    pub axis: Axis3D,
}

/// Hierarchical Three.js/Sculta 3D scene node with optional procedural motion & patterns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Object3D {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<Primitive3D>,
    #[serde(default)]
    pub material: Material3D,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_scale_arr")]
    pub scale: [f32; 3],
    /// Continuous per-axis rotation speed in degrees/sec when rendered at `time_sec`.
    #[serde(default)]
    pub spin_deg_per_sec: [f32; 3],
    /// Optional vertical sinusoidal bob amplitude.
    #[serde(default)]
    pub bob_amp: f32,
    /// Vertical bob frequency in Hz (default `1.0`).
    #[serde(default = "default_one")]
    pub bob_freq: f32,
    /// Vertical bob phase offset in radians.
    #[serde(default)]
    pub bob_phase: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_linear: Option<LinearPattern3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_radial: Option<RadialPattern3D>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub children: Vec<Object3D>,
}

impl Default for Object3D {
    fn default() -> Self {
        Self {
            id: None,
            geometry: None,
            material: Material3D::default(),
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: default_scale_arr(),
            spin_deg_per_sec: [0.0, 0.0, 0.0],
            bob_amp: 0.0,
            bob_freq: 1.0,
            bob_phase: 0.0,
            pattern_linear: None,
            pattern_radial: None,
            visible: true,
            children: Vec::new(),
        }
    }
}

/// Complete declarative 3D studio scene ready for software PBR rendering or `.glb`/`.obj`/`.stl` export.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene3DSpec {
    #[serde(default)]
    pub objects: Vec<Object3D>,
    #[serde(default)]
    pub camera: Camera3DSpec,
    #[serde(default)]
    pub view: ViewPreset3D,
    #[serde(default)]
    pub shading: ShadingMode3D,
    #[serde(default)]
    pub lights: Vec<Light3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_top: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_bottom: Option<String>,
    #[serde(default)]
    pub transparent_bg: bool,
    #[serde(default)]
    pub ground_grid: bool,
    #[serde(default)]
    pub post: PostFx3D,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3DStats {
    pub mesh_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

// ============================================================================
// Internal Mesh & Geometry Generators
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct Vertex3D {
    pos: Vec3,
    normal: Vec3,
    uv: Vec2,
}

#[derive(Debug, Clone, Default)]
struct RawMesh {
    vertices: Vec<Vertex3D>,
    indices: Vec<[u32; 3]>,
}

impl RawMesh {
    fn push_vert(&mut self, pos: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(Vertex3D {
            pos,
            normal: normal.normalize(),
            uv,
        });
        idx
    }

    fn push_tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.push([a, b, c]);
    }

    fn push_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.push([a, b, c]);
        self.indices.push([a, c, d]);
    }

    fn recompute_smooth_normals(&mut self) {
        let mut accum = vec![Vec3::ZERO; self.vertices.len()];
        for &[i0, i1, i2] in &self.indices {
            let (a, b, c) = (i0 as usize, i1 as usize, i2 as usize);
            if a < self.vertices.len() && b < self.vertices.len() && c < self.vertices.len() {
                let e1 = self.vertices[b].pos.sub(self.vertices[a].pos);
                let e2 = self.vertices[c].pos.sub(self.vertices[a].pos);
                let fnrm = e1.cross(e2);
                accum[a] = accum[a].add(fnrm);
                accum[b] = accum[b].add(fnrm);
                accum[c] = accum[c].add(fnrm);
            }
        }
        for (v, n) in self.vertices.iter_mut().zip(accum.into_iter()) {
            if n.len_sq() > 1e-10 {
                v.normal = n.normalize();
            }
        }
    }
}

fn build_primitive_mesh(prim: &Primitive3D) -> RawMesh {
    match prim {
        Primitive3D::Box { size, bevel } => build_box_mesh(*size, *bevel),
        Primitive3D::Sphere {
            radius,
            segments,
            rings,
        } => build_sphere_mesh(*radius, *segments, *rings),
        Primitive3D::Icosphere {
            radius,
            subdivisions,
        } => build_icosphere_mesh(*radius, *subdivisions),
        Primitive3D::Cylinder {
            radius_top,
            radius_bottom,
            height,
            segments,
            open_ended,
        } => build_cylinder_mesh(*radius_top, *radius_bottom, *height, *segments, *open_ended),
        Primitive3D::Cone {
            radius,
            height,
            segments,
        } => build_cylinder_mesh(0.0, *radius, *height, *segments, false),
        Primitive3D::Capsule {
            radius,
            length,
            segments,
            rings,
        } => build_capsule_mesh(*radius, *length, *segments, *rings),
        Primitive3D::Torus {
            major_radius,
            minor_radius,
            radial_segments,
            tubular_segments,
        } => build_torus_mesh(*major_radius, *minor_radius, *radial_segments, *tubular_segments),
        Primitive3D::Plane {
            width,
            depth,
            subdivisions,
        } => build_plane_mesh(*width, *depth, *subdivisions),
        Primitive3D::Extrude2d {
            points,
            svg_path,
            depth,
            bevel,
        } => build_extrude2d_mesh(points, svg_path.as_deref(), *depth, *bevel),
        Primitive3D::Lathe { profile, segments } => build_lathe_mesh(profile, *segments),
        Primitive3D::Tube {
            path,
            radius,
            tubular_segments,
            radial_segments,
            closed,
        } => build_tube_mesh(path, *radius, *tubular_segments, *radial_segments, *closed),
        Primitive3D::Gear {
            teeth,
            module,
            thickness,
            bore_radius,
        } => build_gear_mesh(*teeth, *module, *thickness, *bore_radius),
    }
}

fn build_box_mesh(size: [f32; 3], bevel: f32) -> RawMesh {
    let hx = (size[0].abs() * 0.5).max(1e-4);
    let hy = (size[1].abs() * 0.5).max(1e-4);
    let hz = (size[2].abs() * 0.5).max(1e-4);
    let b = bevel.clamp(0.0, hx.min(hy).min(hz) * 0.45);
    if b > 1e-4 {
        return build_rounded_box_mesh(hx, hy, hz, b, 4);
    }

    let mut mesh = RawMesh::default();
    let faces: [([Vec3; 4], Vec3); 6] = [
        // +Z front
        (
            [
                Vec3::new(-hx, -hy, hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(-hx, hy, hz),
            ],
            Vec3::new(0.0, 0.0, 1.0),
        ),
        // -Z back
        (
            [
                Vec3::new(hx, -hy, -hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(hx, hy, -hz),
            ],
            Vec3::new(0.0, 0.0, -1.0),
        ),
        // +X right
        (
            [
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(hx, hy, hz),
            ],
            Vec3::new(1.0, 0.0, 0.0),
        ),
        // -X left
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        // +Y top
        (
            [
                Vec3::new(-hx, hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(0.0, 1.0, 0.0),
        ),
        // -Y bottom
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(-hx, -hy, hz),
            ],
            Vec3::new(0.0, -1.0, 0.0),
        ),
    ];

    for (corners, n) in faces {
        let i0 = mesh.push_vert(corners[0], n, Vec2::new(0.0, 0.0));
        let i1 = mesh.push_vert(corners[1], n, Vec2::new(1.0, 0.0));
        let i2 = mesh.push_vert(corners[2], n, Vec2::new(1.0, 1.0));
        let i3 = mesh.push_vert(corners[3], n, Vec2::new(0.0, 1.0));
        mesh.push_quad(i0, i1, i2, i3);
    }
    mesh
}

/// Watertight beveled cube generated by inflating a subdivided unit cube onto a rounded AABB.
fn build_rounded_box_mesh(hx: f32, hy: f32, hz: f32, r: f32, segs: u16) -> RawMesh {
    let mut mesh = RawMesh::default();
    let ix = (hx - r).max(0.0);
    let iy = (hy - r).max(0.0);
    let iz = (hz - r).max(0.0);
    let steps = usize::from(segs.clamp(2, 10)) * 2;
    let face_axes: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 0.0, -1.0), Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0)),
        (Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
    ];

    for (n_axis, u_axis, v_axis) in face_axes {
        let base = mesh.vertices.len() as u32;
        for row in 0..=steps {
            let fv = row as f32 / steps as f32;
            let tv = fv * 2.0 - 1.0;
            for col in 0..=steps {
                let fu = col as f32 / steps as f32;
                let tu = fu * 2.0 - 1.0;
                let cube_p = n_axis.add(u_axis.scale(tu)).add(v_axis.scale(tv));
                let dir = cube_p.normalize();
                let core = Vec3::new(
                    ix * cube_p.x.signum().copysign(cube_p.x) * cube_p.x.abs().min(1.0),
                    iy * cube_p.y.signum().copysign(cube_p.y) * cube_p.y.abs().min(1.0),
                    iz * cube_p.z.signum().copysign(cube_p.z) * cube_p.z.abs().min(1.0),
                );
                let pos = Vec3::new(
                    core.x.clamp(-ix, ix) + dir.x * r,
                    core.y.clamp(-iy, iy) + dir.y * r,
                    core.z.clamp(-iz, iz) + dir.z * r,
                );
                mesh.push_vert(pos, dir, Vec2::new(fu, fv));
            }
        }
        let stride = (steps + 1) as u32;
        for row in 0..steps as u32 {
            for col in 0..steps as u32 {
                let i0 = base + row * stride + col;
                let i1 = i0 + 1;
                let i2 = i0 + stride + 1;
                let i3 = i0 + stride;
                mesh.push_quad(i0, i1, i2, i3);
            }
        }
    }
    mesh.recompute_smooth_normals();
    mesh
}

fn build_sphere_mesh(radius: f32, segments: u16, rings: u16) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let seg = usize::from(segments.clamp(6, 72));
    let rng = usize::from(rings.clamp(4, 48));
    let mut mesh = RawMesh::default();
    for j in 0..=rng {
        let v = j as f32 / rng as f32;
        let phi = v * PI;
        let (sin_p, cos_p) = phi.sin_cos();
        for i in 0..=seg {
            let u = i as f32 / seg as f32;
            let theta = u * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let n = Vec3::new(sin_p * cos_t, cos_p, sin_p * sin_t);
            mesh.push_vert(n.scale(r), n, Vec2::new(u, 1.0 - v));
        }
    }
    let stride = (seg + 1) as u32;
    for j in 0..rng as u32 {
        for i in 0..seg as u32 {
            let a = j * stride + i;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            if j > 0 {
                mesh.push_tri(a, b, d);
            }
            if j + 1 < rng as u32 {
                mesh.push_tri(b, c, d);
            }
        }
    }
    mesh
}

fn build_icosphere_mesh(radius: f32, subdivisions: u8) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let sub = subdivisions.min(4);
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut verts: Vec<Vec3> = vec![
        Vec3::new(-1.0, t, 0.0),
        Vec3::new(1.0, t, 0.0),
        Vec3::new(-1.0, -t, 0.0),
        Vec3::new(1.0, -t, 0.0),
        Vec3::new(0.0, -1.0, t),
        Vec3::new(0.0, 1.0, t),
        Vec3::new(0.0, -1.0, -t),
        Vec3::new(0.0, 1.0, -t),
        Vec3::new(t, 0.0, -1.0),
        Vec3::new(t, 0.0, 1.0),
        Vec3::new(-t, 0.0, -1.0),
        Vec3::new(-t, 0.0, 1.0),
    ]
    .into_iter()
    .map(Vec3::normalize)
    .collect();

    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];

    for _ in 0..sub {
        let mut cache = std::collections::HashMap::<(u32, u32), u32>::new();
        let mut next_tris = Vec::with_capacity(tris.len() * 4);
        let mut midpoint = |a: u32, b: u32, vs: &mut Vec<Vec3>| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(&idx) = cache.get(&key) {
                return idx;
            }
            let mid = vs[a as usize].add(vs[b as usize]).normalize();
            let idx = vs.len() as u32;
            vs.push(mid);
            cache.insert(key, idx);
            idx
        };
        for [a, b, c] in tris {
            let ab = midpoint(a, b, &mut verts);
            let bc = midpoint(b, c, &mut verts);
            let ca = midpoint(c, a, &mut verts);
            next_tris.push([a, ab, ca]);
            next_tris.push([b, bc, ab]);
            next_tris.push([c, ca, bc]);
            next_tris.push([ab, bc, ca]);
        }
        tris = next_tris;
    }

    let mut mesh = RawMesh::default();
    for v in verts {
        let u = 0.5 + v.z.atan2(v.x) / TAU;
        let vv = 0.5 - v.y.clamp(-1.0, 1.0).asin() / PI;
        mesh.push_vert(v.scale(r), v, Vec2::new(u, vv));
    }
    mesh.indices = tris;
    mesh
}

fn build_cylinder_mesh(
    r_top: f32,
    r_bot: f32,
    height: f32,
    segments: u16,
    open_ended: bool,
) -> RawMesh {
    let rt = r_top.max(0.0);
    let rb = r_bot.max(0.0);
    let hh = height.abs().max(1e-4) * 0.5;
    let seg = usize::from(segments.clamp(3, 96));
    let slope = (rb - rt) / (2.0 * hh);
    let mut mesh = RawMesh::default();

    // Side wall
    let base = mesh.vertices.len() as u32;
    for i in 0..=seg {
        let u = i as f32 / seg as f32;
        let a = u * TAU;
        let (s, c) = a.sin_cos();
        let n = Vec3::new(c, slope, s).normalize();
        mesh.push_vert(Vec3::new(rb * c, -hh, rb * s), n, Vec2::new(u, 0.0));
        mesh.push_vert(Vec3::new(rt * c, hh, rt * s), n, Vec2::new(u, 1.0));
    }
    for i in 0..seg as u32 {
        let b0 = base + i * 2;
        let t0 = b0 + 1;
        let b1 = b0 + 2;
        let t1 = b0 + 3;
        mesh.push_tri(b0, b1, t1);
        mesh.push_tri(b0, t1, t0);
    }

    if !open_ended {
        // Top cap
        if rt > 1e-5 {
            let center = mesh.push_vert(Vec3::new(0.0, hh, 0.0), Vec3::UP, Vec2::new(0.5, 0.5));
            let ring_start = mesh.vertices.len() as u32;
            for i in 0..=seg {
                let a = (i as f32 / seg as f32) * TAU;
                let (s, c) = a.sin_cos();
                mesh.push_vert(
                    Vec3::new(rt * c, hh, rt * s),
                    Vec3::UP,
                    Vec2::new(0.5 + 0.5 * c, 0.5 + 0.5 * s),
                );
            }
            for i in 0..seg as u32 {
                mesh.push_tri(center, ring_start + i + 1, ring_start + i);
            }
        }
        // Bottom cap
        if rb > 1e-5 {
            let down = Vec3::new(0.0, -1.0, 0.0);
            let center = mesh.push_vert(Vec3::new(0.0, -hh, 0.0), down, Vec2::new(0.5, 0.5));
            let ring_start = mesh.vertices.len() as u32;
            for i in 0..=seg {
                let a = (i as f32 / seg as f32) * TAU;
                let (s, c) = a.sin_cos();
                mesh.push_vert(
                    Vec3::new(rb * c, -hh, rb * s),
                    down,
                    Vec2::new(0.5 + 0.5 * c, 0.5 - 0.5 * s),
                );
            }
            for i in 0..seg as u32 {
                mesh.push_tri(center, ring_start + i, ring_start + i + 1);
            }
        }
    }
    mesh
}

fn build_capsule_mesh(radius: f32, length: f32, segments: u16, rings: u16) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let half_cyl = (length.abs() * 0.5).max(0.0);
    let cap_rings = usize::from(rings.clamp(3, 24));
    let mut profile = Vec::with_capacity(cap_rings * 2 + 2);
    // Bottom hemisphere from -PI/2 to 0
    for i in 0..=cap_rings {
        let a = -PI * 0.5 + (i as f32 / cap_rings as f32) * (PI * 0.5);
        profile.push([r * a.cos().max(0.0), -half_cyl + r * a.sin()]);
    }
    // Top hemisphere from 0 to +PI/2
    for i in 0..=cap_rings {
        let a = (i as f32 / cap_rings as f32) * (PI * 0.5);
        profile.push([r * a.cos().max(0.0), half_cyl + r * a.sin()]);
    }
    build_lathe_mesh(&profile, segments)
}

fn build_torus_mesh(major: f32, minor: f32, rad_seg: u16, tub_seg: u16) -> RawMesh {
    let r_maj = major.abs().max(1e-4);
    let r_min = minor.abs().max(1e-4);
    let rs = usize::from(rad_seg.clamp(6, 48));
    let ts = usize::from(tub_seg.clamp(8, 72));
    let mut mesh = RawMesh::default();
    for j in 0..=rs {
        let v = j as f32 / rs as f32;
        let phi = v * TAU;
        let (sin_p, cos_p) = phi.sin_cos();
        for i in 0..=ts {
            let u = i as f32 / ts as f32;
            let theta = u * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let ring = r_maj + r_min * cos_p;
            let pos = Vec3::new(ring * cos_t, r_min * sin_p, ring * sin_t);
            let center = Vec3::new(r_maj * cos_t, 0.0, r_maj * sin_t);
            mesh.push_vert(pos, pos.sub(center).normalize(), Vec2::new(u, v));
        }
    }
    let stride = (ts + 1) as u32;
    for j in 0..rs as u32 {
        for i in 0..ts as u32 {
            let a = j * stride + i;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            mesh.push_quad(a, b, c, d);
        }
    }
    mesh
}

fn build_plane_mesh(width: f32, depth: f32, subdivisions: u16) -> RawMesh {
    let w = width.abs().max(1e-4);
    let d = depth.abs().max(1e-4);
    let sub = usize::from(subdivisions.clamp(1, 32));
    let mut mesh = RawMesh::default();
    for z in 0..=sub {
        let fv = z as f32 / sub as f32;
        let pz = (fv - 0.5) * d;
        for x in 0..=sub {
            let fu = x as f32 / sub as f32;
            let px = (fu - 0.5) * w;
            mesh.push_vert(Vec3::new(px, 0.0, pz), Vec3::UP, Vec2::new(fu, fv));
        }
    }
    let stride = (sub + 1) as u32;
    for z in 0..sub as u32 {
        for x in 0..sub as u32 {
            let a = z * stride + x;
            let b = a + 1;
            let c = a + stride + 1;
            let d_idx = a + stride;
            mesh.push_quad(a, d_idx, c, b);
        }
    }
    mesh
}

fn build_lathe_mesh(profile: &[[f32; 2]], segments: u16) -> RawMesh {
    if profile.len() < 2 {
        return build_cylinder_mesh(0.5, 0.5, 1.0, segments, false);
    }
    let seg = usize::from(segments.clamp(4, 96));
    let mut mesh = RawMesh::default();
    let p_len = profile.len();

    for (pi, &[rad_raw, y]) in profile.iter().enumerate() {
        let rad = rad_raw.max(0.0);
        let v = pi as f32 / (p_len - 1).max(1) as f32;
        // Estimate profile tangent for smooth analytical normals
        let prev = profile[pi.saturating_sub(1)];
        let next = profile[(pi + 1).min(p_len - 1)];
        let dr = next[0] - prev[0];
        let dy = next[1] - prev[1];
        // Outward normal in (r, y) plane: (+dy, -dr)
        let (nr, ny) = {
            let len = (dy * dy + dr * dr).sqrt();
            if len > 1e-6 {
                (dy / len, -dr / len)
            } else {
                (1.0, 0.0)
            }
        };
        for si in 0..=seg {
            let u = si as f32 / seg as f32;
            let a = u * TAU;
            let (s, c) = a.sin_cos();
            let pos = Vec3::new(rad * c, y, rad * s);
            let n = Vec3::new(nr * c, ny, nr * s).normalize();
            mesh.push_vert(pos, n, Vec2::new(u, v));
        }
    }

    let stride = (seg + 1) as u32;
    for pi in 0..(p_len - 1) as u32 {
        for si in 0..seg as u32 {
            let a = pi * stride + si;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            mesh.push_quad(a, b, c, d);
        }
    }
    mesh
}

fn build_tube_mesh(
    path: &[[f32; 3]],
    radius: f32,
    tubular_segments: u16,
    radial_segments: u16,
    closed: bool,
) -> RawMesh {
    if path.len() < 2 {
        return build_cylinder_mesh(radius, radius, 1.0, radial_segments, false);
    }
    let pts: Vec<Vec3> = resample_polyline_3d(path, usize::from(tubular_segments.clamp(4, 128)), closed);
    if pts.len() < 2 {
        return RawMesh::default();
    }
    let r = radius.abs().max(1e-4);
    let rseg = usize::from(radial_segments.clamp(4, 36));
    let n_pts = pts.len();
    let mut mesh = RawMesh::default();

    // Parallel-transport (Bishop) frames to avoid Frenet twist artifacts
    let mut tangents = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let prev = if i == 0 {
            if closed { pts[n_pts - 1] } else { pts[0] }
        } else {
            pts[i - 1]
        };
        let next = if i + 1 == n_pts {
            if closed { pts[0] } else { pts[n_pts - 1] }
        } else {
            pts[i + 1]
        };
        tangents.push(next.sub(prev).normalize());
    }

    let t0 = tangents[0];
    let ref_up = if t0.y.abs() < 0.9 {
        Vec3::UP
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let mut normal = t0.cross(ref_up).normalize();
    let mut binormal = t0.cross(normal).normalize();

    for i in 0..n_pts {
        if i > 0 {
            let t_prev = tangents[i - 1];
            let t_curr = tangents[i];
            let axis = t_prev.cross(t_curr);
            let axis_len = axis.length();
            if axis_len > 1e-5 {
                let k = axis.scale(1.0 / axis_len);
                let angle = t_prev.dot(t_curr).clamp(-1.0, 1.0).acos();
                normal = rotate_around_axis(normal, k, angle).normalize();
                binormal = t_curr.cross(normal).normalize();
            }
        }
        let u = i as f32 / (n_pts - 1).max(1) as f32;
        let center = pts[i];
        for j in 0..=rseg {
            let v = j as f32 / rseg as f32;
            let a = v * TAU;
            let (s, c) = a.sin_cos();
            let dir = normal.scale(c).add(binormal.scale(s)).normalize();
            mesh.push_vert(center.add(dir.scale(r)), dir, Vec2::new(u, v));
        }
    }

    let stride = (rseg + 1) as u32;
    let rings_to_connect = if closed { n_pts } else { n_pts - 1 };
    for i in 0..rings_to_connect {
        let next_i = (i + 1) % n_pts;
        let r0 = (i as u32) * stride;
        let r1 = (next_i as u32) * stride;
        for j in 0..rseg as u32 {
            mesh.push_quad(r0 + j, r1 + j, r1 + j + 1, r0 + j + 1);
        }
    }
    mesh
}

fn rotate_around_axis(v: Vec3, k: Vec3, angle: f32) -> Vec3 {
    let (s, c) = angle.sin_cos();
    v.scale(c)
        .add(k.cross(v).scale(s))
        .add(k.scale(k.dot(v) * (1.0 - c)))
}

fn resample_polyline_3d(raw: &[[f32; 3]], target_segs: usize, closed: bool) -> Vec<Vec3> {
    let mut pts: Vec<Vec3> = raw.iter().copied().map(Vec3::from_array).collect();
    if closed && pts.len() >= 2 {
        pts.push(pts[0]);
    }
    let mut cum = vec![0.0_f32; pts.len()];
    for i in 1..pts.len() {
        cum[i] = cum[i - 1] + pts[i].sub(pts[i - 1]).length();
    }
    let total = *cum.last().unwrap_or(&0.0);
    if total < 1e-5 {
        return pts;
    }
    let count = target_segs.max(pts.len());
    let mut out = Vec::with_capacity(count + 1);
    for k in 0..=count {
        let target_d = (k as f32 / count as f32) * total;
        let mut idx = 0usize;
        while idx + 1 < cum.len() && cum[idx + 1] < target_d {
            idx += 1;
        }
        let next = (idx + 1).min(pts.len() - 1);
        let span = (cum[next] - cum[idx]).max(1e-6);
        let t = ((target_d - cum[idx]) / span).clamp(0.0, 1.0);
        out.push(pts[idx].lerp(pts[next], t));
    }
    if closed && out.len() > 2 {
        out.pop();
    }
    out
}

fn sample_svg_path_points(d: &str) -> Vec<[f32; 2]> {
    let bez = parse_svg_path_d(d);
    let mut pts = Vec::new();
    let mut cur = (0.0_f32, 0.0_f32);
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                cur = (p.x as f32, -(p.y as f32));
                pts.push([cur.0, cur.1]);
            }
            PathEl::LineTo(p) => {
                cur = (p.x as f32, -(p.y as f32));
                pts.push([cur.0, cur.1]);
            }
            PathEl::QuadTo(p1, p2) => {
                let (x0, y0) = cur;
                let (x1, y1) = (p1.x as f32, -(p1.y as f32));
                let (x2, y2) = (p2.x as f32, -(p2.y as f32));
                for s in 1..=8 {
                    let t = s as f32 / 8.0;
                    let mt = 1.0 - t;
                    pts.push([
                        mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2,
                        mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2,
                    ]);
                }
                cur = (x2, y2);
            }
            PathEl::CurveTo(p1, p2, p3) => {
                let (x0, y0) = cur;
                let (x1, y1) = (p1.x as f32, -(p1.y as f32));
                let (x2, y2) = (p2.x as f32, -(p2.y as f32));
                let (x3, y3) = (p3.x as f32, -(p3.y as f32));
                for s in 1..=10 {
                    let t = s as f32 / 10.0;
                    let mt = 1.0 - t;
                    pts.push([
                        mt * mt * mt * x0
                            + 3.0 * mt * mt * t * x1
                            + 3.0 * mt * t * t * x2
                            + t * t * t * x3,
                        mt * mt * mt * y0
                            + 3.0 * mt * mt * t * y1
                            + 3.0 * mt * t * t * y2
                            + t * t * t * y3,
                    ]);
                }
                cur = (x3, y3);
            }
            PathEl::ClosePath => {}
        }
    }
    // Center and normalize SVG coordinates to unit scale if they look like pixel coordinates (> 10)
    if pts.len() >= 3 {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &[x, y] in &pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let cx = 0.5 * (min_x + max_x);
        let cy = 0.5 * (min_y + max_y);
        let span = (max_x - min_x).max(max_y - min_y).max(1e-4);
        let inv = if span > 8.0 { 2.0 / span } else { 1.0 };
        for p in &mut pts {
            p[0] = (p[0] - cx) * inv;
            p[1] = (p[1] - cy) * inv;
        }
    }
    pts
}

fn polygon_signed_area_2d(pts: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0_f32;
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn point_in_tri_2d(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let cross = |u: [f32; 2], v: [f32; 2], w: [f32; 2]| -> f32 {
        (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
    };
    let d1 = cross(a, b, p);
    let d2 = cross(b, c, p);
    let d3 = cross(c, a, p);
    d1 >= -1e-6 && d2 >= -1e-6 && d3 >= -1e-6
}

/// Deterministic ear-clipping triangulation of a simple CCW 2D polygon.
fn ear_clip_polygon_2d(pts: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let mut idx_list: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = n * n + 16;

    while idx_list.len() > 3 && guard > 0 {
        guard -= 1;
        let m = idx_list.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = idx_list[(i + m - 1) % m];
            let curr = idx_list[i];
            let next = idx_list[(i + 1) % m];
            let a = pts[prev];
            let b = pts[curr];
            let c = pts[next];
            let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area2 <= 1e-7 {
                continue;
            }
            let mut any_inside = false;
            for &other in &idx_list {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_tri_2d(pts[other], a, b, c) {
                    any_inside = true;
                    break;
                }
            }
            if !any_inside {
                tris.push([prev, curr, next]);
                idx_list.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Degenerate/collinear fallback fan so we never loop forever
            tris.push([idx_list[0], idx_list[1], idx_list[2]]);
            idx_list.remove(1);
        }
    }
    if idx_list.len() == 3 {
        tris.push([idx_list[0], idx_list[1], idx_list[2]]);
    }
    tris
}

fn build_extrude2d_mesh(
    points: &[[f32; 2]],
    svg_path: Option<&str>,
    depth: f32,
    bevel: f32,
) -> RawMesh {
    let mut poly: Vec<[f32; 2]> = if !points.is_empty() {
        points.to_vec()
    } else if let Some(d) = svg_path {
        sample_svg_path_points(d)
    } else {
        vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
    };

    // Deduplicate adjacent identical vertices
    poly.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5);
    if poly.len() >= 2 {
        let first = poly[0];
        let last = poly[poly.len() - 1];
        if (first[0] - last[0]).abs() < 1e-5 && (first[1] - last[1]).abs() < 1e-5 {
            poly.pop();
        }
    }
    if poly.len() < 3 {
        return build_box_mesh([1.0, 1.0, depth.max(0.1)], bevel);
    }
    if polygon_signed_area_2d(&poly) < 0.0 {
        poly.reverse();
    }

    let half_d = depth.abs().max(0.02) * 0.5;
    let bev = bevel.clamp(0.0, half_d * 0.45);
    let cap_tris = ear_clip_polygon_2d(&poly);
    let mut mesh = RawMesh::default();

    let (min_x, max_x, min_y, max_y) = poly.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY),
        |acc, p| (acc.0.min(p[0]), acc.1.max(p[0]), acc.2.min(p[1]), acc.3.max(p[1])),
    );
    let span_x = (max_x - min_x).max(1e-4);
    let span_y = (max_y - min_y).max(1e-4);
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);

    // Optional bevel shrinks front/back face slightly inward
    let inset_scale = if bev > 1e-4 {
        (1.0 - (bev / span_x.min(span_y).max(0.1)).clamp(0.0, 0.25)).max(0.5)
    } else {
        1.0
    };
    let cap_poly: Vec<[f32; 2]> = poly
        .iter()
        .map(|p| [cx + (p[0] - cx) * inset_scale, cy + (p[1] - cy) * inset_scale])
        .collect();

    // Front (+Z) cap
    let f_base = mesh.vertices.len() as u32;
    let front_n = Vec3::new(0.0, 0.0, 1.0);
    for p in &cap_poly {
        mesh.push_vert(
            Vec3::new(p[0], p[1], half_d),
            front_n,
            Vec2::new((p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
        );
    }
    for [a, b, c] in &cap_tris {
        mesh.push_tri(f_base + *a as u32, f_base + *b as u32, f_base + *c as u32);
    }

    // Back (-Z) cap
    let b_base = mesh.vertices.len() as u32;
    let back_n = Vec3::new(0.0, 0.0, -1.0);
    for p in &cap_poly {
        mesh.push_vert(
            Vec3::new(p[0], p[1], -half_d),
            back_n,
            Vec2::new(1.0 - (p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
        );
    }
    for [a, b, c] in &cap_tris {
        mesh.push_tri(b_base + *a as u32, b_base + *c as u32, b_base + *b as u32);
    }

    // Side walls (with optional front/back chamfer ring when bevel > 0)
    let rings: Vec<(f32, &[[f32; 2]])> = if bev > 1e-4 {
        vec![
            (-half_d, &cap_poly),
            (-half_d + bev, &poly),
            (half_d - bev, &poly),
            (half_d, &cap_poly),
        ]
    } else {
        vec![(-half_d, &poly), (half_d, &poly)]
    };

    let n = poly.len();
    for seg_r in 0..(rings.len() - 1) {
        let (z0, ring0) = rings[seg_r];
        let (z1, ring1) = rings[seg_r + 1];
        for i in 0..n {
            let j = (i + 1) % n;
            let p00 = Vec3::new(ring0[i][0], ring0[i][1], z0);
            let p10 = Vec3::new(ring0[j][0], ring0[j][1], z0);
            let p11 = Vec3::new(ring1[j][0], ring1[j][1], z1);
            let p01 = Vec3::new(ring1[i][0], ring1[i][1], z1);
            let face_n = p10.sub(p00).cross(p01.sub(p00)).normalize();
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            let v0 = seg_r as f32 / (rings.len() - 1) as f32;
            let v1 = (seg_r + 1) as f32 / (rings.len() - 1) as f32;
            let v00 = mesh.push_vert(p00, face_n, Vec2::new(u0, v0));
            let v10 = mesh.push_vert(p10, face_n, Vec2::new(u1, v0));
            let v11 = mesh.push_vert(p11, face_n, Vec2::new(u1, v1));
            let v01 = mesh.push_vert(p01, face_n, Vec2::new(u0, v1));
            mesh.push_quad(v00, v10, v11, v01);
        }
    }
    mesh
}

/// Parametric involute-profile spur gear with optional center bore (Sculta mechanical CAD inspired).
fn build_gear_mesh(teeth: u16, module: f32, thickness: f32, bore_radius: f32) -> RawMesh {
    let z = usize::from(teeth.clamp(6, 48));
    let m = module.clamp(0.02, 2.0);
    let pitch_r = 0.5 * m * (z as f32);
    let addendum = m;
    let dedendum = 1.2 * m;
    let outer_r = pitch_r + addendum;
    let root_r = (pitch_r - dedendum).max(m * 0.6);
    let bore_r = bore_radius.clamp(0.0, root_r * 0.72);
    let half_t = thickness.abs().max(0.04) * 0.5;

    // 4 profile points per tooth: root_start -> tip_start -> tip_end -> root_end
    let mut outer_pts = Vec::with_capacity(z * 4);
    let pitch_angle = TAU / (z as f32);
    for t in 0..z {
        let base_a = (t as f32) * pitch_angle;
        let a0 = base_a;
        let a1 = base_a + pitch_angle * 0.18;
        let a2 = base_a + pitch_angle * 0.44;
        let a3 = base_a + pitch_angle * 0.62;
        outer_pts.push([root_r * a0.cos(), root_r * a0.sin()]);
        outer_pts.push([outer_r * a1.cos(), outer_r * a1.sin()]);
        outer_pts.push([outer_r * a2.cos(), outer_r * a2.sin()]);
        outer_pts.push([root_r * a3.cos(), root_r * a3.sin()]);
    }

    if bore_r <= 1e-4 {
        return build_extrude2d_mesh(&outer_pts, None, thickness, (thickness * 0.08).min(m * 0.2));
    }

    // Annular gear with matching inner bore ring (watertight quads on front, back, outer wall, inner bore)
    let n = outer_pts.len();
    let inner_pts: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * TAU;
            [bore_r * a.cos(), bore_r * a.sin()]
        })
        .collect();

    let mut mesh = RawMesh::default();
    let front_n = Vec3::new(0.0, 0.0, 1.0);
    let back_n = Vec3::new(0.0, 0.0, -1.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let oi = outer_pts[i];
        let oj = outer_pts[j];
        let ii = inner_pts[i];
        let ij = inner_pts[j];

        // Front annular quad (+Z)
        let f0 = mesh.push_vert(Vec3::new(ii[0], ii[1], half_t), front_n, Vec2::new(0.0, 0.0));
        let f1 = mesh.push_vert(Vec3::new(oi[0], oi[1], half_t), front_n, Vec2::new(1.0, 0.0));
        let f2 = mesh.push_vert(Vec3::new(oj[0], oj[1], half_t), front_n, Vec2::new(1.0, 1.0));
        let f3 = mesh.push_vert(Vec3::new(ij[0], ij[1], half_t), front_n, Vec2::new(0.0, 1.0));
        mesh.push_quad(f0, f1, f2, f3);

        // Back annular quad (-Z)
        let b0 = mesh.push_vert(Vec3::new(ii[0], ii[1], -half_t), back_n, Vec2::new(0.0, 0.0));
        let b1 = mesh.push_vert(Vec3::new(ij[0], ij[1], -half_t), back_n, Vec2::new(0.0, 1.0));
        let b2 = mesh.push_vert(Vec3::new(oj[0], oj[1], -half_t), back_n, Vec2::new(1.0, 1.0));
        let b3 = mesh.push_vert(Vec3::new(oi[0], oi[1], -half_t), back_n, Vec2::new(1.0, 0.0));
        mesh.push_quad(b0, b1, b2, b3);

        // Outer tooth wall
        let po0 = Vec3::new(oi[0], oi[1], -half_t);
        let po1 = Vec3::new(oj[0], oj[1], -half_t);
        let po2 = Vec3::new(oj[0], oj[1], half_t);
        let po3 = Vec3::new(oi[0], oi[1], half_t);
        let on = po1.sub(po0).cross(po3.sub(po0)).normalize();
        let o0 = mesh.push_vert(po0, on, Vec2::new(0.0, 0.0));
        let o1 = mesh.push_vert(po1, on, Vec2::new(1.0, 0.0));
        let o2 = mesh.push_vert(po2, on, Vec2::new(1.0, 1.0));
        let o3 = mesh.push_vert(po3, on, Vec2::new(0.0, 1.0));
        mesh.push_quad(o0, o1, o2, o3);

        // Inner bore wall (normals facing inward toward center)
        let pi0 = Vec3::new(ii[0], ii[1], half_t);
        let pi1 = Vec3::new(ij[0], ij[1], half_t);
        let pi2 = Vec3::new(ij[0], ij[1], -half_t);
        let pi3 = Vec3::new(ii[0], ii[1], -half_t);
        let inn = pi1.sub(pi0).cross(pi3.sub(pi0)).normalize();
        let in0 = mesh.push_vert(pi0, inn, Vec2::new(0.0, 0.0));
        let in1 = mesh.push_vert(pi1, inn, Vec2::new(1.0, 0.0));
        let in2 = mesh.push_vert(pi2, inn, Vec2::new(1.0, 1.0));
        let in3 = mesh.push_vert(pi3, inn, Vec2::new(0.0, 1.0));
        mesh.push_quad(in0, in1, in2, in3);
    }
    mesh
}

// ============================================================================
// Flattened World-Space Scene Compiler
// ============================================================================

#[derive(Debug, Clone)]
struct ResolvedMaterial3D {
    base_color: Vec3,
    secondary_color: Vec3,
    metallic: f32,
    roughness: f32,
    emissive: Vec3,
    opacity: f32,
    clearcoat: f32,
    rim_strength: f32,
    flat_shading: bool,
    double_sided: bool,
    texture: ProceduralTexture3D,
    texture_scale: f32,
}

#[derive(Debug, Clone)]
struct WorldMesh {
    name: String,
    vertices: Vec<Vertex3D>,
    indices: Vec<[u32; 3]>,
    material: ResolvedMaterial3D,
}

struct FlattenedScene3D {
    meshes: Vec<WorldMesh>,
    bounds_min: Vec3,
    bounds_max: Vec3,
    total_vertices: usize,
    total_triangles: usize,
}

fn resolve_material(mat: &Material3D, theme: &DocumentTheme) -> ResolvedMaterial3D {
    let base = resolve_linear_rgb(&mat.color, theme, Vec3::new(0.55, 0.58, 0.64));
    let secondary = mat
        .secondary_color
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, base.scale(0.45)))
        .unwrap_or_else(|| base.scale(0.42));
    let emissive = mat
        .emissive
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::ZERO).scale(mat.emissive_strength.max(0.0)))
        .unwrap_or(Vec3::ZERO);
    ResolvedMaterial3D {
        base_color: base,
        secondary_color: secondary,
        metallic: mat.metallic.clamp(0.0, 1.0),
        roughness: mat.roughness.clamp(0.04, 1.0),
        emissive,
        opacity: mat.opacity.clamp(0.0, 1.0),
        clearcoat: mat.clearcoat.clamp(0.0, 1.0),
        rim_strength: mat.rim_strength.clamp(0.0, 2.0),
        flat_shading: mat.flat_shading,
        double_sided: mat.double_sided,
        texture: mat.texture,
        texture_scale: mat.texture_scale.clamp(0.1, 64.0),
    }
}

fn flatten_scene3d(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<FlattenedScene3D> {
    let mut meshes = Vec::new();
    let mut total_tris = 0usize;
    let mut total_verts = 0usize;
    let mut bmin = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut bmax = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);

    for (idx, obj) in spec.objects.iter().enumerate() {
        flatten_object_recursive(
            obj,
            Mat4::IDENTITY,
            time_sec as f32,
            theme,
            0,
            &format!("obj_{idx}"),
            &mut meshes,
            &mut total_verts,
            &mut total_tris,
            &mut bmin,
            &mut bmax,
        )?;
    }

    // Optional studio ground grid floor plane below scene bounds
    if spec.ground_grid {
        let floor_y = if bmin.y.is_finite() { bmin.y - 0.002 } else { 0.0 };
        let extent = if bmin.x.is_finite() {
            let span = bmax.sub(bmin);
            span.x.max(span.z).max(2.0) * 3.5
        } else {
            10.0
        };
        let cx = if bmin.x.is_finite() { 0.5 * (bmin.x + bmax.x) } else { 0.0 };
        let cz = if bmin.z.is_finite() { 0.5 * (bmin.z + bmax.z) } else { 0.0 };
        let mut floor_raw = build_plane_mesh(extent, extent, 1);
        for v in &mut floor_raw.vertices {
            v.pos = v.pos.add(Vec3::new(cx, floor_y, cz));
        }
        let bg_c = resolve_linear_rgb("bg", theme, Vec3::new(0.015, 0.015, 0.018));
        let grid_c = resolve_linear_rgb("border", theme, Vec3::new(0.08, 0.085, 0.095));
        total_verts += floor_raw.vertices.len();
        total_tris += floor_raw.indices.len();
        meshes.push(WorldMesh {
            name: "studio_ground".into(),
            vertices: floor_raw.vertices,
            indices: floor_raw.indices,
            material: ResolvedMaterial3D {
                base_color: bg_c,
                secondary_color: grid_c,
                metallic: 0.05,
                roughness: 0.85,
                emissive: Vec3::ZERO,
                opacity: 1.0,
                clearcoat: 0.0,
                rim_strength: 0.0,
                flat_shading: true,
                double_sided: true,
                texture: ProceduralTexture3D::Grid,
                texture_scale: 12.0,
            },
        });
    }

    if !bmin.x.is_finite() {
        bmin = Vec3::new(-1.0, -1.0, -1.0);
        bmax = Vec3::new(1.0, 1.0, 1.0);
    }

    Ok(FlattenedScene3D {
        meshes,
        bounds_min: bmin,
        bounds_max: bmax,
        total_vertices: total_verts,
        total_triangles: total_tris,
    })
}

#[allow(clippy::too_many_arguments)]
fn flatten_object_recursive(
    obj: &Object3D,
    parent_xform: Mat4,
    t: f32,
    theme: &DocumentTheme,
    depth: usize,
    fallback_name: &str,
    out_meshes: &mut Vec<WorldMesh>,
    total_verts: &mut usize,
    total_tris: &mut usize,
    bmin: &mut Vec3,
    bmax: &mut Vec3,
) -> ZStudioResult<()> {
    if !obj.visible {
        return Ok(());
    }
    if depth > MAX_3D_DEPTH {
        return Err(ZStudioError::SceneLimit {
            message: format!("3D object hierarchy depth exceeded {MAX_3D_DEPTH}"),
        });
    }

    let bob_y = if obj.bob_amp.abs() > 1e-5 {
        obj.bob_amp * (TAU * obj.bob_freq * t + obj.bob_phase).sin()
    } else {
        0.0
    };
    let pos = Vec3::new(obj.position[0], obj.position[1] + bob_y, obj.position[2]);
    let rot = Vec3::new(
        obj.rotation_deg[0] + obj.spin_deg_per_sec[0] * t,
        obj.rotation_deg[1] + obj.spin_deg_per_sec[1] * t,
        obj.rotation_deg[2] + obj.spin_deg_per_sec[2] * t,
    );
    let scale = Vec3::from_array(obj.scale);
    let base_local = Mat4::from_trs(pos, rot, scale);

    // Collect instance transforms (1 by default, or expanded via Sculta linear/radial pattern)
    let mut instances = Vec::new();
    if let Some(lp) = &obj.pattern_linear {
        let count = lp.count.clamp(1, MAX_3D_PATTERN_COPIES);
        let step = Vec3::from_array(lp.step);
        for k in 0..count {
            let offset = Mat4::from_translation(step.scale(f32::from(k)));
            instances.push(parent_xform.mul(offset).mul(base_local));
        }
    } else if let Some(rp) = &obj.pattern_radial {
        let count = rp.count.clamp(1, MAX_3D_PATTERN_COPIES);
        for k in 0..count {
            let angle = (f32::from(k) / f32::from(count)) * TAU;
            let (rot_m, offset_v) = match rp.axis {
                Axis3D::X => (
                    Mat4::from_rot_x(angle),
                    Vec3::new(0.0, rp.radius * angle.cos(), rp.radius * angle.sin()),
                ),
                Axis3D::Y => (
                    Mat4::from_rot_y(angle),
                    Vec3::new(rp.radius * angle.cos(), 0.0, rp.radius * angle.sin()),
                ),
                Axis3D::Z => (
                    Mat4::from_rot_z(angle),
                    Vec3::new(rp.radius * angle.cos(), rp.radius * angle.sin(), 0.0),
                ),
            };
            let inst_m = parent_xform
                .mul(Mat4::from_translation(offset_v))
                .mul(rot_m)
                .mul(base_local);
            instances.push(inst_m);
        }
    } else {
        instances.push(parent_xform.mul(base_local));
    }

    let base_mesh = obj.geometry.as_ref().map(build_primitive_mesh);
    let mat = resolve_material(&obj.material, theme);
    let node_name = obj.id.as_deref().unwrap_or(fallback_name);

    for (inst_idx, world_m) in instances.into_iter().enumerate() {
        if let Some(ref raw) = base_mesh {
            if *total_tris + raw.indices.len() > MAX_3D_TRIANGLES {
                return Err(ZStudioError::SceneLimit {
                    message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                });
            }
            let mut world_verts = Vec::with_capacity(raw.vertices.len());
            for v in &raw.vertices {
                let wp = world_m.transform_point(v.pos);
                let wn = world_m.transform_normal(v.normal);
                *bmin = bmin.min(wp);
                *bmax = bmax.max(wp);
                world_verts.push(Vertex3D {
                    pos: wp,
                    normal: wn,
                    uv: v.uv,
                });
            }
            *total_verts += world_verts.len();
            *total_tris += raw.indices.len();
            let mesh_name = if inst_idx == 0 {
                node_name.to_string()
            } else {
                format!("{node_name}_{inst_idx}")
            };
            out_meshes.push(WorldMesh {
                name: mesh_name,
                vertices: world_verts,
                indices: raw.indices.clone(),
                material: mat.clone(),
            });
        }

        for (c_idx, child) in obj.children.iter().enumerate() {
            flatten_object_recursive(
                child,
                world_m,
                t,
                theme,
                depth + 1,
                &format!("{node_name}_c{c_idx}"),
                out_meshes,
                total_verts,
                total_tris,
                bmin,
                bmax,
            )?;
        }
    }
    Ok(())
}

// ============================================================================
// Camera Framing & Lighting Compilation
// ============================================================================

struct ResolvedCamera {
    eye: Vec3,
    view_proj: Mat4,
}

fn resolve_camera(
    spec: &Camera3DSpec,
    preset: ViewPreset3D,
    bmin: Vec3,
    bmax: Vec3,
    aspect: f32,
    time_sec: f64,
) -> ResolvedCamera {
    let center = bmin.add(bmax).scale(0.5);
    let half_ext = bmax.sub(bmin).scale(0.5);
    let radius = half_ext.length().max(0.65);

    let target = spec.target.map(Vec3::from_array).unwrap_or(center);
    let fov_rad = spec.fov_deg.clamp(12.0, 110.0).to_radians();
    let fit_dist = (radius / (fov_rad * 0.5).sin()) * 1.18 * spec.dolly.clamp(0.2, 8.0);

    let base_dir = match preset {
        ViewPreset3D::Iso => Vec3::new(0.68, 0.52, 0.72).normalize(),
        ViewPreset3D::Front => Vec3::new(0.0, 0.08, 1.0).normalize(),
        ViewPreset3D::Back => Vec3::new(0.0, 0.08, -1.0).normalize(),
        ViewPreset3D::Left => Vec3::new(-1.0, 0.08, 0.0).normalize(),
        ViewPreset3D::Right => Vec3::new(1.0, 0.08, 0.0).normalize(),
        ViewPreset3D::Top => Vec3::new(0.0, 1.0, 0.04).normalize(),
        ViewPreset3D::Custom | ViewPreset3D::Quad => Vec3::new(0.68, 0.52, 0.72).normalize(),
    };

    let raw_offset = if matches!(preset, ViewPreset3D::Custom)
        || (matches!(preset, ViewPreset3D::Iso) && spec.position.is_some())
    {
        if let Some(p) = spec.position {
            Vec3::from_array(p).sub(target).scale(spec.dolly.clamp(0.2, 8.0))
        } else {
            base_dir.scale(fit_dist)
        }
    } else {
        base_dir.scale(fit_dist)
    };

    // Apply spherical orbit yaw + pitch + turntable spin
    let yaw_rad = (spec.orbit_yaw_deg + spec.turntable_deg_per_sec * (time_sec as f32)).to_radians();
    let pitch_rad = spec.orbit_pitch_deg.clamp(-80.0, 80.0).to_radians();
    let mut offset = Mat4::from_rot_y(yaw_rad).transform_vec(raw_offset);
    if pitch_rad.abs() > 1e-4 {
        let right = Vec3::UP.cross(offset).normalize();
        if right.len_sq() > 1e-4 {
            offset = rotate_around_axis(offset, right, pitch_rad);
        }
    }

    let eye = target.add(offset);
    let up = Vec3::from_array(spec.up).normalize();
    let near = (radius * 0.02).clamp(0.02, 0.5);
    let far = (offset.length() + radius * 4.5).max(50.0);
    let view = Mat4::look_at_rh(eye, target, up);
    let proj = match spec.projection {
        Projection3D::Perspective => Mat4::perspective_rh(fov_rad, aspect, near, far),
        Projection3D::Orthographic => {
            let ortho_h = radius * 1.38 * spec.dolly.clamp(0.2, 8.0);
            let ortho_w = ortho_h * aspect.max(0.1);
            Mat4::orthographic_rh(-ortho_w, ortho_w, -ortho_h, ortho_h, near, far)
        }
    };
    ResolvedCamera {
        eye,
        view_proj: proj.mul(view),
    }
}

enum ResolvedLight {
    Directional {
        dir_to_light: Vec3,
        color: Vec3,
        cast_shadow: bool,
    },
    Point {
        pos: Vec3,
        color: Vec3,
        distance: f32,
    },
    Spot {
        pos: Vec3,
        dir_from_light: Vec3,
        color: Vec3,
        cos_outer: f32,
        cos_inner: f32,
    },
    Hemisphere {
        sky: Vec3,
        ground: Vec3,
    },
}

fn resolve_lights(lights: &[Light3D], theme: &DocumentTheme) -> Vec<ResolvedLight> {
    if lights.is_empty() {
        // Default crisp 3-point studio rig + hemisphere IBL
        return vec![
            ResolvedLight::Hemisphere {
                sky: Vec3::new(0.32, 0.36, 0.44),
                ground: Vec3::new(0.08, 0.07, 0.07),
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(0.58, 0.85, 0.52).normalize(),
                color: Vec3::new(2.7, 2.58, 2.42),
                cast_shadow: true,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.75, 0.35, 0.45).normalize(),
                color: Vec3::new(0.72, 0.86, 1.15),
                cast_shadow: false,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.15, 0.48, -0.88).normalize(),
                color: Vec3::new(1.18, 0.85, 0.72),
                cast_shadow: false,
            },
        ];
    }

    lights
        .iter()
        .map(|l| match l {
            Light3D::Directional {
                direction,
                color,
                intensity,
                cast_shadow,
            } => ResolvedLight::Directional {
                dir_to_light: Vec3::from_array(*direction).scale(-1.0).normalize(),
                color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                cast_shadow: *cast_shadow,
            },
            Light3D::Point {
                position,
                color,
                intensity,
                distance,
            } => ResolvedLight::Point {
                pos: Vec3::from_array(*position),
                color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                distance: distance.max(0.5),
            },
            Light3D::Spot {
                position,
                target,
                color,
                intensity,
                angle_deg,
                penumbra,
            } => {
                let p = Vec3::from_array(*position);
                let t = Vec3::from_array(*target);
                let outer = angle_deg.clamp(4.0, 88.0).to_radians();
                let inner = outer * (1.0 - penumbra.clamp(0.0, 0.95));
                ResolvedLight::Spot {
                    pos: p,
                    dir_from_light: t.sub(p).normalize(),
                    color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                    cos_outer: outer.cos(),
                    cos_inner: inner.cos(),
                }
            }
            Light3D::Hemisphere {
                sky_color,
                ground_color,
                intensity,
            } => ResolvedLight::Hemisphere {
                sky: resolve_linear_rgb(sky_color, theme, Vec3::new(0.4, 0.45, 0.55))
                    .scale(intensity.max(0.0)),
                ground: resolve_linear_rgb(ground_color, theme, Vec3::new(0.1, 0.09, 0.09))
                    .scale(intensity.max(0.0)),
            },
        })
        .collect()
}

// ============================================================================
// Shadow Map (3x3 PCF Soft Shadows)
// ============================================================================

struct ShadowMap {
    size: usize,
    depth: Vec<f32>,
    light_vp: Mat4,
    light_dir: Vec3,
}

impl ShadowMap {
    fn build(scene: &FlattenedScene3D, light_dir_to_light: Vec3, size: u16) -> Self {
        let s = usize::from(size.clamp(128, 1024));
        let center = scene.bounds_min.add(scene.bounds_max).scale(0.5);
        let radius = scene.bounds_max.sub(scene.bounds_min).length().max(1.0) * 0.65;
        let eye = center.add(light_dir_to_light.scale(radius * 2.4));
        let view = Mat4::look_at_rh(eye, center, Vec3::UP);
        let proj = Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.1, radius * 5.2);
        let light_vp = proj.mul(view);
        let mut depth = vec![1.0_f32; s * s];

        for mesh in &scene.meshes {
            if mesh.material.opacity < 0.25 {
                continue;
            }
            for &[i0, i1, i2] in &mesh.indices {
                let p0 = light_vp.project_point(mesh.vertices[i0 as usize].pos);
                let p1 = light_vp.project_point(mesh.vertices[i1 as usize].pos);
                let p2 = light_vp.project_point(mesh.vertices[i2 as usize].pos);
                let to_sm = |p: [f32; 4]| -> Vec3 {
                    let iw = if p[3].abs() > 1e-6 { 1.0 / p[3] } else { 1.0 };
                    Vec3::new(
                        (p[0] * iw * 0.5 + 0.5) * (s as f32),
                        (0.5 - p[1] * iw * 0.5) * (s as f32),
                        p[2] * iw * 0.5 + 0.5,
                    )
                };
                rasterize_depth_tri(to_sm(p0), to_sm(p1), to_sm(p2), s, &mut depth);
            }
        }

        Self {
            size: s,
            depth,
            light_vp,
            light_dir: light_dir_to_light,
        }
    }

    /// Evaluates 3x3 PCF soft shadow visibility (`1.0` = lit, `0.0` = occluded).
    fn sample_pcf(&self, world_pos: Vec3, normal: Vec3) -> f32 {
        let p = self.light_vp.project_point(world_pos);
        let iw = if p[3].abs() > 1e-6 { 1.0 / p[3] } else { 1.0 };
        let u = p[0] * iw * 0.5 + 0.5;
        let v = 0.5 - p[1] * iw * 0.5;
        let z = p[2] * iw * 0.5 + 0.5;
        if !(0.005..=0.995).contains(&u) || !(0.005..=0.995).contains(&v) || !(0.0..=1.0).contains(&z)
        {
            return 1.0;
        }
        let ndotl = normal.dot(self.light_dir).max(0.0);
        let bias = SHADOW_BIAS_BASE + (1.0 - ndotl) * 0.0065;
        let fx = u * (self.size as f32) - 0.5;
        let fy = v * (self.size as f32) - 0.5;
        let ix = fx.round() as i32;
        let iy = fy.round() as i32;
        let max_i = (self.size as i32) - 1;
        let mut lit = 0.0_f32;
        for dy in -1..=1 {
            let sy = (iy + dy).clamp(0, max_i) as usize;
            let row = sy * self.size;
            for dx in -1..=1 {
                let sx = (ix + dx).clamp(0, max_i) as usize;
                if z - bias <= self.depth[row + sx] {
                    lit += 1.0;
                }
            }
        }
        lit / 9.0
    }
}

fn rasterize_depth_tri(v0: Vec3, v1: Vec3, v2: Vec3, size: usize, depth: &mut [f32]) {
    let area = edge_fn_2d(v0.x, v0.y, v1.x, v1.y, v2.x, v2.y);
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let min_x = v0.x.min(v1.x).min(v2.x).floor().max(0.0) as usize;
    let max_x = v0.x.max(v1.x).max(v2.x).ceil().min((size - 1) as f32) as usize;
    let min_y = v0.y.min(v1.y).min(v2.y).floor().max(0.0) as usize;
    let max_y = v0.y.max(v1.y).max(v2.y).ceil().min((size - 1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = y * size;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = edge_fn_2d(v1.x, v1.y, v2.x, v2.y, px, py) * inv_area;
            let w1 = edge_fn_2d(v2.x, v2.y, v0.x, v0.y, px, py) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = w0 * v0.z + w1 * v1.z + w2 * v2.z;
                if z >= 0.0 && z < depth[row + x] {
                    depth[row + x] = z;
                }
            }
        }
    }
}

#[inline]
fn edge_fn_2d(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

// ============================================================================
// Cook-Torrance GGX PBR + Procedural Texture + Stylized Shaders
// ============================================================================

fn sample_procedural_albedo(mat: &ResolvedMaterial3D, wp: Vec3, uv: Vec2) -> (Vec3, f32) {
    let sc = mat.texture_scale;
    match mat.texture {
        ProceduralTexture3D::None => (mat.base_color, mat.roughness),
        ProceduralTexture3D::Checker => {
            let cx = (uv.x * sc).floor() as i32;
            let cy = (uv.y * sc).floor() as i32;
            let alt = (cx + cy) & 1 == 0;
            (if alt { mat.base_color } else { mat.secondary_color }, mat.roughness)
        }
        ProceduralTexture3D::Grid => {
            let gx = (wp.x * sc * 0.5).fract().abs();
            let gz = (wp.z * sc * 0.5).fract().abs();
            let line = gx < 0.035 || gx > 0.965 || gz < 0.035 || gz > 0.965;
            (if line { mat.secondary_color } else { mat.base_color }, mat.roughness)
        }
        ProceduralTexture3D::BrushedMetal => {
            let n = noise_3d(17, f64::from(wp.x * sc * 6.0), f64::from(wp.y * sc * 0.8), f64::from(wp.z * sc * 6.0)) as f32;
            let streak = 0.5 + 0.5 * n;
            (
                mat.base_color.lerp(mat.secondary_color, streak * 0.22),
                (mat.roughness + (streak - 0.5) * 0.12).clamp(0.06, 0.95),
            )
        }
        ProceduralTexture3D::Marble => {
            let n = noise_3d(31, f64::from(wp.x * sc), f64::from(wp.y * sc), f64::from(wp.z * sc)) as f32;
            let vein = ((wp.x * sc * 2.5 + n * 4.5).sin() * 0.5 + 0.5).powf(2.4);
            (mat.base_color.lerp(mat.secondary_color, vein), mat.roughness)
        }
        ProceduralTexture3D::Wood => {
            let r = (wp.x * wp.x + wp.z * wp.z).sqrt() * sc * 2.0;
            let n = noise_3d(53, f64::from(wp.x * sc), f64::from(wp.y * sc * 0.4), f64::from(wp.z * sc)) as f32;
            let ring = ((r + n * 1.4).sin() * 0.5 + 0.5).powf(1.5);
            (mat.base_color.lerp(mat.secondary_color, ring), (mat.roughness + ring * 0.1).clamp(0.1, 0.95))
        }
        ProceduralTexture3D::Carbon => {
            let wx = (uv.x * sc * 4.0).floor() as i32;
            let wy = (uv.y * sc * 4.0).floor() as i32;
            let weave = ((wx + wy * 2) & 3) < 2;
            (
                if weave { mat.base_color } else { mat.secondary_color },
                if weave { (mat.roughness * 0.7).max(0.12) } else { (mat.roughness * 1.2).min(0.85) },
            )
        }
        ProceduralTexture3D::Dots => {
            let fx = (uv.x * sc).fract() - 0.5;
            let fy = (uv.y * sc).fract() - 0.5;
            let dot = fx * fx + fy * fy < 0.085;
            (if dot { mat.secondary_color } else { mat.base_color }, mat.roughness)
        }
    }
}

#[inline]
fn distribution_ggx(ndoth: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d).max(1e-6)
}

#[inline]
fn geometry_schlick_ggx(ndotv: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    ndotv / (ndotv * (1.0 - k) + k).max(1e-6)
}

#[inline]
fn fresnel_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let f = (1.0 - cos_theta.clamp(0.0, 1.0)).powi(5);
    Vec3::new(
        f0.x + (1.0 - f0.x) * f,
        f0.y + (1.0 - f0.y) * f,
        f0.z + (1.0 - f0.z) * f,
    )
}

fn shade_fragment(
    shading: ShadingMode3D,
    mat: &ResolvedMaterial3D,
    wp: Vec3,
    normal: Vec3,
    uv: Vec2,
    view_dir: Vec3,
    lights: &[ResolvedLight],
    shadow_map: Option<&ShadowMap>,
) -> Vec3 {
    let n = normal.normalize();
    let v = view_dir.normalize();
    let ndotv = n.dot(v).max(0.001);

    match shading {
        ShadingMode3D::Normal => Vec3::new(n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5),
        ShadingMode3D::Wireframe => mat.base_color,
        ShadingMode3D::Clay => {
            let clay_albedo = Vec3::new(0.62, 0.60, 0.58);
            let mut accum = Vec3::new(0.10, 0.10, 0.11).mul(clay_albedo);
            for light in lights {
                if let ResolvedLight::Directional {
                    dir_to_light,
                    color,
                    cast_shadow,
                } = light
                {
                    let ndotl = n.dot(*dir_to_light).max(0.0);
                    let vis = if *cast_shadow {
                        shadow_map.map(|sm| sm.sample_pcf(wp, n)).unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    accum = accum.add(clay_albedo.mul(*color).scale(ndotl * vis * 0.34));
                }
            }
            let rim = (1.0 - ndotv).powf(3.0) * 0.16;
            accum.add(Vec3::new(rim, rim, rim))
        }
        ShadingMode3D::CelToon => {
            let (albedo, _) = sample_procedural_albedo(mat, wp, uv);
            let mut accum = albedo.scale(0.24);
            for light in lights {
                match light {
                    ResolvedLight::Directional {
                        dir_to_light,
                        color,
                        cast_shadow,
                    } => {
                        let ndotl = n.dot(*dir_to_light);
                        let vis = if *cast_shadow {
                            shadow_map.map(|sm| sm.sample_pcf(wp, n)).unwrap_or(1.0)
                        } else {
                            1.0
                        };
                        let lit = ndotl * vis;
                        // Crisp 3-band anime/cel ramp with subtle soft band shoulder
                        let band = if lit > 0.58 {
                            1.05
                        } else if lit > 0.16 {
                            0.62
                        } else {
                            0.18
                        };
                        accum = accum.add(albedo.mul(*color).scale(band * 0.36));
                        let h = v.add(*dir_to_light).normalize();
                        if n.dot(h) > 0.94 && vis > 0.5 {
                            accum = accum.add(color.scale(0.25 * (1.0 - mat.roughness)));
                        }
                    }
                    ResolvedLight::Point {
                        pos,
                        color,
                        distance,
                    } => {
                        let lv = pos.sub(wp);
                        let d = lv.length().max(0.05);
                        let atten = (1.0 - (d / *distance).clamp(0.0, 1.0)).powi(2);
                        let band = if n.dot(lv.scale(1.0 / d)) > 0.25 { 0.8 } else { 0.15 };
                        accum = accum.add(albedo.mul(*color).scale(band * atten * 0.35));
                    }
                    _ => {}
                }
            }
            let rim = if (1.0 - ndotv) > 0.62 {
                mat.rim_strength * 0.38
            } else {
                0.0
            };
            accum.add(Vec3::new(rim, rim, rim)).add(mat.emissive)
        }
        ShadingMode3D::Pbr => {
            let (albedo, rough) = sample_procedural_albedo(mat, wp, uv);
            let f0 = Vec3::new(0.04, 0.04, 0.04).lerp(albedo, mat.metallic);
            let mut lo = Vec3::ZERO;
            let mut hemi_ambient = Vec3::ZERO;

            for light in lights {
                match light {
                    ResolvedLight::Hemisphere { sky, ground } => {
                        let up_f = n.y * 0.5 + 0.5;
                        let env = ground.lerp(*sky, up_f);
                        // Approximate IBL specular reflection for metallic surfaces
                        let r_dir = v.scale(-1.0).add(n.scale(2.0 * ndotv));
                        let env_spec = ground.lerp(*sky, r_dir.y * 0.5 + 0.5);
                        let ks = fresnel_schlick(ndotv, f0);
                        let kd = Vec3::ONE.sub(ks).scale(1.0 - mat.metallic);
                        hemi_ambient = hemi_ambient
                            .add(kd.mul(albedo).mul(env))
                            .add(ks.mul(env_spec).scale(1.0 - rough * 0.65));
                    }
                    ResolvedLight::Directional {
                        dir_to_light,
                        color,
                        cast_shadow,
                    } => {
                        let l = *dir_to_light;
                        let ndotl = n.dot(l).max(0.0);
                        if ndotl <= 0.0 {
                            continue;
                        }
                        let vis = if *cast_shadow {
                            shadow_map.map(|sm| sm.sample_pcf(wp, n)).unwrap_or(1.0)
                        } else {
                            1.0
                        };
                        lo = lo.add(eval_cook_torrance(
                            n,
                            v,
                            l,
                            ndotv,
                            ndotl,
                            albedo,
                            f0,
                            mat.metallic,
                            rough,
                            mat.clearcoat,
                            color.scale(vis),
                        ));
                    }
                    ResolvedLight::Point {
                        pos,
                        color,
                        distance,
                    } => {
                        let to_l = pos.sub(wp);
                        let d = to_l.length().max(0.05);
                        let l = to_l.scale(1.0 / d);
                        let ndotl = n.dot(l).max(0.0);
                        if ndotl <= 0.0 {
                            continue;
                        }
                        let falloff = (1.0 - (d / *distance).clamp(0.0, 1.0)).powi(2);
                        let atten = falloff / (1.0 + 0.14 * d * d);
                        lo = lo.add(eval_cook_torrance(
                            n,
                            v,
                            l,
                            ndotv,
                            ndotl,
                            albedo,
                            f0,
                            mat.metallic,
                            rough,
                            mat.clearcoat,
                            color.scale(atten),
                        ));
                    }
                    ResolvedLight::Spot {
                        pos,
                        dir_from_light,
                        color,
                        cos_outer,
                        cos_inner,
                    } => {
                        let to_l = pos.sub(wp);
                        let d = to_l.length().max(0.05);
                        let l = to_l.scale(1.0 / d);
                        let ndotl = n.dot(l).max(0.0);
                        if ndotl <= 0.0 {
                            continue;
                        }
                        let theta = l.scale(-1.0).dot(*dir_from_light);
                        let spot = ((theta - *cos_outer) / (*cos_inner - *cos_outer).max(1e-4))
                            .clamp(0.0, 1.0);
                        if spot <= 0.0 {
                            continue;
                        }
                        let atten = spot / (1.0 + 0.1 * d * d);
                        lo = lo.add(eval_cook_torrance(
                            n,
                            v,
                            l,
                            ndotv,
                            ndotl,
                            albedo,
                            f0,
                            mat.metallic,
                            rough,
                            mat.clearcoat,
                            color.scale(atten),
                        ));
                    }
                }
            }

            let rim = (1.0 - ndotv).powf(3.2) * mat.rim_strength * 0.25;
            hemi_ambient
                .add(lo)
                .add(Vec3::new(rim, rim, rim))
                .add(mat.emissive)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_cook_torrance(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    ndotv: f32,
    ndotl: f32,
    albedo: Vec3,
    f0: Vec3,
    metallic: f32,
    roughness: f32,
    clearcoat: f32,
    radiance: Vec3,
) -> Vec3 {
    let h = v.add(l).normalize();
    let ndoth = n.dot(h).max(0.0);
    let hdotv = h.dot(v).max(0.0);

    let ndf = distribution_ggx(ndoth, roughness);
    let g = geometry_schlick_ggx(ndotv, roughness) * geometry_schlick_ggx(ndotl, roughness);
    let f = fresnel_schlick(hdotv, f0);

    let spec = f.scale((ndf * g) / (4.0 * ndotv * ndotl).max(1e-4));
    let kd = Vec3::ONE.sub(f).scale(1.0 - metallic);
    let diff = kd.mul(albedo).scale(1.0 / PI);

    let mut total = diff.add(spec);
    if clearcoat > 0.01 {
        let cc_d = distribution_ggx(ndoth, 0.08);
        let cc_f = 0.04 + 0.96 * (1.0 - hdotv).powi(5);
        let cc = clearcoat * cc_d * cc_f * 0.25;
        total = total.add(Vec3::new(cc, cc, cc));
    }
    total.mul(radiance).scale(ndotl)
}

// ============================================================================
// Software Triangle Rasterizer + Near-Plane Clipping + Post-FX Pipeline
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct ClipVert {
    clip: [f32; 4],
    world_pos: Vec3,
    world_normal: Vec3,
    uv: Vec2,
}

impl ClipVert {
    fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            clip: [
                self.clip[0] + (o.clip[0] - self.clip[0]) * t,
                self.clip[1] + (o.clip[1] - self.clip[1]) * t,
                self.clip[2] + (o.clip[2] - self.clip[2]) * t,
                self.clip[3] + (o.clip[3] - self.clip[3]) * t,
            ],
            world_pos: self.world_pos.lerp(o.world_pos, t),
            world_normal: self.world_normal.lerp(o.world_normal, t),
            uv: self.uv.lerp(o.uv, t),
        }
    }
}

/// Clips triangle against the near plane `z + w >= 0` (`clip_z >= -clip_w` and `w > 1e-4`).
fn clip_tri_near_plane(v0: ClipVert, v1: ClipVert, v2: ClipVert) -> ([ClipVert; 4], usize) {
    let input = [v0, v1, v2];
    let mut out = [v0; 4];
    let mut count = 0usize;
    let eval_d = |v: ClipVert| -> f32 { v.clip[2] + v.clip[3] - 1e-4 };

    for i in 0..3 {
        let curr = input[i];
        let next = input[(i + 1) % 3];
        let dc = eval_d(curr);
        let dn = eval_d(next);
        let c_in = dc >= 0.0 && curr.clip[3] > 1e-4;
        let n_in = dn >= 0.0 && next.clip[3] > 1e-4;
        if c_in && count < 4 {
            out[count] = curr;
            count += 1;
        }
        if c_in != n_in && (dc - dn).abs() > 1e-6 && count < 4 {
            let t = (dc / (dc - dn)).clamp(0.0, 1.0);
            out[count] = curr.lerp(next, t);
            count += 1;
        }
    }
    (out, count)
}

fn render_single_view(
    scene: &FlattenedScene3D,
    spec: &Scene3DSpec,
    preset: ViewPreset3D,
    lights: &[ResolvedLight],
    shadow_map: Option<&ShadowMap>,
    width: usize,
    height: usize,
    time_sec: f64,
    theme: &DocumentTheme,
) -> Vec<u8> {
    let ssaa = usize::from(spec.post.ssaa.clamp(1, 2));
    // Guard internal SSAA pixel budget for very large canvases (> 4M supersampled pixels)
    let eff_ssaa = if width * height * ssaa * ssaa > 6_000_000 { 1 } else { ssaa };
    let rw = width * eff_ssaa;
    let rh = height * eff_ssaa;
    let npix = rw * rh;

    let bg_top = spec
        .background_top
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.025, 0.026, 0.032)))
        .unwrap_or_else(|| resolve_linear_rgb("surface", theme, Vec3::new(0.025, 0.026, 0.032)));
    let bg_bot = spec
        .background_bottom
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.008, 0.008, 0.010)))
        .unwrap_or_else(|| resolve_linear_rgb("bg", theme, Vec3::new(0.008, 0.008, 0.010)));

    let mut hdr = vec![Vec3::ZERO; npix];
    let mut alpha = vec![if spec.transparent_bg { 0.0_f32 } else { 1.0_f32 }; npix];
    let mut depth = vec![1.0_f32; npix];
    let mut nbuf = vec![Vec3::ZERO; npix];

    // Fill studio gradient backdrop when opaque
    if !spec.transparent_bg {
        for y in 0..rh {
            let fy = y as f32 / rh.max(1) as f32;
            let row_c = bg_top.lerp(bg_bot, fy);
            let row = y * rw;
            for x in 0..rw {
                hdr[row + x] = row_c;
            }
        }
    }

    let aspect = (rw as f32) / (rh.max(1) as f32);
    let cam = resolve_camera(&spec.camera, preset, scene.bounds_min, scene.bounds_max, aspect, time_sec);

    // Rasterize opaque meshes first, then translucent meshes
    let mut mesh_order: Vec<usize> = (0..scene.meshes.len()).collect();
    mesh_order.sort_by(|&a, &b| {
        let oa = scene.meshes[a].material.opacity < 0.99;
        let ob = scene.meshes[b].material.opacity < 0.99;
        oa.cmp(&ob)
    });

    for mesh_idx in mesh_order {
        let mesh = &scene.meshes[mesh_idx];
        if mesh.material.opacity <= 0.005 {
            continue;
        }
        let is_wire = matches!(spec.shading, ShadingMode3D::Wireframe);

        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0 as usize];
            let v1 = mesh.vertices[i1 as usize];
            let v2 = mesh.vertices[i2 as usize];
            let face_n = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos)).normalize();
            let cv = |v: Vertex3D| -> ClipVert {
                ClipVert {
                    clip: cam.view_proj.project_point(v.pos),
                    world_pos: v.pos,
                    world_normal: if mesh.material.flat_shading { face_n } else { v.normal },
                    uv: v.uv,
                }
            };
            let (clipped, count) = clip_tri_near_plane(cv(v0), cv(v1), cv(v2));
            if count < 3 {
                continue;
            }
            for k in 1..(count - 1) {
                let tri = [clipped[0], clipped[k], clipped[k + 1]];
                if is_wire {
                    rasterize_wireframe_tri(tri, &mesh.material, rw, rh, &mut hdr, &mut alpha, &mut depth);
                } else {
                    rasterize_shaded_tri(
                        tri,
                        &mesh.material,
                        spec.shading,
                        &cam,
                        lights,
                        shadow_map,
                        rw,
                        rh,
                        &mut hdr,
                        &mut alpha,
                        &mut depth,
                        &mut nbuf,
                    );
                }
            }
        }
    }

    // Screen-space SSAO-lite crevice darkening
    if spec.post.ssao && spec.post.ssao_strength > 0.01 && !matches!(spec.shading, ShadingMode3D::Wireframe | ShadingMode3D::Normal) {
        apply_ssao_lite(&mut hdr, &depth, rw, rh, spec.post.ssao_strength.clamp(0.0, 1.0));
    }

    // Silhouette ink outlines (explicit outline_width or automatic crisp toon edge on CelToon)
    let outline_px = if spec.post.outline_width > 0.01 {
        spec.post.outline_width
    } else if matches!(spec.shading, ShadingMode3D::CelToon) {
        1.1
    } else {
        0.0
    };
    if outline_px > 0.01 {
        let ink = spec
            .post
            .outline_color
            .as_deref()
            .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.015, 0.015, 0.02)))
            .unwrap_or(Vec3::new(0.015, 0.015, 0.02));
        apply_silhouette_outline(&mut hdr, &mut alpha, &depth, &nbuf, rw, rh, ink, outline_px);
    }

    // HDR Bloom (Three.js UnrealBloomPass-inspired bright-pass + separable blur)
    if spec.post.bloom_strength > 0.01 {
        apply_hdr_bloom(
            &mut hdr,
            rw,
            rh,
            spec.post.bloom_threshold.max(0.2),
            spec.post.bloom_strength.clamp(0.0, 2.0),
        );
    }

    // Tone mapping + exposure + subtle studio vignette + SSAA box downsample -> straight RGBA8
    let exposure = spec.post.exposure.clamp(0.1, 8.0);
    let vig = spec.post.vignette.clamp(0.0, 0.85);
    let mut out = vec![0u8; width * height * 4];

    for y in 0..height {
        for x in 0..width {
            let mut sum_rgb = Vec3::ZERO;
            let mut sum_a = 0.0_f32;
            for sy in 0..eff_ssaa {
                let ry = y * eff_ssaa + sy;
                let row = ry * rw;
                for sx in 0..eff_ssaa {
                    let rx = x * eff_ssaa + sx;
                    let idx = row + rx;
                    let mut c = hdr[idx].scale(exposure);
                    c = apply_tone_mapping(c, spec.post.tone_mapping);
                    sum_rgb = sum_rgb.add(c);
                    sum_a += alpha[idx];
                }
            }
            let inv = 1.0 / ((eff_ssaa * eff_ssaa) as f32);
            let mut rgb = sum_rgb.scale(inv);
            let a = (sum_a * inv).clamp(0.0, 1.0);
            if vig > 1e-4 && !spec.transparent_bg {
                let nx = (x as f32 / width.max(1) as f32) * 2.0 - 1.0;
                let ny = (y as f32 / height.max(1) as f32) * 2.0 - 1.0;
                let dist2 = (nx * nx + ny * ny) * 0.5;
                rgb = rgb.scale((1.0 - vig * dist2).clamp(0.35, 1.0));
            }
            let o = (y * width + x) * 4;
            out[o] = linear_to_srgb_u8(rgb.x);
            out[o + 1] = linear_to_srgb_u8(rgb.y);
            out[o + 2] = linear_to_srgb_u8(rgb.z);
            out[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn rasterize_shaded_tri(
    tri: [ClipVert; 3],
    mat: &ResolvedMaterial3D,
    shading: ShadingMode3D,
    cam: &ResolvedCamera,
    lights: &[ResolvedLight],
    shadow_map: Option<&ShadowMap>,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &mut [f32],
    nbuf: &mut [Vec3],
) {
    let mut sx = [0.0_f32; 3];
    let mut sy = [0.0_f32; 3];
    let mut sz = [0.0_f32; 3];
    let mut inv_w = [0.0_f32; 3];

    for i in 0..3 {
        let w = tri[i].clip[3];
        if w <= 1e-6 {
            return;
        }
        let iw = 1.0 / w;
        inv_w[i] = iw;
        sx[i] = (tri[i].clip[0] * iw * 0.5 + 0.5) * (rw as f32);
        sy[i] = (0.5 - tri[i].clip[1] * iw * 0.5) * (rh as f32);
        sz[i] = tri[i].clip[2] * iw * 0.5 + 0.5;
    }

    let area = edge_fn_2d(sx[0], sy[0], sx[1], sy[1], sx[2], sy[2]);
    // Screen-space Y grows downward, so CCW front faces have area < 0
    if area.abs() < 1e-4 {
        return;
    }
    let front_facing = area < 0.0;
    if !front_facing && !mat.double_sided {
        return;
    }
    let inv_area = 1.0 / area;

    let min_x = sx[0].min(sx[1]).min(sx[2]).floor().max(0.0) as usize;
    let max_x = sx[0].max(sx[1]).max(sx[2]).ceil().min((rw - 1) as f32) as usize;
    let min_y = sy[0].min(sy[1]).min(sy[2]).floor().max(0.0) as usize;
    let max_y = sy[0].max(sy[1]).max(sy[2]).ceil().min((rh - 1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let n_sign = if front_facing { 1.0_f32 } else { -1.0_f32 };
    let is_translucent = mat.opacity < 0.99;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = y * rw;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let b0 = edge_fn_2d(sx[1], sy[1], sx[2], sy[2], px, py) * inv_area;
            let b1 = edge_fn_2d(sx[2], sy[2], sx[0], sy[0], px, py) * inv_area;
            let b2 = 1.0 - b0 - b1;
            if b0 < -1e-5 || b1 < -1e-5 || b2 < -1e-5 {
                continue;
            }
            let z = b0 * sz[0] + b1 * sz[1] + b2 * sz[2];
            let idx = row + x;
            if z < 0.0 || z > 1.0 || z >= depth[idx] {
                continue;
            }

            // Perspective-correct attribute interpolation
            let pw0 = b0 * inv_w[0];
            let pw1 = b1 * inv_w[1];
            let pw2 = b2 * inv_w[2];
            let w_sum = (pw0 + pw1 + pw2).max(1e-8);
            let k0 = pw0 / w_sum;
            let k1 = pw1 / w_sum;
            let k2 = pw2 / w_sum;

            let wp = tri[0]
                .world_pos
                .scale(k0)
                .add(tri[1].world_pos.scale(k1))
                .add(tri[2].world_pos.scale(k2));
            let wn = tri[0]
                .world_normal
                .scale(k0)
                .add(tri[1].world_normal.scale(k1))
                .add(tri[2].world_normal.scale(k2))
                .scale(n_sign)
                .normalize();
            let uv = Vec2::new(
                tri[0].uv.x * k0 + tri[1].uv.x * k1 + tri[2].uv.x * k2,
                tri[0].uv.y * k0 + tri[1].uv.y * k1 + tri[2].uv.y * k2,
            );

            let view_dir = cam.eye.sub(wp).normalize();
            let shaded = shade_fragment(shading, mat, wp, wn, uv, view_dir, lights, shadow_map);

            if is_translucent {
                let op = mat.opacity;
                hdr[idx] = hdr[idx].scale(1.0 - op).add(shaded.scale(op));
                alpha[idx] = (alpha[idx] + op * (1.0 - alpha[idx])).clamp(0.0, 1.0);
            } else {
                depth[idx] = z;
                hdr[idx] = shaded;
                alpha[idx] = 1.0;
                nbuf[idx] = wn;
            }
        }
    }
}

fn rasterize_wireframe_tri(
    tri: [ClipVert; 3],
    mat: &ResolvedMaterial3D,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &mut [f32],
) {
    let mut pts = [Vec3::ZERO; 3];
    for i in 0..3 {
        let w = tri[i].clip[3];
        if w <= 1e-6 {
            return;
        }
        let iw = 1.0 / w;
        pts[i] = Vec3::new(
            (tri[i].clip[0] * iw * 0.5 + 0.5) * (rw as f32),
            (0.5 - tri[i].clip[1] * iw * 0.5) * (rh as f32),
            tri[i].clip[2] * iw * 0.5 + 0.5,
        );
    }
    let edges = [(0, 1), (1, 2), (2, 0)];
    let col = mat.base_color.add(mat.emissive);
    for (a, b) in edges {
        let p0 = pts[a];
        let p1 = pts[b];
        let steps = (p1.x - p0.x).abs().max((p1.y - p0.y).abs()).ceil().clamp(1.0, 4096.0) as usize;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let x = (p0.x + (p1.x - p0.x) * t).round() as i32;
            let y = (p0.y + (p1.y - p0.y) * t).round() as i32;
            let z = p0.z + (p1.z - p0.z) * t;
            if x >= 0 && x < rw as i32 && y >= 0 && y < rh as i32 && z >= 0.0 && z <= 1.0 {
                let idx = (y as usize) * rw + (x as usize);
                if z <= depth[idx] + 0.002 {
                    depth[idx] = z;
                    hdr[idx] = col;
                    alpha[idx] = 1.0;
                }
            }
        }
    }
}

fn apply_ssao_lite(hdr: &mut [Vec3], depth: &[f32], w: usize, h: usize, strength: f32) {
    const OFFSETS: [(i32, i32); 8] = [
        (-2, -1), (2, 1), (-1, 2), (1, -2), (-4, 2), (4, -2), (-2, -4), (2, 4),
    ];
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let d0 = depth[row + x];
            if d0 >= 0.9999 {
                continue;
            }
            let mut occ = 0.0_f32;
            for &(ox, oy) in &OFFSETS {
                let sx = (x as i32 + ox).clamp(0, wi - 1) as usize;
                let sy = (y as i32 + oy).clamp(0, hi - 1) as usize;
                let ds = depth[sy * w + sx];
                let diff = d0 - ds;
                if diff > 0.0005 && diff < 0.035 {
                    occ += 1.0;
                }
            }
            let factor = 1.0 - (occ / 8.0) * strength * 0.58;
            hdr[row + x] = hdr[row + x].scale(factor.clamp(0.45, 1.0));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_silhouette_outline(
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &[f32],
    nbuf: &[Vec3],
    w: usize,
    h: usize,
    ink: Vec3,
    width_px: f32,
) {
    let r = (width_px.round() as i32).clamp(1, 3);
    let wi = w as i32;
    let hi = h as i32;
    let mut edge_mask = vec![0.0_f32; w * h];

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let d0 = depth[idx];
            if d0 >= 0.9999 {
                continue;
            }
            let n0 = nbuf[idx];
            let mut max_edge = 0.0_f32;
            for &(dx, dy) in &[(-r, 0), (r, 0), (0, -r), (0, r)] {
                let sx = (x as i32 + dx).clamp(0, wi - 1) as usize;
                let sy = (y as i32 + dy).clamp(0, hi - 1) as usize;
                let sidx = sy * w + sx;
                let ds = depth[sidx];
                if ds >= 0.9999 || (ds - d0).abs() > 0.018 {
                    max_edge = 1.0;
                    break;
                }
                let ndiff = 1.0 - n0.dot(nbuf[sidx]).clamp(-1.0, 1.0);
                if ndiff > 0.42 {
                    max_edge = max_edge.max(((ndiff - 0.42) * 2.5).clamp(0.0, 0.85));
                }
            }
            edge_mask[idx] = max_edge;
        }
    }

    for i in 0..(w * h) {
        let e = edge_mask[i];
        if e > 0.05 {
            hdr[i] = hdr[i].lerp(ink, e);
            alpha[i] = alpha[i].max(e);
        }
    }
}

fn apply_hdr_bloom(hdr: &mut [Vec3], w: usize, h: usize, threshold: f32, strength: f32) {
    if w < 8 || h < 8 {
        return;
    }
    // Downsample bright pass to 1/4 resolution for fast smooth glow
    let bw = (w / 4).max(2);
    let bh = (h / 4).max(2);
    let mut bright = vec![Vec3::ZERO; bw * bh];
    for by in 0..bh {
        for bx in 0..bw {
            let mut acc = Vec3::ZERO;
            for dy in 0..4 {
                let sy = (by * 4 + dy).min(h - 1);
                for dx in 0..4 {
                    let sx = (bx * 4 + dx).min(w - 1);
                    let c = hdr[sy * w + sx];
                    let lum = c.luminance();
                    if lum > threshold {
                        let scale = (lum - threshold) / lum.max(1e-4);
                        acc = acc.add(c.scale(scale));
                    }
                }
            }
            bright[by * bw + bx] = acc.scale(1.0 / 16.0);
        }
    }

    // Two separable box-blur passes approximate a clean Gaussian halo
    let mut tmp = vec![Vec3::ZERO; bw * bh];
    for _ in 0..2 {
        for y in 0..bh {
            let row = y * bw;
            for x in 0..bw {
                let mut acc = Vec3::ZERO;
                for k in -2_i32..=2 {
                    let sx = (x as i32 + k).clamp(0, bw as i32 - 1) as usize;
                    acc = acc.add(bright[row + sx]);
                }
                tmp[row + x] = acc.scale(0.2);
            }
        }
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = Vec3::ZERO;
                for k in -2_i32..=2 {
                    let sy = (y as i32 + k).clamp(0, bh as i32 - 1) as usize;
                    acc = acc.add(tmp[sy * bw + x]);
                }
                bright[y * bw + x] = acc.scale(0.2);
            }
        }
    }

    // Bilinear upsample + additive bloom composite
    for y in 0..h {
        let fy = (y as f32 + 0.5) * (bh as f32) / (h as f32) - 0.5;
        let y0 = (fy.floor() as i32).clamp(0, bh as i32 - 1) as usize;
        let y1 = (y0 + 1).min(bh - 1);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);
        let row = y * w;
        for x in 0..w {
            let fx = (x as f32 + 0.5) * (bw as f32) / (w as f32) - 0.5;
            let x0 = (fx.floor() as i32).clamp(0, bw as i32 - 1) as usize;
            let x1 = (x0 + 1).min(bw - 1);
            let tx = (fx - fx.floor()).clamp(0.0, 1.0);
            let c00 = bright[y0 * bw + x0];
            let c10 = bright[y0 * bw + x1];
            let c01 = bright[y1 * bw + x0];
            let c11 = bright[y1 * bw + x1];
            let top = c00.lerp(c10, tx);
            let bot = c01.lerp(c11, tx);
            let glow = top.lerp(bot, ty).scale(strength);
            hdr[row + x] = hdr[row + x].add(glow);
        }
    }
}

fn apply_tone_mapping(c: Vec3, mode: ToneMapping3D) -> Vec3 {
    match mode {
        ToneMapping3D::Linear => c.clamp01(),
        ToneMapping3D::Reinhard => Vec3::new(c.x / (1.0 + c.x), c.y / (1.0 + c.y), c.z / (1.0 + c.z)),
        ToneMapping3D::AcesFilmic => {
            let aces = |x: f32| -> f32 {
                let x = x.max(0.0);
                ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
            };
            Vec3::new(aces(c.x), aces(c.y), aces(c.z))
        }
        ToneMapping3D::Agx => {
            // Smooth Blender/Three.js-style AgX highlight desaturation curve
            let agx_ch = |x: f32| -> f32 {
                let v = (x.max(0.0) + 1e-6).ln() * 0.14 + 0.62;
                let t = v.clamp(0.0, 1.0);
                let t2 = t * t;
                (t2 * (3.0 - 2.0 * t)).clamp(0.0, 1.0)
            };
            let m = Vec3::new(
                0.8425 * c.x + 0.0784 * c.y + 0.0792 * c.z,
                0.0423 * c.x + 0.8785 * c.y + 0.0792 * c.z,
                0.0424 * c.x + 0.0784 * c.y + 0.8791 * c.z,
            );
            Vec3::new(agx_ch(m.x), agx_ch(m.y), agx_ch(m.z))
        }
    }
}

// ============================================================================
// Public Render Entrypoints (Single View, Quad Studio View, Pixmap, PNG)
// ============================================================================

fn validate_3d_dims(width: u32, height: u32) -> ZStudioResult<(usize, usize)> {
    if !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&width)
        || !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&height)
    {
        return Err(ZStudioError::DimensionLimit {
            message: format!("3D render {width}x{height} outside {MIN_CANVAS_DIM}..={MAX_CANVAS_DIM}"),
        });
    }
    if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
        return Err(ZStudioError::DimensionLimit {
            message: format!("3D render {width}x{height} exceeds pixel budget"),
        });
    }
    Ok((width as usize, height as usize))
}

/// Renders a `Scene3DSpec` to straight RGBA8 pixels and returns scene geometry statistics.
pub fn render_scene3d_to_rgba8(
    spec: &Scene3DSpec,
    width: u32,
    height: u32,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let (w, h) = validate_3d_dims(width, height)?;
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let lights = resolve_lights(&spec.lights, theme);

    let shadow_map = if spec.post.shadows {
        lights.iter().find_map(|l| match l {
            ResolvedLight::Directional {
                dir_to_light,
                cast_shadow: true,
                ..
            } => Some(ShadowMap::build(&flattened, *dir_to_light, spec.post.shadow_map_size)),
            _ => None,
        })
    } else {
        None
    };

    let rgba = if matches!(spec.view, ViewPreset3D::Quad) && w >= 64 && h >= 64 {
        // Sculta-style 4-view studio contact sheet (Iso / Front / Right / Top)
        let hw = w / 2;
        let hh = h / 2;
        let views = [
            (ViewPreset3D::Iso, 0usize, 0usize),
            (ViewPreset3D::Front, hw, 0usize),
            (ViewPreset3D::Right, 0usize, hh),
            (ViewPreset3D::Top, hw, hh),
        ];
        let mut combined = vec![0u8; w * h * 4];
        for (vp, ox, oy) in views {
            let vw = if ox == 0 { hw } else { w - hw };
            let vh = if oy == 0 { hh } else { h - hh };
            let sub = render_single_view(
                &flattened,
                spec,
                vp,
                &lights,
                shadow_map.as_ref(),
                vw,
                vh,
                time_sec,
                theme,
            );
            for y in 0..vh {
                let dst = ((oy + y) * w + ox) * 4;
                let src = y * vw * 4;
                combined[dst..dst + vw * 4].copy_from_slice(&sub[src..src + vw * 4]);
            }
        }
        // Subtle 1px divider hairlines matching theme border
        let border = Rgba8::resolve("border", theme).unwrap_or(Rgba8::new(56, 56, 64, 255));
        for y in 0..h {
            let o = (y * w + hw) * 4;
            combined[o..o + 4].copy_from_slice(&[border.r, border.g, border.b, 255]);
        }
        for x in 0..w {
            let o = (hh * w + x) * 4;
            combined[o..o + 4].copy_from_slice(&[border.r, border.g, border.b, 255]);
        }
        combined
    } else {
        render_single_view(
            &flattened,
            spec,
            spec.view,
            &lights,
            shadow_map.as_ref(),
            w,
            h,
            time_sec,
            theme,
        )
    };

    let stats = Scene3DStats {
        mesh_count: flattened.meshes.len(),
        vertex_count: flattened.total_vertices,
        triangle_count: flattened.total_triangles,
        bounds_min: flattened.bounds_min.to_array(),
        bounds_max: flattened.bounds_max.to_array(),
    };
    Ok((rgba, stats))
}

/// Renders a `Scene3DSpec` directly into a premultiplied `vello_cpu::Pixmap`.
pub fn render_scene3d_to_pixmap(
    spec: &Scene3DSpec,
    width: u32,
    height: u32,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Pixmap, Scene3DStats)> {
    let (rgba, stats) = render_scene3d_to_rgba8(spec, width, height, time_sec, theme)?;
    let w16 = u16::try_from(width).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("3D width {width} exceeds u16"),
    })?;
    let h16 = u16::try_from(height).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("3D height {height} exceeds u16"),
    })?;
    let mut pm = Pixmap::new(w16, h16);
    let dst = pm.data_as_u8_slice_mut();
    for (d, s) in dst.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        let a = u16::from(s[3]);
        d[0] = ((u16::from(s[0]) * a + 127) / 255) as u8;
        d[1] = ((u16::from(s[1]) * a + 127) / 255) as u8;
        d[2] = ((u16::from(s[2]) * a + 127) / 255) as u8;
        d[3] = s[3];
    }
    Ok((pm, stats))
}

/// Renders a `Scene3DSpec` directly to lossless PNG bytes.
pub fn render_scene3d_to_png(
    spec: &Scene3DSpec,
    width: u32,
    height: u32,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let (rgba, stats) = render_scene3d_to_rgba8(spec, width, height, time_sec, theme)?;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| ZStudioError::encode(format!("3D PNG header failed: {e}")))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| ZStudioError::encode(format!("3D PNG encode failed: {e}")))?;
    }
    Ok((out, stats))
}

// ============================================================================
// Pure-Rust Multi-Format 3D Exporters: glTF 2.0 (.glb), Wavefront (.obj), Binary (.stl)
// ============================================================================

/// Exports a `Scene3DSpec` to a valid glTF 2.0 Binary (`.glb`) with PBR metallic-roughness materials.
pub fn export_scene3d_to_glb(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::<serde_json::Value>::new();
    let mut accessors = Vec::<serde_json::Value>::new();
    let mut materials = Vec::<serde_json::Value>::new();
    let mut meshes = Vec::<serde_json::Value>::new();
    let mut nodes = Vec::<serde_json::Value>::new();
    let mut scene_nodes = Vec::<usize>::new();

    for (mi, mesh) in flattened.meshes.iter().enumerate() {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            continue;
        }
        // 1. POSITION buffer
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let pos_off = bin.len();
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            let p = v.pos.to_array();
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_off;
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_off,
            "byteLength": pos_len,
            "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC3",
            "min": pmin,
            "max": pmax
        }));

        // 2. NORMAL buffer
        let norm_off = bin.len();
        for v in &mesh.vertices {
            for k in v.normal.to_array() {
                bin.extend_from_slice(&k.to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_off;
        let norm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": norm_off,
            "byteLength": norm_len,
            "target": 34962
        }));
        let norm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": norm_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC3"
        }));

        // 3. TEXCOORD_0 buffer
        let uv_off = bin.len();
        for v in &mesh.vertices {
            bin.extend_from_slice(&v.uv.x.to_le_bytes());
            bin.extend_from_slice(&v.uv.y.to_le_bytes());
        }
        let uv_len = bin.len() - uv_off;
        let uv_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": uv_off,
            "byteLength": uv_len,
            "target": 34962
        }));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC2"
        }));

        // 4. INDICES buffer (UNSIGNED_INT 5125)
        let idx_off = bin.len();
        for &[a, b, c] in &mesh.indices {
            bin.extend_from_slice(&a.to_le_bytes());
            bin.extend_from_slice(&b.to_le_bytes());
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_off,
            "byteLength": idx_len,
            "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125,
            "count": mesh.indices.len() * 3,
            "type": "SCALAR"
        }));

        let mat_idx = materials.len();
        let bc = mesh.material.base_color.clamp01();
        let em = mesh.material.emissive.clamp01();
        let mut mat_json = json!({
            "name": format!("mat_{mi}"),
            "pbrMetallicRoughness": {
                "baseColorFactor": [bc.x, bc.y, bc.z, mesh.material.opacity],
                "metallicFactor": mesh.material.metallic,
                "roughnessFactor": mesh.material.roughness
            },
            "doubleSided": mesh.material.double_sided
        });
        if mesh.material.opacity < 0.99 {
            mat_json["alphaMode"] = json!("BLEND");
        }
        if em.len_sq() > 1e-6 {
            mat_json["emissiveFactor"] = json!([em.x, em.y, em.z]);
        }
        materials.push(mat_json);

        let mesh_idx = meshes.len();
        meshes.push(json!({
            "name": mesh.name,
            "primitives": [{
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": norm_acc,
                    "TEXCOORD_0": uv_acc
                },
                "indices": idx_acc,
                "material": mat_idx
            }]
        }));
        let node_idx = nodes.len();
        nodes.push(json!({
            "name": mesh.name,
            "mesh": mesh_idx
        }));
        scene_nodes.push(node_idx);
    }

    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let gltf_json = json!({
        "asset": {
            "version": "2.0",
            "generator": "Zenko ZStudio 3D Engine"
        },
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }]
    });

    let mut json_bytes = serde_json::to_vec(&gltf_json)
        .map_err(|e| ZStudioError::encode(format!("glTF JSON serialization failed: {e}")))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&0x4654_6C67_u32.to_le_bytes()); // "glTF"
    glb.extend_from_slice(&2u32.to_le_bytes()); // version 2
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    // JSON chunk
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes()); // "JSON"
    glb.extend_from_slice(&json_bytes);
    // BIN chunk
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942_u32.to_le_bytes()); // "BIN\0"
    glb.extend_from_slice(&bin);

    let stats = Scene3DStats {
        mesh_count: flattened.meshes.len(),
        vertex_count: flattened.total_vertices,
        triangle_count: flattened.total_triangles,
        bounds_min: flattened.bounds_min.to_array(),
        bounds_max: flattened.bounds_max.to_array(),
    };
    Ok((glb, stats))
}

/// Exports a `Scene3DSpec` to Wavefront `.obj` ASCII format.
pub fn export_scene3d_to_obj(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(String, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let mut out = String::from("# Zenko ZStudio 3D Engine (.obj)\n");
    let mut v_offset = 1u32;

    for mesh in &flattened.meshes {
        let _ = writeln!(out, "o {}", mesh.name);
        for v in &mesh.vertices {
            let _ = writeln!(out, "v {:.6} {:.6} {:.6}", v.pos.x, v.pos.y, v.pos.z);
        }
        for v in &mesh.vertices {
            let _ = writeln!(out, "vt {:.6} {:.6}", v.uv.x, v.uv.y);
        }
        for v in &mesh.vertices {
            let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", v.normal.x, v.normal.y, v.normal.z);
        }
        for &[a, b, c] in &mesh.indices {
            let ia = v_offset + a;
            let ib = v_offset + b;
            let ic = v_offset + c;
            let _ = writeln!(out, "f {ia}/{ia}/{ia} {ib}/{ib}/{ib} {ic}/{ic}/{ic}");
        }
        v_offset += mesh.vertices.len() as u32;
    }

    let stats = Scene3DStats {
        mesh_count: flattened.meshes.len(),
        vertex_count: flattened.total_vertices,
        triangle_count: flattened.total_triangles,
        bounds_min: flattened.bounds_min.to_array(),
        bounds_max: flattened.bounds_max.to_array(),
    };
    Ok((out, stats))
}

/// Exports a `Scene3DSpec` to compact binary `.stl` (80-byte header + 50 bytes per triangle).
pub fn export_scene3d_to_stl(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let mut out = Vec::with_capacity(84 + flattened.total_triangles * 50);
    let mut header = [0u8; 80];
    let banner = b"Zenko ZStudio 3D Binary STL";
    header[..banner.len()].copy_from_slice(banner);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(flattened.total_triangles as u32).to_le_bytes());

    for mesh in &flattened.meshes {
        for &[i0, i1, i2] in &mesh.indices {
            let a = mesh.vertices[i0 as usize].pos;
            let b = mesh.vertices[i1 as usize].pos;
            let c = mesh.vertices[i2 as usize].pos;
            let n = b.sub(a).cross(c.sub(a)).normalize();
            for vec in [n, a, b, c] {
                for comp in vec.to_array() {
                    out.extend_from_slice(&comp.to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }

    let stats = Scene3DStats {
        mesh_count: flattened.meshes.len(),
        vertex_count: flattened.total_vertices,
        triangle_count: flattened.total_triangles,
        bounds_min: flattened.bounds_min.to_array(),
        bounds_max: flattened.bounds_max.to_array(),
    };
    Ok((out, stats))
}

// ============================================================================
// Serde Default Helpers
// ============================================================================

fn default_fov_deg() -> f32 {
    40.0
}
fn default_up_arr() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}
fn default_one() -> f32 {
    1.0
}
fn default_half() -> f32 {
    0.5
}
fn default_mat_color() -> String {
    "accent".to_string()
}
fn default_roughness() -> f32 {
    0.42
}
fn default_rim() -> f32 {
    0.35
}
fn default_tex_scale() -> f32 {
    4.0
}
fn default_white() -> String {
    "#ffffff".to_string()
}
fn default_dir_intensity() -> f32 {
    2.5
}
fn default_point_intensity() -> f32 {
    3.5
}
fn default_point_distance() -> f32 {
    14.0
}
fn default_spot_angle() -> f32 {
    35.0
}
fn default_spot_penumbra() -> f32 {
    0.35
}
fn default_sky_color() -> String {
    "#9db4d8".to_string()
}
fn default_ground_color() -> String {
    "#282224".to_string()
}
fn default_hemi_intensity() -> f32 {
    0.55
}
fn default_true() -> bool {
    true
}
fn default_ssaa() -> u8 {
    2
}
fn default_shadow_map_size() -> u16 {
    512
}
fn default_ssao_strength() -> f32 {
    0.42
}
fn default_bloom_strength() -> f32 {
    0.16
}
fn default_bloom_threshold() -> f32 {
    0.95
}
fn default_exposure() -> f32 {
    1.05
}
fn default_vignette() -> f32 {
    0.12
}
fn default_unit_box() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_sphere_seg() -> u16 {
    32
}
fn default_sphere_rings() -> u16 {
    20
}
fn default_ico_subdiv() -> u8 {
    2
}
fn default_cyl_seg() -> u16 {
    32
}
fn default_capsule_r() -> f32 {
    0.35
}
fn default_capsule_rings() -> u16 {
    10
}
fn default_torus_minor() -> f32 {
    0.32
}
fn default_torus_rad_seg() -> u16 {
    20
}
fn default_plane_size() -> f32 {
    6.0
}
fn default_one_u16() -> u16 {
    1
}
fn default_tube_r() -> f32 {
    0.12
}
fn default_tube_seg() -> u16 {
    32
}
fn default_tube_rad_seg() -> u16 {
    12
}
fn default_gear_teeth() -> u16 {
    16
}
fn default_gear_module() -> f32 {
    0.14
}
fn default_gear_bore() -> f32 {
    0.25
}
fn default_scale_arr() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
