//! Pure-Rust outbound MCP (Model Context Protocol) stdio JSON-RPC 2.0 server (`zenko zcraft mcp`).
//!
//! Exposes Zenko ZCraft's workspace/hub-jailed `zcraft` tool directly over newline-delimited
//! JSON-RPC 2.0 stdin/stdout to Claude Desktop, Cursor, VS Code, Windsurf, or any MCP host.
//! Zero extra crates, zero `.unwrap()`, zero panics.

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use zenko_core::{Tool, ToolContext, ZenkoConfig};
use zenko_tools::zcraft_tool::ZCraftTool;

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const MCP_SERVER_NAME: &str = "zenko-zcraft";

pub async fn run_zcraft_mcp_server(
    config_path: &std::path::Path,
    workspace: Option<PathBuf>,
    hub_dir: Option<PathBuf>,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(config_path)?;
    let ws = match workspace {
        Some(p) => p,
        None => std::env::current_dir().context("failed to resolve current working directory")?,
    };
    let data_dir = cfg.resolved_data_dir();
    let hub = hub_dir.unwrap_or_else(|| cfg.resolved_hub_dir());
    let _ = tokio::fs::create_dir_all(&hub).await;

    let ctx = ToolContext {
        session_id: "zcraft-mcp".to_string(),
        workspace_dir: ws,
        hub_dir: hub,
        data_dir,
        shell_timeout_secs: 60,
        auto_background_after_secs: 60,
        max_output_bytes: 256 * 1024,
        headless_no_wait: true,
        demote_bg: Arc::new(Notify::new()),
        file_state: None,
    };

    let tool = ZCraftTool::new();
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_zcraft_mcp_message(&tool, &ctx, trimmed).await {
            let mut serialized = serde_json::to_string(&resp)?;
            serialized.push('\n');
            stdout.write_all(serialized.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

/// Processes a single MCP JSON-RPC 2.0 request line, returning `Some(response)` for requests with
/// an `id` and `None` for notifications (`notifications/initialized`, etc.).
pub async fn handle_zcraft_mcp_message(
    tool: &ZCraftTool,
    ctx: &ToolContext,
    raw_line: &str,
) -> Option<Value> {
    let req: Value = match serde_json::from_str(raw_line) {
        Ok(v) => v,
        Err(e) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {
                    "code": -32700,
                    "message": format!("Parse error: {e}")
                }
            }));
        }
    };

    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications carry no `id` and expect no JSON-RPC reply
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let req_id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": MCP_SERVER_NAME,
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        })),
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {}
        })),
        "tools/list" => {
            let spec = tool.spec();
            Some(json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "tools": [
                        {
                            "name": spec.name,
                            "description": spec.description,
                            "inputSchema": spec.parameters
                        }
                    ]
                }
            }))
        }
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let spec = tool.spec();
            if tool_name != spec.name {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {
                        "code": -32602,
                        "message": format!("Unknown tool `{tool_name}` (available: `{}`)", spec.name)
                    }
                }));
            }
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match tool.execute(ctx, args, CancellationToken::new()).await {
                Ok(out) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [
                            {
                                "type": "text",
                                "text": out.content
                            }
                        ],
                        "isError": out.is_error
                    }
                })),
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [
                            {
                                "type": "text",
                                "text": err.to_string()
                            }
                        ],
                        "isError": true
                    }
                })),
            }
        }
        other => Some(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: `{other}`")
            }
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn zcraft_mcp_stdio_roundtrip_initialize_list_and_call() {
        let base = std::env::temp_dir().join(format!(
            "zenko_zcraft_mcp_test_{}",
            zenko_core::new_id()
        ));
        let ws = base.join("ws");
        let hub = base.join("hub");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&hub).unwrap();

        let ctx = ToolContext {
            session_id: "mcp-test".into(),
            workspace_dir: ws.clone(),
            hub_dir: hub,
            data_dir: base.clone(),
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 128 * 1024,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        };
        let tool = ZCraftTool::new();

        // 1. initialize
        let init_resp = handle_zcraft_mcp_message(
            &tool,
            &ctx,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        )
        .await
        .expect("init response");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "zenko-zcraft");

        // 2. notification yields None
        assert!(
            handle_zcraft_mcp_message(
                &tool,
                &ctx,
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .await
            .is_none()
        );

        // 3. tools/list exposes `zcraft`
        let list_resp = handle_zcraft_mcp_message(
            &tool,
            &ctx,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        )
        .await
        .expect("tools/list response");
        assert_eq!(list_resp["result"]["tools"][0]["name"], "zcraft");

        // 4. tools/call executes `create_pdf` safely inside the workspace jail
        let call_resp = handle_zcraft_mcp_message(
            &tool,
            &ctx,
            r##"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"zcraft","arguments":{"action":"create_pdf","output":"mcp_out.pdf","title":"MCP PDF","markdown":"# Hello MCP\n\n$$E = mc^2$$"}}}"##,
        )
        .await
        .expect("tools/call response");
        assert_eq!(call_resp["result"]["isError"], false);
        assert!(ws.join("mcp_out.pdf").exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
