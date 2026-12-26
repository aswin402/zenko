use super::*;

impl SqliteStore {
    // ─── Approvals ─────────────────────────────────────────────────────────────

    pub fn insert_approval(&self, record: &ApprovalRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO approvals (id, session_id, call_id, tool_name, args_preview, risk, status, resolved_by, created_at, resolved_at, args_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    record.id,
                    record.session_id,
                    record.call_id,
                    record.tool_name,
                    record.args_preview,
                    record.risk.as_str(),
                    record.status.as_str(),
                    record.resolved_by,
                    record.created_at.to_rfc3339(),
                    record.resolved_at.map(|t| t.to_rfc3339()),
                    record.args_hash,
                ],
            )?;
            Ok(())
        })
    }

    pub fn resolve_approval(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
        resolved_by: &str,
    ) -> Result<Option<ApprovalRecord>> {
        let status = match decision {
            ApprovalDecision::Approve => ApprovalStatus::Approved,
            ApprovalDecision::Deny => ApprovalStatus::Denied,
            ApprovalDecision::AlwaysAllow => ApprovalStatus::AlwaysAllowed,
        };
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE approvals SET status = ?1, resolved_by = ?2, resolved_at = ?3 WHERE id = ?4 AND status = 'pending'",
                params![status.as_str(), resolved_by, now, approval_id],
            )?;
            conn.query_row(
                "SELECT id, session_id, call_id, tool_name, args_preview, risk, status, resolved_by, created_at, resolved_at, args_hash
                 FROM approvals WHERE id = ?1",
                params![approval_id],
                row_to_approval,
            )
            .optional()
        })
    }

    /// Atomically transitions a cryptographically pinned approval ticket from
    /// `approved`/`always_allowed` -> `consumed` ONLY when `tool_name` and `args_hash`
    /// match the live invocation. Prevents both TOCTOU parameter swaps and ticket replay.
    pub fn consume_approval_ticket(
        &self,
        approval_id: &str,
        tool_name: &str,
        live_args_hash: &str,
    ) -> Result<ApprovalConsumeOutcome> {
        self.consume_approval_ticket_inner(approval_id, None, tool_name, live_args_hash, None)
    }

    /// Strict session-bound & TTL-enforced variant of `consume_approval_ticket`:
    /// additionally verifies `rec.session_id == session_id` and post-approval TTL expiry
    /// (`resolved_at + max_ttl_secs >= now`), blocking cross-session ticket hijack and stale replay.
    pub fn consume_approval_ticket_strict(
        &self,
        approval_id: &str,
        session_id: &str,
        tool_name: &str,
        live_args_hash: &str,
        max_ttl_secs: i64,
    ) -> Result<ApprovalConsumeOutcome> {
        self.consume_approval_ticket_inner(
            approval_id,
            Some(session_id),
            tool_name,
            live_args_hash,
            Some(max_ttl_secs.max(1)),
        )
    }

    fn consume_approval_ticket_inner(
        &self,
        approval_id: &str,
        expected_session: Option<&str>,
        tool_name: &str,
        live_args_hash: &str,
        max_ttl_secs: Option<i64>,
    ) -> Result<ApprovalConsumeOutcome> {
        self.with_conn(|conn| {
            let existing = conn
                .query_row(
                    "SELECT id, session_id, call_id, tool_name, args_preview, risk, status, resolved_by, created_at, resolved_at, args_hash
                     FROM approvals WHERE id = ?1",
                    params![approval_id],
                    row_to_approval,
                )
                .optional()?;
            let Some(rec) = existing else {
                return Ok(ApprovalConsumeOutcome::NotFound);
            };
            if rec.status == ApprovalStatus::Consumed {
                return Ok(ApprovalConsumeOutcome::AlreadyConsumed);
            }
            if !matches!(
                rec.status,
                ApprovalStatus::Approved | ApprovalStatus::AlwaysAllowed
            ) {
                return Ok(ApprovalConsumeOutcome::NotApproved(rec.status));
            }
            if let Some(sess) = expected_session
                && rec.session_id != sess
            {
                return Ok(ApprovalConsumeOutcome::SessionMismatch {
                    expected_session: rec.session_id,
                    live_session: sess.to_string(),
                });
            }
            if let Some(ttl_secs) = max_ttl_secs {
                let anchor = rec.resolved_at.unwrap_or(rec.created_at);
                if (Utc::now() - anchor).num_seconds() > ttl_secs {
                    return Ok(ApprovalConsumeOutcome::Expired { ttl_secs });
                }
            }
            if rec.tool_name != tool_name {
                return Ok(ApprovalConsumeOutcome::ToolMismatch {
                    expected_tool: rec.tool_name,
                    live_tool: tool_name.to_string(),
                });
            }
            if !zenko_core::verify_tool_args_hash(&rec.args_hash, live_args_hash) {
                return Ok(ApprovalConsumeOutcome::ArgumentMismatch {
                    expected_hash: rec.args_hash,
                    live_hash: live_args_hash.to_string(),
                });
            }
            let updated = match expected_session {
                Some(sess) => conn.execute(
                    "UPDATE approvals SET status = ?1 WHERE id = ?2 AND session_id = ?3 AND tool_name = ?4 AND args_hash = ?5 AND status IN ('approved', 'always_allowed')",
                    params![
                        ApprovalStatus::Consumed.as_str(),
                        approval_id,
                        sess,
                        tool_name,
                        live_args_hash,
                    ],
                )?,
                None => conn.execute(
                    "UPDATE approvals SET status = ?1 WHERE id = ?2 AND tool_name = ?3 AND args_hash = ?4 AND status IN ('approved', 'always_allowed')",
                    params![
                        ApprovalStatus::Consumed.as_str(),
                        approval_id,
                        tool_name,
                        live_args_hash,
                    ],
                )?,
            };
            match updated {
                1 => Ok(ApprovalConsumeOutcome::Consumed),
                _ => Ok(ApprovalConsumeOutcome::AlreadyConsumed),
            }
        })
    }

    pub fn list_pending_approvals(&self) -> Result<Vec<ApprovalRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, session_id, call_id, tool_name, args_preview, risk, status, resolved_by, created_at, resolved_at, args_hash
                 FROM approvals WHERE status = 'pending' ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map([], row_to_approval)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    // ─── Gateways & Pairing ────────────────────────────────────────────────────

    pub fn create_pairing_code(
        &self,
        channel: &str,
        role: PeerRole,
        ttl_mins: i64,
    ) -> Result<PairingCode> {
        let code = zenko_core::SecretVault::generate_pairing_code();
        let expires_at = Utc::now() + Duration::minutes(ttl_mins.max(1));
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO pairing_codes (code, channel, role, expires_at, used_at) VALUES (?1, ?2, ?3, ?4, NULL)",
                params![code, channel, role.as_str(), expires_at.to_rfc3339()],
            )?;
            Ok(())
        })?;
        Ok(PairingCode {
            code,
            channel: channel.to_string(),
            role,
            expires_at,
            used_at: None,
        })
    }

    pub fn list_active_pairing_codes(&self, channel: &str) -> Result<Vec<PairingCode>> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT code, channel, role, expires_at, used_at
                 FROM pairing_codes
                 WHERE channel = ?1 AND used_at IS NULL AND expires_at > ?2
                 ORDER BY expires_at DESC",
            )?;
            let rows = stmt.query_map(params![channel, now], |r| {
                Ok(PairingCode {
                    code: r.get(0)?,
                    channel: r.get(1)?,
                    role: PeerRole::from_str_loose(&r.get::<_, String>(2)?),
                    expires_at: parse_dt(&r.get::<_, String>(3)?),
                    used_at: r.get::<_, Option<String>>(4)?.map(|s| parse_dt(&s)),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn redeem_pairing_code(
        &self,
        channel: &str,
        code: &str,
        peer_id: &str,
        username: Option<&str>,
        display_name: Option<&str>,
    ) -> Result<Option<GatewayPeer>> {
        let normalized = code.trim().to_ascii_uppercase();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let redeemed_role: Option<PeerRole> = self.with_conn(|conn| {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            let role_opt: Option<String> = tx
                .query_row(
                    "SELECT role FROM pairing_codes WHERE code = ?1 AND channel = ?2 AND used_at IS NULL AND expires_at > ?3",
                    params![normalized, channel, now_str],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(role_str) = role_opt else {
                tx.rollback()?;
                return Ok(None);
            };
            let updated = tx.execute(
                "UPDATE pairing_codes SET used_at = ?1 WHERE code = ?2 AND channel = ?3 AND used_at IS NULL AND expires_at > ?1",
                params![now_str, normalized, channel],
            )?;
            if updated != 1 {
                tx.rollback()?;
                return Ok(None);
            }
            let role = PeerRole::from_str_loose(&role_str);
            tx.execute(
                "INSERT OR REPLACE INTO gateway_peers (channel, peer_id, username, display_name, role, paired_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![channel, peer_id, username, display_name, role.as_str(), now_str],
            )?;
            tx.commit()?;
            Ok(Some(role))
        })?;
        Ok(redeemed_role.map(|role| GatewayPeer {
            channel: channel.to_string(),
            peer_id: peer_id.to_string(),
            username: username.map(String::from),
            display_name: display_name.map(String::from),
            role,
            paired_at: now,
        }))
    }

    pub fn get_peer(&self, channel: &str, peer_id: &str) -> Result<Option<GatewayPeer>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT channel, peer_id, username, display_name, role, paired_at
                 FROM gateway_peers WHERE channel = ?1 AND peer_id = ?2",
                params![channel, peer_id],
                row_to_peer,
            )
            .optional()
        })
    }

    pub fn list_peers(&self, channel: Option<&str>) -> Result<Vec<GatewayPeer>> {
        self.with_conn(|conn| {
            if let Some(ch) = channel {
                let mut stmt = conn.prepare(
                    "SELECT channel, peer_id, username, display_name, role, paired_at
                     FROM gateway_peers WHERE channel = ?1 ORDER BY paired_at DESC",
                )?;
                let rows = stmt.query_map(params![ch], row_to_peer)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            } else {
                let mut stmt = conn.prepare(
                    "SELECT channel, peer_id, username, display_name, role, paired_at
                     FROM gateway_peers ORDER BY paired_at DESC",
                )?;
                let rows = stmt.query_map([], row_to_peer)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()
            }
        })
    }

    pub fn update_peer_role(&self, channel: &str, peer_id: &str, role: PeerRole) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE gateway_peers SET role = ?1 WHERE channel = ?2 AND peer_id = ?3",
                params![role.as_str(), channel, peer_id],
            )?;
            Ok(())
        })
    }

    pub fn remove_peer(&self, channel: &str, peer_id: &str) -> Result<bool> {
        let n = self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM gateway_peers WHERE channel = ?1 AND peer_id = ?2",
                params![channel, peer_id],
            )
        })?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod strict_approval_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strict_approval_ticket_enforces_session_binding_ttl_and_single_use() {
        let dir = std::env::temp_dir().join(format!("zenko_strict_apr_{}", zenko_core::new_id()));
        let store = SqliteStore::open(dir.join("zenko.db")).expect("open db");
        let sess = store
            .create_session("Test", "cli", None, None, PermissionMode::Balanced)
            .expect("create session");
        let args = json!({ "command": "git push" });
        let args_hash = zenko_core::compute_tool_args_hash("shell_exec", &args);

        let rec = ApprovalRecord {
            id: "apr_strict_1".into(),
            session_id: sess.id.clone(),
            call_id: "call_1".into(),
            tool_name: "shell_exec".into(),
            args_preview: "git push".into(),
            args_hash: args_hash.clone(),
            risk: RiskLevel::Dangerous,
            status: ApprovalStatus::Pending,
            resolved_by: None,
            created_at: Utc::now(),
            resolved_at: None,
        };
        store.insert_approval(&rec).expect("insert");
        store
            .resolve_approval("apr_strict_1", ApprovalDecision::Approve, "human")
            .expect("approve");

        // Cross-session hijack must be rejected!
        let cross = store
            .consume_approval_ticket_strict("apr_strict_1", "other_session", "shell_exec", &args_hash, 900)
            .expect("cross session check");
        assert!(matches!(cross, ApprovalConsumeOutcome::SessionMismatch { .. }));

        // Valid session succeeds once, then replay is blocked
        let ok = store
            .consume_approval_ticket_strict("apr_strict_1", &sess.id, "shell_exec", &args_hash, 900)
            .expect("consume ok");
        assert_eq!(ok, ApprovalConsumeOutcome::Consumed);

        let replay = store
            .consume_approval_ticket_strict("apr_strict_1", &sess.id, "shell_exec", &args_hash, 900)
            .expect("replay check");
        assert_eq!(replay, ApprovalConsumeOutcome::AlreadyConsumed);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
