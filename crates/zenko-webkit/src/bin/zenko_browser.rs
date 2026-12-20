//! `zenko-browser` — Standalone installable Linux desktop browser powered by Zenko WebKit2GTK-4.1.
//! Launches directly into a 60/30/10 desktop window with shared SecretVault, bookmarks, history,
//! and an owner-only UNIX IPC socket (`zenko-browser.sock`) so Zenko Agent attaches live on demand.

use mimalloc::MiMalloc;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

fn main() {
    zenko_webkit::run_cli(true);
}
