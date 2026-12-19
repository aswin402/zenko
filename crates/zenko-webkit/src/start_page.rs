//! Zero-network 60/30/10 theme-matched `zenko://home` Start Page & Frecency Autocomplete
//! candidate generator for Zenko Browser (`zenko-webkit`).
//! Reads shared human + AI `browser_bookmarks.json`, `browser_history.json`, and
//! `browser_recipes.json` directly from `data_dir` with deterministic byte-level HTML escaping.

#![cfg(target_os = "linux")]

use std::collections::HashSet;
use std::path::Path;
use zenko_core::{
    BrowserBookmark, BrowserHistoryEntry, BrowserRecipe, BrowserThemeColors, ZBROWSER_APP_NAME,
    ZBROWSER_BOOKMARKS_FILENAME, ZBROWSER_HISTORY_FILENAME, ZBROWSER_RECIPES_FILENAME,
    ZBROWSER_SEARCH_BANGS, ZBROWSER_URL_AUTOCOMPLETE_MAX, find_browser_search_engine,
};

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn sanitize_css_token(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 48
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('<')
    {
        return fallback.to_string();
    }
    trimmed.to_string()
}

fn safe_http_href(url: &str) -> Option<&str> {
    let u = url.trim();
    match u.starts_with("https://") || u.starts_with("http://") {
        true => Some(u),
        false => None,
    }
}

fn extract_host_display(url: &str) -> String {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

fn load_bookmarks_file(data_dir: &Path) -> Vec<BrowserBookmark> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_BOOKMARKS_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserBookmark>>(&raw).unwrap_or_default()
}

fn load_history_file(data_dir: &Path) -> Vec<BrowserHistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_HISTORY_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserHistoryEntry>>(&raw).unwrap_or_default()
}

fn load_recipes_file(data_dir: &Path) -> Vec<BrowserRecipe> {
    let Ok(raw) = std::fs::read_to_string(data_dir.join(ZBROWSER_RECIPES_FILENAME)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BrowserRecipe>>(&raw).unwrap_or_default()
}

/// Frecency ranking score combining visit frequency (`visit_count`) with recency index decay
/// (history is stored newest-first, so lower index = more recent).
fn frecency_rank_history(mut list: Vec<BrowserHistoryEntry>) -> Vec<BrowserHistoryEntry> {
    let mut scored: Vec<(f64, BrowserHistoryEntry)> = list
        .drain(..)
        .enumerate()
        .map(|(idx, entry)| {
            let recency_weight = 1.0 / (1.0 + (idx as f64) * 0.15);
            let freq_weight = (entry.visit_count.max(1) as f64).ln_1p() + 1.0;
            (recency_weight * freq_weight, entry)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, e)| e).collect()
}

/// Collects deduplicated URL bar autocomplete suggestions ordered by priority:
/// 1. Bookmarks, 2. Frecency-ranked History, 3. Helium-style `!bang` shortcuts.
pub fn collect_url_autocomplete_entries(data_dir: &Path) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(ZBROWSER_URL_AUTOCOMPLETE_MAX);

    for bm in load_bookmarks_file(data_dir) {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        if let Some(u) = safe_http_href(&bm.url) {
            let key = u.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(u.to_string());
            }
        }
    }

    for h in frecency_rank_history(load_history_file(data_dir)) {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        if let Some(u) = safe_http_href(&h.url) {
            let key = u.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(u.to_string());
            }
        }
    }

    for bang in ZBROWSER_SEARCH_BANGS {
        if out.len() >= ZBROWSER_URL_AUTOCOMPLETE_MAX {
            break;
        }
        out.push(format!("!{} ", bang.tag));
    }
    out
}

/// Renders the zero-network 60/30/10 themed `zenko://home` Start Page HTML.
pub fn render_start_page_html(
    data_dir: &Path,
    theme: &BrowserThemeColors,
    search_engine_id: &str,
) -> String {
    let bg = sanitize_css_token(&theme.bg, "#0a0a0b");
    let surface = sanitize_css_token(&theme.surface, "#141417");
    let border = sanitize_css_token(&theme.border, "#26262b");
    let text = sanitize_css_token(&theme.text, "#f5f5f6");
    let muted = sanitize_css_token(&theme.muted, "#a1a1aa");
    let accent = sanitize_css_token(&theme.accent, "#ea5829");

    let eng = find_browser_search_engine(search_engine_id);
    let bookmarks = load_bookmarks_file(data_dir);
    let history = frecency_rank_history(load_history_file(data_dir));
    let recipes = load_recipes_file(data_dir);

    let bang_map_json = {
        let pairs: Vec<String> = ZBROWSER_SEARCH_BANGS
            .iter()
            .map(|b| {
                format!(
                    "{}:[{},{}]",
                    serde_json::to_string(b.tag).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(b.query_template).unwrap_or_else(|_| "\"\"".into()),
                    serde_json::to_string(b.home_url).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .collect();
        format!("{{{}}}", pairs.join(","))
    };

    let quick_bangs: &[(&str, &str)] = &[
        ("yt", "YouTube"),
        ("gh", "GitHub"),
        ("w", "Wikipedia"),
        ("rs", "Rust"),
        ("mdn", "MDN"),
        ("arxiv", "arXiv"),
    ];
    let mut bang_chips = String::new();
    for &(tag, label) in quick_bangs {
        bang_chips.push_str(&format!(
            "<button type=\"button\" class=\"chip\" data-bang=\"!{t} \">!{t} <span>{l}</span></button>",
            t = escape_html(tag),
            l = escape_html(label),
        ));
    }

    let mut bm_cards = String::new();
    for bm in bookmarks.iter().take(12) {
        if let Some(href) = safe_http_href(&bm.url) {
            let title = if bm.title.trim().is_empty() {
                extract_host_display(href)
            } else {
                bm.title.trim().to_string()
            };
            bm_cards.push_str(&format!(
                "<a class=\"card\" href=\"{href}\"><div class=\"card-t\">{t}</div><div class=\"card-h\">{h}</div></a>",
                href = escape_html(href),
                t = escape_html(&title),
                h = escape_html(&extract_host_display(href)),
            ));
        }
    }

    let mut hist_rows = String::new();
    for item in history.iter().take(8) {
        if let Some(href) = safe_http_href(&item.url) {
            let title = if item.title.trim().is_empty() {
                extract_host_display(href)
            } else {
                item.title.trim().to_string()
            };
            hist_rows.push_str(&format!(
                "<a class=\"row\" href=\"{href}\"><span class=\"row-t\">{t}</span><span class=\"row-m\">{h} · {n}×</span></a>",
                href = escape_html(href),
                t = escape_html(&title),
                h = escape_html(&extract_host_display(href)),
                n = item.visit_count.max(1),
            ));
        }
    }

    let mut recipe_chips = String::new();
    for r in recipes.iter().take(6) {
        recipe_chips.push_str(&format!(
            "<div class=\"recipe\"><strong>{}</strong> <span>{} step(s)</span></div>",
            escape_html(&r.name),
            r.steps.len(),
        ));
    }

    let bm_section = match bm_cards.is_empty() {
        true => "<div class=\"empty\">Press <code>Ctrl+D</code> on any page to pin a bookmark here.</div>".to_string(),
        false => format!("<div class=\"grid\">{bm_cards}</div>"),
    };
    let hist_section = match hist_rows.is_empty() {
        true => String::new(),
        false => format!("<section><h2>Frequent &amp; Recent</h2><div class=\"list\">{hist_rows}</div></section>"),
    };
    let recipe_section = match recipe_chips.is_empty() {
        true => String::new(),
        false => format!("<section><h2>Saved 0-Token Recipes</h2><div class=\"recipes\">{recipe_chips}</div></section>"),
    };

    let default_tpl_json =
        serde_json::to_string(eng.query_template).unwrap_or_else(|_| "\"https://duckduckgo.com/?q={query}\"".into());

    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>{app_name}</title>
<style>
:root {{ --bg:{bg}; --surface:{surface}; --border:{border}; --text:{text}; --muted:{muted}; --accent:{accent}; }}
* {{ box-sizing:border-box; margin:0; padding:0; }}
html,body {{ min-height:100%; background:var(--bg); color:var(--text); font:14px/1.5 -apple-system,BlinkMacSystemFont,"Inter","Segoe UI",sans-serif; }}
.wrap {{ max-width:760px; margin:0 auto; padding:56px 24px 48px; }}
.brand {{ display:flex; align-items:center; gap:10px; margin-bottom:20px; }}
.dot {{ width:10px; height:10px; border-radius:999px; background:var(--accent); }}
h1 {{ font-size:18px; font-weight:600; letter-spacing:-0.01em; }}
.eng {{ margin-left:auto; font-size:12px; color:var(--muted); }}
.search {{ display:flex; gap:8px; background:var(--surface); border:1px solid var(--border); border-radius:12px; padding:6px 8px; transition:border-color .15s; }}
.search:focus-within {{ border-color:var(--accent); }}
.search input {{ flex:1; background:transparent; border:0; outline:0; color:var(--text); font-size:14px; padding:6px 8px; }}
.search button[type=submit] {{ background:var(--accent); color:#fff; border:0; border-radius:8px; padding:6px 14px; font-size:13px; font-weight:500; cursor:pointer; }}
.chips {{ display:flex; flex-wrap:wrap; gap:6px; margin-top:10px; }}
.chip {{ background:var(--surface); border:1px solid var(--border); color:var(--text); border-radius:999px; padding:3px 10px; font-size:12px; cursor:pointer; }}
.chip span {{ color:var(--muted); margin-left:4px; }}
.chip:hover {{ border-color:var(--accent); }}
section {{ margin-top:28px; }}
h2 {{ font-size:11px; text-transform:uppercase; letter-spacing:.08em; color:var(--muted); margin-bottom:10px; font-weight:600; }}
.grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(168px,1fr)); gap:8px; }}
.card {{ display:block; background:var(--surface); border:1px solid var(--border); border-radius:10px; padding:10px 12px; text-decoration:none; color:var(--text); transition:border-color .15s; }}
.card:hover {{ border-color:var(--accent); }}
.card-t {{ font-size:13px; font-weight:500; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
.card-h {{ font-size:11px; color:var(--muted); margin-top:2px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
.list {{ display:flex; flex-direction:column; border:1px solid var(--border); border-radius:10px; overflow:hidden; background:var(--surface); }}
.row {{ display:flex; justify-content:space-between; gap:12px; padding:9px 12px; text-decoration:none; color:var(--text); border-bottom:1px solid var(--border); }}
.row:last-child {{ border-bottom:0; }}
.row:hover {{ background:rgba(255,255,255,0.03); color:var(--accent); }}
.row-t {{ font-size:13px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
.row-m {{ font-size:11px; color:var(--muted); flex-shrink:0; }}
.recipes {{ display:flex; flex-wrap:wrap; gap:8px; }}
.recipe {{ background:var(--surface); border:1px solid var(--border); border-radius:8px; padding:6px 10px; font-size:12px; }}
.recipe span {{ color:var(--muted); margin-left:6px; }}
.empty {{ font-size:12px; color:var(--muted); padding:14px 12px; background:var(--surface); border:1px dashed var(--border); border-radius:10px; }}
code {{ font-family:ui-monospace,SFMono-Regular,Menlo,monospace; color:var(--text); }}
.hints {{ margin-top:30px; font-size:11px; color:var(--muted); display:flex; flex-wrap:wrap; gap:12px; }}
</style>
</head>
<body>
<main class="wrap">
  <div class="brand">
    <span class="dot"></span>
    <h1>{app_name}</h1>
    <span class="eng">Search: {eng_label}</span>
  </div>
  <form class="search" id="sf">
    <input id="q" type="text" autofocus autocomplete="off" placeholder="Search with {eng_label}, enter a URL, or use !yt !gh !w !rs..." />
    <button type="submit">Go</button>
  </form>
  <div class="chips">{bang_chips}</div>
  <section>
    <h2>Bookmarks</h2>
    {bm_section}
  </section>
  {hist_section}
  {recipe_section}
  <div class="hints">
    <span><code>Ctrl+L</code> Address</span>
    <span><code>Ctrl+F</code> Find</span>
    <span><code>Ctrl+T</code> New Tab</span>
    <span><code>Ctrl+Shift+T</code> Reopen Tab</span>
    <span><code>Ctrl+D</code> Bookmark</span>
    <span><code>F12</code> DevTools</span>
  </div>
</main>
<script>
const DEFAULT_TPL = {default_tpl_json};
const BANGS = {bang_map_json};
const q = document.getElementById('q');
document.querySelectorAll('.chip').forEach(btn => {{
  btn.addEventListener('click', () => {{ q.value = btn.dataset.bang + q.value.trimStart(); q.focus(); }});
}});
document.getElementById('sf').addEventListener('submit', (e) => {{
  e.preventDefault();
  const raw = (q.value || '').trim();
  if (!raw) return;
  const parts = raw.split(/\s+/);
  if (parts[0].startsWith('!') && parts[0].length > 1) {{
    const b = BANGS[parts[0].slice(1).toLowerCase()];
    if (b) {{
      const rest = parts.slice(1).join(' ');
      location.href = rest ? b[0].replace('{{query}}', encodeURIComponent(rest)) : b[1];
      return;
    }}
  }}
  if (parts.length >= 2 && parts[parts.length - 1].startsWith('!')) {{
    const b = BANGS[parts[parts.length - 1].slice(1).toLowerCase()];
    if (b) {{
      const rest = parts.slice(0, -1).join(' ');
      location.href = rest ? b[0].replace('{{query}}', encodeURIComponent(rest)) : b[1];
      return;
    }}
  }}
  if (/^https?:\/\//i.test(raw)) {{ location.href = raw; return; }}
  if (!/\s/.test(raw) && (raw.startsWith('localhost') || raw.startsWith('127.') || /\.[a-z]{{2,}}($|[/:?#])/i.test(raw))) {{
    location.href = (raw.startsWith('localhost') || raw.startsWith('127.') ? 'http://' : 'https://') + raw;
    return;
  }}
  location.href = DEFAULT_TPL.replace('{{query}}', encodeURIComponent(raw));
}});
</script>
</body>
</html>"#,
        app_name = escape_html(ZBROWSER_APP_NAME),
        eng_label = escape_html(eng.label),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_page_inherits_theme_escapes_xss_and_ranks_frecency() {
        let tmp = std::env::temp_dir().join(format!("zenko_startpage_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(&tmp);
        let bms = vec![BrowserBookmark {
            id: "bm_1".into(),
            url: "https://github.com/aswin402/zenko".into(),
            title: "<script>alert(1)</script>Zenko".into(),
            folder: String::new(),
            tags: Vec::new(),
            created_at: "2026-12-20T00:00:00Z".into(),
        }];
        let _ = std::fs::write(
            tmp.join(ZBROWSER_BOOKMARKS_FILENAME),
            serde_json::to_vec(&bms).unwrap(),
        );
        let hist = vec![
            BrowserHistoryEntry {
                url: "https://docs.rs/tokio".into(),
                title: "Tokio Docs".into(),
                visited_at: "2026-12-20T00:00:00Z".into(),
                visit_count: 1,
            },
            BrowserHistoryEntry {
                url: "https://youtube.com/".into(),
                title: "YouTube".into(),
                visited_at: "2026-12-19T00:00:00Z".into(),
                visit_count: 25,
            },
        ];
        let _ = std::fs::write(
            tmp.join(ZBROWSER_HISTORY_FILENAME),
            serde_json::to_vec(&hist).unwrap(),
        );

        let mut theme = BrowserThemeColors::default();
        theme.bg = "#101216".into();
        theme.accent = "#ea5829".into();
        let html = render_start_page_html(&tmp, &theme, "brave");
        assert!(html.contains("--bg:#101216"));
        assert!(html.contains("--accent:#ea5829"));
        assert!(html.contains("Brave Search"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;Zenko"));
        assert!(!html.contains("<script>alert(1)</script>"));

        let ac = collect_url_autocomplete_entries(&tmp);
        assert_eq!(ac[0], "https://github.com/aswin402/zenko");
        assert_eq!(ac[1], "https://youtube.com/");
        assert!(ac.iter().any(|s| s == "!yt "));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
