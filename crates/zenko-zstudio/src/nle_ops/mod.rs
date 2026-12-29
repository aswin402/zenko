//! FilmCraft-inspired Phase 3 Multitrack NLE Edit Algebra, Computer Vision Ops,
//! Pyramidal Lucas-Kanade Optical Flow, Streaming Bounded-RAM Pipeline & Pure-Rust LZ4 Cache
//! (100% pure Rust, zero new external crates, zero `.unwrap()`/`.expect()` in production paths).

pub mod edit_algebra;
pub mod stream_cache;
pub mod streaming_bridge;
pub mod timeline_pro;
pub mod track_stabilize;
pub mod vision_ops;

pub use edit_algebra::{
    NleEditOp, NleEditReceipt, NleVideoTrack, apply_nle_edit_ops, import_otio_to_nle_spec,
};
pub use stream_cache::{
    Lz4CacheStats, Lz4FrameCache, lz4_compress_block, lz4_decompress_block,
};
pub use streaming_bridge::render_nle_unified_streaming;
pub use timeline_pro::{
    MediaKeyInterp, MediaKeyframe, MediaKeyframeTrack, MulticamAngle, MulticamSwitch,
    NleAdjustmentClip, ProxyPolicy, SpeedRampCurve, SpeedRampNode, compile_multicam_to_nle_clips,
    export_nle_to_edl, export_nle_to_fcpxml, flatten_nested_sequence, import_edl_to_nle_spec,
    import_fcpxml_to_nle_spec, resolve_proxy_path,
};
pub use track_stabilize::{
    AnimatedPowerWindow, BezierMaskKeyframe, BezierVertex, MotionTrackMethod, MotionTransform2D,
    StabilizeEdgeMode, WarpStabilizeSpec, propagate_power_window_track,
    rasterize_power_window_mask, stabilize_frames_warp, track_motion_2d, track_planar_quad,
};
pub(crate) use vision_ops::compute_saliency_center;
pub use vision_ops::{
    MediaAudioProbe, MediaProbeReport, MediaVideoProbe, OpticalFlowField, SceneCut,
    SceneCutReport, apply_auto_reframe_frames, compute_auto_reframe_crops, detect_scene_cuts_file,
    detect_scene_cuts_rgba, estimate_optical_flow_lk, interpolate_frame_optical_flow,
    probe_media_metadata, warp_rgba_backward,
};

/// Centralized Phase 3 NLE & streaming bounds (zero scattered magic numbers).
pub const MAX_MULTITRACK_LANES: usize = 8;
pub const DEFAULT_SCENE_CUT_THRESHOLD: f32 = 0.35;
pub const DEFAULT_MIN_SHOT_SEC: f64 = 0.5;
pub const DEFAULT_OPTICAL_FLOW_LEVELS: usize = 3;
pub const STREAM_RENDER_CHUNK_FRAMES: usize = 8;
pub const DEFAULT_LZ4_CACHE_BYTES: usize = 128 * 1024 * 1024;
