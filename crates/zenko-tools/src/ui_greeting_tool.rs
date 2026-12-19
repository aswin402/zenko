use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    Result, RiskLevel, TOOL_CHAT_GREETING, Tool, ToolConcurrency, ToolContext, ToolExposure,
    ToolOutput, ToolSet, ToolSpec, UiCustomization, UiProfile, ZenkoError,
};
use zenko_memory::{SnapshotManager, SqliteStore, clean_greeting_line, derive_persona_greeting};

const ALLOWED_GREETING_MODES: &[&str] = &[
    "default",
    "time_of_day",
    "persona_adaptive",
    "personal_welcome",
    "minimal_focus",
    "custom",
];

const ALLOWED_SUBTITLE_VARIANTS: &[&str] = &[
    "classic",
    "persona_dynamic",
    "minimal_mono",
    "status_pill",
    "editorial_italic",
    "rotating_hints",
    "hidden",
];

const MAX_GREETING_TITLE_CHARS: usize = 96;
const MAX_GREETING_SUBTITLE_CHARS: usize = 180;
const MAX_DISPLAY_NAME_CHARS: usize = 48;

/// Lets Zenko's AI agent read and personalize the empty-chat greeting headline & subtitle
/// using the user's profile (`USER.md`), agent persona (`SOUL.md`), and ongoing work.
pub struct ChatGreetingTool {
    store: SqliteStore,
    snapshots: Arc<SnapshotManager>,
}

impl ChatGreetingTool {
    pub fn new(store: SqliteStore, snapshots: Arc<SnapshotManager>) -> Self {
        Self { store, snapshots }
    }

    fn scoped_snapshots(&self, ctx: &ToolContext) -> SnapshotManager {
        let _ = &self.snapshots;
        SnapshotManager::new(&ctx.data_dir, &ctx.workspace_dir).with_hub_dir(&ctx.hub_dir)
    }
}

#[async_trait]
impl Tool for ChatGreetingTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_CHAT_GREETING.into(),
            description: "Inspect or personalize the WebUI new-chat greeting headline, subtitle tagline, and persona mode so Zenko greets the user naturally based on their profile (USER.md), agent persona (SOUL.md), and active work.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["get", "set", "reset"],
                        "description": "`get` reads current greeting + USER.md/SOUL.md context; `set` updates the greeting headline/subtitle/mode; `reset` clears custom agent overrides."
                    },
                    "title": {
                        "type": "string",
                        "description": "Custom greeting headline (supports `{time_greeting}` and `{name}` placeholders, max 96 chars)."
                    },
                    "subtitle": {
                        "type": "string",
                        "description": "Custom subtitle shown under the greeting (max 180 chars)."
                    },
                    "mode": {
                        "type": "string",
                        "enum": ALLOWED_GREETING_MODES,
                        "description": "Optional greeting style mode (defaults to `custom` when setting `title`, or keeps existing mode)."
                    },
                    "subtitle_variant": {
                        "type": "string",
                        "enum": ALLOWED_SUBTITLE_VARIANTS,
                        "description": "Optional subtitle presentation style."
                    },
                    "display_name": {
                        "type": "string",
                        "description": "Optional user display name to persist for personalized greetings."
                    }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn is_available(&self, ctx: &zenko_core::ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("action").and_then(Value::as_str) {
            Some(a) if a.eq_ignore_ascii_case("get") => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("get");
        let snaps = self.scoped_snapshots(ctx);

        match action {
            "get" => {
                let snapshot = derive_persona_greeting(&self.store, &snaps);
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&snapshot).unwrap_or_else(|_| "{}".into()),
                ))
            }
            "set" => {
                let mut profile = self
                    .store
                    .get_active_ui_profile()
                    .unwrap_or_else(|_| UiProfile {
                        id: "default".into(),
                        name: "Zenko Signature".into(),
                        is_active: true,
                        config: UiCustomization::default(),
                        updated_at: Utc::now(),
                    });

                if !profile.config.components.chat_page.empty_greeting_allow_agent {
                    return Ok(ToolOutput::err(
                        "User disabled AI greeting personalization (`empty_greeting_allow_agent = false` in Appearance Studio → Empty State Greeting).",
                    ));
                }

                let chat = &mut profile.config.components.chat_page;
                let mut changed: Vec<&str> = Vec::new();

                if let Some(raw_title) = args.get("title").and_then(|v| v.as_str()) {
                    let clean = clean_greeting_line(raw_title, MAX_GREETING_TITLE_CHARS);
                    if !clean.is_empty() {
                        chat.empty_greeting_title = Some(clean);
                        if args.get("mode").is_none() {
                            chat.empty_greeting_mode = "custom".into();
                        }
                        changed.push("title");
                    }
                }
                if let Some(raw_sub) = args.get("subtitle").and_then(|v| v.as_str()) {
                    let clean = clean_greeting_line(raw_sub, MAX_GREETING_SUBTITLE_CHARS);
                    if !clean.is_empty() {
                        chat.empty_greeting_subtitle = Some(clean);
                        changed.push("subtitle");
                    }
                }
                if let Some(raw_name) = args.get("display_name").and_then(|v| v.as_str()) {
                    let clean = clean_greeting_line(raw_name, MAX_DISPLAY_NAME_CHARS);
                    if !clean.is_empty() {
                        chat.empty_greeting_name = Some(clean);
                        chat.empty_greeting_show_name = true;
                        changed.push("display_name");
                    }
                }
                if let Some(raw_mode) = args.get("mode").and_then(|v| v.as_str()) {
                    if !ALLOWED_GREETING_MODES.contains(&raw_mode) {
                        return Err(ZenkoError::Tool(format!(
                            "Invalid greeting mode `{raw_mode}`"
                        )));
                    }
                    chat.empty_greeting_mode = raw_mode.to_string();
                    changed.push("mode");
                }
                if let Some(raw_sv) = args.get("subtitle_variant").and_then(|v| v.as_str()) {
                    if !ALLOWED_SUBTITLE_VARIANTS.contains(&raw_sv) {
                        return Err(ZenkoError::Tool(format!(
                            "Invalid subtitle_variant `{raw_sv}`"
                        )));
                    }
                    chat.empty_subtitle_variant = raw_sv.to_string();
                    changed.push("subtitle_variant");
                }

                if changed.is_empty() {
                    return Err(ZenkoError::Tool(
                        "Provide at least one field (`title`, `subtitle`, `mode`, `subtitle_variant`, or `display_name`).".into(),
                    ));
                }

                profile.updated_at = Utc::now();
                self.store.save_ui_profile(&profile)?;
                let updated = derive_persona_greeting(&self.store, &snaps);
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "updated": changed,
                        "greeting": updated,
                    }))
                    .unwrap_or_else(|_| "{\"updated\":true}".into()),
                ))
            }
            "reset" => {
                let mut profile = self
                    .store
                    .get_active_ui_profile()
                    .unwrap_or_else(|_| UiProfile {
                        id: "default".into(),
                        name: "Zenko Signature".into(),
                        is_active: true,
                        config: UiCustomization::default(),
                        updated_at: Utc::now(),
                    });
                if !profile.config.components.chat_page.empty_greeting_allow_agent {
                    return Ok(ToolOutput::err(
                        "User disabled AI greeting personalization (`empty_greeting_allow_agent = false`).",
                    ));
                }
                let chat = &mut profile.config.components.chat_page;
                chat.empty_greeting_title = None;
                chat.empty_greeting_subtitle = None;
                chat.empty_greeting_mode = "persona_adaptive".into();
                chat.empty_subtitle_variant = "persona_dynamic".into();
                profile.updated_at = Utc::now();
                self.store.save_ui_profile(&profile)?;
                let updated = derive_persona_greeting(&self.store, &snaps);
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "reset": true,
                        "greeting": updated,
                    }))
                    .unwrap_or_else(|_| "{\"reset\":true}".into()),
                ))
            }
            other => Err(ZenkoError::Tool(format!(
                "Unknown chat_greeting action `{other}` (expected `get`, `set`, or `reset`)."
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Notify;

    #[tokio::test]
    async fn chat_greeting_tool_reads_persona_sets_and_respects_permission_flag() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_greeting_test_{}",
            zenko_core::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp test dir");
        let store = SqliteStore::open(&dir.join("zenko.db")).expect("sqlite");
        let snaps = Arc::new(SnapshotManager::new(&dir, &dir));
        snaps
            .write_doc(
                zenko_core::MEM_DOC_USER,
                "# User Profile\n- Name: Aswin\n- Focus: Native Rust & AI Agents\n",
            )
            .expect("write USER.md");

        let tool = ChatGreetingTool::new(store.clone(), snaps.clone());
        let ctx = ToolContext {
            session_id: "s1".into(),
            workspace_dir: dir.clone(),
            data_dir: dir.clone(),
            hub_dir: dir.join("hub"),
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        };

        let read = tool
            .execute(&ctx, json!({"action": "get"}), CancellationToken::new())
            .await
            .expect("get ok");
        assert!(!read.is_error);
        assert!(read.content.contains("Aswin"));

        let set = tool
            .execute(
                &ctx,
                json!({
                    "action": "set",
                    "title": "{time_greeting}, Aswin — let's ship!",
                    "subtitle": "Zenko runtime & UI ready for the next release.",
                    "subtitle_variant": "persona_dynamic"
                }),
                CancellationToken::new(),
            )
            .await
            .expect("set ok");
        assert!(!set.is_error);
        let active = store.get_active_ui_profile().expect("active profile");
        assert_eq!(
            active.config.components.chat_page.empty_greeting_title.as_deref(),
            Some("{time_greeting}, Aswin — let's ship!")
        );
        assert_eq!(
            active.config.components.chat_page.empty_subtitle_variant,
            "persona_dynamic"
        );

        let mut locked = active;
        locked.config.components.chat_page.empty_greeting_allow_agent = false;
        store.save_ui_profile(&locked).expect("save locked");
        let blocked = tool
            .execute(
                &ctx,
                json!({"action": "set", "subtitle": "Should fail"}),
                CancellationToken::new(),
            )
            .await
            .expect("blocked ok");
        assert!(blocked.is_error);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
