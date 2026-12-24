# Zenko Low-Disk Build & Maintenance Recipes (powered by Forge `0xtlt/forge` + `cargo` fallback)
# Wraps `./scripts/build.sh` to enforce bounded `target/` size (`cargo-sweep` +
# zero incremental bloat + post-test binary pruning + `/tmp/zenko_*` hygiene).

set shell := ["bash", "-euo", "pipefail", "-c"]

# List available recipes
default:
    @just --list

# Fast workspace typecheck & test compilation + stale artifact sweep
check *args:
    ./scripts/build.sh check {{args}}

# Run full workspace test suite, prune compiled test executables, and sweep stale artifacts
test *args:
    ./scripts/build.sh test {{args}}

# Run parallel process-isolated tests via `forge test --fast --workspace`
test-fast *args:
    ./scripts/build.sh test-fast {{args}}

# Continuous Forge watcher (re-runs `forge check` on file edits)
watch *args:
    ./scripts/build.sh watch {{args}}

# Per-crate build timings and Forge shared store hit stats
timings *args:
    ./scripts/build.sh timings {{args}}

# RustSec advisory and license audit (`forge audit`)
audit *args:
    ./scripts/build.sh audit {{args}}

# Release binary size & section breakdown (`forge size --release`)
bloat *args:
    ./scripts/build.sh bloat {{args}}

# Verify Forge backend, toolchain & shared store health (`forge doctor`)
forge-doctor:
    ./scripts/build.sh forge-doctor

# Inspect or garbage-collect the shared Forge store (`just forge-store status|gc`)
forge-store *args:
    ./scripts/build.sh forge-store {{args}}

# Build embedded React/Tailwind WebUI into webui/dist
webui:
    ./scripts/build.sh webui

# Build WebUI + lean dev binary + stale artifact sweep
build *args:
    ./scripts/build.sh build {{args}}

# Build WebUI + stripped low-RAM release binary and reclaim target/debug
release *args:
    ./scripts/build.sh release {{args}}

# Launch Zenko web daemon/UI
dev *args:
    ./scripts/build.sh dev {{args}}

# Build & launch native Tauri v2 Zenko desktop app (dev)
desktop *args:
    ./scripts/build.sh desktop {{args}}

# Build native Tauri v2 Zenko desktop binary (dev)
desktop-build *args:
    ./scripts/build.sh desktop-build {{args}}

# Build stripped release native Tauri v2 Zenko desktop binary
desktop-release *args:
    ./scripts/build.sh desktop-release {{args}}

# Build release Zenko desktop app and install OS launcher + Kitsune app icon
desktop-install *args:
    ./scripts/build.sh desktop-install {{args}}

# Launch interactive Zenko TUI setup wizard
setup *args:
    ./scripts/build.sh setup {{args}}

# Full pre-ship verification (WebUI + workspace check + tests + sweep + disk report)
verify:
    ./scripts/build.sh verify

# Sweep stale old-version artifacts, incremental dirs, and /tmp/zenko_*
sweep:
    ./scripts/build.sh sweep

# Full clean of target/ and temporary test directories
clean:
    ./scripts/build.sh clean

# Show disk usage breakdown for target/, webui/, ~/.cargo, ~/.forge/store, and free space
disk:
    ./scripts/build.sh disk
