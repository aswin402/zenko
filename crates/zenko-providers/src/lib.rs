pub mod client;
pub mod dialect;
pub mod discovery;
pub mod sse;
pub mod voice;

pub use client::UnifiedLlmProvider;
pub use discovery::{CompactModelRegistry, ExternalModelMeta};
pub use voice::{
    SttRequest, SttResult, TtsAudio, TtsRequest, VoiceApiKeys, detect_tamil_script,
    strip_markdown_for_speech, synthesize_speech, transcribe_audio,
};

/// Backward-compatible alias for `UnifiedLlmProvider`.
pub type OpenRouterProvider = UnifiedLlmProvider;
