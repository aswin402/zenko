//! Deterministic release-mode benchmark harness covering ZStudio's core engines:
//! Material DAG, Mesh Baking, Multi-Layer 3D Texture Stack, 3D PBR + PostFX,
//! Assembly Linting, 32f Darkroom + Lanczos3, Liquify, Cinema BT.2390 HDR,
//! Audio Kaiser-Sinc Resampling, Power-Window Polygon Raster, and 2D Motion Animation.

use serde_json::json;
use std::hint::black_box;
use std::time::Instant;
use zenko_zcraft::constants::resolve_theme;
use zenko_zstudio::engine3d::geometry::build_primitive_mesh;
use zenko_zstudio::{
    AnimatedPowerWindow, BezierMaskKeyframe, BezierVertex, CinemaFxOp, EntrancePreset,
    LinearImageF32, LiquifyStroke, LiquifyTool, Material3D, MeshBakeConfig, MeshBakeMapKind,
    MotionSceneSpec, Object3D, PhotoOp, PostFx3D, Primitive3D, RgbaImage, Scene3DSpec,
    ShadingMode3D, StudioAnimFormat, StudioMotionSpec, TextureStackSpec, ToneMapping3D,
    ToneRecoverySpec, apply_bt2390_hdr_tonemap_f32, apply_cinema_fx_op_linear, apply_liquify_linear,
    apply_photo_pipeline_f32, bake_mesh_maps, compile_material_preset, compose_texture_stack,
    cook_material_graph, flatten_scene3d_public, lint_assembly, rasterize_power_window_mask,
    render_scene3d_to_rgba8, render_studio_animation, resample_kaiser_sinc, resize_lanczos3_f32,
};

fn bench<F: FnMut() -> usize>(name: &str, iters: usize, mut f: F) {
    let _ = black_box(f());
    let mut best_ms = f64::INFINITY;
    let mut total_ms = 0.0_f64;
    let mut checksum = 0usize;
    for _ in 0..iters {
        let t0 = Instant::now();
        checksum = checksum.wrapping_add(black_box(f()));
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if ms < best_ms {
            best_ms = ms;
        }
        total_ms += ms;
    }
    let avg_ms = total_ms / (iters.max(1) as f64);
    println!("{name:<30} best={best_ms:8.2} ms  avg={avg_ms:8.2} ms  (iters={iters}, chk={checksum})");
}

fn synthetic_rgba8(w: u32, h: u32) -> RgbaImage {
    let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h {
        for x in 0..w {
            let o = ((y * w + x) as usize) * 4;
            pixels[o] = ((x.wrapping_mul(3) ^ y.wrapping_mul(5)) & 0xff) as u8;
            pixels[o + 1] = ((x.wrapping_mul(7).wrapping_add(y.wrapping_mul(2))) & 0xff) as u8;
            pixels[o + 2] = ((y.wrapping_mul(11) ^ x) & 0xff) as u8;
            pixels[o + 3] = 255;
        }
    }
    RgbaImage {
        width: w,
        height: h,
        pixels,
    }
}

fn main() {
    let theme = resolve_theme(None);
    println!("=== Zenko ZStudio Pure-Rust Benchmark Suite ===");

    // 1. Procedural Material Graph DAG (Brick + Mortar + AO + Normal + SlopeBlur @ 512x512)
    let brick_spec = compile_material_preset("brick_mortar", 512, 42).expect("brick_mortar");
    bench("mat_cook_brick_512", 3, || {
        let baked = cook_material_graph(&brick_spec, None).expect("cook brick");
        baked.base_color.pixels.len() + baked.ao.pixels.len()
    });

    // 2. Procedural Material Graph DAG (Mossy Cobblestone Voronoi + Ridged fBM + HeightBlend @ 512x512)
    let cobble_spec =
        compile_material_preset("mossy_cobblestone", 512, 42).expect("mossy_cobblestone");
    bench("mat_cook_voronoi_512", 3, || {
        let baked = cook_material_graph(&cobble_spec, None).expect("cook cobble");
        baked.base_color.pixels.len() + baked.normal.pixels.len()
    });

    // 3. 9-Map SAH-BVH Mesh Baker (MaterialBall self-bake @ 256x256)
    let ball_mesh = build_primitive_mesh(&Primitive3D::MaterialBall {
        radius: 1.0,
        segments: 36,
    });
    let bake_cfg = MeshBakeConfig {
        width: 256,
        height: 256,
        maps: vec![
            MeshBakeMapKind::TangentNormal,
            MeshBakeMapKind::AmbientOcclusion,
            MeshBakeMapKind::Curvature,
            MeshBakeMapKind::Thickness,
            MeshBakeMapKind::Position,
            MeshBakeMapKind::MaterialId,
        ],
        ao_samples: 16,
        thickness_samples: 12,
        ..Default::default()
    };
    bench("mesh_bake_6maps_256", 3, || {
        let baked = bake_mesh_maps(&ball_mesh, None, None, &bake_cfg).expect("bake");
        baked.maps.len() * (baked.width as usize)
    });

    // 4. Multi-Layer 3D Texture Stack (MaterialBall + Fill + EdgeWear + CavityDirt + DrippingRust + Decal @ 256x256)
    let stack_spec: TextureStackSpec = serde_json::from_value(json!({
        "name": "bench_stack",
        "size": 256,
        "layers": [
            {
                "name": "base_paint",
                "kind": "fill",
                "color": "#2b323c",
                "roughness": 0.42,
                "metallic": 0.15,
                "height": 0.5
            },
            {
                "name": "edge_wear",
                "kind": "fill",
                "color": "#b4bcc4",
                "roughness": 0.22,
                "metallic": 0.94,
                "height": 0.42,
                "masks": [
                    { "kind": "edge_wear", "level": 0.55, "contrast": 2.2, "grunge_amount": 0.35 }
                ]
            },
            {
                "name": "cavity_dirt",
                "kind": "fill",
                "color": "#382c22",
                "roughness": 0.88,
                "metallic": 0.0,
                "height": 0.54,
                "masks": [
                    { "kind": "cavity_dirt", "level": 0.5, "contrast": 1.8 }
                ]
            },
            {
                "name": "dripping_rust",
                "kind": "fill",
                "color": "#8c381c",
                "roughness": 0.82,
                "metallic": 0.08,
                "height": 0.56,
                "masks": [
                    { "kind": "dripping_rust", "spreading": 0.45, "drips_intensity": 0.8 }
                ]
            },
            {
                "name": "stamp_bolt",
                "kind": "decal",
                "origin": [0.0, 0.3, 1.0],
                "direction": [0.0, 0.0, -1.0],
                "up": [0.0, 1.0, 0.0],
                "size": [0.35, 0.35],
                "depth": 0.8,
                "shape": "bolt",
                "color": "#ea5829",
                "roughness": 0.3,
                "metallic": 0.85,
                "height": 0.85
            }
        ]
    }))
    .expect("deserialize bench TextureStackSpec");
    bench("tex_stack_5layers_256", 3, || {
        let (baked, _) = compose_texture_stack(&ball_mesh, None, None, &stack_spec).expect("stack");
        baked.base_color.pixels.len()
    });

    // 5. 3D Tiled PBR Raster + Shadows + GTAO + Bloom + Denoise + AgX @ 640x360
    let scene3d = Scene3DSpec {
        objects: vec![
            Object3D {
                id: Some("ball".into()),
                geometry: Some(Primitive3D::MaterialBall {
                    radius: 1.0,
                    segments: 36,
                }),
                material: Material3D {
                    color: "#c8cdd4".into(),
                    metallic: 0.85,
                    roughness: 0.28,
                    clearcoat: 0.3,
                    ..Default::default()
                },
                ..Default::default()
            },
            Object3D {
                id: Some("cube".into()),
                position: [-1.8, -0.1, -0.4],
                geometry: Some(Primitive3D::RoundedCube {
                    size: [1.1, 1.1, 1.1],
                    radius: 0.14,
                    segments: 6,
                }),
                material: Material3D {
                    color: "#ea5829".into(),
                    metallic: 0.15,
                    roughness: 0.35,
                    ..Default::default()
                },
                ..Default::default()
            },
            Object3D {
                id: Some("cloth".into()),
                position: [1.8, -0.2, -0.3],
                geometry: Some(Primitive3D::ClothDrape {
                    width: 1.4,
                    depth: 1.4,
                    subdivisions: 24,
                    folds: 7,
                }),
                material: Material3D {
                    color: "#384458".into(),
                    metallic: 0.0,
                    roughness: 0.78,
                    sheen: 0.5,
                    ..Default::default()
                },
                ..Default::default()
            },
        ],
        shading: ShadingMode3D::Pbr,
        ground_grid: true,
        post: PostFx3D {
            ssao: true,
            bloom_strength: 0.35,
            denoise: true,
            tone_mapping: ToneMapping3D::Agx,
            ..Default::default()
        },
        ..Default::default()
    };
    bench("render_3d_pbr_postfx_640", 3, || {
        let (rgba, stats) =
            render_scene3d_to_rgba8(&scene3d, 640, 360, 0.0, theme).expect("render 3d");
        rgba.len() + stats.triangle_count
    });

    // 6. 16-Part Assembly Linter & Pairwise Clearance (O(N^2) BVH rebuild hotspot!)
    let mut asm_objects = Vec::with_capacity(16);
    for idx in 0..16usize {
        let gx = (idx % 4) as f32 * 1.4 - 2.1;
        let gz = (idx / 4) as f32 * 1.4 - 2.1;
        asm_objects.push(Object3D {
            id: Some(format!("part_{idx}")),
            position: [gx, 0.0, gz],
            geometry: Some(Primitive3D::RoundedCube {
                size: [0.9, 0.9, 0.9],
                radius: 0.1,
                segments: 4,
            }),
            ..Default::default()
        });
    }
    let asm_flat = flatten_scene3d_public(
        &Scene3DSpec {
            objects: asm_objects,
            ..Default::default()
        },
        0.0,
        theme,
    )
    .expect("flatten asm");
    bench("lint_assembly_16parts", 3, || {
        let rep = lint_assembly(&asm_flat.meshes);
        rep.part_count + rep.contact_pairs.len()
    });

    // 7. 32-bit Linear Darkroom + Lanczos3 Resize + sRGB Encode (1280x720 -> 960x540)
    let src_rgba = synthetic_rgba8(1280, 720);
    let darkroom_ops = vec![
        PhotoOp::ToneRecovery {
            spec: ToneRecoverySpec {
                highlights: -0.35,
                shadows: 0.4,
                whites: 0.15,
                blacks: -0.1,
                ..Default::default()
            },
        },
        PhotoOp::ClarityDehaze {
            clarity: 0.35,
            texture: 0.2,
            dehaze: 0.15,
            radius: 10,
        },
        PhotoOp::Denoise {
            luma: 0.35,
            chroma: 0.5,
            detail: 0.6,
        },
        PhotoOp::Vignette {
            strength: 0.35,
            softness: 0.55,
        },
    ];
    bench("photo_darkroom_720p", 3, || {
        let lin = LinearImageF32::from_rgba8(&src_rgba);
        let (graded, _) = apply_photo_pipeline_f32(lin, &darkroom_ops, theme).expect("darkroom");
        let resized = resize_lanczos3_f32(&graded, 960, 540, None).expect("lanczos3");
        resized.to_rgba8().pixels.len()
    });

    // 8. Liquify Warp (200 brush dabs @ 1024x1024 — tests full-grid clone hotspot!)
    let liq_img = LinearImageF32::from_rgba8(&synthetic_rgba8(1024, 1024));
    let mut liq_pts = Vec::with_capacity(201);
    for i in 0..=200 {
        let t = (i as f32) / 200.0;
        liq_pts.push([128.0 + t * 768.0, 512.0 + (t * 12.0).sin() * 140.0]);
    }
    let liq_strokes = vec![LiquifyStroke {
        tool: LiquifyTool::ForwardWarp,
        size: 96.0,
        density: 60.0,
        pressure: 80.0,
        points: liq_pts,
    }];
    bench("photo_liquify_200dabs_1k", 3, || {
        let out = apply_liquify_linear(&liq_img, &liq_strokes).expect("liquify");
        out.pixels.len()
    });

    // 9. Cinema FX BT.2390 HDR Tonemap + Glow/Halation @ 1280x720
    let hdr_base = LinearImageF32::from_rgba8(&synthetic_rgba8(1280, 720));
    bench("cinema_bt2390_glow_720p", 3, || {
        let mut img = hdr_base.clone();
        apply_bt2390_hdr_tonemap_f32(&mut img, 1000.0, 203.0, true);
        let out = apply_cinema_fx_op_linear(
            img,
            &CinemaFxOp::GlowHalation {
                threshold: 0.65,
                radius: 14.0,
                intensity: 0.5,
                halation_strength: 0.3,
                halation_tint: None,
            },
            theme,
            0.0,
        )
        .expect("glow_halation");
        out.pixels.len()
    });

    // 10. Audio Kaiser-Sinc Resampler (44.1 kHz -> 48 kHz, 10s mono = 441,000 samples)
    let audio_in: Vec<f32> = (0..441_000)
        .map(|i| ((i as f32) * 0.045).sin() * 0.6)
        .collect();
    bench("audio_kaiser_resample_10s", 3, || {
        let res = resample_kaiser_sinc(&audio_in, 44_100, 48_000);
        res.len()
    });

    // 11. Power-Window Bezier Polygon Rasterization @ 1280x720
    let pw = AnimatedPowerWindow {
        keyframes: vec![BezierMaskKeyframe {
            time_sec: 0.0,
            vertices: vec![
                BezierVertex { pt: [0.22, 0.22], handle_in: [-0.08, 0.06], handle_out: [0.08, -0.06] },
                BezierVertex { pt: [0.78, 0.24], handle_in: [-0.08, -0.05], handle_out: [0.07, 0.08] },
                BezierVertex { pt: [0.75, 0.78], handle_in: [0.06, -0.08], handle_out: [-0.08, 0.05] },
                BezierVertex { pt: [0.24, 0.76], handle_in: [0.07, 0.06], handle_out: [-0.06, -0.08] },
            ],
        }],
        feather_px: 12.0,
        invert: false,
        opacity: 1.0,
    };
    bench("nle_power_window_720p", 3, || {
        let mask = rasterize_power_window_mask(&pw, 1280, 720, 0.0);
        mask.len()
    });

    // 12. 2D Motion Graphics Animation (Vello Raster + Frame Cache, 960x540, 8 frames -> APNG)
    let motion = StudioMotionSpec {
        width: Some(960),
        height: Some(540),
        fps: Some(8),
        title: Some("Bench Motion".into()),
        scenes: vec![MotionSceneSpec {
            duration_sec: Some(1.0),
            template: Some("og_card".into()),
            entrance: EntrancePreset::FadeUp,
            ..Default::default()
        }],
        ..Default::default()
    };
    bench("motion_vello_8frames_540p", 3, || {
        let (bytes, _) = render_studio_animation(&motion, StudioAnimFormat::Apng).expect("apng");
        bytes.len()
    });
}
