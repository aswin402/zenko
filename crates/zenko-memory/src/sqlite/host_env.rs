//! SQLite persistence for Zenko's Host Environment Registry (`zenko://host/`):
//! machine profile fingerprint, discovered/pinned desktop & CLI apps, semantic
//! directory bookmarks, and closed-loop learned app-task patterns.

use super::*;
use std::collections::HashSet;
use zenko_core::{
    HOST_APP_PATTERN_MAX_NOTES_BYTES, HOST_MAX_APPS, HOST_MAX_DIRS, HOST_MAX_PATTERNS, HostApp,
    HostAppCategory, HostAppPattern, HostDirBookmark, HostDirSource, HostDirTrustTier, HostProfile,
    HostSnapshot, compact_preview,
};

const HOST_PROFILE_ROW_ID: &str = "singleton";

fn normalize_slug_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    let mut last_dash = true;
    for ch in raw.trim().chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_alphanumeric() {
            out.push(low);
            last_dash = false;
        } else if (low == '-' || low == '_' || low == ' ' || low == '/' || low == ':')
            && !last_dash
        {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 64 {
            break;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn row_to_host_app(r: &rusqlite::Row<'_>) -> rusqlite::Result<HostApp> {
    let exec_raw: String = r.get(3)?;
    let mime_raw: String = r.get(4)?;
    let keywords_raw: String = r.get(6)?;
    let companions_raw: String = r.get(7)?;
    let exec_argv: Vec<String> = serde_json::from_str(&exec_raw).unwrap_or_default();
    let mime_types: Vec<String> = serde_json::from_str(&mime_raw).unwrap_or_default();
    let keywords: Vec<String> = serde_json::from_str(&keywords_raw).unwrap_or_default();
    let companion_clis: Vec<String> = serde_json::from_str(&companions_raw).unwrap_or_default();
    Ok(HostApp {
        id: r.get(0)?,
        name: r.get(1)?,
        category: HostAppCategory::parse(&r.get::<_, String>(2)?),
        exec_argv,
        mime_types,
        description: r.get(5)?,
        keywords,
        companion_clis,
        is_gui: r.get::<_, i64>(8)? != 0,
        is_default: r.get::<_, i64>(9)? != 0,
        pinned: r.get::<_, i64>(10)? != 0,
        source: r.get(11)?,
        use_count: r.get::<_, i64>(12)?.max(0) as u64,
        verified: r.get::<_, i64>(13)? != 0,
        verified_at: parse_dt(&r.get::<_, String>(14)?),
    })
}

fn row_to_host_dir(r: &rusqlite::Row<'_>) -> rusqlite::Result<HostDirBookmark> {
    let path: String = r.get(1)?;
    let tags_raw: String = r.get(3)?;
    let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
    let exists = Path::new(&path).exists();
    Ok(HostDirBookmark {
        alias: r.get(0)?,
        path,
        category: r.get(2)?,
        tags,
        trust_tier: HostDirTrustTier::parse(&r.get::<_, String>(4)?),
        source: HostDirSource::parse(&r.get::<_, String>(5)?),
        description: r.get(6)?,
        use_count: r.get::<_, i64>(7)?.max(0) as u64,
        exists,
        verified_at: parse_dt(&r.get::<_, String>(8)?),
    })
}

fn row_to_host_pattern(r: &rusqlite::Row<'_>) -> rusqlite::Result<HostAppPattern> {
    let cmd_raw: String = r.get(5)?;
    let command_template: Vec<String> = serde_json::from_str(&cmd_raw).unwrap_or_default();
    Ok(HostAppPattern {
        intent_key: r.get(0)?,
        label: r.get(1)?,
        target_kind: r.get(2)?,
        app_id: r.get(3)?,
        dir_alias: r.get(4)?,
        command_template,
        notes: r.get(6)?,
        detach_gui: r.get::<_, i64>(7)? != 0,
        success_count: r.get::<_, i64>(8)?.max(0) as u64,
        fail_count: r.get::<_, i64>(9)?.max(0) as u64,
        last_used_at: parse_dt(&r.get::<_, String>(10)?),
    })
}

fn query_matches_tokens(haystack: &str, query: &str) -> bool {
    let hay = haystack.to_ascii_lowercase();
    let mut saw_token = false;
    for tok in query.split_whitespace() {
        let t = tok.trim().to_ascii_lowercase();
        if t.is_empty() {
            continue;
        }
        saw_token = true;
        if !hay.contains(&t) {
            return false;
        }
    }
    saw_token || query.trim().is_empty()
}

impl SqliteStore {
    pub fn save_host_profile(&self, profile: &HostProfile) -> Result<()> {
        let raw = serde_json::to_string(profile)?;
        let ts = profile.probed_at.to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO host_profile(id, profile_json, probed_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET
                    profile_json = excluded.profile_json,
                    probed_at = excluded.probed_at",
                params![HOST_PROFILE_ROW_ID, raw, ts],
            )?;
            Ok(())
        })
    }

    pub fn get_host_profile(&self) -> Result<Option<HostProfile>> {
        self.with_conn(|conn| {
            let raw: Option<String> = conn
                .query_row(
                    "SELECT profile_json FROM host_profile WHERE id = ?1",
                    params![HOST_PROFILE_ROW_ID],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(raw.and_then(|s| serde_json::from_str::<HostProfile>(&s).ok()))
        })
    }

    /// Upserts freshly probed apps while preserving user `pinned` preferences,
    /// `use_count` telemetry, and pruning uninstalled non-pinned apps.
    pub fn replace_probed_host_apps(&self, apps: &[HostApp]) -> Result<usize> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let mut existing_meta: HashMap<String, (bool, u64, String)> = HashMap::new();
            {
                let mut stmt = conn.prepare(
                    "SELECT id, pinned, use_count, category FROM host_apps",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)? != 0,
                        r.get::<_, i64>(2)?.max(0) as u64,
                        r.get::<_, String>(3)?,
                    ))
                })?;
                for row in rows {
                    let (id, pinned, use_count, cat) = row?;
                    existing_meta.insert(id, (pinned, use_count, cat));
                }
            }

            let mut seen_ids = HashSet::with_capacity(apps.len());
            let mut saved = 0usize;
            for app in apps.iter().take(HOST_MAX_APPS) {
                let id = normalize_slug_key(&app.id);
                if id.is_empty() {
                    continue;
                }
                seen_ids.insert(id.clone());
                let (pinned, use_count, cat_str) = match existing_meta.get(&id) {
                    Some((true, uc, prev_cat)) => (true, (*uc).max(app.use_count), prev_cat.clone()),
                    Some((false, uc, _)) => (
                        app.pinned,
                        (*uc).max(app.use_count),
                        app.category.as_str().to_string(),
                    ),
                    None => (app.pinned, app.use_count, app.category.as_str().to_string()),
                };
                let exec_json = serde_json::to_string(&app.exec_argv).unwrap_or_else(|_| "[]".into());
                let mime_json = serde_json::to_string(&app.mime_types).unwrap_or_else(|_| "[]".into());
                let keywords_json = serde_json::to_string(&app.keywords).unwrap_or_else(|_| "[]".into());
                let companions_json =
                    serde_json::to_string(&app.companion_clis).unwrap_or_else(|_| "[]".into());
                conn.execute(
                    "INSERT INTO host_apps(
                        id, name, category, exec_argv_json, mime_types_json,
                        description, keywords_json, companion_clis_json,
                        is_gui, is_default, pinned, source, use_count, verified, verified_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                     ON CONFLICT(id) DO UPDATE SET
                        name = excluded.name,
                        category = excluded.category,
                        exec_argv_json = excluded.exec_argv_json,
                        mime_types_json = excluded.mime_types_json,
                        description = excluded.description,
                        keywords_json = excluded.keywords_json,
                        companion_clis_json = excluded.companion_clis_json,
                        is_gui = excluded.is_gui,
                        is_default = excluded.is_default,
                        pinned = excluded.pinned,
                        source = excluded.source,
                        use_count = excluded.use_count,
                        verified = excluded.verified,
                        verified_at = excluded.verified_at",
                    params![
                        id,
                        app.name.trim(),
                        cat_str,
                        exec_json,
                        mime_json,
                        app.description.trim(),
                        keywords_json,
                        companions_json,
                        if app.is_gui { 1i64 } else { 0i64 },
                        if app.is_default { 1i64 } else { 0i64 },
                        if pinned { 1i64 } else { 0i64 },
                        app.source,
                        use_count as i64,
                        if app.verified { 1i64 } else { 0i64 },
                        now,
                    ],
                )?;
                saved += 1;
            }

            // Prune stale auto-probed entries that are no longer installed (keep pinned rows marked unverified).
            for (old_id, (was_pinned, _, _)) in existing_meta {
                if !seen_ids.contains(&old_id) {
                    match was_pinned {
                        true => {
                            conn.execute(
                                "UPDATE host_apps SET verified = 0, verified_at = ?2 WHERE id = ?1",
                                params![old_id, now],
                            )?;
                        }
                        false => {
                            conn.execute(
                                "DELETE FROM host_apps WHERE id = ?1 AND source != 'user'",
                                params![old_id],
                            )?;
                        }
                    }
                }
            }
            Ok(saved)
        })
    }

    pub fn get_host_app(&self, id: &str) -> Result<Option<HostApp>> {
        let key = normalize_slug_key(id);
        if key.is_empty() {
            return Ok(None);
        }
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, category, exec_argv_json, mime_types_json,
                        description, keywords_json, companion_clis_json,
                        is_gui, is_default, pinned, source, use_count, verified, verified_at
                 FROM host_apps WHERE id = ?1",
                params![key],
                row_to_host_app,
            )
            .optional()
        })
    }

    pub fn list_host_apps(
        &self,
        query: Option<&str>,
        category: Option<HostAppCategory>,
        limit: usize,
    ) -> Result<Vec<HostApp>> {
        let cap = limit.clamp(1, HOST_MAX_APPS);
        let q = query.map(str::trim).filter(|s| !s.is_empty());
        let rows = self.with_conn(|conn| {
            let mut out = Vec::new();
            match category {
                Some(cat) => {
                    let mut stmt = conn.prepare(
                        "SELECT id, name, category, exec_argv_json, mime_types_json,
                                description, keywords_json, companion_clis_json,
                                is_gui, is_default, pinned, source, use_count, verified, verified_at
                         FROM host_apps
                         WHERE category = ?1
                         ORDER BY pinned DESC, is_default DESC, use_count DESC, is_gui DESC, name ASC
                         LIMIT ?2",
                    )?;
                    let mapped =
                        stmt.query_map(params![cat.as_str(), HOST_MAX_APPS as i64], row_to_host_app)?;
                    for r in mapped {
                        out.push(r?);
                    }
                }
                None => {
                    let mut stmt = conn.prepare(
                        "SELECT id, name, category, exec_argv_json, mime_types_json,
                                description, keywords_json, companion_clis_json,
                                is_gui, is_default, pinned, source, use_count, verified, verified_at
                         FROM host_apps
                         ORDER BY pinned DESC, is_default DESC, use_count DESC, is_gui DESC, name ASC
                         LIMIT ?1",
                    )?;
                    let mapped = stmt.query_map(params![HOST_MAX_APPS as i64], row_to_host_app)?;
                    for r in mapped {
                        out.push(r?);
                    }
                }
            }
            Ok(out)
        })?;

        let filtered: Vec<HostApp> = match q {
            Some(qs) => rows
                .into_iter()
                .filter(|app| {
                    let hay = format!(
                        "{} {} {} {} {} {} {} {}",
                        app.id,
                        app.name,
                        app.category.as_str(),
                        app.description,
                        app.keywords.join(" "),
                        app.companion_clis.join(" "),
                        app.exec_argv.join(" "),
                        app.mime_types.join(" ")
                    );
                    query_matches_tokens(&hay, qs)
                })
                .take(cap)
                .collect(),
            None => rows.into_iter().take(cap).collect(),
        };
        Ok(filtered)
    }

    pub fn pin_host_app(
        &self,
        id: &str,
        pinned: bool,
        category_override: Option<HostAppCategory>,
    ) -> Result<Option<HostApp>> {
        let key = normalize_slug_key(id);
        if key.is_empty() {
            return Ok(None);
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let changed = match category_override {
                Some(cat) => conn.execute(
                    "UPDATE host_apps SET pinned = ?2, category = ?3, verified_at = ?4 WHERE id = ?1",
                    params![key, if pinned { 1i64 } else { 0i64 }, cat.as_str(), now],
                )?,
                None => conn.execute(
                    "UPDATE host_apps SET pinned = ?2, verified_at = ?3 WHERE id = ?1",
                    params![key, if pinned { 1i64 } else { 0i64 }, now],
                )?,
            };
            if changed == 0 {
                return Ok(None);
            }
            conn.query_row(
                "SELECT id, name, category, exec_argv_json, mime_types_json,
                        description, keywords_json, companion_clis_json,
                        is_gui, is_default, pinned, source, use_count, verified, verified_at
                 FROM host_apps WHERE id = ?1",
                params![key],
                row_to_host_app,
            )
            .optional()
        })
    }

    pub fn bump_host_app_use(&self, id: &str) -> Result<()> {
        let key = normalize_slug_key(id);
        if key.is_empty() {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE host_apps SET use_count = use_count + 1, verified = 1, verified_at = ?2 WHERE id = ?1",
                params![key, now],
            )?;
            Ok(())
        })
    }

    pub fn upsert_host_dir(&self, dir: &HostDirBookmark) -> Result<HostDirBookmark> {
        let alias = normalize_slug_key(&dir.alias);
        if alias.is_empty() {
            return Err(ZenkoError::Config("host directory alias cannot be empty".into()));
        }
        let clean_path = dir.path.trim().to_string();
        if clean_path.is_empty() {
            return Err(ZenkoError::Config("host directory path cannot be empty".into()));
        }
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let tags_json = serde_json::to_string(&dir.tags).unwrap_or_else(|_| "[]".into());
        let category = match dir.category.trim().is_empty() {
            true => "general",
            false => dir.category.trim(),
        };

        self.with_conn(|conn| {
            // Respect explicit User bookmarks: auto XDG/Learned probes never overwrite User paths.
            let existing: Option<(String, u64)> = conn
                .query_row(
                    "SELECT source, use_count FROM host_dirs WHERE alias = ?1",
                    params![alias],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64)),
                )
                .optional()?;

            if let Some((prev_src, prev_uses)) = existing {
                if prev_src == HostDirSource::User.as_str() && dir.source != HostDirSource::User {
                    conn.execute(
                        "UPDATE host_dirs SET verified_at = ?2 WHERE alias = ?1",
                        params![alias, now_str],
                    )?;
                } else {
                    let next_uses = prev_uses.max(dir.use_count);
                    conn.execute(
                        "UPDATE host_dirs
                         SET path = ?2, category = ?3, tags_json = ?4, trust_tier = ?5,
                             source = ?6, description = ?7, use_count = ?8, verified_at = ?9
                         WHERE alias = ?1",
                        params![
                            alias,
                            clean_path,
                            category,
                            tags_json,
                            dir.trust_tier.as_str(),
                            dir.source.as_str(),
                            dir.description.trim(),
                            next_uses as i64,
                            now_str,
                        ],
                    )?;
                }
            } else {
                conn.execute(
                    "INSERT INTO host_dirs(
                        alias, path, category, tags_json, trust_tier,
                        source, description, use_count, verified_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        alias,
                        clean_path,
                        category,
                        tags_json,
                        dir.trust_tier.as_str(),
                        dir.source.as_str(),
                        dir.description.trim(),
                        dir.use_count as i64,
                        now_str,
                    ],
                )?;
            }

            conn.query_row(
                "SELECT alias, path, category, tags_json, trust_tier,
                        source, description, use_count, verified_at
                 FROM host_dirs WHERE alias = ?1",
                params![alias],
                row_to_host_dir,
            )
        })
    }

    pub fn get_host_dir(&self, alias: &str) -> Result<Option<HostDirBookmark>> {
        let key = normalize_slug_key(alias);
        if key.is_empty() {
            return Ok(None);
        }
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT alias, path, category, tags_json, trust_tier,
                        source, description, use_count, verified_at
                 FROM host_dirs WHERE alias = ?1",
                params![key],
                row_to_host_dir,
            )
            .optional()
        })
    }

    pub fn list_host_dirs(&self, query: Option<&str>, limit: usize) -> Result<Vec<HostDirBookmark>> {
        let cap = limit.clamp(1, HOST_MAX_DIRS);
        let q = query.map(str::trim).filter(|s| !s.is_empty());
        let rows = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT alias, path, category, tags_json, trust_tier,
                        source, description, use_count, verified_at
                 FROM host_dirs
                 ORDER BY CASE source WHEN 'user' THEN 0 WHEN 'xdg' THEN 1 WHEN 'learned' THEN 2 ELSE 3 END ASC,
                          use_count DESC, alias ASC
                 LIMIT ?1",
            )?;
            let mapped = stmt.query_map(params![HOST_MAX_DIRS as i64], row_to_host_dir)?;
            let mut out = Vec::new();
            for r in mapped {
                out.push(r?);
            }
            Ok(out)
        })?;

        let filtered: Vec<HostDirBookmark> = match q {
            Some(qs) => rows
                .into_iter()
                .filter(|d| {
                    let hay = format!(
                        "{} {} {} {} {}",
                        d.alias,
                        d.path,
                        d.category,
                        d.tags.join(" "),
                        d.description
                    );
                    query_matches_tokens(&hay, qs)
                })
                .take(cap)
                .collect(),
            None => rows.into_iter().take(cap).collect(),
        };
        Ok(filtered)
    }

    pub fn delete_host_dir(&self, alias: &str) -> Result<bool> {
        let key = normalize_slug_key(alias);
        if key.is_empty() {
            return Ok(false);
        }
        let deleted = self.with_conn(|conn| {
            let changed = conn.execute("DELETE FROM host_dirs WHERE alias = ?1", params![key])?;
            Ok(changed > 0)
        })?;
        if deleted {
            let uri = format!("{CONTEXT_URI_SCHEME}host/dirs/{key}");
            let _ = self.purge_context_uri(&uri);
        }
        Ok(deleted)
    }

    pub fn bump_host_dir_use(&self, alias: &str) -> Result<()> {
        let key = normalize_slug_key(alias);
        if key.is_empty() {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE host_dirs SET use_count = use_count + 1, verified_at = ?2 WHERE alias = ?1",
                params![key, now],
            )?;
            Ok(())
        })
    }

    /// Passively records a verified visited directory outside the active repo workspace.
    /// If an existing bookmark already points to `dir_path`, increments its `use_count`;
    /// otherwise records a `Learned` bookmark when `dir_path` is a valid existing directory.
    pub fn observe_host_dir_visit(&self, dir_path: &Path, suggested_alias: Option<&str>) -> Result<Option<HostDirBookmark>> {
        if !dir_path.is_dir() {
            return Ok(None);
        }
        let canonical = dir_path
            .canonicalize()
            .unwrap_or_else(|_| dir_path.to_path_buf());
        let path_str = canonical.display().to_string();

        let existing_alias: Option<String> = self.with_conn(|conn| {
            conn.query_row(
                "SELECT alias FROM host_dirs WHERE path = ?1 LIMIT 1",
                params![path_str],
                |r| r.get(0),
            )
            .optional()
        })?;

        if let Some(alias) = existing_alias {
            self.bump_host_dir_use(&alias)?;
            return self.get_host_dir(&alias);
        }

        let base_alias = suggested_alias
            .map(normalize_slug_key)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                canonical
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(normalize_slug_key)
                    .filter(|s| !s.is_empty())
            });
        let Some(alias) = base_alias else {
            return Ok(None);
        };
        if self.get_host_dir(&alias)?.is_some() {
            return Ok(None);
        }
        let bookmark = HostDirBookmark {
            alias,
            path: path_str,
            category: "learned".into(),
            tags: vec!["auto-discovered".into()],
            trust_tier: HostDirTrustTier::ReadWrite,
            source: HostDirSource::Learned,
            description: "Frequently visited directory captured automatically".into(),
            use_count: 1,
            exists: true,
            verified_at: Utc::now(),
        };
        Ok(Some(self.upsert_host_dir(&bookmark)?))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_host_app_pattern(
        &self,
        intent_key: &str,
        label: &str,
        target_kind: &str,
        app_id: &str,
        dir_alias: Option<&str>,
        command_template: &[String],
        notes: &str,
        detach_gui: bool,
        succeeded: bool,
    ) -> Result<HostAppPattern> {
        let key = normalize_slug_key(intent_key);
        if key.is_empty() {
            return Err(ZenkoError::Config("host app pattern intent_key cannot be empty".into()));
        }
        let clean_app = normalize_slug_key(app_id);
        let clean_dir = dir_alias
            .map(normalize_slug_key)
            .filter(|s| !s.is_empty());
        let cmd_json = serde_json::to_string(command_template).unwrap_or_else(|_| "[]".into());
        let clean_notes = notes.trim();
        let now = Utc::now().to_rfc3339();
        let succ_inc: i64 = match succeeded {
            true => 1,
            false => 0,
        };
        let fail_inc: i64 = match succeeded {
            true => 0,
            false => 1,
        };
        let clean_label = match label.trim().is_empty() {
            true => key.clone(),
            false => label.trim().to_string(),
        };
        let clean_kind = match target_kind.trim().is_empty() {
            true => "file",
            false => target_kind.trim(),
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO host_app_patterns(
                    intent_key, label, target_kind, app_id, dir_alias,
                    command_template_json, notes, detach_gui, success_count, fail_count, last_used_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(intent_key) DO UPDATE SET
                    label = excluded.label,
                    target_kind = excluded.target_kind,
                    app_id = excluded.app_id,
                    dir_alias = COALESCE(excluded.dir_alias, host_app_patterns.dir_alias),
                    command_template_json = CASE
                        WHEN excluded.command_template_json != '[]' THEN excluded.command_template_json
                        ELSE host_app_patterns.command_template_json
                    END,
                    notes = CASE
                        WHEN excluded.notes != '' THEN excluded.notes
                        ELSE host_app_patterns.notes
                    END,
                    detach_gui = excluded.detach_gui,
                    success_count = host_app_patterns.success_count + excluded.success_count,
                    fail_count = host_app_patterns.fail_count + excluded.fail_count,
                    last_used_at = excluded.last_used_at",
                params![
                    key,
                    clean_label,
                    clean_kind,
                    clean_app,
                    clean_dir,
                    cmd_json,
                    clean_notes,
                    if detach_gui { 1i64 } else { 0i64 },
                    succ_inc,
                    fail_inc,
                    now,
                ],
            )?;

            conn.query_row(
                "SELECT intent_key, label, target_kind, app_id, dir_alias,
                        command_template_json, notes, detach_gui, success_count, fail_count, last_used_at
                 FROM host_app_patterns WHERE intent_key = ?1",
                params![key],
                row_to_host_pattern,
            )
        })
    }

    pub fn get_host_app_pattern(&self, intent_key: &str) -> Result<Option<HostAppPattern>> {
        let key = normalize_slug_key(intent_key);
        if key.is_empty() {
            return Ok(None);
        }
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT intent_key, label, target_kind, app_id, dir_alias,
                        command_template_json, notes, detach_gui, success_count, fail_count, last_used_at
                 FROM host_app_patterns WHERE intent_key = ?1",
                params![key],
                row_to_host_pattern,
            )
            .optional()
        })
    }

    /// Appends a verified, deduplicated, bounded note to an existing `host_app_patterns` row
    /// without altering `success_count` / `fail_count`. Returns `true` when notes changed.
    pub fn enrich_host_app_pattern_notes(&self, intent_key: &str, note: &str) -> Result<bool> {
        let key = normalize_slug_key(intent_key);
        let clean_note = note.trim();
        if key.is_empty() || clean_note.is_empty() {
            return Ok(false);
        }
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT notes FROM host_app_patterns WHERE intent_key = ?1",
                    params![&key],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(current) = existing else {
                return Ok(false);
            };
            let current_trim = current.trim();
            if current_trim
                .to_ascii_lowercase()
                .contains(&clean_note.to_ascii_lowercase())
            {
                return Ok(false);
            }
            let combined = match current_trim.is_empty() {
                true => clean_note.to_string(),
                false => format!("{current_trim} | {clean_note}"),
            };
            let bounded = compact_preview(&combined, HOST_APP_PATTERN_MAX_NOTES_BYTES);
            conn.execute(
                "UPDATE host_app_patterns SET notes = ?1, last_used_at = ?2 WHERE intent_key = ?3",
                params![bounded, now, &key],
            )?;
            Ok(true)
        })
    }

    pub fn list_host_app_patterns(
        &self,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HostAppPattern>> {
        let cap = limit.clamp(1, HOST_MAX_PATTERNS);
        let q = query.map(str::trim).filter(|s| !s.is_empty());
        let rows = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT intent_key, label, target_kind, app_id, dir_alias,
                        command_template_json, notes, detach_gui, success_count, fail_count, last_used_at
                 FROM host_app_patterns
                 ORDER BY success_count DESC, last_used_at DESC
                 LIMIT ?1",
            )?;
            let mapped =
                stmt.query_map(params![HOST_MAX_PATTERNS as i64], row_to_host_pattern)?;
            let mut out = Vec::new();
            for r in mapped {
                out.push(r?);
            }
            Ok(out)
        })?;

        let filtered: Vec<HostAppPattern> = match q {
            Some(qs) => rows
                .into_iter()
                .filter(|p| {
                    let hay = format!(
                        "{} {} {} {} {} {} {}",
                        p.intent_key,
                        p.label,
                        p.target_kind,
                        p.app_id,
                        p.dir_alias.as_deref().unwrap_or(""),
                        p.command_template.join(" "),
                        p.notes
                    );
                    query_matches_tokens(&hay, qs)
                })
                .take(cap)
                .collect(),
            None => rows.into_iter().take(cap).collect(),
        };
        Ok(filtered)
    }

    pub fn delete_host_app_pattern(&self, intent_key: &str) -> Result<bool> {
        let key = normalize_slug_key(intent_key);
        if key.is_empty() {
            return Ok(false);
        }
        let deleted = self.with_conn(|conn| {
            let changed = conn.execute(
                "DELETE FROM host_app_patterns WHERE intent_key = ?1",
                params![key],
            )?;
            Ok(changed > 0)
        })?;
        if deleted {
            let uri = format!("{CONTEXT_URI_SCHEME}host/patterns/{key}");
            let _ = self.purge_context_uri(&uri);
        }
        Ok(deleted)
    }

    pub fn host_snapshot(&self, limit: usize) -> Result<HostSnapshot> {
        let profile = self.get_host_profile()?;
        let (total_apps, total_dirs, total_patterns) = self.with_conn(|conn| {
            let a: i64 = conn.query_row("SELECT COUNT(*) FROM host_apps", [], |r| r.get(0))?;
            let d: i64 = conn.query_row("SELECT COUNT(*) FROM host_dirs", [], |r| r.get(0))?;
            let p: i64 =
                conn.query_row("SELECT COUNT(*) FROM host_app_patterns", [], |r| r.get(0))?;
            Ok((a.max(0) as usize, d.max(0) as usize, p.max(0) as usize))
        })?;
        let apps = self.list_host_apps(None, None, limit)?;
        let dirs = self.list_host_dirs(None, limit)?;
        let patterns = self.list_host_app_patterns(None, limit)?;
        Ok(HostSnapshot {
            profile,
            apps,
            dirs,
            patterns,
            total_apps,
            total_dirs,
            total_patterns,
        })
    }
}
