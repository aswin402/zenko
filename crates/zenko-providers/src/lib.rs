pub mod client;
pub mod dialect;
pub mod discovery;
pub mod native_voice;
pub mod sse;
pub mod voice;

pub use client::UnifiedLlmProvider;
pub use discovery::{CompactModelRegistry, ExternalModelMeta};
pub use native_voice::{
    NativeVoiceStatus, is_local_voice_model_installed, native_voice_status,
    synthesize_native_tts, transcribe_native_stt, unload_native_voice_models,
};
pub use voice::{
    SttRequest, SttResult, TtsAudio, TtsRequest, VoiceApiKeys, detect_tamil_script,
    strip_markdown_for_speech, synthesize_speech, transcribe_audio,
};

/// Backward-compatible alias for `UnifiedLlmProvider`.
pub type OpenRouterProvider = UnifiedLlmProvider;
