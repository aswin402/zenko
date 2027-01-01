pub mod anthropic;
pub mod atd_nano;
pub mod cli_voice;
pub mod client;
pub mod dialect;
pub mod discovery;
pub mod gbnf;
pub mod live_stt;
pub mod native_voice;
pub mod nemo_tdt;
pub mod oauth;
pub mod onnx_runtime;
pub mod onnx_voice;
pub mod responses;
pub mod schema;
pub mod sse;
pub mod tinyasr_voice;
pub mod voice;

pub use atd_nano::{
    AtdNanoDecision, AtdNanoSession, is_atd_nano_installed, schedule_atd_idle_reap,
};

pub use client::UnifiedLlmProvider;
pub use discovery::{CompactModelRegistry, ExternalModelMeta};
pub use live_stt::{
    AdaptiveSpeechVad, CompletedUtterance, DeepgramBridgeCmd, DeepgramBridgeEvent,
    DeepgramWsStream, LiveSttDelta, LocalAgreementTracker, PcmFrameMetrics, UtteranceBoundary,
    VadFeedOutcome, clean_live_fillers, connect_deepgram_live_ws, decode_pcm16_le_into,
    parse_deepgram_live_message, spawn_deepgram_live_bridge, transcribe_live_pcm_window,
};
pub use oauth::{
    OpenAiOAuthPublicStatus, OpenAiOAuthSession, OpenAiPkceFlow, build_pkce_flow,
    exchange_authorization_code, load_session_from_vault, parse_session_json,
    resolve_fresh_access_token, save_session_to_vault, status_from_vault,
};
pub use native_voice::{
    NativeTtsStream, NativeVoiceStatus, encode_pcm16_mono_wav, encode_pcm_stream_frame,
    encode_pcm_stream_header, is_local_voice_model_installed, native_voice_status,
    synthesize_native_tts, synthesize_native_tts_stream, transcribe_native_pcm_16k,
    transcribe_native_pcm_16k_with_lang, transcribe_native_stt, transcribe_native_stt_with_lang,
    unload_native_voice_models,
};
pub use voice::{
    SttRequest, SttResult, TtsAudio, TtsRequest, VoiceApiKeys, detect_tamil_script,
    strip_markdown_for_speech, synthesize_speech, transcribe_audio,
};

/// Backward-compatible alias for `UnifiedLlmProvider`.
pub type OpenRouterProvider = UnifiedLlmProvider;
