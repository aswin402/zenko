//! Procedural Studio HDRI (`RoomEnvironment`), Analytical Preetham/Nishita Physical Sky,
//! Pure-Rust Radiance `.hdr` (RGBE) Equirectangular Loader, 64x64 GGX Importance-Sampled
//! `PmremCubemap`, and Split-Sum DFG BRDF LUT with Fdez-Agüera Multi-Scattering Energy
//! Conservation (Three.js r180+ / Google Filament parity — zero external crates).

use super::constants::{
    DFG_LUT_SAMPLES, DFG_LUT_SIZE, ENV_DESC_CLEAN_WHITE, ENV_DESC_DAYLIGHT, ENV_DESC_NIGHT_NEON,
    ENV_DESC_OVERCAST, ENV_DESC_STUDIO, ENV_DESC_SUNSET, ENV_DESC_VOID, EnvironmentDescriptor,
    MAX_HDR_DIM, PMREM_BASE_SIZE, PMREM_GGX_SAMPLES, PMREM_MIP_LEVELS,
};
use super::io::decode_base64_bytes;
use super::math::{Mat4, Vec2, Vec3, build_onb, halton};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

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
    /// Optional 3-axis Euler environment rotation (`[rx, ry, rz]` degrees, Three.js `environmentRotation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_xyz_deg: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_elevation_deg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_azimuth_deg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turbidity: Option<f32>,
    /// When true, renders the HDRI sky/studio dome directly as the visible background.
    #[serde(default)]
    pub visible_background: bool,
    /// Three.js `scene.backgroundBlurriness` (`0.0` = sharp mip-0, `1.0` = soft bokeh studio dome).
    #[serde(default)]
    pub background_blurriness: f32,
    /// Optional separate background exposure multiplier (`scene.backgroundIntensity`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_intensity: Option<f32>,
    /// Optional base64-encoded Radiance `.hdr` (RGBE) equirectangular HDRI map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr_base64: Option<String>,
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
            rotation_xyz_deg: None,
            sun_elevation_deg: None,
            sun_azimuth_deg: None,
            turbidity: None,
            visible_background: false,
            background_blurriness: 0.0,
            background_intensity: None,
            hdr_base64: None,
        }
    }
}

// ============================================================================
// Precomputed Split-Sum DFG BRDF Integration LUT & Fdez-Agüera Multi-Scattering
// ============================================================================

/// 32x32 precomputed GGX Split-Sum DFG BRDF LUT (`(scale, bias)` per `(ndotv, roughness)`).
pub struct DfgLut {
    size: usize,
    data: Vec<Vec2>,
}

static GLOBAL_DFG_LUT: OnceLock<DfgLut> = OnceLock::new();

impl DfgLut {
    pub fn global() -> &'static Self {
        GLOBAL_DFG_LUT.get_or_init(Self::compute)
    }

    fn compute() -> Self {
        let s = DFG_LUT_SIZE;
        let mut data = vec![Vec2::new(1.0, 0.0); s * s];
        for ry in 0..s {
            let roughness = ((ry as f32 + 0.5) / (s as f32)).clamp(0.02, 1.0);
            let alpha = roughness * roughness;
            let a2 = alpha * alpha;
            for vx in 0..s {
                let ndotv = ((vx as f32 + 0.5) / (s as f32)).clamp(0.01, 1.0);
                let v = Vec3::new((1.0 - ndotv * ndotv).max(0.0).sqrt(), 0.0, ndotv);
                let mut acc_a = 0.0_f32;
                let mut acc_b = 0.0_f32;
                for i in 0..DFG_LUT_SAMPLES {
                    let u1 = (i as f32 + 0.5) / (DFG_LUT_SAMPLES as f32);
                    let u2 = halton(i + 1, 2);
                    let h = importance_sample_ggx_local(u1, u2, a2);
                    let vdh = v.dot(h).max(0.0);
                    let l = h.scale(2.0 * vdh).sub(v);
                    let ndotl = l.z;
                    if ndotl > 0.0 {
                        let ndoth = h.z.max(1e-5);
                        let g = geometry_smith_ibl(ndotv, ndotl, alpha);
                        let g_vis = (g * vdh) / (ndoth * ndotv).max(1e-5);
                        let fc = (1.0 - vdh).powi(5);
                        acc_a += (1.0 - fc) * g_vis;
                        acc_b += fc * g_vis;
                    }
                }
                let inv_n = 1.0 / (DFG_LUT_SAMPLES as f32);
                data[ry * s + vx] = Vec2::new((acc_a * inv_n).clamp(0.0, 1.0), (acc_b * inv_n).clamp(0.0, 1.0));
            }
        }
        Self { size: s, data }
    }

    /// Bilinearly samples `(scale, bias)` from the split-sum DFG LUT.
    #[inline]
    pub fn sample(&self, ndotv: f32, roughness: f32) -> Vec2 {
        let s = self.size;
        let fx = (ndotv.clamp(0.0, 1.0) * (s as f32) - 0.5).clamp(0.0, (s - 1) as f32);
        let fy = (roughness.clamp(0.0, 1.0) * (s as f32) - 0.5).clamp(0.0, (s - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(s - 1);
        let y1 = (y0 + 1).min(s - 1);
        let tx = fx - (x0 as f32);
        let ty = fy - (y0 as f32);
        let c00 = self.data[y0 * s + x0];
        let c10 = self.data[y0 * s + x1];
        let c01 = self.data[y1 * s + x0];
        let c11 = self.data[y1 * s + x1];
        c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
    }

    /// Combined Fdez-Agüera (2019) Multi-Scattering IBL + direct BRDF compensation from a SINGLE
    /// DFG LUT sample (`(spec_ibl_w, kd_ms, direct_ms_comp)` — halves per-pixel DFG LUT lookups).
    #[inline]
    pub fn eval_multiscatter_all(&self, ndotv: f32, roughness: f32, f0: Vec3) -> (Vec3, Vec3, Vec3) {
        let dfg = self.sample(ndotv, roughness);
        let f_ss = f0.scale(dfg.x).add(Vec3::splat(dfg.y));
        let e_ss = (dfg.x + dfg.y).clamp(0.05, 1.0);
        let e_ms = (1.0 - e_ss).max(0.0);
        let f_avg = f0.add(Vec3::ONE.sub(f0).scale(1.0 / 21.0));
        let denom = Vec3::ONE.sub(f_avg.scale(e_ms));
        let f_ms = Vec3::new(
            (e_ms * f_ss.x * f_avg.x) / denom.x.max(1e-4),
            (e_ms * f_ss.y * f_avg.y) / denom.y.max(1e-4),
            (e_ms * f_ss.z * f_avg.z) / denom.z.max(1e-4),
        );
        let total_spec = f_ss.add(f_ms);
        let kd = Vec3::ONE.sub(total_spec).max(Vec3::ZERO);
        let e_direct = e_ss.max(0.15);
        let extra = (1.0 / e_direct - 1.0).clamp(0.0, 2.0);
        let ms_comp = Vec3::ONE.add(f0.scale(extra));
        (total_spec, kd, ms_comp)
    }

    /// Fdez-Agüera (2019) Multi-Scattering GGX IBL Specular & Diffuse Weight Factors.
    /// Returns `(total_spec_weight, energy_conserved_diffuse_weight)` so rough metals pass the
    /// White Furnace Test instead of darkening.
    #[inline]
    pub fn eval_multiscatter_ibl(&self, ndotv: f32, roughness: f32, f0: Vec3) -> (Vec3, Vec3) {
        let dfg = self.sample(ndotv, roughness);
        let f_ss = f0.scale(dfg.x).add(Vec3::splat(dfg.y));
        let e_ss = (dfg.x + dfg.y).clamp(0.05, 1.0);
        let e_ms = (1.0 - e_ss).max(0.0);
        let f_avg = f0.add(Vec3::ONE.sub(f0).scale(1.0 / 21.0));
        let denom = Vec3::ONE.sub(f_avg.scale(e_ms));
        let f_ms = Vec3::new(
            (e_ms * f_ss.x * f_avg.x) / denom.x.max(1e-4),
            (e_ms * f_ss.y * f_avg.y) / denom.y.max(1e-4),
            (e_ms * f_ss.z * f_avg.z) / denom.z.max(1e-4),
        );
        let total_spec = f_ss.add(f_ms);
        let kd = Vec3::ONE.sub(total_spec).max(Vec3::ZERO);
        (total_spec, kd)
    }

    /// Analytical Fdez-Agüera multi-scattering direct-BRDF compensation factor (`1 + f0 * (1/E - 1)`).
    #[inline]
    pub fn direct_multiscatter_compensation(&self, ndotv: f32, roughness: f32, f0: Vec3) -> Vec3 {
        let dfg = self.sample(ndotv, roughness);
        let e_ss = (dfg.x + dfg.y).clamp(0.15, 1.0);
        let extra = (1.0 / e_ss - 1.0).clamp(0.0, 2.0);
        Vec3::ONE.add(f0.scale(extra))
    }
}

#[inline]
fn importance_sample_ggx_local(u1: f32, u2: f32, a2: f32) -> Vec3 {
    let phi = TAU * u1;
    let cos_theta = ((1.0 - u2) / (1.0 + (a2 - 1.0) * u2).max(1e-6))
        .max(0.0)
        .sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    let (sp, cp) = phi.sin_cos();
    Vec3::new(cp * sin_theta, sp * sin_theta, cos_theta)
}

#[inline]
fn geometry_smith_ibl(ndotv: f32, ndotl: f32, alpha: f32) -> f32 {
    let k = (alpha * alpha) * 0.5;
    let gv = ndotv / (ndotv * (1.0 - k) + k).max(1e-5);
    let gl = ndotl / (ndotl * (1.0 - k) + k).max(1e-5);
    gv * gl
}

// ============================================================================
// Pure-Rust Radiance `.hdr` (RGBE) Equirectangular HDRI Decoder (Zero Crates)
// ============================================================================

#[derive(Debug, Clone)]
pub struct EquirectHdr {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Vec3>,
}

impl EquirectHdr {
    /// Decodes a Radiance RGBE `.hdr` image (both adaptive RLE and uncompressed scanlines).
    pub fn decode_rgbe(bytes: &[u8]) -> Option<Self> {
        let mut cursor = 0usize;
        let mut seen_blank = false;
        let mut dims: Option<(usize, usize)> = None;

        // Parse ASCII header lines until empty line + `-Y <H> +X <W>` resolution line
        while cursor < bytes.len() {
            let line_start = cursor;
            while cursor < bytes.len() && bytes[cursor] != b'\n' {
                cursor += 1;
            }
            let line_end = if cursor > line_start && bytes[cursor - 1] == b'\r' {
                cursor - 1
            } else {
                cursor
            };
            if cursor < bytes.len() {
                cursor += 1;
            }
            let line = std::str::from_utf8(&bytes[line_start..line_end]).ok()?.trim();
            if !seen_blank {
                if line.is_empty() {
                    seen_blank = true;
                }
                continue;
            }
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() == 4
                && (tokens[0] == "-Y" || tokens[0] == "+Y")
                && (tokens[2] == "+X" || tokens[2] == "-X")
            {
                let h = tokens[1].parse::<usize>().ok()?;
                let w = tokens[3].parse::<usize>().ok()?;
                if w == 0 || h == 0 || w > MAX_HDR_DIM || h > MAX_HDR_DIM {
                    return None;
                }
                dims = Some((w, h));
                break;
            }
            return None;
        }

        let (w, h) = dims?;
        let mut pixels = vec![Vec3::ZERO; w * h];
        let mut scanline = vec![0u8; w * 4];

        for y in 0..h {
            if cursor + 4 > bytes.len() {
                return None;
            }
            let b0 = bytes[cursor];
            let b1 = bytes[cursor + 1];
            let b2 = bytes[cursor + 2];
            let b3 = bytes[cursor + 3];
            let rle_width = ((usize::from(b2)) << 8) | usize::from(b3);

            if b0 == 2 && b1 == 2 && (b2 & 0x80) == 0 && rle_width == w && w >= 8 && w <= 0x7fff {
                cursor += 4;
                for ch in 0..4 {
                    let mut x = 0usize;
                    while x < w {
                        if cursor >= bytes.len() {
                            return None;
                        }
                        let code = bytes[cursor];
                        cursor += 1;
                        if code > 128 {
                            let count = usize::from(code - 128);
                            if cursor >= bytes.len() || x + count > w {
                                return None;
                            }
                            let val = bytes[cursor];
                            cursor += 1;
                            for k in 0..count {
                                scanline[(x + k) * 4 + ch] = val;
                            }
                            x += count;
                        } else {
                            let count = usize::from(code);
                            if count == 0 || cursor + count > bytes.len() || x + count > w {
                                return None;
                            }
                            for k in 0..count {
                                scanline[(x + k) * 4 + ch] = bytes[cursor + k];
                            }
                            cursor += count;
                            x += count;
                        }
                    }
                }
            } else {
                let raw_len = w * 4;
                if cursor + raw_len > bytes.len() {
                    return None;
                }
                scanline.copy_from_slice(&bytes[cursor..cursor + raw_len]);
                cursor += raw_len;
            }

            let row_off = y * w;
            for x in 0..w {
                let r = scanline[x * 4];
                let g = scanline[x * 4 + 1];
                let b = scanline[x * 4 + 2];
                let e = scanline[x * 4 + 3];
                pixels[row_off + x] = rgbe_to_linear_vec3(r, g, b, e);
            }
        }

        Some(Self {
            width: w,
            height: h,
            pixels,
        })
    }

    /// Bilinearly samples equirectangular HDR radiance for a unit world direction.
    #[inline]
    pub fn sample_dir(&self, dir: Vec3) -> Vec3 {
        let u = (dir.z.atan2(dir.x) / TAU + 0.5).rem_euclid(1.0);
        let v = (dir.y.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 1.0);
        let fx = u * (self.width as f32) - 0.5;
        let fy = (v * (self.height as f32) - 0.5).clamp(0.0, (self.height - 1) as f32);
        let x0 = (fx.floor() as i32).rem_euclid(self.width as i32) as usize;
        let x1 = (x0 + 1) % self.width;
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let c00 = self.pixels[y0 * self.width + x0];
        let c10 = self.pixels[y0 * self.width + x1];
        let c01 = self.pixels[y1 * self.width + x0];
        let c11 = self.pixels[y1 * self.width + x1];
        c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
    }

    /// Estimates the brightest light direction in the HDRI dome (for automatic key shadow alignment).
    pub fn brightest_direction(&self) -> Vec3 {
        let mut best_lum = -1.0_f32;
        let mut best_dir = Vec3::new(0.6, 0.7, 0.4).normalize();
        let step_y = (self.height / 32).max(1);
        let step_x = (self.width / 64).max(1);
        for y in (0..self.height).step_by(step_y) {
            let theta = ((y as f32 + 0.5) / (self.height as f32)) * PI;
            let st = theta.sin();
            let ct = theta.cos();
            for x in (0..self.width).step_by(step_x) {
                let lum = self.pixels[y * self.width + x].luminance() * st;
                if lum > best_lum {
                    best_lum = lum;
                    let phi = (((x as f32 + 0.5) / (self.width as f32)) - 0.5) * TAU;
                    best_dir = Vec3::new(st * phi.cos(), ct, st * phi.sin()).normalize();
                }
            }
        }
        best_dir
    }
}

#[inline]
fn rgbe_to_linear_vec3(r: u8, g: u8, b: u8, e: u8) -> Vec3 {
    if e == 0 {
        return Vec3::ZERO;
    }
    let scale = 2.0_f32.powi(i32::from(e) - 136);
    Vec3::new(
        (f32::from(r) + 0.5) * scale,
        (f32::from(g) + 0.5) * scale,
        (f32::from(b) + 0.5) * scale,
    )
}

// ============================================================================
// 64x64 6-Mip GGX Importance-Sampled PMREM Cubemap
// ============================================================================

struct CubeMip {
    size: usize,
    /// 6 faces stored consecutively (`+X, -X, +Y, -Y, +Z, -Z`), `size * size` texels per face.
    faces: Vec<Vec3>,
}

/// 6-face prefiltered HDR cubemap with `PMREM_MIP_LEVELS` GGX-convolved roughness mip levels.
/// Procedural environment mips are shared via a bounded 8-entry cache (`Arc<Vec<CubeMip>>`) so
/// repeated stills and multi-frame 3D animations reuse prefiltered GGX cubemaps at O(1) cost.
pub struct PmremCubemap {
    mips: std::sync::Arc<Vec<CubeMip>>,
    intensity: f32,
    bg_intensity: f32,
    bg_blurriness: f32,
    inv_rot: Mat4,
    pub sun_dir: Vec3,
}

fn procedural_pmrem_cache_key(
    preset: EnvironmentPreset3D,
    elev_rad: f32,
    azim_rad: f32,
    turbidity: f32,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (preset as u8).hash(&mut h);
    elev_rad.to_bits().hash(&mut h);
    azim_rad.to_bits().hash(&mut h);
    turbidity.to_bits().hash(&mut h);
    h.finish()
}

impl PmremCubemap {
    /// Bakes a procedural `RoomEnvironment`, analytical sky, or Radiance `.hdr` into a 64x64 GGX PMREM.
    pub fn build(spec: &Environment3DSpec) -> Self {
        let _ = DfgLut::global();
        let desc = spec.preset.descriptor();
        let decoded_hdr = spec
            .hdr_base64
            .as_deref()
            .map(decode_base64_bytes)
            .and_then(|b| EquirectHdr::decode_rgbe(&b));

        let elev = spec
            .sun_elevation_deg
            .unwrap_or(desc.default_sun_elevation_deg)
            .clamp(-8.0, 89.0)
            .to_radians();
        let azim = spec
            .sun_azimuth_deg
            .unwrap_or(desc.default_sun_azimuth_deg)
            .to_radians();
        let sun_dir = if let Some(ref hdr) = decoded_hdr {
            hdr.brightest_direction()
        } else {
            Vec3::new(
                elev.cos() * azim.sin(),
                elev.sin(),
                elev.cos() * azim.cos(),
            )
            .normalize()
        };
        let turbidity = spec
            .turbidity
            .unwrap_or(desc.default_turbidity)
            .clamp(1.0, 12.0);

        let inv_rot = if let Some([rx, ry, rz]) = spec.rotation_xyz_deg {
            Mat4::from_rot_z(-rz.to_radians())
                .mul(Mat4::from_rot_x(-rx.to_radians()))
                .mul(Mat4::from_rot_y(-ry.to_radians()))
        } else {
            Mat4::from_rot_y(-spec.rotation_deg.to_radians())
        };
        let intensity = spec.intensity.clamp(0.0, 8.0);
        let bg_intensity = spec.background_intensity.unwrap_or(intensity).clamp(0.0, 8.0);

        // Reuse bounded 8-entry GGX PMREM cache for procedural environments (zero per-frame rebuild!).
        static PROC_CACHE: OnceLock<std::sync::Mutex<Vec<(u64, std::sync::Arc<Vec<CubeMip>>)>>> =
            OnceLock::new();
        let proc_key = if decoded_hdr.is_none() {
            let k = procedural_pmrem_cache_key(spec.preset, elev, azim, turbidity);
            if let Ok(guard) = PROC_CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new())).lock()
                && let Some((_, cached_mips)) = guard.iter().find(|(ck, _)| *ck == k)
            {
                return Self {
                    mips: std::sync::Arc::clone(cached_mips),
                    intensity,
                    bg_intensity,
                    bg_blurriness: spec.background_blurriness.clamp(0.0, 1.0),
                    inv_rot,
                    sun_dir,
                };
            }
            Some(k)
        } else {
            None
        };

        let base_size = PMREM_BASE_SIZE;
        let mut base_faces = vec![Vec3::ZERO; 6 * base_size * base_size];
        let face_len = base_size * base_size;

        // Pre-normalize static softbox panel directions once instead of per cubemap texel.
        let norm_panels: Vec<(Vec3, f32, f32, Vec3)> = desc
            .softboxes
            .iter()
            .map(|p| {
                (
                    Vec3::from_array(p.dir).normalize(),
                    p.cos_outer,
                    p.cos_inner,
                    Vec3::from_array(p.radiance),
                )
            })
            .collect();

        // Populate base 64x64 mip across 6 faces in parallel
        std::thread::scope(|scope| {
            let hdr_ref = decoded_hdr.as_ref();
            let panels_ref = norm_panels.as_slice();
            for (face, face_slice) in base_faces.chunks_exact_mut(face_len).enumerate() {
                scope.spawn(move || {
                    for y in 0..base_size {
                        let v = ((y as f32 + 0.5) / (base_size as f32)) * 2.0 - 1.0;
                        let row = y * base_size;
                        for x in 0..base_size {
                            let u = ((x as f32 + 0.5) / (base_size as f32)) * 2.0 - 1.0;
                            let dir = cube_face_uv_to_dir(face, u, v);
                            face_slice[row + x] = match hdr_ref {
                                Some(h) => h.sample_dir(dir),
                                None => eval_procedural_environment(
                                    desc, dir, sun_dir, turbidity, panels_ref,
                                ),
                            };
                        }
                    }
                });
            }
        });

        let mut mips = Vec::with_capacity(PMREM_MIP_LEVELS);
        mips.push(CubeMip {
            size: base_size,
            faces: base_faces,
        });

        // GGX importance-sampled specular convolution for mips 1..PMREM_MIP_LEVELS
        for level in 1..PMREM_MIP_LEVELS {
            let next_size = (base_size >> level).max(2);
            let roughness = (level as f32) / ((PMREM_MIP_LEVELS - 1) as f32);
            let convolved = prefilter_ggx_cube(&mips[0], next_size, roughness);
            mips.push(CubeMip {
                size: next_size,
                faces: convolved,
            });
        }

        let mips_arc = std::sync::Arc::new(mips);
        if let Some(k) = proc_key
            && let Ok(mut guard) =
                PROC_CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new())).lock()
        {
            if guard.len() >= 8 {
                guard.remove(0);
            }
            guard.push((k, std::sync::Arc::clone(&mips_arc)));
        }

        Self {
            mips: mips_arc,
            intensity,
            bg_intensity,
            bg_blurriness: spec.background_blurriness.clamp(0.0, 1.0),
            inv_rot,
            sun_dir,
        }
    }

    /// Samples prefiltered specular IBL radiance for unit reflection vector `dir` and `roughness in [0, 1]`.
    #[inline]
    pub fn sample_specular(&self, dir: Vec3, roughness: f32) -> Vec3 {
        let rdir = self.inv_rot.transform_vec(dir).normalize();
        self.sample_lod_raw(rdir, roughness.clamp(0.0, 1.0))
            .scale(self.intensity)
    }

    /// Samples smooth diffuse hemisphere irradiance from the lowest roughness mip.
    #[inline]
    pub fn sample_diffuse(&self, normal: Vec3) -> Vec3 {
        let ndir = self.inv_rot.transform_vec(normal).normalize();
        let last = self.mips.len().saturating_sub(1);
        sample_cube_bilinear(&self.mips[last], ndir).scale(self.intensity)
    }

    /// Samples background dome color along camera ray `dir` respecting `background_blurriness`.
    #[inline]
    pub fn sample_background(&self, dir: Vec3) -> Vec3 {
        let rdir = self.inv_rot.transform_vec(dir).normalize();
        let rad = if self.bg_blurriness > 1e-3 {
            self.sample_lod_raw(rdir, self.bg_blurriness)
        } else {
            sample_cube_bilinear(&self.mips[0], rdir)
        };
        rad.scale(self.bg_intensity)
    }

    #[inline]
    fn sample_lod_raw(&self, rdir: Vec3, roughness: f32) -> Vec3 {
        let max_mip = (self.mips.len().saturating_sub(1)) as f32;
        let lod = (roughness * max_mip).clamp(0.0, max_mip);
        let lo = lod.floor() as usize;
        let hi = (lo + 1).min(self.mips.len() - 1);
        let frac = lod - (lo as f32);
        let c0 = sample_cube_bilinear(&self.mips[lo], rdir);
        if hi == lo {
            c0
        } else {
            c0.lerp(sample_cube_bilinear(&self.mips[hi], rdir), frac)
        }
    }
}

/// Importance-samples the base cubemap with a GGX microfacet lobe matching `roughness`.
fn prefilter_ggx_cube(base: &CubeMip, next_size: usize, roughness: f32) -> Vec<Vec3> {
    let alpha = (roughness * roughness).clamp(0.015, 1.0);
    let a2 = alpha * alpha;
    let face_len = next_size * next_size;
    let mut out = vec![Vec3::ZERO; 6 * face_len];

    std::thread::scope(|scope| {
        for (face, face_slice) in out.chunks_exact_mut(face_len).enumerate() {
            scope.spawn(move || {
                for y in 0..next_size {
                    let v = ((y as f32 + 0.5) / (next_size as f32)) * 2.0 - 1.0;
                    let row = y * next_size;
                    for x in 0..next_size {
                        let u = ((x as f32 + 0.5) / (next_size as f32)) * 2.0 - 1.0;
                        let n = cube_face_uv_to_dir(face, u, v);
                        let (t_ax, b_ax) = build_onb(n);
                        let mut acc = Vec3::ZERO;
                        let mut w_sum = 0.0_f32;
                        for s in 0..PMREM_GGX_SAMPLES {
                            let u1 = (s as f32 + 0.5) / (PMREM_GGX_SAMPLES as f32);
                            let u2 = halton(s + 1, 2);
                            let h_loc = importance_sample_ggx_local(u1, u2, a2);
                            let h = t_ax
                                .scale(h_loc.x)
                                .add(b_ax.scale(h_loc.y))
                                .add(n.scale(h_loc.z))
                                .normalize();
                            let ndoth = n.dot(h).max(0.0);
                            let l = h.scale(2.0 * ndoth).sub(n).normalize();
                            let ndotl = n.dot(l);
                            if ndotl > 0.0 {
                                acc = acc.add(sample_cube_bilinear(base, l).scale(ndotl));
                                w_sum += ndotl;
                            }
                        }
                        face_slice[row + x] = if w_sum > 1e-5 {
                            acc.scale(1.0 / w_sum)
                        } else {
                            sample_cube_bilinear(base, n)
                        };
                    }
                }
            });
        }
    });
    out
}

fn eval_procedural_environment(
    desc: &EnvironmentDescriptor,
    dir: Vec3,
    sun_dir: Vec3,
    turbidity: f32,
    norm_panels: &[(Vec3, f32, f32, Vec3)],
) -> Vec3 {
    let zenith = Vec3::from_array(desc.zenith_rgb);
    let horizon = Vec3::from_array(desc.horizon_rgb);
    let ground = Vec3::from_array(desc.ground_rgb);

    let mut rad = if dir.y >= 0.0 {
        let h_pow = (1.0 - dir.y).powf(2.6);
        let base_sky = zenith.lerp(horizon, h_pow);
        if desc.is_physical_sky {
            let cos_theta = dir.dot(sun_dir).clamp(-1.0, 1.0);
            let g = (0.76 - (turbidity - 2.0) * 0.03).clamp(0.5, 0.88);
            let g2 = g * g;
            let mie_phase = (1.0 - g2)
                / (4.0 * PI * (1.0 + g2 - 2.0 * g * cos_theta).powf(1.5)).max(1e-3);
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

    for &(pdir, cos_outer, cos_inner, radiance) in norm_panels {
        let alignment = dir.dot(pdir);
        let mask = smoothstep(cos_outer, cos_inner, alignment);
        if mask > 1e-4 {
            rad = rad.add(radiance.scale(mask));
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
