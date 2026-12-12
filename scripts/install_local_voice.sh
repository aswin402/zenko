#!/usr/bin/env bash
set -euo pipefail

# Zenko Local CPU Voice Engine Installer (English + Tamil, zero PyTorch)
# Installs isolated uv virtualenv + Kokoro-82M INT8 (EN TTS) + Meta MMS-TTS Tamil ONNX
# + Faster-Whisper Small INT8 (EN/Auto STT) + Ada STT Tamil 74M INT8 (TA STT).

ZENKO_DIR="${ZENKO_DATA_DIR:-$HOME/.zenko}"
ENGINE_DIR="$ZENKO_DIR/voice-engine"
MODELS_DIR="$ZENKO_DIR/models/voice"
LOGS_DIR="$ZENKO_DIR/logs"
VENV_DIR="$ENGINE_DIR/.venv"
SCRIPT_SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/zenko_voice_server.py"

mkdir -p "$ENGINE_DIR" "$MODELS_DIR" "$LOGS_DIR"
cp "$SCRIPT_SRC" "$ENGINE_DIR/zenko_voice_server.py"
chmod +x "$ENGINE_DIR/zenko_voice_server.py"

echo "[zenko-voice] Setting up isolated Python 3.12 virtualenv in $VENV_DIR..."
uv venv "$VENV_DIR" --python 3.12 --clear

echo "[zenko-voice] Installing lightweight CPU ONNX + CTranslate2 packages (zero PyTorch)..."
uv pip install --python "$VENV_DIR/bin/python" \
  kokoro-onnx \
  sherpa-onnx \
  faster-whisper \
  fastapi \
  "uvicorn[standard]" \
  python-multipart \
  huggingface_hub \
  numpy

echo "[zenko-voice] Downloading English & Tamil local CPU models into $MODELS_DIR..."
"$VENV_DIR/bin/python" - "$MODELS_DIR" <<'PYEOF'
import shutil
import sys
import urllib.request
from pathlib import Path
from huggingface_hub import hf_hub_download, snapshot_download

models_dir = Path(sys.argv[1])

def download_first_ok(urls: list[str], dest: Path, min_bytes: int = 1_000_000) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.is_file() and dest.stat().st_size >= min_bytes:
        print(f"  [skip] {dest.name} already present ({dest.stat().st_size / (1024*1024):.1f} MB)")
        return
    last_err = None
    for url in urls:
        tmp = dest.with_suffix(dest.suffix + ".part")
        try:
            print(f"  [fetch] {url} -> {dest}")
            req = urllib.request.Request(url, headers={"User-Agent": "zenko-voice-installer/1.0"})
            with urllib.request.urlopen(req, timeout=300) as resp, open(tmp, "wb") as out:
                while True:
                    chunk = resp.read(1024 * 256)
                    if not chunk:
                        break
                    out.write(chunk)
            if tmp.stat().st_size < min_bytes:
                raise RuntimeError(f"downloaded file too small ({tmp.stat().st_size} bytes)")
            tmp.replace(dest)
            print(f"  [ok] {dest.name} ({dest.stat().st_size / (1024*1024):.1f} MB)")
            return
        except Exception as exc:
            last_err = exc
            if tmp.exists():
                tmp.unlink(missing_ok=True)
            print(f"  [warn] mirror failed ({exc}), trying next...")
    raise SystemExit(f"Failed to download {dest.name}: {last_err}")

# 1. Kokoro-82M INT8 (English TTS)
kokoro_dir = models_dir / "kokoro-82m-onnx"
download_first_ok(
    [
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.int8.onnx",
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/kokoro-v1.0.int8.onnx",
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.fp16.onnx",
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/kokoro-v1.0.onnx",
    ],
    kokoro_dir / "kokoro-v1.0.int8.onnx",
    min_bytes=50_000_000,
)
download_first_ok(
    [
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0/voices-v1.0.bin",
        "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/voices-v1.0.bin",
    ],
    kokoro_dir / "voices-v1.0.bin",
    min_bytes=5_000_000,
)

# 2. Meta MMS-TTS Tamil ONNX (Tamil TTS via sherpa-onnx)
tam_dir = models_dir / "mms-tts-tam"
tam_dir.mkdir(parents=True, exist_ok=True)
if not ((tam_dir / "model.onnx").is_file() and (tam_dir / "tokens.txt").is_file()):
    print("  [fetch] Tamil MMS-TTS ONNX (sherpa-onnx format)...")
    tam_sources = [
        ("Symmetris-labs/tts-mms", "tam/model.onnx", "tam/tokens.txt"),
        ("willwade/mms-tts-multilingual-models-onnx", "tam/model.onnx", "tam/tokens.txt"),
        ("willwade/mms-tts-multilingual-models-onnx", "models/tam/model.onnx", "models/tam/tokens.txt"),
    ]
    fetched = False
    dl_tmp = tam_dir / "_dl"
    for repo_id, m_file, t_file in tam_sources:
        try:
            mp = hf_hub_download(repo_id=repo_id, filename=m_file, local_dir=str(dl_tmp))
            tp = hf_hub_download(repo_id=repo_id, filename=t_file, local_dir=str(dl_tmp))
            Path(mp).replace(tam_dir / "model.onnx")
            Path(tp).replace(tam_dir / "tokens.txt")
            fetched = True
            print(f"  [ok] Tamil MMS-TTS ONNX from {repo_id}")
            break
        except Exception as exc:
            print(f"  [warn] {repo_id} ({m_file}) unavailable ({exc}), trying next mirror...")
    shutil.rmtree(dl_tmp, ignore_errors=True)
    if not fetched:
        raise SystemExit("Failed to download pre-converted Tamil MMS-TTS ONNX bundle")
else:
    print("  [skip] mms-tts-tam already installed")

# 3. Faster-Whisper Small INT8 (English + Auto + Tanglish STT)
fw_dir = models_dir / "faster-whisper-small"
if not (fw_dir / "model.bin").is_file():
    print("  [fetch] Systran/faster-whisper-small (CTranslate2 INT8)...")
    snapshot_download(
        repo_id="Systran/faster-whisper-small",
        local_dir=str(fw_dir),
        ignore_patterns=["*.md", ".gitattributes"],
    )
    print("  [ok] faster-whisper-small installed")
else:
    print("  [skip] faster-whisper-small already installed")

# 4. Ada STT Tamil 74M INT8 (Dedicated Tamil STT)
ada_dir = models_dir / "ada-stt-tamil-74m"
if not (ada_dir / "model.bin").is_file():
    print("  [fetch] abishek-aiml/ada-stt-tamil-74m (CTranslate2 INT8)...")
    snapshot_download(
        repo_id="abishek-aiml/ada-stt-tamil-74m",
        local_dir=str(ada_dir),
        ignore_patterns=["*.md", ".gitattributes"],
    )
    print("  [ok] ada-stt-tamil-74m installed")
else:
    print("  [skip] ada-stt-tamil-74m already installed")
PYEOF

echo "[zenko-voice] Writing systemd user unit (~/.config/systemd/user/zenko-voice.service)..."
SYSTEMD_DIR="$HOME/.config/systemd/user"
mkdir -p "$SYSTEMD_DIR"
cat > "$SYSTEMD_DIR/zenko-voice.service" <<UNITEOF
[Unit]
Description=Zenko Local CPU Voice Engine (English + Tamil TTS/STT)
After=network.target

[Service]
Type=simple
ExecStart=$VENV_DIR/bin/python $ENGINE_DIR/zenko_voice_server.py --host 127.0.0.1 --port 8880 --models-dir $MODELS_DIR --idle-secs 300
Restart=on-failure
RestartSec=3
StandardOutput=append:$LOGS_DIR/voice-engine.log
StandardError=append:$LOGS_DIR/voice-engine.log

[Install]
WantedBy=default.target
UNITEOF

if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
  systemctl --user daemon-reload
  systemctl --user enable --now zenko-voice.service
  echo "[zenko-voice] systemd user service enabled and started."
fi

echo "[zenko-voice] Installation complete!"
