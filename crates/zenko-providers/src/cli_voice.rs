//! Native standalone CLI/GGUF TTS runners (zero Python):
//! - **Gradium Phonon-31M EN (Q4K GGUF):** invokes pure-Rust `ptts` binary on local weights.
//! - **Zyphra ZONOS3-Mini (AD-Q4_K_M GGUF):** invokes `llama-tts` (`llama.cpp` libmtmd) on local GGUF + mmproj.

use crate::onnx_runtime::optimal_audio_cpu_threads;
use crate::voice::{TtsAudio, detect_tamil_script};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;
use zenko_core::{
    Result, VOICE_CLI_TTS_TIMEOUT_SECS, VOICE_LLAMA_TTS_HOME_CANDIDATES,
    VOICE_PHONON_DEFAULT_VOICE, VOICE_PTTS_HOME_CANDIDATES, VOICE_ZONOS3_DEFAULT_VOICE,
    ZenkoError, new_id,
};

fn resolve_binary(bin_name: &str, home_candidates: &[&str]) -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in home_candidates {
            let p = home.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(bin_name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

async fn run_wav_producing_command(
    mut cmd: Command,
    out_wav: &Path,
    label: &str,
) -> Result<Vec<u8>> {
    let output = tokio::time::timeout(
        Duration::from_secs(VOICE_CLI_TTS_TIMEOUT_SECS),
        cmd.output(),
    )
    .await
    .map_err(|_| ZenkoError::Provider(format!("{label} synthesis timed out")))?
    .map_err(|e| ZenkoError::Provider(format!("failed launching {label}: {e}")))?;

    if !output.status.success() {
        let _ = tokio::fs::remove_file(out_wav).await;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        return Err(ZenkoError::Provider(format!(
            "{label} exited with {}: {}",
            output.status,
            detail.chars().take(320).collect::<String>()
        )));
    }

    let wav_bytes = tokio::fs::read(out_wav).await.map_err(|e| {
        ZenkoError::Provider(format!("{label} succeeded but did not write WAV output: {e}"))
    })?;
    let _ = tokio::fs::remove_file(out_wav).await;
    if wav_bytes.len() < 44 {
        return Err(ZenkoError::Provider(format!(
            "{label} produced an empty WAV file"
        )));
    }
    Ok(wav_bytes)
}

/// Synthesizes English speech via native Rust `ptts` using local `phonon-31m-en` Q4K GGUF weights.
pub async fn synthesize_phonon_cli(
    models_root: PathBuf,
    model_id: String,
    text: String,
    voice: String,
    _rate: f32,
) -> Result<TtsAudio> {
    let dir = models_root.join(&model_id);
    let weights = dir.join("model.q4k.gguf");
    if !weights.is_file() {
        return Err(ZenkoError::Provider(format!(
            "Phonon-31M weights missing at `{}`. Open Settings -> Text-to-Speech and click Download.",
            weights.display()
        )));
    }
    let ptts_bin = resolve_binary("ptts", VOICE_PTTS_HOME_CANDIDATES).ok_or_else(|| {
        ZenkoError::Provider(
            "Native Rust `ptts` binary not found in `~/.local/bin/ptts` or PATH.".into(),
        )
    })?;

    let tmp_wav = std::env::temp_dir().join(format!("zenko_phonon_{}.wav", new_id()));
    let threads = optimal_audio_cpu_threads().to_string();
    let voice_trimmed = voice.trim();
    let resolved_voice = match voice_trimmed.is_empty() || voice_trimmed == VOICE_PHONON_DEFAULT_VOICE
    {
        true => VOICE_PHONON_DEFAULT_VOICE.to_string(),
        false => voice_trimmed.to_string(),
    };

    let mut cmd = Command::new(&ptts_bin);
    cmd.arg("-m")
        .arg(&dir)
        .arg("--weights")
        .arg("model.q4k.gguf")
        .arg("--lang")
        .arg("en")
        .arg("--device")
        .arg("cpu")
        .arg("--threads")
        .arg(&threads)
        .arg("-o")
        .arg(&tmp_wav);
    if resolved_voice != VOICE_PHONON_DEFAULT_VOICE {
        let custom_sf = dir.join("voices").join(format!("{resolved_voice}.safetensors"));
        if custom_sf.is_file() {
            cmd.arg("-v").arg(&custom_sf);
        }
    }
    cmd.arg(&text);

    let wav_bytes = run_wav_producing_command(cmd, &tmp_wav, "Phonon-31M (ptts)").await?;
    Ok(TtsAudio {
        bytes: wav_bytes,
        mime_type: "audio/wav".into(),
        provider: "native_rust".into(),
        voice: resolved_voice,
    })
}

/// Synthesizes 44.1 kHz multilingual speech (43 languages incl. EN & Tamil) via `llama-tts`
/// using local `ZONOS3-Mini-AD-Q4_K_M.gguf` + `mmproj-ZONOS3-Mini-F16.gguf`.
pub async fn synthesize_zonos3_cli(
    models_root: PathBuf,
    model_id: String,
    text: String,
    voice: String,
    _rate: f32,
) -> Result<TtsAudio> {
    let dir = models_root.join(&model_id);
    let backbone = dir.join("ZONOS3-Mini-AD-Q4_K_M.gguf");
    const MMPROJ_CANDIDATES: &[&str] = &[
        "mmproj-ZONOS3-Mini-F32.gguf",
        "mmproj-ZONOS3-Mini-Q8_0.gguf",
        "mmproj-ZONOS3-Mini-F16.gguf",
    ];
    let mmproj = MMPROJ_CANDIDATES
        .iter()
        .map(|name| dir.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| dir.join(MMPROJ_CANDIDATES[0]));
    if !backbone.is_file() || !mmproj.is_file() {
        return Err(ZenkoError::Provider(format!(
            "ZONOS3-Mini GGUF weights missing in `{}`. Open Settings -> Text-to-Speech and click Download.",
            dir.display()
        )));
    }
    let llama_tts_bin =
        resolve_binary("llama-tts", VOICE_LLAMA_TTS_HOME_CANDIDATES).ok_or_else(|| {
            ZenkoError::Provider(
                "`llama-tts` binary not found in `~/.local/bin/llama-tts`, `~/llama.cpp/build/bin/llama-tts`, or PATH.".into(),
            )
        })?;

    let tmp_wav = std::env::temp_dir().join(format!("zenko_zonos3_{}.wav", new_id()));
    let threads = optimal_audio_cpu_threads().to_string();
    let voice_trimmed = voice.trim();
    let resolved_voice = match voice_trimmed.contains("_en-") || voice_trimmed.len() >= 10 {
        true => voice_trimmed.to_string(),
        false => VOICE_ZONOS3_DEFAULT_VOICE.to_string(),
    };
    let lang = match detect_tamil_script(&text) {
        true => "ta",
        false => "en",
    };

    let mut cmd = Command::new(&llama_tts_bin);
    cmd.arg("-m")
        .arg(&backbone)
        .arg("-mm")
        .arg(&mmproj)
        .arg("-t")
        .arg(&threads)
        .arg("--tts-voice")
        .arg(&resolved_voice)
        .arg("--tts-lang")
        .arg(lang)
        .arg("-p")
        .arg(&text)
        .arg("-o")
        .arg(&tmp_wav);

    let wav_bytes = run_wav_producing_command(cmd, &tmp_wav, "ZONOS3-Mini (llama-tts)").await?;
    Ok(TtsAudio {
        bytes: wav_bytes,
        mime_type: "audio/wav".into(),
        provider: "native_rust".into(),
        voice: resolved_voice,
    })
}
