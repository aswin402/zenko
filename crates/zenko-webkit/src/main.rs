//! `zenko-webkit` — Ultra-light native Linux WebKit2GTK-4.1 sidecar for Zenko ZBrowser.
//! Launched lazily on demand by `zenko-browser::WebKitBackend` and hibernated to 0 MB when idle.

use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    zenko_webkit::run_cli(false);
}
