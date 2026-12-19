//! SQLite persistence for MCP tool SHA-256 schema pins & automatic quarantine state (`TP4` rug-pull guard).

use super::SqliteStore;
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};
use zenko_core::{McpToolPinRecord, Result};

fn parse_ts(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

impl SqliteStore {
    pub fn get_mcp_tool_pin(
        &self,
        server_name: &str,
        tool_name: &str,
    ) -> Result<Option<McpToolPinRecord>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT server_name, tool_name, schema_sha256, first_seen_at, last_seen_at, quarantined, quarantine_reason \
                 FROM mcp_tool_pins WHERE server_name = ?1 AND tool_name = ?2",
                params![server_name, tool_name],
                |r| {
                    let first_raw: String = r.get(3)?;
                    let last_raw: String = r.get(4)?;
                    let quarantined: i64 = r.get(5)?;
                    Ok(McpToolPinRecord {
                        server_name: r.get(0)?,
                        tool_name: r.get(1)?,
                        schema_sha256: r.get(2)?,
                        first_seen_at: parse_ts(&first_raw),
                        last_seen_at: parse_ts(&last_raw),
                        quarantined: quarantined != 0,
                        quarantine_reason: r.get(6)?,
                    })
                },
            )
            .optional()
        })
    }

    pub fn upsert_mcp_tool_pin(&self, pin: &McpToolPinRecord) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO mcp_tool_pins (server_name, tool_name, schema_sha256, first_seen_at, last_seen_at, quarantined, quarantine_reason) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                 ON CONFLICT(server_name, tool_name) DO UPDATE SET \
                   schema_sha256 = excluded.schema_sha256, \
                   last_seen_at = excluded.last_seen_at, \
                   quarantined = excluded.quarantined, \
                   quarantine_reason = excluded.quarantine_reason",
                params![
                    pin.server_name,
                    pin.tool_name,
                    pin.schema_sha256,
                    pin.first_seen_at.to_rfc3339(),
                    pin.last_seen_at.to_rfc3339(),
                    i64::from(pin.quarantined),
                    pin.quarantine_reason,
                ],
            )?;
            Ok(())
        })
    }

    pub fn list_mcp_tool_pins(&self, server_filter: Option<&str>) -> Result<Vec<McpToolPinRecord>> {
        self.with_conn(|conn| {
            let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<McpToolPinRecord> {
                let first_raw: String = r.get(3)?;
                let last_raw: String = r.get(4)?;
                let quarantined: i64 = r.get(5)?;
                Ok(McpToolPinRecord {
                    server_name: r.get(0)?,
                    tool_name: r.get(1)?,
                    schema_sha256: r.get(2)?,
                    first_seen_at: parse_ts(&first_raw),
                    last_seen_at: parse_ts(&last_raw),
                    quarantined: quarantined != 0,
                    quarantine_reason: r.get(6)?,
                })
            };
            match server_filter.map(str::trim).filter(|s| !s.is_empty()) {
                Some(srv) => {
                    let mut stmt = conn.prepare(
                        "SELECT server_name, tool_name, schema_sha256, first_seen_at, last_seen_at, quarantined, quarantine_reason \
                         FROM mcp_tool_pins WHERE server_name = ?1 ORDER BY quarantined DESC, tool_name ASC",
                    )?;
                    let rows = stmt.query_map(params![srv], map_row)?;
                    rows.collect()
                }
                None => {
                    let mut stmt = conn.prepare(
                        "SELECT server_name, tool_name, schema_sha256, first_seen_at, last_seen_at, quarantined, quarantine_reason \
                         FROM mcp_tool_pins ORDER BY quarantined DESC, server_name ASC, tool_name ASC",
                    )?;
                    let rows = stmt.query_map([], map_row)?;
                    rows.collect()
                }
            }
        })
    }

    pub fn delete_mcp_tool_pins_for_server(&self, server_name: &str) -> Result<usize> {
        self.with_conn(|conn| {
            conn.execute(
                "DELETE FROM mcp_tool_pins WHERE server_name = ?1",
                params![server_name],
            )
        })
    }

    /// Removes one MCP tool's schema pin (e.g. after operator approves a legitimate server upgrade)
    /// so the next `tools/list` sync re-scans and re-pins the new schema cleanly.
    pub fn delete_mcp_tool_pin(&self, server_name: &str, tool_name: &str) -> Result<bool> {
        self.with_conn(|conn| {
            let n = conn.execute(
                "DELETE FROM mcp_tool_pins WHERE server_name = ?1 AND tool_name = ?2",
                params![server_name, tool_name],
            )?;
            Ok(n > 0)
        })
    }
}
