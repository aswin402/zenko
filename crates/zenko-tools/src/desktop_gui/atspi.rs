//! Pure-Rust Accessibility Tree (AT-SPI2 over D-Bus via `zbus`, zero `libatspi` C binding)
//! for inspecting, fingerprinting, diffing, and semantically actuating live native desktop apps.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use zenko_browser::axtree::fingerprint_text;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopBBox {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl DesktopBBox {
    pub fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0 && self.width < 16_384 && self.height < 16_384
    }

    pub fn center(self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopWindowInfo {
    pub app_name: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_path: Option<String>,
    #[serde(default)]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<DesktopBBox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopNode {
    pub ref_id: String,
    pub app_name: String,
    pub role: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
    pub bbox: DesktopBBox,
    pub depth: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bus_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub object_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopTreeSnapshot {
    pub captured_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_filter: Option<String>,
    pub windows: Vec<DesktopWindowInfo>,
    pub nodes: Vec<DesktopNode>,
    pub fingerprint: u64,
    pub backend: String,
}

#[derive(Debug, Clone)]
pub struct AtspiActionOutcome {
    pub handled: bool,
    pub detail: String,
}

/// Interactive or high-signal AT-SPI2 roles surfaced in the compressed `[dN]` tree.
const INTERACTIVE_ATSPI_ROLES: &[&str] = &[
    "push button",
    "toggle button",
    "radio button",
    "check box",
    "menu item",
    "check menu item",
    "radio menu item",
    "menu",
    "combo box",
    "text",
    "entry",
    "password text",
    "spin button",
    "slider",
    "page tab",
    "link",
    "list item",
    "tree item",
    "table cell",
    "icon",
    "switch",
    "push-button",
    "toggle-button",
    "check-box",
    "radio-button",
    "menu-item",
    "combo-box",
    "page-tab",
    "list-item",
    "tree-item",
    "table-cell",
];

/// Non-interactive semantic context roles included only when they carry non-empty visible text.
const CONTEXT_ATSPI_ROLES: &[&str] = &["heading", "label", "status bar", "alert", "dialog"];

fn is_role_surfaceable(role: &str, name: &str, has_actions: bool) -> bool {
    let lower = role.trim().to_ascii_lowercase();
    if INTERACTIVE_ATSPI_ROLES.contains(&lower.as_str()) || has_actions {
        return true;
    }
    !name.trim().is_empty() && CONTEXT_ATSPI_ROLES.contains(&lower.as_str())
}

/// Formats a `DesktopTreeSnapshot` into a compact, token-efficient accessibility tree listing.
pub fn format_desktop_tree(snapshot: &DesktopTreeSnapshot, max_chars: usize) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Desktop Accessibility Tree [backend={}, windows={}, nodes={}, fp={:016x}]\n",
        snapshot.backend,
        snapshot.windows.len(),
        snapshot.nodes.len(),
        snapshot.fingerprint
    ));
    if !snapshot.windows.is_empty() {
        out.push_str("Windows:\n");
        for win in snapshot.windows.iter().take(16) {
            let active_mark = match win.active {
                true => " *active*",
                false => "",
            };
            out.push_str(&format!(
                "  - {}: \"{}\" {}\n",
                win.app_name, win.title, active_mark
            ));
        }
    }
    if snapshot.nodes.is_empty() {
        out.push_str("(no interactive accessibility nodes discovered — use `screenshot` or focus target app)\n");
        return out;
    }
    out.push_str("Elements:\n");
    for node in &snapshot.nodes {
        let mut line = format!("[{}] {} \"{}\"", node.ref_id, node.role, node.name);
        if let Some(ref val) = node.value {
            line.push_str(&format!(" val=\"{val}\""));
        }
        if !node.states.is_empty() {
            line.push_str(&format!(" ({})", node.states.join(",")));
        }
        if node.bbox.is_valid() {
            line.push_str(&format!(
                " @({},{},{}x{})",
                node.bbox.x, node.bbox.y, node.bbox.width, node.bbox.height
            ));
        }
        if !node.actions.is_empty() {
            line.push_str(&format!(" acts=[{}]", node.actions.join(",")));
        }
        line.push('\n');
        if out.len() + line.len() > max_chars {
            out.push_str("... [truncated]\n");
            break;
        }
        out.push_str(&line);
    }
    out
}

/// Computes a deterministic structural diff between two `DesktopTreeSnapshot`s.
pub fn diff_desktop_trees(before: &DesktopTreeSnapshot, after: &DesktopTreeSnapshot) -> String {
    let key_of = |n: &DesktopNode| {
        format!(
            "{} | {} | {} | val={}",
            n.app_name,
            n.role,
            n.name,
            n.value.as_deref().unwrap_or("")
        )
    };
    let set_before: BTreeSet<String> = before.nodes.iter().map(key_of).collect();
    let set_after: BTreeSet<String> = after.nodes.iter().map(key_of).collect();
    let added: Vec<&String> = set_after.difference(&set_before).collect();
    let removed: Vec<&String> = set_before.difference(&set_after).collect();
    if added.is_empty() && removed.is_empty() {
        return format!(
            "Tree unchanged (fingerprint {:016x}, {} nodes).",
            after.fingerprint,
            after.nodes.len()
        );
    }
    let mut out = format!(
        "Tree delta: +{} added, -{} removed (fp {:016x} -> {:016x})\n",
        added.len(),
        removed.len(),
        before.fingerprint,
        after.fingerprint
    );
    for item in added.iter().take(20) {
        out.push_str(&format!("  + {item}\n"));
    }
    for item in removed.iter().take(20) {
        out.push_str(&format!("  - {item}\n"));
    }
    out
}

/// Resolves a `[dN]` ref or semantic `(label, role)` target inside the cached snapshot.
pub fn resolve_node_target<'a>(
    snapshot: &'a DesktopTreeSnapshot,
    ref_id: Option<&str>,
    label: Option<&str>,
    role: Option<&str>,
    exact: bool,
) -> Option<&'a DesktopNode> {
    if let Some(raw_ref) = ref_id {
        let norm = raw_ref
            .trim()
            .trim_start_matches('@')
            .trim_matches(|c| c == '[' || c == ']')
            .to_ascii_lowercase();
        if let Some(found) = snapshot
            .nodes
            .iter()
            .find(|n| n.ref_id.eq_ignore_ascii_case(&norm))
        {
            return Some(found);
        }
    }
    let role_lc = role.map(|r| r.trim().to_ascii_lowercase());
    let label_lc = label.map(|l| l.trim().to_ascii_lowercase());
    if role_lc.is_none() && label_lc.is_none() {
        return None;
    }
    snapshot.nodes.iter().find(|n| {
        let role_ok = match &role_lc {
            Some(r) if !r.is_empty() => n.role.to_ascii_lowercase().contains(r.as_str()),
            _ => true,
        };
        let name_lc = n.name.to_ascii_lowercase();
        let desc_lc = n.description.to_ascii_lowercase();
        let label_ok = match &label_lc {
            Some(l) if !l.is_empty() => match exact {
                true => name_lc == *l || desc_lc == *l,
                false => name_lc.contains(l.as_str()) || desc_lc.contains(l.as_str()),
            },
            _ => true,
        };
        role_ok && label_ok
    })
}

pub fn build_tree_fingerprint(windows: &[DesktopWindowInfo], nodes: &[DesktopNode]) -> u64 {
    let mut raw = String::new();
    for w in windows {
        raw.push_str(&w.app_name);
        raw.push('|');
        raw.push_str(&w.title);
        raw.push('\n');
    }
    for n in nodes {
        raw.push_str(&n.role);
        raw.push('|');
        raw.push_str(&n.name);
        if let Some(ref v) = n.value {
            raw.push('=');
            raw.push_str(v);
        }
        raw.push('\n');
    }
    fingerprint_text(&raw)
}

pub fn empty_snapshot(app_filter: Option<String>, backend: &str) -> DesktopTreeSnapshot {
    DesktopTreeSnapshot {
        captured_at: Utc::now().to_rfc3339(),
        app_filter,
        windows: Vec::new(),
        nodes: Vec::new(),
        fingerprint: 0,
        backend: backend.to_string(),
    }
}

// ─── Linux Pure-Rust AT-SPI2 over D-Bus (`zbus`) ─────────────────────────────

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::collections::VecDeque;
    use std::time::Duration;
    use zbus::zvariant::OwnedObjectPath;
    use zbus::{Connection, Proxy};
    use zenko_core::{
        DESKTOP_GUI_AT_SPI_ACCESSIBLE_IFACE, DESKTOP_GUI_AT_SPI_ACTION_IFACE,
        DESKTOP_GUI_AT_SPI_BUS_IFACE, DESKTOP_GUI_AT_SPI_BUS_NAME, DESKTOP_GUI_AT_SPI_BUS_PATH,
        DESKTOP_GUI_AT_SPI_COMPONENT_IFACE, DESKTOP_GUI_AT_SPI_EDITABLE_TEXT_IFACE,
        DESKTOP_GUI_AT_SPI_REGISTRY_NAME, DESKTOP_GUI_AT_SPI_ROOT_PATH,
        DESKTOP_GUI_AT_SPI_VALUE_IFACE, DESKTOP_GUI_DBUS_TIMEOUT_SECS, DESKTOP_GUI_MAX_NODES,
        DESKTOP_GUI_MAX_TREE_DEPTH,
    };

    /// Declarative AT-SPI2 state bit positions -> concise semantic labels.
    const ATSPI_STATE_BITS: &[(usize, &str)] = &[
        (1, "active"),
        (4, "checked"),
        (6, "editable"),
        (7, "enabled"),
        (9, "expanded"),
        (10, "focusable"),
        (11, "focused"),
        (18, "pressed"),
        (21, "selected"),
        (23, "showing"),
        (28, "visible"),
    ];

    const ATSPI_BIT_ACTIVE: usize = 1;
    const ATSPI_BIT_SHOWING: usize = 23;
    const ATSPI_BIT_VISIBLE: usize = 28;

    fn has_state_bit(words: &[u32], bit: usize) -> bool {
        let word_idx = bit / 32;
        let bit_idx = bit % 32;
        words
            .get(word_idx)
            .is_some_and(|w| (w & (1u32 << bit_idx)) != 0)
    }

    fn decode_states(words: &[u32]) -> Vec<String> {
        let mut out = Vec::new();
        for &(bit, label) in ATSPI_STATE_BITS {
            if has_state_bit(words, bit) && !matches!(label, "enabled" | "showing" | "visible") {
                out.push(label.to_string());
            }
        }
        out
    }

    async fn connect_atspi_bus() -> std::result::Result<Connection, String> {
        let timeout = Duration::from_secs(DESKTOP_GUI_DBUS_TIMEOUT_SECS);
        tokio::time::timeout(timeout, async {
            let session = Connection::session()
                .await
                .map_err(|e| format!("session D-Bus unavailable: {e}"))?;
            let bus_proxy = Proxy::new(
                &session,
                DESKTOP_GUI_AT_SPI_BUS_NAME,
                DESKTOP_GUI_AT_SPI_BUS_PATH,
                DESKTOP_GUI_AT_SPI_BUS_IFACE,
            )
            .await
            .map_err(|e| format!("org.a11y.Bus proxy failed: {e}"))?;
            let address: String = bus_proxy
                .call("GetAddress", &())
                .await
                .map_err(|e| format!("org.a11y.Bus.GetAddress failed: {e}"))?;
            let trimmed = address.trim();
            if trimmed.is_empty() {
                return Err("AT-SPI2 accessibility bus returned an empty socket address".into());
            }
            zbus::connection::Builder::address(trimmed)
                .map_err(|e| format!("invalid AT-SPI2 bus address: {e}"))?
                .build()
                .await
                .map_err(|e| format!("AT-SPI2 connection failed: {e}"))
        })
        .await
        .map_err(|_| "timed out connecting to AT-SPI2 D-Bus".to_string())?
    }

    pub async fn probe_atspi() -> bool {
        connect_atspi_bus().await.is_ok()
    }

    async fn fetch_child_ref(
        conn: &Connection,
        bus: &str,
        path: &str,
        index: i32,
    ) -> Option<(String, String)> {
        let proxy = Proxy::new(conn, bus, path, DESKTOP_GUI_AT_SPI_ACCESSIBLE_IFACE)
            .await
            .ok()?;
        let (child_bus, child_path): (String, OwnedObjectPath) =
            tokio::time::timeout(Duration::from_millis(400), proxy.call("GetChildAtIndex", &(index,)))
                .await
                .ok()?
                .ok()?;
        if child_bus.is_empty() || child_path.as_str() == "/org/a11y/atspi/null" {
            return None;
        }
        Some((child_bus, child_path.to_string()))
    }

    async fn read_accessible_basics(
        conn: &Connection,
        bus: &str,
        path: &str,
    ) -> Option<(String, String, String, i32, Vec<u32>)> {
        let proxy = Proxy::new(conn, bus, path, DESKTOP_GUI_AT_SPI_ACCESSIBLE_IFACE)
            .await
            .ok()?;
        let name: String = tokio::time::timeout(Duration::from_millis(300), proxy.get_property("Name"))
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_default();
        let desc: String =
            tokio::time::timeout(Duration::from_millis(300), proxy.get_property("Description"))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default();
        let child_count: i32 =
            tokio::time::timeout(Duration::from_millis(300), proxy.get_property("ChildCount"))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(0);
        let role: String =
            tokio::time::timeout(Duration::from_millis(300), proxy.call("GetRoleName", &()))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default();
        let states: Vec<u32> =
            tokio::time::timeout(Duration::from_millis(300), proxy.call("GetState", &()))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default();
        Some((name, desc, role, child_count, states))
    }

    async fn read_extents(conn: &Connection, bus: &str, path: &str) -> DesktopBBox {
        let Ok(proxy) = Proxy::new(conn, bus, path, DESKTOP_GUI_AT_SPI_COMPONENT_IFACE).await else {
            return DesktopBBox::default();
        };
        let res: Option<(i32, i32, i32, i32)> = tokio::time::timeout(
            Duration::from_millis(250),
            proxy.call("GetExtents", &(0u32,)),
        )
        .await
        .ok()
        .and_then(|r| r.ok());
        match res {
            Some((x, y, width, height)) => DesktopBBox {
                x,
                y,
                width,
                height,
            },
            None => DesktopBBox::default(),
        }
    }

    async fn read_action_names(conn: &Connection, bus: &str, path: &str) -> Vec<String> {
        let Ok(proxy) = Proxy::new(conn, bus, path, DESKTOP_GUI_AT_SPI_ACTION_IFACE).await else {
            return Vec::new();
        };
        let res: Option<Vec<(String, String, String)>> =
            tokio::time::timeout(Duration::from_millis(200), proxy.call("GetActions", &()))
                .await
                .ok()
                .and_then(|r| r.ok());
        res.unwrap_or_default()
            .into_iter()
            .map(|(name, _, _)| name)
            .filter(|n| !n.trim().is_empty())
            .take(4)
            .collect()
    }

    async fn read_value_opt(conn: &Connection, bus: &str, path: &str) -> Option<String> {
        let proxy = Proxy::new(conn, bus, path, DESKTOP_GUI_AT_SPI_VALUE_IFACE)
            .await
            .ok()?;
        let val: f64 =
            tokio::time::timeout(Duration::from_millis(180), proxy.get_property("CurrentValue"))
                .await
                .ok()?
                .ok()?;
        Some(format!("{val:.2}"))
    }

    pub async fn list_windows_atspi() -> std::result::Result<Vec<DesktopWindowInfo>, String> {
        let conn = connect_atspi_bus().await?;
        let Some((_, _, _, app_count, _)) = read_accessible_basics(
            &conn,
            DESKTOP_GUI_AT_SPI_REGISTRY_NAME,
            DESKTOP_GUI_AT_SPI_ROOT_PATH,
        )
        .await
        else {
            return Ok(Vec::new());
        };
        let mut windows = Vec::new();
        for ai in 0..app_count.min(48) {
            let Some((app_bus, app_path)) = fetch_child_ref(
                &conn,
                DESKTOP_GUI_AT_SPI_REGISTRY_NAME,
                DESKTOP_GUI_AT_SPI_ROOT_PATH,
                ai,
            )
            .await
            else {
                continue;
            };
            let Some((app_name, _, _, win_count, _)) =
                read_accessible_basics(&conn, &app_bus, &app_path).await
            else {
                continue;
            };
            for wi in 0..win_count.min(16) {
                let Some((w_bus, w_path)) = fetch_child_ref(&conn, &app_bus, &app_path, wi).await
                else {
                    continue;
                };
                let Some((w_name, _, _, _, states)) =
                    read_accessible_basics(&conn, &w_bus, &w_path).await
                else {
                    continue;
                };
                let bbox = read_extents(&conn, &w_bus, &w_path).await;
                let active = has_state_bit(&states, ATSPI_BIT_ACTIVE);
                windows.push(DesktopWindowInfo {
                    app_name: app_name.clone(),
                    title: w_name,
                    pid: None,
                    bus_name: Some(w_bus),
                    object_path: Some(w_path),
                    active,
                    bbox: bbox.is_valid().then_some(bbox),
                });
            }
        }
        Ok(windows)
    }

    pub async fn capture_tree_atspi(
        app_filter: Option<&str>,
        max_nodes: usize,
    ) -> std::result::Result<DesktopTreeSnapshot, String> {
        let conn = connect_atspi_bus().await?;
        let windows = list_windows_atspi().await?;
        let filter_lc = app_filter.map(|s| s.trim().to_ascii_lowercase());
        let cap = max_nodes.clamp(16, DESKTOP_GUI_MAX_NODES);

        let mut target_roots: Vec<&DesktopWindowInfo> = match &filter_lc {
            Some(f) if !f.is_empty() => windows
                .iter()
                .filter(|w| {
                    w.app_name.to_ascii_lowercase().contains(f.as_str())
                        || w.title.to_ascii_lowercase().contains(f.as_str())
                })
                .collect(),
            _ => {
                let actives: Vec<&DesktopWindowInfo> =
                    windows.iter().filter(|w| w.active).collect();
                match actives.is_empty() {
                    true => windows.iter().take(4).collect(),
                    false => actives,
                }
            }
        };
        if target_roots.is_empty() {
            target_roots = windows.iter().take(3).collect();
        }

        let mut queue: VecDeque<(String, String, String, usize)> = VecDeque::new();
        for win in target_roots {
            if let (Some(bus), Some(path)) = (&win.bus_name, &win.object_path) {
                queue.push_back((win.app_name.clone(), bus.clone(), path.clone(), 0));
            }
        }

        let mut nodes = Vec::new();
        let mut visited = 0usize;
        let max_visits = cap.saturating_mul(6).max(240);

        while let Some((app_name, bus, path, depth)) = queue.pop_front() {
            if nodes.len() >= cap || visited >= max_visits {
                break;
            }
            visited += 1;
            let Some((name, desc, role, child_count, states)) =
                read_accessible_basics(&conn, &bus, &path).await
            else {
                continue;
            };
            let is_showing =
                depth == 0 || has_state_bit(&states, ATSPI_BIT_SHOWING) || has_state_bit(&states, ATSPI_BIT_VISIBLE);
            if !is_showing {
                continue;
            }

            let actions = match depth > 0 {
                true => read_action_names(&conn, &bus, &path).await,
                false => Vec::new(),
            };
            if depth > 0 && is_role_surfaceable(&role, &name, !actions.is_empty()) {
                let bbox = read_extents(&conn, &bus, &path).await;
                let value = match role.eq_ignore_ascii_case("slider")
                    || role.eq_ignore_ascii_case("spin button")
                {
                    true => read_value_opt(&conn, &bus, &path).await,
                    false => None,
                };
                let ref_id = format!("d{}", nodes.len() + 1);
                nodes.push(DesktopNode {
                    ref_id,
                    app_name: app_name.clone(),
                    role,
                    name: name.trim().to_string(),
                    description: desc.trim().to_string(),
                    value,
                    states: decode_states(&states),
                    actions,
                    bbox,
                    depth,
                    bus_name: bus.clone(),
                    object_path: path.clone(),
                });
            }

            if depth < DESKTOP_GUI_MAX_TREE_DEPTH && child_count > 0 {
                for ci in 0..child_count.min(64) {
                    if let Some((cb, cp)) = fetch_child_ref(&conn, &bus, &path, ci).await {
                        queue.push_back((app_name.clone(), cb, cp, depth + 1));
                    }
                }
            }
        }

        let fingerprint = build_tree_fingerprint(&windows, &nodes);
        Ok(DesktopTreeSnapshot {
            captured_at: Utc::now().to_rfc3339(),
            app_filter: app_filter.map(String::from),
            windows,
            nodes,
            fingerprint,
            backend: "atspi2-dbus".into(),
        })
    }

    pub async fn semantic_click_atspi(node: &DesktopNode) -> AtspiActionOutcome {
        if node.bus_name.is_empty() || node.object_path.is_empty() {
            return AtspiActionOutcome {
                handled: false,
                detail: "node has no AT-SPI2 D-Bus address".into(),
            };
        }
        let Ok(conn) = connect_atspi_bus().await else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 bus unreachable".into(),
            };
        };
        let Ok(proxy) = Proxy::new(
            &conn,
            node.bus_name.as_str(),
            node.object_path.as_str(),
            DESKTOP_GUI_AT_SPI_ACTION_IFACE,
        )
        .await
        else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 Action interface unavailable".into(),
            };
        };
        let ok: bool = tokio::time::timeout(
            Duration::from_secs(DESKTOP_GUI_DBUS_TIMEOUT_SECS),
            proxy.call("DoAction", &(0i32,)),
        )
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false);
        AtspiActionOutcome {
            handled: ok,
            detail: match ok {
                true => format!("AT-SPI2 Action.DoAction(0) succeeded on [{}]", node.ref_id),
                false => format!("AT-SPI2 Action.DoAction(0) declined on [{}]", node.ref_id),
            },
        }
    }

    pub async fn semantic_set_text_atspi(node: &DesktopNode, text: &str, clear: bool) -> AtspiActionOutcome {
        if node.bus_name.is_empty() || node.object_path.is_empty() {
            return AtspiActionOutcome {
                handled: false,
                detail: "node has no AT-SPI2 D-Bus address".into(),
            };
        }
        let Ok(conn) = connect_atspi_bus().await else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 bus unreachable".into(),
            };
        };
        let Ok(proxy) = Proxy::new(
            &conn,
            node.bus_name.as_str(),
            node.object_path.as_str(),
            DESKTOP_GUI_AT_SPI_EDITABLE_TEXT_IFACE,
        )
        .await
        else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 EditableText interface unavailable".into(),
            };
        };
        let ok: bool = match clear {
            true => tokio::time::timeout(
                Duration::from_secs(DESKTOP_GUI_DBUS_TIMEOUT_SECS),
                proxy.call("SetTextContents", &(text,)),
            )
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(false),
            false => tokio::time::timeout(
                Duration::from_secs(DESKTOP_GUI_DBUS_TIMEOUT_SECS),
                proxy.call("InsertText", &(0i32, text, text.chars().count() as i32)),
            )
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(false),
        };
        AtspiActionOutcome {
            handled: ok,
            detail: match ok {
                true => format!("AT-SPI2 EditableText updated [{}]", node.ref_id),
                false => format!("AT-SPI2 EditableText declined on [{}]", node.ref_id),
            },
        }
    }

    pub async fn semantic_focus_atspi(node: &DesktopNode) -> AtspiActionOutcome {
        if node.bus_name.is_empty() || node.object_path.is_empty() {
            return AtspiActionOutcome {
                handled: false,
                detail: "node has no AT-SPI2 D-Bus address".into(),
            };
        }
        let Ok(conn) = connect_atspi_bus().await else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 bus unreachable".into(),
            };
        };
        let Ok(proxy) = Proxy::new(
            &conn,
            node.bus_name.as_str(),
            node.object_path.as_str(),
            DESKTOP_GUI_AT_SPI_COMPONENT_IFACE,
        )
        .await
        else {
            return AtspiActionOutcome {
                handled: false,
                detail: "AT-SPI2 Component interface unavailable".into(),
            };
        };
        let ok: bool = tokio::time::timeout(
            Duration::from_secs(DESKTOP_GUI_DBUS_TIMEOUT_SECS),
            proxy.call("GrabFocus", &()),
        )
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false);
        AtspiActionOutcome {
            handled: ok,
            detail: match ok {
                true => format!("AT-SPI2 Component.GrabFocus succeeded on [{}]", node.ref_id),
                false => format!("AT-SPI2 Component.GrabFocus declined on [{}]", node.ref_id),
            },
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::*;

    pub async fn probe_atspi() -> bool {
        false
    }

    pub async fn list_windows_atspi() -> std::result::Result<Vec<DesktopWindowInfo>, String> {
        Err("AT-SPI2 is only available on Linux".into())
    }

    pub async fn capture_tree_atspi(
        _app_filter: Option<&str>,
        _max_nodes: usize,
    ) -> std::result::Result<DesktopTreeSnapshot, String> {
        Err("AT-SPI2 is only available on Linux".into())
    }

    pub async fn semantic_click_atspi(_node: &DesktopNode) -> AtspiActionOutcome {
        AtspiActionOutcome {
            handled: false,
            detail: "AT-SPI2 unavailable on this OS".into(),
        }
    }

    pub async fn semantic_set_text_atspi(
        _node: &DesktopNode,
        _text: &str,
        _clear: bool,
    ) -> AtspiActionOutcome {
        AtspiActionOutcome {
            handled: false,
            detail: "AT-SPI2 unavailable on this OS".into(),
        }
    }

    pub async fn semantic_focus_atspi(_node: &DesktopNode) -> AtspiActionOutcome {
        AtspiActionOutcome {
            handled: false,
            detail: "AT-SPI2 unavailable on this OS".into(),
        }
    }
}

pub use platform::{
    capture_tree_atspi, list_windows_atspi, probe_atspi, semantic_click_atspi,
    semantic_focus_atspi, semantic_set_text_atspi,
};
