//! Procedural Studio HDRI (`RoomEnvironment`), Analytical Preetham/Nishita Physical Sky,
//! and 6-Face Prefiltered Mipmapped Environment Map (`PmremCubemap`) inspired by
//! Google Filament and Three.js `PMREMGenerator` — zero external `.hdr` assets, ~180 KB RAM.

use super::constants::{
    ENV_DESC_CLEAN_WHITE, ENV_DESC_DAYLIGHT, ENV_DESC_NIGHT_NEON, ENV_DESC_OVERCAST,
    ENV_DESC_STUDIO, ENV_DESC_SUNSET, ENV_DESC_VOID, EnvironmentDescriptor, PMREM_BASE_SIZE,
    PMREM_MIP_LEVELS,
};
use super::math::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentPreset3D {
    #[default]
    Studio,
    Daylight,
    Sunset,
    Overcast,
    NightNeon,
    CleanWhite,
    Void,
}

impl EnvironmentPreset3D {
    pub const fn descriptor(self) -> &'static EnvironmentDescriptor {
        match self {
            Self::Studio => &ENV_DESC_STUDIO,
            Self::Daylight => &ENV_DESC_DAYLIGHT,
            Self::Sunset => &ENV_DESC_SUNSET,
            Self::Overcast => &ENV_DESC_OVERCAST,
            Self::NightNeon => &ENV_DESC_NIGHT_NEON,
            Self::CleanWhite => &ENV_DESC_CLEAN_WHITE,
            Self::Void => &ENV_DESC_VOID,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Environment3DSpec {
    #[serde(default)]
    pub preset: EnvironmentPreset3D,
    #[serde(default = "default_env_intensity")]
    pub intensity: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_elevation_deg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_azimuth_deg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turbidity: Option<f32>,
    /// When true, renders the procedural HDRI sky/studio dome directly as the visible background.
    #[serde(default)]
    pub visible_background: bool,
}

fn default_env_intensity() -> f32 {
    1.0
}

impl Default for Environment3DSpec {
    fn default() -> Self {
        Self {
            preset: EnvironmentPreset3D::Studio,
            intensity: 1.0,
            rotation_deg: 0.0,
            sun_elevation_deg: None,
            sun_azimuth_deg: None,
            turbidity: None,
            visible_background: false,
        }
    }
}

struct CubeMip {
    size: usize,
    /// 6 faces stored consecutively (`+X, -X, +Y, -Y, +Z, -Z`), `size * size` texels per face.
    faces: Vec<Vec3>,
}

/// 6-face prefiltered HDR cubemap with `PMREM_MIP_LEVELS` roughness mip levels.
pub struct PmremCubemap {
    mips: Vec<CubeMip>,
    intensity: f32,
    inv_rot_y: Mat4,
    pub sun_dir: Vec3,
}

impl PmremCubemap {
    /// Bakes a procedural `RoomEnvironment` or analytical Nishita/Preetham sky cubemap + roughness mips.
    pub fn build(spec: &Environment3DSpec) -> Self {
        let desc = spec.preset.descriptor();
        let elev = spec
            .sun_elevation_deg
            .unwrap_or(desc.default_sun_elevation_deg)
            .clamp(-8.0, 89.0)
            .to_radians();
        let azim = spec
            .sun_azimuth_deg
            .unwrap_or(desc.default_sun_azimuth_deg)
            .to_radians();
        let sun_dir = Vec3::new(
            elev.cos() * azim.sin(),
            elev.sin(),
            elev.cos() * azim.cos(),
        )
        .normalize();
        let turbidity = spec
            .turbidity
            .unwrap_or(desc.default_turbidity)
            .clamp(1.0, 12.0);

        let base_size = PMREM_BASE_SIZE;
        let mut base_faces = vec![Vec3::ZERO; 6 * base_size * base_size];
        for face in 0..6 {
            let face_off = face * base_size * base_size;
            for y in 0..base_size {
                let v = ((y as f32 + 0.5) / (base_size as f32)) * 2.0 - 1.0;
                for x in 0..base_size {
                    let u = ((x as f32 + 0.5) / (base_size as f32)) * 2.0 - 1.0;
                    let dir = cube_face_uv_to_dir(face, u, v);
                    base_faces[face_off + y * base_size + x] =
                        eval_procedural_environment(desc, dir, sun_dir, turbidity);
                }
            }
        }

        let mut mips = Vec::with_capacity(PMREM_MIP_LEVELS);
        mips.push(CubeMip {
            size: base_size,
            faces: base_faces,
        });

        // Build progressively prefiltered roughness mips (smooth specular -> diffuse irradiance).
        for level in 1..PMREM_MIP_LEVELS {
            let prev = &mips[level - 1];
            let next_size = (prev.size / 2).max(2);
            let blurred = downsample_and_convolve_cube(prev, next_size);
            mips.push(CubeMip {
                size: next_size,
                faces: blurred,
            });
        }

        Self {
            mips,
            intensity: spec.intensity.clamp(0.0, 8.0),
            inv_rot_y: Mat4::from_rot_y(-spec.rotation_deg.to_radians()),
            sun_dir,
        }
    }

    /// Samples prefiltered specular IBL radiance for unit reflection vector `dir` and `roughness in [0, 1]`.
    #[inline]
    pub fn sample_specular(&self, dir: Vec3, roughness: f32) -> Vec3 {
        let rdir = self.inv_rot_y.transform_vec(dir).normalize();
        let max_mip = (self.mips.len().saturating_sub(1)) as f32;
        let lod = (roughness.clamp(0.0, 1.0).powf(0.75) * max_mip).clamp(0.0, max_mip);
        let lo = lod.floor() as usize;
        let hi = (lo + 1).min(self.mips.len() - 1);
        let frac = lod - (lo as f32);
        let c0 = sample_cube_bilinear(&self.mips[lo], rdir);
        let c1 = if hi == lo {
            c0
        } else {
            sample_cube_bilinear(&self.mips[hi], rdir)
        };
        c0.lerp(c1, frac).scale(self.intensity)
    }

    /// Samples smooth diffuse hemisphere irradiance from the lowest roughness mip.
    #[inline]
    pub fn sample_diffuse(&self, normal: Vec3) -> Vec3 {
        let ndir = self.inv_rot_y.transform_vec(normal).normalize();
        let last = self.mips.len().saturating_sub(1);
        sample_cube_bilinear(&self.mips[last], ndir).scale(self.intensity)
    }

    /// Samples sharp mip-0 background dome color along camera ray `dir`.
    #[inline]
    pub fn sample_background(&self, dir: Vec3) -> Vec3 {
        let rdir = self.inv_rot_y.transform_vec(dir).normalize();
        sample_cube_bilinear(&self.mips[0], rdir).scale(self.intensity)
    }
}

fn eval_procedural_environment(
    desc: &EnvironmentDescriptor,
    dir: Vec3,
    sun_dir: Vec3,
    turbidity: f32,
) -> Vec3 {
    let zenith = Vec3::from_array(desc.zenith_rgb);
    let horizon = Vec3::from_array(desc.horizon_rgb);
    let ground = Vec3::from_array(desc.ground_rgb);

    let mut rad = if dir.y >= 0.0 {
        let h_pow = (1.0 - dir.y).powf(2.6);
        let base_sky = zenith.lerp(horizon, h_pow);
        if desc.is_physical_sky {
            // Analytical Rayleigh + Henyey-Greenstein Mie atmospheric scattering + crisp solar disk
            let cos_theta = dir.dot(sun_dir).clamp(-1.0, 1.0);
            let g = (0.76 - (turbidity - 2.0) * 0.03).clamp(0.5, 0.88);
            let g2 = g * g;
            let mie_phase = (1.0 - g2) / (4.0 * std::f32::consts::PI * (1.0 + g2 - 2.0 * g * cos_theta).powf(1.5)).max(1e-3);
            let sun_warmth = (1.0 - sun_dir.y.clamp(0.0, 1.0)).powf(1.8);
            let sun_tint = Vec3::new(1.0, 0.94 - 0.42 * sun_warmth, 0.85 - 0.62 * sun_warmth);
            let mie_glow = sun_tint.scale((mie_phase * 0.16 * (turbidity * 0.45)).min(2.6));
            let sun_disk = smoothstep(0.9965, 0.9994, cos_theta);
            let solar_rad = sun_tint.scale(sun_disk * 14.0);
            let rayleigh_scatter = horizon.scale((1.0 - dir.y).powf(5.0) * 0.28 * sun_warmth);
            base_sky.add(mie_glow).add(rayleigh_scatter).add(solar_rad)
        } else {
            base_sky
        }
    } else {
        let g_blend = (-dir.y).powf(0.55).clamp(0.0, 1.0);
        horizon.scale(0.65).lerp(ground, g_blend)
    };

    // Add studio softbox panels (RoomEnvironment lightboxes)
    for panel in desc.softboxes {
        let pdir = Vec3::from_array(panel.dir).normalize();
        let alignment = dir.dot(pdir);
        let mask = smoothstep(panel.cos_outer, panel.cos_inner, alignment);
        if mask > 1e-4 {
            rad = rad.add(Vec3::from_array(panel.radiance).scale(mask));
        }
    }
    rad
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn cube_face_uv_to_dir(face: usize, u: f32, v: f32) -> Vec3 {
    match face {
        0 => Vec3::new(1.0, -v, -u).normalize(),  // +X
        1 => Vec3::new(-1.0, -v, u).normalize(),  // -X
        2 => Vec3::new(u, 1.0, v).normalize(),    // +Y
        3 => Vec3::new(u, -1.0, -v).normalize(),  // -Y
        4 => Vec3::new(u, -v, 1.0).normalize(),   // +Z
        _ => Vec3::new(-u, -v, -1.0).normalize(), // -Z
    }
}

#[inline]
fn dir_to_cube_face_uv(dir: Vec3) -> (usize, f32, f32) {
    let ax = dir.x.abs();
    let ay = dir.y.abs();
    let az = dir.z.abs();
    if ax >= ay && ax >= az {
        let inv = 1.0 / ax.max(1e-6);
        if dir.x >= 0.0 {
            (0, -dir.z * inv, -dir.y * inv)
        } else {
            (1, dir.z * inv, -dir.y * inv)
        }
    } else if ay >= ax && ay >= az {
        let inv = 1.0 / ay.max(1e-6);
        if dir.y >= 0.0 {
            (2, dir.x * inv, dir.z * inv)
        } else {
            (3, dir.x * inv, -dir.z * inv)
        }
    } else {
        let inv = 1.0 / az.max(1e-6);
        if dir.z >= 0.0 {
            (4, dir.x * inv, -dir.y * inv)
        } else {
            (5, -dir.x * inv, -dir.y * inv)
        }
    }
}

fn sample_cube_bilinear(mip: &CubeMip, dir: Vec3) -> Vec3 {
    let (face, u, v) = dir_to_cube_face_uv(dir);
    let s = mip.size;
    let fx = ((u * 0.5 + 0.5) * (s as f32) - 0.5).clamp(0.0, (s - 1) as f32);
    let fy = ((v * 0.5 + 0.5) * (s as f32) - 0.5).clamp(0.0, (s - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(s - 1);
    let y1 = (y0 + 1).min(s - 1);
    let tx = fx - (x0 as f32);
    let ty = fy - (y0 as f32);
    let off = face * s * s;
    let c00 = mip.faces[off + y0 * s + x0];
    let c10 = mip.faces[off + y0 * s + x1];
    let c01 = mip.faces[off + y1 * s + x0];
    let c11 = mip.faces[off + y1 * s + x1];
    c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
}

/// Cross-face direction-aware convolution downsample so cubemap seams stay invisible across roughness mips.
fn downsample_and_convolve_cube(prev: &CubeMip, next_size: usize) -> Vec<Vec3> {
    const CONE_TAPS: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.24, 0.0),
        (-0.24, 0.0),
        (0.0, 0.24),
        (0.0, -0.24),
    ];
    const TAP_WEIGHTS: [f32; 5] = [0.36, 0.16, 0.16, 0.16, 0.16];

    let mut out = vec![Vec3::ZERO; 6 * next_size * next_size];
    for face in 0..6 {
        let face_off = face * next_size * next_size;
        for y in 0..next_size {
            let v = ((y as f32 + 0.5) / (next_size as f32)) * 2.0 - 1.0;
            for x in 0..next_size {
                let u = ((x as f32 + 0.5) / (next_size as f32)) * 2.0 - 1.0;
                let center_dir = cube_face_uv_to_dir(face, u, v);
                let (t_ax, b_ax) = super::math::build_onb(center_dir);
                let mut acc = Vec3::ZERO;
                for (&(ox, oy), &w) in CONE_TAPS.iter().zip(TAP_WEIGHTS.iter()) {
                    let sdir = center_dir.add(t_ax.scale(ox)).add(b_ax.scale(oy)).normalize();
                    acc = acc.add(sample_cube_bilinear(prev, sdir).scale(w));
                }
                out[face_off + y * next_size + x] = acc;
            }
        }
    }
    out
}
