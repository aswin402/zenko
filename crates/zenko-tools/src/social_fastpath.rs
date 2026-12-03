//! Pure-Rust zero-key, zero-browser social post & thread fast-paths for `web_fetch` and `zsearch`.
//! Converts `x.com`/`twitter.com` status URLs (via FxTwitter + deterministic base-36 `PI`
//! Twitter Syndication fallback) and `bsky.app` post URLs (via ATProto `getPostThread`) into
//! rich structured Markdown at 0 MB browser RAM — zero hardcoding, zero regex, zero `.unwrap()`.

use crate::web::parse_http_url;
use crate::zsearch::extract::read_capped_bytes;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ZSEARCH_API_USER_AGENT, ZSEARCH_BLUESKY_DOMAIN, ZSEARCH_BLUESKY_POST_BASE,
    ZSEARCH_BLUESKY_RESOLVE_HANDLE_URL, ZSEARCH_BLUESKY_THREAD_DEPTH,
    ZSEARCH_BLUESKY_THREAD_MAX_REPLIES, ZSEARCH_BLUESKY_THREAD_URL,
    ZSEARCH_SOCIAL_FASTPATH_MAX_BYTES, ZSEARCH_SOCIAL_FASTPATH_TIMEOUT_SECS,
    ZSEARCH_WEB_HTML_USER_AGENT, ZSEARCH_X_FXTWITTER_API_BASE, ZSEARCH_X_HOSTS,
    ZSEARCH_X_SYNDICATION_DIVISOR, ZSEARCH_X_SYNDICATION_FRAC_DIGITS, ZSEARCH_X_SYNDICATION_URL,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialTarget {
    XPost { id: String },
    BlueskyPost { handle: String, rkey: String },
}

#[derive(Debug, Clone)]
pub struct SocialFastPathDoc {
    pub label: &'static str,
    pub title: String,
    pub markdown: String,
    pub source_url: String,
}

/// Deterministic zero-regex URL classifier for X/Twitter status URLs and Bluesky post URLs.
pub fn parse_social_target(raw_url: &str) -> Option<SocialTarget> {
    let parsed = parse_http_url(raw_url).ok()?;
    let host = parsed
        .host
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let path_only = raw_url
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(_, pq)| pq.split(['?', '#']).next().unwrap_or(pq))
        .unwrap_or("");
    let segments: Vec<&str> = path_only
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    match host.as_str() {
        h if ZSEARCH_X_HOSTS.contains(&h) => parse_x_status_id(&segments)
            .map(|id| SocialTarget::XPost { id }),
        h if h == ZSEARCH_BLUESKY_DOMAIN => parse_bluesky_segments(&segments),
        _ => None,
    }
}

fn parse_x_status_id(segments: &[&str]) -> Option<String> {
    let status_idx = segments
        .iter()
        .position(|s| s.eq_ignore_ascii_case("status") || s.eq_ignore_ascii_case("statuses"))?;
    let id = segments.get(status_idx + 1).copied()?;
    let valid = (5..=24).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| id.to_string())
}

fn parse_bluesky_segments(segments: &[&str]) -> Option<SocialTarget> {
    match segments {
        [profile, handle, post, rkey, ..]
            if profile.eq_ignore_ascii_case("profile")
                && post.eq_ignore_ascii_case("post")
                && !handle.is_empty()
                && !rkey.is_empty()
                && rkey.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            Some(SocialTarget::BlueskyPost {
                handle: (*handle).to_string(),
                rkey: (*rkey).to_string(),
            })
        }
        _ => None,
    }
}

/// Pure mathematical base-36 `PI` syndication token generator (matching Vercel `react-tweet`:
/// `((Number(id) / 1e15) * Math.PI).toString(36).replace(/(0+|\.)/g, '')`), zero regex.
pub fn compute_x_syndication_token(tweet_id: &str) -> Option<String> {
    let numeric: u64 = tweet_id.trim().parse().ok()?;
    let value = (numeric as f64 / ZSEARCH_X_SYNDICATION_DIVISOR) * std::f64::consts::PI;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut int_part = value.trunc() as u64;
    let mut int_chars: Vec<u8> = Vec::new();
    while int_part > 0 {
        int_chars.push(DIGITS[(int_part % 36) as usize]);
        int_part /= 36;
    }
    int_chars.reverse();

    let mut out = String::with_capacity(20);
    for ch in int_chars {
        if ch != b'0' {
            out.push(ch as char);
        }
    }

    let mut frac = value.fract();
    for _ in 0..ZSEARCH_X_SYNDICATION_FRAC_DIGITS {
        frac *= 36.0;
        let d = (frac.trunc() as usize).min(35);
        frac -= d as f64;
        let ch = DIGITS[d];
        if ch != b'0' {
            out.push(ch as char);
        }
        if frac < 1e-12 {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Attempts zero-key, zero-browser fast-path extraction for supported social URLs (`x.com`,
/// `twitter.com`, `bsky.app`). Returns `None` for non-social URLs or when upstream endpoints fail
/// so callers seamlessly fall back to standard HTTP/SPA fetching.
pub async fn try_fetch_social_fastpath(
    client: &Client,
    raw_url: &str,
    cancel: &CancellationToken,
) -> Option<SocialFastPathDoc> {
    let target = parse_social_target(raw_url)?;
    match target {
        SocialTarget::XPost { id } => fetch_x_post_markdown(client, &id, raw_url, cancel).await,
        SocialTarget::BlueskyPost { handle, rkey } => {
            fetch_bluesky_post_markdown(client, &handle, &rkey, raw_url, cancel).await
        }
    }
}

async fn fetch_json_bounded(
    client: &Client,
    url: &str,
    user_agent: &str,
    cancel: &CancellationToken,
) -> Option<Value> {
    let fut = client
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept", "application/json")
        .send();
    let res = tokio::select! {
        _ = cancel.cancelled() => return None,
        r = tokio::time::timeout(Duration::from_secs(ZSEARCH_SOCIAL_FASTPATH_TIMEOUT_SECS), fut) => r,
    };
    let Ok(Ok(resp)) = res else {
        return None;
    };
    if !resp.status().is_success() {
        return None;
    }
    let bytes = read_capped_bytes(resp, ZSEARCH_SOCIAL_FASTPATH_MAX_BYTES)
        .await
        .ok()?;
    serde_json::from_slice::<Value>(&bytes).ok()
}

async fn fetch_x_post_markdown(
    client: &Client,
    tweet_id: &str,
    original_url: &str,
    cancel: &CancellationToken,
) -> Option<SocialFastPathDoc> {
    // Priority 1: FxTwitter JSON API (full Note Tweets, X Articles, quotes, alt text, polls, views)
    let fx_url = format!("{ZSEARCH_X_FXTWITTER_API_BASE}{tweet_id}");
    if let Some(payload) = fetch_json_bounded(client, &fx_url, ZSEARCH_API_USER_AGENT, cancel).await
        && let Some((title, md)) = format_fxtwitter_json(&payload, original_url)
    {
        return Some(SocialFastPathDoc {
            label: "x/twitter fast-path",
            title,
            markdown: md,
            source_url: original_url.to_string(),
        });
    }

    // Priority 2: Twitter official CDN Syndication API with computed base-36 PI token
    let token = compute_x_syndication_token(tweet_id)?;
    let syn_url = format!("{ZSEARCH_X_SYNDICATION_URL}?id={tweet_id}&lang=en&token={token}");
    let payload = fetch_json_bounded(client, &syn_url, ZSEARCH_WEB_HTML_USER_AGENT, cancel).await?;
    let (title, md) = format_x_syndication_json(&payload, original_url)?;
    Some(SocialFastPathDoc {
        label: "x/twitter fast-path",
        title,
        markdown: md,
        source_url: original_url.to_string(),
    })
}

pub fn format_fxtwitter_json(payload: &Value, original_url: &str) -> Option<(String, String)> {
    let tweet = payload.get("tweet")?;
    let author = tweet.get("author");
    let handle = author
        .and_then(|a| a.get("screen_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");
    let display_name = author
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(handle);
    let text = tweet
        .get("raw_text")
        .and_then(|r| r.get("text"))
        .or_else(|| tweet.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let article_title = tweet
        .get("article")
        .and_then(|a| a.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let article_body = extract_fxtwitter_article_body(tweet.get("article"));

    if text.is_empty() && article_title.is_none() && article_body.is_empty() {
        return None;
    }

    let heading_title = match article_title {
        Some(t) => format!("{t} — @{handle}"),
        None => format!("Post by {display_name} (@{handle})"),
    };
    let mut md = format!("# {heading_title}\n\n");
    let mut meta: Vec<String> = Vec::new();
    if let Some(created) = tweet.get("created_at").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        meta.push(created.to_string());
    }
    push_metric(&mut meta, "♥", tweet.get("likes").and_then(Value::as_u64));
    push_metric(&mut meta, "↻", tweet.get("retweets").and_then(Value::as_u64));
    push_metric(&mut meta, "💬", tweet.get("replies").and_then(Value::as_u64));
    push_metric(&mut meta, "🔖", tweet.get("bookmarks").and_then(Value::as_u64));
    push_metric(&mut meta, "👁", tweet.get("views").and_then(Value::as_u64));
    if !meta.is_empty() {
        md.push_str(&format!("*{}*\n\n", meta.join(" · ")));
    }
    if !text.is_empty() {
        md.push_str(text);
        md.push_str("\n\n");
    }
    if !article_body.is_empty() {
        md.push_str("## Article\n\n");
        md.push_str(&article_body);
        md.push_str("\n\n");
    }
    if let Some(poll) = tweet.get("poll")
        && let Some(choices) = poll.get("choices").and_then(Value::as_array)
        && !choices.is_empty()
    {
        md.push_str("## Poll\n");
        for ch in choices {
            let lbl = ch.get("label").and_then(Value::as_str).unwrap_or("");
            let pct = ch.get("percentage").and_then(Value::as_f64).unwrap_or(0.0);
            if !lbl.is_empty() {
                md.push_str(&format!("- {lbl}: {pct:.1}%\n"));
            }
        }
        md.push('\n');
    }
    if let Some(media) = tweet.get("media") {
        let mut media_lines: Vec<String> = Vec::new();
        if let Some(photos) = media.get("photos").and_then(Value::as_array) {
            for p in photos {
                if let Some(u) = p.get("url").and_then(Value::as_str) {
                    let alt = p
                        .get("altText")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    match alt.is_empty() {
                        true => media_lines.push(format!("- Image: {u}")),
                        false => media_lines.push(format!("- Image ({alt}): {u}")),
                    }
                }
            }
        }
        if let Some(videos) = media.get("videos").and_then(Value::as_array) {
            for v in videos {
                if let Some(u) = v
                    .get("url")
                    .or_else(|| v.get("thumbnail_url"))
                    .and_then(Value::as_str)
                {
                    media_lines.push(format!("- Video: {u}"));
                }
            }
        }
        if !media_lines.is_empty() {
            md.push_str("## Media\n");
            for line in media_lines {
                md.push_str(&line);
                md.push('\n');
            }
            md.push('\n');
        }
    }
    if let Some(quote) = tweet.get("quote") {
        let q_handle = quote
            .get("author")
            .and_then(|a| a.get("screen_name"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let q_text = quote
            .get("raw_text")
            .and_then(|r| r.get("text"))
            .or_else(|| quote.get("text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if !q_text.is_empty() {
            md.push_str(&format!("> **Quoted @{q_handle}:**\n"));
            for line in q_text.lines() {
                md.push_str(&format!("> {line}\n"));
            }
            md.push('\n');
        }
    }
    md.push_str(&format!("Source: {original_url}\n"));
    Some((heading_title, md))
}

fn extract_fxtwitter_article_body(article: Option<&Value>) -> String {
    let Some(art) = article else {
        return String::new();
    };
    if let Some(blocks) = art
        .get("content")
        .and_then(|c| c.get("blocks"))
        .and_then(Value::as_array)
    {
        let joined: Vec<&str> = blocks
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !joined.is_empty() {
            return joined.join("\n\n");
        }
    }
    art.get("preview_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

pub fn format_x_syndication_json(payload: &Value, original_url: &str) -> Option<(String, String)> {
    let text = payload
        .get("note_tweet")
        .and_then(|n| n.get("note_tweet_results"))
        .and_then(|r| r.get("result"))
        .and_then(|r| r.get("text"))
        .or_else(|| payload.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let user = payload.get("user");
    let handle = user
        .and_then(|u| u.get("screen_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");
    let name = user
        .and_then(|u| u.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(handle);

    let title = format!("Post by {name} (@{handle})");
    let mut md = format!("# {title}\n\n");
    let mut meta: Vec<String> = Vec::new();
    if let Some(created) = payload.get("created_at").and_then(Value::as_str) {
        meta.push(created.to_string());
    }
    push_metric(&mut meta, "♥", payload.get("favorite_count").and_then(Value::as_u64));
    push_metric(&mut meta, "💬", payload.get("conversation_count").and_then(Value::as_u64));
    if !meta.is_empty() {
        md.push_str(&format!("*{}*\n\n", meta.join(" · ")));
    }
    md.push_str(text);
    md.push_str("\n\n");

    if let Some(photos) = payload.get("photos").and_then(Value::as_array)
        && !photos.is_empty()
    {
        md.push_str("## Media\n");
        for p in photos {
            if let Some(u) = p.get("url").and_then(Value::as_str) {
                md.push_str(&format!("- Image: {u}\n"));
            }
        }
        md.push('\n');
    }
    if let Some(qt) = payload.get("quoted_tweet")
        && let Some(q_text) = qt.get("text").and_then(Value::as_str).map(str::trim)
        && !q_text.is_empty()
    {
        let q_handle = qt
            .get("user")
            .and_then(|u| u.get("screen_name"))
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        md.push_str(&format!("> **Quoted @{q_handle}:**\n"));
        for line in q_text.lines() {
            md.push_str(&format!("> {line}\n"));
        }
        md.push('\n');
    }
    md.push_str(&format!("Source: {original_url}\n"));
    Some((title, md))
}

async fn fetch_bluesky_post_markdown(
    client: &Client,
    handle: &str,
    rkey: &str,
    original_url: &str,
    cancel: &CancellationToken,
) -> Option<SocialFastPathDoc> {
    let did = match handle.starts_with("did:") {
        true => handle.to_string(),
        false => {
            let resolve_url = format!("{ZSEARCH_BLUESKY_RESOLVE_HANDLE_URL}?handle={handle}");
            let resolved =
                fetch_json_bounded(client, &resolve_url, ZSEARCH_API_USER_AGENT, cancel).await?;
            resolved
                .get("did")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())?
                .to_string()
        }
    };
    let at_uri = format!("at://{did}/app.bsky.feed.post/{rkey}");
    let thread_url = format!(
        "{ZSEARCH_BLUESKY_THREAD_URL}?uri={at_uri}&depth={ZSEARCH_BLUESKY_THREAD_DEPTH}&parentHeight={ZSEARCH_BLUESKY_THREAD_DEPTH}"
    );
    let payload = fetch_json_bounded(client, &thread_url, ZSEARCH_API_USER_AGENT, cancel).await?;
    let (title, md) = format_bluesky_thread_json(&payload, original_url)?;
    Some(SocialFastPathDoc {
        label: "bluesky fast-path",
        title,
        markdown: md,
        source_url: original_url.to_string(),
    })
}

pub fn format_bluesky_thread_json(payload: &Value, original_url: &str) -> Option<(String, String)> {
    let thread = payload.get("thread")?;
    let focal = thread.get("post")?;
    let handle = focal
        .get("author")
        .and_then(|a| a.get("handle"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let display_name = focal
        .get("author")
        .and_then(|a| a.get("displayName"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(handle);
    let title = format!("Bluesky post by {display_name} (@{handle})");
    let mut md = format!("# {title}\n\n");

    // Iterative parent chain walk (chronological oldest -> immediate parent, zero recursion)
    let mut parents: Vec<&Value> = Vec::new();
    let mut cursor = thread.get("parent");
    while let Some(node) = cursor {
        if let Some(p) = node.get("post") {
            parents.push(p);
        }
        cursor = node.get("parent");
        if parents.len() >= ZSEARCH_BLUESKY_THREAD_DEPTH {
            break;
        }
    }
    parents.reverse();
    if !parents.is_empty() {
        md.push_str("## Thread Context\n\n");
        for p in parents {
            if let Some(block) = render_bluesky_post_block(p, false) {
                md.push_str(&block);
                md.push('\n');
            }
        }
    }

    let focal_block = render_bluesky_post_block(focal, true)?;
    md.push_str(&focal_block);
    md.push('\n');

    if let Some(replies) = thread.get("replies").and_then(Value::as_array) {
        let mut reply_posts: Vec<(&Value, u64)> = replies
            .iter()
            .filter_map(|r| {
                let post = r.get("post")?;
                let likes = post.get("likeCount").and_then(Value::as_u64).unwrap_or(0);
                Some((post, likes))
            })
            .collect();
        reply_posts.sort_by(|a, b| b.1.cmp(&a.1));
        if !reply_posts.is_empty() {
            md.push_str("## Top Replies\n\n");
            for (post, _) in reply_posts.into_iter().take(ZSEARCH_BLUESKY_THREAD_MAX_REPLIES) {
                if let Some(block) = render_bluesky_post_block(post, false) {
                    md.push_str(&block);
                    md.push('\n');
                }
            }
        }
    }
    md.push_str(&format!("Source: {original_url}\n"));
    Some((title, md))
}

fn render_bluesky_post_block(post: &Value, is_focal: bool) -> Option<String> {
    let text = post
        .get("record")
        .and_then(|r| r.get("text"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let handle = post
        .get("author")
        .and_then(|a| a.get("handle"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let created = post
        .get("indexedAt")
        .or_else(|| post.get("record").and_then(|r| r.get("createdAt")))
        .and_then(Value::as_str)
        .map(|s| s.chars().take(10).collect::<String>())
        .unwrap_or_default();
    let mut meta: Vec<String> = Vec::new();
    if !created.is_empty() {
        meta.push(created);
    }
    push_metric(&mut meta, "♥", post.get("likeCount").and_then(Value::as_u64));
    push_metric(&mut meta, "↻", post.get("repostCount").and_then(Value::as_u64));
    push_metric(&mut meta, "💬", post.get("replyCount").and_then(Value::as_u64));

    let mut out = String::new();
    match is_focal {
        true => {
            if !meta.is_empty() {
                out.push_str(&format!("*{}*\n\n", meta.join(" · ")));
            }
            out.push_str(text);
            out.push('\n');
        }
        false => {
            let link_suffix = post
                .get("uri")
                .and_then(Value::as_str)
                .and_then(|u| u.rsplit('/').next())
                .map(|rk| format!(" ({ZSEARCH_BLUESKY_POST_BASE}/{handle}/post/{rk})"))
                .unwrap_or_default();
            out.push_str(&format!("### @{handle} — {}{link_suffix}\n", meta.join(" · ")));
            out.push_str(text);
            out.push('\n');
        }
    }

    if let Some(embed) = post.get("embed") {
        if let Some(ext) = embed.get("external")
            && let Some(uri) = ext.get("uri").and_then(Value::as_str)
        {
            let ext_title = ext.get("title").and_then(Value::as_str).unwrap_or(uri);
            out.push_str(&format!("\nLink: [{ext_title}]({uri})\n"));
        }
        if let Some(imgs) = embed.get("images").and_then(Value::as_array) {
            for img in imgs {
                if let Some(u) = img
                    .get("fullsize")
                    .or_else(|| img.get("thumb"))
                    .and_then(Value::as_str)
                {
                    let alt = img.get("alt").and_then(Value::as_str).map(str::trim).unwrap_or("");
                    match alt.is_empty() {
                        true => out.push_str(&format!("\n- Image: {u}\n")),
                        false => out.push_str(&format!("\n- Image ({alt}): {u}\n")),
                    }
                }
            }
        }
        if let Some(rec) = embed.get("record")
            && let Some(q_val) = rec.get("value").and_then(|v| v.get("text")).and_then(Value::as_str)
        {
            let q_handle = rec
                .get("author")
                .and_then(|a| a.get("handle"))
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            out.push_str(&format!("\n> **Quoted @{q_handle}:** {q_val}\n"));
        }
    }
    Some(out)
}

fn push_metric(meta: &mut Vec<String>, icon: &str, value: Option<u64>) {
    if let Some(v) = value {
        meta.push(format!("{icon}{v}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_x_and_bluesky_urls_deterministically() {
        assert_eq!(
            parse_social_target("https://x.com/rustlang/status/1846910000000000000?s=20"),
            Some(SocialTarget::XPost {
                id: "1846910000000000000".into()
            })
        );
        assert_eq!(
            parse_social_target("https://twitter.com/rombulow/status/990684453734203392"),
            Some(SocialTarget::XPost {
                id: "990684453734203392".into()
            })
        );
        assert_eq!(
            parse_social_target("https://bsky.app/profile/astrodevil1.bsky.social/post/3n3h66fze7s2p"),
            Some(SocialTarget::BlueskyPost {
                handle: "astrodevil1.bsky.social".into(),
                rkey: "3n3h66fze7s2p".into(),
            })
        );
        assert_eq!(parse_social_target("https://x.com/home"), None);
        assert_eq!(parse_social_target("https://bsky.app/profile/alice.bsky.social"), None);
        assert_eq!(parse_social_target("https://docs.rs/tokio/latest/tokio/"), None);
    }

    #[test]
    fn computes_deterministic_base36_pi_syndication_token() {
        let tok = compute_x_syndication_token("1629307668568633344").expect("token");
        assert!(tok.len() >= 6);
        assert!(!tok.contains('0') && !tok.contains('.'));
        assert!(tok.starts_with("3y6"));
        assert_eq!(compute_x_syndication_token("not-a-number"), None);
    }

    #[test]
    fn formats_fxtwitter_syndication_and_bluesky_thread_payloads() {
        let fx = json!({
            "tweet": {
                "text": "Shipping pure-Rust social extraction.",
                "created_at": "Wed Dec 02 10:00:00 +0000 2026",
                "likes": 120,
                "retweets": 24,
                "replies": 9,
                "views": 4500,
                "author": { "name": "Zenko", "screen_name": "zenko_dev" },
                "quote": {
                    "text": "Original announcement",
                    "author": { "screen_name": "rustlang" }
                }
            }
        });
        let (title, md) = format_fxtwitter_json(&fx, "https://x.com/zenko_dev/status/123456").expect("fx");
        assert!(title.contains("@zenko_dev"));
        assert!(md.contains("Shipping pure-Rust social extraction."));
        assert!(md.contains("♥120"));
        assert!(md.contains("Quoted @rustlang"));

        let syn = json!({
            "text": "Fallback tweet body",
            "created_at": "2026-12-02T10:00:00.000Z",
            "favorite_count": 42,
            "conversation_count": 5,
            "user": { "name": "Alice", "screen_name": "alice" }
        });
        let (_, syn_md) = format_x_syndication_json(&syn, "https://x.com/alice/status/123456").expect("syn");
        assert!(syn_md.contains("Fallback tweet body"));
        assert!(syn_md.contains("♥42"));

        let bsky = json!({
            "thread": {
                "parent": {
                    "post": {
                        "uri": "at://did:plc:1/app.bsky.feed.post/parent1",
                        "author": { "handle": "bob.bsky.social" },
                        "record": { "text": "Parent post context" },
                        "likeCount": 12
                    }
                },
                "post": {
                    "uri": "at://did:plc:2/app.bsky.feed.post/focal1",
                    "author": { "handle": "alice.bsky.social", "displayName": "Alice" },
                    "record": { "text": "Main thread insight" },
                    "likeCount": 88,
                    "repostCount": 15,
                    "replyCount": 4,
                    "indexedAt": "2026-12-02T12:00:00Z"
                },
                "replies": [{
                    "post": {
                        "uri": "at://did:plc:3/app.bsky.feed.post/reply1",
                        "author": { "handle": "carol.bsky.social" },
                        "record": { "text": "Great point!" },
                        "likeCount": 19
                    }
                }]
            }
        });
        let (b_title, b_md) =
            format_bluesky_thread_json(&bsky, "https://bsky.app/profile/alice.bsky.social/post/focal1")
                .expect("bsky");
        assert!(b_title.contains("@alice.bsky.social"));
        assert!(b_md.contains("Thread Context"));
        assert!(b_md.contains("Parent post context"));
        assert!(b_md.contains("Main thread insight"));
        assert!(b_md.contains("Top Replies"));
        assert!(b_md.contains("Great point!"));
    }
}
