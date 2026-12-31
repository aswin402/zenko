use super::*;

impl SqliteStore {
    // ─── Sessions ──────────────────────────────────────────────────────────────

    pub fn create_session(
        &self,
        title: &str,
        channel: &str,
        external_chat_id: Option<&str>,
        external_thread_id: Option<&str>,
        permission_mode: PermissionMode,
    ) -> Result<Session> {
        let now = Utc::now();
        let session = Session {
            id: new_id(),
            title: title.to_string(),
            channel: channel.to_string(),
            external_chat_id: external_chat_id.map(String::from),
            external_thread_id: external_thread_id.map(String::from),
            model_override: None,
            permission_mode,
            status: SessionStatus::Idle,
            head_event_id: None,
            frozen_system_hash: None,
            workspace_dir: None,
            parent_session_id: None,
            agent_role: None,
            agent_depth: 0,
            worktree_path: None,
            worktree_branch: None,
            project_id: None,
            pinned: false,
            locked: false,
            archived: false,
            subagent_count: 0,
            total_tokens: 0,
            total_cost_usd: 0.0,
            created_at: now,
            updated_at: now,
        };
        self.insert_session_row(&session)?;
        Ok(session)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_child_session(
        &self,
        parent_session_id: &str,
        role: &str,
        depth: u8,
        title: &str,
        workspace_dir: &str,
        worktree_path: Option<&str>,
        worktree_branch: Option<&str>,
        model_override: Option<&str>,
        permission_mode: PermissionMode,
    ) -> Result<Session> {
        let now = Utc::now();
        let session = Session {
            id: new_id(),
            title: title.to_string(),
            channel: "subagent".to_string(),
            external_chat_id: None,
            external_thread_id: None,
            model_override: model_override.map(String::from),
            permission_mode,
            status: SessionStatus::Running,
            head_event_id: None,
            frozen_system_hash: None,
            workspace_dir: Some(workspace_dir.to_string()),
            parent_session_id: Some(parent_session_id.to_string()),
            agent_role: Some(role.to_string()),
            agent_depth: depth,
            worktree_path: worktree_path.map(String::from),
            worktree_branch: worktree_branch.map(String::from),
            project_id: None,
            pinned: false,
            locked: false,
            archived: false,
            subagent_count: 0,
            total_tokens: 0,
            total_cost_usd: 0.0,
            created_at: now,
            updated_at: now,
        };
        self.insert_session_row(&session)?;
        Ok(session)
    }

    /// Creates an isolated workflow stage session (`channel = "workflow"`) optionally linked to
    /// its triggering `parent_session_id` so internal stage loops never pollute user chat history,
    /// Dream scans, skill lift baselines, or recursive end-of-turn miners.
    pub fn create_workflow_stage_session(
        &self,
        title: &str,
        parent_session_id: Option<&str>,
        workspace_dir: &str,
        permission_mode: PermissionMode,
    ) -> Result<Session> {
        let now = Utc::now();
        let session = Session {
            id: new_id(),
            title: title.to_string(),
            channel: zenko_core::SESSION_CHANNEL_WORKFLOW.to_string(),
            external_chat_id: None,
            external_thread_id: None,
            model_override: None,
            permission_mode,
            status: SessionStatus::Idle,
            head_event_id: None,
            frozen_system_hash: None,
            workspace_dir: Some(workspace_dir.to_string()),
            parent_session_id: parent_session_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
            agent_role: None,
            agent_depth: 1,
            worktree_path: None,
            worktree_branch: None,
            project_id: None,
            pinned: false,
            locked: false,
            archived: false,
            subagent_count: 0,
            total_tokens: 0,
            total_cost_usd: 0.0,
            created_at: now,
            updated_at: now,
        };
        self.insert_session_row(&session)?;
        Ok(session)
    }

    fn insert_session_row(&self, session: &Session) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO sessions (id, title, channel, external_chat_id, external_thread_id, model_override, permission_mode, status, head_event_id, frozen_system_hash, workspace_dir, parent_session_id, agent_role, agent_depth, worktree_path, worktree_branch, project_id, pinned, locked, archived, total_tokens, total_cost_usd, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
                params![
                    session.id,
                    session.title,
                    session.channel,
                    session.external_chat_id,
                    session.external_thread_id,
                    session.model_override,
                    session.permission_mode.as_str(),
                    session.status.as_str(),
                    session.head_event_id,
                    session.frozen_system_hash,
                    session.workspace_dir,
                    session.parent_session_id,
                    session.agent_role,
                    session.agent_depth as i64,
                    session.worktree_path,
                    session.worktree_branch,
                    session.project_id,
                    if session.pinned { 1i64 } else { 0i64 },
                    if session.locked { 1i64 } else { 0i64 },
                    if session.archived { 1i64 } else { 0i64 },
                    session.total_tokens as i64,
                    session.total_cost_usd,
                    session.created_at.to_rfc3339(),
                    session.updated_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn set_session_workspace(&self, session_id: &str, workspace_dir: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET workspace_dir = ?1 WHERE id = ?2",
                params![workspace_dir, session_id],
            )?;
            Ok(())
        })
    }

    pub fn set_session_worktree(
        &self,
        session_id: &str,
        workspace_dir: &str,
        worktree_path: &str,
        worktree_branch: &str,
    ) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET workspace_dir = ?1, worktree_path = ?2, worktree_branch = ?3 WHERE id = ?4",
                params![workspace_dir, worktree_path, worktree_branch, session_id],
            )?;
            Ok(())
        })
    }

    pub fn find_or_create_channel_session(
        &self,
        channel: &str,
        chat_id: &str,
        thread_id: Option<&str>,
        title: &str,
        permission_mode: PermissionMode,
    ) -> Result<Session> {
        let sql = format!(
            "SELECT {SESSION_SELECT_COLS}
             FROM sessions s
             WHERE s.channel = ?1 AND s.external_chat_id = ?2 AND COALESCE(s.external_thread_id, '') = COALESCE(?3, '')
             ORDER BY s.updated_at DESC LIMIT 1"
        );
        let existing = self.with_conn(|conn| {
            conn.query_row(&sql, params![channel, chat_id, thread_id], row_to_session)
                .optional()
        })?;
        if let Some(s) = existing {
            return Ok(s);
        }
        self.create_session(title, channel, Some(chat_id), thread_id, permission_mode)
    }

    pub fn get_session(&self, id: &str) -> Result<Option<Session>> {
        let sql = format!("SELECT {SESSION_SELECT_COLS} FROM sessions s WHERE s.id = ?1");
        self.with_conn(|conn| conn.query_row(&sql, params![id], row_to_session).optional())
    }

    pub fn list_sessions(&self, limit: usize) -> Result<Vec<Session>> {
        let sql = format!(
            "SELECT {SESSION_SELECT_COLS_JOINED}
             FROM sessions s
             LEFT JOIN (SELECT parent_session_id, COUNT(*) AS cnt FROM subagents GROUP BY parent_session_id) sa_cnt
               ON sa_cnt.parent_session_id = s.id
             ORDER BY s.archived ASC, s.pinned DESC, s.updated_at DESC
             LIMIT ?1"
        );
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![limit as i64], row_to_session)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Lists top-level user/channel root chats (`parent_session_id IS NULL`) excluding
    /// ephemeral Temporary Chats and internal automation channels (`workflow`, `dream`),
    /// ordered with pinned chats first and archived chats last.
    pub fn list_root_sessions(&self, limit: usize) -> Result<Vec<Session>> {
        let sql = format!(
            "SELECT {SESSION_SELECT_COLS_JOINED}
             FROM sessions s
             LEFT JOIN (SELECT parent_session_id, COUNT(*) AS cnt FROM subagents GROUP BY parent_session_id) sa_cnt
               ON sa_cnt.parent_session_id = s.id
             WHERE s.parent_session_id IS NULL
               AND s.channel NOT IN (?2, ?3, ?4)
             ORDER BY s.archived ASC, s.pinned DESC, s.updated_at DESC
             LIMIT ?1"
        );
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(
                params![
                    limit as i64,
                    zenko_core::SESSION_CHANNEL_EPHEMERAL,
                    zenko_core::SESSION_CHANNEL_WORKFLOW,
                    zenko_core::SESSION_CHANNEL_DREAM,
                ],
                row_to_session,
            )?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Updates chat organization fields (`project_id`, `pinned`, `locked`, `archived`).
    pub fn update_session_organization(
        &self,
        id: &str,
        project_id: Option<Option<&str>>,
        pinned: Option<bool>,
        locked: Option<bool>,
        archived: Option<bool>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            if let Some(pid) = project_id {
                conn.execute(
                    "UPDATE sessions SET project_id = ?1, updated_at = ?2 WHERE id = ?3",
                    params![pid, now, id],
                )?;
            }
            if let Some(pin) = pinned {
                conn.execute(
                    "UPDATE sessions SET pinned = ?1, updated_at = ?2 WHERE id = ?3",
                    params![if pin { 1i64 } else { 0i64 }, now, id],
                )?;
            }
            if let Some(lock) = locked {
                conn.execute(
                    "UPDATE sessions SET locked = ?1, updated_at = ?2 WHERE id = ?3",
                    params![if lock { 1i64 } else { 0i64 }, now, id],
                )?;
            }
            if let Some(arch) = archived {
                conn.execute(
                    "UPDATE sessions SET archived = ?1, updated_at = ?2 WHERE id = ?3",
                    params![if arch { 1i64 } else { 0i64 }, now, id],
                )?;
            }
            Ok(())
        })
    }

    // ─── Chat Projects / Folders ───────────────────────────────────────────────

    pub fn list_chat_projects(&self) -> Result<Vec<ChatProject>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, icon, description, sort_order, created_at, updated_at
                 FROM chat_projects
                 ORDER BY sort_order ASC, updated_at DESC",
            )?;
            let rows = stmt.query_map([], row_to_chat_project)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn get_chat_project(&self, id: &str) -> Result<Option<ChatProject>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, icon, description, sort_order, created_at, updated_at
                 FROM chat_projects WHERE id = ?1",
                params![id],
                row_to_chat_project,
            )
            .optional()
        })
    }

    pub fn create_chat_project(
        &self,
        name: &str,
        icon: Option<&str>,
        description: Option<&str>,
    ) -> Result<ChatProject> {
        let clean_name = name.trim();
        let name_bounded = zenko_core::truncate_utf8_prefix(
            clean_name,
            zenko_core::CHAT_PROJECT_MAX_NAME_CHARS,
        )
        .trim();
        if name_bounded.is_empty() {
            return Err(ZenkoError::Config("project name cannot be empty".into()));
        }
        let icon_str = icon
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(zenko_core::CHAT_PROJECT_DEFAULT_ICON);
        let desc_str = zenko_core::truncate_utf8_prefix(
            description.unwrap_or("").trim(),
            zenko_core::CHAT_PROJECT_MAX_DESC_CHARS,
        );
        let now = Utc::now();
        let next_order: i64 = self.with_conn(|conn| {
            conn.query_row(
                "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM chat_projects",
                [],
                |r| r.get(0),
            )
        })?;
        let project = ChatProject {
            id: new_id(),
            name: name_bounded.to_string(),
            icon: icon_str.to_string(),
            description: desc_str.to_string(),
            sort_order: next_order,
            created_at: now,
            updated_at: now,
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO chat_projects (id, name, icon, description, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    project.id,
                    project.name,
                    project.icon,
                    project.description,
                    project.sort_order,
                    project.created_at.to_rfc3339(),
                    project.updated_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })?;
        Ok(project)
    }

    pub fn update_chat_project(
        &self,
        id: &str,
        name: Option<&str>,
        icon: Option<&str>,
        description: Option<&str>,
    ) -> Result<Option<ChatProject>> {
        let Some(existing) = self.get_chat_project(id)? else {
            return Ok(None);
        };
        let next_name = match name {
            Some(raw) => {
                let b = zenko_core::truncate_utf8_prefix(
                    raw.trim(),
                    zenko_core::CHAT_PROJECT_MAX_NAME_CHARS,
                )
                .trim();
                if b.is_empty() {
                    return Err(ZenkoError::Config("project name cannot be empty".into()));
                }
                b.to_string()
            }
            None => existing.name,
        };
        let next_icon = icon
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or(existing.icon);
        let next_desc = description
            .map(|d| {
                zenko_core::truncate_utf8_prefix(d.trim(), zenko_core::CHAT_PROJECT_MAX_DESC_CHARS)
                    .to_string()
            })
            .unwrap_or(existing.description);
        let now = Utc::now();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE chat_projects SET name = ?1, icon = ?2, description = ?3, updated_at = ?4 WHERE id = ?5",
                params![next_name, next_icon, next_desc, now.to_rfc3339(), id],
            )?;
            Ok(())
        })?;
        self.get_chat_project(id)
    }

    /// Deletes a project folder while preserving all its chats (detaches `project_id = NULL`).
    pub fn delete_chat_project(&self, id: &str) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let n = self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET project_id = NULL, updated_at = ?1 WHERE project_id = ?2",
                params![now, id],
            )?;
            conn.execute("DELETE FROM chat_projects WHERE id = ?1", params![id])
        })?;
        Ok(n > 0)
    }

    /// Promotes an ephemeral Temporary Chat session into a saved WebUI session so it appears in sidebar history.
    pub fn promote_ephemeral_session(&self, id: &str) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let changed = self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET channel = ?1, updated_at = ?2 WHERE id = ?3 AND channel = ?4",
                params![
                    zenko_core::SESSION_CHANNEL_WEBUI,
                    now,
                    id,
                    zenko_core::SESSION_CHANNEL_EPHEMERAL
                ],
            )
        })?;
        Ok(changed > 0)
    }

    pub fn delete_session(&self, id: &str) -> Result<bool> {
        let rem_key = format!("{}{id}", zenko_core::PREFIX_ANCHORED_REMINDERS_KV_PREFIX);
        let dem_key = format!("{}{id}", zenko_core::PREFIX_FROZEN_DEMOTIONS_KV_PREFIX);
        let pfx_key = format!("{}{id}", zenko_core::PREFIX_CACHE_STATE_KV_PREFIX);
        let n = self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM kv_state WHERE k IN (?1, ?2, ?3)",
                params![rem_key, dem_key, pfx_key],
            )?;
            conn.execute("DELETE FROM session_events_fts WHERE session_id = ?1", params![id])?;
            conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])
        })?;
        if n > 0 {
            let uri = format!("{CONTEXT_URI_SCHEME}sessions/{id}");
            let _ = self.purge_context_uri(&uri);
        }
        Ok(n > 0)
    }

    pub fn clear_session_events(&self, id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let rem_key = format!("{}{id}", zenko_core::PREFIX_ANCHORED_REMINDERS_KV_PREFIX);
        let dem_key = format!("{}{id}", zenko_core::PREFIX_FROZEN_DEMOTIONS_KV_PREFIX);
        let pfx_key = format!("{}{id}", zenko_core::PREFIX_CACHE_STATE_KV_PREFIX);
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM kv_state WHERE k IN (?1, ?2, ?3)",
                params![rem_key, dem_key, pfx_key],
            )?;
            conn.execute("DELETE FROM session_events_fts WHERE session_id = ?1", params![id])?;
            conn.execute("DELETE FROM session_events WHERE session_id = ?1", params![id])?;
            conn.execute("DELETE FROM session_vars WHERE session_id = ?1", params![id])?;
            conn.execute(
                "UPDATE sessions SET head_event_id = NULL, total_tokens = 0, total_cost_usd = 0.0, status = 'idle', updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            Ok(())
        })
    }

    pub fn update_session_status(&self, id: &str, status: SessionStatus) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status.as_str(), now, id],
            )?;
            Ok(())
        })
    }

    pub fn update_session_meta(
        &self,
        id: &str,
        title: Option<&str>,
        model_override: Option<Option<&str>>,
        permission_mode: Option<PermissionMode>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            if let Some(t) = title {
                conn.execute(
                    "UPDATE sessions SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![t, now, id],
                )?;
            }
            if let Some(m) = model_override {
                conn.execute(
                    "UPDATE sessions SET model_override = ?1, updated_at = ?2 WHERE id = ?3",
                    params![m, now, id],
                )?;
            }
            if let Some(p) = permission_mode {
                conn.execute(
                    "UPDATE sessions SET permission_mode = ?1, updated_at = ?2 WHERE id = ?3",
                    params![p.as_str(), now, id],
                )?;
            }
            Ok(())
        })
    }

    /// Clears `model_override` across sessions (optionally sparing `except_session_id`) so
    /// switching providers or updating default models never leaves stale cross-provider overrides.
    pub fn clear_session_model_overrides(&self, except_session_id: Option<&str>) -> Result<usize> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let changed = match except_session_id.map(str::trim).filter(|s| !s.is_empty()) {
                Some(keep_id) => conn.execute(
                    "UPDATE sessions SET model_override = NULL, updated_at = ?1 WHERE model_override IS NOT NULL AND id != ?2",
                    params![now, keep_id],
                )?,
                None => conn.execute(
                    "UPDATE sessions SET model_override = NULL, updated_at = ?1 WHERE model_override IS NOT NULL",
                    params![now],
                )?,
            };
            Ok(changed)
        })
    }

    pub fn set_session_head(&self, session_id: &str, event_id: Option<&str>) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET head_event_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![event_id, now, session_id],
            )?;
            Ok(())
        })
    }

    pub fn set_session_frozen_hash(&self, session_id: &str, hash: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sessions SET frozen_system_hash = ?1 WHERE id = ?2",
                params![hash, session_id],
            )?;
            Ok(())
        })
    }

    pub fn recover_interrupted_sessions(&self) -> Result<usize> {
        let now = Utc::now().to_rfc3339();
        let (interrupted, recovered) = self.with_conn(|conn| {
            // Expire orphaned pending approvals whose in-memory oneshot channels were lost on restart.
            conn.execute(
                "UPDATE approvals SET status = 'denied', resolved_by = 'system:restart', resolved_at = ?1 WHERE status = 'pending'",
                params![now],
            )?;
            let mut stmt = conn.prepare(
                "SELECT id, head_event_id FROM sessions WHERE status IN ('running', 'waiting_approval')",
            )?;
            let rows: Vec<(String, Option<String>)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            let updated = conn.execute(
                "UPDATE sessions SET status = 'idle', updated_at = ?1 WHERE status IN ('running', 'waiting_approval')",
                params![now],
            )?;
            Ok((rows, updated))
        })?;

        for (session_id, head_event_id) in interrupted {
            if let Some(head_id) = head_event_id {
                let _ = self.repair_dangling_tool_calls_at_tip(&session_id, &head_id);
            }
        }
        Ok(recovered)
    }

    /// Walks back from an interrupted session's active tip across any trailing `tool_result`
    /// events to check if the preceding `assistant` `tool_call` wave left unanswered tool call IDs
    /// (for example after an unclean process crash). Appends protocol-valid synthetic `ToolResult`
    /// events for each missing ID so SQLite history, WebUI traces, and future provider requests
    /// stay 100% consistent.
    fn repair_dangling_tool_calls_at_tip(&self, session_id: &str, head_id: &str) -> Result<usize> {
        let missing: Vec<(String, String)> = self.with_conn(|conn| {
            let mut answered: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut cursor = Some(head_id.to_string());
            let mut hops = 0usize;

            while let Some(ev_id) = cursor {
                hops += 1;
                if hops > 256 {
                    break;
                }
                let row: Option<(Option<String>, String, String, String)> = conn
                    .query_row(
                        "SELECT parent_id, role, kind, content_json FROM session_events WHERE id = ?1 AND session_id = ?2",
                        params![ev_id, session_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()?;
                let Some((parent_id, role_s, kind_s, content_str)) = row else {
                    break;
                };
                let role = EventRole::from_str_loose(&role_s);
                let kind = EventKind::from_str_loose(&kind_s);
                match (role, kind) {
                    (EventRole::Tool, EventKind::ToolResult) => {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content_str)
                            && let Some(cid) = val.get("tool_call_id").and_then(|v| v.as_str())
                        {
                            answered.insert(cid.to_string());
                        }
                        cursor = parent_id;
                    }
                    (EventRole::Assistant, EventKind::ToolCall) => {
                        let mut out = Vec::new();
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content_str)
                            && let Some(arr) = val.get("tool_calls").and_then(|v| v.as_array())
                        {
                            for tc in arr {
                                let cid = tc
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim();
                                let name = tc
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("tool")
                                    .trim();
                                if !cid.is_empty() && !answered.contains(cid) {
                                    out.push((cid.to_string(), name.to_string()));
                                }
                            }
                        }
                        return Ok(out);
                    }
                    _ => break,
                }
            }
            Ok(Vec::new())
        })?;

        let mut tip = head_id.to_string();
        for (call_id, tool_name) in &missing {
            let ev = self.append_event(
                session_id,
                Some(&tip),
                EventRole::Tool,
                EventKind::ToolResult,
                serde_json::json!({
                    "tool_call_id": call_id,
                    "tool_name": tool_name,
                    "content": zenko_core::RECOVERED_INTERRUPTED_TOOL_RESULT_MSG,
                    "is_error": true,
                    "diff": serde_json::Value::Null,
                    "duration_ms": 0,
                    "recovered_on_restart": true,
                }),
                &UsageStats::default(),
            )?;
            tip = ev.id;
        }
        Ok(missing.len())
    }

    // ─── Event Tree (Durable Trajectory + Branching) ───────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub fn append_event(
        &self,
        session_id: &str,
        parent_id: Option<&str>,
        role: EventRole,
        kind: EventKind,
        content_json: serde_json::Value,
        usage: &UsageStats,
    ) -> Result<SessionEvent> {
        let now = Utc::now();
        let id = new_id();
        let content_str = serde_json::to_string(&content_json)?;

        let branch_index: i64 = self.with_conn(|conn| {
            let sibling_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM session_events WHERE session_id = ?1 AND COALESCE(parent_id, '') = COALESCE(?2, '')",
                params![session_id, parent_id],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO session_events (id, session_id, parent_id, branch_index, role, kind, content_json, tokens_in, tokens_out, cache_read_tokens, cost_usd, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    id,
                    session_id,
                    parent_id,
                    sibling_count,
                    role.as_str(),
                    kind.as_str(),
                    content_str,
                    usage.prompt_tokens as i64,
                    usage.completion_tokens as i64,
                    usage.cache_read_tokens as i64,
                    usage.cost_usd,
                    now.to_rfc3339(),
                ],
            )?;
            let searchable = extract_searchable_event_text(role, kind, &content_json);
            if !searchable.is_empty() {
                conn.execute(
                    "INSERT INTO session_events_fts (event_id, session_id, role, body) VALUES (?1, ?2, ?3, ?4)",
                    params![id, session_id, role.as_str(), searchable],
                )?;
            }
            let added_tokens = (usage.prompt_tokens + usage.completion_tokens) as i64;
            conn.execute(
                "UPDATE sessions
                 SET head_event_id = ?1,
                     total_tokens = total_tokens + ?2,
                     total_cost_usd = total_cost_usd + ?3,
                     updated_at = ?4
                 WHERE id = ?5",
                params![id, added_tokens, usage.cost_usd, now.to_rfc3339(), session_id],
            )?;
            Ok(sibling_count)
        })?;

        Ok(SessionEvent {
            id,
            session_id: session_id.to_string(),
            parent_id: parent_id.map(String::from),
            branch_index,
            role,
            kind,
            content_json,
            tokens_in: usage.prompt_tokens,
            tokens_out: usage.completion_tokens,
            cache_read_tokens: usage.cache_read_tokens,
            cost_usd: usage.cost_usd,
            created_at: now,
        })
    }

    /// Loads the active branch AND its sibling-branch ID map in ONE SQLite query and ONE O(N)
    /// in-memory pass (replaces N+1 `list_sibling_branches` queries).
    pub fn get_active_branch_with_siblings(
        &self,
        session_id: &str,
        head_event_id: Option<&str>,
    ) -> Result<(Vec<SessionEvent>, HashMap<String, Vec<String>>)> {
        let Some(head_id) = head_event_id else {
            return Ok((Vec::new(), HashMap::new()));
        };
        let all = self.list_all_session_events(session_id)?;
        let mut by_parent: HashMap<Option<String>, Vec<(i64, String)>> =
            HashMap::with_capacity(all.len());
        let mut by_id = HashMap::with_capacity(all.len());
        for ev in all {
            by_parent
                .entry(ev.parent_id.clone())
                .or_default()
                .push((ev.branch_index, ev.id.clone()));
            by_id.insert(ev.id.clone(), ev);
        }
        for group in by_parent.values_mut() {
            if group.len() > 1 {
                group.sort_by_key(|(idx, _)| *idx);
            }
        }
        let mut chain = Vec::new();
        let mut cur = Some(head_id.to_string());
        let mut guard = 0usize;
        while let Some(id) = cur {
            guard += 1;
            if guard > 10_000 {
                break;
            }
            if let Some(ev) = by_id.remove(&id) {
                cur = ev.parent_id.clone();
                chain.push(ev);
            } else {
                break;
            }
        }
        chain.reverse();

        let mut siblings = HashMap::with_capacity(chain.len());
        for ev in &chain {
            if let Some(group) = by_parent.get(&ev.parent_id) {
                siblings.insert(
                    ev.id.clone(),
                    group.iter().map(|(_, eid)| eid.clone()).collect(),
                );
            }
        }
        Ok((chain, siblings))
    }

    pub fn get_active_branch(&self, session_id: &str) -> Result<Vec<SessionEvent>> {
        let session = match self.get_session(session_id)? {
            Some(s) => s,
            None => return Ok(Vec::new()),
        };
        let all = self.list_all_session_events(session_id)?;
        let Some(head_id) = session.head_event_id else {
            return Ok(Vec::new());
        };
        let mut by_id = std::collections::HashMap::with_capacity(all.len());
        for ev in all {
            by_id.insert(ev.id.clone(), ev);
        }
        let mut chain = Vec::new();
        let mut cur = Some(head_id);
        let mut guard = 0usize;
        while let Some(id) = cur {
            guard += 1;
            if guard > 10_000 {
                break;
            }
            if let Some(ev) = by_id.remove(&id) {
                cur = ev.parent_id.clone();
                chain.push(ev);
            } else {
                break;
            }
        }
        chain.reverse();
        Ok(chain)
    }

    pub fn list_all_session_events(&self, session_id: &str) -> Result<Vec<SessionEvent>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, session_id, parent_id, branch_index, role, kind, content_json, tokens_in, tokens_out, cache_read_tokens, cost_usd, created_at
                 FROM session_events WHERE session_id = ?1 ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map(params![session_id], row_to_event)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Returns recent non-empty user prompt texts alongside their session's workspace directory,
    /// ordered newest-first for ZenkoSuggest's Tier-1 history trie & Kneser-Ney phrase graph.
    pub fn list_recent_user_prompts(&self, limit: usize) -> Result<Vec<(String, String)>> {
        let cap = limit.clamp(1, 2_000) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(json_extract(e.content_json, '$.text'), ''), COALESCE(s.workspace_dir, '')
                 FROM session_events e
                 JOIN sessions s ON s.id = e.session_id
                 WHERE e.role = 'user' AND e.kind = 'message'
                   AND length(trim(COALESCE(json_extract(e.content_json, '$.text'), ''))) >= 2
                 ORDER BY e.created_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn list_sibling_branches(
        &self,
        session_id: &str,
        parent_id: Option<&str>,
    ) -> Result<Vec<SessionEvent>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, session_id, parent_id, branch_index, role, kind, content_json, tokens_in, tokens_out, cache_read_tokens, cost_usd, created_at
                 FROM session_events
                 WHERE session_id = ?1 AND COALESCE(parent_id, '') = COALESCE(?2, '')
                 ORDER BY branch_index ASC",
            )?;
            let rows = stmt.query_map(params![session_id, parent_id], row_to_event)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    /// Finds the deepest leaf descending from `event_id` (latest branch tip), guarded against cycles.
    pub fn find_latest_leaf(&self, session_id: &str, event_id: &str) -> Result<String> {
        let events = self.list_all_session_events(session_id)?;
        let mut cur = event_id.to_string();
        let mut visited = std::collections::HashSet::with_capacity(events.len().min(64) + 1);
        visited.insert(cur.clone());
        let max_hops = events.len();
        for _ in 0..max_hops {
            let next = events
                .iter()
                .filter(|e| {
                    e.parent_id.as_deref() == Some(cur.as_str()) && !visited.contains(&e.id)
                })
                .max_by_key(|e| e.created_at)
                .map(|e| e.id.clone());
            match next {
                Some(n) => {
                    visited.insert(n.clone());
                    cur = n;
                }
                None => break,
            }
        }
        Ok(cur)
    }

    // ─── Compaction-Surviving Session Scratchpad (`session_vars`, Prime Agent pattern) ──

    pub fn upsert_session_var_with_secrets(
        &self,
        session_id: &str,
        raw_key: &str,
        raw_value: &str,
        raw_summary: Option<&str>,
        known_secrets: &[String],
    ) -> Result<SessionVarEntry> {
        let key: String = raw_key
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            .take(SESSION_VAR_MAX_KEY_CHARS)
            .collect();
        if key.is_empty() {
            return Err(ZenkoError::Tool(
                "session variable `key` must contain ASCII letters, digits, `_`, `-`, or `.`"
                    .into(),
            ));
        }
        let clean_value = sanitize_memory_text_with_secrets(raw_value, known_secrets);
        let bounded_value = match clean_value.len() <= SESSION_VAR_MAX_VALUE_BYTES {
            true => clean_value,
            false => {
                let cut = clean_value.floor_char_boundary(SESSION_VAR_MAX_VALUE_BYTES);
                clean_value[..cut].to_string()
            }
        };
        let summary_src = raw_summary
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_memory_text_with_secrets(s, known_secrets))
            .unwrap_or_else(|| {
                compact_preview(&bounded_value.replace('\n', " "), SESSION_VAR_PREVIEW_CHARS)
            });
        let byte_len = bounded_value.len();
        let now = Utc::now();
        let now_str = now.to_rfc3339();

        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO session_vars (session_id, var_key, summary, value, byte_len, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    session_id,
                    key,
                    summary_src,
                    bounded_value,
                    byte_len as i64,
                    now_str,
                ],
            )?;
            // Enforce strict per-session cap (evicting oldest updated vars first)
            conn.execute(
                "DELETE FROM session_vars
                 WHERE session_id = ?1
                   AND var_key NOT IN (
                       SELECT var_key FROM session_vars
                       WHERE session_id = ?1
                       ORDER BY updated_at DESC
                       LIMIT ?2
                   )",
                params![session_id, SESSION_VAR_MAX_ITEMS as i64],
            )?;
            Ok(())
        })?;

        Ok(SessionVarEntry {
            session_id: session_id.to_string(),
            key,
            summary: summary_src,
            value: bounded_value,
            byte_len,
            updated_at: now,
        })
    }

    pub fn get_session_var(&self, session_id: &str, key: &str) -> Result<Option<SessionVarEntry>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT session_id, var_key, summary, value, byte_len, updated_at
                 FROM session_vars WHERE session_id = ?1 AND var_key = ?2",
                params![session_id, key.trim()],
                |r| {
                    Ok(SessionVarEntry {
                        session_id: r.get(0)?,
                        key: r.get(1)?,
                        summary: r.get(2)?,
                        value: r.get(3)?,
                        byte_len: r.get::<_, i64>(4)?.max(0) as usize,
                        updated_at: parse_dt(&r.get::<_, String>(5)?),
                    })
                },
            )
            .optional()
        })
    }

    pub fn list_session_vars(&self, session_id: &str) -> Result<Vec<SessionVarEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT session_id, var_key, summary, value, byte_len, updated_at
                 FROM session_vars
                 WHERE session_id = ?1
                 ORDER BY updated_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![session_id, SESSION_VAR_MAX_ITEMS as i64], |r| {
                Ok(SessionVarEntry {
                    session_id: r.get(0)?,
                    key: r.get(1)?,
                    summary: r.get(2)?,
                    value: r.get(3)?,
                    byte_len: r.get::<_, i64>(4)?.max(0) as usize,
                    updated_at: parse_dt(&r.get::<_, String>(5)?),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn delete_session_var(&self, session_id: &str, key: &str) -> Result<bool> {
        let n = self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM session_vars WHERE session_id = ?1 AND var_key = ?2",
                params![session_id, key.trim()],
            )
        })?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod ephemeral_session_tests {
    use super::*;
    use zenko_core::constants::{SESSION_CHANNEL_EPHEMERAL, SESSION_CHANNEL_WEBUI};

    #[test]
    fn ephemeral_sessions_stay_hidden_until_promoted() {
        let db_path = std::env::temp_dir().join(format!(
            "zenko_ephemeral_session_test_{}.db",
            new_id()
        ));
        let store = SqliteStore::open(&db_path).expect("temp store");
        let saved = store
            .create_session(
                "Saved Chat",
                SESSION_CHANNEL_WEBUI,
                None,
                None,
                PermissionMode::Balanced,
            )
            .expect("saved");
        let temp = store
            .create_session(
                "Temporary Chat",
                SESSION_CHANNEL_EPHEMERAL,
                None,
                None,
                PermissionMode::Balanced,
            )
            .expect("temp");

        let roots = store.list_root_sessions(20).expect("list roots");
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].id, saved.id);

        assert!(store.promote_ephemeral_session(&temp.id).expect("promote"));
        let roots_after = store.list_root_sessions(20).expect("list roots after");
        assert_eq!(roots_after.len(), 2);
        let promoted = store.get_session(&temp.id).expect("get").expect("some");
        assert_eq!(promoted.channel, SESSION_CHANNEL_WEBUI);

        drop(store);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }

    #[test]
    fn projects_and_chat_organization_roundtrip() {
        let db_path = std::env::temp_dir().join(format!(
            "zenko_projects_org_test_{}.db",
            new_id()
        ));
        let store = SqliteStore::open(&db_path).expect("temp store");

        let proj = store
            .create_chat_project("Rust Core", Some("code"), Some("Core runtime & tools"))
            .expect("create project");
        assert_eq!(proj.name, "Rust Core");
        assert_eq!(proj.icon, "code");

        let c1 = store
            .create_session("First Chat", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Balanced)
            .expect("c1");
        let c2 = store
            .create_session("Pinned Chat", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Balanced)
            .expect("c2");
        let c3 = store
            .create_session("Archived Chat", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Balanced)
            .expect("c3");

        store
            .update_session_organization(&c1.id, Some(Some(&proj.id)), None, Some(true), None)
            .expect("assign project + lock");
        store
            .update_session_organization(&c2.id, None, Some(true), None, None)
            .expect("pin c2");
        store
            .update_session_organization(&c3.id, None, None, None, Some(true))
            .expect("archive c3");

        let roots = store.list_root_sessions(20).expect("list roots");
        assert_eq!(roots.len(), 3);
        assert_eq!(roots[0].id, c2.id, "pinned chat must sort first");
        assert!(roots[0].pinned);
        assert_eq!(roots[2].id, c3.id, "archived chat must sort last");
        assert!(roots[2].archived);

        let fetched_c1 = store.get_session(&c1.id).expect("get c1").expect("some");
        assert_eq!(fetched_c1.project_id.as_deref(), Some(proj.id.as_str()));
        assert!(fetched_c1.locked);

        let updated_proj = store
            .update_chat_project(&proj.id, Some("Systems"), Some("terminal"), None)
            .expect("update proj")
            .expect("some");
        assert_eq!(updated_proj.name, "Systems");
        assert_eq!(updated_proj.icon, "terminal");

        assert!(store.delete_chat_project(&proj.id).expect("delete proj"));
        let detached_c1 = store.get_session(&c1.id).expect("get c1").expect("some");
        assert!(detached_c1.project_id.is_none(), "deleting project must preserve member chats");

        drop(store);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }

    #[test]
    fn recover_interrupted_sessions_repairs_dangling_tool_calls_without_touching_idle_sessions() {
        let db_path = std::env::temp_dir().join(format!("zenko_recover_tc_{}.db", new_id()));
        let store = SqliteStore::open(&db_path).expect("open");

        // 1. Crashed session with 0 tool results written after Assistant(tool_call)
        let s_full = store
            .create_session("Crashed mid-call", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Autonomous)
            .expect("s_full");
        let u1 = store
            .append_event(
                &s_full.id,
                None,
                EventRole::User,
                EventKind::Message,
                serde_json::json!({"text": "open browser"}),
                &UsageStats::default(),
            )
            .expect("u1");
        let tc1 = store
            .append_event(
                &s_full.id,
                Some(&u1.id),
                EventRole::Assistant,
                EventKind::ToolCall,
                serde_json::json!({
                    "text": "",
                    "tool_calls": [{"id": "call_zbrowser_1", "name": "invoke_tool", "arguments": {"tool": "zbrowser"}}]
                }),
                &UsageStats::default(),
            )
            .expect("tc1");
        store
            .update_session_status(&s_full.id, SessionStatus::Running)
            .expect("running s_full");

        // 2. Crashed session with 1 of 2 tool results written before crash
        let s_partial = store
            .create_session("Crashed partial", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Autonomous)
            .expect("s_partial");
        let tc2 = store
            .append_event(
                &s_partial.id,
                None,
                EventRole::Assistant,
                EventKind::ToolCall,
                serde_json::json!({
                    "text": "",
                    "tool_calls": [
                        {"id": "call_a", "name": "read_file", "arguments": {}},
                        {"id": "call_b", "name": "zbrowser", "arguments": {}}
                    ]
                }),
                &UsageStats::default(),
            )
            .expect("tc2");
        let _tr_a = store
            .append_event(
                &s_partial.id,
                Some(&tc2.id),
                EventRole::Tool,
                EventKind::ToolResult,
                serde_json::json!({"tool_call_id": "call_a", "tool_name": "read_file", "content": "ok", "is_error": false}),
                &UsageStats::default(),
            )
            .expect("tr_a");
        store
            .update_session_status(&s_partial.id, SessionStatus::Running)
            .expect("running s_partial");

        // 3. Normal idle session must remain untouched
        let s_idle = store
            .create_session("Healthy idle", SESSION_CHANNEL_WEBUI, None, None, PermissionMode::Autonomous)
            .expect("s_idle");
        let _m_idle = store
            .append_event(
                &s_idle.id,
                None,
                EventRole::Assistant,
                EventKind::Message,
                serde_json::json!({"text": "done"}),
                &UsageStats::default(),
            )
            .expect("m_idle");

        let recovered = store.recover_interrupted_sessions().expect("recover");
        assert_eq!(recovered, 2);

        let full_session = store.get_session(&s_full.id).expect("get").expect("some");
        assert_eq!(full_session.status, SessionStatus::Idle);
        let full_branch = store.get_active_branch(&s_full.id).expect("branch full");
        assert_eq!(full_branch.len(), 3);
        assert_eq!(full_branch[2].parent_id.as_deref(), Some(tc1.id.as_str()));
        assert_eq!(full_branch[2].role, EventRole::Tool);
        assert_eq!(full_branch[2].kind, EventKind::ToolResult);
        assert_eq!(
            full_branch[2].content_json.get("tool_call_id").and_then(|v| v.as_str()),
            Some("call_zbrowser_1")
        );
        assert_eq!(
            full_branch[2].content_json.get("recovered_on_restart").and_then(|v| v.as_bool()),
            Some(true)
        );

        let partial_branch = store.get_active_branch(&s_partial.id).expect("branch partial");
        assert_eq!(partial_branch.len(), 3, "must only synthesize the 1 missing tool result");
        assert_eq!(
            partial_branch[2].content_json.get("tool_call_id").and_then(|v| v.as_str()),
            Some("call_b")
        );

        let idle_branch = store.get_active_branch(&s_idle.id).expect("branch idle");
        assert_eq!(idle_branch.len(), 1);

        drop(store);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }
}
