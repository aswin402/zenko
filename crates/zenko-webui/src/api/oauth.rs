//! Official OpenAI "Sign in with ChatGPT" loopback OAuth 2.0 + PKCE handlers for Zenko WebUI.
//!
//! Spins up a short-lived ephemeral `127.0.0.1:<port>/auth/callback` listener per login attempt,
//! exchanges the code for rotating OAuth tokens, and stores the session encrypted in `SecretVault`.

use super::*;
use axum::Router;
use axum::response::Html;
use axum::routing::get;
use std::future::IntoFuture;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    OPENAI_OAUTH_CALLBACK_PATH, OPENAI_OAUTH_FLOW_TIMEOUT_SECS, VAULT_KEY_OPENAI_CODEX_OAUTH,
};
use zenko_providers::{
    OpenAiOAuthPublicStatus, build_pkce_flow, exchange_authorization_code, load_session_from_vault,
    save_session_to_vault, status_from_vault,
};

#[derive(Default)]
struct OAuthFlowInner {
    pending: bool,
    last_error: Option<String>,
    active_cancel: Option<CancellationToken>,
}

/// Manages at most one active ephemeral loopback OAuth flow for OpenAI Codex.
#[derive(Clone, Default)]
pub struct OpenAiOAuthFlowManager {
    inner: Arc<Mutex<OAuthFlowInner>>,
}

impl OpenAiOAuthFlowManager {
    pub fn status(&self, vault: &SecretVault) -> OpenAiOAuthPublicStatus {
        let (pending, last_error) = self
            .inner
            .lock()
            .map(|g| (g.pending, g.last_error.clone()))
            .unwrap_or((false, None));
        status_from_vault(vault, pending, last_error)
    }

    pub fn cancel_pending(&self) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(tok) = g.active_cancel.take() {
                tok.cancel();
            }
            g.pending = false;
        }
    }

    fn begin_flow(&self) -> CancellationToken {
        let flow_cancel = CancellationToken::new();
        if let Ok(mut g) = self.inner.lock() {
            if let Some(prev) = g.active_cancel.take() {
                prev.cancel();
            }
            g.pending = true;
            g.last_error = None;
            g.active_cancel = Some(flow_cancel.clone());
        }
        flow_cancel
    }

    fn finish_flow(&self, err: Option<String>) {
        if let Ok(mut g) = self.inner.lock() {
            g.pending = false;
            g.last_error = err;
            g.active_cancel = None;
        }
    }
}

#[derive(Deserialize)]
struct OAuthCallbackQuery {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    client_id: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

fn render_callback_html(ok: bool, headline: &str, detail: &str) -> Html<String> {
    let accent = if ok { "#ea5829" } else { "#ef4444" };
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    Html(format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"/><title>Zenko · OpenAI Codex</title>\
        <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0a0a0b;color:#f5f5f6;\
        font-family:system-ui,-apple-system,sans-serif}}main{{max-width:420px;padding:28px 32px;border-radius:14px;\
        border:1px solid #232329;background:#141417}}h1{{margin:0 0 8px;font-size:18px;color:{accent}}}\
        p{{margin:0;font-size:13.5px;line-height:1.5;color:#a1a1aa}}</style></head>\
        <body><main><h1>{}</h1><p>{}</p></main></body></html>",
        esc(headline),
        esc(detail)
    ))
}

pub async fn api_oauth_openai_codex_status(State(state): State<WebState>) -> Response {
    Json(state.oauth.status(&state.runtime.vault)).into_response()
}

pub async fn api_oauth_openai_codex_start(State(state): State<WebState>) -> Response {
    let listener = match TcpListener::bind("127.0.0.1:0").await {
        Ok(l) => l,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": format!("failed to bind loopback OAuth listener: {e}")})),
            )
                .into_response();
        }
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": format!("failed to read loopback port: {e}")})),
            )
                .into_response();
        }
    };
    // OpenAI requires strict `127.0.0.1` loopback (never `localhost`).
    let redirect_uri = format!("http://127.0.0.1:{port}{OPENAI_OAUTH_CALLBACK_PATH}");

    let existing = load_session_from_vault(&state.runtime.vault);
    let flow = match build_pkce_flow(
        &redirect_uri,
        existing.as_ref().map(|s| s.client_id.as_str()),
        existing.as_ref().map(|s| s.ext_agent_host_id.as_str()),
    ) {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response();
        }
    };

    let authorize_url = flow.authorize_url.clone();
    let flow_cancel = state.oauth.begin_flow();
    let done_cancel = flow_cancel.clone();
    let app_shutdown = state.shutdown.clone();
    let mgr = state.oauth.clone();
    let rt = state.runtime.clone();
    let flow_arc = Arc::new(flow);

    let cb_done = done_cancel.clone();
    let cb_mgr = mgr.clone();
    let cb_rt = rt.clone();
    let cb_flow = flow_arc.clone();

    let cb_router = Router::new().route(
        OPENAI_OAUTH_CALLBACK_PATH,
        get(move |Query(q): Query<OAuthCallbackQuery>| {
            let cb_done = cb_done.clone();
            let cb_mgr = cb_mgr.clone();
            let cb_rt = cb_rt.clone();
            let cb_flow = cb_flow.clone();
            async move {
                if let Some(err) = q.error.as_deref().filter(|s| !s.trim().is_empty()) {
                    let desc = q.error_description.as_deref().unwrap_or(err);
                    cb_mgr.finish_flow(Some(format!("OpenAI sign-in denied: {desc}")));
                    cb_done.cancel();
                    return render_callback_html(
                        false,
                        "Sign-in cancelled",
                        "OpenAI did not authorize Zenko. You can close this tab and try again.",
                    );
                }

                let state_ok = q
                    .state
                    .as_deref()
                    .map(|s| SecretVault::verify_secret_eq(s.trim(), &cb_flow.state))
                    .unwrap_or(false);
                if !state_ok {
                    cb_mgr.finish_flow(Some("OAuth state mismatch (CSRF guard triggered)".into()));
                    cb_done.cancel();
                    return render_callback_html(
                        false,
                        "State mismatch",
                        "Invalid OAuth callback state. Please start Sign in with ChatGPT again from Zenko.",
                    );
                }

                let Some(code) = q.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                    cb_mgr.finish_flow(Some("OAuth callback missing authorization code".into()));
                    cb_done.cancel();
                    return render_callback_html(
                        false,
                        "Missing authorization code",
                        "OpenAI returned without an authorization code. Please retry from Zenko Settings.",
                    );
                };

                match exchange_authorization_code(
                    &cb_rt.http,
                    &cb_flow,
                    code,
                    q.client_id.as_deref(),
                )
                .await
                {
                    Ok(session) => {
                        let preview = session.display_preview();
                        match save_session_to_vault(&cb_rt.vault, &session) {
                            Ok(()) => {
                                cb_rt.refresh_active_provider_credentials();
                                cb_mgr.finish_flow(None);
                                cb_done.cancel();
                                render_callback_html(
                                    true,
                                    "Connected to Zenko",
                                    &format!(
                                        "{preview} is now encrypted in Zenko's vault. You can close this tab and return to Zenko."
                                    ),
                                )
                            }
                            Err(e) => {
                                cb_mgr.finish_flow(Some(format!("Failed to save OAuth session: {e}")));
                                cb_done.cancel();
                                render_callback_html(
                                    false,
                                    "Vault save failed",
                                    "Zenko could not persist the encrypted session. Check vault permissions and retry.",
                                )
                            }
                        }
                    }
                    Err(e) => {
                        cb_mgr.finish_flow(Some(e.to_string()));
                        cb_done.cancel();
                        render_callback_html(
                            false,
                            "Token exchange failed",
                            "OpenAI rejected the token exchange. Return to Zenko Settings to inspect the error.",
                        )
                    }
                }
            }
        }),
    );

    tokio::spawn(async move {
        let srv_cancel = flow_cancel.clone();
        let srv_shutdown = app_shutdown.clone();
        let mut server = Box::pin(
            axum::serve(listener, cb_router)
                .with_graceful_shutdown(async move {
                    tokio::select! {
                        _ = srv_cancel.cancelled() => {}
                        _ = srv_shutdown.cancelled() => {}
                    }
                })
                .into_future(),
        );
        let timeout = Duration::from_secs(OPENAI_OAUTH_FLOW_TIMEOUT_SECS);
        tokio::select! {
            _ = &mut server => {}
            _ = tokio::time::sleep(timeout) => {
                flow_cancel.cancel();
                mgr.finish_flow(Some("Sign-in timed out after 5 minutes. Click Sign in with ChatGPT to try again.".into()));
                let _ = tokio::time::timeout(Duration::from_secs(2), &mut server).await;
            }
        }
    });

    Json(json!({
        "ok": true,
        "authorize_url": authorize_url,
        "redirect_uri": redirect_uri,
        "status": state.oauth.status(&state.runtime.vault),
    }))
    .into_response()
}

pub async fn api_oauth_openai_codex_cancel(State(state): State<WebState>) -> Response {
    state.oauth.cancel_pending();
    Json(json!({
        "ok": true,
        "status": state.oauth.status(&state.runtime.vault),
    }))
    .into_response()
}

pub async fn api_oauth_openai_codex_logout(State(state): State<WebState>) -> Response {
    state.oauth.cancel_pending();
    if let Err(e) = state.runtime.vault.remove(VAULT_KEY_OPENAI_CODEX_OAUTH) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response();
    }
    state.runtime.refresh_active_provider_credentials();
    Json(json!({
        "ok": true,
        "status": state.oauth.status(&state.runtime.vault),
    }))
    .into_response()
}
