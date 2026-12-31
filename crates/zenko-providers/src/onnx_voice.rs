//! In-process Rust ONNX Runtime inference engines for Zenko's local quantized voice models:
//! - **STT:** `moonshine-tiny-q4` (`UsefulSensors/moonshine-tiny` Q4 ONNX)
//! - **TTS:** `chotu-tts-v0.3-int8` (792K duplex streaming, 5ms TTFA),
//!   `kitten-tts-2-mini-int4` (82M INT4/Q4), `kokoro-82m-onnx-q4` (Q4F16),
//!   `neutts-2e-int8` (emotional 4-speaker LM + NeuCodec INT8).
//!
//! Zero Python, zero external server, automatic idle RAM eviction.

use crate::native_voice::{
    NativeTtsStream, detect_ngram_repeat_trim, encode_pcm_stream_frame, encode_pcm_stream_header,
    encode_pcm16_mono_wav, phonemes_to_chunks_progressive, trim_pcm_silence,
};
use crate::onnx_runtime::{
    OnnxQuantPrecision, build_cpu_session, build_cpu_session_configured, extract_f32_vec,
    load_npz_f32_arrays, load_raw_f32_bin, optimal_audio_cpu_threads, phonemize_english,
};
use crate::voice::{SttResult, TtsAudio};
use half::f16;
use misaki_rs::G2P;
use ort::{
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor, TensorElementType, ValueType},
};
use rand::Rng;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokenizers::Tokenizer;
use zenko_core::{
    Result, VOICE_CHOTU_CHUNK_GROWTH, VOICE_CHOTU_DEFAULT_VOICE, VOICE_CHOTU_FIRST_CHUNK,
    VOICE_CHOTU_LOOKAHEAD, VOICE_CHOTU_SAMPLE_RATE, VOICE_CHOTU_VOICE_DIM,
    VOICE_KITTEN_DEFAULT_VOICE, VOICE_KITTEN_SAMPLE_RATE, VOICE_KOKORO_DEFAULT_VOICE,
    VOICE_KOKORO_FIRST_CHUNK_MAX_TOKENS, VOICE_KOKORO_INTER_CHUNK_PAUSE_MS,
    VOICE_KOKORO_MAX_CHUNK_TOKENS, VOICE_KOKORO_ONNX_SAMPLE_RATE, VOICE_MOONSHINE_BOS_TOKEN_ID,
    VOICE_MOONSHINE_EOS_TOKEN_ID, VOICE_MOONSHINE_HEAD_DIM, VOICE_MOONSHINE_NUM_HEADS,
    VOICE_MOONSHINE_NUM_LAYERS, VOICE_MOONSHINE_SAMPLE_RATE, VOICE_NEUTTS_DEFAULT_VOICE,
    VOICE_NEUTTS_SAMPLE_RATE, VOICE_TTS_STREAM_CHANNEL_CAPACITY, VoiceLocalEngine, ZenkoError,
};

// ── Shared ONNX Runtime Caches (TTS & STT separated so they never block each other) ──

struct CachedOnnxStt {
    model_id: String,
    encoder: Session,
    decoder: Session,
    tokenizer: Tokenizer,
    num_layers: usize,
    num_heads: usize,
    head_dim: usize,
    last_used: Instant,
}

enum OnnxTtsBackend {
    Chotu {
        session: Session,
        model_dir: PathBuf,
        vocab: HashMap<String, i64>,
        voice_cache: HashMap<String, Vec<f32>>,
        g2p_us: Option<G2P>,
        g2p_gb: Option<G2P>,
    },
    Kitten {
        session: Session,
        vocab: HashMap<String, i64>,
        voices: HashMap<String, (Vec<usize>, Vec<f32>)>,
        lexicon: HashMap<String, String>,
        g2p_us: Option<G2P>,
        g2p_gb: Option<G2P>,
    },
    Kokoro {
        session: Session,
        model_dir: PathBuf,
        vocab: HashMap<String, i64>,
        voice_cache: HashMap<String, Vec<f32>>,
        g2p_us: Option<G2P>,
        g2p_gb: Option<G2P>,
    },
    NeuTts {
        backbone: Session,
        codec: Session,
        tokenizer: Tokenizer,
        meta: NeuTtsMeta,
    },
}

struct CachedOnnxTts {
    model_id: String,
    backend: OnnxTtsBackend,
    last_used: Instant,
}

#[derive(Default, Clone)]
pub(crate) struct OnnxRuntimeSnapshot {
    pub tts_loaded: bool,
    pub stt_loaded: bool,
    pub tts_model: Option<String>,
    pub stt_model: Option<String>,
}

fn onnx_stt_cell() -> &'static Mutex<Option<CachedOnnxStt>> {
    static CELL: OnceLock<Mutex<Option<CachedOnnxStt>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn onnx_tts_cell() -> &'static Mutex<Option<CachedOnnxTts>> {
    static CELL: OnceLock<Mutex<Option<CachedOnnxTts>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn onnx_snapshot_cell() -> &'static Mutex<OnnxRuntimeSnapshot> {
    static CELL: OnceLock<Mutex<OnnxRuntimeSnapshot>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(OnnxRuntimeSnapshot::default()))
}

pub(crate) fn onnx_runtime_snapshot() -> OnnxRuntimeSnapshot {
    onnx_snapshot_cell()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

fn set_onnx_tts_snap(model_id: Option<String>) {
    if let Ok(mut s) = onnx_snapshot_cell().lock() {
        s.tts_loaded = model_id.is_some();
        s.tts_model = model_id;
    }
}

fn set_onnx_stt_snap(model_id: Option<String>) {
    if let Ok(mut s) = onnx_snapshot_cell().lock() {
        s.stt_loaded = model_id.is_some();
        s.stt_model = model_id;
    }
}

pub(crate) fn unload_onnx_voice_models() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(mut g) = onnx_tts_cell().try_lock()
        && let Some(e) = g.take()
    {
        set_onnx_tts_snap(None);
        out.push(format!("onnx-tts:{}", e.model_id));
    }
    if let Ok(mut g) = onnx_stt_cell().try_lock()
        && let Some(e) = g.take()
    {
        set_onnx_stt_snap(None);
        out.push(format!("onnx-stt:{}", e.model_id));
    }
    out
}

fn schedule_onnx_idle_reap(is_tts: bool, delay_secs: u64, used_at: Instant) {
    if delay_secs == 0 {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            if is_tts {
                if let Ok(mut g) = onnx_tts_cell().try_lock()
                    && g.as_ref().is_some_and(|t| t.last_used <= used_at)
                {
                    *g = None;
                    set_onnx_tts_snap(None);
                }
            } else if let Ok(mut g) = onnx_stt_cell().try_lock()
                && g.as_ref().is_some_and(|s| s.last_used <= used_at)
            {
                *g = None;
                set_onnx_stt_snap(None);
            }
        });
    }
}

/// Allocates a zero-initialized `DynValue` matching an ONNX session input's `ValueType`.
fn zero_value_for_type(vtype: &ValueType, dynamic_fallback: i64) -> Result<DynValue> {
    let ValueType::Tensor { ty, shape, .. } = vtype else {
        return Err(ZenkoError::Provider("expected tensor input type".into()));
    };
    let dims: Vec<i64> = shape
        .iter()
        .map(|&d| if d >= 0 { d } else { dynamic_fallback })
        .collect();
    let count: usize = dims.iter().map(|&d| d.max(0) as usize).product();
    match ty {
        TensorElementType::Float32 => Ok(Tensor::from_array((dims, vec![0.0_f32; count]))
            .map_err(|e| ZenkoError::Provider(format!("f32 zero tensor failed: {e}")))?
            .into_dyn()),
        TensorElementType::Float16 => Ok(Tensor::from_array((dims, vec![f16::ZERO; count]))
            .map_err(|e| ZenkoError::Provider(format!("f16 zero tensor failed: {e}")))?
            .into_dyn()),
        TensorElementType::Int64 => Ok(Tensor::from_array((dims, vec![0_i64; count]))
            .map_err(|e| ZenkoError::Provider(format!("i64 zero tensor failed: {e}")))?
            .into_dyn()),
        TensorElementType::Int32 => Ok(Tensor::from_array((dims, vec![0_i32; count]))
            .map_err(|e| ZenkoError::Provider(format!("i32 zero tensor failed: {e}")))?
            .into_dyn()),
        TensorElementType::Bool => Ok(Tensor::from_array((dims, vec![false; count]))
            .map_err(|e| ZenkoError::Provider(format!("bool zero tensor failed: {e}")))?
            .into_dyn()),
        other => Err(ZenkoError::Provider(format!(
            "unsupported ONNX zero-init tensor type {other:?}"
        ))),
    }
}

fn f32_tensor_matching_input(
    session: &Session,
    input_name: &str,
    dims: Vec<i64>,
    data: Vec<f32>,
) -> Result<DynValue> {
    let wants_f16 = session.inputs().iter().any(|inp| {
        inp.name() == input_name
            && matches!(
                inp.dtype(),
                ValueType::Tensor {
                    ty: TensorElementType::Float16,
                    ..
                }
            )
    });
    match wants_f16 {
        true => {
            let halfs: Vec<f16> = data.into_iter().map(f16::from_f32).collect();
            Ok(Tensor::from_array((dims, halfs))
                .map_err(|e| ZenkoError::Provider(format!("f16 tensor failed: {e}")))?
                .into_dyn())
        }
        false => Ok(Tensor::from_array((dims, data))
            .map_err(|e| ZenkoError::Provider(format!("f32 tensor failed: {e}")))?
            .into_dyn()),
    }
}

// ── 1. Moonshine-Tiny Q4 ONNX STT ────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct MoonshineConfig {
    decoder_num_hidden_layers: Option<usize>,
    num_hidden_layers: Option<usize>,
    decoder_num_attention_heads: Option<usize>,
    num_attention_heads: Option<usize>,
    hidden_size: Option<usize>,
}

fn load_moonshine_engine(models_root: &Path, model_id: &str) -> Result<CachedOnnxStt> {
    let dir = models_root.join(model_id);
    let enc_path = dir.join("encoder_model.onnx");
    let dec_path = dir.join("decoder_model_merged.onnx");
    let tok_path = dir.join("tokenizer.json");
    if !enc_path.is_file() || !dec_path.is_file() || !tok_path.is_file() {
        return Err(ZenkoError::Provider(format!(
            "Moonshine model `{model_id}` is not downloaded yet. Open Settings -> Speech-to-Text and click Download."
        )));
    }
    let cfg_opt: Option<MoonshineConfig> = std::fs::read_to_string(dir.join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let num_layers = cfg_opt
        .as_ref()
        .and_then(|c| c.decoder_num_hidden_layers.or(c.num_hidden_layers))
        .unwrap_or(VOICE_MOONSHINE_NUM_LAYERS);
    let num_heads = cfg_opt
        .as_ref()
        .and_then(|c| c.decoder_num_attention_heads.or(c.num_attention_heads))
        .unwrap_or(VOICE_MOONSHINE_NUM_HEADS)
        .max(1);
    let head_dim = cfg_opt
        .as_ref()
        .and_then(|c| c.hidden_size)
        .map(|hs| hs / num_heads)
        .filter(|&d| d > 0)
        .unwrap_or(VOICE_MOONSHINE_HEAD_DIM);
    let encoder = build_cpu_session(&enc_path)?;
    let decoder = build_cpu_session(&dec_path)?;
    let tokenizer = Tokenizer::from_file(&tok_path).map_err(|e| {
        ZenkoError::Provider(format!("failed loading Moonshine tokenizer.json: {e}"))
    })?;
    Ok(CachedOnnxStt {
        model_id: model_id.to_string(),
        encoder,
        decoder,
        tokenizer,
        num_layers,
        num_heads,
        head_dim,
        last_used: Instant::now(),
    })
}

fn transcribe_moonshine_blocking(
    models_root: &Path,
    model_id: &str,
    pcm_16k: &[f32],
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<(SttResult, Instant)> {
    let trimmed = trim_pcm_silence(pcm_16k);
    if trimmed.len() < 1_600 {
        return Ok((
            SttResult {
                text: String::new(),
                provider: "native_rust".into(),
                language: "en".into(),
            },
            Instant::now(),
        ));
    }

    let mut guard = onnx_stt_cell()
        .lock()
        .map_err(|_| ZenkoError::Provider("ONNX STT cache lock poisoned".into()))?;
    if let Some(existing) = guard.as_ref()
        && (existing.model_id != model_id
            || (idle_unload_secs > 0
                && Instant::now().duration_since(existing.last_used)
                    >= Duration::from_secs(idle_unload_secs)))
    {
        *guard = None;
        set_onnx_stt_snap(None);
    }
    if guard.is_none() {
        let loaded = load_moonshine_engine(models_root, model_id)?;
        set_onnx_stt_snap(Some(loaded.model_id.clone()));
        *guard = Some(loaded);
    }
    let stt = guard
        .as_mut()
        .ok_or_else(|| ZenkoError::Provider("Moonshine engine unavailable".into()))?;
    let now = Instant::now();
    stt.last_used = now;

    // 1. Run variable-length Conv1d + Transformer encoder directly on raw 16 kHz mono PCM.
    let pcm_len = trimmed.len();
    let enc_input = Tensor::from_array((vec![1_i64, pcm_len as i64], trimmed.to_vec()))
        .map_err(|e| ZenkoError::Provider(format!("Moonshine encoder input failed: {e}")))?;
    let mut enc_outputs = stt
        .encoder
        .run(vec![("input_values".to_string(), SessionInputValue::from(enc_input))])
        .map_err(|e| ZenkoError::Provider(format!("Moonshine encoder forward failed: {e}")))?;
    let enc_hidden = enc_outputs
        .remove("last_hidden_state")
        .ok_or_else(|| ZenkoError::Provider("Moonshine encoder missing last_hidden_state".into()))?;
    drop(enc_outputs);

    // 2. Greedy KV-cached autoregressive decoding over `decoder_model_merged.onnx`.
    let speech_secs = (pcm_len as f32) / (VOICE_MOONSHINE_SAMPLE_RATE as f32);
    let max_new = ((speech_secs * if streaming_tight_budget { 6.0 } else { 7.5 }).ceil() as usize)
        .clamp(12, 192);

    let num_layers = stt.num_layers;
    let mut dec_k: Vec<DynValue> = Vec::with_capacity(num_layers);
    let mut dec_v: Vec<DynValue> = Vec::with_capacity(num_layers);
    let mut enc_k: Vec<DynValue> = Vec::with_capacity(num_layers);
    let mut enc_v: Vec<DynValue> = Vec::with_capacity(num_layers);
    let empty_shape = vec![
        1_i64,
        stt.num_heads as i64,
        0_i64,
        stt.head_dim as i64,
    ];
    for _ in 0..num_layers {
        let mk = || -> Result<DynValue> {
            Ok(Tensor::from_array((empty_shape.clone(), Vec::<f32>::new()))
                .map_err(|e| ZenkoError::Provider(format!("Moonshine KV init failed: {e}")))?
                .into_dyn())
        };
        dec_k.push(mk()?);
        dec_v.push(mk()?);
        enc_k.push(mk()?);
        enc_v.push(mk()?);
    }

    let mut cur_token = VOICE_MOONSHINE_BOS_TOKEN_ID;
    let mut generated: Vec<u32> = Vec::with_capacity(max_new);

    for step in 0..max_new {
        let use_cache = step > 0;
        let mut feeds: Vec<(String, SessionInputValue<'_>)> =
            Vec::with_capacity(3 + num_layers * 4);
        let id_t = Tensor::from_array((vec![1_i64, 1_i64], vec![cur_token]))
            .map_err(|e| ZenkoError::Provider(format!("Moonshine input_ids failed: {e}")))?;
        let branch_t = Tensor::from_array((vec![1_i64], vec![use_cache]))
            .map_err(|e| ZenkoError::Provider(format!("Moonshine branch tensor failed: {e}")))?;
        feeds.push(("input_ids".into(), SessionInputValue::from(id_t)));
        feeds.push((
            "encoder_hidden_states".into(),
            SessionInputValue::from(&enc_hidden),
        ));
        feeds.push(("use_cache_branch".into(), SessionInputValue::from(branch_t)));

        for layer in 0..num_layers {
            feeds.push((
                format!("past_key_values.{layer}.decoder.key"),
                SessionInputValue::from(&dec_k[layer]),
            ));
            feeds.push((
                format!("past_key_values.{layer}.decoder.value"),
                SessionInputValue::from(&dec_v[layer]),
            ));
            feeds.push((
                format!("past_key_values.{layer}.encoder.key"),
                SessionInputValue::from(&enc_k[layer]),
            ));
            feeds.push((
                format!("past_key_values.{layer}.encoder.value"),
                SessionInputValue::from(&enc_v[layer]),
            ));
        }

        let mut outputs = stt
            .decoder
            .run(feeds)
            .map_err(|e| ZenkoError::Provider(format!("Moonshine decoder step {step} failed: {e}")))?;

        let next_tok = {
            let logits_val = outputs
                .get("logits")
                .ok_or_else(|| ZenkoError::Provider("Moonshine decoder missing logits".into()))?;
            let (_, logits) = extract_f32_vec(logits_val)?;
            logits
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .map(|(idx, _)| idx as i64)
                .unwrap_or(VOICE_MOONSHINE_EOS_TOKEN_ID)
        };

        if next_tok == VOICE_MOONSHINE_EOS_TOKEN_ID {
            break;
        }
        generated.push(next_tok as u32);
        if let Some(trim_len) = detect_ngram_repeat_trim(&generated) {
            let keep = generated.len().saturating_sub(trim_len);
            generated.truncate(keep);
            break;
        }
        cur_token = next_tok;

        // Swap KV tensors forward without copying float payloads.
        for layer in 0..num_layers {
            if let Some(v) = outputs.remove(format!("present.{layer}.decoder.key")) {
                dec_k[layer] = v;
            }
            if let Some(v) = outputs.remove(format!("present.{layer}.decoder.value")) {
                dec_v[layer] = v;
            }
            if !use_cache {
                if let Some(v) = outputs.remove(format!("present.{layer}.encoder.key")) {
                    enc_k[layer] = v;
                }
                if let Some(v) = outputs.remove(format!("present.{layer}.encoder.value")) {
                    enc_v[layer] = v;
                }
            }
        }
    }

    let text = stt
        .tokenizer
        .decode(&generated, true)
        .map_err(|e| ZenkoError::Provider(format!("Moonshine token decode failed: {e}")))?;

    if idle_unload_secs == 0 {
        *guard = None;
        set_onnx_stt_snap(None);
    }

    Ok((
        SttResult {
            text: text.trim().to_string(),
            provider: "native_rust".into(),
            language: "en".into(),
        },
        now,
    ))
}

pub async fn transcribe_moonshine_pcm_16k(
    models_root: PathBuf,
    model_id: String,
    pcm_16k: Vec<f32>,
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<SttResult> {
    let (res, used_at) = tokio::task::spawn_blocking(move || {
        transcribe_moonshine_blocking(
            &models_root,
            &model_id,
            &pcm_16k,
            idle_unload_secs,
            streaming_tight_budget,
        )
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("Moonshine STT worker panicked: {e}")))??;
    schedule_onnx_idle_reap(false, idle_unload_secs, used_at);
    Ok(res)
}

// ── 2–5. ONNX Local TTS Engines (Chotu, Kitten-2-Mini, Kokoro Q4, NeuTTS-2E) ──

#[derive(Debug, Deserialize)]
struct NeuTtsSpeakerMeta {
    name: String,
    text: String,
    codes: Vec<i64>,
}

#[derive(Debug, Deserialize)]
struct NeuTtsEmotionMeta {
    name: String,
    token: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NeuTtsMeta {
    sample_rate: u32,
    max_context: usize,
    layers: usize,
    kv_heads: usize,
    head_dim: usize,
    speech_token_ids: Vec<u32>,
    speech_start: u32,
    speech_end: u32,
    text_start: u32,
    text_end: u32,
    emotions: Vec<NeuTtsEmotionMeta>,
    speakers: Vec<NeuTtsSpeakerMeta>,
}

fn load_json_vocab(path: &Path) -> Result<HashMap<String, i64>> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading `{}`: {e}", path.display())))?;
    let val: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| ZenkoError::Provider(format!("invalid JSON in `{}`: {e}", path.display())))?;
    // Handle flat `{ "a": 1 }` (Chotu / Kitten) OR HF `tokenizer.json` `{ "model": { "vocab": {...} } }` (Kokoro ONNX).
    let map = val
        .get("model")
        .and_then(|m| m.get("vocab"))
        .and_then(serde_json::Value::as_object)
        .or_else(|| val.as_object())
        .ok_or_else(|| ZenkoError::Provider(format!("missing vocab map in `{}`", path.display())))?;
    let mut vocab = HashMap::with_capacity(map.len());
    for (k, v) in map {
        if let Some(id) = v.as_i64() {
            vocab.insert(k.clone(), id);
        }
    }
    Ok(vocab)
}

fn load_onnx_tts_engine(
    models_root: &Path,
    model_id: &str,
    engine: VoiceLocalEngine,
) -> Result<CachedOnnxTts> {
    let dir = models_root.join(model_id);
    let backend = match engine {
        VoiceLocalEngine::OnnxChotu => {
            let model_path = dir.join("model.onnx");
            let vocab_path = dir.join("vocab.json");
            if !model_path.is_file() || !vocab_path.is_file() {
                return Err(ZenkoError::Provider(format!(
                    "Chotu-TTS `{model_id}` not downloaded yet."
                )));
            }
            let session = build_cpu_session(&model_path)?;
            let vocab = load_json_vocab(&vocab_path)?;
            OnnxTtsBackend::Chotu {
                session,
                model_dir: dir,
                vocab,
                voice_cache: HashMap::new(),
                g2p_us: None,
                g2p_gb: None,
            }
        }
        VoiceLocalEngine::OnnxKitten => {
            let model_path = dir.join("model.onnx");
            let vocab_path = dir.join("vocab.json");
            let voices_path = dir.join("voices_en.npz");
            if !model_path.is_file() || !vocab_path.is_file() || !voices_path.is_file() {
                return Err(ZenkoError::Provider(format!(
                    "Kitten-TTS-2 `{model_id}` not downloaded yet."
                )));
            }
            // Kitten-TTS-2 Mini INT4 uses opset-21 block-quantized INT4 DequantizeLinear with fp16
            // scales; ORT 1.23's `x64quantprecision=1` + Level3 fusion overflows on non-VNNI AVX2.
            let session = build_cpu_session_configured(
                &model_path,
                optimal_audio_cpu_threads(),
                OnnxQuantPrecision::Standard,
            )?;
            let vocab = load_json_vocab(&vocab_path)?;
            let voices = load_npz_f32_arrays(&voices_path)?;
            let lexicon_path = dir.join("g2p").join("cmu_misaki_us.json");
            let lexicon: HashMap<String, String> = std::fs::read_to_string(&lexicon_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            OnnxTtsBackend::Kitten {
                session,
                vocab,
                voices,
                lexicon,
                g2p_us: None,
                g2p_gb: None,
            }
        }
        VoiceLocalEngine::OnnxKokoro => {
            let model_path = dir.join("model.onnx");
            let tok_path = dir.join("tokenizer.json");
            if !model_path.is_file() || !tok_path.is_file() {
                return Err(ZenkoError::Provider(format!(
                    "Kokoro ONNX `{model_id}` not downloaded yet."
                )));
            }
            let session = build_cpu_session(&model_path)?;
            let vocab = load_json_vocab(&tok_path)?;
            OnnxTtsBackend::Kokoro {
                session,
                model_dir: dir,
                vocab,
                voice_cache: HashMap::new(),
                g2p_us: None,
                g2p_gb: None,
            }
        }
        VoiceLocalEngine::OnnxNeuTts => {
            let bb_path = dir.join("backbone.onnx");
            let codec_path = dir.join("codec_decoder.onnx");
            let tok_path = dir.join("tokenizer.json");
            let meta_path = dir.join("neutts.json");
            if !bb_path.is_file()
                || !codec_path.is_file()
                || !tok_path.is_file()
                || !meta_path.is_file()
            {
                return Err(ZenkoError::Provider(format!(
                    "NeuTTS-2E `{model_id}` not downloaded yet."
                )));
            }
            let backbone = build_cpu_session(&bb_path)?;
            let codec = build_cpu_session(&codec_path)?;
            let tokenizer = Tokenizer::from_file(&tok_path).map_err(|e| {
                ZenkoError::Provider(format!("failed loading NeuTTS tokenizer.json: {e}"))
            })?;
            let meta_raw = std::fs::read_to_string(&meta_path)
                .map_err(|e| ZenkoError::Provider(format!("failed reading neutts.json: {e}")))?;
            let meta: NeuTtsMeta = serde_json::from_str(&meta_raw)
                .map_err(|e| ZenkoError::Provider(format!("invalid neutts.json: {e}")))?;
            OnnxTtsBackend::NeuTts {
                backbone,
                codec,
                tokenizer,
                meta,
            }
        }
        other => {
            return Err(ZenkoError::Provider(format!(
                "engine `{other:?}` is not an ONNX TTS engine"
            )));
        }
    };
    Ok(CachedOnnxTts {
        model_id: model_id.to_string(),
        backend,
        last_used: Instant::now(),
    })
}

fn ensure_onnx_tts_loaded<'a>(
    guard: &'a mut Option<CachedOnnxTts>,
    models_root: &Path,
    model_id: &str,
    engine: VoiceLocalEngine,
    idle_unload_secs: u64,
) -> Result<(&'a mut CachedOnnxTts, Instant)> {
    if let Some(existing) = guard.as_ref()
        && (existing.model_id != model_id
            || (idle_unload_secs > 0
                && Instant::now().duration_since(existing.last_used)
                    >= Duration::from_secs(idle_unload_secs)))
    {
        *guard = None;
        set_onnx_tts_snap(None);
    }
    if guard.is_none() {
        let loaded = load_onnx_tts_engine(models_root, model_id, engine)?;
        set_onnx_tts_snap(Some(loaded.model_id.clone()));
        *guard = Some(loaded);
    }
    let slot = guard
        .as_mut()
        .ok_or_else(|| ZenkoError::Provider("ONNX TTS engine unavailable".into()))?;
    let now = Instant::now();
    slot.last_used = now;
    Ok((slot, now))
}

fn run_chotu_streaming(
    session: &mut Session,
    model_dir: &Path,
    vocab: &HashMap<String, i64>,
    voice_cache: &mut HashMap<String, Vec<f32>>,
    g2p_us: &mut Option<G2P>,
    g2p_gb: &mut Option<G2P>,
    text: &str,
    voice: &str,
    mut on_chunk: impl FnMut(&[f32], bool) -> bool,
) -> Result<(u32, String)> {
    let resolved_voice = {
        let v = voice.trim();
        let candidate = model_dir.join("voices").join(format!("{v}.bin"));
        match candidate.is_file() {
            true => v.to_string(),
            false => VOICE_CHOTU_DEFAULT_VOICE.to_string(),
        }
    };
    let voice_vec = match voice_cache.get(&resolved_voice) {
        Some(v) => v.clone(),
        None => {
            let path = model_dir
                .join("voices")
                .join(format!("{resolved_voice}.bin"));
            let raw = load_raw_f32_bin(&path)?;
            if raw.len() < VOICE_CHOTU_VOICE_DIM {
                return Err(ZenkoError::Provider(format!(
                    "Chotu voice `{resolved_voice}` shorter than {} floats",
                    VOICE_CHOTU_VOICE_DIM
                )));
            }
            let vec = raw[..VOICE_CHOTU_VOICE_DIM].to_vec();
            voice_cache.insert(resolved_voice.clone(), vec.clone());
            vec
        }
    };

    let is_gb = resolved_voice.starts_with("bf_") || resolved_voice.starts_with("bm_");
    let phonemes = phonemize_english(g2p_us, g2p_gb, None, text, is_gb)?;

    let mut ids: Vec<i64> = Vec::with_capacity(phonemes.len() + 2);
    ids.push(0); // BOS
    let mut ch_buf = [0u8; 4];
    for ch in phonemes.chars() {
        if let Some(&id) = vocab.get(ch.encode_utf8(&mut ch_buf) as &str) {
            ids.push(id);
        }
    }
    ids.push(0); // EOS
    if ids.len() <= 2 {
        return Err(ZenkoError::Provider(
            "Chotu-TTS G2P produced no speakable phoneme IDs".into(),
        ));
    }

    // Initialize all recurrent streaming state tensors from ONNX session metadata.
    const FIXED: &[&str] = &["phoneme_chunk", "voice_vec", "commit_len"];
    let state_specs: Vec<(String, ValueType)> = session
        .inputs()
        .iter()
        .filter(|i| !FIXED.contains(&i.name()))
        .map(|i| (i.name().to_string(), i.dtype().clone()))
        .collect();
    let mut states: HashMap<String, DynValue> = HashMap::with_capacity(state_specs.len());
    for (name, vtype) in &state_specs {
        states.insert(name.clone(), zero_value_for_type(vtype, 1)?);
    }

    let voice_tensor = Tensor::from_array((vec![1_i64, VOICE_CHOTU_VOICE_DIM as i64], voice_vec))
        .map_err(|e| ZenkoError::Provider(format!("Chotu voice tensor failed: {e}")))?
        .into_dyn();

    let mut pos = 0usize;
    let mut chunk_size = VOICE_CHOTU_FIRST_CHUNK;
    while pos < ids.len() {
        let commit = chunk_size.min(ids.len() - pos);
        let win_end = (pos + commit + VOICE_CHOTU_LOOKAHEAD).min(ids.len());
        let window = ids[pos..win_end].to_vec();
        let win_len = window.len() as i64;
        let is_final = pos + commit >= ids.len();

        let chunk_t = Tensor::from_array((vec![1_i64, win_len], window))
            .map_err(|e| ZenkoError::Provider(format!("Chotu phoneme_chunk failed: {e}")))?;
        let commit_t = Tensor::from_array((vec![1_i64], vec![commit as i64]))
            .map_err(|e| ZenkoError::Provider(format!("Chotu commit_len failed: {e}")))?;

        let mut feeds: Vec<(String, SessionInputValue<'_>)> =
            Vec::with_capacity(3 + states.len());
        feeds.push(("phoneme_chunk".into(), SessionInputValue::from(chunk_t)));
        feeds.push(("voice_vec".into(), SessionInputValue::from(&voice_tensor)));
        feeds.push(("commit_len".into(), SessionInputValue::from(commit_t)));
        for (k, v) in &states {
            feeds.push((k.clone(), SessionInputValue::from(v)));
        }

        let mut outputs = session
            .run(feeds)
            .map_err(|e| ZenkoError::Provider(format!("Chotu-TTS ONNX forward failed: {e}")))?;
        let audio = {
            let first = outputs
                .get("audio_chunk")
                .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))
                .ok_or_else(|| ZenkoError::Provider("Chotu-TTS returned no audio output".into()))?;
            extract_f32_vec(first)?.1
        };

        for (k, _) in &state_specs {
            let new_key = format!("new_{k}");
            if let Some(updated) = outputs.remove(&new_key) {
                states.insert(k.clone(), updated);
            }
        }
        drop(outputs);

        pos += commit;
        chunk_size += VOICE_CHOTU_CHUNK_GROWTH;
        if !audio.is_empty() && !on_chunk(&audio, is_final) {
            break;
        }
    }

    Ok((VOICE_CHOTU_SAMPLE_RATE, resolved_voice))
}

fn run_style_tts_onnx_chunk(
    session: &mut Session,
    chunk: &[i64],
    voice_flat: &[f32],
    speed: f32,
) -> Result<Vec<f32>> {
    let rows = (voice_flat.len() / 256).max(1);
    let row_idx = chunk.len().min(rows.saturating_sub(1));
    let style_slice = voice_flat[row_idx * 256..(row_idx + 1) * 256].to_vec();

    let mut padded = Vec::with_capacity(chunk.len() + 2);
    padded.push(0_i64);
    padded.extend_from_slice(chunk);
    padded.push(0_i64);

    let token_input_name = session
        .inputs()
        .iter()
        .find(|i| i.name() == "input_ids" || i.name() == "tokens")
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "input_ids".to_string());
    let style_input_name = session
        .inputs()
        .iter()
        .find(|i| i.name() == "style")
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "style".to_string());
    let speed_input_name = session
        .inputs()
        .iter()
        .find(|i| i.name() == "speed")
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "speed".to_string());

    let ids_t = Tensor::from_array((vec![1_i64, padded.len() as i64], padded))
        .map_err(|e| ZenkoError::Provider(format!("style TTS input_ids failed: {e}")))?;
    let style_t = f32_tensor_matching_input(session, &style_input_name, vec![1, 256], style_slice)?;
    let speed_t = f32_tensor_matching_input(session, &speed_input_name, vec![1], vec![speed])?;

    let outputs = session
        .run(vec![
            (token_input_name, SessionInputValue::from(ids_t)),
            (style_input_name, SessionInputValue::from(style_t)),
            (speed_input_name, SessionInputValue::from(speed_t)),
        ])
        .map_err(|e| ZenkoError::Provider(format!("style TTS ONNX forward failed: {e}")))?;
    let first = outputs
        .get("waveform")
        .or_else(|| outputs.get("audio"))
        .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))
        .ok_or_else(|| ZenkoError::Provider("style TTS ONNX returned no waveform".into()))?;
    Ok(extract_f32_vec(first)?.1)
}

fn run_kitten_streaming(
    session: &mut Session,
    vocab: &HashMap<String, i64>,
    voices: &HashMap<String, (Vec<usize>, Vec<f32>)>,
    lexicon: &HashMap<String, String>,
    g2p_us: &mut Option<G2P>,
    g2p_gb: &mut Option<G2P>,
    text: &str,
    voice: &str,
    rate: f32,
    first_max_tokens: usize,
    mut on_chunk: impl FnMut(&[f32], bool) -> bool,
) -> Result<(u32, String)> {
    let key = voice.trim().to_ascii_lowercase();
    let (resolved, (_, voice_flat)) = voices
        .get_key_value(&key)
        .or_else(|| voices.get_key_value(VOICE_KITTEN_DEFAULT_VOICE))
        .or_else(|| voices.iter().next())
        .ok_or_else(|| ZenkoError::Provider("Kitten-TTS-2 voice pack is empty".into()))?;
    let resolved_voice = resolved.clone();

    let phonemes = phonemize_english(g2p_us, g2p_gb, Some(lexicon), text, false)?;
    let chunks = phonemes_to_chunks_progressive(
        &phonemes,
        vocab,
        first_max_tokens,
        VOICE_KOKORO_MAX_CHUNK_TOKENS,
    );
    if chunks.is_empty() {
        return Err(ZenkoError::Provider(
            "Kitten-TTS-2 G2P produced no speakable phoneme IDs".into(),
        ));
    }
    let speed = rate.clamp(0.5, 2.0);
    let total = chunks.len();
    for (idx, chunk) in chunks.iter().enumerate() {
        let samples = run_style_tts_onnx_chunk(session, chunk, voice_flat, speed)?;
        if !samples.is_empty() && !on_chunk(&samples, idx + 1 == total) {
            break;
        }
    }
    Ok((VOICE_KITTEN_SAMPLE_RATE, resolved_voice))
}

fn run_kokoro_onnx_streaming(
    session: &mut Session,
    model_dir: &Path,
    vocab: &HashMap<String, i64>,
    voice_cache: &mut HashMap<String, Vec<f32>>,
    g2p_us: &mut Option<G2P>,
    g2p_gb: &mut Option<G2P>,
    text: &str,
    voice: &str,
    rate: f32,
    first_max_tokens: usize,
    mut on_chunk: impl FnMut(&[f32], bool) -> bool,
) -> Result<(u32, String)> {
    let trimmed = voice.trim();
    let candidate = model_dir.join("voices").join(format!("{trimmed}.bin"));
    let resolved_voice = match candidate.is_file() {
        true => trimmed.to_string(),
        false => VOICE_KOKORO_DEFAULT_VOICE.to_string(),
    };
    let voice_flat = match voice_cache.get(&resolved_voice) {
        Some(v) => v.clone(),
        None => {
            let path = model_dir
                .join("voices")
                .join(format!("{resolved_voice}.bin"));
            let data = load_raw_f32_bin(&path)?;
            voice_cache.insert(resolved_voice.clone(), data.clone());
            data
        }
    };

    let is_gb = resolved_voice.starts_with("bf_") || resolved_voice.starts_with("bm_");
    let phonemes = phonemize_english(g2p_us, g2p_gb, None, text, is_gb)?;
    let chunks = phonemes_to_chunks_progressive(
        &phonemes,
        vocab,
        first_max_tokens,
        VOICE_KOKORO_MAX_CHUNK_TOKENS,
    );
    if chunks.is_empty() {
        return Err(ZenkoError::Provider(
            "Kokoro ONNX G2P produced no speakable phoneme IDs".into(),
        ));
    }
    let speed = rate.clamp(0.5, 2.0);
    let total = chunks.len();
    for (idx, chunk) in chunks.iter().enumerate() {
        let samples = run_style_tts_onnx_chunk(session, chunk, &voice_flat, speed)?;
        if !samples.is_empty() && !on_chunk(&samples, idx + 1 == total) {
            break;
        }
    }
    Ok((VOICE_KOKORO_ONNX_SAMPLE_RATE, resolved_voice))
}

fn normalize_neutts_quotes(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            other => other,
        })
        .collect()
}

fn sample_neutts_token(logits: &[f32], suppress_eos: Option<usize>) -> usize {
    const TOP_K: usize = 50;
    const TOP_P: f32 = 0.95;
    const MIN_P: f32 = 0.05;

    let mut top: Vec<(usize, f32)> = Vec::with_capacity(TOP_K + 1);
    for (idx, &val) in logits.iter().enumerate() {
        if suppress_eos == Some(idx) || !val.is_finite() {
            continue;
        }
        if top.len() < TOP_K {
            top.push((idx, val));
            if top.len() == TOP_K {
                top.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
        } else if let Some(last) = top.last()
            && val > last.1
        {
            top.pop();
            let pos = top.partition_point(|x| x.1 >= val);
            top.insert(pos, (idx, val));
        }
    }
    if top.is_empty() {
        return 0;
    }
    top.sort_by(|a, b| b.1.total_cmp(&a.1));
    let max_l = top[0].1;
    let mut probs: Vec<(usize, f32)> = top
        .into_iter()
        .map(|(i, l)| (i, (l - max_l).exp()))
        .collect();
    let sum: f32 = probs.iter().map(|(_, p)| *p).sum::<f32>().max(1e-12);
    for (_, p) in &mut probs {
        *p /= sum;
    }

    let p0 = probs[0].1;
    let mut cum = 0.0_f32;
    let mut filtered: Vec<(usize, f32)> = Vec::with_capacity(probs.len());
    for (i, p) in probs {
        if filtered.is_empty() || (cum < TOP_P && p >= MIN_P * p0) {
            filtered.push((i, p));
            cum += p;
        }
    }
    let fsum: f32 = filtered.iter().map(|(_, p)| *p).sum::<f32>().max(1e-12);
    let mut r = rand::thread_rng().gen_range(0.0..fsum);
    for (i, p) in &filtered {
        if r <= *p {
            return *i;
        }
        r -= *p;
    }
    filtered[0].0
}

fn run_neutts_synthesis(
    backbone: &mut Session,
    codec: &mut Session,
    tokenizer: &Tokenizer,
    meta: &NeuTtsMeta,
    text: &str,
    voice: &str,
) -> Result<(Vec<f32>, u32, String)> {
    let raw_voice = voice.trim();
    let (speaker_name, emotion_name) = match raw_voice.split_once(':') {
        Some((s, e)) => (s.trim().to_ascii_lowercase(), e.trim().to_ascii_lowercase()),
        None => (raw_voice.to_ascii_lowercase(), "neutral".to_string()),
    };
    let speaker = meta
        .speakers
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(&speaker_name))
        .or_else(|| {
            meta.speakers
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(VOICE_NEUTTS_DEFAULT_VOICE))
        })
        .or_else(|| meta.speakers.first())
        .ok_or_else(|| ZenkoError::Provider("NeuTTS-2E metadata has no speakers".into()))?;

    let emotion_tok = meta
        .emotions
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(&emotion_name) && e.token >= 0)
        .map(|e| e.token as u32);

    let ref_norm = normalize_neutts_quotes(&speaker.text);
    let inp_norm = normalize_neutts_quotes(text);
    let mut prompt_ids: Vec<i64> = Vec::with_capacity(speaker.codes.len() + 128);
    prompt_ids.push(meta.text_start as i64);
    match emotion_tok {
        Some(em_id) => {
            let ref_enc = tokenizer
                .encode(ref_norm, false)
                .map_err(|e| ZenkoError::Provider(format!("NeuTTS ref encode failed: {e}")))?;
            let inp_enc = tokenizer
                .encode(inp_norm, false)
                .map_err(|e| ZenkoError::Provider(format!("NeuTTS input encode failed: {e}")))?;
            prompt_ids.extend(ref_enc.get_ids().iter().map(|&id| id as i64));
            prompt_ids.push(em_id as i64);
            prompt_ids.extend(inp_enc.get_ids().iter().map(|&id| id as i64));
        }
        None => {
            let combined = format!("{ref_norm} {inp_norm}");
            let enc = tokenizer
                .encode(combined, false)
                .map_err(|e| ZenkoError::Provider(format!("NeuTTS prompt encode failed: {e}")))?;
            prompt_ids.extend(enc.get_ids().iter().map(|&id| id as i64));
        }
    }
    prompt_ids.push(meta.text_end as i64);
    prompt_ids.push(meta.speech_start as i64);
    for &code in &speaker.codes {
        if let Some(&tok_id) = meta.speech_token_ids.get(code as usize) {
            prompt_ids.push(tok_id as i64);
        }
    }

    // Reverse map from speech token ID -> NeuCodec integer code [0..65536).
    let mut tok_to_code: HashMap<u32, i32> = HashMap::with_capacity(meta.speech_token_ids.len());
    for (code_idx, &tok_id) in meta.speech_token_ids.iter().enumerate() {
        tok_to_code.insert(tok_id, code_idx as i32);
    }

    let kv_is_f16 = backbone.inputs().iter().any(|i| {
        i.name().ends_with(".key")
            && matches!(
                i.dtype(),
                ValueType::Tensor {
                    ty: TensorElementType::Float16,
                    ..
                }
            )
    });
    let mut past_k: Vec<DynValue> = Vec::with_capacity(meta.layers);
    let mut past_v: Vec<DynValue> = Vec::with_capacity(meta.layers);
    let empty_kv_shape = vec![1_i64, meta.kv_heads as i64, 0_i64, meta.head_dim as i64];
    for _ in 0..meta.layers {
        let mk = || -> Result<DynValue> {
            match kv_is_f16 {
                true => Ok(Tensor::from_array((empty_kv_shape.clone(), Vec::<f16>::new()))
                    .map_err(|e| ZenkoError::Provider(format!("NeuTTS f16 KV init failed: {e}")))?
                    .into_dyn()),
                false => Ok(Tensor::from_array((empty_kv_shape.clone(), Vec::<f32>::new()))
                    .map_err(|e| ZenkoError::Provider(format!("NeuTTS f32 KV init failed: {e}")))?
                    .into_dyn()),
            }
        };
        past_k.push(mk()?);
        past_v.push(mk()?);
    }

    let eos_id = meta.speech_end as usize;
    let min_new_tokens = 36usize;
    let max_steps = meta
        .max_context
        .saturating_sub(prompt_ids.len())
        .min((text.len() * 6 + 120).clamp(120, 750));

    let mut cur_ids = prompt_ids;
    let mut pos_start = 0_i64;
    let mut generated_codes: Vec<i32> = Vec::with_capacity(256);

    for step in 0..max_steps {
        let seq_len = cur_ids.len() as i64;
        let total_len = pos_start + seq_len;
        let ids_t = Tensor::from_array((vec![1_i64, seq_len], cur_ids))
            .map_err(|e| ZenkoError::Provider(format!("NeuTTS input_ids failed: {e}")))?;
        let mask_t = Tensor::from_array((vec![1_i64, total_len], vec![1_i64; total_len as usize]))
            .map_err(|e| ZenkoError::Provider(format!("NeuTTS mask failed: {e}")))?;
        let pos_vec: Vec<i64> = (pos_start..total_len).collect();
        let pos_t = Tensor::from_array((vec![1_i64, seq_len], pos_vec))
            .map_err(|e| ZenkoError::Provider(format!("NeuTTS position_ids failed: {e}")))?;

        let mut feeds: Vec<(String, SessionInputValue<'_>)> =
            Vec::with_capacity(3 + meta.layers * 2);
        feeds.push(("input_ids".into(), SessionInputValue::from(ids_t)));
        feeds.push(("attention_mask".into(), SessionInputValue::from(mask_t)));
        feeds.push(("position_ids".into(), SessionInputValue::from(pos_t)));
        for layer in 0..meta.layers {
            feeds.push((
                format!("past_key_values.{layer}.key"),
                SessionInputValue::from(&past_k[layer]),
            ));
            feeds.push((
                format!("past_key_values.{layer}.value"),
                SessionInputValue::from(&past_v[layer]),
            ));
        }

        let mut outputs = backbone
            .run(feeds)
            .map_err(|e| ZenkoError::Provider(format!("NeuTTS step {step} failed: {e}")))?;
        let next_tok = {
            let logits_v = outputs
                .get("logits")
                .or_else(|| (outputs.len() > 0).then(|| &outputs[0]))
                .ok_or_else(|| ZenkoError::Provider("NeuTTS backbone missing logits".into()))?;
            let (dims, flat) = extract_f32_vec(logits_v)?;
            let vocab_sz = dims.last().copied().unwrap_or(0) as usize;
            if vocab_sz == 0 || flat.len() < vocab_sz {
                return Err(ZenkoError::Provider("NeuTTS logits shape empty".into()));
            }
            let last_slice = &flat[flat.len() - vocab_sz..];
            let suppress = (generated_codes.len() < min_new_tokens).then_some(eos_id);
            sample_neutts_token(last_slice, suppress)
        };

        if next_tok == eos_id {
            break;
        }
        if let Some(&code) = tok_to_code.get(&(next_tok as u32)) {
            generated_codes.push(code);
        }

        for layer in 0..meta.layers {
            if let Some(k) = outputs.remove(format!("present.{layer}.key")) {
                past_k[layer] = k;
            }
            if let Some(v) = outputs.remove(format!("present.{layer}.value")) {
                past_v[layer] = v;
            }
        }
        pos_start = total_len;
        cur_ids = vec![next_tok as i64];
    }

    if generated_codes.is_empty() {
        return Err(ZenkoError::Provider(
            "NeuTTS-2E produced zero speech codec tokens".into(),
        ));
    }

    // Decode NeuCodec integer codes into 24 kHz mono audio waveform.
    let codec_in = codec
        .inputs()
        .first()
        .ok_or_else(|| ZenkoError::Provider("NeuCodec decoder has no inputs".into()))?;
    let codec_in_name = codec_in.name().to_string();
    let codec_wants_i64 = matches!(
        codec_in.dtype(),
        ValueType::Tensor {
            ty: TensorElementType::Int64,
            ..
        }
    );
    let n_codes = generated_codes.len() as i64;
    let code_tensor: DynValue = match codec_wants_i64 {
        true => {
            let v: Vec<i64> = generated_codes.into_iter().map(|c| c as i64).collect();
            Tensor::from_array((vec![1_i64, 1_i64, n_codes], v))
                .map_err(|e| ZenkoError::Provider(format!("NeuCodec i64 input failed: {e}")))?
                .into_dyn()
        }
        false => Tensor::from_array((vec![1_i64, 1_i64, n_codes], generated_codes))
            .map_err(|e| ZenkoError::Provider(format!("NeuCodec i32 input failed: {e}")))?
            .into_dyn(),
    };

    let codec_out = codec
        .run(vec![(codec_in_name, SessionInputValue::from(code_tensor))])
        .map_err(|e| ZenkoError::Provider(format!("NeuCodec decode failed: {e}")))?;
    let audio_v = (codec_out.len() > 0)
        .then(|| &codec_out[0])
        .ok_or_else(|| ZenkoError::Provider("NeuCodec produced no waveform output".into()))?;
    let samples = extract_f32_vec(audio_v)?.1;
    let sr = meta.sample_rate.max(VOICE_NEUTTS_SAMPLE_RATE);
    let label = match emotion_tok {
        Some(_) => format!("{}:{emotion_name}", speaker.name),
        None => speaker.name.clone(),
    };
    Ok((samples, sr, label))
}

/// Synthesizes full WAV audio via any in-process ONNX TTS engine.
pub async fn synthesize_onnx_tts(
    models_root: PathBuf,
    model_id: String,
    engine: VoiceLocalEngine,
    text: String,
    voice: String,
    rate: f32,
    idle_unload_secs: u64,
) -> Result<TtsAudio> {
    let (audio, used_at) = tokio::task::spawn_blocking(move || -> Result<(TtsAudio, Instant)> {
        let mut guard = onnx_tts_cell()
            .lock()
            .map_err(|_| ZenkoError::Provider("ONNX TTS cache lock poisoned".into()))?;
        let (slot, used_at) =
            ensure_onnx_tts_loaded(&mut guard, &models_root, &model_id, engine, idle_unload_secs)?;

        let mut pcm_out: Vec<f32> = Vec::new();
        let (sample_rate, resolved_voice) = match &mut slot.backend {
            OnnxTtsBackend::Chotu {
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
            } => run_chotu_streaming(
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
                &text,
                &voice,
                |chunk, _| {
                    pcm_out.extend_from_slice(chunk);
                    true
                },
            )?,
            OnnxTtsBackend::Kitten {
                session,
                vocab,
                voices,
                lexicon,
                g2p_us,
                g2p_gb,
            } => {
                let pause_samples = (VOICE_KITTEN_SAMPLE_RATE as usize) / 14;
                run_kitten_streaming(
                    session,
                    vocab,
                    voices,
                    lexicon,
                    g2p_us,
                    g2p_gb,
                    &text,
                    &voice,
                    rate,
                    VOICE_KOKORO_MAX_CHUNK_TOKENS,
                    |chunk, _| {
                        if !pcm_out.is_empty() {
                            pcm_out.extend(std::iter::repeat_n(0.0_f32, pause_samples));
                        }
                        pcm_out.extend_from_slice(chunk);
                        true
                    },
                )?
            }
            OnnxTtsBackend::Kokoro {
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
            } => {
                let pause_samples = (VOICE_KOKORO_ONNX_SAMPLE_RATE as usize) / 12;
                run_kokoro_onnx_streaming(
                    session,
                    model_dir,
                    vocab,
                    voice_cache,
                    g2p_us,
                    g2p_gb,
                    &text,
                    &voice,
                    rate,
                    VOICE_KOKORO_MAX_CHUNK_TOKENS,
                    |chunk, _| {
                        if !pcm_out.is_empty() {
                            pcm_out.extend(std::iter::repeat_n(0.0_f32, pause_samples));
                        }
                        pcm_out.extend_from_slice(chunk);
                        true
                    },
                )?
            }
            OnnxTtsBackend::NeuTts {
                backbone,
                codec,
                tokenizer,
                meta,
            } => {
                let (samples, sr, v) =
                    run_neutts_synthesis(backbone, codec, tokenizer, meta, &text, &voice)?;
                pcm_out = samples;
                (sr, v)
            }
        };

        if idle_unload_secs == 0 {
            *guard = None;
            set_onnx_tts_snap(None);
        }

        let wav = encode_pcm16_mono_wav(&pcm_out, sample_rate);
        Ok((
            TtsAudio {
                bytes: wav,
                mime_type: "audio/wav".into(),
                provider: "native_rust".into(),
                voice: resolved_voice,
            },
            used_at,
        ))
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("ONNX TTS worker panicked: {e}")))??;

    schedule_onnx_idle_reap(true, idle_unload_secs, used_at);
    Ok(audio)
}

/// Streams incremental `ZKTS` 16-bit LE PCM frames from any in-process ONNX TTS engine.
pub async fn synthesize_onnx_tts_stream(
    models_root: PathBuf,
    model_id: String,
    engine: VoiceLocalEngine,
    text: String,
    voice: String,
    rate: f32,
    idle_unload_secs: u64,
) -> Result<NativeTtsStream> {
    let (init_tx, init_rx) = tokio::sync::oneshot::channel::<Result<(u32, String)>>();
    let (frame_tx, frame_rx) =
        tokio::sync::mpsc::channel::<Vec<u8>>(VOICE_TTS_STREAM_CHANNEL_CAPACITY);

    tokio::task::spawn_blocking(move || {
        let mut guard = match onnx_tts_cell().lock() {
            Ok(g) => g,
            Err(_) => {
                let _ = init_tx.send(Err(ZenkoError::Provider(
                    "ONNX TTS cache lock poisoned".into(),
                )));
                return;
            }
        };
        let (slot, used_at) = match ensure_onnx_tts_loaded(
            &mut guard,
            &models_root,
            &model_id,
            engine,
            idle_unload_secs,
        ) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = init_tx.send(Err(e));
                return;
            }
        };

        let sample_rate = match &slot.backend {
            OnnxTtsBackend::Chotu { .. } => VOICE_CHOTU_SAMPLE_RATE,
            OnnxTtsBackend::Kitten { .. } => VOICE_KITTEN_SAMPLE_RATE,
            OnnxTtsBackend::Kokoro { .. } => VOICE_KOKORO_ONNX_SAMPLE_RATE,
            OnnxTtsBackend::NeuTts { meta, .. } => meta.sample_rate.max(VOICE_NEUTTS_SAMPLE_RATE),
        };
        let resolved_voice_hint = voice.trim().to_string();
        if init_tx.send(Ok((sample_rate, resolved_voice_hint))).is_err() {
            return;
        }
        if frame_tx
            .blocking_send(encode_pcm_stream_header(sample_rate).to_vec())
            .is_err()
        {
            return;
        }

        let mut sent_any = false;
        let res: Result<(u32, String)> = match &mut slot.backend {
            OnnxTtsBackend::Chotu {
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
            } => run_chotu_streaming(
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
                &text,
                &voice,
                |chunk, is_final| {
                    if frame_tx.is_closed() {
                        return false;
                    }
                    let frame = encode_pcm_stream_frame(chunk, 0, is_final);
                    sent_any = true;
                    frame_tx.blocking_send(frame).is_ok()
                },
            ),
            OnnxTtsBackend::Kitten {
                session,
                vocab,
                voices,
                lexicon,
                g2p_us,
                g2p_gb,
            } => run_kitten_streaming(
                session,
                vocab,
                voices,
                lexicon,
                g2p_us,
                g2p_gb,
                &text,
                &voice,
                rate,
                VOICE_KOKORO_FIRST_CHUNK_MAX_TOKENS,
                |chunk, is_final| {
                    if frame_tx.is_closed() {
                        return false;
                    }
                    let pause = if sent_any {
                        VOICE_KOKORO_INTER_CHUNK_PAUSE_MS
                    } else {
                        0
                    };
                    let frame = encode_pcm_stream_frame(chunk, pause, is_final);
                    sent_any = true;
                    frame_tx.blocking_send(frame).is_ok()
                },
            ),
            OnnxTtsBackend::Kokoro {
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
            } => run_kokoro_onnx_streaming(
                session,
                model_dir,
                vocab,
                voice_cache,
                g2p_us,
                g2p_gb,
                &text,
                &voice,
                rate,
                VOICE_KOKORO_FIRST_CHUNK_MAX_TOKENS,
                |chunk, is_final| {
                    if frame_tx.is_closed() {
                        return false;
                    }
                    let pause = if sent_any {
                        VOICE_KOKORO_INTER_CHUNK_PAUSE_MS
                    } else {
                        0
                    };
                    let frame = encode_pcm_stream_frame(chunk, pause, is_final);
                    sent_any = true;
                    frame_tx.blocking_send(frame).is_ok()
                },
            ),
            OnnxTtsBackend::NeuTts {
                backbone,
                codec,
                tokenizer,
                meta,
            } => run_neutts_synthesis(backbone, codec, tokenizer, meta, &text, &voice).map(
                |(samples, sr, v)| {
                    let frame = encode_pcm_stream_frame(&samples, 0, true);
                    let _ = frame_tx.blocking_send(frame);
                    (sr, v)
                },
            ),
        };
        let _ = res;

        if idle_unload_secs == 0 {
            *guard = None;
            set_onnx_tts_snap(None);
        }
        drop(guard);
        schedule_onnx_idle_reap(true, idle_unload_secs, used_at);
    });

    let (sample_rate, resolved_voice) = init_rx
        .await
        .map_err(|_| ZenkoError::Provider("ONNX TTS stream worker cancelled".into()))??;

    Ok(NativeTtsStream {
        sample_rate,
        voice: resolved_voice,
        rx: frame_rx,
    })
}
