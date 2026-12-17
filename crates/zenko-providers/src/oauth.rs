//! Official OpenAI "Sign in with ChatGPT" OAuth 2.0 + PKCE (`dynamic_agent_client`) manager
//! for local/open-source agents (`developers.openai.com`).
//!
//! - Uses OAuth 2.0 Authorization Code Flow + S256 PKCE + strict `http://127.0.0.1:<port>/auth/callback`
//! - Persists the dynamically issued `oaiapp_...` client ID, opaque `ext_agent_host_id` (`urn:uuid:...`),
//!   access token, and rotating refresh token encrypted inside Zenko's `SecretVault` (`VAULT_KEY_OPENAI_CODEX_OAUTH`)
//! - Automatically refreshes expiring access tokens under an async mutex (zero refresh-rotation races across subagents)
//! - Never logs or exposes raw access/refresh tokens or raw JWTs

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use url::{Url, form_urlencoded};
use zeroize::Zeroizing;
use zenko_core::{
    OPENAI_OAUTH_AGENT_NAME_HINT, OPENAI_OAUTH_AUTHORIZE_URL, OPENAI_OAUTH_DYNAMIC_CLIENT_ID,
    OPENAI_OAUTH_REFRESH_LEEWAY_SECS, OPENAI_OAUTH_RESOURCE, OPENAI_OAUTH_SCOPES,
    OPENAI_OAUTH_TOKEN_URL, Result, SecretVault, VAULT_KEY_OPENAI_CODEX_OAUTH, ZenkoError,
};

/// Encrypted OAuth session persisted as JSON inside `SecretVault` under `VAULT_KEY_OPENAI_CODEX_OAUTH`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiOAuthSession {
    /// Dynamically issued OpenAI client ID (`oaiapp_...`), reused for refreshes & future sign-ins.
    pub client_id: String,
    /// Stable opaque local host identifier (`urn:uuid:...`) persisted per machine/vault.
    pub ext_agent_host_id: String,
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Access token expiration timestamp (Unix seconds UTC).
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_name: Option<String>,
}

impl OpenAiOAuthSession {
    pub fn is_expiring_soon(&self, now_secs: i64) -> bool {
        self.expires_at <= now_secs.saturating_add(OPENAI_OAUTH_REFRESH_LEEWAY_SECS)
    }

    pub fn display_preview(&self) -> String {
        match self
            .account_email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(email) => format!("ChatGPT · {email}"),
            None => match self
                .account_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(name) => format!("ChatGPT · {name}"),
                None => "Signed in with ChatGPT".to_string(),
            },
        }
    }

    pub fn client_id_preview(&self) -> String {
        let trimmed = self.client_id.trim();
        if trimmed.len() <= 10 {
            return "••••••••".to_string();
        }
        let head = trimmed.floor_char_boundary(10.min(trimmed.len()));
        format!("{}••••", &trimmed[..head])
    }
}

/// Safe non-secret OAuth status DTO returned by `/api/bootstrap` and `/api/oauth/openai-codex/status`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OpenAiOAuthPublicStatus {
    pub connected: bool,
    pub account_email: Option<String>,
    pub account_name: Option<String>,
    pub preview: Option<String>,
    pub client_id_preview: Option<String>,
    pub expires_at: Option<i64>,
    pub has_refresh_token: bool,
    pub pending_flow: bool,
    pub last_error: Option<String>,
}

/// In-flight PKCE authorization state held strictly in RAM while awaiting loopback callback.
#[derive(Debug, Clone)]
pub struct OpenAiPkceFlow {
    pub authorize_url: String,
    pub redirect_uri: String,
    pub client_id_sent: String,
    pub ext_agent_host_id: String,
    pub code_verifier: Zeroizing<String>,
    pub state: String,
    pub nonce: String,
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    rand::thread_rng().fill_bytes(&mut buf);
    buf
}

/// Generates a standards-compliant RFC 4122 v4 `urn:uuid:...` opaque host identifier.
pub fn generate_ext_agent_host_id() -> String {
    let mut b = random_bytes::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "urn:uuid:{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13],
        b[14], b[15]
    )
}

pub fn generate_pkce_pair() -> (Zeroizing<String>, String) {
    let verifier_bytes = random_bytes::<64>();
    let verifier = Zeroizing::new(URL_SAFE_NO_PAD.encode(verifier_bytes));
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

/// Builds an official OpenAI "Sign in with ChatGPT" PKCE authorization request.
///
/// Reuses `existing_client_id` (`oaiapp_...`) when available; otherwise sends
/// `client_id=dynamic_agent_client` with `agent_name_hint=Zenko` for dynamic registration.
pub fn build_pkce_flow(
    redirect_uri: &str,
    existing_client_id: Option<&str>,
    existing_host_id: Option<&str>,
) -> Result<OpenAiPkceFlow> {
    let (code_verifier, code_challenge) = generate_pkce_pair();
    let state = hex::encode(random_bytes::<16>());
    let nonce = hex::encode(random_bytes::<16>());

    let ext_agent_host_id = existing_host_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(generate_ext_agent_host_id);

    let persisted_client = existing_client_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != OPENAI_OAUTH_DYNAMIC_CLIENT_ID);
    let is_dynamic_registration = persisted_client.is_none();
    let client_id_sent = persisted_client
        .unwrap_or(OPENAI_OAUTH_DYNAMIC_CLIENT_ID)
        .to_string();

    let mut params: Vec<(&str, &str)> = vec![
        ("client_id", &client_id_sent),
        ("response_type", "code"),
        ("redirect_uri", redirect_uri),
        ("scope", OPENAI_OAUTH_SCOPES),
        ("resource", OPENAI_OAUTH_RESOURCE),
        ("state", &state),
        ("nonce", &nonce),
        ("code_challenge_method", "S256"),
        ("code_challenge", &code_challenge),
        ("ext_agent_host_id", &ext_agent_host_id),
    ];
    if is_dynamic_registration {
        params.push(("agent_name_hint", OPENAI_OAUTH_AGENT_NAME_HINT));
    }

    let url = Url::parse_with_params(OPENAI_OAUTH_AUTHORIZE_URL, params)
        .map_err(|e| ZenkoError::Provider(format!("failed to construct OpenAI OAuth URL: {e}")))?;

    Ok(OpenAiPkceFlow {
        authorize_url: url.to_string(),
        redirect_uri: redirect_uri.to_string(),
        client_id_sent,
        ext_agent_host_id,
        code_verifier,
        state,
        nonce,
    })
}

/// Parses an `OpenAiOAuthSession` from the raw JSON string stored in `SecretVault`.
pub fn parse_session_json(raw: &str) -> Option<OpenAiOAuthSession> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    serde_json::from_str::<OpenAiOAuthSession>(trimmed).ok()
}

/// Loads the stored OpenAI Codex OAuth session from `SecretVault`, if present and valid.
pub fn load_session_from_vault(vault: &SecretVault) -> Option<OpenAiOAuthSession> {
    let raw = vault.get(VAULT_KEY_OPENAI_CODEX_OAUTH).ok().flatten()?;
    parse_session_json(raw.as_str())
}

/// Persists an `OpenAiOAuthSession` encrypted inside `SecretVault`.
pub fn save_session_to_vault(vault: &SecretVault, session: &OpenAiOAuthSession) -> Result<()> {
    let encoded = serde_json::to_string(session)
        .map_err(|e| ZenkoError::Provider(format!("failed to serialize OAuth session: {e}")))?;
    vault.set(VAULT_KEY_OPENAI_CODEX_OAUTH, &encoded)
}

/// Builds a safe, non-secret status snapshot from the current vault session.
pub fn status_from_vault(
    vault: &SecretVault,
    pending_flow: bool,
    last_error: Option<String>,
) -> OpenAiOAuthPublicStatus {
    match load_session_from_vault(vault) {
        Some(sess) => OpenAiOAuthPublicStatus {
            connected: !sess.access_token.trim().is_empty(),
            preview: Some(sess.display_preview()),
            client_id_preview: Some(sess.client_id_preview()),
            account_email: sess.account_email,
            account_name: sess.account_name,
            expires_at: Some(sess.expires_at),
            has_refresh_token: sess
                .refresh_token
                .as_deref()
                .map(|r| !r.trim().is_empty())
                .unwrap_or(false),
            pending_flow,
            last_error,
        },
        None => OpenAiOAuthPublicStatus {
            connected: false,
            pending_flow,
            last_error,
            ..Default::default()
        },
    }
}

/// Decodes unverified OIDC `id_token` display claims (`email`, `name`) purely for UI status text.
pub fn extract_oidc_profile_claims(id_token: &str) -> (Option<String>, Option<String>) {
    let mut parts = id_token.split('.');
    let _header = parts.next();
    let Some(payload_b64) = parts.next() else {
        return (None, None);
    };
    let Ok(decoded) = URL_SAFE_NO_PAD.decode(payload_b64) else {
        return (None, None);
    };
    let Ok(val) = serde_json::from_slice::<Value>(&decoded) else {
        return (None, None);
    };
    let email = val
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    (email, name)
}

/// Exchanges an authorization code from OpenAI's loopback callback for OAuth tokens.
pub async fn exchange_authorization_code(
    client: &Client,
    flow: &OpenAiPkceFlow,
    code: &str,
    issued_client_id: Option<&str>,
) -> Result<OpenAiOAuthSession> {
    let active_client_id = issued_client_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&flow.client_id_sent);

    let form_body = form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("client_id", active_client_id)
        .append_pair("code", code.trim())
        .append_pair("code_verifier", flow.code_verifier.as_str())
        .append_pair("redirect_uri", &flow.redirect_uri)
        .append_pair("resource", OPENAI_OAUTH_RESOURCE)
        .finish();

    let resp = client
        .post(OPENAI_OAUTH_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(form_body)
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("OpenAI OAuth token exchange failed: {e}")))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(ZenkoError::Provider(format!(
            "OpenAI OAuth token exchange rejected ({status}): {}",
            truncate_oauth_err(&text)
        )));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| ZenkoError::Provider(format!("OpenAI OAuth returned invalid JSON: {e}")))?;

    let access_token = val
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZenkoError::Provider("OpenAI OAuth token response omitted `access_token`".into())
        })?
        .to_string();

    let refresh_token = val
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let expires_in = val
        .get("expires_in")
        .and_then(Value::as_i64)
        .unwrap_or(3_600)
        .max(60);
    let expires_at = Utc::now().timestamp().saturating_add(expires_in);

    let scope = val
        .get("scope")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let (account_email, account_name) = val
        .get("id_token")
        .and_then(Value::as_str)
        .map(extract_oidc_profile_claims)
        .unwrap_or((None, None));

    // Persist any newly returned client_id if present in token payload or callback query.
    let final_client_id = val
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(active_client_id)
        .to_string();

    Ok(OpenAiOAuthSession {
        client_id: final_client_id,
        ext_agent_host_id: flow.ext_agent_host_id.clone(),
        access_token,
        refresh_token,
        expires_at,
        scope,
        account_email,
        account_name,
    })
}

/// Returns a fresh bearer access token for OpenAI Codex, silently refreshing and persisting
/// rotated refresh tokens inside `SecretVault` whenever the access token is near expiry.
pub async fn resolve_fresh_access_token(
    client: &Client,
    vault: &SecretVault,
    refresh_lock: &Mutex<()>,
) -> Result<Zeroizing<String>> {
    let now = Utc::now().timestamp();
    if let Some(sess) = load_session_from_vault(vault)
        && !sess.access_token.trim().is_empty()
        && !sess.is_expiring_soon(now)
    {
        return Ok(Zeroizing::new(sess.access_token));
    }

    let _guard = refresh_lock.lock().await;
    let now = Utc::now().timestamp();
    let sess = load_session_from_vault(vault).ok_or_else(|| {
        ZenkoError::Provider(
            "OpenAI Codex is not signed in. Click \"Sign in with ChatGPT\" in Settings → Providers & Models."
                .into(),
        )
    })?;

    if !sess.access_token.trim().is_empty() && !sess.is_expiring_soon(now) {
        return Ok(Zeroizing::new(sess.access_token));
    }

    let Some(refresh_tok) = sess
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(ZenkoError::Provider(
            "OpenAI Codex session expired and has no refresh token. Sign in with ChatGPT again in Settings."
                .into(),
        ));
    };

    let form_body = form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "refresh_token")
        .append_pair("client_id", &sess.client_id)
        .append_pair("refresh_token", refresh_tok)
        .append_pair("resource", OPENAI_OAUTH_RESOURCE)
        .finish();

    let resp = client
        .post(OPENAI_OAUTH_TOKEN_URL)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(form_body)
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("OpenAI OAuth token refresh failed: {e}")))?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(ZenkoError::Provider(format!(
            "OpenAI OAuth token refresh rejected ({status}): {}. Re-authenticate with \"Sign in with ChatGPT\" in Settings.",
            truncate_oauth_err(&text)
        )));
    }

    let val: Value = serde_json::from_str(&text)
        .map_err(|e| ZenkoError::Provider(format!("OpenAI OAuth refresh returned invalid JSON: {e}")))?;

    let new_access = val
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ZenkoError::Provider("OpenAI OAuth refresh omitted `access_token`".into())
        })?
        .to_string();

    let new_refresh = val
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| sess.refresh_token.clone());

    let expires_in = val
        .get("expires_in")
        .and_then(Value::as_i64)
        .unwrap_or(3_600)
        .max(60);

    let (next_email, next_name) = val
        .get("id_token")
        .and_then(Value::as_str)
        .map(extract_oidc_profile_claims)
        .unwrap_or((None, None));

    let updated = OpenAiOAuthSession {
        client_id: sess.client_id,
        ext_agent_host_id: sess.ext_agent_host_id,
        access_token: new_access.clone(),
        refresh_token: new_refresh,
        expires_at: Utc::now().timestamp().saturating_add(expires_in),
        scope: val
            .get("scope")
            .and_then(Value::as_str)
            .map(String::from)
            .or(sess.scope),
        account_email: next_email.or(sess.account_email),
        account_name: next_name.or(sess.account_name),
    };
    save_session_to_vault(vault, &updated)?;
    Ok(Zeroizing::new(new_access))
}

fn truncate_oauth_err(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= 240 {
        trimmed.to_string()
    } else {
        let cut = trimmed.floor_char_boundary(240);
        format!("{}...", &trimmed[..cut])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_dynamic_registration_and_returning_client_urls() {
        let first = build_pkce_flow("http://127.0.0.1:43210/auth/callback", None, None).unwrap();
        assert!(first.authorize_url.starts_with(OPENAI_OAUTH_AUTHORIZE_URL));
        assert!(first.authorize_url.contains("client_id=dynamic_agent_client"));
        assert!(first.authorize_url.contains("agent_name_hint=Zenko"));
        assert!(first.authorize_url.contains("code_challenge_method=S256"));
        assert!(first.authorize_url.contains("chatgpt.tokens.use.direct"));
        assert!(first.ext_agent_host_id.starts_with("urn:uuid:"));

        let returning = build_pkce_flow(
            "http://127.0.0.1:43210/auth/callback",
            Some("oaiapp_1234567890"),
            Some(&first.ext_agent_host_id),
        )
        .unwrap();
        assert!(returning.authorize_url.contains("client_id=oaiapp_1234567890"));
        assert!(!returning.authorize_url.contains("agent_name_hint="));
        assert_eq!(returning.ext_agent_host_id, first.ext_agent_host_id);
    }

    #[test]
    fn extracts_oidc_email_and_redacts_session_preview() {
        let payload = URL_SAFE_NO_PAD
            .encode(r#"{"sub":"u1","email":"dev@example.com","name":"Dev User"}"#);
        let fake_jwt = format!("eyJhbGciOiJub25lIn0.{payload}.sig");
        let (email, name) = extract_oidc_profile_claims(&fake_jwt);
        assert_eq!(email.as_deref(), Some("dev@example.com"));
        assert_eq!(name.as_deref(), Some("Dev User"));

        let sess = OpenAiOAuthSession {
            client_id: "oaiapp_abcdef123456".into(),
            ext_agent_host_id: "urn:uuid:00000000-0000-4000-8000-000000000000".into(),
            access_token: "secret-access-token".into(),
            refresh_token: Some("secret-refresh-token".into()),
            expires_at: 9_999_999_999,
            scope: Some(OPENAI_OAUTH_SCOPES.into()),
            account_email: email,
            account_name: name,
        };
        assert_eq!(sess.display_preview(), "ChatGPT · dev@example.com");
        assert_eq!(sess.client_id_preview(), "oaiapp_abc••••");
        assert!(!sess.display_preview().contains("secret-"));
    }
}
