use super::*;

impl SqliteStore {
    // ─── Durable Tool Health, Org-Jargon Aliases & Co-Invocation Transitions ───

    pub fn upsert_tool_health(&self, rec: &ToolHealthRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO tool_health_state (tool_name, alpha, beta, consecutive_failures, total_calls, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(tool_name) DO UPDATE SET
                   alpha = excluded.alpha,
                   beta = excluded.beta,
                   consecutive_failures = excluded.consecutive_failures,
                   total_calls = excluded.total_calls,
                   updated_at = excluded.updated_at",
                params![
                    rec.tool_name,
                    rec.alpha,
                    rec.beta,
                    rec.consecutive_failures as i64,
                    rec.total_calls as i64,
                    rec.updated_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_tool_health(&self) -> Result<Vec<ToolHealthRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT tool_name, alpha, beta, consecutive_failures, total_calls, updated_at
                 FROM tool_health_state",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(ToolHealthRecord {
                    tool_name: r.get(0)?,
                    alpha: r.get(1)?,
                    beta: r.get(2)?,
                    consecutive_failures: r.get::<_, i64>(3)?.max(0) as u32,
                    total_calls: r.get::<_, i64>(4)?.max(0) as u64,
                    updated_at: parse_dt(&r.get::<_, String>(5)?),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn upsert_jargon_alias(&self, rec: &ToolJargonAliasRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO tool_jargon_aliases (stem, tool_name, pos, neg, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(stem, tool_name) DO UPDATE SET
                   pos = excluded.pos,
                   neg = excluded.neg,
                   updated_at = excluded.updated_at",
                params![
                    rec.stem,
                    rec.tool_name,
                    rec.pos as i64,
                    rec.neg as i64,
                    rec.updated_at.to_rfc3339(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_jargon_aliases(&self) -> Result<Vec<ToolJargonAliasRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT stem, tool_name, pos, neg, updated_at
                 FROM tool_jargon_aliases",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(ToolJargonAliasRecord {
                    stem: r.get(0)?,
                    tool_name: r.get(1)?,
                    pos: r.get::<_, i64>(2)?.max(0) as u32,
                    neg: r.get::<_, i64>(3)?.max(0) as u32,
                    updated_at: parse_dt(&r.get::<_, String>(4)?),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    pub fn increment_tool_transition(&self, from_tool: &str, to_tool: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO tool_transitions (from_tool, to_tool, count, updated_at)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(from_tool, to_tool) DO UPDATE SET
                   count = tool_transitions.count + 1,
                   updated_at = excluded.updated_at",
                params![from_tool, to_tool, now],
            )?;
            Ok(())
        })
    }

    pub fn list_tool_transitions(&self) -> Result<Vec<ToolTransitionRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT from_tool, to_tool, count, updated_at
                 FROM tool_transitions
                 ORDER BY count DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![zenko_core::TOOL_GRAPH_MAX_EDGES as i64], |r| {
                Ok(ToolTransitionRecord {
                    from_tool: r.get(0)?,
                    to_tool: r.get(1)?,
                    count: r.get::<_, i64>(2)?.max(0) as u64,
                    updated_at: parse_dt(&r.get::<_, String>(3)?),
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
    }
}
