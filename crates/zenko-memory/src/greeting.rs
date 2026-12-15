use serde::{Deserialize, Serialize};
use zenko_core::{
    DEFAULT_SESSION_TITLE, LEGACY_DEFAULT_SESSION_TITLE, MEM_DOC_SOUL, MEM_DOC_USER,
    SESSION_CHANNEL_EPHEMERAL,
};

use crate::{SnapshotManager, SqliteStore};

const MAX_DISPLAY_NAME_CHARS: usize = 48;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaGreetingSnapshot {
    pub agent_name: String,
    pub persona_tagline: Option<String>,
    pub user_name: Option<String>,
    pub recent_project: Option<String>,
    pub recent_session_title: Option<String>,
    pub suggested_title: String,
    pub suggested_subtitle: String,
    pub mode: String,
    pub subtitle_variant: String,
    pub custom_title: Option<String>,
    pub custom_subtitle: Option<String>,
    pub allow_agent: bool,
}

pub fn clean_greeting_line(raw: &str, max_chars: usize) -> String {
    let collapsed: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == '`');
    let mut out = String::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx >= max_chars {
            break;
        }
        out.push(ch);
    }
    out.trim().to_string()
}

/// Deterministic extraction of display name from `USER.md` (zero regex).
fn extract_user_name_from_doc(doc: &str) -> Option<String> {
    const NAME_PREFIXES: &[&str] = &[
        "name:",
        "- name:",
        "* name:",
        "**name:**",
        "- **name:**",
        "user:",
        "- user:",
        "display name:",
        "call me:",
    ];
    for line in doc.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        for prefix in NAME_PREFIXES {
            if lower.starts_with(prefix) {
                let value = trimmed[prefix.len()..].trim();
                let clean = clean_greeting_line(value, MAX_DISPLAY_NAME_CHARS);
                if !clean.is_empty()
                    && !clean.eq_ignore_ascii_case("unknown")
                    && !clean.eq_ignore_ascii_case("user")
                    && !clean.starts_with('[')
                {
                    return Some(clean);
                }
            }
        }
    }
    None
}

/// Deterministic extraction of agent persona name & concise tagline from `SOUL.md`.
fn extract_persona_from_soul(doc: &str) -> (String, Option<String>) {
    let mut name = "Zenko".to_string();
    let mut tagline: Option<String> = None;

    for raw_line in doc.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("---") || line.starts_with("<!--") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("name:")
            || lower.starts_with("- name:")
            || lower.starts_with("**name:**")
        {
            if let Some((_, rest)) = line.split_once(':') {
                let candidate = clean_greeting_line(rest.trim_start_matches('*'), 32);
                if !candidate.is_empty() {
                    name = candidate;
                }
            }
            continue;
        }
        if line.starts_with('#') {
            let heading = clean_greeting_line(line.trim_start_matches('#'), 40);
            if !heading.is_empty()
                && !heading.eq_ignore_ascii_case("soul")
                && !heading.eq_ignore_ascii_case("persona")
                && !heading.eq_ignore_ascii_case("identity")
                && name == "Zenko"
            {
                if let Some((first, _)) = heading.split_once(" — ") {
                    let c = clean_greeting_line(first, 32);
                    if !c.is_empty() {
                        name = c;
                    }
                } else if heading.split_whitespace().count() <= 3 {
                    name = heading;
                }
            }
            continue;
        }
        if tagline.is_none() && !line.starts_with("```") {
            let stripped = line
                .trim_start_matches(|c| c == '-' || c == '*' || c == '>' || c == ' ')
                .trim();
            let candidate = clean_greeting_line(stripped, 110);
            if candidate.len() >= 14 {
                tagline = Some(candidate);
            }
        }
    }

    (name, tagline)
}

/// Derives a live, zero-LLM-cost persona & user-aware greeting from `SOUL.md`, `USER.md`,
/// active `UiProfile`, and recent SQLite projects/sessions.
pub fn derive_persona_greeting(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
) -> PersonaGreetingSnapshot {
    let profile = store.get_active_ui_profile().ok();
    let chat = profile
        .as_ref()
        .map(|p| p.config.components.chat_page.clone())
        .unwrap_or_default();

    let soul_doc = snapshots.read_doc(MEM_DOC_SOUL).unwrap_or_default();
    let user_doc = snapshots.read_doc(MEM_DOC_USER).unwrap_or_default();

    let (agent_name, persona_tagline) = extract_persona_from_soul(&soul_doc);
    let user_name = chat
        .empty_greeting_name
        .as_deref()
        .map(|s| clean_greeting_line(s, MAX_DISPLAY_NAME_CHARS))
        .filter(|s| !s.is_empty())
        .or_else(|| extract_user_name_from_doc(&user_doc));

    let recent_project = store
        .list_chat_projects()
        .ok()
        .and_then(|mut list| {
            list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            list.into_iter().next().map(|p| clean_greeting_line(&p.name, 42))
        })
        .filter(|s| !s.is_empty());

    let recent_session_title = store.list_sessions(8).ok().and_then(|list| {
        list.into_iter().find_map(|s| {
            if s.channel == SESSION_CHANNEL_EPHEMERAL || s.parent_session_id.is_some() {
                return None;
            }
            let t = s.title.trim();
            if t.is_empty()
                || t.eq_ignore_ascii_case(DEFAULT_SESSION_TITLE)
                || t.eq_ignore_ascii_case(LEGACY_DEFAULT_SESSION_TITLE)
            {
                return None;
            }
            Some(clean_greeting_line(t, 48))
        })
    });

    let suggested_title = match &user_name {
        Some(name) => format!("Ready when you are, {name}"),
        None => format!("What are we building with {agent_name}?"),
    };

    let suggested_subtitle = match (&recent_project, &recent_session_title, &persona_tagline) {
        (Some(proj), _, _) => {
            format!("{agent_name} is ready — pick up {proj} or start something new.")
        }
        (None, Some(topic), _) => {
            format!("{agent_name} is standing by — continue \"{topic}\" or explore a fresh task.")
        }
        (None, None, Some(tag)) => tag.clone(),
        (None, None, None) => {
            format!("Ask {agent_name} anything — code, debug, research, or orchestrate tasks.")
        }
    };

    PersonaGreetingSnapshot {
        agent_name,
        persona_tagline,
        user_name,
        recent_project,
        recent_session_title,
        suggested_title,
        suggested_subtitle,
        mode: chat.empty_greeting_mode,
        subtitle_variant: chat.empty_subtitle_variant,
        custom_title: chat.empty_greeting_title,
        custom_subtitle: chat.empty_greeting_subtitle,
        allow_agent: chat.empty_greeting_allow_agent,
    }
}
