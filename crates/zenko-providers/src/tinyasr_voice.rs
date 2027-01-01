//! Native pure-Rust `TelegramMessenger/TinyASR` INT4 Zipformer/Zapformer STT engine.
//!
//! Runs completely in-process via `tinyasr` (`dkaraush/tinyasr`, Apache-2.0, zero external
//! dependencies, AVX2/AVX-512/NEON SIMD kernels) with built-in Silero VAD, punctuation,
//! capitalization, and bounded idle RAM eviction.

use crate::voice::SttResult;
use flate2::read::GzDecoder;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use zenko_core::{
    Result, VOICE_TINYASR_FULL_BEAM, VOICE_TINYASR_MAX_THREADS, VOICE_TINYASR_STREAM_BEAM,
    ZenkoError, find_voice_local_model,
};

struct CachedTinyAsr {
    model_id: String,
    models: Arc<tinyasr::Models>,
    last_used: Instant,
}

static TINYASR_CACHE: OnceLock<Mutex<Option<CachedTinyAsr>>> = OnceLock::new();
static TINYASR_SNAPSHOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn cache_cell() -> &'static Mutex<Option<CachedTinyAsr>> {
    TINYASR_CACHE.get_or_init(|| Mutex::new(None))
}

fn snapshot_cell() -> &'static Mutex<Option<String>> {
    TINYASR_SNAPSHOT.get_or_init(|| Mutex::new(None))
}

fn set_loaded_snapshot(model_id: Option<String>) {
    if let Ok(mut guard) = snapshot_cell().lock() {
        *guard = model_id;
    }
}

pub(crate) fn tinyasr_loaded_model() -> Option<String> {
    snapshot_cell().lock().ok().and_then(|g| g.clone())
}

pub(crate) fn unload_tinyasr_models() -> Vec<String> {
    let mut unloaded = Vec::new();
    if let Ok(mut guard) = cache_cell().try_lock()
        && let Some(entry) = guard.take()
    {
        set_loaded_snapshot(None);
        unloaded.push(format!("stt:{}", entry.model_id));
    }
    unloaded
}

fn schedule_tinyasr_idle_reap(idle_unload_secs: u64, used_at: Instant) {
    if idle_unload_secs == 0 {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(idle_unload_secs)).await;
        if let Ok(mut guard) = cache_cell().try_lock()
            && let Some(entry) = guard.as_ref()
            && entry.last_used == used_at
        {
            guard.take();
            set_loaded_snapshot(None);
        }
    });
}

/// Decompresses a `.gz` file into memory (or reads raw uncompressed bytes if not gzipped).
fn read_maybe_gzipped(path: &Path) -> Result<Vec<u8>> {
    let raw = std::fs::read(path).map_err(|e| {
        ZenkoError::Provider(format!(
            "failed to read TinyASR artifact `{}`: {e}",
            path.display()
        ))
    })?;
    if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut decoder = GzDecoder::new(raw.as_slice());
        let mut out = Vec::with_capacity(raw.len().saturating_mul(2));
        decoder.read_to_end(&mut out).map_err(|e| {
            ZenkoError::Provider(format!(
                "failed to gunzip TinyASR artifact `{}`: {e}",
                path.display()
            ))
        })?;
        Ok(out)
    } else {
        Ok(raw)
    }
}

/// Resolves `(asr_path, vad_path)` declaratively from the catalog descriptor for `model_id`.
fn resolve_model_paths(models_root: &Path, model_id: &str) -> Result<(PathBuf, PathBuf)> {
    let desc = find_voice_local_model(model_id).ok_or_else(|| {
        ZenkoError::Provider(format!("unknown TinyASR local model `{model_id}`"))
    })?;
    let dir = models_root.join(desc.id);
    let mut asr_path: Option<PathBuf> = None;
    let mut vad_path: Option<PathBuf> = None;
    for f in desc.files {
        let lower = f.relative_path.to_ascii_lowercase();
        if lower.ends_with(".tzf.gz") || lower.ends_with(".tzf") {
            asr_path = Some(dir.join(f.relative_path));
        } else if lower.contains("vad") && (lower.ends_with(".onnx.gz") || lower.ends_with(".onnx"))
        {
            vad_path = Some(dir.join(f.relative_path));
        }
    }
    let asr = asr_path.ok_or_else(|| {
        ZenkoError::Provider(format!("TinyASR model `{model_id}` missing `.tzf.gz` entry"))
    })?;
    let vad = vad_path.ok_or_else(|| {
        ZenkoError::Provider(format!(
            "TinyASR model `{model_id}` missing `silero_vad.onnx.gz` entry"
        ))
    })?;
    if !asr.is_file() || !vad.is_file() {
        return Err(ZenkoError::Provider(format!(
            "TinyASR model `{model_id}` is not downloaded yet. Open Settings -> Speech-to-Text and click Download."
        )));
    }
    Ok((asr, vad))
}

fn load_or_get_models(models_root: &Path, model_id: &str) -> Result<(Arc<tinyasr::Models>, Instant)> {
    let mut guard = cache_cell()
        .lock()
        .map_err(|_| ZenkoError::Provider("TinyASR model cache lock poisoned".into()))?;
    if let Some(entry) = guard.as_mut()
        && entry.model_id == model_id
    {
        let now = Instant::now();
        entry.last_used = now;
        return Ok((Arc::clone(&entry.models), now));
    }

    let (asr_path, vad_path) = resolve_model_paths(models_root, model_id)?;
    let asr_bytes = read_maybe_gzipped(&asr_path)?;
    let vad_bytes = read_maybe_gzipped(&vad_path)?;

    let mut loaded = tinyasr::Models::load(tinyasr::Files {
        asr: &asr_bytes,
        vad: &vad_bytes,
    })
    .map_err(|e| ZenkoError::Provider(format!("failed to load TinyASR `{model_id}`: {e}")))?;

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, VOICE_TINYASR_MAX_THREADS))
        .unwrap_or(2);
    loaded.set_threads(threads);

    let arc = Arc::new(loaded);
    let now = Instant::now();
    *guard = Some(CachedTinyAsr {
        model_id: model_id.to_string(),
        models: Arc::clone(&arc),
        last_used: now,
    });
    set_loaded_snapshot(Some(model_id.to_string()));
    Ok((arc, now))
}

/// Resolves a single supported language code from `available` given a user language hint
/// (`"auto"`, `"en"`, `"en-US"`, `"ta"`, `"ta-IN"`, etc.), defaulting to `available[0]`.
pub(crate) fn select_tinyasr_lang<'a>(available: &[&'a str], requested: &str) -> &'a str {
    let trimmed = requested.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        let primary = trimmed
            .split(['-', '_', ','])
            .next()
            .map(str::trim)
            .unwrap_or(trimmed);
        if let Some(&exact) = available
            .iter()
            .find(|c| c.eq_ignore_ascii_case(trimmed) || c.eq_ignore_ascii_case(primary))
        {
            return exact;
        }
        if let Some(&prefix_match) = available.iter().find(|c| {
            c.split(['-', '_'])
                .next()
                .is_some_and(|base| base.eq_ignore_ascii_case(primary))
        }) {
            return prefix_match;
        }
    }
    available.first().copied().unwrap_or("en")
}

/// Formats `tinyasr::Word` slices into clean spaced text respecting `Word::join`.
pub(crate) fn stitch_tinyasr_words(pieces: impl IntoIterator<Item = Vec<tinyasr::Word>>) -> String {
    let mut out = String::new();
    for words in pieces {
        for w in words {
            let piece = w.text.trim();
            if piece.is_empty() {
                continue;
            }
            if !out.is_empty() && !w.join {
                out.push(' ');
            }
            out.push_str(piece);
        }
    }
    out.trim().to_string()
}

fn transcribe_blocking(
    models_root: &Path,
    model_id: &str,
    pcm_16k: &[f32],
    language_hint: &str,
    streaming_tight_budget: bool,
) -> Result<(SttResult, Instant)> {
    let (models, used_at) = load_or_get_models(models_root, model_id)?;
    let langs = models.langs();
    let chosen_lang = select_tinyasr_lang(&langs, language_hint).to_string();
    let beam = match streaming_tight_budget {
        true => VOICE_TINYASR_STREAM_BEAM,
        false => VOICE_TINYASR_FULL_BEAM,
    };

    let mut tx = tinyasr::Transcription::new(&models, &chosen_lang, beam).map_err(|e| {
        ZenkoError::Provider(format!(
            "TinyASR session init failed for `{model_id}` (lang={chosen_lang}): {e}"
        ))
    })?;
    tx.push(pcm_16k);
    tx.finish();
    let text = stitch_tinyasr_words(tx);

    Ok((
        SttResult {
            text,
            provider: "native_rust".into(),
            language: chosen_lang,
        },
        used_at,
    ))
}

/// Transcribes 16 kHz mono `f32` PCM audio in-process using `TelegramMessenger/TinyASR`.
pub async fn transcribe_tinyasr_pcm_16k(
    models_root: PathBuf,
    model_id: String,
    pcm_16k: Vec<f32>,
    language_hint: String,
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<SttResult> {
    let (res, used_at) = tokio::task::spawn_blocking(move || {
        transcribe_blocking(
            &models_root,
            &model_id,
            &pcm_16k,
            &language_hint,
            streaming_tight_budget,
        )
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("TinyASR worker panicked: {e}")))??;

    schedule_tinyasr_idle_reap(idle_unload_secs, used_at);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_tinyasr_lang_handles_exact_locale_and_fallback() {
        let eu = ["en", "es", "it", "pt"];
        assert_eq!(select_tinyasr_lang(&eu, "auto"), "en");
        assert_eq!(select_tinyasr_lang(&eu, "en-US"), "en");
        assert_eq!(select_tinyasr_lang(&eu, "ES"), "es");
        assert_eq!(select_tinyasr_lang(&eu, "ta"), "en");

        let indic = ["ta", "te", "kn", "ml"];
        assert_eq!(select_tinyasr_lang(&indic, "ta-IN"), "ta");
        assert_eq!(select_tinyasr_lang(&indic, "auto"), "ta");
        assert_eq!(select_tinyasr_lang(&indic, "ml"), "ml");
    }

    #[test]
    fn stitch_tinyasr_words_respects_join_flag() {
        let pieces = vec![
            vec![
                tinyasr::Word {
                    text: "Hello,".into(),
                    start: 0.0,
                    end: 0.4,
                    join: false,
                },
                tinyasr::Word {
                    text: "world!".into(),
                    start: 0.4,
                    end: 0.9,
                    join: false,
                },
            ],
            vec![tinyasr::Word {
                text: "—ok".into(),
                start: 1.0,
                end: 1.2,
                join: true,
            }],
        ];
        assert_eq!(stitch_tinyasr_words(pieces), "Hello, world!—ok");
    }

    #[tokio::test]
    #[ignore = "live local TinyASR model benchmark (requires downloaded models in ~/.zenko/models/voice)"]
    async fn live_tinyasr_en_and_tamil_roundtrip_benchmark() {
        let root = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
            .join(".zenko")
            .join("models")
            .join("voice");
        // Generate crisp English speech via local Kokoro-82M TTS and round-trip through TinyASR EN!
        let phrase = "Hello from Zenko! The quick brown fox jumps over the lazy dog.";
        let tts = crate::native_voice::synthesize_native_tts(
            root.clone(),
            "kokoro-82m-onnx-q4".into(),
            phrase.into(),
            "af_heart".into(),
            1.0,
            60,
        )
        .await
        .expect("kokoro tts");
        let t0 = Instant::now();
        let stt_en = crate::native_voice::transcribe_native_stt_with_lang(
            root.clone(),
            "tinyasr-en-int4".into(),
            tts.bytes.clone(),
            "en".into(),
            60,
        )
        .await
        .expect("tinyasr-en-int4 cold");
        let cold_ms = t0.elapsed().as_millis();

        let t1 = Instant::now();
        let stt_en_warm = crate::native_voice::transcribe_native_stt_with_lang(
            root.clone(),
            "tinyasr-en-int4".into(),
            tts.bytes,
            "en".into(),
            60,
        )
        .await
        .expect("tinyasr-en-int4 warm");
        let warm_ms = t1.elapsed().as_millis();
        println!(
            "TinyASR EN cold={cold_ms}ms warm={warm_ms}ms lang={} text={:?}",
            stt_en.language, stt_en_warm.text
        );
        let lower = stt_en_warm.text.to_ascii_lowercase();
        assert!(
            lower.contains("quick") && lower.contains("fox") && lower.contains("dog"),
            "unexpected TinyASR EN transcript: {:?}",
            stt_en_warm.text
        );

        // Verify TinyASR Tamil/Indic pack loads cleanly & runs without panic on 16kHz PCM
        let t2 = Instant::now();
        let pcm_sil = vec![0.0_f32; 16_000];
        let stt_ta = transcribe_tinyasr_pcm_16k(
            root.clone(),
            "tinyasr-tamil-int4".into(),
            pcm_sil,
            "ta".into(),
            60,
            false,
        )
        .await
        .expect("tinyasr-tamil-int4 load & run");
        println!(
            "TinyASR TA load+run={}ms lang={} text={:?}",
            t2.elapsed().as_millis(),
            stt_ta.language,
            stt_ta.text
        );
        assert_eq!(stt_ta.language, "ta");
    }
}
