//! Unified `BrowserBackend` trait for `zenko-browser`.
//! Implemented by pure-Rust Chromium CDP, Lightpanda zero-paint CDP, Moli Rust
//! structure-first CDP, and the native Linux WebKit2GTK-4.1 sidecar behind one interface.

use async_trait::async_trait;
use serde_json::Value;
use std::path::PathBuf;
use zenko_core::{
    BrowserDialogInfo, BrowserDisplayMode, BrowserDownloadInfo, BrowserEmulateSpec,
    BrowserFrameInfo, BrowserRouteRule, BrowserTabInfo, BrowserThemeColors, Result, ZenkoError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CdpEngineFlavor {
    #[default]
    Chromium,
    Moli,
    Obscura,
    Lightpanda,
}

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    pub mode: BrowserDisplayMode,
    pub binary_path: Option<PathBuf>,
    pub cdp_url: Option<String>,
    pub proxy_url: Option<String>,
    pub profile_dir: PathBuf,
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub block_images: bool,
    pub block_trackers: bool,
    pub mute_audio: bool,
    pub no_focus_steal: bool,
    pub search_engine: String,
    pub remember_sessions: bool,
    pub restore_last_session: bool,
    pub debug_logging: bool,
    pub allow_private_network: bool,
    pub stealth_fidelity: bool,
    pub flavor: CdpEngineFlavor,
    pub theme: BrowserThemeColors,
}

#[async_trait]
pub trait BrowserBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn mode(&self) -> BrowserDisplayMode;
    fn binary_path(&self) -> Option<&str>;
    fn cdp_endpoint(&self) -> Option<&str>;
    fn is_alive(&mut self) -> bool;

    /// Primary child process PID when managed locally (used for Linux `/proc` RSS telemetry).
    fn process_id(&self) -> Option<u32> {
        None
    }

    /// Returns `true` when attached to an external user-owned desktop browser window
    /// (so agent opens new tabs instead of clobbering active tabs and detaches without closing).
    fn is_attached_external(&self) -> bool {
        false
    }

    /// Whether this engine paints pixels (false for zero-paint engines like Lightpanda / Moli).
    fn supports_visual_capture(&self) -> bool {
        true
    }

    /// Whether default `click(ref=...)` should use trusted compositor/WebDriver pointer events
    /// (grants real browser User Activation for media playback, popups, and clipboard APIs).
    fn prefers_compositor_click(&self) -> bool {
        false
    }

    /// Resolves a CDP Accessibility Tree `backendDOMNodeId` to viewport center `(x, y)` coordinates.
    async fn resolve_backend_node_center(&mut self, _backend_node_id: i64) -> Result<(f64, f64)> {
        Err(ZenkoError::Tool(format!(
            "direct `[axN]` backend node clicking requires CDP backend (active: `{}`).",
            self.backend_name()
        )))
    }

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>>;
    async fn open_tab(&mut self, url: &str) -> Result<BrowserTabInfo>;
    async fn open_isolated_tab(&mut self, url: &str, _space: &str) -> Result<BrowserTabInfo> {
        self.open_tab(url).await
    }
    async fn switch_tab(&mut self, tab_ref: &str) -> Result<BrowserTabInfo>;
    async fn close_tab(&mut self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>>;

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)>;
    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)>;
    async fn reload(&mut self) -> Result<(String, String)>;
    async fn set_viewport(&mut self, width: u32, height: u32) -> Result<()>;

    /// Syncs a live `resource_policy` (`agent_default`, `text_only`, `full_render`) into the
    /// native engine (e.g. detaching WebKit's C++ headless asset blocker & enabling MSE on `full_render`).
    async fn set_resource_policy(&mut self, _policy: &str) -> Result<()> {
        Ok(())
    }

    async fn eval_bridge(&mut self, expr: &str, timeout_secs: u64) -> Result<Value>;
    async fn wait_settle_and_url(&mut self, timeout_secs: u64) -> Result<(String, String)>;
    async fn dispatch_key(&mut self, key: &str, modifiers: u8) -> Result<()>;
    async fn dispatch_mouse_move(&mut self, _x: f64, _y: f64) -> Result<()> {
        Ok(())
    }
    async fn dispatch_mouse_click(
        &mut self,
        _x: f64,
        _y: f64,
        _button: &str,
        _click_count: u8,
    ) -> Result<()> {
        Err(ZenkoError::Tool(format!(
            "compositor coordinate click requires CDP/WebKit/BiDi backend (active: `{}`).",
            self.backend_name()
        )))
    }
    async fn dispatch_drag_drop(
        &mut self,
        _x1: f64,
        _y1: f64,
        _x2: f64,
        _y2: f64,
        _steps: u8,
    ) -> Result<()> {
        Err(ZenkoError::Tool(format!(
            "compositor `drag_drop` requires CDP/WebKit/BiDi backend (active: `{}`).",
            self.backend_name()
        )))
    }
    async fn toggle_devtools(&mut self, _op: &str) -> Result<Value> {
        Ok(serde_json::json!({
            "ok": true,
            "backend": self.backend_name(),
            "note": "DevTools toggle is native on Zenko Browser (WebKit2GTK); on CDP attach/open chrome://inspect."
        }))
    }
    async fn update_theme(&mut self, _theme: &BrowserThemeColors) -> Result<()> {
        Ok(())
    }

    async fn set_overlay(&mut self, _overlay: &Value) -> Result<()> {
        Ok(())
    }

    fn is_human_takeover(&self) -> bool {
        false
    }

    fn set_human_takeover(&self, _paused: bool) {}

    /// Switches between Headless and GUI in-place when supported without restarting the process.
    /// Returns `Ok(true)` if switched in-place, or `Ok(false)` to trigger a relaunch handoff.
    async fn set_window_mode(
        &mut self,
        _mode: BrowserDisplayMode,
        _mute_audio: bool,
    ) -> Result<bool> {
        Ok(false)
    }

    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>>;

    async fn print_pdf(&mut self) -> Result<Vec<u8>> {
        Err(ZenkoError::Tool(format!(
            "`pdf` export is not supported on backend `{}`; switch to `cdp` Chromium.",
            self.backend_name()
        )))
    }

    async fn pending_dialog(&self) -> Option<BrowserDialogInfo> {
        None
    }

    async fn handle_dialog(&mut self, _accept: bool, _prompt_text: Option<&str>) -> Result<()> {
        Err(ZenkoError::Tool(format!(
            "`dialog` control requires CDP backend (active: `{}`).",
            self.backend_name()
        )))
    }

    async fn list_downloads(&self) -> Vec<BrowserDownloadInfo> {
        Vec::new()
    }

    async fn raw_cdp(&mut self, _method: &str, _params: Value) -> Result<Value> {
        Err(ZenkoError::Tool(format!(
            "raw `cdp` calls require CDP backend (active: `{}`).",
            self.backend_name()
        )))
    }

    async fn accessibility_tree(&mut self) -> Result<Option<Vec<Value>>> {
        Ok(None)
    }

    async fn set_cookies(&mut self, cookies: &[Value]) -> Result<usize> {
        let mut applied = 0usize;
        for c in cookies {
            let Some(name) = c.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let value = c.get("value").and_then(Value::as_str).unwrap_or("");
            let path = c.get("path").and_then(Value::as_str).unwrap_or("/");
            let js = format!(
                "document.cookie = {} + '=' + {} + '; path=' + {}; true",
                serde_json::to_string(name)?,
                serde_json::to_string(value)?,
                serde_json::to_string(path)?
            );
            if self.eval_bridge(&js, 5).await.is_ok() {
                applied += 1;
            }
        }
        Ok(applied)
    }

    async fn add_route(&mut self, _rule: BrowserRouteRule) -> Result<()> {
        Err(ZenkoError::Tool(format!(
            "network `route` interception requires CDP backend (active: `{}`).",
            self.backend_name()
        )))
    }

    async fn list_routes(&self) -> Vec<BrowserRouteRule> {
        Vec::new()
    }

    async fn clear_routes(&mut self) -> Result<usize> {
        Ok(0)
    }

    async fn list_cookies(&mut self) -> Result<Vec<Value>> {
        let js = r#"(() => {
            const raw = document.cookie || '';
            if (!raw.trim()) return [];
            return raw.split(';').map((pair) => {
                const idx = pair.indexOf('=');
                const name = (idx >= 0 ? pair.slice(0, idx) : pair).trim();
                const value = idx >= 0 ? pair.slice(idx + 1).trim() : '';
                return { name, value, domain: location.hostname, path: '/', httpOnly: false, secure: location.protocol === 'https:' };
            }).filter((c) => c.name.length > 0);
        })()"#;
        let val = self.eval_bridge(js, 8).await?;
        Ok(val.as_array().cloned().unwrap_or_default())
    }

    async fn list_cookies_for_url(&mut self, _url: &str) -> Result<Vec<Value>> {
        self.list_cookies().await
    }

    async fn clear_cookies(&mut self) -> Result<()> {
        let js = r#"(() => {
            for (const part of (document.cookie || '').split(';')) {
                const eq = part.indexOf('=');
                const name = (eq >= 0 ? part.slice(0, eq) : part).trim();
                if (name) {
                    document.cookie = name + '=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/';
                }
            }
            return true;
        })()"#;
        let _ = self.eval_bridge(js, 8).await?;
        Ok(())
    }

    async fn upload_files(&mut self, _selector: &str, _paths: &[String]) -> Result<()> {
        Err(ZenkoError::Tool(format!(
            "`upload_file` requires CDP backend (active: `{}`); switch to `cdp`.",
            self.backend_name()
        )))
    }

    /// Unloads a non-active background tab to `about:blank` without changing the active tab.
    async fn suspend_tab_target(&mut self, _target_id: &str) -> Result<bool> {
        Ok(false)
    }

    async fn emulate(&mut self, spec: &BrowserEmulateSpec) -> Result<Value> {
        if let (Some(w), Some(h)) = (spec.viewport_width, spec.viewport_height) {
            self.set_viewport(w, h).await?;
            return Ok(serde_json::json!({
                "ok": true,
                "backend": self.backend_name(),
                "viewport": [w, h],
                "note": "only viewport resizing applied on non-CDP backend"
            }));
        }
        Err(ZenkoError::Tool(format!(
            "full `emulate` overrides require CDP backend (active: `{}`).",
            self.backend_name()
        )))
    }

    async fn list_frames(&mut self) -> Result<Vec<BrowserFrameInfo>> {
        let info = self
            .eval_bridge("window.__zbrowser.info()", 5)
            .await
            .unwrap_or(Value::Null);
        let url = info.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        Ok(vec![BrowserFrameInfo {
            index: 0,
            frame_id: "main".into(),
            parent_id: None,
            name: String::new(),
            url,
            is_main: true,
            active: true,
        }])
    }

    async fn select_frame(&mut self, target: Option<&str>) -> Result<BrowserFrameInfo> {
        match target.map(str::trim).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("main")) {
            None => self
                .list_frames()
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| ZenkoError::Tool("no main frame available".into())),
            Some(_) => Err(ZenkoError::Tool(format!(
                "nested `frame` switching requires CDP backend (active: `{}`).",
                self.backend_name()
            ))),
        }
    }

    /// Triggers an engine-native memory trim (flushing decoded caches / idle media buffers).
    async fn trim_memory(&mut self) -> Result<Value> {
        Ok(serde_json::json!({ "trimmed": false, "backend": self.backend_name() }))
    }

    async fn shutdown(&mut self) -> Result<()>;
}
