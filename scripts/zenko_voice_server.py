#!/usr/bin/env python3
"""Zenko Local CPU Voice Engine (TTS + STT) for English & Tamil.

OpenAI-compatible local HTTP server on 127.0.0.1:8880 with zero PyTorch bloat:
  - English TTS : kokoro-onnx (kokoro-v1.0.int8.onnx + voices-v1.0.bin)
  - Tamil TTS   : sherpa-onnx VITS (Meta MMS-TTS Tamil: model.onnx + tokens.txt)
  - Mixed EN+TA : deterministic Unicode segment splitter + 24 kHz WAV stitch
  - EN/Auto STT : faster-whisper (Systran/faster-whisper-small, CTranslate2 INT8 + VAD)
  - Tamil STT   : faster-whisper (abishek-aiml/ada-stt-tamil-74m, CTranslate2 INT8, no timestamps)
  - Low-RAM     : lazy model loading + automatic idle weight eviction (--idle-secs)
"""

from __future__ import annotations

import argparse
import ctypes
import gc
import io
import os
import resource
import shutil
import subprocess
import tempfile
import threading
import time
import wave
from pathlib import Path
from typing import Any

import numpy as np
import uvicorn
from fastapi import FastAPI, File, Form, HTTPException, UploadFile
from fastapi.responses import JSONResponse, Response
from pydantic import BaseModel

TARGET_SAMPLE_RATE = 24000
TAMIL_START = 0x0B80
TAMIL_END = 0x0BFF
VALID_KOKORO_PREFIXES = ("af_", "am_", "bf_", "bm_", "ef_", "em_", "ff_", "hf_", "hm_", "if_", "im_", "jf_", "jm_", "pf_", "pm_", "zf_", "zm_")
DEFAULT_KOKORO_VOICE = "af_heart"


def is_tamil_char(ch: str) -> bool:
    code = ord(ch)
    return TAMIL_START <= code <= TAMIL_END


def has_tamil_script(text: str) -> bool:
    count = 0
    for ch in text:
        if is_tamil_char(ch):
            count += 1
            if count >= 2:
                return True
    return False


def split_en_ta_segments(text: str) -> list[tuple[str, str]]:
    """Splits text deterministically into ('en', ...) and ('ta', ...) runs."""
    if not has_tamil_script(text):
        cleaned = text.strip()
        return [("en", cleaned)] if cleaned else []

    has_latin = any(("a" <= ch.lower() <= "z") for ch in text)
    if not has_latin:
        cleaned = text.strip()
        return [("ta", cleaned)] if cleaned else []

    segments: list[tuple[str, str]] = []
    cur_lang: str | None = None
    buf: list[str] = []

    for token in text.split():
        tok_ta = any(is_tamil_char(c) for c in token)
        tok_en = any(("a" <= c.lower() <= "z") for c in token)
        if tok_ta and not tok_en:
            lang = "ta"
        elif tok_en and not tok_ta:
            lang = "en"
        elif tok_ta and tok_en:
            lang = "ta"
        else:
            lang = cur_lang or "en"

        if cur_lang is None:
            cur_lang = lang
            buf.append(token)
        elif lang == cur_lang:
            buf.append(token)
        else:
            segments.append((cur_lang, " ".join(buf)))
            cur_lang = lang
            buf = [token]

    if cur_lang and buf:
        segments.append((cur_lang, " ".join(buf)))
    return segments


def resample_linear(samples: np.ndarray, src_sr: int, dst_sr: int) -> np.ndarray:
    if src_sr == dst_sr or samples.size == 0:
        return samples.astype(np.float32, copy=False)
    dst_len = max(1, int(round(samples.shape[0] * (dst_sr / float(src_sr)))))
    x_old = np.linspace(0.0, 1.0, num=samples.shape[0], endpoint=False)
    x_new = np.linspace(0.0, 1.0, num=dst_len, endpoint=False)
    return np.interp(x_new, x_old, samples).astype(np.float32)


def encode_pcm16_wav(samples: np.ndarray, sample_rate: int) -> bytes:
    clipped = np.clip(samples, -1.0, 1.0)
    pcm = (clipped * 32767.0).astype(np.int16)
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate)
        wf.writeframes(pcm.tobytes())
    return buf.getvalue()


def decode_audio_16k_mono(audio_path: str) -> np.ndarray:
    """Decodes WAV/WebM/OGG/MP3/M4A into 16 kHz mono float32 PCM without PyAV kwarg breakage."""
    path = Path(audio_path)
    if path.suffix.lower() == ".wav":
        try:
            with wave.open(audio_path, "rb") as wf:
                sr = wf.getframerate()
                ch = wf.getnchannels()
                sw = wf.getsampwidth()
                raw = wf.readframes(wf.getnframes())
            if sw == 2 and raw:
                samples = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
                if ch > 1:
                    samples = samples.reshape(-1, ch).mean(axis=1)
                return resample_linear(samples, sr, 16000)
        except Exception:
            pass

    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg:
        proc = subprocess.run(
            [
                ffmpeg,
                "-nostdin",
                "-v",
                "error",
                "-i",
                audio_path,
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "f32le",
                "-",
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
        if proc.returncode == 0 and proc.stdout:
            return np.frombuffer(proc.stdout, dtype=np.float32).copy()

    import av

    resampler = av.audio.resampler.AudioResampler(format="flt", layout="mono", rate=16000)
    chunks: list[np.ndarray] = []
    with av.open(audio_path, mode="r") as container:
        for frame in container.decode(audio=0):
            for rf in resampler.resample(frame):
                arr = rf.to_ndarray()
                chunks.append(arr.reshape(-1).astype(np.float32))
    if not chunks:
        raise HTTPException(status_code=400, detail="unable to decode audio stream")
    return np.concatenate(chunks)


def trim_process_memory() -> None:
    """Returns freed glibc heap arenas (ONNX/CTranslate2) back to the OS on Linux."""
    gc.collect()
    try:
        ctypes.CDLL("libc.so.6").malloc_trim(0)
    except Exception:
        pass


def current_rss_mb() -> float:
    try:
        with open("/proc/self/statm", "r", encoding="utf-8") as fh:
            parts = fh.read().split()
            if len(parts) >= 2:
                pages = int(parts[1])
                return round((pages * os.sysconf("SC_PAGE_SIZE")) / (1024 * 1024), 1)
    except OSError:
        pass
    usage_kb = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return round(usage_kb / 1024.0, 1)


def resolve_kokoro_voice(requested: str | None) -> tuple[str, str]:
    raw = (requested or "").strip()
    if raw and raw.startswith(VALID_KOKORO_PREFIXES):
        lang = "en-gb" if raw.startswith(("bf_", "bm_")) else "en-us"
        return raw, lang
    return DEFAULT_KOKORO_VOICE, "en-us"


class LocalVoiceManager:
    """Lazy-loading, thread-safe, idle-evicting manager for local CPU TTS/STT models."""

    def __init__(self, models_dir: Path, cpu_threads: int, idle_secs: int) -> None:
        self.models_dir = models_dir
        self.cpu_threads = max(1, cpu_threads)
        self.idle_secs = max(0, idle_secs)

        self._lock = threading.Lock()
        self._tts_en: Any = None
        self._tts_ta: Any = None
        self._stt_en: Any = None
        self._stt_ta: Any = None
        self._last_used: dict[str, float] = {}

        if self.idle_secs > 0:
            reaper = threading.Thread(target=self._idle_reaper_loop, daemon=True)
            reaper.start()

    # -- Paths on disk --
    def kokoro_model_path(self) -> Path:
        base = self.models_dir / "kokoro-82m-onnx"
        for name in ("kokoro-v1.0.int8.onnx", "kokoro-v1.0.onnx", "kokoro-82m-quantized.onnx"):
            candidate = base / name
            if candidate.is_file() and candidate.stat().st_size > 1_000_000:
                return candidate
        return base / "kokoro-v1.0.int8.onnx"

    def kokoro_voices_path(self) -> Path:
        return self.models_dir / "kokoro-82m-onnx" / "voices-v1.0.bin"

    def mms_tam_dir(self) -> Path:
        return self.models_dir / "mms-tts-tam"

    def whisper_small_dir(self) -> Path:
        return self.models_dir / "faster-whisper-small"

    def ada_tamil_dir(self) -> Path:
        return self.models_dir / "ada-stt-tamil-74m"

    def installed_flags(self) -> dict[str, bool]:
        tts_en_ok = (
            self.kokoro_model_path().is_file()
            and self.kokoro_voices_path().is_file()
        )
        tts_ta_ok = (
            (self.mms_tam_dir() / "model.onnx").is_file()
            and (self.mms_tam_dir() / "tokens.txt").is_file()
        )
        stt_en_ok = (self.whisper_small_dir() / "model.bin").is_file()
        stt_ta_ok = (self.ada_tamil_dir() / "model.bin").is_file()
        return {
            "tts_en": tts_en_ok,
            "tts_ta": tts_ta_ok,
            "stt_en": stt_en_ok,
            "stt_ta": stt_ta_ok,
        }

    def loaded_names(self) -> list[str]:
        out: list[str] = []
        if self._tts_en is not None:
            out.append("tts_en")
        if self._tts_ta is not None:
            out.append("tts_ta")
        if self._stt_en is not None:
            out.append("stt_en")
        if self._stt_ta is not None:
            out.append("stt_ta")
        return out

    def _idle_reaper_loop(self) -> None:
        while True:
            time.sleep(30)
            now = time.monotonic()
            unloaded = False
            with self._lock:
                for key, attr in (
                    ("tts_en", "_tts_en"),
                    ("tts_ta", "_tts_ta"),
                    ("stt_en", "_stt_en"),
                    ("stt_ta", "_stt_ta"),
                ):
                    if getattr(self, attr) is not None:
                        last = self._last_used.get(key, now)
                        if now - last >= self.idle_secs:
                            setattr(self, attr, None)
                            self._last_used.pop(key, None)
                            unloaded = True
            if unloaded:
                trim_process_memory()

    def unload_all(self) -> list[str]:
        with self._lock:
            prev = self.loaded_names()
            self._tts_en = None
            self._tts_ta = None
            self._stt_en = None
            self._stt_ta = None
            self._last_used.clear()
        trim_process_memory()
        return prev

    # -- Lazy loaders --
    def _ensure_tts_en(self) -> Any:
        if self._tts_en is None:
            model_path = self.kokoro_model_path()
            voices_path = self.kokoro_voices_path()
            if not model_path.is_file() or not voices_path.is_file():
                raise HTTPException(
                    status_code=503,
                    detail=f"Kokoro-82M files missing in {self.models_dir / 'kokoro-82m-onnx'}",
                )
            from kokoro_onnx import Kokoro

            self._tts_en = Kokoro(str(model_path), str(voices_path))
        self._last_used["tts_en"] = time.monotonic()
        return self._tts_en

    def _ensure_tts_ta(self) -> Any:
        if self._tts_ta is None:
            tam_dir = self.mms_tam_dir()
            model_path = tam_dir / "model.onnx"
            tokens_path = tam_dir / "tokens.txt"
            if not model_path.is_file() or not tokens_path.is_file():
                raise HTTPException(
                    status_code=503,
                    detail=f"Meta MMS-TTS Tamil ONNX files missing in {tam_dir}",
                )
            import sherpa_onnx

            tts_cfg = sherpa_onnx.OfflineTtsConfig(
                model=sherpa_onnx.OfflineTtsModelConfig(
                    vits=sherpa_onnx.OfflineTtsVitsModelConfig(
                        model=str(model_path),
                        tokens=str(tokens_path),
                        data_dir="",
                    ),
                    num_threads=min(4, self.cpu_threads),
                    provider="cpu",
                )
            )
            self._tts_ta = sherpa_onnx.OfflineTts(tts_cfg)
        self._last_used["tts_ta"] = time.monotonic()
        return self._tts_ta

    def _ensure_stt_en(self) -> Any:
        if self._stt_en is None:
            model_dir = self.whisper_small_dir()
            if not (model_dir / "model.bin").is_file():
                raise HTTPException(
                    status_code=503,
                    detail=f"Faster-Whisper Small CTranslate2 model missing in {model_dir}",
                )
            from faster_whisper import WhisperModel

            self._stt_en = WhisperModel(
                str(model_dir),
                device="cpu",
                compute_type="int8",
                cpu_threads=self.cpu_threads,
            )
        self._last_used["stt_en"] = time.monotonic()
        return self._stt_en

    def _ensure_stt_ta(self) -> Any:
        if self._stt_ta is None:
            model_dir = self.ada_tamil_dir()
            if not (model_dir / "model.bin").is_file():
                raise HTTPException(
                    status_code=503,
                    detail=f"Ada STT Tamil 74M CTranslate2 model missing in {model_dir}",
                )
            from faster_whisper import WhisperModel

            self._stt_ta = WhisperModel(
                str(model_dir),
                device="cpu",
                compute_type="int8",
                cpu_threads=self.cpu_threads,
            )
        self._last_used["stt_ta"] = time.monotonic()
        return self._stt_ta

    # -- Synthesis --
    def synthesize(self, text: str, voice: str | None, model: str | None, speed: float) -> tuple[bytes, str]:
        cleaned = text.strip()
        if not cleaned:
            raise HTTPException(status_code=400, detail="empty input text")

        clamped_speed = float(max(0.5, min(2.0, speed)))
        requested_voice = (voice or "").strip()
        requested_model = (model or "").strip().lower()
        force_ta = requested_voice.lower().startswith("ta") or "mms" in requested_model or "tam" in requested_model

        segments = [("ta", cleaned)] if (force_ta and has_tamil_script(cleaned)) else split_en_ta_segments(cleaned)
        if not segments:
            raise HTTPException(status_code=400, detail="nothing speakable in input text")

        kokoro_voice, kokoro_lang = resolve_kokoro_voice(requested_voice)
        chunks: list[np.ndarray] = []
        used_engines: list[str] = []
        silence_gap = np.zeros(int(TARGET_SAMPLE_RATE * 0.08), dtype=np.float32)

        with self._lock:
            for idx, (seg_lang, seg_text) in enumerate(segments):
                if seg_lang == "ta":
                    tts_ta = self._ensure_tts_ta()
                    audio = tts_ta.generate(seg_text, sid=0, speed=clamped_speed)
                    arr = np.asarray(audio.samples, dtype=np.float32)
                    resampled = resample_linear(arr, int(audio.sample_rate), TARGET_SAMPLE_RATE)
                    if resampled.size > 0:
                        if idx > 0 and chunks:
                            chunks.append(silence_gap)
                        chunks.append(resampled)
                    if "mms-tts-tam" not in used_engines:
                        used_engines.append("mms-tts-tam")
                else:
                    tts_en = self._ensure_tts_en()
                    samples, sr = tts_en.create(
                        seg_text,
                        voice=kokoro_voice,
                        speed=clamped_speed,
                        lang=kokoro_lang,
                    )
                    arr = np.asarray(samples, dtype=np.float32)
                    resampled = resample_linear(arr, int(sr), TARGET_SAMPLE_RATE)
                    if resampled.size > 0:
                        if idx > 0 and chunks:
                            chunks.append(silence_gap)
                        chunks.append(resampled)
                    if f"kokoro/{kokoro_voice}" not in used_engines:
                        used_engines.append(f"kokoro/{kokoro_voice}")

        if not chunks:
            raise HTTPException(status_code=500, detail="synthesizer produced empty audio")

        merged = np.concatenate(chunks) if len(chunks) > 1 else chunks[0]
        wav_bytes = encode_pcm16_wav(merged, TARGET_SAMPLE_RATE)
        return wav_bytes, "+".join(used_engines)

    # -- Transcription --
    def transcribe(
        self,
        audio_path: str,
        language: str | None,
        model: str | None,
    ) -> dict[str, Any]:
        started = time.monotonic()
        audio_16k = decode_audio_16k_mono(audio_path)
        if audio_16k.size == 0:
            raise HTTPException(status_code=400, detail="decoded audio stream is empty")

        norm_lang = (language or "").strip().lower()
        norm_model = (model or "").strip().lower()
        installed = self.installed_flags()

        use_tamil = (
            norm_lang in ("ta", "ta-in", "tamil")
            or "ada" in norm_model
            or "tamil" in norm_model
        )

        with self._lock:
            if use_tamil and installed["stt_ta"]:
                stt = self._ensure_stt_ta()
                segs, _info = stt.transcribe(
                    audio_16k,
                    language="ta",
                    beam_size=5,
                    without_timestamps=True,
                    vad_filter=True,
                )
                text = " ".join(s.text.strip() for s in segs if s.text and s.text.strip()).strip()
                return {
                    "text": text,
                    "language": "ta",
                    "engine": "ada-stt-tamil-74m",
                    "duration_ms": int((time.monotonic() - started) * 1000),
                }

            if installed["stt_en"]:
                stt = self._ensure_stt_en()
                explicit_lang = "en" if norm_lang in ("en", "en-us", "en-in", "english") else (
                    "ta" if norm_lang in ("ta", "ta-in", "tamil") else None
                )
                segs, info = stt.transcribe(
                    audio_16k,
                    language=explicit_lang,
                    beam_size=3,
                    vad_filter=True,
                )
                detected = getattr(info, "language", None) or explicit_lang or "en"
                text = " ".join(s.text.strip() for s in segs if s.text and s.text.strip()).strip()

                # Auto-upgrade Tamil utterances to Ada Tamil 74M when detected on auto mode.
                if explicit_lang is None and detected == "ta" and installed["stt_ta"]:
                    ta_stt = self._ensure_stt_ta()
                    ta_segs, _ = ta_stt.transcribe(
                        audio_16k,
                        language="ta",
                        beam_size=5,
                        without_timestamps=True,
                        vad_filter=True,
                    )
                    ta_text = " ".join(s.text.strip() for s in ta_segs if s.text and s.text.strip()).strip()
                    if ta_text:
                        return {
                            "text": ta_text,
                            "language": "ta",
                            "engine": "faster-whisper-small->ada-stt-tamil-74m",
                            "duration_ms": int((time.monotonic() - started) * 1000),
                        }

                return {
                    "text": text,
                    "language": detected,
                    "engine": "faster-whisper-small",
                    "duration_ms": int((time.monotonic() - started) * 1000),
                }

            if installed["stt_ta"]:
                stt = self._ensure_stt_ta()
                segs, _ = stt.transcribe(
                    audio_16k,
                    language="ta",
                    beam_size=5,
                    without_timestamps=True,
                    vad_filter=True,
                )
                text = " ".join(s.text.strip() for s in segs if s.text and s.text.strip()).strip()
                return {
                    "text": text,
                    "language": "ta",
                    "engine": "ada-stt-tamil-74m",
                    "duration_ms": int((time.monotonic() - started) * 1000),
                }

            raise HTTPException(
                status_code=503,
                detail=f"No local STT model installed under {self.models_dir}",
            )


class SpeechRequest(BaseModel):
    input: str
    voice: str | None = DEFAULT_KOKORO_VOICE
    model: str | None = "kokoro"
    speed: float = 1.0
    response_format: str | None = "wav"


def build_app(manager: LocalVoiceManager) -> FastAPI:
    app = FastAPI(title="Zenko Local Voice Engine", version="1.0.0")

    @app.get("/health")
    def health() -> JSONResponse:
        installed = manager.installed_flags()
        return JSONResponse(
            {
                "ok": True,
                "engine": "zenko-local-voice",
                "rss_mb": current_rss_mb(),
                "idle_unload_secs": manager.idle_secs,
                "cpu_threads": manager.cpu_threads,
                "models_dir": str(manager.models_dir),
                "installed": installed,
                "loaded": manager.loaded_names(),
                "models": {
                    "tts_en": "kokoro-82m-onnx",
                    "tts_ta": "mms-tts-tam",
                    "stt_en": "faster-whisper-small",
                    "stt_ta": "ada-stt-tamil-74m",
                },
            }
        )

    @app.post("/v1/audio/speech")
    def audio_speech(req: SpeechRequest) -> Response:
        wav_bytes, engine_label = manager.synthesize(
            text=req.input,
            voice=req.voice,
            model=req.model,
            speed=req.speed,
        )
        return Response(
            content=wav_bytes,
            media_type="audio/wav",
            headers={
                "X-Zenko-Local-Engine": engine_label,
                "Cache-Control": "no-store",
            },
        )

    @app.post("/v1/audio/transcriptions")
    async def audio_transcriptions(
        file: UploadFile = File(...),
        model: str | None = Form(default=None),
        language: str | None = Form(default=None),
    ) -> JSONResponse:
        raw = await file.read()
        if not raw:
            raise HTTPException(status_code=400, detail="empty audio upload")
        suffix = Path(file.filename or "clip.webm").suffix or ".webm"
        tmp_path: str | None = None
        try:
            with tempfile.NamedTemporaryFile(prefix="zenko_stt_", suffix=suffix, delete=False) as tf:
                tf.write(raw)
                tmp_path = tf.name
            result = manager.transcribe(tmp_path, language=language, model=model)
            return JSONResponse(result)
        finally:
            if tmp_path and os.path.exists(tmp_path):
                try:
                    os.unlink(tmp_path)
                except OSError:
                    pass

    @app.post("/v1/unload")
    def unload_models() -> JSONResponse:
        unloaded = manager.unload_all()
        return JSONResponse(
            {
                "ok": True,
                "unloaded": unloaded,
                "rss_mb": current_rss_mb(),
            }
        )

    return app


def main() -> None:
    parser = argparse.ArgumentParser(description="Zenko Local CPU Voice Engine (EN + Tamil TTS/STT)")
    parser.add_argument("--host", default=os.environ.get("ZENKO_VOICE_HOST", "127.0.0.1"))
    parser.add_argument("--port", type=int, default=int(os.environ.get("ZENKO_VOICE_PORT", "8880")))
    parser.add_argument(
        "--models-dir",
        default=os.environ.get("ZENKO_VOICE_MODELS_DIR", str(Path.home() / ".zenko" / "models" / "voice")),
    )
    parser.add_argument(
        "--threads",
        type=int,
        default=int(os.environ.get("ZENKO_VOICE_THREADS", str(min(6, max(2, (os.cpu_count() or 4) // 2))))),
    )
    parser.add_argument(
        "--idle-secs",
        type=int,
        default=int(os.environ.get("ZENKO_VOICE_IDLE_SECS", "300")),
    )
    args = parser.parse_args()

    manager = LocalVoiceManager(
        models_dir=Path(args.models_dir).expanduser().resolve(),
        cpu_threads=args.threads,
        idle_secs=args.idle_secs,
    )
    app = build_app(manager)
    uvicorn.run(app, host=args.host, port=args.port, log_level="warning")


if __name__ == "__main__":
    main()
