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
pub mod cad_export;
pub mod cad_ops;
pub mod constants;
pub mod csg_exact;
pub mod dsl;
pub mod environment;
pub mod geometry;
pub mod invariants;
pub(crate) mod io;
pub mod material_graph;
pub mod math;
pub mod mesh_baker;
pub mod organic;
pub mod pbr_extra;
pub(crate) mod postfx;
pub(crate) mod raster;
pub mod rigging;
pub mod scene_extras;
pub mod sdf;
pub mod session;
pub mod texture_stack;
pub mod uv_unwrap;

pub use cad_export::{
    DfmCheckItem, DfmPrintReport, audit_3d_print_dfm, write_blueprint_svg, write_scene_to_3mf,
    write_scene_to_step,
};
pub use cad_ops::{
    AnalyticSurface, BevelProfile3D, DVec3, DeformKind3D, FaceTag, MeshOp3D, PolyFace, PolyMesh,
    SemanticSelector3D, apply_mesh_ops, apply_mesh_ops_poly, build_iso_thread_mesh,
    build_loft_mesh, build_nurbs_tube_mesh, build_sweep_mesh, select_edges, select_faces,
};
pub use constants::MAX_3D_FUSED_OUTPUTS;
pub use csg_exact::{
    boolean_batch_subtract_exact, boolean_batch_subtract_exact_poly, boolean_csg_exact,
    boolean_csg_exact_poly, simplify_coplanar_poly,
};
pub use dsl::{CompiledDsl3D, compile_zstudio_dsl};
pub use environment::{DfgLut, Environment3DSpec, EnvironmentPreset3D, EquirectHdr};
pub use geometry::{SHOWCASE_PRIMITIVES, resolve_showcase_primitive};
pub use invariants::{
    AssemblyContactKind, AssemblyLintReport, MeshInvariants, PairClearanceReport,
    PartFeatureReport, SectionSliceReport, SymmetryReport, WallThicknessStats,
    analyze_part_features, compute_part_clearance, lint_assembly, section_slice_mesh,
};
pub use io::{
    import_glb_animations, import_glb_bytes, import_glb_skeletons, import_obj_str,
    import_stl_bytes, write_scene_to_obj_with_mtl,
};
pub use material_graph::{
    BakedMaterialSet, ChannelSource, ColorRampStop, DEFAULT_MATERIAL_CACHE_BYTES,
    DEFAULT_MATERIAL_MAP_DIM, DistanceMetric, ExportPackPreset, ExportedMapFile, FbmStyle,
    FloodFillMode, FxScatterBlend, FxStampShape, MATERIAL_PRESET_NAMES, MAX_MATERIAL_GRAPH_NODES,
    MAX_MATERIAL_MAP_DIM, MIN_MATERIAL_MAP_DIM, MatNodeOp, MatNodeSpec, MaterialCookCache,
    MaterialGraphSpec, NormalCombineMode, PbrChannelUsage, PlaneF32, SlopeBlurMode,
    TilePatternKind, VoronoiMode, bake_procedural_material_to_textures, combine_tangent_normals,
    compile_material_preset, cook_material_graph, delight_albedo_linear, export_materialx_mtlx,
    extract_pbr_from_photo, make_tileable_linear, pack_material_export_files,
};
pub use math::{Mat4, Vec2, Vec3, eval_catmull_rom_3d};
pub use mesh_baker::{
    BakedMeshMaps, DEFAULT_BAKE_AO_SAMPLES, DEFAULT_BAKE_DIM, DEFAULT_BAKE_PADDING_PX,
    DEFAULT_BAKE_THICKNESS_SAMPLES, DEFAULT_SPOT_WELD_EPS, DilationMap, MAX_BAKE_DIM,
    MIN_BAKE_DIM, MeshBakeConfig, MeshBakeMapKind, UvGBuffer, UvSeamPair, WeldedVertexGroups,
    bake_mesh_maps, build_across_seam_pairs, compute_welded_cage_normals,
    compute_welded_vertex_curvature, detect_uv_seams, displace_mesh_by_height_map,
    displace_mesh_by_plane, pull_push_pad_plane,
};
pub use organic::{
    MathExpr, UvPaintLayer, UvPaintSpec, bake_uv_paint_textures, build_parametric_grid_mesh,
    build_parametric_surface_mesh,
};
pub use pbr_extra::{Texture2D, TextureWrapMode};
pub use rigging::{
    AnimationClip3D, AnimationTargetProperty3D, AnimationTrack3D, Bone3D, IkChain3D,
    KeyframeInterpolation3D, MixerAction3D, MixerFrameState, MorphTarget3D, Skeleton3D,
    SkinVertexInfluence, TrackKeyframe3D, apply_linear_blend_skinning, apply_morph_targets,
    compute_automatic_bone_weights, evaluate_animation_mixer, evaluate_skeleton_local_poses,
    evaluate_skeleton_skin_matrices, evaluate_skeleton_world_matrices, quat_from_unit_vectors,
    quat_mul, quat_normalize, quat_slerp,
};
pub use scene_extras::{
    ClippingPlane3D, Decal3D, InstanceTransform3D, LodLevel3D, PointShape3D, ScatterConfig3D,
    apply_lod_if_needed, build_fat_line2_mesh, build_heightfield_mesh, build_points_cloud_mesh,
    build_projected_decal_mesh, build_torus_knot_mesh, generate_scatter_instances,
    point_clipped_by_planes,
};
pub use sdf::{BooleanOp3D, SdfNode3D};
pub use session::{Scene3DObserveDelta, Scene3DSessionStore, Scene3DTxOp, TransactionalScene3D};
pub use texture_stack::{
    AnchorSourceChannel, DecalStampShape, HeightBlendMode, HeightMaskSpec,
    MAX_PAINT_STROKES_PER_LAYER, MAX_SMART_MASK_OPS, MAX_TEXTURE_STACK_DEPTH,
    MAX_TEXTURE_STACK_LAYERS, MaskCombineMode, PaintStroke3D, ProjectionMode3D, SmartMaskOp,
    StackProceduralKind, SymmetryMode3D, TextureLayer3D, TextureLayerKind, TextureStackSpec,
    compose_texture_stack,
};
pub use uv_unwrap::{compute_mikktspace_tangents, unwrap_lscm_in_place, unwrap_lscm_with_angle};

use crate::constants::{MAX_CANVAS_DIM, MAX_CANVAS_PIXELS, MIN_CANVAS_DIM, Rgba8};
use crate::error::{ZStudioError, ZStudioResult};
use bvh::SceneBvh;
use constants::{
    DEFAULT_BLOOM_STRENGTH, DEFAULT_BLOOM_THRESHOLD, DEFAULT_CLEARCOAT_ROUGHNESS,
    DEFAULT_EXPOSURE, DEFAULT_FOV_DEG, DEFAULT_IOR, DEFAULT_IRIDESCENCE_IOR,
    DEFAULT_IRIDESCENCE_THICKNESS_NM, DEFAULT_PARAMETRIC_U_STEPS, DEFAULT_PARAMETRIC_V_STEPS,
    DEFAULT_PATH_TRACE_SPP, DEFAULT_RIM_STRENGTH, DEFAULT_ROUGHNESS, DEFAULT_SHADOW_MAP_SIZE,
    DEFAULT_SPECULAR_INTENSITY, DEFAULT_SSAA, DEFAULT_SSAO_STRENGTH, DEFAULT_TEX_SCALE,
    DEFAULT_VIGNETTE, MAX_3D_DEPTH, MAX_3D_PART_GROUPS, MAX_3D_PATTERN_COPIES, MAX_3D_TRIANGLES,
    MAX_STATS_PART_SUMMARIES,
};
use environment::PmremCubemap;
use geometry::{Vertex3D, build_plane_mesh, build_primitive_mesh};
use io::{
    GlbExportClip, GlbExportRigGroup, GlbMeshExtras, GlbNodeRestTrs, GlbNodeTrack, GlbTrackTarget,
    decode_base64_bytes, import_glb_scene_parts, write_full_scene_to_glb, write_scene_to_obj,
    write_scene_to_stl,
};
use rigging::{TargetTransformOverride, eval_keyframe_quat_slerp, eval_keyframe_vec3_sl};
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
    #[serde(alias = "neutral")]
    PbrNeutral,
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
    #[serde(alias = "fbm")]
    FbmNoise,
    Voronoi,
    Brick,
    Fabric,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Export3DFormat {
    #[default]
    Glb,
    Obj,
    Stl,
    #[serde(rename = "3mf", alias = "three_mf")]
    ThreeMf,
    #[serde(alias = "stp")]
    Step,
    #[serde(rename = "blueprint_svg", alias = "blueprint")]
    BlueprintSvg,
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

/// glTF 2.0 `KHR_texture_transform` 2D UV coordinate transform (scale -> rotate -> offset).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UvTransform2D {
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_uv_scale")]
    pub scale: [f32; 2],
    #[serde(default)]
    pub rotation_deg: f32,
}

fn default_uv_scale() -> [f32; 2] {
    [1.0, 1.0]
}

fn default_height_scale() -> f32 {
    0.04
}

impl Default for UvTransform2D {
    fn default() -> Self {
        Self {
            offset: [0.0, 0.0],
            scale: [1.0, 1.0],
            rotation_deg: 0.0,
        }
    }
}

impl UvTransform2D {
    #[inline]
    pub fn is_identity(&self) -> bool {
        self.offset[0].abs() < 1e-5
            && self.offset[1].abs() < 1e-5
            && (self.scale[0] - 1.0).abs() < 1e-5
            && (self.scale[1] - 1.0).abs() < 1e-5
            && self.rotation_deg.abs() < 1e-4
    }

    /// Applies glTF 2.0 `KHR_texture_transform`: Scale -> Rotate -> Translate.
    #[inline]
    pub fn apply(&self, uv: Vec2) -> Vec2 {
        if self.is_identity() {
            return uv;
        }
        let sx = uv.x * self.scale[0];
        let sy = uv.y * self.scale[1];
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        Vec2::new(
            sx * c + sy * s + self.offset[0],
            -sx * s + sy * c + self.offset[1],
        )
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
    #[serde(default = "default_clearcoat_rough")]
    pub clearcoat_roughness: f32,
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
    // ── Physical Material Extensions (Transmission, Volume, Dispersion, Anisotropy, Specular, Sheen, Iridescence, Subsurface, Bump, Triplanar, ShadowCatcher) ──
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
    /// Chromatic spectral glass/crystal dispersion (`KHR_materials_dispersion`, `0..=5`).
    #[serde(default)]
    pub dispersion: f32,
    /// Directional brushed-metal/hair anisotropy (`KHR_materials_anisotropy`, `-1..=1`).
    #[serde(default)]
    pub anisotropy: f32,
    #[serde(default)]
    pub anisotropy_rotation_deg: f32,
    /// Dielectric specular reflectance intensity & tint (`KHR_materials_specular`).
    #[serde(default = "default_spec_intensity")]
    pub specular_intensity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specular_color: Option<String>,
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
    /// Optional alpha cutout threshold (`glTF alphaMode: MASK`, `0.0..=1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_cutoff: Option<f32>,
    /// Three.js `ShadowMaterial`: invisible floor that renders only soft received shadows!
    #[serde(default)]
    pub shadow_catcher: bool,
    /// Three.js `MeshBasicMaterial` / `KHR_materials_unlit`: bypasses lighting.
    #[serde(default)]
    pub unlit: bool,
    // ── External 2D PBR Texture Maps, `KHR_texture_transform`, Procedural Material Presets & DAG ──
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_color_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_map_path: Option<String>,
    #[serde(default = "default_one")]
    pub normal_scale: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic_roughness_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metallic_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive_map_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_map_path: Option<String>,
    #[serde(default = "default_height_scale")]
    pub height_scale: f32,
    #[serde(default)]
    pub uv_transform: UvTransform2D,
    /// Optional built-in procedural PBR material preset slug (`MATERIAL_PRESET_NAMES`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_preset: Option<String>,
    /// Optional inline procedural PBR material node graph (`MaterialGraphSpec`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_graph: Option<Box<MaterialGraphSpec>>,
    /// Optional declarative UV-space character texture painter (`UvPaintSpec`: irises, tabby stripes,
    /// chevrons, blush ellipses, fur strands, capsule strokes) baked natively into linear `Texture2D`
    /// and auto-embedded as PNG inside `.glb` exports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint_uv: Option<Box<UvPaintSpec>>,
    #[serde(default)]
    pub material_seed: u32,
    #[serde(default)]
    pub material_size: u32,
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
            clearcoat_roughness: DEFAULT_CLEARCOAT_ROUGHNESS,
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
            dispersion: 0.0,
            anisotropy: 0.0,
            anisotropy_rotation_deg: 0.0,
            specular_intensity: DEFAULT_SPECULAR_INTENSITY,
            specular_color: None,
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
            alpha_cutoff: None,
            shadow_catcher: false,
            unlit: false,
            base_color_map_path: None,
            normal_map_path: None,
            normal_scale: 1.0,
            metallic_roughness_map_path: None,
            roughness_map_path: None,
            metallic_map_path: None,
            ao_map_path: None,
            emissive_map_path: None,
            height_map_path: None,
            height_scale: default_height_scale(),
            uv_transform: UvTransform2D::default(),
            material_preset: None,
            material_graph: None,
            paint_uv: None,
            material_seed: 42,
            material_size: 256,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_radius: Option<f32>,
    },
    Point {
        position: [f32; 3],
        #[serde(default = "default_white")]
        color: String,
        #[serde(default = "default_point_intensity")]
        intensity: f32,
        #[serde(default = "default_point_distance")]
        distance: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_radius: Option<f32>,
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
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shadow_radius: Option<f32>,
    },
    Hemisphere {
        #[serde(default = "default_sky_color")]
        sky_color: String,
        #[serde(default = "default_ground_color")]
        ground_color: String,
        #[serde(default = "default_hemi_intensity")]
        intensity: f32,
    },
    /// Three.js `RectAreaLight`: analytical LTC rectangular studio softbox strip!
    #[serde(alias = "rect", alias = "area")]
    RectArea {
        position: [f32; 3],
        #[serde(default)]
        target: [f32; 3],
        #[serde(default = "default_rect_light_size")]
        width: f32,
        #[serde(default = "default_rect_light_size")]
        height: f32,
        #[serde(default = "default_white")]
        color: String,
        #[serde(default = "default_dir_intensity")]
        intensity: f32,
    },
    /// Three.js `AmbientLight`: uniform omnidirectional fill.
    Ambient {
        #[serde(default = "default_white")]
        color: String,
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
    /// Contact-hardening PCSS (Percentage-Closer Soft Shadows) on directional shadow map.
    #[serde(default)]
    pub pcss_shadows: bool,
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
    /// Radial RGB lens chromatic aberration (`0.0..=4.0` px edge shift).
    #[serde(default)]
    pub chromatic_aberration: f32,
    /// Subtle luminance-weighted organic film grain (`0.0..=0.25`).
    #[serde(default)]
    pub film_grain: f32,
    /// Fast post-process FXAA anti-aliasing when `ssaa == 1`.
    #[serde(default)]
    pub fxaa: bool,
    /// Optional 3D film color-grade LUT preset from `photo_ops` (`obsidian_cinema`, `vermilion_warm`,
    /// `arctic_cool`, `matte_film`, `high_contrast_bw`, `golden_hour`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_grade: Option<String>,
}

impl Default for PostFx3D {
    fn default() -> Self {
        Self {
            ssaa: DEFAULT_SSAA,
            shadows: true,
            shadow_map_size: DEFAULT_SHADOW_MAP_SIZE,
            pcss_shadows: false,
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
            chromatic_aberration: 0.0,
            film_grain: 0.0,
            fxaa: false,
            color_grade: None,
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
        /// Optional inner 2D cutout holes bridged via Eberly hole-bridging triangulation.
        #[serde(default)]
        holes: Vec<Vec<[f32; 2]>>,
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
        a_rotation_deg: [f32; 3],
        #[serde(default = "default_scale_arr")]
        a_scale: [f32; 3],
        #[serde(default)]
        b_offset: [f32; 3],
        #[serde(default)]
        b_rotation_deg: [f32; 3],
        #[serde(default = "default_scale_arr")]
        b_scale: [f32; 3],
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
    /// Multi-profile 3D loft skinning with arc-length resampling and end-cap closure.
    Loft {
        profiles: Vec<Vec<[f32; 3]>>,
        #[serde(default)]
        closed: bool,
        #[serde(default = "default_true")]
        cap_ends: bool,
    },
    /// Sweeps a 2D closed profile along a 3D parallel-transport spine with optional taper/twist.
    Sweep {
        profile: Vec<[f32; 2]>,
        path: Vec<[f32; 3]>,
        #[serde(default = "default_one")]
        scale_end: f32,
        #[serde(default)]
        twist_deg: f32,
        #[serde(default)]
        closed: bool,
    },
    /// Clamped Cox-de Boor uniform B-Spline / NURBS swept circular tube.
    #[serde(alias = "nurbs")]
    NurbsTube {
        control_points: Vec<[f32; 3]>,
        #[serde(default = "default_nurbs_deg")]
        degree: u8,
        #[serde(default = "default_tube_r")]
        radius: f32,
        #[serde(default = "default_tube_seg")]
        samples: u16,
        #[serde(default = "default_tube_rad_seg")]
        radial_segments: u16,
    },
    /// Watertight ISO 60° trapezoidal helical screw thread solid.
    Thread {
        #[serde(default = "default_thread_minor")]
        radius_minor: f32,
        #[serde(default = "default_thread_major")]
        radius_major: f32,
        #[serde(default = "default_thread_pitch")]
        pitch: f32,
        #[serde(default = "default_thread_turns")]
        turns: f32,
        #[serde(default = "default_thread_segs")]
        segments_per_turn: u16,
    },
    /// Composable stack of `f64` CAD/sculpt operations (`bevel`, `shell`, `solidify`, `subsurf`,
    /// `extrude_faces`, `inset_faces`, `deform`, `decimate`, `simplify_coplanar`, `unwrap_uv`).
    MeshOps {
        base: Box<Primitive3D>,
        ops: Vec<MeshOp3D>,
    },
    /// Three.js `TorusKnotGeometry` Frenet-frame procedural `(p, q)` knot.
    TorusKnot {
        #[serde(default = "default_one")]
        radius: f32,
        #[serde(default = "default_torus_minor")]
        tube: f32,
        #[serde(default = "default_knot_p")]
        p: u16,
        #[serde(default = "default_knot_q")]
        q: u16,
        #[serde(default = "default_knot_tub_seg")]
        tubular_segments: u16,
        #[serde(default = "default_torus_rad_seg")]
        radial_segments: u16,
    },
    /// Three.js terrain heightfield mesh from explicit `heights` grid or multi-octave FBM noise.
    Heightfield {
        #[serde(default = "default_plane_size")]
        width: f32,
        #[serde(default = "default_plane_size")]
        depth: f32,
        #[serde(default = "default_hf_sub")]
        subdivisions_x: u16,
        #[serde(default = "default_hf_sub")]
        subdivisions_z: u16,
        #[serde(default = "default_one")]
        height_scale: f32,
        #[serde(default = "default_half")]
        noise_freq: f32,
        #[serde(default = "default_hf_oct")]
        octaves: u8,
        #[serde(default = "default_hf_seed")]
        seed: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        heights: Option<Vec<f32>>,
    },
    /// Three.js `Points` / 3D particle cloud geometry.
    Points {
        positions: Vec<[f32; 3]>,
        #[serde(default = "default_point_size")]
        size: f32,
        #[serde(default)]
        shape: PointShape3D,
    },
    /// Three.js `Line2` / fat 3D spline ribbon curve with optional Catmull-Rom smoothing.
    Line2 {
        points: Vec<[f32; 3]>,
        #[serde(default = "default_line2_width")]
        width: f32,
        #[serde(default)]
        closed: bool,
        #[serde(default = "default_true")]
        smooth_catmull_rom: bool,
        #[serde(default = "default_tube_seg")]
        subdivisions: u16,
    },
    /// MaterialCraft studio Material / Shader Ball (sphere seated on beveled chamfered pedestal)
    /// with non-overlapping bake-ready UVs.
    #[serde(alias = "shader_ball")]
    MaterialBall {
        #[serde(default = "default_one")]
        radius: f32,
        #[serde(default = "default_ball_seg")]
        segments: u16,
    },
    /// Watertight SDF-projected Rounded Cube with arc-length-proportional non-overlapping 3×2 UV atlas.
    #[serde(alias = "round_box")]
    RoundedCube {
        #[serde(default = "default_cube_size")]
        size: [f32; 3],
        #[serde(default = "default_round_r")]
        radius: f32,
        #[serde(default = "default_round_seg")]
        segments: u16,
    },
    /// Watertight sculpted dome-draped studio Cloth swatch with sinusoidal radial folds and clean UVs.
    #[serde(alias = "cloth")]
    ClothDrape {
        #[serde(default = "default_cloth_size")]
        width: f32,
        #[serde(default = "default_cloth_size")]
        depth: f32,
        #[serde(default = "default_cloth_sub")]
        subdivisions: u16,
        #[serde(default = "default_cloth_folds")]
        folds: u8,
    },
    /// Pure-Rust parametric `(u, v) -> (x, y, z)` organic surface sculpted via compiled math
    /// expressions (`u`, `v`, `pi`, `tau`, `sin`/`cos`/`exp`/`pow`/`smoothstep`/`mix`/`clamp`/`noise`/`fbm`).
    #[serde(alias = "surface_uv", alias = "parametric")]
    ParametricSurface {
        x_expr: String,
        y_expr: String,
        z_expr: String,
        #[serde(default = "default_param_uv_range")]
        u_range: [f32; 2],
        #[serde(default = "default_param_uv_range")]
        v_range: [f32; 2],
        #[serde(default = "default_param_u_steps")]
        u_steps: u16,
        #[serde(default = "default_param_v_steps")]
        v_steps: u16,
        #[serde(default)]
        closed_u: bool,
        #[serde(default)]
        closed_v: bool,
        #[serde(default)]
        cap_poles: bool,
    },
}

fn default_param_uv_range() -> [f32; 2] { [0.0, 1.0] }
fn default_param_u_steps() -> u16 { DEFAULT_PARAMETRIC_U_STEPS }
fn default_param_v_steps() -> u16 { DEFAULT_PARAMETRIC_V_STEPS }

fn default_knot_p() -> u16 { 2 }
fn default_knot_q() -> u16 { 3 }
fn default_knot_tub_seg() -> u16 { 96 }
fn default_hf_sub() -> u16 { 32 }
fn default_hf_oct() -> u8 { 4 }
fn default_hf_seed() -> u32 { 7 }
fn default_point_size() -> f32 { 0.08 }
fn default_line2_width() -> f32 { 0.04 }
fn default_ball_seg() -> u16 { 48 }
fn default_cube_size() -> [f32; 3] { [1.5, 1.5, 1.5] }
fn default_round_r() -> f32 { 0.18 }
fn default_round_seg() -> u16 { 8 }
fn default_cloth_size() -> f32 { 2.0 }
fn default_cloth_sub() -> u16 { 40 }
fn default_cloth_folds() -> u8 { 9 }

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing3D {
    #[default]
    EaseInOut,
    Linear,
    EaseIn,
    EaseOut,
    SmoothStep,
    Step,
}

impl Easing3D {
    #[inline]
    pub fn apply(self, u: f32) -> f32 {
        let t = u.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::SmoothStep => t * t * (3.0 - 2.0 * t),
            Self::Step => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode3D {
    #[default]
    Loop,
    Clamp,
    PingPong,
}

impl LoopMode3D {
    #[inline]
    pub fn wrap(self, t: f32, dur: f32) -> f32 {
        if dur <= 1e-6 {
            return 0.0;
        }
        match self {
            Self::Clamp => t.clamp(0.0, dur),
            Self::Loop => t.rem_euclid(dur),
            Self::PingPong => {
                let cycle = dur * 2.0;
                let m = t.rem_euclid(cycle);
                if m <= dur { m } else { cycle - m }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartMatchMode3D {
    #[default]
    Contains,
    Exact,
    Prefix,
    Suffix,
    Glob,
}

/// Deterministic zero-regex two-pointer ASCII glob matcher (`*` = 0+ chars, `?` = 1 char).
fn glob_match_ascii_bytes(pat: &[u8], text: &[u8]) -> bool {
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti: usize = 0;
    while ti < text.len() {
        if pi < pat.len() && (pat[pi] == b'?' || pat[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pat.len() && pat[pi] == b'*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == b'*' {
        pi += 1;
    }
    pi == pat.len()
}

impl PartMatchMode3D {
    /// Matches `name` against `pattern`, supporting `|` alternation (e.g. `"Head|Ear|Eye|Nose"`)
    /// across all modes plus zero-regex `*`/`?` wildcards in `Glob` mode.
    pub fn matches(self, name: &str, pattern: &str) -> bool {
        let pat = pattern.trim();
        if pat.is_empty() {
            return true;
        }
        let n = name.to_ascii_lowercase();
        let n_bytes = n.as_bytes();
        pat.split('|').any(|branch| {
            let trimmed = branch.trim();
            if trimmed.is_empty() {
                return false;
            }
            let p = trimmed.to_ascii_lowercase();
            match self {
                Self::Contains => n.contains(&p),
                Self::Exact => n == p,
                Self::Prefix => n.starts_with(&p),
                Self::Suffix => n.ends_with(&p),
                Self::Glob => glob_match_ascii_bytes(p.as_bytes(), n_bytes),
            }
        })
    }
}

/// Hierarchical rig group (glTF 2.0 parent-child Empty pivot node) that groups named parts or
/// imported `.glb` sub-meshes under an optional `parent` group, computes an automatic member
/// bounding-box centroid when `pivot` is omitted, and exports true nested glTF `nodes[].children`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartGroup3D {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default, alias = "mode")]
    pub match_mode: PartMatchMode3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 3]>,
    #[serde(default, alias = "translation", alias = "pos")]
    pub position: [f32; 3],
    #[serde(default, alias = "rot", alias = "rotation")]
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
    #[serde(default)]
    pub sway_deg: [f32; 3],
    #[serde(default = "default_one")]
    pub sway_freq: f32,
    #[serde(default)]
    pub keyframes: Vec<Keyframe3D>,
    #[serde(default)]
    pub loop_mode: LoopMode3D,
}

impl Default for PartGroup3D {
    fn default() -> Self {
        Self {
            name: "group".to_string(),
            parent: None,
            members: Vec::new(),
            match_mode: PartMatchMode3D::Contains,
            pivot: None,
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: default_scale_arr(),
            spin_deg_per_sec: [0.0; 3],
            bob_amp: 0.0,
            bob_freq: 1.0,
            bob_phase: 0.0,
            sway_deg: [0.0; 3],
            sway_freq: 1.0,
            keyframes: Vec::new(),
            loop_mode: LoopMode3D::Loop,
        }
    }
}

impl PartGroup3D {
    pub fn matches_part(&self, part_name: &str) -> bool {
        self.members
            .iter()
            .any(|pat| self.match_mode.matches(part_name, pat))
    }

    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty()
            || self.bob_amp.abs() > 1e-5
            || self.spin_deg_per_sec.iter().any(|v| v.abs() > 1e-5)
            || self.sway_deg.iter().any(|v| v.abs() > 1e-5)
    }
}

/// Declarative keyframe stop on an `Object3D`, `Bone3D`, `PartGroup3D`, or `PartAnimation3D` timeline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Keyframe3D {
    #[serde(alias = "t", alias = "time")]
    pub time_sec: f32,
    #[serde(
        default,
        alias = "translation",
        alias = "pos",
        skip_serializing_if = "Option::is_none"
    )]
    pub position: Option<[f32; 3]>,
    #[serde(
        default,
        alias = "rot",
        alias = "rotation",
        skip_serializing_if = "Option::is_none"
    )]
    pub rotation_deg: Option<[f32; 3]>,
    /// Optional explicit `[x, y, z, w]` unit quaternion for gimbal-free SLERP interpolation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_quat: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f32; 3]>,
    #[serde(default, alias = "ease")]
    pub easing: Easing3D,
    #[serde(default, alias = "interp")]
    pub interpolation: KeyframeInterpolation3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_tangent: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_tangent: Option<[f32; 3]>,
}

/// Declarative animation track bound to named parts/nodes (including imported `.glb` sub-meshes!)
/// with local hinge `pivot`, oscillation (`sway_deg`, `bob_amp`, `spin_deg_per_sec`), and `keyframes`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartAnimation3D {
    #[serde(default)]
    pub target: String,
    #[serde(default, alias = "mode")]
    pub match_mode: PartMatchMode3D,
    #[serde(default)]
    pub pivot: [f32; 3],
    #[serde(default, alias = "translation", alias = "pos")]
    pub position: [f32; 3],
    #[serde(default, alias = "rot", alias = "rotation")]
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
    #[serde(default)]
    pub sway_deg: [f32; 3],
    #[serde(default = "default_one")]
    pub sway_freq: f32,
    #[serde(default)]
    pub keyframes: Vec<Keyframe3D>,
    #[serde(default)]
    pub loop_mode: LoopMode3D,
}

impl PartAnimation3D {
    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty()
            || self.bob_amp.abs() > 1e-5
            || self.spin_deg_per_sec.iter().any(|v| v.abs() > 1e-5)
            || self.sway_deg.iter().any(|v| v.abs() > 1e-5)
    }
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
    /// Local hinge/joint pivot point around which rotation & scale are applied.
    #[serde(default)]
    pub pivot: [f32; 3],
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
    /// Optional spring-bone secondary rotational sway amplitude in degrees (wings, ears, tails, foliage).
    #[serde(default)]
    pub sway_deg: [f32; 3],
    #[serde(default = "default_one")]
    pub sway_freq: f32,
    /// Optional keyframed TRS animation timeline evaluated at `time_sec` and exported to glTF `animations[]`.
    #[serde(default)]
    pub keyframes: Vec<Keyframe3D>,
    #[serde(default)]
    pub loop_mode: LoopMode3D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_linear: Option<LinearPattern3D>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_radial: Option<RadialPattern3D>,
    /// True zero-duplication explicit instance list (`InstancedMesh`) with optional per-instance tints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<InstanceTransform3D>,
    /// Deterministic Halton/Poisson procedural scatter (`InstancedMesh` scatter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatter: Option<ScatterConfig3D>,
    /// Optional skeleton rig name referencing `Scene3DSpec.skeletons` for Linear Blend Skinning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<String>,
    /// Optional explicit per-vertex 4-bone skin weights (auto-computed if omitted).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skin_weights: Vec<SkinVertexInfluence>,
    /// Optional blend shapes / morph targets applied prior to skinning & world transforms.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morph_targets: Vec<MorphTarget3D>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morph_weights: Vec<f32>,
    /// Optional distance-driven Level-of-Detail thresholds powered by QEM decimation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lod_levels: Vec<LodLevel3D>,
    /// Optional multi-layer 3D PBR texture stack (Smart Masks, Height-to-Normal RNM, 3D decals/strokes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_stack: Option<Box<TextureStackSpec>>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub children: Vec<Object3D>,
}

impl Object3D {
    pub fn has_animations_recursive(&self) -> bool {
        !self.keyframes.is_empty()
            || self.bob_amp.abs() > 1e-5
            || self.spin_deg_per_sec.iter().any(|v| v.abs() > 1e-5)
            || self.sway_deg.iter().any(|v| v.abs() > 1e-5)
            || self.children.iter().any(Self::has_animations_recursive)
    }

    pub fn max_keyframe_time_recursive(&self) -> f32 {
        let own = self
            .keyframes
            .iter()
            .map(|k| k.time_sec)
            .fold(0.0_f32, f32::max);
        self.children
            .iter()
            .map(Self::max_keyframe_time_recursive)
            .fold(own, f32::max)
    }
}

impl Default for Object3D {
    fn default() -> Self {
        Self {
            id: None,
            geometry: None,
            material: Material3D::default(),
            position: [0.0, 0.0, 0.0],
            pivot: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: default_scale_arr(),
            spin_deg_per_sec: [0.0, 0.0, 0.0],
            bob_amp: 0.0,
            bob_freq: 1.0,
            bob_phase: 0.0,
            sway_deg: [0.0, 0.0, 0.0],
            sway_freq: 1.0,
            keyframes: Vec::new(),
            loop_mode: LoopMode3D::Loop,
            pattern_linear: None,
            pattern_radial: None,
            instances: Vec::new(),
            scatter: None,
            skeleton: None,
            skin_weights: Vec::new(),
            morph_targets: Vec::new(),
            morph_weights: Vec::new(),
            lod_levels: Vec::new(),
            texture_stack: None,
            visible: true,
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scene3DSpec {
    #[serde(default)]
    pub objects: Vec<Object3D>,
    /// Optional animation tracks targeting named meshes/nodes (incl. imported `.glb` sub-parts)
    /// applied hierarchically in declaration order.
    #[serde(default)]
    pub part_animations: Vec<PartAnimation3D>,
    /// Hierarchical rig pivot groups (`PartGroup3D`) that bind sets of named parts/sub-meshes
    /// under parent-child Empty pivot nodes in both CPU renders and exported glTF 2.0 `.glb`s.
    #[serde(default)]
    pub part_groups: Vec<PartGroup3D>,
    /// Hierarchical bone skeletons & live FABRIK IK chains bound by name via `Object3D.skeleton`.
    #[serde(default)]
    pub skeletons: Vec<Skeleton3D>,
    /// Multi-clip Three.js `AnimationClip` definitions (TRS, morph weights, material, light, camera).
    #[serde(default)]
    pub clips: Vec<AnimationClip3D>,
    /// Weighted `AnimationMixer` actions for crossfading and layering `clips`.
    #[serde(default)]
    pub mixer_actions: Vec<MixerAction3D>,
    /// Global cutaway clipping planes enforced in both tiled PBR rasterizer & SAH-BVH raytracer.
    #[serde(default)]
    pub clipping_planes: Vec<ClippingPlane3D>,
    /// Projected `DecalGeometry` stickers clipped cleanly onto target meshes.
    #[serde(default)]
    pub decals: Vec<Decal3D>,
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
    /// Auto-places an invisible Three.js `ShadowMaterial` shadow-catcher ground plane at `bounds_min.y`.
    #[serde(default)]
    pub shadow_catcher_ground: bool,
    #[serde(default)]
    pub post: PostFx3D,
}

impl Scene3DSpec {
    pub fn has_animations(&self) -> bool {
        !self.clips.is_empty()
            || self.part_animations.iter().any(PartAnimation3D::is_animated)
            || self.part_groups.iter().any(PartGroup3D::is_animated)
            || self.objects.iter().any(Object3D::has_animations_recursive)
            || self.skeletons.iter().any(|sk| {
                sk.bones.iter().any(|b| !b.keyframes.is_empty())
                    || sk.ik_chains.iter().any(|c| !c.target_keyframes.is_empty())
            })
    }

    pub fn inferred_animation_duration_sec(&self) -> f32 {
        let max_obj = self
            .objects
            .iter()
            .map(Object3D::max_keyframe_time_recursive)
            .fold(0.0_f32, f32::max);
        let max_part = self
            .part_animations
            .iter()
            .flat_map(|p| p.keyframes.iter().map(|k| k.time_sec))
            .fold(max_obj, f32::max);
        let max_group = self
            .part_groups
            .iter()
            .flat_map(|g| g.keyframes.iter().map(|k| k.time_sec))
            .fold(max_part, f32::max);
        let max_clip = self
            .clips
            .iter()
            .map(AnimationClip3D::effective_duration)
            .fold(max_group, f32::max);
        let max_skel = self
            .skeletons
            .iter()
            .flat_map(|sk| {
                sk.bones
                    .iter()
                    .flat_map(|b| b.keyframes.iter().map(|k| k.time_sec))
                    .chain(
                        sk.ik_chains
                            .iter()
                            .flat_map(|c| c.target_keyframes.iter().map(|k| k.time_sec)),
                    )
            })
            .fold(max_clip, f32::max);
        if max_skel > 0.05 { max_skel } else { 4.0 }
    }
}

/// Per-part geometry inventory surfaced inside `Scene3DStats` (names, counts, bounds, and center
/// pivot hints for every mesh and imported `.glb` sub-part).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3DPartSummary {
    pub name: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub center: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene3DStats {
    pub mesh_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Scene3DPartSummary>,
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
pub struct ResolvedMaterial3D {
    pub base_color: Vec3,
    pub secondary_color: Vec3,
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: Vec3,
    pub opacity: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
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
    pub dispersion: f32,
    pub anisotropy: f32,
    pub anisotropy_rotation_rad: f32,
    pub specular_intensity: f32,
    pub specular_color: Vec3,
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
    pub alpha_cutoff: Option<f32>,
    pub shadow_catcher: bool,
    pub unlit: bool,
    pub base_color_map: Option<std::sync::Arc<Texture2D>>,
    pub normal_map: Option<std::sync::Arc<Texture2D>>,
    pub normal_scale: f32,
    pub metallic_roughness_map: Option<std::sync::Arc<Texture2D>>,
    pub emissive_map: Option<std::sync::Arc<Texture2D>>,
    pub ao_map: Option<std::sync::Arc<Texture2D>>,
    pub height_map: Option<std::sync::Arc<Texture2D>>,
    pub height_scale: f32,
    pub uv_transform: UvTransform2D,
}

#[derive(Debug, Clone)]
pub struct WorldMesh {
    pub name: String,
    /// Owning `Object3D.id` (preserved across imported `.glb` sub-meshes for skinning/morph export).
    pub source_object_id: Option<String>,
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<[u32; 3]>,
    pub material: ResolvedMaterial3D,
}

pub struct FlattenedScene3D {
    pub meshes: Vec<WorldMesh>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub total_vertices: usize,
    pub total_triangles: usize,
}

impl FlattenedScene3D {
    pub fn stats(&self) -> Scene3DStats {
        let mut parts = Vec::with_capacity(self.meshes.len().min(MAX_STATS_PART_SUMMARIES));
        for mesh in &self.meshes {
            if mesh.name == "studio_ground" || parts.len() >= MAX_STATS_PART_SUMMARIES {
                continue;
            }
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for v in &mesh.vertices {
                mn = mn.min(v.pos);
                mx = mx.max(v.pos);
            }
            if !mn.x.is_finite() {
                mn = Vec3::ZERO;
                mx = Vec3::ZERO;
            }
            let center = mn.add(mx).scale(0.5);
            parts.push(Scene3DPartSummary {
                name: mesh.name.clone(),
                vertex_count: mesh.vertices.len(),
                triangle_count: mesh.indices.len(),
                bounds_min: mn.to_array(),
                bounds_max: mx.to_array(),
                center: center.to_array(),
            });
        }
        Scene3DStats {
            mesh_count: self.meshes.len(),
            vertex_count: self.total_vertices,
            triangle_count: self.total_triangles,
            bounds_min: self.bounds_min.to_array(),
            bounds_max: self.bounds_max.to_array(),
            parts,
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
        shadow_radius: f32,
    },
    Point {
        pos: Vec3,
        color: Vec3,
        distance: f32,
        shadow_radius: f32,
    },
    Spot {
        pos: Vec3,
        dir_from_light: Vec3,
        color: Vec3,
        cos_outer: f32,
        cos_inner: f32,
        shadow_radius: f32,
    },
    Hemisphere {
        sky: Vec3,
        ground: Vec3,
    },
    RectArea {
        corners: [Vec3; 4],
        color: Vec3,
    },
    Ambient {
        color: Vec3,
    },
}

fn load_texture2d_from_path(path: &str, is_srgb: bool) -> Option<std::sync::Arc<Texture2D>> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = std::fs::read(trimmed).ok()?;
    Texture2D::from_image_bytes(&bytes, is_srgb).map(std::sync::Arc::new)
}

fn combine_separate_orm_maps(
    ao_map: Option<&std::sync::Arc<Texture2D>>,
    rough_map: Option<&std::sync::Arc<Texture2D>>,
    metal_map: Option<&std::sync::Arc<Texture2D>>,
) -> Option<std::sync::Arc<Texture2D>> {
    let lead = rough_map.or(metal_map)?;
    let w = lead.width;
    let h = lead.height;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let uv = Vec2::new(u, v);
            let ao = ao_map.map_or(1.0, |m| m.sample_bilinear(uv)[0]);
            let r = rough_map.map_or(1.0, |m| m.sample_bilinear(uv)[0]);
            let me = metal_map.map_or(1.0, |m| m.sample_bilinear(uv)[0]);
            pixels.push([ao.clamp(0.0, 1.0), r.clamp(0.04, 1.0), me.clamp(0.0, 1.0), 1.0]);
        }
    }
    Some(std::sync::Arc::new(Texture2D {
        width: w,
        height: h,
        pixels,
    }))
}

fn resolve_material(mat: &Material3D, theme: &DocumentTheme) -> ResolvedMaterial3D {
    let mut base = resolve_linear_rgb(&mat.color, theme, Vec3::new(0.55, 0.58, 0.64));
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
    let spec_c = mat
        .specular_color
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

    let mut metallic = mat.metallic.clamp(0.0, 1.0);
    let mut roughness = mat.roughness.clamp(0.04, 1.0);
    let mut base_color_map: Option<std::sync::Arc<Texture2D>> = None;
    let mut normal_map: Option<std::sync::Arc<Texture2D>> = None;
    let mut metallic_roughness_map: Option<std::sync::Arc<Texture2D>> = None;
    let mut emissive_map: Option<std::sync::Arc<Texture2D>> = None;
    let mut ao_map: Option<std::sync::Arc<Texture2D>> = None;
    let mut height_map: Option<std::sync::Arc<Texture2D>> = None;

    // 1. Cook inline MaterialGraphSpec or built-in procedural PBR preset when specified
    let cooked_spec = mat.material_graph.as_deref().cloned().or_else(|| {
        let slug = mat.material_preset.as_deref()?;
        let dim = if mat.material_size >= MIN_MATERIAL_MAP_DIM {
            mat.material_size
        } else {
            256
        };
        let seed = if mat.material_seed > 0 { mat.material_seed } else { 42 };
        compile_material_preset(slug, dim, seed)
    });
    if let Some(graph_spec) = cooked_spec
        && let Ok(baked) = cook_material_graph(&graph_spec, None)
    {
        let orm = baked.pack_gltf_orm_texture();
        base_color_map = Some(baked.base_color_with_opacity_texture());
        normal_map = Some(baked.normal.to_texture2d());
        metallic_roughness_map = Some(std::sync::Arc::clone(&orm));
        ao_map = Some(orm);
        height_map = Some(baked.height.to_texture2d());
        if let Some(ref em) = baked.emissive {
            emissive_map = Some(em.to_texture2d());
        }
        // Keep cooked maps un-darkened unless user explicitly specified a custom tint
        if mat.color == default_mat_color() {
            base = Vec3::ONE;
        }
        metallic = 1.0;
        roughness = 1.0;
    }

    // 1b. Bake declarative UV-space character texture (`paint_uv`) when present
    if let Some(ref paint) = mat.paint_uv {
        let (albedo_tex, orm_opt) = bake_uv_paint_textures(paint, theme);
        base_color_map = Some(albedo_tex);
        if mat.color == default_mat_color() {
            base = Vec3::ONE;
        }
        if let Some(orm_tex) = orm_opt {
            metallic_roughness_map = Some(orm_tex);
            roughness = 1.0;
        }
    }

    // 2. Load any explicit external 2D image texture paths (overrides cooked maps per-slot)
    if let Some(ref p) = mat.base_color_map_path
        && let Some(tex) = load_texture2d_from_path(p, true)
    {
        base_color_map = Some(tex);
        if mat.color == default_mat_color() {
            base = Vec3::ONE;
        }
    }
    if let Some(ref p) = mat.normal_map_path
        && let Some(tex) = load_texture2d_from_path(p, false)
    {
        normal_map = Some(tex);
    }
    if let Some(ref p) = mat.ao_map_path
        && let Some(tex) = load_texture2d_from_path(p, false)
    {
        ao_map = Some(tex);
    }
    if let Some(ref p) = mat.metallic_roughness_map_path
        && let Some(tex) = load_texture2d_from_path(p, false)
    {
        metallic_roughness_map = Some(tex);
        metallic = 1.0;
        roughness = 1.0;
    } else if mat.roughness_map_path.is_some() || mat.metallic_map_path.is_some() {
        let r_tex = mat
            .roughness_map_path
            .as_deref()
            .and_then(|p| load_texture2d_from_path(p, false));
        let m_tex = mat
            .metallic_map_path
            .as_deref()
            .and_then(|p| load_texture2d_from_path(p, false));
        if let Some(packed) = combine_separate_orm_maps(ao_map.as_ref(), r_tex.as_ref(), m_tex.as_ref()) {
            if r_tex.is_some() {
                roughness = 1.0;
            }
            if m_tex.is_some() {
                metallic = 1.0;
            }
            metallic_roughness_map = Some(packed);
        }
    }
    if let Some(ref p) = mat.emissive_map_path
        && let Some(tex) = load_texture2d_from_path(p, true)
    {
        emissive_map = Some(tex);
    }
    if let Some(ref p) = mat.height_map_path
        && let Some(tex) = load_texture2d_from_path(p, false)
    {
        height_map = Some(tex);
    }

    ResolvedMaterial3D {
        base_color: base,
        secondary_color: secondary,
        metallic,
        roughness,
        emissive,
        opacity: mat.opacity.clamp(0.0, 1.0),
        clearcoat: mat.clearcoat.clamp(0.0, 1.0),
        clearcoat_roughness: mat.clearcoat_roughness.clamp(0.02, 1.0),
        rim_strength: mat.rim_strength.clamp(0.0, 2.0),
        flat_shading: mat.flat_shading,
        double_sided: mat.double_sided || mat.transmission > 0.01 || mat.shadow_catcher,
        texture: mat.texture,
        texture_scale: mat.texture_scale.clamp(0.1, 64.0),
        ior: mat.ior.clamp(1.0, 2.6),
        transmission: mat.transmission.clamp(0.0, 1.0),
        thickness: mat.thickness.clamp(0.02, 20.0),
        attenuation_color: atten_c,
        attenuation_distance: mat.attenuation_distance.max(0.05),
        dispersion: mat.dispersion.clamp(0.0, 5.0),
        anisotropy: mat.anisotropy.clamp(-1.0, 1.0),
        anisotropy_rotation_rad: mat.anisotropy_rotation_deg.to_radians(),
        specular_intensity: mat.specular_intensity.clamp(0.0, 2.0),
        specular_color: spec_c,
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
        alpha_cutoff: mat.alpha_cutoff.map(|c| c.clamp(0.01, 0.99)),
        shadow_catcher: mat.shadow_catcher,
        unlit: mat.unlit,
        base_color_map,
        normal_map,
        normal_scale: mat.normal_scale.clamp(0.0, 4.0),
        metallic_roughness_map,
        emissive_map,
        ao_map,
        height_map,
        height_scale: mat.height_scale.clamp(0.0, 2.0),
        uv_transform: mat.uv_transform,
    }
}

fn apply_baked_material_set_to_resolved(
    baked: &BakedMaterialSet,
    mat: &mut ResolvedMaterial3D,
) {
    let orm = baked.pack_gltf_orm_texture();
    mat.base_color_map = Some(baked.base_color_with_opacity_texture());
    mat.normal_map = Some(baked.normal.to_texture2d());
    mat.metallic_roughness_map = Some(std::sync::Arc::clone(&orm));
    mat.ao_map = Some(orm);
    mat.height_map = Some(baked.height.to_texture2d());
    if let Some(ref em) = baked.emissive {
        mat.emissive_map = Some(em.to_texture2d());
        if mat.emissive.len_sq() <= 1e-6 {
            mat.emissive = Vec3::ONE;
        }
    }
    mat.base_color = Vec3::ONE;
    mat.metallic = 1.0;
    mat.roughness = 1.0;
}

/// Evaluates the exact world-space AABB `(min, max)` of a single `Object3D` tree at `t = 0.0`
/// (used by `ZStudio-Pipe` relational placement stages `on(...)` and `align(...)`).
pub(crate) fn flatten_object_aabb_t0(obj: &Object3D) -> Option<(Vec3, Vec3)> {
    let theme = zenko_zcraft::constants::resolve_theme(None);
    let mut meshes = Vec::new();
    let mut tv = 0usize;
    let mut tt = 0usize;
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let empty_mixer = MixerFrameState::default();
    let empty_skels = std::collections::BTreeMap::new();
    flatten_object_recursive(
        obj,
        Mat4::IDENTITY,
        0.0,
        &[],
        &empty_mixer,
        &empty_skels,
        Vec3::new(3.5, 2.8, 4.2),
        theme,
        0,
        "aabb_probe",
        true,
        &mut meshes,
        &mut tv,
        &mut tt,
        &mut bmin,
        &mut bmax,
    )
    .ok()?;
    if bmin.x.is_finite() && bmax.x.is_finite() {
        Some((bmin, bmax))
    } else {
        None
    }
}

/// Evaluates `flatten_scene3d` publicly for QA inspection, spatial feature sheets & contact linting.
pub fn flatten_scene3d_public(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<FlattenedScene3D> {
    flatten_scene3d(spec, time_sec, theme)
}

fn flatten_scene3d(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<FlattenedScene3D> {
    let t = time_sec as f32;
    let mixer = evaluate_animation_mixer(&spec.clips, &spec.mixer_actions, t);
    let evaluated_skeletons: std::collections::BTreeMap<&str, (&Skeleton3D, Vec<Mat4>)> = spec
        .skeletons
        .iter()
        .map(|sk| {
            let mats = evaluate_skeleton_skin_matrices(sk, &mixer, t);
            (sk.name.as_str(), (sk, mats))
        })
        .collect();
    let cam_eye_hint = spec
        .camera
        .position
        .map(Vec3::from_array)
        .or(mixer.camera.position)
        .unwrap_or_else(|| Vec3::new(3.5, 2.8, 4.2));

    let mut meshes = Vec::new();
    let mut total_tris = 0usize;
    let mut total_verts = 0usize;
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    for (idx, obj) in spec.objects.iter().enumerate() {
        flatten_object_recursive(
            obj,
            Mat4::IDENTITY,
            t,
            &spec.part_animations,
            &mixer,
            &evaluated_skeletons,
            cam_eye_hint,
            theme,
            0,
            &format!("obj_{idx}"),
            false,
            &mut meshes,
            &mut total_verts,
            &mut total_tris,
            &mut bmin,
            &mut bmax,
        )?;
    }

    // Apply hierarchical `PartGroup3D` parent-child rig pivots (with auto-centroid pivot resolution)
    if !spec.part_groups.is_empty() {
        apply_part_groups_to_meshes(&mut meshes, &spec.part_groups, &mixer, t, &mut bmin, &mut bmax);
    }

    // Project `Decal3D` stickers onto the flattened meshes via OBB Sutherland-Hodgman clipping
    if !spec.decals.is_empty() {
        let mut projected_decals = Vec::new();
        for decal in &spec.decals {
            let dmat = resolve_material(&decal.material, theme);
            if let Some(dmesh) = build_projected_decal_mesh(decal, &meshes, dmat) {
                total_verts += dmesh.vertices.len();
                total_tris += dmesh.indices.len();
                for v in &dmesh.vertices {
                    bmin = bmin.min(v.pos);
                    bmax = bmax.max(v.pos);
                }
                projected_decals.push(dmesh);
            }
        }
        meshes.extend(projected_decals);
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
            source_object_id: None,
            vertices: floor_raw.vertices,
            indices: floor_raw.indices,
            material: floor_mat,
        });
    } else if spec.shadow_catcher_ground {
        let floor_y = if bmin.y.is_finite() { bmin.y - 0.002 } else { 0.0 };
        let extent = if bmin.x.is_finite() {
            let span = bmax.sub(bmin);
            span.x.max(span.z).max(2.0) * 4.0
        } else {
            10.0
        };
        let cx = if bmin.x.is_finite() { 0.5 * (bmin.x + bmax.x) } else { 0.0 };
        let cz = if bmin.z.is_finite() { 0.5 * (bmin.z + bmax.z) } else { 0.0 };
        let mut floor_raw = build_plane_mesh(extent, extent, 1);
        for v in &mut floor_raw.vertices {
            v.pos = v.pos.add(Vec3::new(cx, floor_y, cz));
        }
        total_verts += floor_raw.vertices.len();
        total_tris += floor_raw.indices.len();
        let mut catcher_mat = resolve_material(
            &Material3D {
                color: "#000000".into(),
                opacity: 0.48,
                shadow_catcher: true,
                double_sided: true,
                flat_shading: true,
                ..Default::default()
            },
            theme,
        );
        catcher_mat.rim_strength = 0.0;
        meshes.push(WorldMesh {
            name: "studio_ground".into(),
            source_object_id: None,
            vertices: floor_raw.vertices,
            indices: floor_raw.indices,
            material: catcher_mat,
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
fn eval_trs_components_at(
    base_pos: [f32; 3],
    base_rot: [f32; 3],
    base_scale: [f32; 3],
    spin_deg_per_sec: [f32; 3],
    bob_amp: f32,
    bob_freq: f32,
    bob_phase: f32,
    sway_deg: [f32; 3],
    sway_freq: f32,
    keyframes: &[Keyframe3D],
    loop_mode: LoopMode3D,
    mixer_override: Option<&TargetTransformOverride>,
    t: f32,
) -> (Vec3, [f32; 4], Vec3) {
    let base_quat = Mat4::euler_deg_to_quat(Vec3::from_array(base_rot));
    let (mut kf_pos, mut kf_quat, mut kf_scale) = if keyframes.is_empty() {
        (
            Vec3::from_array(base_pos),
            base_quat,
            Vec3::from_array(base_scale),
        )
    } else {
        let mut sorted: Vec<&Keyframe3D> = keyframes.iter().collect();
        sorted.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
        let dur = sorted.last().map(|k| k.time_sec).unwrap_or(0.0);
        let tw = loop_mode.wrap(t, dur);
        (
            eval_keyframe_vec3_sl(&sorted, tw, Vec3::from_array(base_pos), |k| k.position),
            eval_keyframe_quat_slerp(&sorted, tw, base_quat),
            eval_keyframe_vec3_sl(&sorted, tw, Vec3::from_array(base_scale), |k| k.scale),
        )
    };

    if let Some(ov) = mixer_override {
        if let Some(tp) = ov.translation {
            kf_pos = tp;
        }
        if let Some(rq) = ov.rotation_quat {
            kf_quat = rq;
        }
        if let Some(sc) = ov.scale {
            kf_scale = sc;
        }
    }

    let bob_y = if bob_amp.abs() > 1e-5 {
        bob_amp * (TAU * bob_freq * t + bob_phase).sin()
    } else {
        0.0
    };
    let sway_phase = (TAU * sway_freq * t + bob_phase).sin();
    let pos = Vec3::new(kf_pos.x, kf_pos.y + bob_y, kf_pos.z);
    let delta_rot = Vec3::new(
        spin_deg_per_sec[0] * t + sway_deg[0] * sway_phase,
        spin_deg_per_sec[1] * t + sway_deg[1] * sway_phase,
        spin_deg_per_sec[2] * t + sway_deg[2] * sway_phase,
    );
    let final_quat = if delta_rot.len_sq() > 1e-8 {
        quat_mul(Mat4::euler_deg_to_quat(delta_rot), kf_quat)
    } else {
        kf_quat
    };
    (pos, final_quat, kf_scale)
}

#[allow(clippy::too_many_arguments)]
fn eval_trs_matrix_at(
    base_pos: [f32; 3],
    base_rot: [f32; 3],
    base_scale: [f32; 3],
    pivot: [f32; 3],
    spin_deg_per_sec: [f32; 3],
    bob_amp: f32,
    bob_freq: f32,
    bob_phase: f32,
    sway_deg: [f32; 3],
    sway_freq: f32,
    keyframes: &[Keyframe3D],
    loop_mode: LoopMode3D,
    mixer_override: Option<&TargetTransformOverride>,
    t: f32,
) -> Mat4 {
    let (pos, final_quat, kf_scale) = eval_trs_components_at(
        base_pos,
        base_rot,
        base_scale,
        spin_deg_per_sec,
        bob_amp,
        bob_freq,
        bob_phase,
        sway_deg,
        sway_freq,
        keyframes,
        loop_mode,
        mixer_override,
        t,
    );
    Mat4::from_trs_quat_pivot(pos, final_quat, kf_scale, Vec3::from_array(pivot))
}

struct ResolvedPartGroup<'a> {
    group: &'a PartGroup3D,
    parent_idx: Option<usize>,
    pivot: Vec3,
    local_rest_offset: Vec3,
    member_mesh_indices: Vec<usize>,
}

/// Resolves cycle-free `PartGroup3D` parent-child hierarchy, topological evaluation order,
/// single deepest-owner mesh assignment, and automatic member/descendant centroid pivots.
fn resolve_part_groups<'a>(
    groups: &'a [PartGroup3D],
    mesh_bounds: &[(&str, Vec3, Vec3)],
) -> (Vec<ResolvedPartGroup<'a>>, Vec<usize>, Vec<Option<usize>>) {
    let n = groups.len().min(MAX_3D_PART_GROUPS);
    if n == 0 {
        return (Vec::new(), Vec::new(), vec![None; mesh_bounds.len()]);
    }
    let mut name_to_idx = std::collections::BTreeMap::<String, usize>::new();
    for (i, g) in groups[..n].iter().enumerate() {
        let key = g.name.trim().to_ascii_lowercase();
        if !key.is_empty() {
            name_to_idx.insert(key, i);
        }
    }

    let mut parent_idx: Vec<Option<usize>> = groups[..n]
        .iter()
        .enumerate()
        .map(|(i, g)| {
            g.parent
                .as_deref()
                .map(|p| p.trim().to_ascii_lowercase())
                .and_then(|k| name_to_idx.get(&k).copied())
                .filter(|&p| p != i)
        })
        .collect();

    // Break any parent cycles deterministically and compute exact tree depth
    let mut depths = vec![0usize; n];
    for i in 0..n {
        let mut cur = parent_idx[i];
        let mut depth = 0usize;
        let mut visited = vec![false; n];
        visited[i] = true;
        while let Some(p) = cur {
            if visited[p] || depth >= MAX_3D_DEPTH {
                parent_idx[i] = None;
                depth = 0;
                break;
            }
            visited[p] = true;
            depth += 1;
            cur = parent_idx[p];
        }
        depths[i] = depth;
    }

    let mut topo: Vec<usize> = (0..n).collect();
    topo.sort_by_key(|&i| (depths[i], i));

    // Assign each mesh to its deepest matching group (ties broken by last declared group)
    let mut member_lists: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut mesh_owners: Vec<Option<usize>> = vec![None; mesh_bounds.len()];
    for (mi, &(mname, _, _)) in mesh_bounds.iter().enumerate() {
        if mname == "studio_ground" {
            continue;
        }
        let mut best: Option<(usize, usize)> = None;
        for (gi, g) in groups[..n].iter().enumerate() {
            if g.matches_part(mname) {
                let cand = (depths[gi], gi);
                if best.is_none_or(|b| cand >= b) {
                    best = Some(cand);
                }
            }
        }
        if let Some((_, owner)) = best {
            member_lists[owner].push(mi);
            mesh_owners[mi] = Some(owner);
        }
    }

    // Resolve pivots bottom-up so pure parent container groups inherit descendants' bounds
    let mut pivots = vec![Vec3::ZERO; n];
    let mut group_bmin = vec![Vec3::splat(f32::INFINITY); n];
    let mut group_bmax = vec![Vec3::splat(f32::NEG_INFINITY); n];
    for &gi in topo.iter().rev() {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        for &mi in &member_lists[gi] {
            let (_, b0, b1) = mesh_bounds[mi];
            if b0.x.is_finite() && b1.x.is_finite() {
                mn = mn.min(b0);
                mx = mx.max(b1);
            }
        }
        for (cj, &p) in parent_idx.iter().enumerate() {
            if p == Some(gi) && group_bmin[cj].x.is_finite() && group_bmax[cj].x.is_finite() {
                mn = mn.min(group_bmin[cj]);
                mx = mx.max(group_bmax[cj]);
            }
        }
        group_bmin[gi] = mn;
        group_bmax[gi] = mx;
        pivots[gi] = if let Some(explicit) = groups[gi].pivot {
            Vec3::from_array(explicit)
        } else if mn.x.is_finite() && mx.x.is_finite() {
            mn.add(mx).scale(0.5)
        } else {
            Vec3::ZERO
        };
    }

    let mut local_offsets = vec![Vec3::ZERO; n];
    for &gi in &topo {
        let p_piv = parent_idx[gi].map(|p| pivots[p]).unwrap_or(Vec3::ZERO);
        local_offsets[gi] = pivots[gi].sub(p_piv);
    }

    let resolved = (0..n)
        .map(|gi| ResolvedPartGroup {
            group: &groups[gi],
            parent_idx: parent_idx[gi],
            pivot: pivots[gi],
            local_rest_offset: local_offsets[gi],
            member_mesh_indices: std::mem::take(&mut member_lists[gi]),
        })
        .collect();
    (resolved, topo, mesh_owners)
}

/// Evaluates every `ResolvedPartGroup` at timestamp `t`, returning both:
/// - `world_deltas[gi]`: rest-to-posed world matrix for member meshes (`W_gi * T(-pivot_gi)`)
/// - `local_trs[gi]`: glTF 2.0 parent-relative `(translation, rotation_quat, scale)`
fn eval_part_groups_at(
    resolved: &[ResolvedPartGroup<'_>],
    topo: &[usize],
    mixer: &MixerFrameState,
    t: f32,
) -> (Vec<Mat4>, Vec<(Vec3, [f32; 4], Vec3)>) {
    let n = resolved.len();
    let mut world = vec![Mat4::IDENTITY; n];
    let mut local_trs = vec![(Vec3::ZERO, [0.0, 0.0, 0.0, 1.0], Vec3::ONE); n];

    for &gi in topo {
        let rg = &resolved[gi];
        let g = rg.group;
        let (d_pos, q, s) = eval_trs_components_at(
            g.position,
            g.rotation_deg,
            g.scale,
            g.spin_deg_per_sec,
            g.bob_amp,
            g.bob_freq,
            g.bob_phase,
            g.sway_deg,
            g.sway_freq,
            &g.keyframes,
            g.loop_mode,
            mixer.transforms.get(&g.name),
            t,
        );
        let node_pos = rg.local_rest_offset.add(d_pos);
        local_trs[gi] = (node_pos, q, s);
        let local_m = Mat4::from_trs_quat_pivot(node_pos, q, s, Vec3::ZERO);
        world[gi] = match rg.parent_idx {
            Some(p) => world[p].mul(local_m),
            None => local_m,
        };
    }

    let world_deltas = (0..n)
        .map(|gi| world[gi].mul(Mat4::from_translation(resolved[gi].pivot.scale(-1.0))))
        .collect();
    (world_deltas, local_trs)
}

fn apply_part_groups_to_meshes(
    meshes: &mut [WorldMesh],
    groups: &[PartGroup3D],
    mixer: &MixerFrameState,
    t: f32,
    bmin: &mut Vec3,
    bmax: &mut Vec3,
) {
    let bounds_owned: Vec<(Vec3, Vec3)> = meshes
        .iter()
        .map(|m| {
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for v in &m.vertices {
                mn = mn.min(v.pos);
                mx = mx.max(v.pos);
            }
            (mn, mx)
        })
        .collect();
    let mesh_bounds: Vec<(&str, Vec3, Vec3)> = meshes
        .iter()
        .zip(bounds_owned.iter())
        .map(|(m, &(mn, mx))| (m.name.as_str(), mn, mx))
        .collect();

    let (resolved, topo, owners) = resolve_part_groups(groups, &mesh_bounds);
    if resolved.is_empty() {
        return;
    }
    let (world_deltas, _) = eval_part_groups_at(&resolved, &topo, mixer, t);

    let mut new_bmin = Vec3::splat(f32::INFINITY);
    let mut new_bmax = Vec3::splat(f32::NEG_INFINITY);
    for (mi, mesh) in meshes.iter_mut().enumerate() {
        if let Some(gi) = owners.get(mi).copied().flatten() {
            let delta_m = world_deltas[gi];
            let flip = matrix_has_negative_det(delta_m);
            for v in &mut mesh.vertices {
                v.pos = delta_m.transform_point(v.pos);
                v.normal = delta_m.transform_normal(v.normal);
                new_bmin = new_bmin.min(v.pos);
                new_bmax = new_bmax.max(v.pos);
            }
            if flip {
                for tri in &mut mesh.indices {
                    tri.swap(1, 2);
                }
            }
        } else {
            for v in &mesh.vertices {
                new_bmin = new_bmin.min(v.pos);
                new_bmax = new_bmax.max(v.pos);
            }
        }
    }
    if new_bmin.x.is_finite() {
        *bmin = new_bmin;
        *bmax = new_bmax;
    }
}

/// Applies `Object3D` morph targets & skeletal Linear Blend Skinning (with automatic bone-weight
/// binding when explicit `skin_weights` are omitted) — shared cleanly by both procedural primitives
/// AND imported `.glb` sub-meshes!
fn deform_mesh_with_object_rig(
    built: &mut geometry::RawMesh,
    obj: &Object3D,
    node_name: &str,
    mixer: &MixerFrameState,
    skeletons: &std::collections::BTreeMap<&str, (&Skeleton3D, Vec<Mat4>)>,
) {
    if !obj.morph_targets.is_empty() {
        let w_ov = mixer
            .morph_weights
            .get(node_name)
            .map(Vec::as_slice)
            .or_else(|| {
                if obj.morph_weights.is_empty() {
                    None
                } else {
                    Some(obj.morph_weights.as_slice())
                }
            });
        apply_morph_targets(built, &obj.morph_targets, w_ov);
    }
    if let Some(ref skel_name) = obj.skeleton
        && let Some(&(skel, ref skin_mats)) = skeletons.get(skel_name.as_str())
    {
        let auto_weights;
        let weights = if obj.skin_weights.len() == built.vertices.len() {
            obj.skin_weights.as_slice()
        } else {
            auto_weights = compute_automatic_bone_weights(built, skel);
            auto_weights.as_slice()
        };
        apply_linear_blend_skinning(built, weights, skin_mats);
    }
}

fn eval_part_animations_matrix(
    part_name: &str,
    part_anims: &[PartAnimation3D],
    t: f32,
) -> (Mat4, Vec3) {
    let mut composed = Mat4::IDENTITY;
    let mut first_pivot = Vec3::ZERO;
    let mut saw_pivot = false;
    for pa in part_anims {
        if !pa.match_mode.matches(part_name, &pa.target) {
            continue;
        }
        let m = eval_trs_matrix_at(
            pa.position,
            pa.rotation_deg,
            pa.scale,
            pa.pivot,
            pa.spin_deg_per_sec,
            pa.bob_amp,
            pa.bob_freq,
            pa.bob_phase,
            pa.sway_deg,
            pa.sway_freq,
            &pa.keyframes,
            pa.loop_mode,
            None,
            t,
        );
        if !saw_pivot && Vec3::from_array(pa.pivot).len_sq() > 1e-10 {
            first_pivot = Vec3::from_array(pa.pivot);
            saw_pivot = true;
        }
        composed = m.mul(composed);
    }
    (composed, first_pivot)
}

#[allow(clippy::too_many_arguments)]
fn flatten_object_recursive(
    obj: &Object3D,
    parent_xform: Mat4,
    t: f32,
    part_anims: &[PartAnimation3D],
    mixer: &MixerFrameState,
    skeletons: &std::collections::BTreeMap<&str, (&Skeleton3D, Vec<Mat4>)>,
    cam_eye_hint: Vec3,
    theme: &DocumentTheme,
    depth: usize,
    fallback_name: &str,
    skip_materials: bool,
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

    let node_name = obj.id.as_deref().unwrap_or(fallback_name);
    let base_local = eval_trs_matrix_at(
        obj.position,
        obj.rotation_deg,
        obj.scale,
        obj.pivot,
        obj.spin_deg_per_sec,
        obj.bob_amp,
        obj.bob_freq,
        obj.bob_phase,
        obj.sway_deg,
        obj.sway_freq,
        &obj.keyframes,
        obj.loop_mode,
        mixer.transforms.get(node_name),
        t,
    );

    let mut instances: Vec<(Mat4, Option<[f32; 3]>)> = Vec::new();
    if let Some(lp) = &obj.pattern_linear {
        let count = lp.count.clamp(1, MAX_3D_PATTERN_COPIES);
        let step = Vec3::from_array(lp.step);
        for k in 0..count {
            let offset = Mat4::from_translation(step.scale(f32::from(k)));
            instances.push((parent_xform.mul(offset).mul(base_local), None));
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
            instances.push((
                parent_xform
                    .mul(Mat4::from_translation(offset_v))
                    .mul(rot_m)
                    .mul(base_local),
                None,
            ));
        }
    } else if !obj.instances.is_empty() || obj.scatter.is_some() {
        let base_world = parent_xform.mul(base_local);
        let scattered = obj
            .scatter
            .as_ref()
            .map(generate_scatter_instances)
            .unwrap_or_default();
        for inst in obj.instances.iter().chain(scattered.iter()) {
            let im = Mat4::from_trs(
                Vec3::from_array(inst.position),
                Vec3::from_array(inst.rotation_deg),
                Vec3::from_array(inst.scale),
            );
            instances.push((base_world.mul(im), inst.color_tint));
        }
        if instances.is_empty() {
            instances.push((base_world, None));
        }
    } else {
        instances.push((parent_xform.mul(base_local), None));
    }

    let mut mat = if skip_materials {
        resolve_material(&Material3D::default(), theme)
    } else {
        resolve_material(&obj.material, theme)
    };
    if let Some(mov) = mixer.materials.get(node_name) {
        if let Some(op) = mov.opacity {
            mat.opacity = op;
        }
        if let Some(r) = mov.roughness {
            mat.roughness = r;
        }
        if let Some(m) = mov.metallic {
            mat.metallic = m;
        }
        if let Some(em) = mov.emissive {
            mat.emissive = em;
        }
        if let Some(bc) = mov.base_color {
            mat.base_color = bc;
        }
    }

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
        obj.geometry.as_ref().map(|geom| {
            let mut built = build_primitive_mesh(geom);
            deform_mesh_with_object_rig(&mut built, obj, node_name, mixer, skeletons);
            if !obj.lod_levels.is_empty()
                && let Some((first_m, _)) = instances.first()
            {
                let world_center = first_m.transform_point(Vec3::ZERO);
                let dist = cam_eye_hint.sub(world_center).length();
                built = apply_lod_if_needed(built, dist, &obj.lod_levels);
            }
            if !skip_materials
                && let Some(ref stack) = obj.texture_stack
                && !stack.layers.is_empty()
                && let Ok((baked_set, eff_mesh)) = compose_texture_stack(&built, None, None, stack)
            {
                built = eff_mesh;
                apply_baked_material_set_to_resolved(&baked_set, &mut mat);
            }
            built
        })
    };

    let needs_imported_deform = !obj.morph_targets.is_empty()
        || obj.skeleton.is_some()
        || (!skip_materials
            && obj
                .texture_stack
                .as_ref()
                .is_some_and(|st| !st.layers.is_empty()));

    for (inst_idx, (world_m, tint)) in instances.into_iter().enumerate() {
        let mut inst_mat = mat.clone();
        if let Some(c) = tint {
            inst_mat.base_color = inst_mat.base_color.mul(Vec3::from_array(c)).clamp01();
        }
        if let Some(ref parts) = imported_glb_parts {
            for (p_idx, part) in parts.iter().enumerate() {
                if *total_tris + part.mesh.indices.len() > MAX_3D_TRIANGLES {
                    return Err(ZStudioError::SceneLimit {
                        message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                    });
                }
                let part_name = if inst_idx == 0 {
                    part.name.clone()
                } else {
                    format!("{}_{}_{}", part.name, inst_idx, p_idx)
                };
                let mut part_mat = part.material.clone().unwrap_or_else(|| inst_mat.clone());
                let deformed_mesh_opt = if needs_imported_deform {
                    let mut cloned = part.mesh.clone();
                    deform_mesh_with_object_rig(&mut cloned, obj, &part_name, mixer, skeletons);
                    if !skip_materials
                        && let Some(ref stack) = obj.texture_stack
                        && !stack.layers.is_empty()
                        && let Ok((baked_set, eff_mesh)) =
                            compose_texture_stack(&cloned, None, None, stack)
                    {
                        cloned = eff_mesh;
                        apply_baked_material_set_to_resolved(&baked_set, &mut part_mat);
                    }
                    Some(cloned)
                } else {
                    None
                };
                let src_mesh = deformed_mesh_opt.as_ref().unwrap_or(&part.mesh);
                let (part_anim_m, _) = eval_part_animations_matrix(&part_name, part_anims, t);
                let final_m = world_m.mul(part_anim_m);
                let flip_winding = matrix_has_negative_det(final_m);
                let mut world_verts = Vec::with_capacity(src_mesh.vertices.len());
                for v in &src_mesh.vertices {
                    let wp = final_m.transform_point(v.pos);
                    let wn = final_m.transform_normal(v.normal);
                    *bmin = bmin.min(wp);
                    *bmax = bmax.max(wp);
                    world_verts.push(Vertex3D {
                        pos: wp,
                        normal: wn,
                        uv: v.uv,
                    });
                }
                let indices = if flip_winding {
                    src_mesh
                        .indices
                        .iter()
                        .map(|&[a, b, c]| [a, c, b])
                        .collect()
                } else {
                    src_mesh.indices.clone()
                };
                *total_verts += world_verts.len();
                *total_tris += indices.len();
                out_meshes.push(WorldMesh {
                    name: part_name,
                    source_object_id: Some(node_name.to_string()),
                    vertices: world_verts,
                    indices,
                    material: part_mat,
                });
            }
        } else if let Some(ref raw) = base_mesh {
            if *total_tris + raw.indices.len() > MAX_3D_TRIANGLES {
                return Err(ZStudioError::SceneLimit {
                    message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                });
            }
            let mesh_name = if inst_idx == 0 {
                node_name.to_string()
            } else {
                format!("{node_name}_{inst_idx}")
            };
            let (part_anim_m, _) = eval_part_animations_matrix(&mesh_name, part_anims, t);
            let final_m = world_m.mul(part_anim_m);
            let flip_winding = matrix_has_negative_det(final_m);
            let mut world_verts = Vec::with_capacity(raw.vertices.len());
            for v in &raw.vertices {
                let wp = final_m.transform_point(v.pos);
                let wn = final_m.transform_normal(v.normal);
                *bmin = bmin.min(wp);
                *bmax = bmax.max(wp);
                world_verts.push(Vertex3D {
                    pos: wp,
                    normal: wn,
                    uv: v.uv,
                });
            }
            let indices = if flip_winding {
                raw.indices.iter().map(|&[a, b, c]| [a, c, b]).collect()
            } else {
                raw.indices.clone()
            };
            *total_verts += world_verts.len();
            *total_tris += indices.len();
            out_meshes.push(WorldMesh {
                name: mesh_name,
                source_object_id: Some(node_name.to_string()),
                vertices: world_verts,
                indices,
                material: inst_mat,
            });
        }

        for (c_idx, child) in obj.children.iter().enumerate() {
            flatten_object_recursive(
                child,
                world_m,
                t,
                part_anims,
                mixer,
                skeletons,
                cam_eye_hint,
                theme,
                depth + 1,
                &format!("{node_name}_c{c_idx}"),
                skip_materials,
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
                shadow_radius: 0.04,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.75, 0.35, 0.45).normalize(),
                color: Vec3::new(0.62, 0.76, 1.05),
                cast_shadow: false,
                shadow_radius: 0.04,
            },
            ResolvedLight::Directional {
                dir_to_light: Vec3::new(-0.15, 0.48, -0.88).normalize(),
                color: Vec3::new(1.05, 0.78, 0.66),
                cast_shadow: false,
                shadow_radius: 0.04,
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
                shadow_radius,
            } => ResolvedLight::Directional {
                dir_to_light: Vec3::from_array(*direction).scale(-1.0).normalize(),
                color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                cast_shadow: *cast_shadow,
                shadow_radius: shadow_radius.unwrap_or(0.04).clamp(0.0, 0.35),
            },
            Light3D::Point {
                position,
                color,
                intensity,
                distance,
                shadow_radius,
            } => ResolvedLight::Point {
                pos: Vec3::from_array(*position),
                color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                distance: distance.max(0.5),
                shadow_radius: shadow_radius.unwrap_or(0.05).clamp(0.0, 0.35),
            },
            Light3D::Spot {
                position,
                target,
                color,
                intensity,
                angle_deg,
                penumbra,
                shadow_radius,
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
                    shadow_radius: shadow_radius.unwrap_or(0.04).clamp(0.0, 0.35),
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
            Light3D::RectArea {
                position,
                target,
                width,
                height,
                color,
                intensity,
            } => {
                let pos = Vec3::from_array(*position);
                let tgt = Vec3::from_array(*target);
                let fwd = tgt.sub(pos).normalize();
                let ref_up = if fwd.y.abs() < 0.95 {
                    Vec3::UP
                } else {
                    Vec3::new(1.0, 0.0, 0.0)
                };
                let right = fwd.cross(ref_up).normalize().scale(width.abs().max(0.05) * 0.5);
                let up = right.normalize().cross(fwd).normalize().scale(height.abs().max(0.05) * 0.5);
                let corners = [
                    pos.sub(right).sub(up),
                    pos.add(right).sub(up),
                    pos.add(right).add(up),
                    pos.sub(right).add(up),
                ];
                ResolvedLight::RectArea {
                    corners,
                    color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
                }
            }
            Light3D::Ambient { color, intensity } => ResolvedLight::Ambient {
                color: resolve_linear_rgb(color, theme, Vec3::ONE).scale(intensity.max(0.0)),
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
    let mixer = evaluate_animation_mixer(&spec.clips, &spec.mixer_actions, time_sec as f32);
    let mut effective_spec = spec.clone();
    if let Some(fov) = mixer.camera.fov_deg {
        effective_spec.camera.fov_deg = fov;
    }
    if let Some(pos) = mixer.camera.position {
        effective_spec.camera.position = Some(pos.to_array());
    }
    if let Some(tgt) = mixer.camera.target {
        effective_spec.camera.target = Some(tgt.to_array());
    }
    let flattened = flatten_scene3d(&effective_spec, time_sec, theme)?;
    let env = PmremCubemap::build(&effective_spec.environment);
    let mut lights = resolve_lights(&effective_spec.lights, &env, theme);
    if !mixer.light_intensities.is_empty() {
        for (li, light) in lights.iter_mut().enumerate() {
            let key = format!("light_{li}");
            let scale_target = mixer
                .light_intensities
                .get(&key)
                .or_else(|| if li == 0 { mixer.light_intensities.get("key_light") } else { None });
            if let Some(&new_intensity) = scale_target {
                match light {
                    ResolvedLight::Directional { color, .. }
                    | ResolvedLight::Point { color, .. }
                    | ResolvedLight::Spot { color, .. }
                    | ResolvedLight::RectArea { color, .. }
                    | ResolvedLight::Ambient { color } => {
                        let cur = color.luminance().max(1e-4);
                        *color = color.scale(new_intensity / cur);
                    }
                    ResolvedLight::Hemisphere { sky, ground } => {
                        let cur = sky.luminance().max(1e-4);
                        let fac = new_intensity / cur;
                        *sky = sky.scale(fac);
                        *ground = ground.scale(fac);
                    }
                }
            }
        }
    }
    let spec = &effective_spec;

    let needs_bvh = matches!(spec.shading, ShadingMode3D::PathTrace)
        || spec.post.raytraced_shadows
        || spec.post.raytraced_reflections
        || spec.post.raytraced_ao;
    let bvh = needs_bvh.then(|| SceneBvh::build_with_clipping(&flattened.meshes, &spec.clipping_planes));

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

fn build_glb_mesh_extras(spec: &Scene3DSpec, flattened: &FlattenedScene3D) -> Vec<GlbMeshExtras> {
    let mut extras = Vec::with_capacity(flattened.meshes.len());
    for mesh in &flattened.meshes {
        let mut ex = GlbMeshExtras::default();
        let owner_obj = find_object_by_id(&spec.objects, &mesh.name).or_else(|| {
            mesh.source_object_id
                .as_deref()
                .and_then(|sid| find_object_by_id(&spec.objects, sid))
        });
        if let Some(obj) = owner_obj {
            if !obj.morph_targets.is_empty() {
                ex.morph_targets = obj.morph_targets.clone();
                ex.morph_weights = obj.morph_weights.clone();
            }
            if let Some(ref skel_name) = obj.skeleton
                && let Some(sk_idx) = spec.skeletons.iter().position(|s| s.name == *skel_name)
            {
                ex.skin_index = Some(sk_idx);
                let raw_ref = geometry::RawMesh {
                    vertices: mesh.vertices.clone(),
                    indices: mesh.indices.clone(),
                };
                ex.skin_influences = if obj.skin_weights.len() == mesh.vertices.len() {
                    obj.skin_weights.clone()
                } else {
                    compute_automatic_bone_weights(&raw_ref, &spec.skeletons[sk_idx])
                };
            }
        }
        extras.push(ex);
    }
    extras
}

pub fn export_scene3d_to_glb(
    spec: &Scene3DSpec,
    time_sec: f64,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let extras = build_glb_mesh_extras(spec, &flattened);
    write_full_scene_to_glb(&flattened, &[], &extras, &[], &spec.skeletons, &[])
}

/// Exports a cooked `BakedMaterialSet` directly onto a studio showcase primitive (`.glb` with
/// embedded BaseColor, glTF ORM, Tangent Normal, and optional Emissive textures — zero disk temp files).
pub fn export_baked_material_showcase_glb(
    baked: &BakedMaterialSet,
    primitive: &Primitive3D,
    uv_scale: f32,
    normal_scale: f32,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let mut raw = geometry::build_primitive_mesh(primitive);
    let uv_s = uv_scale.clamp(0.25, 16.0);
    if (uv_s - 1.0).abs() > 1e-4 {
        for v in &mut raw.vertices {
            v.uv = Vec2::new(v.uv.x * uv_s, v.uv.y * uv_s);
        }
    }

    let mut bmin = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut bmax = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for v in &raw.vertices {
        bmin = Vec3::new(bmin.x.min(v.pos.x), bmin.y.min(v.pos.y), bmin.z.min(v.pos.z));
        bmax = Vec3::new(bmax.x.max(v.pos.x), bmax.y.max(v.pos.y), bmax.z.max(v.pos.z));
    }
    if !bmin.x.is_finite() {
        bmin = Vec3::new(-1.0, -1.0, -1.0);
        bmax = Vec3::new(1.0, 1.0, 1.0);
    }

    let mut mat = resolve_material(
        &Material3D {
            color: "#ffffff".to_string(),
            metallic: 1.0,
            roughness: 1.0,
            normal_scale: normal_scale.clamp(0.0, 4.0),
            ..Default::default()
        },
        theme,
    );
    let orm = baked.pack_gltf_orm_texture();
    mat.base_color_map = Some(baked.base_color_with_opacity_texture());
    mat.normal_map = Some(baked.normal.to_texture2d());
    mat.metallic_roughness_map = Some(std::sync::Arc::clone(&orm));
    mat.ao_map = Some(orm);
    mat.height_map = Some(baked.height.to_texture2d());
    mat.emissive_map = baked.emissive.as_ref().map(|e| e.to_texture2d());

    let total_vertices = raw.vertices.len();
    let total_triangles = raw.indices.len();
    let mesh_name = if baked.name.trim().is_empty() {
        "material_showcase".to_string()
    } else {
        baked.name.clone()
    };
    let flattened = FlattenedScene3D {
        meshes: vec![WorldMesh {
            name: mesh_name,
            source_object_id: None,
            vertices: raw.vertices,
            indices: raw.indices,
            material: mat,
        }],
        bounds_min: bmin,
        bounds_max: bmax,
        total_vertices,
        total_triangles,
    };
    write_full_scene_to_glb(&flattened, &[], &[GlbMeshExtras::default()], &[], &[], &[])
}

fn find_object_by_id<'a>(objects: &'a [Object3D], id: &str) -> Option<&'a Object3D> {
    for obj in objects {
        if obj.id.as_deref() == Some(id) {
            return Some(obj);
        }
        if let Some(found) = find_object_by_id(&obj.children, id) {
            return Some(found);
        }
    }
    None
}

struct RestPartRecord {
    name: String,
    source_object_id: Option<String>,
    raw: geometry::RawMesh,
    material: ResolvedMaterial3D,
    anchor_pivot: Vec3,
}

#[allow(clippy::too_many_arguments)]
fn collect_rest_parts_recursive(
    obj: &Object3D,
    part_anims: &[PartAnimation3D],
    theme: &DocumentTheme,
    depth: usize,
    fallback_name: &str,
    out_parts: &mut Vec<RestPartRecord>,
    imported_counts: &mut std::collections::HashMap<usize, usize>,
    total_tris: &mut usize,
) -> ZStudioResult<()> {
    if !obj.visible {
        return Ok(());
    }
    if depth > MAX_3D_DEPTH {
        return Err(ZStudioError::SceneLimit {
            message: format!("3D object hierarchy depth exceeded {MAX_3D_DEPTH}"),
        });
    }
    let inst_count = if let Some(lp) = &obj.pattern_linear {
        usize::from(lp.count.clamp(1, MAX_3D_PATTERN_COPIES))
    } else if let Some(rp) = &obj.pattern_radial {
        usize::from(rp.count.clamp(1, MAX_3D_PATTERN_COPIES))
    } else {
        1
    };
    let mut mat = resolve_material(&obj.material, theme);
    let node_name = obj.id.as_deref().unwrap_or(fallback_name);

    let imported_glb_parts = match &obj.geometry {
        Some(Primitive3D::ImportMesh {
            format: Export3DFormat::Glb,
            data_base64: Some(b64),
            ..
        }) => {
            let raw = decode_base64_bytes(b64);
            let parsed = import_glb_scene_parts(&raw).ok().filter(|p| !p.is_empty());
            if let Some(ref p) = parsed {
                imported_counts.insert(std::ptr::from_ref(obj) as usize, p.len());
            }
            parsed
        }
        _ => None,
    };
    let base_mesh = if imported_glb_parts.is_some() {
        None
    } else {
        obj.geometry.as_ref().map(|g| {
            let mut built = build_primitive_mesh(g);
            if let Some(ref stack) = obj.texture_stack
                && !stack.layers.is_empty()
                && let Ok((baked_set, eff_mesh)) = compose_texture_stack(&built, None, None, stack)
            {
                built = eff_mesh;
                apply_baked_material_set_to_resolved(&baked_set, &mut mat);
            }
            built
        })
    };

    for inst_idx in 0..inst_count {
        if let Some(ref parts) = imported_glb_parts {
            for (p_idx, part) in parts.iter().enumerate() {
                if *total_tris + part.mesh.indices.len() > MAX_3D_TRIANGLES {
                    return Err(ZStudioError::SceneLimit {
                        message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                    });
                }
                let part_name = if inst_idx == 0 {
                    part.name.clone()
                } else {
                    format!("{}_{}_{}", part.name, inst_idx, p_idx)
                };
                let (_, pa_pivot) = eval_part_animations_matrix(&part_name, part_anims, 0.0);
                let anchor = if pa_pivot.len_sq() > 1e-10 {
                    pa_pivot
                } else {
                    Vec3::from_array(obj.pivot)
                };
                *total_tris += part.mesh.indices.len();
                out_parts.push(RestPartRecord {
                    name: part_name,
                    source_object_id: Some(node_name.to_string()),
                    raw: part.mesh.clone(),
                    material: part.material.clone().unwrap_or_else(|| mat.clone()),
                    anchor_pivot: anchor,
                });
            }
        } else if let Some(ref raw) = base_mesh {
            if *total_tris + raw.indices.len() > MAX_3D_TRIANGLES {
                return Err(ZStudioError::SceneLimit {
                    message: format!("3D scene triangle count exceeded {MAX_3D_TRIANGLES}"),
                });
            }
            let mesh_name = if inst_idx == 0 {
                node_name.to_string()
            } else {
                format!("{node_name}_{inst_idx}")
            };
            let (_, pa_pivot) = eval_part_animations_matrix(&mesh_name, part_anims, 0.0);
            let anchor = if pa_pivot.len_sq() > 1e-10 {
                pa_pivot
            } else {
                Vec3::from_array(obj.pivot)
            };
            *total_tris += raw.indices.len();
            out_parts.push(RestPartRecord {
                name: mesh_name,
                source_object_id: Some(node_name.to_string()),
                raw: raw.clone(),
                material: mat.clone(),
                anchor_pivot: anchor,
            });
        }
        for (c_idx, child) in obj.children.iter().enumerate() {
            collect_rest_parts_recursive(
                child,
                part_anims,
                theme,
                depth + 1,
                &format!("{node_name}_c{c_idx}"),
                out_parts,
                imported_counts,
                total_tris,
            )?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn sample_part_transforms_recursive(
    obj: &Object3D,
    parent_xform: Mat4,
    t: f32,
    part_anims: &[PartAnimation3D],
    imported_counts: &std::collections::HashMap<usize, usize>,
    depth: usize,
    fallback_name: &str,
    part_names: &[String],
    cursor: &mut usize,
    out_mats: &mut Vec<Mat4>,
) {
    if !obj.visible || depth > MAX_3D_DEPTH {
        return;
    }
    let base_local = eval_trs_matrix_at(
        obj.position,
        obj.rotation_deg,
        obj.scale,
        obj.pivot,
        obj.spin_deg_per_sec,
        obj.bob_amp,
        obj.bob_freq,
        obj.bob_phase,
        obj.sway_deg,
        obj.sway_freq,
        &obj.keyframes,
        obj.loop_mode,
        None,
        t,
    );
    let mut instances = Vec::new();
    if let Some(lp) = &obj.pattern_linear {
        let count = lp.count.clamp(1, MAX_3D_PATTERN_COPIES);
        let step = Vec3::from_array(lp.step);
        for k in 0..count {
            instances.push(parent_xform.mul(Mat4::from_translation(step.scale(f32::from(k)))).mul(base_local));
        }
    } else if let Some(rp) = &obj.pattern_radial {
        let count = rp.count.clamp(1, MAX_3D_PATTERN_COPIES);
        for k in 0..count {
            let angle = (f32::from(k) / f32::from(count)) * TAU;
            let (rot_m, offset_v) = match rp.axis {
                Axis3D::X => (Mat4::from_rot_x(angle), Vec3::new(0.0, rp.radius * angle.cos(), rp.radius * angle.sin())),
                Axis3D::Y => (Mat4::from_rot_y(angle), Vec3::new(rp.radius * angle.cos(), 0.0, rp.radius * angle.sin())),
                Axis3D::Z => (Mat4::from_rot_z(angle), Vec3::new(rp.radius * angle.cos(), rp.radius * angle.sin(), 0.0)),
            };
            instances.push(parent_xform.mul(Mat4::from_translation(offset_v)).mul(rot_m).mul(base_local));
        }
    } else {
        instances.push(parent_xform.mul(base_local));
    }

    let node_name = obj.id.as_deref().unwrap_or(fallback_name);
    let imported_count = imported_counts
        .get(&(std::ptr::from_ref(obj) as usize))
        .copied();

    for world_m in instances {
        if let Some(p_count) = imported_count {
            for _ in 0..p_count {
                if let Some(pname) = part_names.get(*cursor) {
                    let (pa_m, _) = eval_part_animations_matrix(pname, part_anims, t);
                    out_mats.push(world_m.mul(pa_m));
                    *cursor += 1;
                }
            }
        } else if obj.geometry.is_some()
            && let Some(pname) = part_names.get(*cursor)
        {
            let (pa_m, _) = eval_part_animations_matrix(pname, part_anims, t);
            out_mats.push(world_m.mul(pa_m));
            *cursor += 1;
        }
        for (c_idx, child) in obj.children.iter().enumerate() {
            sample_part_transforms_recursive(
                child,
                world_m,
                t,
                part_anims,
                imported_counts,
                depth + 1,
                &format!("{node_name}_c{c_idx}"),
                part_names,
                cursor,
                out_mats,
            );
        }
    }
}

/// Exports a 3D scene to glTF 2.0 Binary (`.glb`), automatically embedding standard glTF 2.0
/// `animations[]` TRS tracks whenever the scene contains keyframes, oscillation, or `part_animations`.
pub fn export_animated_scene3d_to_glb(
    spec: &Scene3DSpec,
    duration_sec: f64,
    fps: u16,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    if !spec.has_animations() || duration_sec <= 0.05 {
        return export_scene3d_to_glb(spec, 0.0, theme);
    }

    let mut rest_parts = Vec::new();
    let mut imported_counts = std::collections::HashMap::new();
    let mut total_tris = 0usize;
    for (idx, obj) in spec.objects.iter().enumerate() {
        collect_rest_parts_recursive(
            obj,
            &spec.part_animations,
            theme,
            0,
            &format!("obj_{idx}"),
            &mut rest_parts,
            &mut imported_counts,
            &mut total_tris,
        )?;
    }
    if rest_parts.is_empty() {
        return export_scene3d_to_glb(spec, 0.0, theme);
    }

    let eff_fps = fps.clamp(12, 30);
    let dur = (duration_sec as f32).clamp(0.25, 30.0);
    let n_steps = ((dur * f32::from(eff_fps)).round() as usize).clamp(4, 240);
    let sample_times: Vec<f32> = (0..=n_steps)
        .map(|k| dur * (k as f32) / (n_steps as f32))
        .collect();
    let part_names: Vec<String> = rest_parts.iter().map(|p| p.name.clone()).collect();

    // Sample world transform matrices per part across timeline without re-building any meshes.
    let mut per_time_mats: Vec<Vec<Mat4>> = Vec::with_capacity(sample_times.len());
    for &t in &sample_times {
        let mut cursor = 0usize;
        let mut mats = Vec::with_capacity(rest_parts.len());
        for (idx, obj) in spec.objects.iter().enumerate() {
            sample_part_transforms_recursive(
                obj,
                Mat4::IDENTITY,
                t,
                &spec.part_animations,
                &imported_counts,
                0,
                &format!("obj_{idx}"),
                &part_names,
                &mut cursor,
                &mut mats,
            );
        }
        per_time_mats.push(mats);
    }

    // Compute rest-pose bounds of each part (transformed by m0) for hierarchical `PartGroup3D` resolution
    let rest_part_bounds: Vec<(Vec3, Vec3)> = rest_parts
        .iter()
        .enumerate()
        .map(|(pi, part)| {
            let m0 = per_time_mats
                .first()
                .and_then(|row| row.get(pi))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for v in &part.raw.vertices {
                let wp = m0.transform_point(v.pos);
                mn = mn.min(wp);
                mx = mx.max(wp);
            }
            (mn, mx)
        })
        .collect();
    let mesh_bounds_ref: Vec<(&str, Vec3, Vec3)> = rest_parts
        .iter()
        .zip(rest_part_bounds.iter())
        .map(|(p, &(mn, mx))| (p.name.as_str(), mn, mx))
        .collect();
    let (resolved_groups, group_topo, mesh_owners) =
        resolve_part_groups(&spec.part_groups, &mesh_bounds_ref);

    // Sample hierarchical `PartGroup3D` local TRS across timeline and emit glTF Empty pivot nodes
    let mut rig_groups: Vec<GlbExportRigGroup> = Vec::with_capacity(resolved_groups.len());
    let mut tracks: Vec<GlbNodeTrack> = Vec::new();
    let mut group_world_deltas_t0: Vec<Mat4> = Vec::new();
    if !resolved_groups.is_empty() {
        let mut group_trs_per_t: Vec<Vec<(Vec3, [f32; 4], Vec3)>> =
            Vec::with_capacity(sample_times.len());
        for (ti, &t) in sample_times.iter().enumerate() {
            let mixer_t = evaluate_animation_mixer(&spec.clips, &spec.mixer_actions, t);
            let (wd, ltrs) = eval_part_groups_at(&resolved_groups, &group_topo, &mixer_t, t);
            if ti == 0 {
                group_world_deltas_t0 = wd;
            }
            group_trs_per_t.push(ltrs);
        }
        for (gi, rg) in resolved_groups.iter().enumerate() {
            let (t0, q0, s0) = group_trs_per_t[0][gi];
            rig_groups.push(GlbExportRigGroup {
                name: rg.group.name.clone(),
                parent_group: rg.parent_idx,
                member_mesh_indices: rg.member_mesh_indices.clone(),
                rest_trs: GlbNodeRestTrs {
                    translation: t0.to_array(),
                    rotation: q0,
                    scale: s0.to_array(),
                },
            });
            let is_group_moving = group_trs_per_t.iter().skip(1).any(|row| {
                let (tk, qk, sk) = row[gi];
                tk.sub(t0).len_sq() > 1e-8
                    || sk.sub(s0).len_sq() > 1e-8
                    || (qk[0] - q0[0]).abs() > 1e-4
                    || (qk[1] - q0[1]).abs() > 1e-4
                    || (qk[2] - q0[2]).abs() > 1e-4
                    || (qk[3] - q0[3]).abs() > 1e-4
            });
            if is_group_moving {
                let mut translations = Vec::with_capacity(sample_times.len());
                let mut rotations = Vec::with_capacity(sample_times.len());
                let mut scales = Vec::with_capacity(sample_times.len());
                let mut emit_scale = false;
                let mut prev_q = q0;
                for row in &group_trs_per_t {
                    let (tk, mut qk, sk) = row[gi];
                    let dot = qk[0] * prev_q[0]
                        + qk[1] * prev_q[1]
                        + qk[2] * prev_q[2]
                        + qk[3] * prev_q[3];
                    if dot < 0.0 {
                        qk = [-qk[0], -qk[1], -qk[2], -qk[3]];
                    }
                    prev_q = qk;
                    if (sk.x - 1.0).abs() > 1e-4
                        || (sk.y - 1.0).abs() > 1e-4
                        || (sk.z - 1.0).abs() > 1e-4
                    {
                        emit_scale = true;
                    }
                    translations.push(tk.to_array());
                    rotations.push(qk);
                    scales.push(sk.to_array());
                }
                tracks.push(GlbNodeTrack {
                    target: GlbTrackTarget::RigGroup(gi),
                    translations,
                    rotations,
                    scales,
                    emit_scale,
                    morph_weights: Vec::new(),
                });
            }
        }
    }

    let mut meshes = Vec::with_capacity(rest_parts.len());
    let mut rest_trs: Vec<Option<GlbNodeRestTrs>> = Vec::with_capacity(rest_parts.len());
    let mut total_verts = 0usize;
    let mut total_mesh_tris = 0usize;
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);

    for (pi, part) in rest_parts.into_iter().enumerate() {
        let m0 = per_time_mats
            .first()
            .and_then(|row| row.get(pi))
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        let is_moving = per_time_mats.iter().skip(1).any(|row| {
            row.get(pi).is_some_and(|mk| {
                (0..4).any(|c| (0..4).any(|r| (mk.m[c][r] - m0.m[c][r]).abs() > 1e-4))
            })
        });
        let owner_group = mesh_owners.get(pi).copied().flatten();
        let group_pivot = owner_group.map(|gi| resolved_groups[gi].pivot);
        let group_delta_0 = owner_group
            .and_then(|gi| group_world_deltas_t0.get(gi).copied())
            .unwrap_or(Mat4::IDENTITY);

        let mut out_verts = Vec::with_capacity(part.raw.vertices.len());
        if is_moving {
            let pivot = part.anchor_pivot;
            let pivot_t = Mat4::from_translation(pivot);
            let inv_group_p = group_pivot
                .map(|gp| Mat4::from_translation(gp.scale(-1.0)))
                .unwrap_or(Mat4::IDENTITY);
            for v in &part.raw.vertices {
                let wp0 = group_delta_0.transform_point(m0.transform_point(v.pos));
                bmin = bmin.min(wp0);
                bmax = bmax.max(wp0);
                out_verts.push(Vertex3D {
                    pos: v.pos.sub(pivot),
                    normal: v.normal,
                    uv: v.uv,
                });
            }
            let (t0, q0, s0) = inv_group_p.mul(m0).mul(pivot_t).decompose_trs();
            let node_idx = meshes.len();
            rest_trs.push(Some(GlbNodeRestTrs {
                translation: t0.to_array(),
                rotation: q0,
                scale: s0.to_array(),
            }));

            let mut translations = Vec::with_capacity(sample_times.len());
            let mut rotations = Vec::with_capacity(sample_times.len());
            let mut scales = Vec::with_capacity(sample_times.len());
            let mut emit_scale = false;
            let mut prev_q = q0;
            for row in &per_time_mats {
                let mk = row.get(pi).copied().unwrap_or(m0);
                let (tk, mut qk, sk) = inv_group_p.mul(mk).mul(pivot_t).decompose_trs();
                // Hemisphere continuity keeps quaternion SLERP on the shortest arc.
                let dot =
                    qk[0] * prev_q[0] + qk[1] * prev_q[1] + qk[2] * prev_q[2] + qk[3] * prev_q[3];
                if dot < 0.0 {
                    qk = [-qk[0], -qk[1], -qk[2], -qk[3]];
                }
                prev_q = qk;
                if (sk.x - 1.0).abs() > 1e-4
                    || (sk.y - 1.0).abs() > 1e-4
                    || (sk.z - 1.0).abs() > 1e-4
                {
                    emit_scale = true;
                }
                translations.push(tk.to_array());
                rotations.push(qk);
                scales.push(sk.to_array());
            }
            tracks.push(GlbNodeTrack {
                target: GlbTrackTarget::Mesh(node_idx),
                translations,
                rotations,
                scales,
                emit_scale,
                morph_weights: Vec::new(),
            });
        } else {
            let flip_winding = matrix_has_negative_det(m0);
            let local_shift = group_pivot.unwrap_or(Vec3::ZERO);
            for v in &part.raw.vertices {
                let wp = m0.transform_point(v.pos);
                let wn = m0.transform_normal(v.normal);
                let posed_wp = group_delta_0.transform_point(wp);
                bmin = bmin.min(posed_wp);
                bmax = bmax.max(posed_wp);
                out_verts.push(Vertex3D {
                    pos: wp.sub(local_shift),
                    normal: wn,
                    uv: v.uv,
                });
            }
            rest_trs.push(None);
            let indices = if flip_winding {
                part.raw.indices.iter().map(|&[a, b, c]| [a, c, b]).collect()
            } else {
                part.raw.indices
            };
            total_verts += out_verts.len();
            total_mesh_tris += indices.len();
            meshes.push(WorldMesh {
                name: part.name,
                source_object_id: part.source_object_id,
                vertices: out_verts,
                indices,
                material: part.material,
            });
            continue;
        }

        total_verts += out_verts.len();
        total_mesh_tris += part.raw.indices.len();
        meshes.push(WorldMesh {
            name: part.name,
            source_object_id: part.source_object_id,
            vertices: out_verts,
            indices: part.raw.indices,
            material: part.material,
        });
    }

    // Export animated skeleton joint tracks (including solved FABRIK IK chains!) to glTF `animations[]`
    for (sk_idx, skel) in spec.skeletons.iter().enumerate() {
        let b_count = skel.bones.len().min(constants::MAX_3D_BONES);
        if b_count == 0 {
            continue;
        }
        let has_skel_anim = skel.bones.iter().any(|b| !b.keyframes.is_empty())
            || skel.ik_chains.iter().any(|c| !c.target_keyframes.is_empty());
        if !has_skel_anim {
            continue;
        }
        let sampled_bones: Vec<Vec<(Vec3, [f32; 4], Vec3)>> = sample_times
            .iter()
            .map(|&t| {
                let mixer_t = evaluate_animation_mixer(&spec.clips, &spec.mixer_actions, t);
                evaluate_skeleton_local_poses(skel, &mixer_t, t)
            })
            .collect();
        for bi in 0..b_count {
            let (t0, q0, s0) = sampled_bones[0][bi];
            let rest_p = Vec3::from_array(skel.bones[bi].rest_position);
            let rest_q = Mat4::euler_deg_to_quat(Vec3::from_array(skel.bones[bi].rest_rotation_deg));
            let bone_moves = sampled_bones.iter().any(|row| {
                let (tk, qk, sk) = row[bi];
                tk.sub(rest_p).len_sq() > 1e-8
                    || sk.sub(Vec3::from_array(skel.bones[bi].rest_scale)).len_sq() > 1e-8
                    || (qk[0] - rest_q[0]).abs() > 1e-4
                    || (qk[1] - rest_q[1]).abs() > 1e-4
                    || (qk[2] - rest_q[2]).abs() > 1e-4
                    || (qk[3] - rest_q[3]).abs() > 1e-4
            });
            if !bone_moves {
                continue;
            }
            let mut translations = Vec::with_capacity(sample_times.len());
            let mut rotations = Vec::with_capacity(sample_times.len());
            let mut scales = Vec::with_capacity(sample_times.len());
            let mut emit_scale = false;
            let mut prev_q = q0;
            for row in &sampled_bones {
                let (tk, mut qk, sk) = row[bi];
                let dot = qk[0] * prev_q[0]
                    + qk[1] * prev_q[1]
                    + qk[2] * prev_q[2]
                    + qk[3] * prev_q[3];
                if dot < 0.0 {
                    qk = [-qk[0], -qk[1], -qk[2], -qk[3]];
                }
                prev_q = qk;
                if (sk.x - 1.0).abs() > 1e-4
                    || (sk.y - 1.0).abs() > 1e-4
                    || (sk.z - 1.0).abs() > 1e-4
                {
                    emit_scale = true;
                }
                translations.push(tk.to_array());
                rotations.push(qk);
                scales.push(sk.to_array());
            }
            let _ = (t0, s0);
            tracks.push(GlbNodeTrack {
                target: GlbTrackTarget::SkeletonJoint {
                    skeleton_index: sk_idx,
                    bone_index: bi,
                },
                translations,
                rotations,
                scales,
                emit_scale,
                morph_weights: Vec::new(),
            });
        }
    }

    if !bmin.x.is_finite() {
        bmin = Vec3::splat(-1.0);
        bmax = Vec3::splat(1.0);
    }
    let flattened = FlattenedScene3D {
        meshes,
        bounds_min: bmin,
        bounds_max: bmax,
        total_vertices: total_verts,
        total_triangles: total_mesh_tris,
    };
    let mut export_clips = Vec::new();
    if sample_times.len() >= 2 && !tracks.is_empty() {
        export_clips.push(GlbExportClip {
            name: "StudioAnimation".into(),
            sample_times,
            tracks,
        });
    }
    for clip in &spec.clips {
        let c_dur = clip.effective_duration().clamp(0.1, 30.0);
        let c_steps = ((c_dur * f32::from(eff_fps)).round() as usize).clamp(4, 120);
        let c_times: Vec<f32> = (0..=c_steps)
            .map(|k| c_dur * (k as f32) / (c_steps as f32))
            .collect();
        let single_act = [MixerAction3D {
            clip_name: clip.name.clone(),
            weight: 1.0,
            time_scale: 1.0,
            time_offset_sec: 0.0,
            start_sec: 0.0,
            fade_in_sec: 0.0,
            fade_out_sec: 0.0,
            end_sec: None,
            enabled: true,
        }];
        let mut c_tracks = Vec::new();
        // Match clip targets against both mesh nodes and `PartGroup3D` rig pivot nodes
        let clip_targets: Vec<(String, GlbTrackTarget, Vec3)> = flattened
            .meshes
            .iter()
            .enumerate()
            .map(|(mi, m)| (m.name.clone(), GlbTrackTarget::Mesh(mi), Vec3::ZERO))
            .chain(resolved_groups.iter().enumerate().map(|(gi, rg)| {
                (
                    rg.group.name.clone(),
                    GlbTrackTarget::RigGroup(gi),
                    rg.local_rest_offset,
                )
            }))
            .collect();
        for (target_name, glb_target, base_offset) in clip_targets {
            let has_tr = clip.tracks.iter().any(|tr| tr.target == target_name);
            if !has_tr {
                continue;
            }
            let mut tr_pos = Vec::with_capacity(c_times.len());
            let mut tr_rot = Vec::with_capacity(c_times.len());
            let mut tr_scl = Vec::with_capacity(c_times.len());
            let mut tr_mw = Vec::with_capacity(c_times.len());
            let mut any_scale = false;
            let mut any_mw = false;
            for &ct in &c_times {
                let mf = evaluate_animation_mixer(std::slice::from_ref(clip), &single_act, ct);
                let ov = mf.transforms.get(&target_name);
                let p = base_offset.add(ov.and_then(|o| o.translation).unwrap_or(Vec3::ZERO));
                let q = ov.and_then(|o| o.rotation_quat).unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let s = ov.and_then(|o| o.scale).unwrap_or(Vec3::ONE);
                if (s.x - 1.0).abs() > 1e-4 || (s.y - 1.0).abs() > 1e-4 || (s.z - 1.0).abs() > 1e-4 {
                    any_scale = true;
                }
                tr_pos.push(p.to_array());
                tr_rot.push(q);
                tr_scl.push(s.to_array());
                if let Some(mw) = mf.morph_weights.get(&target_name) {
                    any_mw = true;
                    tr_mw.push(mw.clone());
                } else {
                    tr_mw.push(Vec::new());
                }
            }
            c_tracks.push(GlbNodeTrack {
                target: glb_target,
                translations: tr_pos,
                rotations: tr_rot,
                scales: tr_scl,
                emit_scale: any_scale,
                morph_weights: if any_mw { tr_mw } else { Vec::new() },
            });
        }
        if !c_tracks.is_empty() {
            export_clips.push(GlbExportClip {
                name: clip.name.clone(),
                sample_times: c_times,
                tracks: c_tracks,
            });
        }
    }
    let extras = build_glb_mesh_extras(spec, &flattened);
    write_full_scene_to_glb(
        &flattened,
        &rest_trs,
        &extras,
        &rig_groups,
        &spec.skeletons,
        &export_clips,
    )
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

pub fn export_scene3d_to_3mf(
    spec: &Scene3DSpec,
    time_sec: f64,
    unit_scale_mm: f32,
    theme: &DocumentTheme,
) -> ZStudioResult<(Vec<u8>, Scene3DStats, DfmPrintReport)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    let dfm = audit_3d_print_dfm(&flattened, unit_scale_mm);
    let (bytes, stats) = write_scene_to_3mf(&flattened, unit_scale_mm)?;
    Ok((bytes, stats, dfm))
}

pub fn export_scene3d_to_step(
    spec: &Scene3DSpec,
    time_sec: f64,
    model_name: &str,
    unit_scale_mm: f32,
    theme: &DocumentTheme,
) -> ZStudioResult<(String, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    write_scene_to_step(&flattened, model_name, unit_scale_mm)
}

pub fn export_scene3d_to_blueprint_svg(
    spec: &Scene3DSpec,
    time_sec: f64,
    title: &str,
    theme: &DocumentTheme,
) -> ZStudioResult<(String, Scene3DStats)> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    Ok(write_blueprint_svg(&flattened, title, theme))
}

pub fn audit_scene3d_dfm(
    spec: &Scene3DSpec,
    time_sec: f64,
    unit_scale_mm: f32,
    theme: &DocumentTheme,
) -> ZStudioResult<DfmPrintReport> {
    let flattened = flatten_scene3d(spec, time_sec, theme)?;
    Ok(audit_3d_print_dfm(&flattened, unit_scale_mm))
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
fn default_clearcoat_rough() -> f32 {
    DEFAULT_CLEARCOAT_ROUGHNESS
}
fn default_spec_intensity() -> f32 {
    DEFAULT_SPECULAR_INTENSITY
}
fn default_rect_light_size() -> f32 {
    2.5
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
fn default_nurbs_deg() -> u8 {
    3
}
fn default_thread_minor() -> f32 {
    0.4
}
fn default_thread_major() -> f32 {
    0.5
}
fn default_thread_pitch() -> f32 {
    0.18
}
fn default_thread_turns() -> f32 {
    4.0
}
fn default_thread_segs() -> u16 {
    24
}

#[inline]
fn matrix_has_negative_det(m: Mat4) -> bool {
    let c0 = Vec3::new(m.m[0][0], m.m[0][1], m.m[0][2]);
    let c1 = Vec3::new(m.m[1][0], m.m[1][1], m.m[1][2]);
    let c2 = Vec3::new(m.m[2][0], m.m[2][1], m.m[2][2]);
    c0.cross(c1).dot(c2) < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_zcraft::constants::resolve_theme;

    fn mesh_signed_volume(mesh: &geometry::RawMesh) -> f32 {
        let mut vol6 = 0.0_f32;
        for &[i0, i1, i2] in &mesh.indices {
            let a = mesh.vertices[i0 as usize].pos;
            let b = mesh.vertices[i1 as usize].pos;
            let c = mesh.vertices[i2 as usize].pos;
            vol6 += a.dot(b.cross(c));
        }
        vol6 / 6.0
    }

    fn mesh_normal_agreement(mesh: &geometry::RawMesh) -> f32 {
        let mut agree = 0usize;
        let mut total = 0usize;
        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0 as usize];
            let v1 = mesh.vertices[i1 as usize];
            let v2 = mesh.vertices[i2 as usize];
            let gn = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos));
            if gn.len_sq() < 1e-10 {
                continue;
            }
            let avg_vn = v0.normal.add(v1.normal).add(v2.normal);
            if gn.dot(avg_vn) > 0.0 {
                agree += 1;
            }
            total += 1;
        }
        if total == 0 {
            1.0
        } else {
            (agree as f32) / (total as f32)
        }
    }

    #[test]
    fn all_closed_primitives_have_positive_outward_winding() {
        let prims: Vec<(&str, Primitive3D)> = vec![
            ("box", Primitive3D::Box { size: [1.2, 0.8, 0.6], bevel: 0.0 }),
            ("rounded_box", Primitive3D::Box { size: [1.2, 0.8, 0.6], bevel: 0.12 }),
            ("sphere", Primitive3D::Sphere { radius: 0.8, segments: 24, rings: 16 }),
            ("icosphere", Primitive3D::Icosphere { radius: 0.8, subdivisions: 2 }),
            ("cylinder", Primitive3D::Cylinder { radius_top: 0.5, radius_bottom: 0.5, height: 1.2, segments: 24, open_ended: false }),
            ("cone", Primitive3D::Cone { radius: 0.6, height: 1.2, segments: 24 }),
            ("capsule", Primitive3D::Capsule { radius: 0.35, length: 0.8, segments: 20, rings: 8 }),
            ("torus", Primitive3D::Torus { major_radius: 1.0, minor_radius: 0.3, radial_segments: 16, tubular_segments: 24 }),
            (
                "extrude2d",
                Primitive3D::Extrude2d {
                    points: vec![[-1.0, -0.5], [1.0, -0.5], [1.0, 0.5], [-1.0, 0.5]],
                    holes: Vec::new(),
                    svg_path: None,
                    depth: 0.2,
                    bevel: 0.02,
                },
            ),
            ("gear_solid", Primitive3D::Gear { teeth: 10, module: 0.14, thickness: 0.25, bore_radius: 0.0 }),
            ("gear_bored", Primitive3D::Gear { teeth: 10, module: 0.14, thickness: 0.25, bore_radius: 0.25 }),
            (
                "tube_closed",
                Primitive3D::Tube {
                    path: vec![[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
                    radius: 0.18,
                    tubular_segments: 24,
                    radial_segments: 12,
                    closed: true,
                },
            ),
        ];

        for (label, prim) in prims {
            let mesh = build_primitive_mesh(&prim);
            let vol = mesh_signed_volume(&mesh);
            let agreement = mesh_normal_agreement(&mesh);
            assert!(
                vol > 0.0,
                "primitive `{label}` has inverted inward winding (signed volume = {vol})"
            );
            assert!(
                agreement > 0.95,
                "primitive `{label}` face winding disagrees with vertex normals ({agreement:.2})"
            );
        }
    }

    #[test]
    fn closed_orange_extrude2d_glb_renders_vivid_orange_not_white_blowout() {
        let theme = resolve_theme(None);
        let wing_spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("monarch-wing".into()),
                geometry: Some(Primitive3D::Extrude2d {
                    points: vec![[-2.0, -1.2], [2.0, -1.2], [2.0, 1.2], [-2.0, 1.2]],
                    holes: Vec::new(),
                    svg_path: None,
                    depth: 0.12,
                    bevel: 0.0,
                }),
                material: Material3D {
                    color: "#f2550a".into(),
                    metallic: 0.0,
                    roughness: 0.52,
                    double_sided: false,
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };

        let (glb_bytes, stats) = export_scene3d_to_glb(&wing_spec, 0.0, theme).unwrap();
        assert_eq!(stats.mesh_count, 1);

        // Encode GLB as base64 and re-import via `ImportMesh` with exact session camera `[0, -3, 8]`
        const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::with_capacity(glb_bytes.len().div_ceil(3) * 4);
        for chunk in glb_bytes.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
            let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
            let n = (b0 << 16) | (b1 << 8) | b2;
            b64.push(B64[((n >> 18) & 63) as usize] as char);
            b64.push(B64[((n >> 12) & 63) as usize] as char);
            b64.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
            b64.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
        }

        let render_spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("imported".into()),
                geometry: Some(Primitive3D::ImportMesh {
                    format: Export3DFormat::Glb,
                    data_base64: Some(b64),
                    text_data: None,
                }),
                ..Default::default()
            }],
            camera: Camera3DSpec {
                position: Some([0.0, -3.0, 8.0]),
                target: Some([0.0, 0.0, 0.0]),
                fov_deg: 43.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let (rgba, _) = render_scene3d_to_rgba8(&render_spec, 160, 120, 0.0, theme).unwrap();
        let center_idx = (60 * 160 + 80) * 4;
        let (r, g, b) = (rgba[center_idx], rgba[center_idx + 1], rgba[center_idx + 2]);
        assert!(
            r > 150 && r.saturating_sub(b) > 75 && r > g,
            "expected vivid orange front-face render, got RGB=({r}, {g}, {b}) (inverted backface white blowout!)"
        );
    }

    #[test]
    fn decompose_trs_round_trips_quaternions_across_angles() {
        let cases = [
            ([1.2, -0.5, 3.0], [25.0, -40.0, 15.0], [1.0, 1.0, 1.0]),
            ([0.0, 0.0, 0.0], [180.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            ([-2.0, 1.0, 0.5], [0.0, 180.0, 0.0], [1.5, 1.5, 1.5]),
            ([0.3, 0.7, -1.1], [90.0, 45.0, 135.0], [0.8, 1.2, 1.0]),
        ];
        for (pos, rot, scl) in cases {
            let m = Mat4::from_trs(
                Vec3::from_array(pos),
                Vec3::from_array(rot),
                Vec3::from_array(scl),
            );
            let (t, q, s) = m.decompose_trs();
            let recon = Mat4::from_translation(t)
                .mul(Mat4::from_quat(q))
                .mul(Mat4::from_scale(s));
            for col in 0..4 {
                for row in 0..4 {
                    assert!(
                        (m.m[col][row] - recon.m[col][row]).abs() < 1e-4,
                        "TRS round-trip mismatch at [{col}][{row}]: {} vs {}",
                        m.m[col][row],
                        recon.m[col][row]
                    );
                }
            }
        }
    }

    #[test]
    fn part_animations_and_keyframes_export_valid_gltf_animations() {
        let theme = resolve_theme(None);
        let spec = Scene3DSpec {
            objects: vec![
                Object3D {
                    id: Some("right-forewing".into()),
                    geometry: Some(Primitive3D::Box { size: [1.6, 0.8, 0.06], bevel: 0.0 }),
                    position: [0.9, 0.0, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("left-forewing".into()),
                    geometry: Some(Primitive3D::Box { size: [1.6, 0.8, 0.06], bevel: 0.0 }),
                    position: [-0.9, 0.0, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("thorax".into()),
                    geometry: Some(Primitive3D::Sphere { radius: 0.25, segments: 12, rings: 8 }),
                    ..Default::default()
                },
            ],
            part_animations: vec![
                PartAnimation3D {
                    target: "right-".into(),
                    match_mode: PartMatchMode3D::Prefix,
                    pivot: [0.1, 0.0, 0.0],
                    position: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    spin_deg_per_sec: [0.0, 0.0, 0.0],
                    bob_amp: 0.0,
                    bob_freq: 1.0,
                    bob_phase: 0.0,
                    sway_deg: [0.0, 45.0, 0.0],
                    sway_freq: 2.0,
                    keyframes: Vec::new(),
                    loop_mode: LoopMode3D::Loop,
                },
                PartAnimation3D {
                    target: "".into(),
                    match_mode: PartMatchMode3D::Contains,
                    pivot: [0.0, 0.0, 0.0],
                    position: [0.0, 0.0, 0.0],
                    rotation_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    spin_deg_per_sec: [0.0, 0.0, 0.0],
                    bob_amp: 0.0,
                    bob_freq: 1.0,
                    bob_phase: 0.0,
                    sway_deg: [0.0, 0.0, 0.0],
                    sway_freq: 1.0,
                    keyframes: vec![
                        Keyframe3D {
                            time_sec: 0.0,
                            position: Some([0.0, 0.0, 0.0]),
                            easing: Easing3D::EaseInOut,
                            ..Default::default()
                        },
                        Keyframe3D {
                            time_sec: 1.0,
                            position: Some([0.0, 1.0, 0.0]),
                            easing: Easing3D::EaseInOut,
                            ..Default::default()
                        },
                    ],
                    loop_mode: LoopMode3D::PingPong,
                },
            ],
            ..Default::default()
        };

        assert!(spec.has_animations());
        // Verify flattened wing vertices actually moved at t=0.125s (peak of 2Hz sine wave)
        let f0 = flatten_scene3d(&spec, 0.0, theme).unwrap();
        let f1 = flatten_scene3d(&spec, 0.125, theme).unwrap();
        let z0 = f0.meshes[0].vertices.iter().map(|v| v.pos.z.abs()).fold(0.0_f32, f32::max);
        let z1 = f1.meshes[0].vertices.iter().map(|v| v.pos.z.abs()).fold(0.0_f32, f32::max);
        assert!(z1 > z0 + 0.5, "expected wing tip to flap in Z around pivot: z0={z0}, z1={z1}");

        // Verify glTF 2.0 `animations[]` embedded cleanly in exported `.glb`
        let (glb, stats) = export_animated_scene3d_to_glb(&spec, 1.0, 12, theme).unwrap();
        assert_eq!(stats.mesh_count, 3);
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        let anims = doc["animations"].as_array().expect("glTF animations[] missing");
        assert_eq!(anims.len(), 1);
        let channels = anims[0]["channels"].as_array().expect("channels missing");
        assert!(channels.len() >= 6, "expected translation+rotation channels for all 3 animated nodes");
    }

    #[test]
    fn phase2_mesh_invariants_features_section_clearance_and_assembly_lint() {
        let theme = resolve_theme(None);
        // Build two cleanly seated cubes (`top` seated right on `base`)
        let script = r##"
base = box(2.0, 1.0, 2.0) | at(0, 0.5, 0) | mat(color="#202026")
top = box(1.0, 1.0, 1.0) | on(base) | mat(color="#ea5829")
"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());
        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        assert_eq!(flat.meshes.len(), 2);

        // 1. Exact zero-HashMap topological invariants on welded split-normal cube
        let inv_base = MeshInvariants::compute_for_world_mesh(&flat.meshes[0]);
        assert!(inv_base.watertight, "box must be watertight: {inv_base:?}");
        assert!(inv_base.outward_oriented);
        assert_eq!(inv_base.welded_vertices, 8);
        assert_eq!(inv_base.triangles, 12);
        assert_eq!(inv_base.euler, 2);
        assert_eq!(inv_base.genus, 0);
        assert!((inv_base.signed_volume - 4.0).abs() < 1e-3);

        // 2. Spatial CAD feature report (symmetry + raycast wall thickness)
        let feat = analyze_part_features(&flat.meshes[0]);
        assert!(feat.symmetry.x_plane > 0.95);
        let wt = feat.wall_thickness.expect("wall thickness stats");
        assert!(wt.min > 0.9 && wt.min < 1.1, "expected 1.0 min wall, got {}", wt.min);

        // 3. Exact 2D horizontal cross-section slice at y = 0.5 (2.0 x 2.0 = area 4.0, 1 closed loop)
        let sec = section_slice_mesh(&flat.meshes[0], Axis3D::Y, 0.5);
        assert_eq!(sec.closed_loops, 1);
        assert!((sec.cross_section_area - 4.0).abs() < 0.05, "area={}", sec.cross_section_area);

        // 4. Pairwise clearance & zero-warning Layer-A contact-graph lint
        let clr = compute_part_clearance(&flat.meshes[0], &flat.meshes[1]);
        assert_eq!(clr.status, AssemblyContactKind::Contact, "clearance={clr:?}");
        let lint = lint_assembly(&flat.meshes);
        assert!(lint.passed);
        assert!(lint.all_watertight);
        assert_eq!(lint.disconnected_islands, 0);
        assert!(lint.warnings.is_empty(), "clean assembly must emit 0 warnings: {:?}", lint.warnings);
    }

    #[test]
    fn phase2_zstudio_pipe_dsl_macros_comprehensions_mirror_and_cow_transactions() {
        let theme = resolve_theme(None);
        let script = r##"
# Parametric butterfly-style mirrored assembly + macro + list comprehension
def spot(x, y): sphere(0.08, seg=10, rings=8) | at(x, y, 0.05) | mat(color="#ffd98a")
_pts = [[0.06, -0.2], [1.4, -0.1], [2.2, 1.4], [0.9, 1.2]]
wing = extrude(_pts, 0.08) | mat(color="#ea5829", rough=0.45) | pivot(0.06, 0.2, 0.0) | sway(0, 40, 0, freq=4.0) | mirror("x")
dots = [spot(0.6 + i * 0.35, 0.3 + i * 0.2) for i in range(4)] | mirror("x")
body = capsule(0.12, 0.8) | mat(color="#181216", rough=0.6)
env("studio", intensity=1.1)
view("quad")
"##;
        let store = Scene3DSessionStore::new();
        let lint = store
            .with_scene("sess::butterfly", |sc| {
                let compiled = compile_zstudio_dsl(script, &sc.owned_parts_map())?;
                sc.apply_update(Some(compiled), None, &[], true, theme)
            })
            .unwrap();
        assert!(lint.passed, "strict mirrored DSL assembly failed lint: {:?}", lint.warnings);

        // Verify mirrored wings stay strictly outward-wound (positive volume, zero culling!)
        let spec = store.with_scene("sess::butterfly", |sc| Ok(sc.to_scene_spec())).unwrap();
        assert!(spec.has_animations());
        assert_eq!(spec.view, ViewPreset3D::Quad);
        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        assert!(flat.meshes.len() >= 11, "expected 2 wings + 8 dots + 1 body, got {}", flat.meshes.len());
        for m in &flat.meshes {
            let inv = MeshInvariants::compute_for_world_mesh(m);
            assert!(
                inv.outward_oriented,
                "mirrored part `{}` must stay outward-wound (vol={})",
                m.name, inv.signed_volume
            );
        }

        // Verify delta-first observe() + O(1) checkpoint -> mutate -> rollback -> undo
        let obs1 = store.with_scene("sess::butterfly", |sc| sc.observe(theme)).unwrap();
        assert_eq!(obs1.created.len(), 3);
        assert_eq!(obs1.unchanged_count, 0);

        store
            .with_scene("sess::butterfly", |sc| {
                sc.checkpoint("clean_v1");
                let add = compile_zstudio_dsl("antenna = cyl(0.03, 0.5) | at(0, 0.8, 0)", &sc.owned_parts_map())?;
                sc.apply_update(Some(add), None, &[], true, theme)?;
                Ok(())
            })
            .unwrap();

        let obs2 = store.with_scene("sess::butterfly", |sc| sc.observe(theme)).unwrap();
        assert_eq!(obs2.created, vec!["antenna".to_string()]);
        assert_eq!(obs2.unchanged_count, 3);

        store
            .with_scene("sess::butterfly", |sc| sc.rollback("clean_v1"))
            .unwrap();
        let obs3 = store.with_scene("sess::butterfly", |sc| sc.observe(theme)).unwrap();
        assert_eq!(obs3.deleted, vec!["antenna".to_string()]);
        assert_eq!(obs3.total_parts, 3);
    }

    #[test]
    fn phase3_cad_ops_bevel_shell_subsurf_deform_decimate_and_generators() {
        let theme = resolve_theme(None);
        let script = r##"
beveled = box(2.0, 1.0, 2.0) | bevel("top_rim", 0.08, 2) | at(-4, 0.5, 0)
shelled = box(2.0, 1.2, 2.0) | shell(0.12, open_top=true) | at(-1.5, 0.6, 0)
subdiv = box(1.2, 1.2, 1.2) | subsurf(1, 60) | deform("twist", "y", 75) | at(1.2, 0.6, 0)
extruded = box(1.4, 0.8, 1.4) | extrude_faces("top", 0.5) | inset("top", 0.25, -0.1) | at(3.8, 0.4, 0)
decimated = sphere(0.8, 20, 14) | decimate(0.5) | at(6.2, 0.8, 0)
bolt = thread(0.35, 0.45, 0.2, 3.0, seg=20) | at(0, 0.8, 3.0)
lofted = loft([[[-0.6,0,-0.6],[0.6,0,-0.6],[0.6,0,0.6],[-0.6,0,0.6]], [[-0.3,1.2,-0.3],[0.3,1.2,-0.3],[0.3,1.2,0.3],[-0.3,1.2,0.3]]]) | at(3.0, 0.0, 3.0)
swept = sweep([[-0.15,-0.15],[0.15,-0.15],[0.15,0.15],[-0.15,0.15]], [[0,0,0],[0,0.8,0.2],[0.3,1.5,0.6]], scale_end=0.6, twist=45) | at(-3.0, 0.0, 3.0)
cable = nurbs([[0,0,0],[0.5,0.8,0.2],[1.2,0.4,-0.3],[1.8,1.1,0.1]], r=0.1, degree=3, samples=20) | at(0, 0, -3.0)
"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());
        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        assert_eq!(flat.meshes.len(), 9);

        let full_sphere = build_primitive_mesh(&Primitive3D::Sphere {
            radius: 0.8,
            segments: 20,
            rings: 14,
        });
        for m in &flat.meshes {
            let inv = MeshInvariants::compute_for_world_mesh(m);
            assert!(
                inv.triangles > 0 && inv.signed_volume > 0.0,
                "Phase 3 part `{}` must have positive outward volume: {inv:?}",
                m.name
            );
            if matches!(
                m.name.as_str(),
                "beveled" | "shelled" | "subdiv" | "decimated" | "bolt" | "lofted" | "swept" | "cable"
            ) {
                assert!(
                    inv.watertight,
                    "Phase 3 part `{}` must stay strictly watertight: {inv:?}",
                    m.name
                );
            }
            if m.name == "decimated" {
                assert!(
                    inv.triangles < full_sphere.indices.len(),
                    "decimate must reduce triangle count: {} vs {}",
                    inv.triangles,
                    full_sphere.indices.len()
                );
            }
            if m.name == "extruded" {
                let h = inv.bounds_max[1] - inv.bounds_min[1];
                assert!(h > 1.15, "extrude_faces must increase height, got {h}");
            }
        }
    }

    #[test]
    fn phase3_bvh4_exact_csg_and_coplanar_simplify() {
        // 1. Exact BVH4 cube minus protruding through-slot cube
        let base = build_primitive_mesh(&Primitive3D::Box {
            size: [2.0, 1.0, 2.0],
            bevel: 0.0,
        });
        let cut_a = build_primitive_mesh(&Primitive3D::Box {
            size: [0.6, 2.0, 0.6],
            bevel: 0.0,
        });
        let single_res = boolean_csg_exact(&base, &cut_a, BooleanOp3D::Subtract);
        let single_vol = mesh_signed_volume(&single_res);
        // Expected volume: 2*1*2 - 0.6*1*0.6 = 4.0 - 0.36 = 3.64
        assert!(
            (single_vol - 3.64).abs() < 0.05,
            "exact BVH4 CSG subtract volume mismatch: got {single_vol:.4}, expected ~3.64 (tris={})",
            single_res.indices.len()
        );

        // 2. Pairwise-disjoint batch subtraction of 2 holes in ONE pass
        let mut h1 = build_primitive_mesh(&Primitive3D::Box {
            size: [0.4, 2.0, 0.4],
            bevel: 0.0,
        });
        let mut h2 = h1.clone();
        for v in &mut h1.vertices {
            v.pos.x -= 0.55;
        }
        for v in &mut h2.vertices {
            v.pos.x += 0.55;
        }
        let batch_res = boolean_batch_subtract_exact(&base, &[h1, h2]);
        let batch_vol = mesh_signed_volume(&batch_res);
        // Expected volume: 4.0 - 2 * (0.4 * 1.0 * 0.4) = 3.68
        assert!(
            (batch_vol - 3.68).abs() < 0.08,
            "batch disjoint CSG subtract volume mismatch: got {batch_vol:.4}, expected ~3.68"
        );

        // 3. Zero-error Link-Condition coplanar simplification on subdivided flat cube
        let sub_box = apply_mesh_ops(
            base.clone(),
            &[MeshOp3D::Subsurf {
                levels: 1,
                crease_angle_deg: 20.0,
            }],
        );
        let poly_before = PolyMesh::from_raw_mesh(&sub_box);
        let poly_after = simplify_coplanar_poly(&poly_before);
        let raw_after = poly_after.to_raw_mesh(40.0);
        let vol_before = mesh_signed_volume(&sub_box);
        let vol_after = mesh_signed_volume(&raw_after);
        assert!(
            poly_after.faces.len() < poly_before.faces.len(),
            "coplanar simplify should reduce faces: {} -> {}",
            poly_before.faces.len(),
            poly_after.faces.len()
        );
        assert!(
            (vol_before - vol_after).abs() < 1e-3,
            "coplanar simplify must preserve volume: {vol_before:.5} vs {vol_after:.5}"
        );
    }

    #[test]
    fn phase3_lscm_uv_unwrap_maxrects_and_mikktspace_tangents() {
        let theme = resolve_theme(None);
        for (label, prim) in [
            (
                "box",
                Primitive3D::Box {
                    size: [1.6, 1.0, 0.8],
                    bevel: 0.0,
                },
            ),
            (
                "sphere",
                Primitive3D::Sphere {
                    radius: 0.8,
                    segments: 16,
                    rings: 10,
                },
            ),
        ] {
            let mut mesh = build_primitive_mesh(&prim);
            unwrap_lscm_in_place(&mut mesh);
            assert!(!mesh.indices.is_empty(), "{label} LSCM produced empty mesh");
            let mut uv_area = 0.0_f32;
            for &[a, b, c] in &mesh.indices {
                let ua = mesh.vertices[a as usize].uv;
                let ub = mesh.vertices[b as usize].uv;
                let uc = mesh.vertices[c as usize].uv;
                for u in [ua, ub, uc] {
                    assert!(
                        u.x.is_finite()
                            && u.y.is_finite()
                            && (-1e-4..=1.0001).contains(&u.x)
                            && (-1e-4..=1.0001).contains(&u.y),
                        "{label} UV out of [0,1]^2: ({}, {})",
                        u.x,
                        u.y
                    );
                }
                uv_area += 0.5
                    * ((ub.x - ua.x) * (uc.y - ua.y) - (uc.x - ua.x) * (ub.y - ua.y)).abs();
            }
            assert!(uv_area > 0.05, "{label} LSCM UV area too small: {uv_area}");

            let tangents = compute_mikktspace_tangents(&mesh.vertices, &mesh.indices);
            assert_eq!(tangents.len(), mesh.vertices.len());
            for (v, t) in mesh.vertices.iter().zip(tangents.iter()) {
                let tv = Vec3::new(t[0], t[1], t[2]);
                assert!(
                    (tv.length() - 1.0).abs() < 1e-3,
                    "{label} tangent not unit length: {}",
                    tv.length()
                );
                assert!(
                    tv.dot(v.normal.normalize()).abs() < 1e-3,
                    "{label} tangent not orthogonal to normal"
                );
                assert!(t[3] == 1.0 || t[3] == -1.0);
            }
        }

        // Verify exported `.glb` emits `TANGENT` attribute
        let spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("uv_box".into()),
                geometry: Some(Primitive3D::Box {
                    size: [1.0, 1.0, 1.0],
                    bevel: 0.0,
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let (glb, _) = export_scene3d_to_glb(&spec, 0.0, theme).unwrap();
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        assert!(
            doc["meshes"][0]["primitives"][0]["attributes"]["TANGENT"].is_u64(),
            "exported GLB missing MikkTSpace TANGENT attribute"
        );
    }

    #[test]
    fn phase3_3mf_dfm_step_brep_and_blueprint_svg() {
        let theme = resolve_theme(None);
        let script = r##"
base = box(4.0, 2.0, 3.0) | at(0, 1.0, 0) | mat(color="#202026")
boss = cyl(0.8, 1.5, seg=24) | on(base) | mat(color="#ea5829")
"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());

        // 1. 3MF OPC ZIP + 9-check DFM audit (10 mm/unit => 40 x 35 x 30 mm)
        let (threemf, stats, dfm) = export_scene3d_to_3mf(&spec, 0.0, 10.0, theme).unwrap();
        assert!(threemf.starts_with(b"PK\x03\x04"), "3MF must be valid ZIP archive");
        assert!(stats.mesh_count == 2);
        assert_eq!(dfm.checks.len(), 9, "DFM must run all 9 checks");
        assert!(dfm.printable, "seated printable assembly failed DFM: {:?}", dfm.warnings);
        assert!((dfm.dimensions_mm[0] - 40.0).abs() < 0.2);
        assert!((dfm.dimensions_mm[1] - 35.0).abs() < 0.2);
        assert!((dfm.dimensions_mm[2] - 30.0).abs() < 0.2);

        // 2. Analytic B-Rep STEP AP214 on single box -> 6 clean merged planar ADVANCED_FACEs!
        let box_spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("housing".into()),
                geometry: Some(Primitive3D::Box {
                    size: [4.0, 2.0, 3.0],
                    bevel: 0.0,
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let (step, _) = export_scene3d_to_step(&box_spec, 0.0, "housing", 10.0, theme).unwrap();
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('housing'"));
        assert!(step.contains("CLOSED_SHELL("));
        let face_count = step.matches("ADVANCED_FACE(").count();
        assert_eq!(
            face_count, 6,
            "coplanar-merged B-Rep STEP box must emit exactly 6 planar ADVANCED_FACEs, got {face_count}"
        );

        // 3. Dimensioned 4-View Engineering Blueprint SVG
        let (svg, _) = export_scene3d_to_blueprint_svg(&spec, 0.0, "Bracket Assembly", theme).unwrap();
        assert!(svg.starts_with("<svg ") && svg.trim_end().ends_with("</svg>"));
        for marker in ["FRONT (+Z)", "RIGHT (+X)", "TOP (+Y)", "ISOMETRIC", "W = 4.000", "Bracket Assembly"] {
            assert!(svg.contains(marker), "blueprint SVG missing `{marker}`");
        }
    }

    #[test]
    fn threejs_p1_dfg_multiscatter_white_furnace_and_rgbe_hdr() {
        // 1. White Furnace Test: Fdez-Agüera multi-scattering GGX preserves ~100% energy on rough metals!
        let lut = DfgLut::global();
        for &rough in &[0.1_f32, 0.4, 0.7, 0.95] {
            let (spec_w, kd_w) = lut.eval_multiscatter_ibl(0.65, rough, Vec3::ONE);
            assert!(
                spec_w.x > 0.90 && spec_w.x <= 1.05,
                "rough metal (r={rough}) failed multi-scatter White Furnace Test: spec={}",
                spec_w.x
            );
            assert!(kd_w.x < 0.12);
        }

        // 2. Pure-Rust Radiance `.hdr` (RGBE) raw + RLE decode & 64x64 GGX PMREM bake
        let mut hdr_bytes = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n".to_vec();
        // Write 4 RLE scanlines with bright warm sun radiance (e=132 => scale=2^-4, r=200 => ~12.5)
        for _y in 0..4 {
            hdr_bytes.extend_from_slice(&[2, 2, 0, 8]); // RLE marker + width=8
            for ch_val in [200u8, 160u8, 120u8, 132u8] {
                hdr_bytes.push(128 + 8); // run of 8 identical bytes
                hdr_bytes.push(ch_val);
            }
        }
        let decoded = EquirectHdr::decode_rgbe(&hdr_bytes).expect("RLE RGBE decode failed");
        assert_eq!(decoded.width, 8);
        assert_eq!(decoded.height, 4);
        let sample = decoded.sample_dir(Vec3::UP);
        assert!(sample.x > 10.0 && sample.x > sample.y && sample.y > sample.z);

        // Encode base64 & bake into 64x64 PmremCubemap
        const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut b64 = String::new();
        for chunk in hdr_bytes.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
            let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
            let n = (b0 << 16) | (b1 << 8) | b2;
            b64.push(B64[((n >> 18) & 63) as usize] as char);
            b64.push(B64[((n >> 12) & 63) as usize] as char);
            b64.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
            b64.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
        }
        let pmrem = PmremCubemap::build(&Environment3DSpec {
            hdr_base64: Some(b64),
            background_blurriness: 0.4,
            rotation_xyz_deg: Some([10.0, 30.0, 0.0]),
            ..Default::default()
        });
        let spec = pmrem.sample_specular(Vec3::UP, 0.3);
        let bg = pmrem.sample_background(Vec3::UP);
        assert!(spec.x > 8.0 && bg.x > 8.0);
    }

    #[test]
    fn threejs_p1_physical_brdf_ltc_rect_light_dispersion_and_shadow_catcher() {
        let theme = resolve_theme(None);
        let script = r##"
hero = sphere(0.75, 20, 14) | at(-1.0, 1.0, 0) | mat(color="#e8c26b", metal=0.95, rough=0.35, aniso=0.85, aniso_rot=30, clearcoat=0.6, cc_rough=0.05)
gem = icosphere(0.65, 2) | at(1.0, 1.0, 0) | mat(color="#ffffff", rough=0.06, trans=0.95, ior=2.2, dispersion=2.5, attenuation="#44aaff")
wall = box(2.4, 1.2, 0.25) | at(0, 0.8, -1.5) | mat(color="#b8563c", secondary="#403a38", tex="brick", triplanar=true, rough=0.7)
light("rect", pos=[0, 3.2, 2.4], target=[0, 0.8, 0], w=3.2, h=1.4, color="#fff4e6", intensity=4.5)
light("dir", dir=[-0.3, -1.0, -0.4], color="#ffffff", intensity=2.2, shadow=true)
shadow_catcher(true)
env("studio", blur=0.25)
post(tone_mapping="pbr_neutral", pcss=true, ca=1.0, grain=0.04, fxaa=true, grade="obsidian_cinema")
"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let mut spec = compiled.into_scene_spec(Scene3DSpec::default());
        spec.transparent_bg = true;
        spec.post.ssaa = 1;
        assert!(spec.shadow_catcher_ground);
        assert_eq!(spec.lights.len(), 2);

        let (rgba, stats) = render_scene3d_to_rgba8(&spec, 160, 120, 0.0, theme).unwrap();
        assert_eq!(stats.mesh_count, 4); // 3 shapes + auto shadow_catcher ground
        // Verify both opaque shaded hero pixels AND transparent background pixels exist
        let opaque_pixels = rgba.chunks_exact(4).filter(|p| p[3] > 240).count();
        let transparent_pixels = rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
        let shadow_catcher_pixels = rgba.chunks_exact(4).filter(|p| p[3] > 5 && p[3] < 200).count();
        assert!(opaque_pixels > 500, "expected lit scene pixels, got {opaque_pixels}");
        assert!(transparent_pixels > 500, "expected transparent backdrop pixels");
        assert!(
            shadow_catcher_pixels > 10,
            "expected translucent shadow-catcher floor pixels under hero objects, got {shadow_catcher_pixels}"
        );
    }

    #[test]
    fn threejs_p1_gltf_full_khr_extensions_and_tone_mappers() {
        let theme = resolve_theme(None);
        let spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("diamond_aniso".into()),
                geometry: Some(Primitive3D::Box {
                    size: [1.0, 1.0, 1.0],
                    bevel: 0.0,
                }),
                material: Material3D {
                    color: "#ea5829".into(),
                    metallic: 0.1,
                    roughness: 0.18,
                    clearcoat: 0.8,
                    clearcoat_roughness: 0.04,
                    transmission: 0.9,
                    ior: 2.1,
                    thickness: 0.8,
                    attenuation_color: Some("#22aaff".into()),
                    dispersion: 1.8,
                    anisotropy: 0.75,
                    anisotropy_rotation_deg: 45.0,
                    specular_intensity: 0.85,
                    specular_color: Some("#ffd0a0".into()),
                    alpha_cutoff: Some(0.45),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };

        let (glb, _) = export_scene3d_to_glb(&spec, 0.0, theme).unwrap();
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        let exts = doc["extensionsUsed"]
            .as_array()
            .expect("extensionsUsed missing");
        let ext_names: Vec<&str> = exts.iter().filter_map(|v| v.as_str()).collect();
        for required in [
            "KHR_materials_clearcoat",
            "KHR_materials_transmission",
            "KHR_materials_volume",
            "KHR_materials_ior",
            "KHR_materials_dispersion",
            "KHR_materials_anisotropy",
            "KHR_materials_specular",
        ] {
            assert!(
                ext_names.contains(&required),
                "GLB missing `{required}` in extensionsUsed: {ext_names:?}"
            );
        }

        // Round-trip through pure-Rust GLB importer and verify every KHR field survived!
        let parts = import_glb_scene_parts(&glb).unwrap();
        let mat = parts[0].material.as_ref().expect("imported material missing");
        assert!((mat.clearcoat_roughness - 0.04).abs() < 1e-3);
        assert!((mat.dispersion - 1.8).abs() < 1e-3);
        assert!((mat.anisotropy - 0.75).abs() < 1e-3);
        assert!((mat.thickness - 0.8).abs() < 1e-3);
        assert_eq!(mat.alpha_cutoff, Some(0.45));

        // Verify Khronos PBR Neutral preserves vivid vermilion hue & AgX compresses bright HDR cleanly
        let vermilion = Vec3::new(1.8, 0.25, 0.05);
        let neutral = postfx::apply_tone_mapping(vermilion, ToneMapping3D::PbrNeutral);
        assert!(
            neutral.x > neutral.y && neutral.y > neutral.z && neutral.x <= 1.0,
            "PBR Neutral should preserve R > G > B hue: {neutral:?}"
        );
        let agx_bright = postfx::apply_tone_mapping(Vec3::splat(10.0), ToneMapping3D::Agx);
        assert!(
            agx_bright.x > 0.75 && agx_bright.x <= 1.0,
            "exact AgX should compress HDR 10.0 smoothly: {agx_bright:?}"
        );
    }

    #[test]
    fn threejs_p3_animation_mixer_slerp_cubicspline_and_gltf_anim_roundtrip() {
        let theme = resolve_theme(None);
        let clip_a = AnimationClip3D {
            name: "walk".into(),
            duration_sec: 2.0,
            loop_mode: LoopMode3D::Loop,
            tracks: vec![
                AnimationTrack3D {
                    target: "hero".into(),
                    property: AnimationTargetProperty3D::Translation,
                    interpolation: KeyframeInterpolation3D::CubicSpline,
                    keyframes: vec![
                        TrackKeyframe3D {
                            time_sec: 0.0,
                            value: vec![0.0, 0.0, 0.0],
                            in_tangent: Some(vec![0.0, 0.0, 0.0]),
                            out_tangent: Some(vec![2.0, 1.0, 0.0]),
                            easing: Easing3D::Linear,
                        },
                        TrackKeyframe3D {
                            time_sec: 2.0,
                            value: vec![4.0, 0.0, 0.0],
                            in_tangent: Some(vec![2.0, -1.0, 0.0]),
                            out_tangent: Some(vec![0.0, 0.0, 0.0]),
                            easing: Easing3D::Linear,
                        },
                    ],
                },
                AnimationTrack3D {
                    target: "hero".into(),
                    property: AnimationTargetProperty3D::MaterialRoughness,
                    interpolation: KeyframeInterpolation3D::Linear,
                    keyframes: vec![
                        TrackKeyframe3D {
                            time_sec: 0.0,
                            value: vec![0.2],
                            in_tangent: None,
                            out_tangent: None,
                            easing: Easing3D::Linear,
                        },
                        TrackKeyframe3D {
                            time_sec: 2.0,
                            value: vec![0.8],
                            in_tangent: None,
                            out_tangent: None,
                            easing: Easing3D::Linear,
                        },
                    ],
                },
                AnimationTrack3D {
                    target: "camera".into(),
                    property: AnimationTargetProperty3D::CameraFov,
                    interpolation: KeyframeInterpolation3D::Linear,
                    keyframes: vec![
                        TrackKeyframe3D {
                            time_sec: 0.0,
                            value: vec![35.0],
                            in_tangent: None,
                            out_tangent: None,
                            easing: Easing3D::Linear,
                        },
                        TrackKeyframe3D {
                            time_sec: 2.0,
                            value: vec![65.0],
                            in_tangent: None,
                            out_tangent: None,
                            easing: Easing3D::Linear,
                        },
                    ],
                },
            ],
        };
        let clip_b = AnimationClip3D {
            name: "jump".into(),
            duration_sec: 2.0,
            loop_mode: LoopMode3D::Loop,
            tracks: vec![AnimationTrack3D {
                target: "hero".into(),
                property: AnimationTargetProperty3D::Translation,
                interpolation: KeyframeInterpolation3D::Linear,
                keyframes: vec![
                    TrackKeyframe3D {
                        time_sec: 0.0,
                        value: vec![0.0, 2.0, 0.0],
                        in_tangent: None,
                        out_tangent: None,
                        easing: Easing3D::Linear,
                    },
                    TrackKeyframe3D {
                        time_sec: 2.0,
                        value: vec![0.0, 2.0, 0.0],
                        in_tangent: None,
                        out_tangent: None,
                        easing: Easing3D::Linear,
                    },
                ],
            }],
        };

        let actions = vec![
            MixerAction3D {
                clip_name: "walk".into(),
                weight: 0.5,
                time_scale: 1.0,
                time_offset_sec: 0.0,
                start_sec: 0.0,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
                end_sec: None,
                enabled: true,
            },
            MixerAction3D {
                clip_name: "jump".into(),
                weight: 0.5,
                time_scale: 1.0,
                time_offset_sec: 0.0,
                start_sec: 0.0,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
                end_sec: None,
                enabled: true,
            },
        ];

        // Verify 50/50 weighted blend at t=1.0: walk Hermite has x=2.0, y=0.5; jump has x=0, y=2.0 -> avg x=1.0, y=1.25
        let mf = evaluate_animation_mixer(&[clip_a.clone(), clip_b.clone()], &actions, 1.0);
        let tr = mf.transforms.get("hero").expect("hero transform missing");
        let pos = tr.translation.expect("hero translation missing");
        assert!((pos.x - 1.0).abs() < 0.05, "blended x={}", pos.x);
        assert!((pos.y - 1.25).abs() < 0.05, "blended y={}", pos.y);
        assert!(
            (mf.materials["hero"].roughness.unwrap_or(0.0) - 0.5).abs() < 0.02,
            "animated roughness mismatch"
        );
        assert!(
            (mf.camera.fov_deg.unwrap_or(0.0) - 50.0).abs() < 0.5,
            "animated camera FOV mismatch"
        );

        // Export multi-clip animated GLB and round-trip animations via `import_glb_animations`
        let spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("hero".into()),
                geometry: Some(Primitive3D::Box {
                    size: [0.8, 0.8, 0.8],
                    bevel: 0.0,
                }),
                ..Default::default()
            }],
            clips: vec![clip_a, clip_b],
            mixer_actions: actions,
            ..Default::default()
        };
        let (glb, _) = export_animated_scene3d_to_glb(&spec, 2.0, 12, theme).unwrap();
        let imported_clips = import_glb_animations(&glb).unwrap();
        let names: Vec<&str> = imported_clips.iter().map(|c| c.name.as_str()).collect();
        assert!(
            names.contains(&"walk") && names.contains(&"jump"),
            "expected both walk & jump clips in round-tripped GLB: {names:?}"
        );
    }

    #[test]
    fn threejs_p3_skeletal_skinning_fabrik_ik_and_morph_targets_glb_roundtrip() {
        let theme = resolve_theme(None);
        let skel = Skeleton3D {
            name: "arm_rig".into(),
            bones: vec![
                Bone3D {
                    name: "shoulder".into(),
                    parent: None,
                    rest_position: [0.0, 0.0, 0.0],
                    ..Default::default()
                },
                Bone3D {
                    name: "elbow".into(),
                    parent: Some(0),
                    rest_position: [0.0, 1.0, 0.0],
                    ..Default::default()
                },
                Bone3D {
                    name: "wrist".into(),
                    parent: Some(1),
                    rest_position: [0.0, 1.0, 0.0],
                    ..Default::default()
                },
            ],
            inverse_bind_matrices: Vec::new(),
            ik_chains: vec![IkChain3D {
                name: "arm_ik".into(),
                bone_indices: vec![0, 1, 2],
                target: [1.5, 1.0, 0.0],
                target_keyframes: Vec::new(),
                pole_target: Some([0.5, 1.0, 1.0]),
                iterations: 16,
                tolerance: 0.001,
            }],
        };

        let arm_obj = Object3D {
            id: Some("arm_mesh".into()),
            geometry: Some(Primitive3D::Cylinder {
                radius_top: 0.14,
                radius_bottom: 0.18,
                height: 2.0,
                segments: 16,
                open_ended: false,
            }),
            position: [0.0, 0.0, 0.0],
            skeleton: Some("arm_rig".into()),
            morph_targets: vec![MorphTarget3D {
                name: "bulge".into(),
                position_deltas: Vec::new(),
                normal_deltas: None,
                uniform_scale_delta: Some([0.5, 0.0, 0.5]),
                weight: 1.0,
            }],
            ..Default::default()
        };

        let spec = Scene3DSpec {
            objects: vec![arm_obj],
            skeletons: vec![skel],
            ..Default::default()
        };

        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        assert_eq!(flat.meshes.len(), 1);
        // Live FABRIK IK bends the vertical arm cleanly toward +X target (x > 0.6)
        assert!(
            flat.bounds_max.x > 0.6,
            "FABRIK IK skinning should bend arm toward +X target; bounds_max={:?}",
            flat.bounds_max
        );

        // Export to GLB and verify `skins[]` + `targets[]` + `weights` survive round-trip!
        let (glb, _) = export_scene3d_to_glb(&spec, 0.0, theme).unwrap();
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
        assert!(
            doc["skins"].as_array().is_some_and(|s| s.len() == 1),
            "GLB missing skins[] export"
        );
        assert!(
            doc["meshes"][0]["primitives"][0]["targets"]
                .as_array()
                .is_some_and(|t| t.len() == 1),
            "GLB missing morph targets[] export"
        );

        let imported_skels = import_glb_skeletons(&glb).unwrap();
        assert_eq!(imported_skels.len(), 1);
        assert_eq!(imported_skels[0].bones.len(), 3);
        assert_eq!(imported_skels[0].inverse_bind_matrices.len(), 3);
    }

    #[test]
    fn threejs_p3_instancing_scatter_clipping_decals_points_line2_lod_and_dsl() {
        let theme = resolve_theme(None);

        // 1. Poisson/Halton Scatter spacing invariant
        let scattered = generate_scatter_instances(&ScatterConfig3D {
            count: 20,
            bounds_min: [-3.0, 0.0, -3.0],
            bounds_max: [3.0, 0.0, 3.0],
            min_spacing: 0.65,
            scale_range: [0.8, 1.2],
            random_yaw: true,
            seed: 9,
        });
        assert!(scattered.len() >= 10);
        for i in 0..scattered.len() {
            for j in (i + 1)..scattered.len() {
                let d = Vec3::from_array(scattered[i].position)
                    .sub(Vec3::from_array(scattered[j].position))
                    .length();
                assert!(d >= 0.64, "scatter min_spacing violated: {d}");
            }
        }

        // 2. ClippingPlane3D cleanly slices a solid red box in half (left clipped, right visible)
        let clip_spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("cut_box".into()),
                geometry: Some(Primitive3D::Box {
                    size: [3.0, 2.0, 2.0],
                    bevel: 0.0,
                }),
                material: Material3D {
                    color: "#e63922".into(),
                    unlit: true,
                    double_sided: true,
                    ..Default::default()
                },
                ..Default::default()
            }],
            clipping_planes: vec![ClippingPlane3D {
                normal: [1.0, 0.0, 0.0], // Keep x >= 0, discard x < 0
                constant: 0.0,
                enabled: true,
            }],
            camera: Camera3DSpec {
                position: Some([0.0, 0.0, 5.0]),
                target: Some([0.0, 0.0, 0.0]),
                fov_deg: 40.0,
                ..Default::default()
            },
            background_top: Some("#050508".into()),
            background_bottom: Some("#050508".into()),
            ..Default::default()
        };
        let (rgba, _) = render_scene3d_to_rgba8(&clip_spec, 120, 80, 0.0, theme).unwrap();
        let left_px = (40 * 120 + 36) * 4; // x < 0 (clipped!)
        let right_px = (40 * 120 + 84) * 4; // x > 0 (visible red!)
        assert!(
            rgba[left_px] < 35 && rgba[right_px] > 140,
            "ClippingPlane failed: left R={}, right R={}",
            rgba[left_px],
            rgba[right_px]
        );

        // 3. Extrude2d with cutout hole has strictly less volume than solid extrusion
        let solid = build_primitive_mesh(&Primitive3D::Extrude2d {
            points: vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
            holes: Vec::new(),
            svg_path: None,
            depth: 0.5,
            bevel: 0.0,
        });
        let holed = build_primitive_mesh(&Primitive3D::Extrude2d {
            points: vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]],
            holes: vec![vec![[-0.4, -0.4], [0.4, -0.4], [0.4, 0.4], [-0.4, 0.4]]],
            svg_path: None,
            depth: 0.5,
            bevel: 0.0,
        });
        assert!(
            mesh_signed_volume(&holed) > 0.0
                && mesh_signed_volume(&holed) < mesh_signed_volume(&solid) * 0.9,
            "Extrude2d hole cutout failed: solid={}, holed={}",
            mesh_signed_volume(&solid),
            mesh_signed_volume(&holed)
        );

        // 4. Distance-driven LOD QEM decimation reduces triangles when camera is far
        let lod_obj = Object3D {
            id: Some("lod_sphere".into()),
            geometry: Some(Primitive3D::Icosphere {
                radius: 1.0,
                subdivisions: 3,
            }),
            lod_levels: vec![LodLevel3D {
                min_distance: 8.0,
                target_ratio: 0.35,
            }],
            ..Default::default()
        };
        let near_flat = flatten_scene3d(
            &Scene3DSpec {
                objects: vec![lod_obj.clone()],
                camera: Camera3DSpec {
                    position: Some([0.0, 0.0, 3.0]),
                    ..Default::default()
                },
                ..Default::default()
            },
            0.0,
            theme,
        )
        .unwrap();
        let far_flat = flatten_scene3d(
            &Scene3DSpec {
                objects: vec![lod_obj],
                camera: Camera3DSpec {
                    position: Some([0.0, 0.0, 15.0]),
                    ..Default::default()
                },
                ..Default::default()
            },
            0.0,
            theme,
        )
        .unwrap();
        assert!(
            far_flat.total_triangles < near_flat.total_triangles,
            "LOD should decimate distant mesh: near={} vs far={}",
            near_flat.total_triangles,
            far_flat.total_triangles
        );

        // 5. Full Phase 3 DSL script (`torus_knot`, `heightfield`, `points`, `line2`, `sdf`, `decal`, `scatter`, `morph`, `lod`, `clip_plane`, `ik_rig`)
        let script = r##"
            knot = torus_knot(0.8, 0.2, 2, 3) | at(-2, 0.8, 0) | morph("puff", [0.15, 0.15, 0.15], 0.5)
            ground = heightfield(6, 6, 0.4, 0.6, sub=12, seed=3) | at(0, -1.2, 0)
            stars = points([[0, 2, 0], [1, 2.2, -1], [-1, 2.1, 1]], 0.12)
            path = line2([[-2, 0, 0], [0, 1.2, 0], [2, 0, 0]], 0.06)
            blob = sdf("smooth_union", 0.5, k=0.2, res=16) | at(2, 0.5, 0)
            pebble = sphere(0.12) | scatter(8, [-2, -0.5, -2], [2, -0.5, 2], spacing=0.4)
            target_ball = sphere(0.9) | at(0, 0.6, 0) | lod(12, 0.4)
            decal("target_ball", [0, 0.6, 0.85], [0.7, 0.7, 0.5], color="#ea5829")
            ik_rig("tentacle", [[0, 0, 0], [0, 0.8, 0], [0, 1.6, 0]], [0.9, 1.1, 0])
            clip_plane([0, 1, 0], 5.0)
        "##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let dsl_spec = compiled.into_scene_spec(Scene3DSpec::default());
        let dsl_flat = flatten_scene3d(&dsl_spec, 0.0, theme).unwrap();
        assert!(
            dsl_flat.meshes.iter().any(|m| m.name == "decal"),
            "projected decal mesh missing from DSL scene"
        );
        assert!(dsl_flat.total_triangles > 400);
    }

    #[test]
    fn matcraft_p1_dag_cache_seamless_generators_pbr_ops_and_all_14_presets() {
        // 1. Custom procedural DAG testing seamless tiling, cache hit & seed-independence,
        //    HeightToNormal, NormalCombine (RNM), HeightToAo, CurvatureFromNormal,
        //    NormalToHeight (periodic Poisson roundtrip), and FloodFill (EDT bevel + random color)
        let mut outputs = std::collections::BTreeMap::new();
        outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
        outputs.insert(PbrChannelUsage::Roughness, "rough".into());
        outputs.insert(PbrChannelUsage::Metallic, "metal".into());
        outputs.insert(PbrChannelUsage::Height, "h_rebuilt".into());
        outputs.insert(PbrChannelUsage::Normal, "nrm_final".into());
        outputs.insert(PbrChannelUsage::AmbientOcclusion, "ao".into());

        let spec = MaterialGraphSpec {
            name: "test_dag".into(),
            size: 64,
            seed: 7,
            nodes: vec![
                MatNodeSpec {
                    id: "tiles".into(),
                    op: MatNodeOp::TilePattern {
                        pattern: TilePatternKind::Brick,
                        rows: 4,
                        cols: 4,
                        stagger: 0.5,
                        mortar_x: 0.08,
                        mortar_y: 0.08,
                        bevel: 0.12,
                        luma_vary: 0.15,
                        tilt_vary: 0.0,
                        seed_offset: 1,
                    },
                },
                MatNodeSpec {
                    id: "noise".into(),
                    op: MatNodeOp::SimplexFbm {
                        scale: 4,
                        octaves: 3,
                        persistence: 0.5,
                        style: FbmStyle::Ridged,
                        seed_offset: 2,
                    },
                },
                MatNodeSpec {
                    id: "h_mix".into(),
                    op: MatNodeOp::HeightBlend {
                        bg: "tiles".into(),
                        fg: "noise".into(),
                        bg_height: "tiles".into(),
                        fg_height: "noise".into(),
                        offset: -0.25,
                        contrast: 6.0,
                    },
                },
                MatNodeSpec {
                    id: "nrm_base".into(),
                    op: MatNodeOp::HeightToNormal {
                        input: "tiles".into(),
                        intensity: 4.0,
                        directx_y: false,
                        scharr: true,
                    },
                },
                MatNodeSpec {
                    id: "nrm_detail".into(),
                    op: MatNodeOp::HeightToNormal {
                        input: "noise".into(),
                        intensity: 2.0,
                        directx_y: false,
                        scharr: false,
                    },
                },
                MatNodeSpec {
                    id: "nrm_final".into(),
                    op: MatNodeOp::NormalCombine {
                        base: "nrm_base".into(),
                        detail: "nrm_detail".into(),
                        mode: NormalCombineMode::Rnm,
                        strength: 0.8,
                    },
                },
                MatNodeSpec {
                    id: "curv".into(),
                    op: MatNodeOp::CurvatureFromNormal {
                        input: "nrm_base".into(),
                        intensity: 2.5,
                        smooth_radius: 1.0,
                    },
                },
                MatNodeSpec {
                    id: "h_rebuilt".into(),
                    op: MatNodeOp::NormalToHeight {
                        input: "nrm_base".into(),
                        strength: 1.0,
                    },
                },
                MatNodeSpec {
                    id: "ff_bevel".into(),
                    op: MatNodeOp::FloodFill {
                        input: "tiles".into(),
                        threshold: 0.35,
                        mode: FloodFillMode::Bevel,
                        seed_offset: 5,
                    },
                },
                MatNodeSpec {
                    id: "ao".into(),
                    op: MatNodeOp::HeightToAo {
                        input: "h_mix".into(),
                        radius_px: 6.0,
                        strength: 1.0,
                        directions: 8,
                    },
                },
                MatNodeSpec {
                    id: "albedo".into(),
                    op: MatNodeOp::GradientMap {
                        input: "curv".into(),
                        smooth: true,
                        stops: vec![
                            ColorRampStop {
                                pos: 0.0,
                                color: [0.12, 0.08, 0.06, 1.0],
                            },
                            ColorRampStop {
                                pos: 1.0,
                                color: [0.78, 0.36, 0.22, 1.0],
                            },
                        ],
                    },
                },
                MatNodeSpec {
                    id: "rough".into(),
                    op: MatNodeOp::Levels {
                        input: "ff_bevel".into(),
                        in_low: 0.0,
                        in_mid: 0.5,
                        in_high: 1.0,
                        out_low: 0.25,
                        out_high: 0.85,
                        invert: true,
                    },
                },
                MatNodeSpec {
                    id: "metal".into(),
                    op: MatNodeOp::UniformGray { value: 0.0 },
                },
            ],
            outputs,
        };

        let mut cache = MaterialCookCache::default();
        let cooked1 = cook_material_graph(&spec, Some(&mut cache)).unwrap();
        let misses_after_first = cache.misses;
        assert!(misses_after_first >= spec.nodes.len() as u64);
        assert_eq!(cooked1.map_width, 64);
        assert_eq!(cooked1.map_height, 64);

        // Second cook hits cache 100% (zero new misses!)
        let _cooked2 = cook_material_graph(&spec, Some(&mut cache)).unwrap();
        assert_eq!(cache.misses, misses_after_first);
        assert!(cache.hits >= spec.nodes.len() as u64);

        // Verify periodic seamlessness on rebuilt Poisson heightfield (left edge matches right edge smoothly)
        let mut seam_diff = 0.0_f32;
        for y in 0..64 {
            let l = cooked1.height.pixels[y * 64][0];
            let r = cooked1.height.pixels[y * 64 + 63][0];
            seam_diff += (l - r).abs();
        }
        assert!(
            seam_diff / 64.0 < 0.25,
            "Poisson normal->height should stay seamless across wrap edge: diff={}",
            seam_diff / 64.0
        );

        // Verify normal map has valid unit-ish +Z hemisphere normals
        let avg_nz: f32 = cooked1
            .normal
            .pixels
            .iter()
            .map(|p| p[2] * 2.0 - 1.0)
            .sum::<f32>()
            / (64.0 * 64.0);
        assert!(avg_nz > 0.65, "expected positive-Z tangent normals, got avg_nz={avg_nz}");

        // 2. Verify all 14 built-in procedural PBR presets cook cleanly with non-trivial variance
        assert_eq!(MATERIAL_PRESET_NAMES.len(), 14);
        for &slug in MATERIAL_PRESET_NAMES {
            let p_spec = compile_material_preset(slug, 64, 42)
                .unwrap_or_else(|| panic!("preset `{slug}` failed to compile"));
            let baked = cook_material_graph(&p_spec, Some(&mut cache))
                .unwrap_or_else(|e| panic!("preset `{slug}` failed to cook: {e}"));
            assert_eq!(baked.map_width, 64);
            assert_eq!(baked.base_color.pixels.len(), 64 * 64);
            assert_eq!(baked.normal.pixels.len(), 64 * 64);
        }
    }

    #[test]
    fn matcraft_p1_photo_to_pbr_delight_tileable_and_engine_pack_presets_mtlx() {
        // Build a synthetic photograph with an uneven diagonal illumination gradient + brick texture
        let w = 64u32;
        let h = 64u32;
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let light_grad = 0.45 + 0.55 * (u * 0.7 + v * 0.3);
                let detail = if ((x / 8) + (y / 8)) % 2 == 0 { 0.65 } else { 0.35 };
                pixels.push([
                    (detail * light_grad).clamp(0.0, 1.0),
                    (detail * 0.7 * light_grad).clamp(0.0, 1.0),
                    (detail * 0.5 * light_grad).clamp(0.0, 1.0),
                    1.0,
                ]);
            }
        }
        let photo = crate::darkroom::LinearImageF32 {
            width: w,
            height: h,
            pixels,
        };

        // 1. Delight reduces low-frequency lighting gradient between opposite corners
        let delighted = delight_albedo_linear(&photo, 0.85);
        let orig_corner_diff =
            (photo.pixels[0][0] - photo.pixels[(h * w - 1) as usize][0]).abs();
        let del_corner_diff =
            (delighted.pixels[0][0] - delighted.pixels[(h * w - 1) as usize][0]).abs();
        assert!(
            del_corner_diff < orig_corner_diff,
            "delight should flatten macro illumination ramp: orig={orig_corner_diff} vs del={del_corner_diff}"
        );

        // 2. Make tileable eliminates wrap seam discontinuity on a strongly asymmetric non-periodic image
        let mut ramp_px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / (w - 1) as f32;
                let v = y as f32 / (h - 1) as f32;
                let val = 0.15 + 0.75 * u + 0.10 * (v * std::f32::consts::TAU).sin();
                ramp_px.push([val.clamp(0.0, 1.0), val.clamp(0.0, 1.0), val.clamp(0.0, 1.0), 1.0]);
            }
        }
        let ramp_img = crate::darkroom::LinearImageF32 {
            width: w,
            height: h,
            pixels: ramp_px,
        };
        let orig_wrap_err: f32 = (0..h as usize)
            .map(|y| (ramp_img.pixels[y * w as usize][0] - ramp_img.pixels[y * w as usize + (w as usize - 1)][0]).abs())
            .sum::<f32>()
            / (h as f32);
        let tileable = make_tileable_linear(&ramp_img, 0.25);
        let wrap_err: f32 = (0..h as usize)
            .map(|y| (tileable.pixels[y * w as usize][0] - tileable.pixels[y * w as usize + (w as usize - 1)][0]).abs())
            .sum::<f32>()
            / (h as f32);
        assert!(
            orig_wrap_err > 0.5 && wrap_err < 0.05,
            "make_tileable should eliminate wrap seam: orig={orig_wrap_err} vs tileable={wrap_err}"
        );

        // 3. Extract full PBR set + pack through all 8 engine presets including MaterialX 1.39
        let set = extract_pbr_from_photo(&photo, "studio_brick", 4.5, 0.7, true).unwrap();
        assert_eq!(set.map_width, 64);
        let all_presets = [
            ExportPackPreset::GltfOrm,
            ExportPackPreset::UnrealOrmDx,
            ExportPackPreset::UnityHdrpMaskMap,
            ExportPackPreset::UnityUrpMetallicSmoothness,
            ExportPackPreset::BlenderPrincipled,
            ExportPackPreset::GodotOrm,
            ExportPackPreset::OpenPbrSeparate,
            ExportPackPreset::MaterialX139,
        ];
        for preset in all_presets {
            let files = pack_material_export_files(&set, preset, false).unwrap();
            assert!(!files.is_empty(), "preset {preset:?} produced 0 files");
            for f in &files {
                assert!(!f.bytes.is_empty(), "empty file {}", f.filename);
            }
            if preset == ExportPackPreset::UnrealOrmDx {
                assert!(files.iter().any(|f| f.usage == "normal_directx"));
            }
            if preset == ExportPackPreset::UnityHdrpMaskMap {
                assert!(files.iter().any(|f| f.usage == "unity_hdrp_maskmap"));
            }
            if preset == ExportPackPreset::MaterialX139 {
                let mtlx = files
                    .iter()
                    .find(|f| f.filename.ends_with(".mtlx"))
                    .expect("MaterialX139 should emit .mtlx file");
                let xml = std::str::from_utf8(&mtlx.bytes).unwrap();
                assert!(xml.contains("<materialx version=\"1.39\">"));
                assert!(xml.contains("<open_pbr_surface"));
                assert!(xml.contains("<displacement"));
            }
        }
    }

    #[test]
    fn matcraft_p1_glb_texture_embed_roundtrip_smooth_uv_unwrap_and_triplanar_bump() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Preset material with KHR_texture_transform embeds real PNG textures into `.glb`
        //    and round-trips through `import_glb_bytes` preserving maps + UV transform!
        let scene = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("brick_ball".into()),
                geometry: Some(Primitive3D::Sphere {
                    radius: 1.0,
                    segments: 20,
                    rings: 14,
                }),
                material: Material3D {
                    material_preset: Some("brick_mortar".into()),
                    material_size: 64,
                    uv_transform: UvTransform2D {
                        offset: [0.1, 0.2],
                        scale: [2.0, 2.0],
                        rotation_deg: 15.0,
                    },
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        let (glb_bytes, _) = export_scene3d_to_glb(&scene, 0.0, theme).unwrap();
        let parts = io::import_glb_scene_parts(&glb_bytes).unwrap();
        assert_eq!(parts.len(), 1);
        let imp_mat = parts[0].material.as_ref().expect("material must round-trip in GLB");
        assert!(imp_mat.base_color_map.is_some(), "baseColorTexture missing after GLB roundtrip");
        assert!(imp_mat.normal_map.is_some(), "normalTexture missing after GLB roundtrip");
        assert!(
            imp_mat.metallic_roughness_map.is_some(),
            "metallicRoughnessTexture missing after GLB roundtrip"
        );
        assert!(
            (imp_mat.uv_transform.scale[0] - 2.0).abs() < 1e-3
                && (imp_mat.uv_transform.rotation_deg - 15.0).abs() < 1e-2,
            "KHR_texture_transform failed to round-trip: {:?}",
            imp_mat.uv_transform
        );

        // 2. Auto-bake of ProceduralTexture3D (`Brick`) embeds PNG maps into `.glb` too!
        let proc_scene = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("proc_box".into()),
                geometry: Some(Primitive3D::Box {
                    size: [1.0, 1.0, 1.0],
                    bevel: 0.0,
                }),
                material: Material3D {
                    color: "#c85a32".into(),
                    secondary_color: Some("#88847c".into()),
                    texture: ProceduralTexture3D::Brick,
                    texture_scale: 3.0,
                    bump_strength: 0.8,
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        let (proc_glb, _) = export_scene3d_to_glb(&proc_scene, 0.0, theme).unwrap();
        let proc_parts = io::import_glb_scene_parts(&proc_glb).unwrap();
        assert!(
            proc_parts[0]
                .material
                .as_ref()
                .is_some_and(|m| m.base_color_map.is_some() && m.normal_map.is_some()),
            "ProceduralTexture3D should auto-bake into embedded GLB textures"
        );

        // 3. `write_scene_to_obj_with_mtl` produces valid PBR `.mtl` referencing material
        let flat = flatten_scene3d(&proc_scene, 0.0, theme).unwrap();
        let (obj_txt, mtl_txt, _) = write_scene_to_obj_with_mtl(&flat, "proc.mtl");
        assert!(obj_txt.contains("mtllib proc.mtl") && obj_txt.contains("usemtl mat_0"));
        assert!(mtl_txt.contains("newmtl mat_0") && mtl_txt.contains("Pr "));

        // 4. `unwrap_lscm_in_place` preserves smooth interpolated vertex normals on a sphere!
        let mut sphere = build_primitive_mesh(&Primitive3D::Sphere {
            radius: 1.0,
            segments: 16,
            rings: 12,
        });
        unwrap_lscm_in_place(&mut sphere);
        // Check that triangles have distinct smooth corner normals rather than identical flat normals
        let smooth_tris = sphere
            .indices
            .iter()
            .filter(|&&[a, b, c]| {
                let na = sphere.vertices[a as usize].normal;
                let nb = sphere.vertices[b as usize].normal;
                let nc = sphere.vertices[c as usize].normal;
                na.sub(nb).len_sq() > 1e-4 || nb.sub(nc).len_sq() > 1e-4
            })
            .count();
        assert!(
            smooth_tris > sphere.indices.len() / 2,
            "unwrap_lscm_in_place flattened smooth sphere normals: smooth_tris={smooth_tris}/{}",
            sphere.indices.len()
        );

        // 5. Pattern-connected bump on `Brick` responds along mortar edge (tilts normal vs flat Z)
        let brick_mat = resolve_material(
            &Material3D {
                texture: ProceduralTexture3D::Brick,
                texture_scale: 2.0,
                bump_strength: 1.0,
                ..Default::default()
            },
            theme,
        );
        let (_, _, _, _, _, _, n_mortar_edge) = pbr_extra::sample_material_surface(
            &brick_mat,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1.0),
            [1.0, 0.0, 0.0, 1.0],
            Vec2::new(0.032, 0.125),
        );
        assert!(
            n_mortar_edge.x.abs() > 0.05 || n_mortar_edge.y.abs() > 0.05,
            "Brick mortar bevel should perturb tangent normal: {n_mortar_edge:?}"
        );
        let (_, _, _, _, _, _, n_brick_center) = pbr_extra::sample_material_surface(
            &brick_mat,
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 1.0),
            [1.0, 0.0, 0.0, 1.0],
            Vec2::new(0.25, 0.125),
        );
        assert!(
            n_brick_center.z > 0.999,
            "Flat brick center should remain unperturbed: {n_brick_center:?}"
        );

        // 6. SceneBvh ray hits carry real orthonormal MikkTSpace tangents
        let bvh = SceneBvh::build(&flat.meshes);
        let hit = bvh
            .intersect_closest(Vec3::new(0.0, 0.0, 3.0), Vec3::new(0.0, 0.0, -1.0), 0.001, 100.0)
            .expect("ray should hit box");
        let t_vec = Vec3::new(hit.tangent[0], hit.tangent[1], hit.tangent[2]);
        assert!(
            (t_vec.len_sq().sqrt() - 1.0).abs() < 1e-3 && hit.world_normal.dot(t_vec).abs() < 1e-3,
            "RayHit tangent should be unit & orthogonal to normal: t={t_vec:?}, n={:?}",
            hit.world_normal
        );
    }

    #[test]
    fn matcraft_p2_uv_gbuffer_dilation_across_seam_pull_push_and_all_9_bake_maps() {
        // 1. RoundedCube has 6 non-overlapping UV islands with real gutters + 3D seams!
        let cube = build_primitive_mesh(&Primitive3D::RoundedCube {
            size: [1.6, 1.6, 1.6],
            radius: 0.2,
            segments: 6,
        });
        let cfg = MeshBakeConfig {
            width: 64,
            height: 64,
            maps: MeshBakeMapKind::ALL.to_vec(),
            ao_samples: 8,
            thickness_samples: 8,
            padding_px: 8,
            pull_push: true,
            ..Default::default()
        };
        let baked = bake_mesh_maps(&cube, None, None, &cfg).unwrap();
        assert_eq!(baked.maps.len(), 9);
        assert!(
            baked.coverage_ratio > 0.35 && baked.coverage_ratio < 0.98,
            "RoundedCube 3x2 atlas should have real gutters to exercise padding: cov={}",
            baked.coverage_ratio
        );
        assert!(
            baked.seam_count > 0,
            "RoundedCube 6-face atlas must detect 3D UV seams for across-seam padding"
        );
        assert!(!baked.auto_unwrapped);

        // Pull-push padding fills 100% of gutter texels cleanly (zero NaN, valid unit-range data)
        let nrm = &baked.maps[&MeshBakeMapKind::TangentNormal];
        let avg_nz: f32 = nrm.pixels.iter().map(|p| p[2]).sum::<f32>() / (64.0 * 64.0);
        assert!(avg_nz > 0.85, "self-baked TangentNormal should stay +Z neutral, got {avg_nz}");

        // Curvature on RoundedCube should have strictly positive convex signal (> 0.52) on beveled edges
        let curv = &baked.maps[&MeshBakeMapKind::Curvature];
        let max_curv = curv.pixels.iter().map(|p| p[0]).fold(0.0_f32, f32::max);
        assert!(
            max_curv > 0.54,
            "RoundedCube beveled corners must register positive convex curvature, max={max_curv}"
        );

        // Position map spans near [0..1] along all 3 axes
        let pos = &baked.maps[&MeshBakeMapKind::Position];
        let min_x = pos.pixels.iter().map(|p| p[0]).fold(1.0_f32, f32::min);
        let max_x = pos.pixels.iter().map(|p| p[0]).fold(0.0_f32, f32::max);
        assert!(
            min_x < 0.12 && max_x > 0.88,
            "Position map should span [0..1]: min_x={min_x}, max_x={max_x}"
        );

        // Thickness on a closed solid is strictly > 0 and < 1
        let thick = &baked.maps[&MeshBakeMapKind::Thickness];
        let mean_thick: f32 = thick.pixels.iter().map(|p| p[0]).sum::<f32>() / (64.0 * 64.0);
        assert!(
            mean_thick > 0.15 && mean_thick < 0.99,
            "Closed RoundedCube thickness out of range: {mean_thick}"
        );

        // Contact sheet PNG encodes cleanly
        let sheet_png = baked.encode_contact_sheet_png(64).unwrap();
        assert!(sheet_png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. Auto-LSCM unwrap triggers automatically when baking an un-UV'd mesh!
        let mut no_uv_box = build_primitive_mesh(&Primitive3D::Box {
            size: [1.0, 1.0, 1.0],
            bevel: 0.0,
        });
        for v in &mut no_uv_box.vertices {
            v.uv = Vec2::new(0.0, 0.0);
        }
        let auto_baked = bake_mesh_maps(
            &no_uv_box,
            None,
            None,
            &MeshBakeConfig {
                width: 48,
                height: 48,
                maps: vec![MeshBakeMapKind::AmbientOcclusion, MeshBakeMapKind::Position],
                ao_samples: 6,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(auto_baked.auto_unwrapped, "un-UV'd mesh must trigger auto-LSCM unwrap");
        assert!(auto_baked.coverage_ratio > 0.2);
    }

    #[test]
    fn matcraft_p2_high_to_low_cage_bake_and_spot_welded_displacement_zero_cracks() {
        // 1. High-Poly bumpy displaced sphere -> Low-Poly smooth sphere cage bake!
        let low = build_primitive_mesh(&Primitive3D::Sphere {
            radius: 1.0,
            segments: 16,
            rings: 12,
        });
        let mut high = build_primitive_mesh(&Primitive3D::Sphere {
            radius: 1.0,
            segments: 40,
            rings: 28,
        });
        // Add radial sinusoidal ridges onto high-poly sphere so normals & heights differ clearly from low-poly
        for v in &mut high.vertices {
            let bump = 0.045 * (v.pos.x * 12.0).sin() * (v.pos.y * 10.0).cos();
            v.pos = v.pos.add(v.normal.scale(bump));
        }
        // Recompute high-poly smooth normals from displaced geometry
        let hp_groups = WeldedVertexGroups::build(&high.vertices, 1e-4);
        let hp_normals = compute_welded_cage_normals(&high, &hp_groups);
        for (v, n) in high.vertices.iter_mut().zip(hp_normals) {
            v.normal = n;
        }

        let cfg = MeshBakeConfig {
            width: 64,
            height: 64,
            maps: vec![
                MeshBakeMapKind::TangentNormal,
                MeshBakeMapKind::Height,
                MeshBakeMapKind::AmbientOcclusion,
                MeshBakeMapKind::BentNormal,
            ],
            ao_samples: 8,
            cage_distance: 0.12,
            ..Default::default()
        };
        let transfer = bake_mesh_maps(&low, Some(&high), None, &cfg).unwrap();
        let tn = &transfer.maps[&MeshBakeMapKind::TangentNormal];
        let hm = &transfer.maps[&MeshBakeMapKind::Height];
        // TangentNormal must capture real non-flat X/Y slope detail from the high-poly ridges!
        let max_xy_dev = tn
            .pixels
            .iter()
            .map(|p| (p[0] - 0.5).abs().max((p[1] - 0.5).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            max_xy_dev > 0.08,
            "High->Low cage bake should capture tangent-normal slopes, max_xy_dev={max_xy_dev}"
        );
        // Height map must show both positive and negative cage displacement around 0.5!
        let h_min = hm.pixels.iter().map(|p| p[0]).fold(1.0_f32, f32::min);
        let h_max = hm.pixels.iter().map(|p| p[0]).fold(0.0_f32, f32::max);
        assert!(
            h_max - h_min > 0.15,
            "High->Low height transfer should span ridges/valleys: [{h_min}..{h_max}]"
        );

        // 2. 0.1 mm CSR Spot-Welded Height Displacement on a UV-seamed RoundedCube produces
        //    ZERO seam cracking across every coincident UV-split vertex pair!
        let mut rc = build_primitive_mesh(&Primitive3D::RoundedCube {
            size: [1.4, 1.4, 1.4],
            radius: 0.16,
            segments: 6,
        });
        let pre_groups = WeldedVertexGroups::build(&rc.vertices, DEFAULT_SPOT_WELD_EPS);
        assert!(
            pre_groups.num_groups < rc.vertices.len(),
            "RoundedCube should have UV-split seam vertices"
        );

        // Non-periodic gradient height texture (different values at different UV seams!)
        let mut h_pixels = Vec::with_capacity(64 * 64);
        for y in 0..64 {
            for x in 0..64 {
                let v = (x as f32 / 63.0) * 0.7 + (y as f32 / 63.0) * 0.3;
                h_pixels.push([v, v, v, 1.0]);
            }
        }
        let h_tex = Texture2D {
            width: 64,
            height: 64,
            pixels: h_pixels,
        };
        let orig_positions: Vec<Vec3> = rc.vertices.iter().map(|v| v.pos).collect();
        displace_mesh_by_height_map(&mut rc, &h_tex, 0.12, 0.5, DEFAULT_SPOT_WELD_EPS);

        // Verify actual geometric displacement occurred
        let max_move = rc
            .vertices
            .iter()
            .zip(&orig_positions)
            .map(|(v, &p0)| v.pos.sub(p0).len_sq().sqrt())
            .fold(0.0_f32, f32::max);
        assert!(max_move > 0.02, "expected real displacement, max_move={max_move}");

        // Verify ZERO seam cracks: every pair of vertices that was welded before displacement
        // moved by the EXACT same vector and remains within `DEFAULT_SPOT_WELD_EPS`!
        let mut max_seam_gap = 0.0_f32;
        for gid in 0..pre_groups.num_groups {
            let sl = pre_groups.group_slice(gid);
            if sl.len() < 2 {
                continue;
            }
            let p_ref = rc.vertices[sl[0] as usize].pos;
            for &vi in &sl[1..] {
                let gap = rc.vertices[vi as usize].pos.sub(p_ref).len_sq().sqrt();
                max_seam_gap = max_seam_gap.max(gap);
            }
        }
        assert!(
            max_seam_gap <= DEFAULT_SPOT_WELD_EPS * 1.01,
            "Spot-welded displacement cracked a UV seam! max_seam_gap={max_seam_gap}"
        );
    }

    #[test]
    fn matcraft_p2_studio_primitives_material_ball_rounded_cube_cloth_drape_and_dsl() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let prims: [(&str, Primitive3D); 3] = [
            (
                "material_ball",
                Primitive3D::MaterialBall {
                    radius: 1.0,
                    segments: 32,
                },
            ),
            (
                "rounded_cube",
                Primitive3D::RoundedCube {
                    size: [1.5, 1.5, 1.5],
                    radius: 0.2,
                    segments: 6,
                },
            ),
            (
                "cloth_drape",
                Primitive3D::ClothDrape {
                    width: 2.0,
                    depth: 2.0,
                    subdivisions: 24,
                    folds: 9,
                },
            ),
        ];

        for (label, prim) in &prims {
            let mesh = build_primitive_mesh(prim);
            assert!(mesh.indices.len() > 100, "{label} should be well-tessellated");
            let vol = mesh_signed_volume(&mesh);
            assert!(
                vol > 0.05,
                "{label} must be watertight with positive outward volume, got {vol}"
            );
            for v in &mesh.vertices {
                assert!(
                    (0.0..=1.0).contains(&v.uv.x) && (0.0..=1.0).contains(&v.uv.y),
                    "{label} UV out of [0,1]^2: {:?}",
                    v.uv
                );
            }
        }

        // Verify DSL compilation of all 3 studio primitives + `mat(preset=...)`
        let script = r##"
            ball = material_ball(1.0, seg=32) | at(-2.2, 0, 0) | mat(preset="brushed_gold", mat_size=64)
            rc = rounded_cube(1.4, 1.4, 1.4, r=0.18) | at(0, 0.7, 0) | mat(preset="ceramic_tile", mat_size=64)
            drape = cloth_drape(1.8, 1.8, sub=20, folds=8) | at(2.2, 0.8, 0) | mat(preset="woven_fabric", mat_size=64)
        "##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());
        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        assert_eq!(flat.meshes.len(), 3);
        assert!(flat.meshes.iter().all(|m| m.material.base_color_map.is_some()));
    }

    #[test]
    fn matcraft_p3_multi_layer_stack_all_7_projections_height_mask_rnm_and_anchor_micro_detail() {
        let cube = build_primitive_mesh(&Primitive3D::RoundedCube {
            size: [1.5, 1.5, 1.5],
            radius: 0.18,
            segments: 6,
        });

        // Exercise ALL 7 ProjectionMode3D modes, Fill, Procedural, MaterialGraph, Group,
        // HeightMaskSpec, Height-to-Normal RNM, and Anchor -> AnchorMicroDetail!
        let projections = [
            ProjectionMode3D::Uv,
            ProjectionMode3D::Triplanar { scale: 2.0, sharpness: 4.0, offset: [0.0; 3] },
            ProjectionMode3D::Planar { origin: [0.0; 3], direction: [0.0, 0.0, 1.0], up: [0.0, 1.0, 0.0], size: [1.5, 1.5], backface_fade: 0.4 },
            ProjectionMode3D::Cylindrical { axis: 1, scale_u: 2.0, scale_v: 1.0 },
            ProjectionMode3D::Spherical { scale_u: 2.0, scale_v: 1.0 },
            ProjectionMode3D::Box6 { scale: 2.0, offset: [0.0; 3] },
            ProjectionMode3D::Warp { scale: 1.5, warp_strength: 0.12, warp_freq: 3.0, seed: 9 },
        ];
        for (pi, &proj) in projections.iter().enumerate() {
            let spec = TextureStackSpec {
                name: format!("proj_test_{pi}"),
                size: 48,
                height_to_normal_strength: 4.0,
                layers: vec![TextureLayer3D {
                    name: "mat_layer".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Replace,
                    projection: proj,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::MaterialGraph {
                        preset: Some("brushed_steel".into()),
                        graph: None,
                        seed: 42,
                        height_scale: 0.6,
                    },
                }],
                ..Default::default()
            };
            let (set, _) = compose_texture_stack(&cube, None, None, &spec).unwrap();
            assert_eq!(set.map_width, 48);
            assert!(set.base_color.pixels.iter().all(|p| p[0].is_finite()));
        }

        // Full stack: Base Procedural -> Stamped Bolt Decal -> Anchor("bolts") ->
        // Group(HeightMask + AnchorMicroDetail wear around bolt!) -> verify Height-to-Normal RNM!
        let stack = TextureStackSpec {
            name: "anchor_rnm_test".into(),
            size: 64,
            height_to_normal_strength: 6.0,
            layers: vec![
                TextureLayer3D {
                    name: "base_paint".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Replace,
                    projection: ProjectionMode3D::Triplanar { scale: 2.0, sharpness: 4.0, offset: [0.0; 3] },
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::Procedural {
                        pattern: StackProceduralKind::Fbm,
                        color_a: "#2d4a66".into(),
                        color_b: "#1a2b3c".into(),
                        roughness_a: 0.35,
                        roughness_b: 0.65,
                        metallic: 0.1,
                        scale: 3.0,
                        height_amp: 0.25,
                        seed: 11,
                    },
                },
                TextureLayer3D {
                    name: "stamped_bolt".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Add,
                    projection: ProjectionMode3D::Uv,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::Decal {
                        origin: [0.0, 0.0, 0.75],
                        direction: [0.0, 0.0, 1.0],
                        up: [0.0, 1.0, 0.0],
                        size: [0.6, 0.6],
                        depth: 0.6,
                        shape: DecalStampShape::Bolt,
                        image_path: None,
                        color: "#7a828c".into(),
                        roughness: 0.28,
                        metallic: 0.92,
                        height: 0.8,
                        symmetry: SymmetryMode3D::None,
                    },
                },
                TextureLayer3D {
                    name: "publish_bolts".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Add,
                    projection: ProjectionMode3D::Uv,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::Anchor {
                        anchor_id: "bolts".into(),
                    },
                },
                TextureLayer3D {
                    name: "bolt_wear_group".into(),
                    visible: true,
                    opacity: 0.9,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Add,
                    projection: ProjectionMode3D::Uv,
                    uv_transform: UvTransform2D::default(),
                    height_mask: Some(HeightMaskSpec {
                        offset: 0.05,
                        contrast: 6.0,
                        invert: false,
                    }),
                    masks: vec![SmartMaskOp::AnchorMicroDetail {
                        anchor_id: "bolts".into(),
                        source: AnchorSourceChannel::Curvature,
                        contrast: 2.0,
                        blur_px: 1.0,
                        invert: false,
                        combine: MaskCombineMode::Multiply,
                    }],
                    kind: TextureLayerKind::Group {
                        children: vec![TextureLayer3D {
                            name: "edge_chip".into(),
                            visible: true,
                            opacity: 1.0,
                            blend_mode: crate::photo_ops::BlendMode::Normal,
                            height_blend: HeightBlendMode::Add,
                            projection: ProjectionMode3D::Uv,
                            uv_transform: UvTransform2D::default(),
                            height_mask: None,
                            masks: Vec::new(),
                            kind: TextureLayerKind::Fill {
                                color: "#e8ecf2".into(),
                                roughness: 0.18,
                                metallic: 0.95,
                                height: 0.15,
                                emissive: None,
                                emissive_strength: 0.0,
                            },
                        }],
                    },
                },
            ],
            ..Default::default()
        };
        let (set, _) = compose_texture_stack(&cube, None, None, &stack).unwrap();
        // Verify Height-to-Normal RNM propagated real non-flat slopes from the stamped bolt height!
        let max_nrm_tilt = set
            .normal
            .pixels
            .iter()
            .map(|p| (p[0] - 0.5).abs().max((p[1] - 0.5).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            max_nrm_tilt > 0.15,
            "Height-to-Normal RNM should transfer stamped bolt relief: max_tilt={max_nrm_tilt}"
        );
        // Verify bright metallic anchor-wear pixels were produced
        let high_metal_px = set.metallic.pixels.iter().filter(|p| p[0] > 0.7).count();
        assert!(
            high_metal_px > 20,
            "Bolt decal + AnchorMicroDetail group should write metallic pixels: {high_metal_px}"
        );
    }

    #[test]
    fn matcraft_p3_smart_masks_edge_wear_cavity_dirt_topdown_dripping_rust_uv_border_id_thickness() {
        let ball = build_primitive_mesh(&Primitive3D::MaterialBall {
            radius: 1.0,
            segments: 32,
        });
        let baked = bake_mesh_maps(
            &ball,
            None,
            None,
            &MeshBakeConfig {
                width: 64,
                height: 64,
                maps: MeshBakeMapKind::ALL.to_vec(),
                ao_samples: 10,
                thickness_samples: 8,
                ..Default::default()
            },
        )
        .unwrap();

        let eval_mask_color = |op: SmartMaskOp| -> BakedMaterialSet {
            let spec = TextureStackSpec {
                name: "mask_probe".into(),
                size: 64,
                height_to_normal_strength: 0.0,
                layers: vec![
                    TextureLayer3D {
                        name: "black".into(),
                        visible: true,
                        opacity: 1.0,
                        blend_mode: crate::photo_ops::BlendMode::Normal,
                        height_blend: HeightBlendMode::Replace,
                        projection: ProjectionMode3D::Uv,
                        uv_transform: UvTransform2D::default(),
                        height_mask: None,
                        masks: Vec::new(),
                        kind: TextureLayerKind::Fill {
                            color: "#000000".into(),
                            roughness: 0.5,
                            metallic: 0.0,
                            height: 0.0,
                            emissive: None,
                            emissive_strength: 0.0,
                        },
                    },
                    TextureLayer3D {
                        name: "white_masked".into(),
                        visible: true,
                        opacity: 1.0,
                        blend_mode: crate::photo_ops::BlendMode::Normal,
                        height_blend: HeightBlendMode::Replace,
                        projection: ProjectionMode3D::Uv,
                        uv_transform: UvTransform2D::default(),
                        height_mask: None,
                        masks: vec![op],
                        kind: TextureLayerKind::Fill {
                            color: "#ffffff".into(),
                            roughness: 0.5,
                            metallic: 0.0,
                            height: 0.0,
                            emissive: None,
                            emissive_strength: 0.0,
                        },
                    },
                ],
                ..Default::default()
            };
            compose_texture_stack(&ball, Some(&baked), None, &spec).unwrap().0
        };

        // 1. TopDown (+Y) must be significantly brighter near north pole (low V) than underside!
        let td = eval_mask_color(SmartMaskOp::TopDown {
            direction: [0.0, 1.0, 0.0],
            threshold: 0.55,
            softness: 0.25,
            height_bias: 0.2,
            noise_breakup: 0.0,
            seed: 1,
            combine: MaskCombineMode::Multiply,
        });
        let td_px = &td.base_color.pixels;
        let top_avg: f32 = (2..6)
            .flat_map(|y| (4..60).map(move |x| td_px[y * 64 + x][0]))
            .sum::<f32>()
            / (4.0 * 56.0);
        let bot_avg: f32 = (32..36)
            .flat_map(|y| (4..60).map(move |x| td_px[y * 64 + x][0]))
            .sum::<f32>()
            / (4.0 * 56.0);
        assert!(
            top_avg > bot_avg + 0.35,
            "TopDown (+Y) should light top pole > bottom: top={top_avg}, bot={bot_avg}"
        );

        // 2. EdgeWear, CavityDirt, DrippingRust, UvBorderDistance, MaterialIdMask, ThicknessMask
        //    all execute cleanly with non-degenerate variance!
        let masks_to_check = [
            (
                "EdgeWear",
                SmartMaskOp::EdgeWear {
                    level: 0.5,
                    contrast: 0.5,
                    edges_smoothness: 0.4,
                    ao_masking: 0.4,
                    grunge_amount: 0.3,
                    grunge_scale: 4.0,
                    seed: 7,
                    combine: MaskCombineMode::Multiply,
                },
            ),
            (
                "CavityDirt",
                SmartMaskOp::CavityDirt {
                    level: 0.55,
                    contrast: 0.45,
                    edges_masking: 0.4,
                    grunge_amount: 0.3,
                    grunge_scale: 4.0,
                    seed: 9,
                    combine: MaskCombineMode::Multiply,
                },
            ),
            (
                "DrippingRust",
                SmartMaskOp::DrippingRust {
                    spreading: 0.55,
                    contrast: 0.5,
                    drips_intensity: 0.7,
                    drips_samples: 12,
                    axis: 1,
                    seed: 13,
                    combine: MaskCombineMode::Multiply,
                },
            ),
            (
                "UvBorderDistance",
                SmartMaskOp::UvBorderDistance {
                    distance: 0.2,
                    balance: 0.5,
                    contrast: 0.5,
                    invert: false,
                    combine: MaskCombineMode::Multiply,
                },
            ),
            (
                "MaterialIdMask",
                SmartMaskOp::MaterialIdMask {
                    target_id: 1,
                    tolerance: 0.1,
                    combine: MaskCombineMode::Multiply,
                },
            ),
            (
                "ThicknessMask",
                SmartMaskOp::ThicknessMask {
                    threshold: 0.5,
                    contrast: 0.4,
                    invert: true,
                    combine: MaskCombineMode::Multiply,
                },
            ),
        ];
        for (label, op) in masks_to_check {
            let out = eval_mask_color(op);
            let lo = out.base_color.pixels.iter().map(|p| p[0]).fold(1.0_f32, f32::min);
            let hi = out.base_color.pixels.iter().map(|p| p[0]).fold(0.0_f32, f32::max);
            assert!(
                hi - lo > 0.1,
                "Smart mask `{label}` should produce localized variation, got [{lo}..{hi}]"
            );
        }
    }

    #[test]
    fn matcraft_p3_seam_free_3d_decals_brush_strokes_mirror_radial_symmetry_and_dsl_glb_roundtrip() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let cube = build_primitive_mesh(&Primitive3D::RoundedCube {
            size: [1.6, 1.6, 1.6],
            radius: 0.15,
            segments: 6,
        });

        // 1. Paint a single 3D stroke on +X face with Mirror-X symmetry -> BOTH +X and -X UV islands
        //    must receive vivid vermilion paint across distinct UV charts!
        let sym_spec = TextureStackSpec {
            name: "sym_paint".into(),
            size: 64,
            height_to_normal_strength: 3.0,
            layers: vec![
                TextureLayer3D {
                    name: "base".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Replace,
                    projection: ProjectionMode3D::Uv,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::Fill {
                        color: "#141417".into(),
                        roughness: 0.6,
                        metallic: 0.0,
                        height: 0.0,
                        emissive: None,
                        emissive_strength: 0.0,
                    },
                },
                TextureLayer3D {
                    name: "mirror_stroke".into(),
                    visible: true,
                    opacity: 1.0,
                    blend_mode: crate::photo_ops::BlendMode::Normal,
                    height_blend: HeightBlendMode::Add,
                    projection: ProjectionMode3D::Uv,
                    uv_transform: UvTransform2D::default(),
                    height_mask: None,
                    masks: Vec::new(),
                    kind: TextureLayerKind::PaintStrokes {
                        strokes: vec![PaintStroke3D {
                            points: vec![[0.8, -0.3, 0.0], [0.8, 0.3, 0.0]],
                            radius: 0.25,
                            hardness: 0.8,
                            flow: 1.0,
                            spacing: 0.0,
                            shape: DecalStampShape::Circle,
                            symmetry: SymmetryMode3D::Mirror {
                                axis: 0,
                                plane_offset: 0.0,
                            },
                        }],
                        color: "#ea5829".into(),
                        roughness: 0.25,
                        metallic: 0.0,
                        height: 0.4,
                        emissive: None,
                        emissive_strength: 0.0,
                    },
                },
            ],
            ..Default::default()
        };
        let (sym_set, _) = compose_texture_stack(&cube, None, None, &sym_spec).unwrap();
        // RoundedCube UV layout: face 1 (+X) is col=1, row=0; face 3 (-X) is col=0, row=1!
        let sample_island_red = |col: usize, row: usize| -> f32 {
            let x0 = col * 21 + 3;
            let x1 = (col + 1) * 21 - 3;
            let y0 = row * 32 + 4;
            let y1 = (row + 1) * 32 - 4;
            let mut max_r = 0.0_f32;
            for y in y0..y1 {
                for x in x0..x1 {
                    max_r = max_r.max(sym_set.base_color.pixels[y * 64 + x][0]);
                }
            }
            max_r
        };
        let pos_x_red = sample_island_red(1, 0);
        let neg_x_red = sample_island_red(0, 1);
        assert!(
            pos_x_red > 0.65 && neg_x_red > 0.65,
            "Mirror-X 3D brush stroke must paint both +X and -X UV islands: +X={pos_x_red}, -X={neg_x_red}"
        );

        // 2. Full ZStudio-Pipe DSL (`paint_layer | wear | dirt | rust | stamp`) -> `.glb` round-trip!
        let script = r##"hero = material_ball(1.0, seg=24) | paint_layer(preset="brushed_steel", proj="triplanar", size=64) | wear("#f0f2f5", metal=0.95, rough=0.18, level=0.55) | dirt("#2c221a", rough=0.88, level=0.45) | rust("#8c361a", rough=0.82, drips=0.6) | stamp([0, 1.32, 1.0], [0, 0, 1], shape="star", size=0.45, color="#ea5829", height=0.35)"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());
        let (glb, _) = export_scene3d_to_glb(&spec, 0.0, theme).unwrap();
        let parts = io::import_glb_scene_parts(&glb).unwrap();
        assert_eq!(parts.len(), 1);
        let mat = parts[0].material.as_ref().expect("textured GLB material missing");
        assert!(
            mat.base_color_map.is_some()
                && mat.normal_map.is_some()
                && mat.metallic_roughness_map.is_some(),
            "DSL texture_stack should embed BaseColor + Normal + ORM PNG maps into GLB"
        );
    }

    fn parse_glb_json_chunk(glb: &[u8]) -> serde_json::Value {
        assert!(glb.len() > 28 && &glb[0..4] == b"glTF", "invalid GLB header");
        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        serde_json::from_slice(&glb[20..20 + json_len]).expect("valid glTF JSON chunk")
    }

    fn build_sample_character_glb(theme: &DocumentTheme) -> Vec<u8> {
        let base_spec = Scene3DSpec {
            objects: vec![
                Object3D {
                    id: Some("Cat_Body".into()),
                    geometry: Some(Primitive3D::Sphere {
                        radius: 0.45,
                        segments: 16,
                        rings: 12,
                    }),
                    position: [0.0, 0.35, 0.0],
                    ..Default::default()
                },
                Object3D {
                    id: Some("Cat_Head".into()),
                    geometry: Some(Primitive3D::Sphere {
                        radius: 0.30,
                        segments: 16,
                        rings: 12,
                    }),
                    position: [0.0, 0.92, 0.08],
                    ..Default::default()
                },
                Object3D {
                    id: Some("Cat_Eye_L".into()),
                    geometry: Some(Primitive3D::Sphere {
                        radius: 0.06,
                        segments: 10,
                        rings: 8,
                    }),
                    position: [-0.11, 0.96, 0.34],
                    ..Default::default()
                },
                Object3D {
                    id: Some("Cat_Ear_L".into()),
                    geometry: Some(Primitive3D::Cone {
                        radius: 0.11,
                        height: 0.24,
                        segments: 10,
                    }),
                    position: [-0.18, 1.24, 0.06],
                    ..Default::default()
                },
                Object3D {
                    id: Some("Cat_Tail".into()),
                    geometry: Some(Primitive3D::Capsule {
                        radius: 0.07,
                        length: 0.55,
                        segments: 10,
                        rings: 6,
                    }),
                    position: [0.0, 0.42, -0.52],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (glb, _) = export_scene3d_to_glb(&base_spec, 0.0, theme).expect("character GLB");
        glb
    }

    #[test]
    fn per_part_stats_inventory_and_glob_alternation_matching() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let char_glb = build_sample_character_glb(theme);
        let b64 = crate::render_svg::encode_base64(&char_glb);
        let import_spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("imported_mesh".into()),
                geometry: Some(Primitive3D::ImportMesh {
                    format: Export3DFormat::Glb,
                    data_base64: Some(b64),
                    text_data: None,
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let flat = flatten_scene3d(&import_spec, 0.0, theme).unwrap();
        let stats = flat.stats();
        assert_eq!(stats.parts.len(), 5, "all 5 imported GLB sub-parts must be inventoried");
        let head = stats
            .parts
            .iter()
            .find(|p| p.name == "Cat_Head")
            .expect("Cat_Head summary missing");
        assert!(head.triangle_count > 100);
        assert!(
            (head.center[1] - 0.92).abs() < 0.03,
            "Cat_Head center Y should be ~0.92, got {:?}",
            head.center
        );

        // Multi-pattern `|` alternation + zero-regex Glob matching
        assert!(PartMatchMode3D::Contains.matches("Cat_Head", "Head|Ear|Eye"));
        assert!(PartMatchMode3D::Contains.matches("Cat_Ear_L", "Head|Ear|Eye"));
        assert!(!PartMatchMode3D::Contains.matches("Cat_Tail", "Head|Ear|Eye"));
        assert!(PartMatchMode3D::Glob.matches("Cat_Ear_L", "cat_ear_?"));
        assert!(!PartMatchMode3D::Glob.matches("Cat_Head", "cat_ear_?"));
        assert!(PartMatchMode3D::Glob.matches("Cat_Tail", "*head*|*tail"));
    }

    #[test]
    fn hierarchical_part_groups_nested_gltf_pivot_nodes_and_dsl() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let char_glb = build_sample_character_glb(theme);
        let b64 = crate::render_svg::encode_base64(&char_glb);

        // Author hierarchical parent-child rig via ZStudio-Pipe DSL (`part_group` + `kf_group`)
        let dsl_src = r##"
part_group("BodyPivot", members=["Cat_Body|Cat_Tail"], bob=0.06, freq=1.0)
part_group("HeadPivot", members=["Head|Eye"], parent="BodyPivot", pivot=[0.0, 0.78, 0.05])
kf_group("HeadPivot", 0.0, rot=[0, 0, 0])
kf_group("HeadPivot", 1.0, rot=[0, 28, 0])
kf_group("HeadPivot", 2.0, rot=[0, 0, 0])
part_group("EarLPivot", members=["*ear_l"], parent="HeadPivot", mode="glob", sway=[14, 0, 0], freq=2.0)
"##;
        let compiled = compile_zstudio_dsl(dsl_src, &std::collections::BTreeMap::new()).unwrap();
        assert_eq!(compiled.part_groups.len(), 3);
        let mut spec = compiled.into_scene_spec(Scene3DSpec {
            objects: vec![Object3D {
                id: Some("imported_mesh".into()),
                geometry: Some(Primitive3D::ImportMesh {
                    format: Export3DFormat::Glb,
                    data_base64: Some(b64),
                    text_data: None,
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(spec.has_animations());

        // CPU flatten verifies parent-child propagation to Cat_Ear_L (check ear centroid at x=-0.18!)
        let f0 = flatten_scene3d(&spec, 0.0, theme).unwrap();
        let f1 = flatten_scene3d(&spec, 1.0, theme).unwrap();
        let ear0 = f0.meshes.iter().find(|m| m.name == "Cat_Ear_L").unwrap();
        let ear1 = f1.meshes.iter().find(|m| m.name == "Cat_Ear_L").unwrap();
        let centroid = |m: &WorldMesh| -> Vec3 {
            let sum = m.vertices.iter().fold(Vec3::ZERO, |acc, v| acc.add(v.pos));
            sum.scale(1.0 / (m.vertices.len().max(1) as f32))
        };
        let ear_delta = centroid(ear1).sub(centroid(ear0)).length();
        assert!(
            ear_delta > 0.08,
            "Cat_Ear_L centroid must inherit HeadPivot 28° rotation (~0.087), got delta={ear_delta}"
        );

        // Export animated GLB and verify true nested glTF 2.0 parent-child Empty pivot nodes!
        let (anim_glb, anim_stats) = export_animated_scene3d_to_glb(&spec, 2.0, 12, theme).unwrap();
        assert_eq!(anim_stats.parts.len(), 5);
        let gltf = parse_glb_json_chunk(&anim_glb);
        let nodes = gltf["nodes"].as_array().expect("nodes array");
        let find_node = |name: &str| -> usize {
            nodes
                .iter()
                .position(|n| n["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("node `{name}` missing from glTF"))
        };
        let body_piv = find_node("BodyPivot");
        let head_piv = find_node("HeadPivot");
        let ear_piv = find_node("EarLPivot");
        let body_mesh = find_node("Cat_Body");
        let head_mesh = find_node("Cat_Head");
        let ear_mesh = find_node("Cat_Ear_L");

        // All 3 pivot nodes must be true Empty nodes (no `mesh`) with nested `children`
        assert!(nodes[body_piv].get("mesh").is_none());
        assert!(nodes[head_piv].get("mesh").is_none());
        assert!(nodes[ear_piv].get("mesh").is_none());
        let children_of = |idx: usize| -> Vec<usize> {
            nodes[idx]["children"]
                .as_array()
                .expect("pivot node missing children")
                .iter()
                .filter_map(|v| v.as_u64().map(|u| u as usize))
                .collect()
        };
        assert!(children_of(body_piv).contains(&head_piv));
        assert!(children_of(body_piv).contains(&body_mesh));
        assert!(children_of(head_piv).contains(&ear_piv));
        assert!(children_of(head_piv).contains(&head_mesh));
        assert!(children_of(ear_piv).contains(&ear_mesh));

        // Scene roots must contain BodyPivot, NOT nested child pivots or grouped meshes!
        let scene_roots: Vec<usize> = gltf["scenes"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_u64().map(|u| u as usize))
            .collect();
        assert!(scene_roots.contains(&body_piv));
        assert!(!scene_roots.contains(&head_piv));
        assert!(!scene_roots.contains(&ear_piv));
        assert!(!scene_roots.contains(&ear_mesh));

        // glTF animations[] must target the Empty rig pivot nodes
        let anims = gltf["animations"].as_array().expect("animations[] missing");
        assert!(!anims.is_empty());
        let animated_targets: Vec<usize> = anims[0]["channels"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|ch| ch["target"]["node"].as_u64().map(|u| u as usize))
            .collect();
        assert!(animated_targets.contains(&head_piv));
        assert!(animated_targets.contains(&ear_piv));
        let _ = &mut spec;
    }

    #[test]
    fn imported_glb_skeletal_skinning_fabrik_ik_and_morph_targets_roundtrip() {
        let theme = zenko_zcraft::constants::resolve_theme(None);
        let char_glb = build_sample_character_glb(theme);
        let b64 = crate::render_svg::encode_base64(&char_glb);

        let skel = Skeleton3D {
            name: "cat_rig".into(),
            bones: vec![
                Bone3D {
                    name: "root_spine".into(),
                    parent: None,
                    rest_position: [0.0, 0.35, 0.0],
                    ..Default::default()
                },
                Bone3D {
                    name: "neck".into(),
                    parent: Some(0),
                    rest_position: [0.0, 0.55, 0.05],
                    keyframes: vec![
                        Keyframe3D {
                            time_sec: 0.0,
                            rotation_deg: Some([0.0, 0.0, 0.0]),
                            ..Default::default()
                        },
                        Keyframe3D {
                            time_sec: 1.0,
                            rotation_deg: Some([0.0, 0.0, 22.0]),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Bone3D {
                    name: "tail_tip".into(),
                    parent: Some(0),
                    rest_position: [0.0, 0.15, -0.55],
                    ..Default::default()
                },
            ],
            inverse_bind_matrices: Vec::new(),
            ik_chains: vec![IkChain3D {
                name: "tail_ik".into(),
                bone_indices: vec![0, 2],
                target: [0.22, 0.55, -0.52],
                target_keyframes: vec![
                    Keyframe3D {
                        time_sec: 0.0,
                        position: [-0.22, 0.55, -0.52].into(),
                        ..Default::default()
                    },
                    Keyframe3D {
                        time_sec: 1.0,
                        position: [0.22, 0.55, -0.52].into(),
                        ..Default::default()
                    },
                ],
                pole_target: None,
                iterations: 8,
                tolerance: 0.002,
            }],
        };

        let spec = Scene3DSpec {
            objects: vec![Object3D {
                id: Some("imported_mesh".into()),
                geometry: Some(Primitive3D::ImportMesh {
                    format: Export3DFormat::Glb,
                    data_base64: Some(b64),
                    text_data: None,
                }),
                skeleton: Some("cat_rig".into()),
                morph_targets: vec![MorphTarget3D {
                    name: "puff".into(),
                    position_deltas: Vec::new(),
                    normal_deltas: None,
                    uniform_scale_delta: Some([0.15, 0.15, 0.15]),
                    weight: 0.5,
                }],
                ..Default::default()
            }],
            skeletons: vec![skel],
            ..Default::default()
        };

        // 1. Verify CPU LBS + FABRIK IK deforms imported GLB sub-parts cleanly (sample mid-cycle t=0.5 on 1.0s loop)
        let f0 = flatten_scene3d(&spec, 0.0, theme).unwrap();
        let f_mid = flatten_scene3d(&spec, 0.5, theme).unwrap();
        let head0 = f0.meshes.iter().find(|m| m.name == "Cat_Head").unwrap();
        let head1 = f_mid.meshes.iter().find(|m| m.name == "Cat_Head").unwrap();
        let max_disp = head0
            .vertices
            .iter()
            .zip(head1.vertices.iter())
            .map(|(a, b)| b.pos.sub(a.pos).length())
            .fold(0.0_f32, f32::max);
        assert!(
            max_disp > 0.03,
            "imported GLB sub-meshes must deform via LBS + FABRIK IK, max_disp={max_disp}"
        );

        // 2. Verify animated GLB exports skins[], JOINTS_0/WEIGHTS_0, morph targets & joint animations!
        let (glb, _) = export_animated_scene3d_to_glb(&spec, 1.0, 12, theme).unwrap();
        let gltf = parse_glb_json_chunk(&glb);
        assert_eq!(gltf["skins"].as_array().map(Vec::len), Some(1));
        let prim0 = &gltf["meshes"][0]["primitives"][0];
        assert!(prim0["attributes"].get("JOINTS_0").is_some());
        assert!(prim0["attributes"].get("WEIGHTS_0").is_some());
        assert!(prim0.get("targets").is_some());
        let anims = gltf["animations"].as_array().expect("joint animations missing");
        assert!(!anims.is_empty());
        assert!(!anims[0]["channels"].as_array().unwrap().is_empty());
    }

    #[test]
    fn organic_parametric_surface_uv_dsl_fn_and_uv_character_painting_glb() {
        let theme = zenko_zcraft::constants::resolve_theme(None);

        // 1. Compiled MathExpr accuracy check
        let expr = MathExpr::compile("mix(0.5, 1.5, smoothstep(0.0, 1.0, u)) + sin(pi * v) * 0.25^2").unwrap();
        let val = expr.eval(0.5, 0.5);
        assert!((val - (1.0 + 0.0625)).abs() < 1e-6, "got {val}");

        // 2. Organic sculpted `surface_uv` + `surface_fn` + full declarative UV character painting via DSL
        let script = r##"
def cheek_orb(u, v): [0.42 * sin(pi * v) * cos(tau * u), 0.36 * cos(pi * v), 0.40 * sin(pi * v) * sin(tau * u)]
cat_head = surface_uv("(0.52 + 0.06*sin(pi*v)*cos(2*tau*u))*sin(pi*v)*cos(tau*u)", "0.46*cos(pi*v)", "0.48*sin(pi*v)*sin(tau*u)", u=32, v=24, closed_u=true) | paint_uv(base="#f2b872", size=128, rough=0.80) | paint_fur(color="#c47d3b", opacity=0.22) | paint_stripes(color="#6b3e1b", freq=5, duty=0.32, v_bounds=[0.0, 0.45], opacity=0.8) | paint_chevron(0.5, 0.24, 0.22, 0.12, color="#522c12", count=3) | paint_iris(0.36, 0.52, 0.09, color="#3ca868", mirror_u=true, rough=0.06) | paint_ellipse(0.30, 0.64, 0.05, 0.03, color="#f28898", opacity=0.6, mirror_u=true) | paint_stroke([[0.45, 0.68], [0.50, 0.71], [0.55, 0.68]], color="#221618", w=0.018)
companion = surface_fn("cheek_orb", u=20, v=14, closed_u=true) | at(1.2, 0.0, 0.0) | mat(color="#ea5829", rough=0.4)
"##;
        let compiled = compile_zstudio_dsl(script, &std::collections::BTreeMap::new()).unwrap();
        let spec = compiled.into_scene_spec(Scene3DSpec::default());
        let flat = flatten_scene3d(&spec, 0.0, theme).unwrap();
        let head = flat.meshes.iter().find(|m| m.name == "cat_head").unwrap();
        let companion = flat.meshes.iter().find(|m| m.name == "companion").unwrap();
        assert!(head.indices.len() >= 1000 && companion.indices.len() >= 400);

        // Verify positive outward signed volume on closed organic parametric surface
        let head_raw = geometry::RawMesh {
            vertices: head.vertices.clone(),
            indices: head.indices.clone(),
        };
        assert!(
            mesh_signed_volume(&head_raw) > 0.1,
            "closed parametric surface must have positive outward volume"
        );

        // Verify baked UV paint maps (distinct eye iris green + low roughness vs matte fur)
        let albedo = head.material.base_color_map.as_ref().expect("UV paint albedo missing");
        let orm = head
            .material
            .metallic_roughness_map
            .as_ref()
            .expect("UV paint roughness ORM missing");
        let eye_left = albedo.sample_bilinear(Vec2::new(0.36 + 0.05, 0.52));
        let eye_right = albedo.sample_bilinear(Vec2::new(1.0 - (0.36 + 0.05), 0.52));
        assert!(
            (eye_left[1] - eye_right[1]).abs() < 0.08 && eye_left[1] > eye_left[0],
            "mirror_u RadialIris must paint symmetric green irises: L={eye_left:?}, R={eye_right:?}"
        );
        let eye_rough = orm.sample_bilinear(Vec2::new(0.36, 0.52))[1];
        let fur_rough = orm.sample_bilinear(Vec2::new(0.08, 0.88))[1];
        assert!(
            eye_rough < 0.20 && fur_rough > 0.70,
            "glossy iris roughness ({eye_rough}) must contrast matte fur ({fur_rough})"
        );

        // Verify full GLB round-trip preserves embedded UV-painted textures!
        let (glb, stats) = export_scene3d_to_glb(&spec, 0.0, theme).unwrap();
        assert_eq!(stats.parts.len(), 2);
        let imported = io::import_glb_scene_parts(&glb).unwrap();
        let imp_head = imported.iter().find(|p| p.name == "cat_head").unwrap();
        let imp_mat = imp_head.material.as_ref().expect("imported GLB material missing");
        assert!(imp_mat.base_color_map.is_some() && imp_mat.metallic_roughness_map.is_some());
    }
}
