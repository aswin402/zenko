#!/usr/bin/env bash
set -euo pipefail

# Zenko low-disk build, test, and sweep driver powered by Forge (`0xtlt/forge`) with
# automatic fallback to standard `cargo`.
# Keeps `target/` compact by disabling incremental bloat, enforcing age + maxsize bounds
# via `cargo-sweep` (relatime-safe), pruning large test binaries after runs, and cleaning
# leftover `/tmp/zenko_*` test directories.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-${ROOT_DIR}/target}"
FORGE_HOME_DIR="${FORGE_HOME:-${HOME}/.forge}"

# Ensure `~/.forge/bin` is discoverable in non-interactive shells too
if [[ -d "${FORGE_HOME_DIR}/bin" && ":${PATH}:" != *":${FORGE_HOME_DIR}/bin:"* ]]; then
  export PATH="${FORGE_HOME_DIR}/bin:${PATH}"
fi

# Tunable storage & driver guardrails (override via env if desired)
ZENKO_CARGO_DRIVER="${ZENKO_CARGO_DRIVER:-auto}" # auto (prefer forge, fallback cargo) | forge | cargo
ZENKO_BUILD_LLVM="${ZENKO_BUILD_LLVM:-1}"         # 1 = use --llvm on runnable builds for SIMD ML speed (Candle Whisper/Kokoro) while keeping Forge shared store; 0 = Forge zero-LLVM backend
ZENKO_TARGET_MAX_MB="${ZENKO_TARGET_MAX_MB:-1500}"
ZENKO_MIN_FREE_MB="${ZENKO_MIN_FREE_MB:-4096}"
ZENKO_SWEEP_DAYS="${ZENKO_SWEEP_DAYS:-2}"
ZENKO_KEEP_TEST_BINS="${ZENKO_KEEP_TEST_BINS:-0}"

export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export CARGO_TARGET_DIR="${TARGET_DIR}"
# Mask AVX-512 intrinsics (used by fearless_simd / vello_cpu in hayro) for Forge's zero-LLVM backend.
export FORGE_X86_EXPOSE="${FORGE_X86_EXPOSE:-avx,avx2,fma}"

has_cmd() {
  command -v "$1" >/dev/null 2>&1
}

resolve_cargo_bin() {
  case "${ZENKO_CARGO_DRIVER}" in
    cargo)
      echo "cargo"
      ;;
    forge)
      if has_cmd forge; then
        command -v forge
      elif [[ -x "${FORGE_HOME_DIR}/bin/forge" ]]; then
        echo "${FORGE_HOME_DIR}/bin/forge"
      else
        echo "[zenko-build] ERROR: ZENKO_CARGO_DRIVER=forge requested, but 'forge' was not found." >&2
        echo "[zenko-build] Install Forge: curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/0xtlt/forge/main/install.sh | sh" >&2
        exit 1
      fi
      ;;
    auto|*)
      if has_cmd forge; then
        command -v forge
      elif [[ -x "${FORGE_HOME_DIR}/bin/forge" ]]; then
        echo "${FORGE_HOME_DIR}/bin/forge"
      else
        echo "cargo"
      fi
      ;;
  esac
}

CARGO_BIN="$(resolve_cargo_bin)"
export ZENKO_CARGO_BIN="${CARGO_BIN}"

using_forge() {
  [[ "$(basename "${CARGO_BIN}")" == "forge" ]]
}

require_forge() {
  if ! using_forge; then
    echo "[zenko-build] ERROR: This command requires Forge (https://github.com/0xtlt/forge)." >&2
    echo "[zenko-build] Install: curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/0xtlt/forge/main/install.sh | sh" >&2
    exit 1
  fi
}

is_pretty_tty() {
  local pretty_mode="${ZENKO_PRETTY:-auto}"
  [[ "${pretty_mode}" != "0" && -t 1 && "${TERM:-dumb}" != "dumb" && -z "${CI:-}" && -z "${ANTIGRAVITY_SOURCE_METADATA:-}" ]]
}

cargo_run() {
  local subcmd="${1:-}"
  local pretty_mode="${ZENKO_PRETTY:-auto}"
  if is_pretty_tty; then
    case "${subcmd}" in
      build|b|check|c|test|t)
        if [[ "${pretty_mode}" == "external" ]] && ! using_forge && has_cmd cargo-pretty && [[ "${subcmd}" == "build" || "${subcmd}" == "test" ]]; then
          cargo pretty "$@"
          return
        fi
        if has_cmd python3 && [[ -f "${SCRIPT_DIR}/cargo_pretty.py" ]]; then
          ZENKO_CARGO_BIN="${CARGO_BIN}" python3 -B "${SCRIPT_DIR}/cargo_pretty.py" "$@"
          return
        fi
        ;;
    esac
  fi
  "${CARGO_BIN}" "$@"
}

dir_size_mb() {
  local p="$1"
  if [[ -d "$p" ]]; then
    du -sm "$p" 2>/dev/null | awk '{print $1}'
  else
    echo 0
  fi
}

free_space_mb() {
  df -Pm "${ROOT_DIR}" 2>/dev/null | awk 'NR==2 {print $4}'
}

clean_tmp_tests() {
  rm -rf /tmp/zenko_* 2>/dev/null || true
}

prune_incremental_dirs() {
  rm -rf "${TARGET_DIR}/debug/incremental" "${TARGET_DIR}/release/incremental" 2>/dev/null || true
}

prune_test_binaries() {
  if [[ "${ZENKO_KEEP_TEST_BINS}" == "1" ]]; then
    return 0
  fi
  local deps_dir="${TARGET_DIR}/debug/deps"
  if [[ -d "${deps_dir}" ]]; then
    # Remove compiled Zenko test executables (keeps warm third-party .rlib/.rmeta caches intact).
    find "${deps_dir}" -maxdepth 1 -type f -executable \( -name 'zenko-*' -o -name 'zenko_*' \) -delete 2>/dev/null || true
  fi
  # Also prune compiled Zenko test executables inside Forge / Cargo build-dir layout (`target/debug/build/zenko-*/<hash>/out/zenko_*`)
  local build_dir="${TARGET_DIR}/debug/build"
  if [[ -d "${build_dir}" ]]; then
    find "${build_dir}" -maxdepth 4 -path '*/zenko-*/*/out/zenko*' -type f -executable -delete 2>/dev/null || true
  fi
}

sweep_stale_artifacts() {
  prune_incremental_dirs
  clean_tmp_tests
  rm -f "${ROOT_DIR}/sweep.timestamp" 2>/dev/null || true

  if [[ ! -d "${TARGET_DIR}" ]]; then
    return 0
  fi

  # Avoid `cargo sweep --stamp/--file` on Linux `relatime` mounts: warm `.rlib` reads within 24h
  # do not bump atime, causing stamp mode to evict active dependencies and trigger cold rebuilds.
  if has_cmd cargo-sweep; then
    cargo sweep --time "${ZENKO_SWEEP_DAYS}" "${ROOT_DIR}" >/dev/null 2>&1 || true
    cargo sweep --maxsize "${ZENKO_TARGET_MAX_MB}MB" "${ROOT_DIR}" >/dev/null 2>&1 || true
  else
    # Pure-POSIX fallback when cargo-sweep is unavailable: evict artifacts older than ZENKO_SWEEP_DAYS.
    find "${TARGET_DIR}" -type f -mtime "+${ZENKO_SWEEP_DAYS}" -delete 2>/dev/null || true
  fi
}

preflight_disk_guard() {
  local free_mb target_mb
  free_mb="$(free_space_mb)"
  target_mb="$(dir_size_mb "${TARGET_DIR}")"

  if [[ "${target_mb}" -gt "${ZENKO_TARGET_MAX_MB}" ]]; then
    echo "[zenko-build] target/ is ${target_mb} MB (> ${ZENKO_TARGET_MAX_MB} MB cap); sweeping stale artifacts first..."
    sweep_stale_artifacts
  fi

  free_mb="$(free_space_mb)"
  if [[ "${free_mb}" -lt "${ZENKO_MIN_FREE_MB}" ]]; then
    echo "[zenko-build] Low free disk space (${free_mb} MB < ${ZENKO_MIN_FREE_MB} MB); running aggressive target sweep..."
    prune_test_binaries
    sweep_stale_artifacts
    free_mb="$(free_space_mb)"
    if [[ "${free_mb}" -lt 1024 ]]; then
      echo "[zenko-build] ERROR: Critically low free disk space (${free_mb} MB). Run 'just clean' or free space before compiling." >&2
      exit 1
    fi
  fi
}

disk_report() {
  echo "=== Zenko Storage Report ==="
  if using_forge; then
    echo "  driver: $("${CARGO_BIN}" --forge-version 2>/dev/null | head -n 1 || echo "${CARGO_BIN}")"
  else
    echo "  driver: $(cargo --version 2>/dev/null || echo 'cargo')"
  fi
  df -h "${ROOT_DIR}" /tmp | awk 'NR==1 || NR==2 || NR==3 {print}'
  echo ""
  printf "  %-24s %s\n" "target/" "$(du -sh "${TARGET_DIR}" 2>/dev/null | awk '{print $1}' || echo '0B')"
  printf "  %-24s %s\n" "target/debug/" "$(du -sh "${TARGET_DIR}/debug" 2>/dev/null | awk '{print $1}' || echo '0B')"
  printf "  %-24s %s\n" "target/release/" "$(du -sh "${TARGET_DIR}/release" 2>/dev/null | awk '{print $1}' || echo '0B')"
  printf "  %-24s %s\n" "webui/dist/" "$(du -sh "${ROOT_DIR}/webui/dist" 2>/dev/null | awk '{print $1}' || echo '0B')"
  printf "  %-24s %s\n" "webui/node_modules/" "$(du -sh "${ROOT_DIR}/webui/node_modules" 2>/dev/null | awk '{print $1}' || echo '0B')"
  printf "  %-24s %s\n" "~/.cargo/" "$(du -sh "${HOME}/.cargo" 2>/dev/null | awk '{print $1}' || echo '0B')"
  if [[ -d "${FORGE_HOME_DIR}/store" ]]; then
    printf "  %-24s %s\n" "~/.forge/store/" "$(du -sh "${FORGE_HOME_DIR}/store" 2>/dev/null | awk '{print $1}' || echo '0B')"
  fi
  local tmp_count
  tmp_count="$(find /tmp -maxdepth 1 -name 'zenko_*' 2>/dev/null | wc -l | tr -d ' ')"
  printf "  %-24s %s dir(s)\n" "/tmp/zenko_*" "${tmp_count}"
}

build_webui() {
  npm --prefix "${ROOT_DIR}/webui" run build
}

cmd="${1:-build}"
shift || true

build_external_browser_bins() {
  local profile="$1"
  shift || true
  local browser_repo="${ZENKO_BROWSER_DIR:-${ROOT_DIR}/../zenko-browser}"
  if [[ ! -f "${browser_repo}/Cargo.toml" ]]; then
    return 0
  fi
  local dest_dir="${TARGET_DIR}/${profile}"
  mkdir -p "${dest_dir}"

  local browser_label="zenko-browser + zenko-webkit"
  local -a build_args=(build)
  case "${profile}" in
    release)
      if using_forge; then
        build_args+=(--llvm --release -p zenko-webkit)
      else
        build_args+=(--release -p zenko-webkit)
      fi
      ;;
    *)
      if using_forge && [[ "${ZENKO_BROWSER_LLVM:-0}" == "1" ]]; then
        build_args+=(--llvm -p zenko-webkit)
      else
        build_args+=(-p zenko-webkit)
      fi
      ;;
  esac

  if ! is_pretty_tty; then
    echo "[zenko-build] Building standalone ${browser_label} (${profile}) from ${browser_repo}..."
  fi

  (
    cd "${browser_repo}"
    ZENKO_PRETTY_LABEL="${browser_label} (${profile})" \
    ZENKO_PRETTY_TARGET_HINT="${browser_label}" \
      cargo_run "${build_args[@]}" "$@"
  )

  if [[ "${profile}" == "release" ]]; then
    rm -rf "${browser_repo}/target/debug" 2>/dev/null || true
  fi

  for bin in zenko-browser zenko-webkit; do
    local src_bin="${browser_repo}/target/${profile}/${bin}"
    local dst_bin="${dest_dir}/${bin}"
    if [[ -f "${src_bin}" && ( ! -f "${dst_bin}" || "${src_bin}" -nt "${dst_bin}" ) ]]; then
      cp -f "${src_bin}" "${dst_bin}"
    fi
  done
}

case "${cmd}" in
  webui)
    build_webui
    ;;
  check)
    preflight_disk_guard
    cargo_run check --workspace --tests "$@"
    sweep_stale_artifacts
    ;;
  test)
    preflight_disk_guard
    cargo_run test --workspace "$@"
    prune_test_binaries
    sweep_stale_artifacts
    ;;
  test-fast)
    preflight_disk_guard
    has_pkg_flag=0
    for arg in "$@"; do
      if [[ "${arg}" == "-p" || "${arg}" == "--package" || "${arg}" == --package=* ]]; then
        has_pkg_flag=1
        break
      fi
    done
    if using_forge; then
      if [[ "${has_pkg_flag}" == "1" ]]; then
        "${CARGO_BIN}" test --fast "$@"
      else
        "${CARGO_BIN}" test --fast --workspace "$@"
      fi
    else
      if [[ "${has_pkg_flag}" == "1" ]]; then
        cargo_run test "$@"
      else
        cargo_run test --workspace "$@"
      fi
    fi
    prune_test_binaries
    sweep_stale_artifacts
    ;;
  watch)
    require_forge
    exec "${CARGO_BIN}" watch "$@"
    ;;
  timings)
    require_forge
    preflight_disk_guard
    "${CARGO_BIN}" timings "$@"
    ;;
  audit)
    require_forge
    "${CARGO_BIN}" audit "$@"
    ;;
  bloat|size)
    require_forge
    "${CARGO_BIN}" size --release "$@"
    ;;
  forge-doctor)
    require_forge
    "${CARGO_BIN}" doctor
    ;;
  forge-store)
    require_forge
    "${CARGO_BIN}" store "${@:-status}"
    ;;
  build)
    preflight_disk_guard
    build_webui
    if using_forge && [[ "${ZENKO_BUILD_LLVM}" == "1" ]]; then
      cargo_run build --llvm -p zenko-cli "$@"
    else
      cargo_run build -p zenko-cli "$@"
    fi
    build_external_browser_bins debug "$@"
    sweep_stale_artifacts
    ;;
  --release|release)
    preflight_disk_guard
    build_webui
    if using_forge; then
      cargo_run build --llvm --release -p zenko-cli "$@"
    else
      cargo_run build --release -p zenko-cli "$@"
    fi
    build_external_browser_bins release "$@"
    # Reclaim debug artifacts after producing a release build to keep storage minimal.
    rm -rf "${TARGET_DIR}/debug" 2>/dev/null || true
    sweep_stale_artifacts
    if [[ -f "${TARGET_DIR}/release/zenko" ]]; then
      echo "[zenko-build] Release binary: ${TARGET_DIR}/release/zenko ($(du -sh "${TARGET_DIR}/release/zenko" | awk '{print $1}'))"
    fi
    if [[ -f "${TARGET_DIR}/release/zenko-webkit" ]]; then
      echo "[zenko-build] Sidecar binary: ${TARGET_DIR}/release/zenko-webkit ($(du -sh "${TARGET_DIR}/release/zenko-webkit" | awk '{print $1}'))"
    fi
    if [[ -f "${TARGET_DIR}/release/zenko-browser" ]]; then
      echo "[zenko-build] Desktop browser: ${TARGET_DIR}/release/zenko-browser ($(du -sh "${TARGET_DIR}/release/zenko-browser" | awk '{print $1}'))"
    fi
    ;;
  dev)
    preflight_disk_guard
    if [[ ! -f "${ROOT_DIR}/webui/dist/index.html" ]]; then
      build_webui
    fi
    if using_forge && [[ "${ZENKO_BUILD_LLVM}" == "1" ]]; then
      cargo_run build --llvm -p zenko-cli
    else
      cargo_run build -p zenko-cli
    fi
    build_external_browser_bins debug
    exec "${TARGET_DIR}/debug/zenko" web "$@"
    ;;
  desktop-build)
    preflight_disk_guard
    build_webui
    if using_forge && [[ "${ZENKO_BUILD_LLVM}" == "1" ]]; then
      cargo_run build --llvm -p zenko-desktop "$@"
    else
      cargo_run build -p zenko-desktop "$@"
    fi
    sweep_stale_artifacts
    ;;
  desktop)
    preflight_disk_guard
    if [[ ! -f "${ROOT_DIR}/webui/dist/index.html" ]]; then
      build_webui
    fi
    if using_forge && [[ "${ZENKO_BUILD_LLVM}" == "1" ]]; then
      cargo_run build --llvm -p zenko-desktop
    else
      cargo_run build -p zenko-desktop
    fi
    exec "${TARGET_DIR}/debug/zenko-desktop" "$@"
    ;;
  desktop-release)
    preflight_disk_guard
    build_webui
    if using_forge; then
      cargo_run build --llvm --release -p zenko-desktop "$@"
    else
      cargo_run build --release -p zenko-desktop "$@"
    fi
    sweep_stale_artifacts
    if [[ -f "${TARGET_DIR}/release/zenko-desktop" ]]; then
      echo "[zenko-build] Desktop release binary: ${TARGET_DIR}/release/zenko-desktop ($(du -sh "${TARGET_DIR}/release/zenko-desktop" | awk '{print $1}'))"
    fi
    ;;
  desktop-install)
    preflight_disk_guard
    build_webui
    if using_forge; then
      cargo_run build --llvm --release -p zenko-desktop "$@"
    else
      cargo_run build --release -p zenko-desktop "$@"
    fi
    install -Dm755 "${TARGET_DIR}/release/zenko-desktop" "${HOME}/.local/bin/zenko-desktop"
    install -Dm644 "${ROOT_DIR}/crates/zenko-desktop/icons/32x32.png" "${HOME}/.local/share/icons/hicolor/32x32/apps/zenko.png"
    install -Dm644 "${ROOT_DIR}/crates/zenko-desktop/icons/128x128.png" "${HOME}/.local/share/icons/hicolor/128x128/apps/zenko.png"
    install -Dm644 "${ROOT_DIR}/crates/zenko-desktop/icons/128x128@2x.png" "${HOME}/.local/share/icons/hicolor/256x256/apps/zenko.png"
    install -Dm644 "${ROOT_DIR}/crates/zenko-desktop/icons/icon.png" "${HOME}/.local/share/icons/hicolor/512x512/apps/zenko.png"
    install -Dm644 "${ROOT_DIR}/crates/zenko-desktop/icons/zenko-app-icon.svg" "${HOME}/.local/share/icons/hicolor/scalable/apps/zenko.svg"
    if has_cmd gtk-update-icon-cache; then
      gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" 2>/dev/null || true
    fi
    mkdir -p "${HOME}/.local/share/applications"
    cat > "${HOME}/.local/share/applications/zenko.desktop" <<DESKTOP_EOF
[Desktop Entry]
Name=Zenko
Comment=Local-first Rust AI Agent Desktop Workspace
Exec=${HOME}/.local/bin/zenko-desktop
Icon=zenko
Terminal=false
Type=Application
Categories=Development;Utility;
StartupWMClass=zenko-desktop
DESKTOP_EOF
    if has_cmd update-desktop-database; then
      update-desktop-database "${HOME}/.local/share/applications" 2>/dev/null || true
    fi
    echo "[zenko-build] Installed Zenko Desktop launcher (~/.local/share/applications/zenko.desktop + ~/.local/bin/zenko-desktop)"
    ;;
  setup)
    preflight_disk_guard
    cargo_run build -p zenko-cli --bin zenko
    exec "${TARGET_DIR}/debug/zenko" setup "$@"
    ;;
  verify)
    preflight_disk_guard
    build_webui
    cargo_run check --workspace --tests
    cargo_run test --workspace
    prune_test_binaries
    sweep_stale_artifacts
    disk_report
    ;;
  sweep)
    prune_test_binaries
    sweep_stale_artifacts
    disk_report
    ;;
  clean)
    "${CARGO_BIN}" clean
    rm -f "${ROOT_DIR}/sweep.timestamp"
    clean_tmp_tests
    disk_report
    ;;
  disk)
    disk_report
    ;;
  help|-h|--help)
    cat <<'EOF'
Usage: ./scripts/build.sh <command> [extra-cargo-or-forge-args...]

Commands:
  check         Run forge/cargo check --workspace --tests + sweep stale artifacts
  test          Run forge/cargo test --workspace + prune test binaries + sweep stale artifacts
  test-fast     Run parallel process-isolated tests (`forge test --fast --workspace`)
  webui         Build embedded WebUI (webui/dist)
  build         Build WebUI + lean dev binary + sweep stale artifacts
  release       Build WebUI + stripped release binary + drop target/debug + sweep
  dev           Launch Zenko web server/UI (lean dev profile)
  desktop       Build & launch native Tauri v2 Zenko desktop app (dev)
  desktop-build Build native Tauri v2 Zenko desktop app binary (dev)
  desktop-release Build stripped release native Tauri v2 Zenko desktop app
  desktop-install Build release desktop app & install Linux .desktop launcher + Kitsune icon
  setup         Launch Zenko interactive TUI setup wizard
  verify        Full pre-ship verification (webui + check + test + sweep + disk report)
  watch         Continuous Forge file watcher (`forge watch`, default: check)
  timings       Per-crate build timings & Forge store hit breakdown (`forge timings`)
  audit         RustSec advisory & license audit (`forge audit`)
  bloat         Release binary size & crate breakdown (`forge size --release`)
  forge-doctor  Verify Forge backend, toolchain & shared store health (`forge doctor`)
  forge-store   Inspect or GC the shared Forge store (`forge store status|gc`)
  sweep         Enforce ZENKO_TARGET_MAX_MB cap and remove stale artifacts + /tmp/zenko_*
  clean         Full forge/cargo clean + remove /tmp/zenko_*
  disk          Show storage breakdown for target/, webui/, ~/.cargo, ~/.forge/store, and /tmp

Environment overrides:
  ZENKO_CARGO_DRIVER=auto    Cargo backend driver: auto (prefer forge, fallback cargo), forge, or cargo
  ZENKO_TARGET_MAX_MB=1500   Max target/ size before cargo-sweep prunes oldest files
  ZENKO_MIN_FREE_MB=4096     Minimum free disk space guard before building
  ZENKO_KEEP_TEST_BINS=0     Set to 1 to retain compiled test executables in target/debug
  ZENKO_PRETTY=auto          Pretty build renderer: auto (native), external (cargo-pretty), or 0 (raw)
EOF
    ;;
  *)
    echo "[zenko-build] Unknown command: ${cmd}. Run './scripts/build.sh help'." >&2
    exit 2
    ;;
esac
