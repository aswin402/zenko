//! Pure-Rust Zero-GPU 3D Modeling, Multi-Core Tiled PBR + SAH-BVH Hybrid Raytracing,
//! Organic SDF Sculpting, Hard-Surface CSG & Multi-Format Export/Import Engine for ZStudio.
//!
//! Modular architecture (zero external crates, zero regex, zero `.unwrap()`):
//! - `constants`: Centralized physical tables, studio softbox rigs & bounds
//! - `math`: Linear algebra, Frisvad ONB, Catmull-Rom 3D splines, Halton QMC sequences
//! - `environment`: Procedural `RoomEnvironment` softboxes, Nishita/Preetham sky & PMREM cubemap
//! - `sdf`: Inigo Quilez SDF organic sculpting & Surface Nets watertight polygonizer
//! - `geometry`: 16 procedural primitives incl. OpenType `Text3D`, `SdfTree`, `BooleanCsg`, `ImportMesh`
//! - `bvh`: Flat SAH-BVH ray acceleration for soft shadows, reflections, refraction, RTAO & `PathTrace`
//! - `raster`: 32x32 L1-cache-hot multi-core tiled PBR rasterizer with `MeshPhysicalMaterial`
//! - `postfx`: À-trous edge-preserving denoiser, DoF bokeh, atmospheric fog, bloom, ACES/AgX
//! - `io`: Pure-Rust `.glb` (glTF 2.0 + KHR physical extensions), `.obj`, and `.stl` export & import

pub(crate) mod bvh;
pub mod constants;
pub mod environment;
pub mod geometry;
pub(crate) mod io;
pub mod math;
pub(crate) mod postfx;
pub(crate) mod raster;
pub mod sdf;

pub use environment::{Environment3DSpec, EnvironmentPreset3D};
pub use io::{import_glb_bytes, import_obj_str, import_stl_bytes};
pub use math::{Mat4, Vec2, Vec3, eval_catmull_rom_3d};
pub use sdf::{BooleanOp3D, SdfNode3D};

use crate::constants::{MAX_CANVAS_DIM, MAX_CANVAS_PIXELS, MIN_CANVAS_DIM, Rgba8};
use crate::error::{ZStudioError, ZStudioResult};
use bvh::SceneBvh;
use constants::{
    DEFAULT_BLOOM_STRENGTH, DEFAULT_BLOOM_THRESHOLD, DEFAULT_EXPOSURE, DEFAULT_FOV_DEG,
    DEFAULT_IOR, DEFAULT_IRIDESCENCE_IOR, DEFAULT_IRIDESCENCE_THICKNESS_NM,
    DEFAULT_PATH_TRACE_SPP, DEFAULT_RIM_STRENGTH, DEFAULT_ROUGHNESS, DEFAULT_SHADOW_MAP_SIZE,
    DEFAULT_SSAA, DEFAULT_SSAO_STRENGTH, DEFAULT_TEX_SCALE, DEFAULT_VIGNETTE, MAX_3D_DEPTH,
    MAX_3D_PATTERN_COPIES, MAX_3D_TRIANGLES,
};
use environment::PmremCubemap;
use geometry::{Vertex3D, build_plane_mesh, build_primitive_mesh};
use io::{
    decode_base64_bytes, import_glb_scene_parts, write_scene_to_glb, write_scene_to_obj,
    write_scene_to_stl,
};
use math::{resolve_linear_rgb, rotate_around_axis};
use raster::{ShadowMap, render_single_view};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use vello_cpu::Pixmap;
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// Declarative 3D Scene IR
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
    PathTrace,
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

/// Catmull-Rom 3D camera trajectory spline for smooth cinematic flythroughs & hero reveals.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CameraSpline3D {
    pub positions: Vec<[f32; 3]>,
    #[serde(default)]
    pub targets: Vec<[f32; 3]>,
    #[serde(default = "default_spline_dur")]
    pub duration_sec: f32,
    #[serde(default)]
    pub closed: bool,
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
    #[serde(default)]
    pub orbit_yaw_deg: f32,
    #[serde(default)]
    pub orbit_pitch_deg: f32,
    #[serde(default = "default_one")]
    pub dolly: f32,
    #[serde(default)]
    pub turntable_deg_per_sec: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spline: Option<CameraSpline3D>,
}

impl Default for Camera3DSpec {
    fn default() -> Self {
        Self {
            projection: Projection3D::Perspective,
            fov_deg: DEFAULT_FOV_DEG,
            position: None,
            target: None,
            up: default_up_arr(),
            orbit_yaw_deg: 0.0,
            orbit_pitch_deg: 0.0,
            dolly: 1.0,
            turntable_deg_per_sec: 0.0,
            spline: None,
        }
    }
}

/// Three.js `MeshPhysicalMaterial` / glTF 2.0 physical PBR material descriptor.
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
    // ── Physical Material Extensions (Transmission, Sheen, Iridescence, Subsurface, Bump, Triplanar) ──
    #[serde(default = "default_ior")]
    pub ior: f32,
    #[serde(default)]
    pub transmission: f32,
    #[serde(default = "default_half")]
    pub thickness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attenuation_color: Option<String>,
    #[serde(default = "default_one")]
    pub attenuation_distance: f32,
    #[serde(default)]
    pub sheen: f32,
    #[serde(default = "default_sheen_rough")]
    pub sheen_roughness: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen_color: Option<String>,
    #[serde(default)]
    pub iridescence: f32,
    #[serde(default = "default_irid_ior")]
    pub iridescence_ior: f32,
    #[serde(default = "default_irid_thick")]
    pub iridescence_thickness_nm: f32,
    #[serde(default)]
    pub subsurface: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subsurface_color: Option<String>,
    #[serde(default)]
    pub bump_strength: f32,
    #[serde(default)]
    pub triplanar: bool,
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            color: default_mat_color(),
            secondary_color: None,
            metallic: 0.15,
            roughness: DEFAULT_ROUGHNESS,
            emissive: None,
            emissive_strength: 0.0,
            opacity: 1.0,
            clearcoat: 0.0,
            rim_strength: DEFAULT_RIM_STRENGTH,
            flat_shading: false,
            double_sided: false,
            texture: ProceduralTexture3D::None,
            texture_scale: DEFAULT_TEX_SCALE,
            ior: DEFAULT_IOR,
            transmission: 0.0,
            thickness: 0.5,
            attenuation_color: None,
            attenuation_distance: 1.0,
            sheen: 0.0,
            sheen_roughness: default_sheen_rough(),
            sheen_color: None,
            iridescence: 0.0,
            iridescence_ior: DEFAULT_IRIDESCENCE_IOR,
            iridescence_thickness_nm: DEFAULT_IRIDESCENCE_THICKNESS_NM,
            subsurface: 0.0,
            subsurface_color: None,
            bump_strength: 0.0,
            triplanar: false,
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

/// Atmospheric distance + altitude fog descriptor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fog3DSpec {
    #[serde(default = "default_fog_density")]
    pub density: f32,
    #[serde(default)]
    pub start: f32,
    #[serde(default)]
    pub height_falloff: f32,
    #[serde(default)]
    pub base_height: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Physical Depth-of-Field Bokeh descriptor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dof3DSpec {
    /// Focus distance in world units (auto-focuses on camera target when omitted!).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_distance: Option<f32>,
    #[serde(default = "default_dof_aperture")]
    pub aperture: f32,
    #[serde(default = "default_dof_max_blur")]
    pub max_blur_px: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostFx3D {
    #[serde(default = "default_ssaa")]
    pub ssaa: u8,
    #[serde(default = "default_true")]
    pub shadows: bool,
    #[serde(default = "default_shadow_map_size")]
    pub shadow_map_size: u16,
    /// Enable BVH raytraced soft area shadows across Directional, Point, and Spot lights!
    #[serde(default)]
    pub raytraced_shadows: bool,
    #[serde(default = "default_shadow_samples")]
    pub shadow_samples: u8,
    /// Enable BVH raytraced mirror/glossy reflections & physical Snell glass refraction!
    #[serde(default)]
    pub raytraced_reflections: bool,
    /// Enable BVH cosine-weighted Raytraced Ambient Occlusion (replaces SSAO-lite).
    #[serde(default)]
    pub raytraced_ao: bool,
    #[serde(default = "default_rtao_samples")]
    pub rtao_samples: u8,
    /// Samples per pixel when `shading == ShadingMode3D::PathTrace` (`1..=32`, default `8`).
    #[serde(default = "default_pt_spp")]
    pub path_trace_spp: u16,
    /// Run edge-preserving À-trous wavelet denoiser (auto-enabled on `PathTrace`).
    #[serde(default)]
    pub denoise: bool,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dof: Option<Dof3DSpec>,
}

impl Default for PostFx3D {
    fn default() -> Self {
        Self {
            ssaa: DEFAULT_SSAA,
            shadows: true,
            shadow_map_size: DEFAULT_SHADOW_MAP_SIZE,
            raytraced_shadows: false,
            shadow_samples: default_shadow_samples(),
            raytraced_reflections: false,
            raytraced_ao: false,
            rtao_samples: default_rtao_samples(),
            path_trace_spp: DEFAULT_PATH_TRACE_SPP,
            denoise: false,
            ssao: true,
            ssao_strength: DEFAULT_SSAO_STRENGTH,
            bloom_strength: DEFAULT_BLOOM_STRENGTH,
            bloom_threshold: DEFAULT_BLOOM_THRESHOLD,
            outline_width: 0.0,
            outline_color: None,
            tone_mapping: ToneMapping3D::AcesFilmic,
            exposure: DEFAULT_EXPOSURE,
            vignette: DEFAULT_VIGNETTE,
            dof: None,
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
    /// Beveled 3D extruded typography directly from Zenko's bundled OpenType fonts!
    #[serde(alias = "text_3d")]
    Text3D {
        text: String,
        #[serde(default = "default_text3d_depth")]
        depth: f32,
        #[serde(default = "default_text3d_bevel")]
        bevel: f32,
        #[serde(default = "default_true")]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        mono: bool,
        #[serde(default)]
        letter_spacing: f32,
    },
    /// Inigo Quilez organic SDF sculpting & smooth-union CSG polygonized via Surface Nets!
    SdfTree {
        node: Box<SdfNode3D>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolution: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bounds_min: Option<[f32; 3]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bounds_max: Option<[f32; 3]>,
    },
    /// Hard-surface CSG Boolean (`union`, `subtract`, `intersect`) on any two `Primitive3D` shapes!
    BooleanCsg {
        #[serde(default)]
        op: BooleanOp3D,
        a: Box<Primitive3D>,
        b: Box<Primitive3D>,
        #[serde(default)]
        a_offset: [f32; 3],
        #[serde(default)]
        b_offset: [f32; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resolution: Option<u16>,
    },
    /// Imported `.glb`, `.obj`, or `.stl` 3D mesh (base64 binary or inline ASCII text).
    ImportMesh {
        #[serde(default)]
        format: Export3DFormat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        data_base64: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_data: Option<String>,
    },
    /// Arbitrary sculpted/indexed triangle mesh (`positions`, `indices`, optional `normals`/`uvs`).
    #[serde(alias = "mesh", alias = "triangles")]
    CustomMesh {
        positions: Vec<[f32; 3]>,
        #[serde(default)]
        indices: Vec<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        normals: Option<Vec<[f32; 3]>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uvs: Option<Vec<[f32; 2]>>,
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
    #[serde(default)]
    pub spin_deg_per_sec: [f32; 3],
    #[serde(default)]
    pub bob_amp: f32,
    #[serde(default = "default_one")]
    pub bob_freq: f32,
    #[serde(default)]
    pub bob_phase: f32,
    /// Optional spring-bone secondary rotational sway amplitude in degrees (ears, tails, foliage).
    #[serde(default)]
    pub sway_deg: [f32; 3],
    #[serde(default = "default_one")]
    pub sway_freq: f32,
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
            sway_deg: [0.0, 0.0, 0.0],
            sway_freq: 1.0,
            pattern_linear: None,
            pattern_radial: None,
            visible: true,
            children: Vec::new(),
        }
    }
}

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
    pub environment: Environment3DSpec,
    #[serde(default)]
    pub lights: Vec<Light3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog: Option<Fog3DSpec>,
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
// FABRIK 3D Inverse Kinematics Solver (Character Limbs, Robot Arms, Tails)
// ============================================================================

/// Solves a 3D joint chain via Forward And Backward Reaching Inverse Kinematics (FABRIK).
pub fn solve_fabrik_chain_3d(
    joints: &mut [Vec3],
    target: Vec3,
    tolerance: f32,
    max_iters: usize,
) {
    let n = joints.len();
    if n < 2 {
        return;
    }
    let lengths: Vec<f32> = (0..n - 1)
        .map(|i| joints[i + 1].sub(joints[i]).length().max(1e-4))
        .collect();
    let total_len: f32 = lengths.iter().sum();
    let root = joints[0];
    let to_target = target.sub(root);
    let dist = to_target.length();

    // Unreachable target: stretch straight toward target
    if dist >= total_len {
        let dir = to_target.normalize();
        let mut cursor = root;
        for i in 0..n - 1 {
            cursor = cursor.add(dir.scale(lengths[i]));
            joints[i + 1] = cursor;
        }
        return;
    }

    let tol_sq = tolerance.max(1e-5).powi(2);
    for _ in 0..max_iters.clamp(1, 32) {
        if joints[n - 1].sub(target).len_sq() <= tol_sq {
            break;
        }
        // Backward pass: anchor end-effector to target
        joints[n - 1] = target;
        for i in (0..n - 1).rev() {
            let dir = joints[i].sub(joints[i + 1]).normalize();
            joints[i] = joints[i + 1].add(dir.scale(lengths[i]));
        }
        // Forward pass: re-anchor root
        joints[0] = root;
        for i in 0..n - 1 {
            let dir = joints[i + 1].sub(joints[i]).normalize();
            joints[i + 1] = joints[i].add(dir.scale(lengths[i]));
        }
    }
}

// ============================================================================
// Internal Resolved Scene, Camera & Lighting
// ============================================================================

#[derive(Debug, Clone)]
pub(crate) struct ResolvedMaterial3D {
    pub base_color: Vec3,
    pub secondary_color: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: Vec3,
    pub opacity: f32,
    pub clearcoat: f32,
    pub rim_strength: f32,
    pub flat_shading: bool,
    pub double_sided: bool,
    pub texture: ProceduralTexture3D,
    pub texture_scale: f32,
    pub ior: f32,
    pub transmission: f32,
    pub thickness: f32,
    pub attenuation_color: Vec3,
    pub attenuation_distance: f32,
    pub sheen: f32,
    pub sheen_roughness: f32,
    pub sheen_color: Vec3,
    pub iridescence: f32,
    pub iridescence_ior: f32,
    pub iridescence_thickness_nm: f32,
    pub subsurface: f32,
    pub subsurface_color: Vec3,
    pub bump_strength: f32,
    pub triplanar: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct WorldMesh {
    pub name: String,
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<[u32; 3]>,
    pub material: ResolvedMaterial3D,
}

pub(crate) struct FlattenedScene3D {
    pub meshes: Vec<WorldMesh>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub total_vertices: usize,
    pub total_triangles: usize,
}

impl FlattenedScene3D {
    pub fn stats(&self) -> Scene3DStats {
        Scene3DStats {
            mesh_count: self.meshes.len(),
            vertex_count: self.total_vertices,
            triangle_count: self.total_triangles,
            bounds_min: self.bounds_min.to_array(),
            bounds_max: self.bounds_max.to_array(),
        }
    }
}

pub(crate) struct ResolvedCamera {
    pub eye: Vec3,
    pub view_proj: Mat4,
    pub right: Vec3,
    pub up_cam: Vec3,
    pub forward: Vec3,
    pub tan_half_fov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub target_distance: f32,
}

impl ResolvedCamera {
    /// Generates normalized world ray direction through normalized screen coordinates `(fx, fy) in [0, 1]`.
    #[inline]
    pub fn pixel_ray_dir(&self, fx: f32, fy: f32) -> Vec3 {
        let ndc_x = fx * 2.0 - 1.0;
        let ndc_y = 1.0 - fy * 2.0;
        self.forward
            .add(self.right.scale(ndc_x * self.aspect * self.tan_half_fov))
            .add(self.up_cam.scale(ndc_y * self.tan_half_fov))
            .normalize()
    }
}

pub(crate) enum ResolvedLight {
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
    let atten_c = mat
        .attenuation_color
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::ONE))
        .unwrap_or(Vec3::ONE);
    let sheen_c = mat
        .sheen_color
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::ONE))
        .unwrap_or(Vec3::ONE);
    let sss_c = mat
        .subsurface_color
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, base))
        .unwrap_or_else(|| base.lerp(Vec3::new(0.95, 0.35, 0.22), 0.35));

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
        double_sided: mat.double_sided || mat.transmission > 0.01,
        texture: mat.texture,
        texture_scale: mat.texture_scale.clamp(0.1, 64.0),
        ior: mat.ior.clamp(1.0, 2.6),
        transmission: mat.transmission.clamp(0.0, 1.0),
        thickness: mat.thickness.clamp(0.02, 20.0),
        attenuation_color: atten_c,
        attenuation_distance: mat.attenuation_distance.max(0.05),
        sheen: mat.sheen.clamp(0.0, 1.0),
        sheen_roughness: mat.sheen_roughness.clamp(0.08, 1.0),
        sheen_color: sheen_c,
        iridescence: mat.iridescence.clamp(0.0, 1.0),
        iridescence_ior: mat.iridescence_ior.clamp(1.0, 2.5),
        iridescence_thickness_nm: mat.iridescence_thickness_nm.clamp(80.0, 1200.0),
        subsurface: mat.subsurface.clamp(0.0, 1.0),
        subsurface_color: sss_c,
        bump_strength: mat.bump_strength.clamp(0.0, 2.0),
        triplanar: mat.triplanar,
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
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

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
        let mut floor_mat = resolve_material(&Material3D::default(), theme);
        floor_mat.base_color = bg_c;
        floor_mat.secondary_color = grid_c;
        floor_mat.metallic = 0.05;
        floor_mat.roughness = 0.85;
        floor_mat.rim_strength = 0.0;
        floor_mat.flat_shading = true;
        floor_mat.double_sided = true;
        floor_mat.texture = ProceduralTexture3D::Grid;
        floor_mat.texture_scale = 12.0;
        meshes.push(WorldMesh {
            name: "studio_ground".into(),
            vertices: floor_raw.vertices,
            indices: floor_raw.indices,
            material: floor_mat,
        });
    }

    if !bmin.x.is_finite() {
        bmin = Vec3::splat(-1.0);
        bmax = Vec3::splat(1.0);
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
    let sway_phase = (TAU * obj.sway_freq * t + obj.bob_phase).sin();
    let pos = Vec3::new(obj.position[0], obj.position[1] + bob_y, obj.position[2]);
    let rot = Vec3::new(
        obj.rotation_deg[0] + obj.spin_deg_per_sec[0] * t + obj.sway_deg[0] * sway_phase,
        obj.rotation_deg[1] + obj.spin_deg_per_sec[1] * t + obj.sway_deg[1] * sway_phase,
        obj.rotation_deg[2] + obj.spin_deg_per_sec[2] * t + obj.sway_deg[2] * sway_phase,
    );
    let base_local = Mat4::from_trs(pos, rot, Vec3::from_array(obj.scale));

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
            instances.push(
                parent_xform
                    .mul(Mat4::from_translation(offset_v))
                    .mul(rot_m)
                    .mul(base_local),
            );
        }
    } else {
        instances.push(parent_xform.mul(base_local));
    }

    let mat = resolve_material(&obj.material, theme);
    let node_name = obj.id.as_deref().unwrap_or(fallback_name);

    // Preserve multi-part & multi-material glTF 2.0 `.glb` imports losslessly!
    let imported_glb_parts = match &obj.geometry {
        Some(Primitive3D::ImportMesh {
            format: Export3DFormat::Glb,
            data_base64: Some(b64),
            ..
        }) => {
            let raw = decode_base64_bytes(b64);
            import_glb_scene_parts(&raw).ok().filter(|p| !p.is_empty())
        }
        _ => None,
    };
    let base_mesh = if imported_glb_parts.is_some() {
        None
    } else {
        obj.geometry.as_ref().map(build_primitive_mesh)
    };

    for (inst_idx, world_m) in instances.into_iter().enumerate() {
        if let Some(ref parts) = imported_glb_parts {
            for (p_idx, part) in parts.iter().enumerate() {
                if *total_tris + part.mesh.indices.len() > MAX_3D_TRIANGLES {
                    return Err(ZStudioError::SceneLimit {
                        message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                    });
                }
                let mut world_verts = Vec::with_capacity(part.mesh.vertices.len());
                for v in &part.mesh.vertices {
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
                *total_tris += part.mesh.indices.len();
                let part_name = if inst_idx == 0 {
                    part.name.clone()
                } else {
                    format!("{}_{}_{}", part.name, inst_idx, p_idx)
                };
                out_meshes.push(WorldMesh {
                    name: part_name,
                    vertices: world_verts,
                    indices: part.mesh.indices.clone(),
                    material: part.material.clone().unwrap_or_else(|| mat.clone()),
                });
            }
        } else if let Some(ref raw) = base_mesh {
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

pub(crate) fn resolve_camera(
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

    let (mut target, mut eye) = if let Some(ref sp) = spec.spline
        && !sp.positions.is_empty()
    {
        let u = (time_sec as f32) / sp.duration_sec.max(0.1);
        let pos = eval_catmull_rom_3d(&sp.positions, u, sp.closed);
        let tgt = if !sp.targets.is_empty() {
            eval_catmull_rom_3d(&sp.targets, u, sp.closed)
        } else {
            spec.target.map(Vec3::from_array).unwrap_or(center)
        };
        (tgt, pos)
    } else {
        let tgt = spec.target.map(Vec3::from_array).unwrap_or(center);
        let fov_rad = spec.fov_deg.clamp(12.0, 110.0).to_radians();
        let fit_dist = (radius / (fov_rad * 0.5).sin()) * 1.18 * spec.dolly.clamp(0.2, 8.0);
        let base_dir = match preset {
            ViewPreset3D::Iso | ViewPreset3D::Custom | ViewPreset3D::Quad => {
                Vec3::new(0.68, 0.52, 0.72).normalize()
            }
            ViewPreset3D::Front => Vec3::new(0.0, 0.08, 1.0).normalize(),
            ViewPreset3D::Back => Vec3::new(0.0, 0.08, -1.0).normalize(),
            ViewPreset3D::Left => Vec3::new(-1.0, 0.08, 0.0).normalize(),
            ViewPreset3D::Right => Vec3::new(1.0, 0.08, 0.0).normalize(),
            ViewPreset3D::Top => Vec3::new(0.0, 1.0, 0.04).normalize(),
        };
        let raw_offset = if (matches!(preset, ViewPreset3D::Custom | ViewPreset3D::Iso))
            && let Some(p) = spec.position
        {
            Vec3::from_array(p).sub(tgt).scale(spec.dolly.clamp(0.2, 8.0))
        } else {
            base_dir.scale(fit_dist)
        };
        (tgt, tgt.add(raw_offset))
    };

    // Apply spherical orbit yaw + pitch + turntable spin around target
    let yaw_rad = (spec.orbit_yaw_deg + spec.turntable_deg_per_sec * (time_sec as f32)).to_radians();
    let pitch_rad = spec.orbit_pitch_deg.clamp(-80.0, 80.0).to_radians();
    if yaw_rad.abs() > 1e-4 || pitch_rad.abs() > 1e-4 {
        let mut offset = Mat4::from_rot_y(yaw_rad).transform_vec(eye.sub(target));
        if pitch_rad.abs() > 1e-4 {
            let right = Vec3::UP.cross(offset).normalize();
            if right.len_sq() > 1e-4 {
                offset = rotate_around_axis(offset, right, pitch_rad);
            }
        }
        eye = target.add(offset);
    }

    let fov_rad = spec.fov_deg.clamp(12.0, 110.0).to_radians();
    let target_distance = eye.sub(target).length().max(0.1);
    let up = Vec3::from_array(spec.up).normalize();
    let near = (radius * 0.02).clamp(0.02, 0.5);
    let far = (target_distance + radius * 4.5).max(50.0);
    let view = Mat4::look_at_rh(eye, target, up);
    let proj = match spec.projection {
        Projection3D::Perspective => Mat4::perspective_rh(fov_rad, aspect, near, far),
        Projection3D::Orthographic => {
            let ortho_h = radius * 1.38 * spec.dolly.clamp(0.2, 8.0);
            let ortho_w = ortho_h * aspect.max(0.1);
            Mat4::orthographic_rh(-ortho_w, ortho_w, -ortho_h, ortho_h, near, far)
        }
    };
    let forward = target.sub(eye).normalize();
    let up_safe = if forward.cross(up).len_sq() < 1e-6 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        up
    };
    let right = forward.cross(up_safe).normalize();
    let up_cam = right.cross(forward).normalize();
    let _ = &mut target;

    ResolvedCamera {
        eye,
        view_proj: proj.mul(view),
        right,
        up_cam,
        forward,
        tan_half_fov: (fov_rad * 0.5).tan(),
        aspect: aspect.max(0.05),
        near,
        far,
        target_distance,
    }
}

fn resolve_lights(lights: &[Light3D], env: &PmremCubemap, theme: &DocumentTheme) -> Vec<ResolvedLight> {
    if lights.is_empty() {
        return vec![
            ResolvedLight::Directional {
                dir_to_light: env.sun_dir,
                color: Vec3::new(2.6, 2.5, 2.35),
                cast_shadow: true,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.75, 0.35, 0.45).normalize(),
                color: Vec3::new(0.62, 0.76, 1.05),
                cast_shadow: false,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.15, 0.48, -0.88).normalize(),
                color: Vec3::new(1.05, 0.78, 0.66),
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
// Public Render & Export APIs
// ============================================================================

fn validate_3d_dims(width: u32, height: u32) -> ZStudioResult<(usize, usize)> {
    if !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&width)
        || !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&height)
    {
        return Err(ZStudioError::DimensionLimit {
            message: format!(
                "3D render {width}x{height} outside {MIN_CANVAS_DIM}..={MAX_CANVAS_DIM}"
            ),
        });
    }
    if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
        return Err(ZStudioError::DimensionLimit {
            message: format!("3D render {width}x{height} exceeds pixel budget"),
        });
    }
    Ok((width as usize, height as usize))
}

pub fn render_scene3d_to_rgba8(
    spec: &Scene3DSpec,
    width: u32,
    height: u32,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let (w, h) = validate_3d_dims(width, height)?;
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let env = PmremCubemap::build(&spec.environment);
    let lights = resolve_lights(&spec.lights, &env, theme);

    let needs_bvh = matches!(spec.shading, ShadingMode3D::PathTrace)
        || spec.post.raytraced_shadows
        || spec.post.raytraced_reflections
        || spec.post.raytraced_ao;
    let bvh = needs_bvh.then(|| SceneBvh::build(&flattened.meshes));

    let shadow_map = if spec.post.shadows && !spec.post.raytraced_shadows {
        lights.iter().find_map(|l| match l {
            ResolvedLight::Directional {
                dir_to_light,
                cast_shadow: true,
                ..
            } => Some(ShadowMap::build(
                &flattened,
                *dir_to_light,
                spec.post.shadow_map_size,
            )),
            _ => None,
        })
    } else {
        None
    };

    let rgba = if matches!(spec.view, ViewPreset3D::Quad) && w >= 64 && h >= 64 {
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
                &env,
                shadow_map.as_ref(),
                bvh.as_ref(),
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
            &env,
            shadow_map.as_ref(),
            bvh.as_ref(),
            w,
            h,
            time_sec,
            theme,
        )
    };

    Ok((rgba, flattened.stats()))
}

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

pub fn export_scene3d_to_glb(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    write_scene_to_glb(&flattened)
}

pub fn export_scene3d_to_obj(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(String, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    Ok(write_scene_to_obj(&flattened))
}

pub fn export_scene3d_to_stl(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    Ok(write_scene_to_stl(&flattened))
}

// ============================================================================
// Serde Default Helpers (all referencing centralized `constants.rs`)
// ============================================================================

fn default_fov_deg() -> f32 {
    DEFAULT_FOV_DEG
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
    DEFAULT_ROUGHNESS
}
fn default_rim() -> f32 {
    DEFAULT_RIM_STRENGTH
}
fn default_tex_scale() -> f32 {
    DEFAULT_TEX_SCALE
}
fn default_ior() -> f32 {
    DEFAULT_IOR
}
fn default_sheen_rough() -> f32 {
    0.45
}
fn default_irid_ior() -> f32 {
    DEFAULT_IRIDESCENCE_IOR
}
fn default_irid_thick() -> f32 {
    DEFAULT_IRIDESCENCE_THICKNESS_NM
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
    DEFAULT_SSAA
}
fn default_shadow_map_size() -> u16 {
    DEFAULT_SHADOW_MAP_SIZE
}
fn default_shadow_samples() -> u8 {
    4
}
fn default_rtao_samples() -> u8 {
    6
}
fn default_pt_spp() -> u16 {
    DEFAULT_PATH_TRACE_SPP
}
fn default_ssao_strength() -> f32 {
    DEFAULT_SSAO_STRENGTH
}
fn default_bloom_strength() -> f32 {
    DEFAULT_BLOOM_STRENGTH
}
fn default_bloom_threshold() -> f32 {
    DEFAULT_BLOOM_THRESHOLD
}
fn default_exposure() -> f32 {
    DEFAULT_EXPOSURE
}
fn default_vignette() -> f32 {
    DEFAULT_VIGNETTE
}
fn default_fog_density() -> f32 {
    0.045
}
fn default_dof_aperture() -> f32 {
    0.35
}
fn default_dof_max_blur() -> f32 {
    8.0
}
fn default_spline_dur() -> f32 {
    4.0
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
fn default_text3d_depth() -> f32 {
    0.28
}
fn default_text3d_bevel() -> f32 {
    0.03
}
fn default_scale_arr() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
