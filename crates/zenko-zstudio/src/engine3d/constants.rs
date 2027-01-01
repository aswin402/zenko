//! Centralized declarative constants, physical tables, softbox studio rigs, and limits
//! for ZStudio's native pure-Rust 3D PBR/CAD/Raytracing engine (zero scattered magic numbers).

/// Tile dimension in pixels for L1/L2-cache-resident parallel software rasterization.
pub const TILE_SIZE: usize = 32;
pub const TILE_PIXELS: usize = TILE_SIZE * TILE_SIZE;
pub const MAX_RASTER_THREADS: usize = 8;

/// Scene safety & memory bounds.
pub const MAX_3D_TRIANGLES: usize = 350_000;
pub const MAX_3D_DEPTH: usize = 24;
pub const MAX_3D_PATTERN_COPIES: u16 = 64;
pub const MAX_3D_INSTANCES: usize = 4_096;
pub const MAX_3D_POINTS: usize = 8_192;
pub const MAX_3D_BONES: usize = 128;
pub const MAX_3D_MORPH_TARGETS: usize = 32;
pub const MAX_3D_CLIPPING_PLANES: usize = 8;
pub const MAX_3D_ANIMATION_CLIPS: usize = 32;
pub const MAX_3D_PART_GROUPS: usize = 64;
pub const MAX_STATS_PART_SUMMARIES: usize = 64;
pub const MIN_PARAMETRIC_SURFACE_STEPS: u16 = 4;
pub const MAX_PARAMETRIC_SURFACE_STEPS: u16 = 128;
pub const DEFAULT_PARAMETRIC_U_STEPS: u16 = 48;
pub const DEFAULT_PARAMETRIC_V_STEPS: u16 = 32;
pub const MIN_UV_PAINT_DIM: u32 = 32;
pub const MAX_UV_PAINT_DIM: u32 = 1024;
pub const DEFAULT_UV_PAINT_DIM: u32 = 512;
pub const MAX_UV_PAINT_LAYERS: usize = 64;
pub const MAX_SSAA_PIXEL_BUDGET: usize = 8_000_000;
pub const MAX_SDF_RESOLUTION: usize = 72;
pub const MIN_SDF_RESOLUTION: usize = 12;
pub const DEFAULT_SDF_RESOLUTION: usize = 36;

/// BVH & raytracing bounds.
pub const BVH_LEAF_MAX_TRIS: usize = 4;
pub const BVH_SAH_BINS: usize = 8;
pub const RAY_EPSILON: f32 = 1e-4;
pub const SHADOW_BIAS_BASE: f32 = 0.0025;

/// PMREM procedural HDRI cubemap geometry (64x64 base -> 6 mip levels: 64, 32, 16, 8, 4, 2).
pub const PMREM_BASE_SIZE: usize = 64;
pub const PMREM_MIP_LEVELS: usize = 6;
/// GGX importance samples per texel when prefiltering PMREM specular mips.
pub const PMREM_GGX_SAMPLES: u32 = 24;
/// Split-Sum DFG BRDF Integration LUT dimension (32x32, computed once via `OnceLock`).
pub const DFG_LUT_SIZE: usize = 32;
pub const DFG_LUT_SAMPLES: u32 = 64;
/// Maximum decoded external `.hdr` (Radiance RGBE) dimensions to keep memory strictly bounded.
pub const MAX_HDR_DIM: usize = 4096;
/// Maximum decoded embedded glTF 2D texture dimension.
pub const MAX_TEXTURE2D_DIM: usize = 2048;

/// Declarative studio softbox descriptor for Three.js / Google Filament `RoomEnvironment` IBL.
#[derive(Debug, Clone, Copy)]
pub struct SoftboxPanel {
    /// Unit direction vector from scene origin toward the softbox center.
    pub dir: [f32; 3],
    /// Angular half-width cosine threshold (higher = tighter specular reflection).
    pub cos_inner: f32,
    pub cos_outer: f32,
    /// Linear HDR RGB emission of this panel.
    pub radiance: [f32; 3],
}

/// Three.js / Google Filament inspired neutral studio lighting room (`EnvironmentPreset3D::Studio`).
pub const STUDIO_SOFTBOXES: &[SoftboxPanel] = &[
    // Overhead soft key cyclorama
    SoftboxPanel {
        dir: [0.18, 0.94, 0.28],
        cos_inner: 0.72,
        cos_outer: 0.38,
        radiance: [3.2, 3.12, 3.0],
    },
    // Warm camera-right hero softbox strip
    SoftboxPanel {
        dir: [0.76, 0.44, 0.48],
        cos_inner: 0.86,
        cos_outer: 0.62,
        radiance: [4.6, 4.25, 3.85],
    },
    // Cool camera-left fill bounce panel
    SoftboxPanel {
        dir: [-0.82, 0.28, 0.50],
        cos_inner: 0.78,
        cos_outer: 0.45,
        radiance: [1.65, 1.95, 2.55],
    },
    // Crisp rear rim strip for silhouette separation
    SoftboxPanel {
        dir: [-0.24, 0.46, -0.86],
        cos_inner: 0.88,
        cos_outer: 0.66,
        radiance: [3.8, 3.05, 2.7],
    },
];

/// High-contrast Obsidian Vermilion cyber/neon studio (`EnvironmentPreset3D::NightNeon`).
pub const NIGHT_NEON_SOFTBOXES: &[SoftboxPanel] = &[
    SoftboxPanel {
        dir: [0.78, 0.36, 0.52],
        cos_inner: 0.90,
        cos_outer: 0.68,
        radiance: [6.4, 2.0, 0.75],
    },
    SoftboxPanel {
        dir: [-0.80, 0.40, 0.44],
        cos_inner: 0.88,
        cos_outer: 0.62,
        radiance: [0.85, 2.6, 5.2],
    },
    SoftboxPanel {
        dir: [0.0, 0.95, -0.30],
        cos_inner: 0.84,
        cos_outer: 0.50,
        radiance: [1.4, 1.35, 1.65],
    },
];

/// High-key clean white e-commerce infinity cove (`EnvironmentPreset3D::CleanWhite`).
pub const CLEAN_WHITE_SOFTBOXES: &[SoftboxPanel] = &[
    SoftboxPanel {
        dir: [0.0, 0.98, 0.15],
        cos_inner: 0.55,
        cos_outer: 0.15,
        radiance: [3.4, 3.4, 3.4],
    },
    SoftboxPanel {
        dir: [0.75, 0.42, 0.51],
        cos_inner: 0.82,
        cos_outer: 0.50,
        radiance: [3.9, 3.85, 3.8],
    },
    SoftboxPanel {
        dir: [-0.75, 0.42, 0.51],
        cos_inner: 0.82,
        cos_outer: 0.50,
        radiance: [3.1, 3.2, 3.35],
    },
];

/// Declarative descriptor table for analytical Nishita/Preetham sky & environment presets.
#[derive(Debug, Clone, Copy)]
pub struct EnvironmentDescriptor {
    pub zenith_rgb: [f32; 3],
    pub horizon_rgb: [f32; 3],
    pub ground_rgb: [f32; 3],
    pub default_sun_elevation_deg: f32,
    pub default_sun_azimuth_deg: f32,
    pub default_turbidity: f32,
    pub is_physical_sky: bool,
    pub softboxes: &'static [SoftboxPanel],
}

pub const ENV_DESC_STUDIO: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.16, 0.18, 0.22],
    horizon_rgb: [0.10, 0.10, 0.12],
    ground_rgb: [0.04, 0.04, 0.045],
    default_sun_elevation_deg: 48.0,
    default_sun_azimuth_deg: 38.0,
    default_turbidity: 2.0,
    is_physical_sky: false,
    softboxes: STUDIO_SOFTBOXES,
};

pub const ENV_DESC_DAYLIGHT: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.14, 0.36, 0.82],
    horizon_rgb: [0.68, 0.80, 0.94],
    ground_rgb: [0.12, 0.11, 0.10],
    default_sun_elevation_deg: 44.0,
    default_sun_azimuth_deg: 35.0,
    default_turbidity: 2.4,
    is_physical_sky: true,
    softboxes: &[],
};

pub const ENV_DESC_SUNSET: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.10, 0.16, 0.42],
    horizon_rgb: [1.25, 0.48, 0.22],
    ground_rgb: [0.08, 0.05, 0.04],
    default_sun_elevation_deg: 9.0,
    default_sun_azimuth_deg: 48.0,
    default_turbidity: 5.2,
    is_physical_sky: true,
    softboxes: &[],
};

pub const ENV_DESC_OVERCAST: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.58, 0.62, 0.68],
    horizon_rgb: [0.72, 0.74, 0.78],
    ground_rgb: [0.14, 0.14, 0.15],
    default_sun_elevation_deg: 60.0,
    default_sun_azimuth_deg: 20.0,
    default_turbidity: 8.0,
    is_physical_sky: false,
    softboxes: &[SoftboxPanel {
        dir: [0.0, 1.0, 0.0],
        cos_inner: 0.30,
        cos_outer: -0.20,
        radiance: [1.35, 1.40, 1.48],
    }],
};

pub const ENV_DESC_NIGHT_NEON: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.02, 0.025, 0.05],
    horizon_rgb: [0.05, 0.035, 0.06],
    ground_rgb: [0.015, 0.015, 0.02],
    default_sun_elevation_deg: 28.0,
    default_sun_azimuth_deg: 50.0,
    default_turbidity: 2.0,
    is_physical_sky: false,
    softboxes: NIGHT_NEON_SOFTBOXES,
};

pub const ENV_DESC_CLEAN_WHITE: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.85, 0.86, 0.88],
    horizon_rgb: [0.92, 0.92, 0.94],
    ground_rgb: [0.68, 0.69, 0.71],
    default_sun_elevation_deg: 55.0,
    default_sun_azimuth_deg: 40.0,
    default_turbidity: 2.0,
    is_physical_sky: false,
    softboxes: CLEAN_WHITE_SOFTBOXES,
};

pub const ENV_DESC_VOID: EnvironmentDescriptor = EnvironmentDescriptor {
    zenith_rgb: [0.03, 0.03, 0.035],
    horizon_rgb: [0.02, 0.02, 0.024],
    ground_rgb: [0.01, 0.01, 0.012],
    default_sun_elevation_deg: 45.0,
    default_sun_azimuth_deg: 45.0,
    default_turbidity: 2.0,
    is_physical_sky: false,
    softboxes: &[],
};

/// 5x5 B3-spline À-trous wavelet filter weights (`[1/16, 1/4, 3/8, 1/4, 1/16]`).
pub const ATROUS_KERNEL_3X3: [f32; 3] = [0.25, 0.5, 0.25];
pub const ATROUS_STEP_SIZES: [i32; 3] = [1, 2, 4];

/// Stratified 8-direction unit screen offsets for Horizon-Based GTAO.
pub const GTAO_DIRECTIONS: [(f32, f32); 8] = [
    (1.0, 0.0),
    (0.707_107, 0.707_107),
    (0.0, 1.0),
    (-0.707_107, 0.707_107),
    (-1.0, 0.0),
    (-0.707_107, -0.707_107),
    (0.0, -1.0),
    (0.707_107, -0.707_107),
];

/// Golden-angle 12-tap Vogel disk offsets (unit radius) for smooth circular bokeh DoF & PCSS shadows.
pub const DOF_DISK_TAPS: [(f32, f32); 12] = [
    (0.289, 0.000),
    (-0.369, 0.337),
    (0.056, -0.643),
    (0.453, 0.594),
    (-0.831, -0.145),
    (0.677, -0.620),
    (-0.078, 0.996),
    (-0.626, -0.779),
    (0.955, 0.296),
    (-0.880, 0.474),
    (0.327, -0.944),
    (0.425, 0.905),
];

/// Exact Troy Sobotka AgX inset & outset 3x3 Rec.709 color matrices (row-major).
pub const AGX_INSET_MATRIX: [[f32; 3]; 3] = [
    [0.842_479_06, 0.078_433_6, 0.079_223_75],
    [0.042_328_24, 0.878_468_64, 0.079_166_13],
    [0.042_375_65, 0.078_433_6, 0.879_142_97],
];
pub const AGX_OUTSET_MATRIX: [[f32; 3]; 3] = [
    [1.196_879, -0.098_020_88, -0.099_029_74],
    [-0.052_896_85, 1.151_903_1, -0.098_961_18],
    [-0.052_971_63, -0.098_043_45, 1.151_073_7],
];
pub const AGX_MIN_EV: f32 = -12.473_93;
pub const AGX_MAX_EV: f32 = 4.026_069;

/// Default clearcoat roughness & specular intensity for `Material3D`.
pub const DEFAULT_CLEARCOAT_ROUGHNESS: f32 = 0.08;
pub const DEFAULT_SPECULAR_INTENSITY: f32 = 1.0;

/// Serde default constants (single source of truth).
pub const DEFAULT_FOV_DEG: f32 = 40.0;
pub const DEFAULT_ROUGHNESS: f32 = 0.42;
pub const DEFAULT_RIM_STRENGTH: f32 = 0.35;
pub const DEFAULT_IOR: f32 = 1.5;
pub const DEFAULT_TEX_SCALE: f32 = 4.0;
pub const DEFAULT_EXPOSURE: f32 = 1.05;
pub const DEFAULT_VIGNETTE: f32 = 0.12;
pub const DEFAULT_SSAA: u8 = 2;
pub const DEFAULT_SHADOW_MAP_SIZE: u16 = 512;
pub const DEFAULT_SSAO_STRENGTH: f32 = 0.42;
pub const DEFAULT_BLOOM_STRENGTH: f32 = 0.16;
pub const DEFAULT_BLOOM_THRESHOLD: f32 = 0.95;
pub const DEFAULT_PATH_TRACE_SPP: u16 = 8;
pub const DEFAULT_IRIDESCENCE_IOR: f32 = 1.3;
pub const DEFAULT_IRIDESCENCE_THICKNESS_NM: f32 = 360.0;

/// Phase 2 ZStudio-Pipe DSL, CoW Scene Session, and Geometry QA bounds (single source of truth).
pub const MAX_DSL_SOURCE_BYTES: usize = 65_536;
pub const MAX_DSL_TOKENS: usize = 16_384;
pub const MAX_DSL_AST_DEPTH: usize = 48;
pub const MAX_DSL_EVAL_STEPS: usize = 262_144;
pub const MAX_DSL_LOOP_ITEMS: usize = 256;
pub const MAX_DSL_MACRO_DEPTH: usize = 16;

pub const MAX_3D_SESSION_SCENES: usize = 16;
pub const MAX_3D_UNDO_DEPTH: usize = 24;
pub const MAX_3D_FUSED_OUTPUTS: usize = 6;

/// Welding & assembly contact-graph physical tolerances.
pub const INVARIANT_WELD_EPS: f64 = 1e-4;
pub const ASSEMBLY_PENETRATION_TOL: f32 = -0.025;
pub const ASSEMBLY_CONTACT_TOL: f32 = 0.035;
pub const ASSEMBLY_NEAR_GAP_TOL: f32 = 0.25;
pub const FEATURE_WALL_SAMPLE_LIMIT: usize = 128;
