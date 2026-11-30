//! Unified `BrowserBackend` trait for `zenko-browser`.
//! Pure-Rust CDP WebSocket implements this today; native WebKit2GTK sidecar drops in
//! behind the exact same trait in Phase 3 without changing a single tool or runtime call.

use async_trait::async_trait;
use serde_json::Value;
use std::path::PathBuf;
use zenko_core::{BrowserDisplayMode, BrowserTabInfo, Result};

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub mode: BrowserDisplayMode,
    pub binary_path: Option<PathBuf>,
    pub cdp_url: Option<String>,
    pub profile_dir: PathBuf,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub block_images: bool,
}

#[async_trait]
pub trait BrowserBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn mode(&self) -> BrowserDisplayMode;
    fn binary_path(&self) -> Option<&str>;
    fn cdp_endpoint(&self) -> Option<&str>;
    fn is_alive(&mut self) -> bool;

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>>;
    async fn open_tab(&mut self, url: &str) -> Result<BrowserTabInfo>;
    async fn switch_tab(&mut self, tab_ref: &str) -> Result<BrowserTabInfo>;
    async fn close_tab(&mut self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>>;

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)>;
    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)>;
    async fn reload(&mut self) -> Result<(String, String)>;
    async fn set_viewport(&mut self, width: u32, height: u32) -> Result<()>;

    async fn eval_bridge(&mut self, expr: &str, timeout_secs: u64) -> Result<Value>;
    async fn wait_settle_and_url(&mut self, timeout_secs: u64) -> Result<(String, String)>;
    async fn dispatch_key(&mut self, key: &str, modifiers: u8) -> Result<()>;
    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>>;

    async fn shutdown(&mut self) -> Result<()>;
}
