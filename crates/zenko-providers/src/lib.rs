pub mod anthropic;
pub mod client;
pub mod dialect;
pub mod discovery;
pub mod native_voice;
pub mod oauth;
pub mod responses;
pub mod schema;
pub mod sse;
pub mod voice;

pub use client::UnifiedLlmProvider;
pub use discovery::{CompactModelRegistry, ExternalModelMeta};
pub use oauth::{
    OpenAiOAuthPublicStatus, OpenAiOAuthSession, OpenAiPkceFlow, build_pkce_flow,
    exchange_authorization_code, load_session_from_vault, parse_session_json,
    resolve_fresh_access_token, save_session_to_vault, status_from_vault,
};
pub use native_voice::{
    NativeTtsStream, NativeVoiceStatus, encode_pcm_stream_frame, encode_pcm_stream_header,
    is_local_voice_model_installed, native_voice_status, synthesize_native_tts,
    synthesize_native_tts_stream, transcribe_native_stt, unload_native_voice_models,
};
pub use voice::{
    SttRequest, SttResult, TtsAudio, TtsRequest, VoiceApiKeys, detect_tamil_script,
    strip_markdown_for_speech, synthesize_speech, transcribe_audio,
};

/// Backward-compatible alias for `UnifiedLlmProvider`.
pub type OpenRouterProvider = UnifiedLlmProvider;
