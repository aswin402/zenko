use super::*;
use zenko_core::{
    DomainRenderHint, WebDomainProfile, WebResearchBundlePage, WebResearchCacheStats,
    WebResearchChunkInput, WebResearchHit, ZCRAWL_DOMAIN_PROFILE_TTL_SECS, ZCRAWL_ROBOTS_TTL_SECS,
    ZSEARCH_DECOY_GUARD_STOPWORDS, ZSEARCH_MAX_CACHED_PAGES, ZSEARCH_MAX_CACHED_QUERIES,
    ZSEARCH_RECALL_DEFAULT_LIMIT, ZSEARCH_RECALL_MAX_LIMIT,
};

impl SqliteStore {
    // ─── ZSearch Local Research Cache & FTS5 Chunk Index (0 MB Extra Idle RAM) ───

    pub fn get_cached_web_search(&self, cache_key: &str) -> Result<Option<String>> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT response_json FROM web_search_cache
                 WHERE cache_key = ?1 AND expires_at > ?2",
                params![cache_key, now_str],
                |r| r.get::<_, String>(0),
            )
            .optional()
        })
    }

    pub fn put_cached_web_search(
        &self,
        cache_key: &str,
        query: &str,
        category: &str,
        response_json: &str,
        ttl_secs: u64,
    ) -> Result<()> {
        let now = Utc::now();
        let expires = now + Duration::seconds(ttl_secs.max(30) as i64);
        let now_str = now.to_rfc3339();
        let exp_str = expires.to_rfc3339();
        let max_rows = ZSEARCH_MAX_CACHED_QUERIES as i64;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO web_search_cache
                 (cache_key, query, category, response_json, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![cache_key, query, category, response_json, now_str, exp_str],
            )?;
            conn.execute(
                "DELETE FROM web_search_cache WHERE expires_at <= ?1",
                params![now_str],
            )?;
            conn.execute(
                "DELETE FROM web_search_cache
                 WHERE cache_key IN (
                     SELECT cache_key FROM web_search_cache
                     ORDER BY created_at DESC
                     LIMIT -1 OFFSET ?1
                 )",
                params![max_rows],
            )?;
            Ok(())
        })
    }

    pub fn get_fresh_web_research_page(
        &self,
        canonical_url: &str,
    ) -> Result<Option<(String, Vec<WebResearchChunkInput>)>> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let page: Option<(String, String)> = conn
                .query_row(
                    "SELECT url, title FROM web_research_pages
                     WHERE canonical_url = ?1 AND expires_at > ?2
                     ORDER BY fetched_at DESC LIMIT 1",
                    params![canonical_url, now_str],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((url, title)) = page else {
                return Ok(None);
            };
            let mut stmt = conn.prepare(
                "SELECT heading_path, chunk_index, content
                 FROM web_research_chunks
                 WHERE url = ?1
                 ORDER BY chunk_index ASC",
            )?;
            let chunks = stmt
                .query_map(params![url], |r| {
                    Ok(WebResearchChunkInput {
                        heading_path: r.get(0)?,
                        chunk_index: r.get::<_, i64>(1)?.max(0) as usize,
                        content: r.get(2)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(Some((title, chunks)))
        })
    }

    pub fn upsert_web_research_page(
        &self,
        url: &str,
        canonical_url: &str,
        title: &str,
        category: &str,
        chunks: &[WebResearchChunkInput],
        ttl_secs: u64,
    ) -> Result<usize> {
        let now = Utc::now();
        let expires = now + Duration::seconds(ttl_secs.max(60) as i64);
        let now_str = now.to_rfc3339();
        let exp_str = expires.to_rfc3339();
        let char_count: i64 = chunks.iter().map(|c| c.content.len() as i64).sum();
        let max_pages = ZSEARCH_MAX_CACHED_PAGES as i64;

        self.with_conn(|conn| {
            let tx = rusqlite::Transaction::new_unchecked(
                conn,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            tx.execute("DELETE FROM web_research_fts WHERE url = ?1", params![url])?;
            tx.execute(
                "DELETE FROM web_research_chunks WHERE url = ?1",
                params![url],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO web_research_pages
                 (url, canonical_url, title, category, char_count, fetched_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    url,
                    canonical_url,
                    title,
                    category,
                    char_count,
                    now_str,
                    exp_str
                ],
            )?;

            {
                let mut chunk_stmt = tx.prepare(
                    "INSERT INTO web_research_chunks (url, heading_path, chunk_index, content)
                     VALUES (?1, ?2, ?3, ?4)",
                )?;
                let mut fts_stmt = tx.prepare(
                    "INSERT INTO web_research_fts (url, chunk_index, title, heading_path, content)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                for chunk in chunks {
                    chunk_stmt.execute(params![
                        url,
                        chunk.heading_path,
                        chunk.chunk_index as i64,
                        chunk.content
                    ])?;
                    fts_stmt.execute(params![
                        url,
                        chunk.chunk_index as i64,
                        title,
                        chunk.heading_path,
                        chunk.content
                    ])?;
                }
            }

            // Evict oldest pages beyond bounded cache capacity (keeps disk + WAL compact).
            let stale_urls: Vec<String> = {
                let mut stale_stmt = tx.prepare(
                    "SELECT url FROM web_research_pages
                     ORDER BY fetched_at DESC
                     LIMIT -1 OFFSET ?1",
                )?;
                stale_stmt
                    .query_map(params![max_pages], |r| r.get::<_, String>(0))?
                    .filter_map(std::result::Result::ok)
                    .collect()
            };
            for stale in stale_urls {
                tx.execute(
                    "DELETE FROM web_research_fts WHERE url = ?1",
                    params![stale],
                )?;
                tx.execute(
                    "DELETE FROM web_research_pages WHERE url = ?1",
                    params![stale],
                )?;
            }

            tx.commit()?;
            Ok(chunks.len())
        })
    }

    pub fn recall_web_research(
        &self,
        query: &str,
        url_prefix: Option<&str>,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WebResearchHit>> {
        let cap = match limit {
            0 => ZSEARCH_RECALL_DEFAULT_LIMIT,
            n => n.clamp(1, ZSEARCH_RECALL_MAX_LIMIT),
        };
        let norm_prefix = url_prefix
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase());
        let norm_cat = category
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
            .map(|s| s.to_ascii_lowercase());

        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.list_recent_web_research_chunks(
                norm_prefix.as_deref(),
                norm_cat.as_deref(),
                cap,
            );
        }

        let plan = build_fts5_query_plan(trimmed);
        let tier_queries: Vec<(bool, f64, &str)> = [
            plan.exact_and.as_deref().map(|q| (false, 1.0, q)),
            plan.split_and.as_deref().map(|q| (false, 0.85, q)),
            plan.relaxed_or.as_deref().map(|q| (true, 0.65, q)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let scan_cap = (cap * 4).clamp(16, 120) as i64;
        let query_terms: Vec<String> = {
            let mut seen_t = std::collections::HashSet::new();
            let mut all = Vec::new();
            for word in trimmed.split_whitespace() {
                let lower_word = word.to_ascii_lowercase();
                let stripped = lower_word
                    .strip_prefix("https://")
                    .or_else(|| lower_word.strip_prefix("http://"))
                    .unwrap_or(lower_word.as_str());
                for raw in stripped.split(|c: char| !c.is_ascii_alphanumeric()) {
                    if raw.len() >= 3 && seen_t.insert(raw.to_string()) {
                        all.push(raw.to_string());
                    }
                }
            }
            let meaningful: Vec<String> = all
                .iter()
                .filter(|t| !ZSEARCH_DECOY_GUARD_STOPWORDS.contains(&t.as_str()))
                .cloned()
                .collect();
            match meaningful.is_empty() {
                true => all,
                false => meaningful,
            }
        };
        let mut hits: Vec<WebResearchHit> = Vec::new();
        let mut seen: std::collections::HashSet<(String, usize)> = std::collections::HashSet::new();

        for (is_relaxed_or, tier_mult, fts_q) in tier_queries {
            let rows = self.with_conn(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT f.url, f.chunk_index, p.title, p.category, c.heading_path, c.content,
                            p.fetched_at, bm25(web_research_fts, 0.0, 0.0, 3.0, 2.0, 1.0) AS rank_score
                     FROM web_research_fts f
                     JOIN web_research_pages p ON p.url = f.url
                     JOIN web_research_chunks c ON c.url = f.url AND c.chunk_index = f.chunk_index
                     WHERE web_research_fts MATCH ?1
                     ORDER BY rank_score ASC
                     LIMIT ?2",
                )?;
                let mapped = stmt.query_map(params![fts_q, scan_cap], |r| {
                    let url: String = r.get(0)?;
                    let chunk_index = r.get::<_, i64>(1)?.max(0) as usize;
                    let title: String = r.get(2)?;
                    let cat: String = r.get(3)?;
                    let heading_path: String = r.get(4)?;
                    let content: String = r.get(5)?;
                    let fetched_raw: String = r.get(6)?;
                    let bm25_raw: f64 = r.get(7)?;
                    Ok((
                        url,
                        chunk_index,
                        title,
                        cat,
                        heading_path,
                        content,
                        parse_dt(&fetched_raw),
                        bm25_raw,
                    ))
                })?;
                Ok(mapped
                    .filter_map(std::result::Result::ok)
                    .collect::<Vec<_>>())
            })?;

            let now = Utc::now();
            for (url, chunk_index, title, cat, heading_path, content, fetched_at, bm25_raw) in rows
            {
                if let Some(ref pfx) = norm_prefix
                    && !url.to_ascii_lowercase().contains(pfx)
                {
                    continue;
                }
                if let Some(ref want_cat) = norm_cat
                    && !cat.eq_ignore_ascii_case(want_cat)
                {
                    continue;
                }
                if !seen.insert((url.clone(), chunk_index)) {
                    continue;
                }
                // Lexical overlap gate on relaxed OR tier: prevent single-word incidental chunks
                // or TLD-only URL matches (e.g. `.com` + `"steel"` matching unrelated finance pages)
                // from leaking into multi-term recalls.
                if is_relaxed_or && query_terms.len() >= 2 {
                    let hay_tokens: std::collections::HashSet<String> = title
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .chain(heading_path.split(|c: char| !c.is_ascii_alphanumeric()))
                        .chain(content.split(|c: char| !c.is_ascii_alphanumeric()))
                        .chain(
                            url.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| {
                                !zenko_core::ZSEARCH_URL_BOILERPLATE_TOKENS
                                    .contains(&w.to_ascii_lowercase().as_str())
                            }),
                        )
                        .filter(|w| w.len() >= 2)
                        .map(|w| w.to_ascii_lowercase())
                        .collect();
                    let matched = query_terms
                        .iter()
                        .filter(|t| hay_tokens.contains(t.as_str()))
                        .count();
                    if matched < 2 {
                        continue;
                    }
                }
                let bm25_pos = (-bm25_raw).max(0.01);
                let age_hours = (now - fetched_at).num_hours().max(0) as f64;
                let recency = 1.0 / (1.0 + age_hours / 48.0);
                let score =
                    (bm25_pos / (1.0 + bm25_pos)) * 0.80 * tier_mult + recency * 0.20 * tier_mult;
                hits.push(WebResearchHit {
                    url,
                    title,
                    category: cat,
                    heading_path,
                    chunk_index,
                    content,
                    score,
                    fetched_at,
                });
            }
            if hits.len() >= cap {
                break;
            }
        }

        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.fetched_at.cmp(&a.fetched_at))
        });
        hits.truncate(cap);
        Ok(hits)
    }

    fn list_recent_web_research_chunks(
        &self,
        url_prefix: Option<&str>,
        category: Option<&str>,
        cap: usize,
    ) -> Result<Vec<WebResearchHit>> {
        let scan_cap = (cap * 4).clamp(16, 100) as i64;
        let rows = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT c.url, c.chunk_index, p.title, p.category, c.heading_path, c.content, p.fetched_at
                 FROM web_research_chunks c
                 JOIN web_research_pages p ON p.url = c.url
                 ORDER BY p.fetched_at DESC, c.chunk_index ASC
                 LIMIT ?1",
            )?;
            let mapped = stmt.query_map(params![scan_cap], |r| {
                Ok(WebResearchHit {
                    url: r.get(0)?,
                    chunk_index: r.get::<_, i64>(1)?.max(0) as usize,
                    title: r.get(2)?,
                    category: r.get(3)?,
                    heading_path: r.get(4)?,
                    content: r.get(5)?,
                    score: 1.0,
                    fetched_at: parse_dt(&r.get::<_, String>(6)?),
                })
            })?;
            Ok(mapped
                .filter_map(std::result::Result::ok)
                .collect::<Vec<_>>())
        })?;
        Ok(rows
            .into_iter()
            .filter(|h| {
                url_prefix
                    .is_none_or(|pfx| h.url.to_ascii_lowercase().contains(pfx))
                    && category.is_none_or(|c| h.category.eq_ignore_ascii_case(c))
            })
            .take(cap)
            .collect())
    }

    /// Lists cached web research pages together with their ordered chunks for portable bundle export.
    pub fn list_web_research_pages_with_chunks(
        &self,
        url_prefix: Option<&str>,
        category: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WebResearchBundlePage>> {
        let cap = limit.clamp(1, ZSEARCH_MAX_CACHED_PAGES) as i64;
        let norm_pfx = url_prefix
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        let norm_cat = category
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
            .map(str::to_ascii_lowercase);

        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT url, canonical_url, title, category
                 FROM web_research_pages
                 ORDER BY fetched_at DESC
                 LIMIT ?1",
            )?;
            let pages: Vec<(String, String, String, String)> = stmt
                .query_map(params![cap * 2], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .filter_map(std::result::Result::ok)
                .filter(|(url, _, _, cat)| {
                    let pfx_ok = norm_pfx
                        .as_deref()
                        .is_none_or(|p| url.to_ascii_lowercase().contains(p));
                    let cat_ok = norm_cat
                        .as_deref()
                        .is_none_or(|c| cat.eq_ignore_ascii_case(c));
                    pfx_ok && cat_ok
                })
                .take(cap as usize)
                .collect();

            let mut chunk_stmt = conn.prepare(
                "SELECT heading_path, chunk_index, content
                 FROM web_research_chunks
                 WHERE url = ?1
                 ORDER BY chunk_index ASC",
            )?;
            let mut out = Vec::with_capacity(pages.len());
            for (url, canonical_url, title, cat) in pages {
                let chunks = chunk_stmt
                    .query_map(params![&url], |r| {
                        Ok(WebResearchChunkInput {
                            heading_path: r.get(0)?,
                            chunk_index: r.get::<_, i64>(1)?.max(0) as usize,
                            content: r.get(2)?,
                        })
                    })?
                    .filter_map(std::result::Result::ok)
                    .collect::<Vec<_>>();
                if !chunks.is_empty() {
                    out.push(WebResearchBundlePage {
                        url,
                        canonical_url,
                        title,
                        category: cat,
                        chunks,
                    });
                }
            }
            Ok(out)
        })
    }

    pub fn delete_web_research_source(&self, url_or_prefix: &str) -> Result<u64> {
        let needle = url_or_prefix.trim();
        if needle.is_empty() {
            return Ok(0);
        }
        let like_pat = format!("%{needle}%");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT url FROM web_research_pages WHERE url = ?1 OR url LIKE ?2 OR canonical_url LIKE ?2",
            )?;
            let urls: Vec<String> = stmt
                .query_map(params![needle, like_pat], |r| r.get::<_, String>(0))?
                .filter_map(std::result::Result::ok)
                .collect();
            let mut deleted = 0u64;
            for u in urls {
                conn.execute("DELETE FROM web_research_fts WHERE url = ?1", params![u])?;
                deleted += conn.execute(
                    "DELETE FROM web_research_pages WHERE url = ?1",
                    params![u],
                )? as u64;
            }
            Ok(deleted)
        })
    }

    pub fn clear_web_research_cache(&self) -> Result<(u64, u64)> {
        self.with_conn(|conn| {
            let queries = conn.execute("DELETE FROM web_search_cache", [])? as u64;
            conn.execute("DELETE FROM web_research_fts", [])?;
            conn.execute("DELETE FROM web_research_chunks", [])?;
            let pages = conn.execute("DELETE FROM web_research_pages", [])? as u64;
            let _ = conn.execute("DELETE FROM web_domain_profiles", []);
            let _ = conn.execute("DELETE FROM web_robots_cache", []);
            Ok((queries, pages))
        })
    }

    // ─── Crawlee-Inspired Learned Per-Domain Render Profile & Robots Cache ───

    pub fn get_web_domain_profile(&self, domain: &str) -> Result<Option<WebDomainProfile>> {
        let key = domain.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Ok(None);
        }
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT domain, render_hint, static_ok_count, js_needed_count, rate_limit_count
                 FROM web_domain_profiles
                 WHERE domain = ?1 AND expires_at > ?2",
                params![key, now_str],
                |r| {
                    let hint_str: String = r.get(1)?;
                    Ok(WebDomainProfile {
                        domain: r.get(0)?,
                        render_hint: DomainRenderHint::parse(&hint_str),
                        static_ok_count: r.get::<_, i64>(2)?.max(0) as u64,
                        js_needed_count: r.get::<_, i64>(3)?.max(0) as u64,
                        rate_limit_count: r.get::<_, i64>(4)?.max(0) as u64,
                    })
                },
            )
            .optional()
        })
    }

    pub fn record_web_domain_outcome(
        &self,
        domain: &str,
        needed_browser: bool,
        rate_limited: bool,
    ) -> Result<WebDomainProfile> {
        let key = domain.trim().to_ascii_lowercase();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let exp_str = (now + Duration::seconds(ZCRAWL_DOMAIN_PROFILE_TTL_SECS as i64)).to_rfc3339();

        self.with_conn(|conn| {
            let existing: Option<(i64, i64, i64)> = conn
                .query_row(
                    "SELECT static_ok_count, js_needed_count, rate_limit_count
                     FROM web_domain_profiles WHERE domain = ?1",
                    params![key],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let (mut s_ok, mut js_cnt, mut rl_cnt) = existing.unwrap_or((0, 0, 0));
            if rate_limited {
                rl_cnt += 1;
            } else if needed_browser {
                js_cnt += 1;
            } else {
                s_ok += 1;
            }
            // Adaptive hysteresis: classify as RequiresBrowser if JS escalations >= 1 and outnumber static hits.
            let hint = match (js_cnt, s_ok) {
                (j, s) if j > 0 && j >= s => DomainRenderHint::RequiresBrowser,
                (_, s) if s >= 2 => DomainRenderHint::StaticHttp,
                _ => DomainRenderHint::Unknown,
            };
            conn.execute(
                "INSERT OR REPLACE INTO web_domain_profiles
                 (domain, render_hint, static_ok_count, js_needed_count, rate_limit_count, updated_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![key, hint.as_str(), s_ok, js_cnt, rl_cnt, now_str, exp_str],
            )?;
            Ok(WebDomainProfile {
                domain: key,
                render_hint: hint,
                static_ok_count: s_ok.max(0) as u64,
                js_needed_count: js_cnt.max(0) as u64,
                rate_limit_count: rl_cnt.max(0) as u64,
            })
        })
    }

    pub fn get_cached_robots_txt(&self, origin: &str) -> Result<Option<String>> {
        let key = origin.trim().to_ascii_lowercase();
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT robots_txt FROM web_robots_cache
                 WHERE origin = ?1 AND expires_at > ?2",
                params![key, now_str],
                |r| r.get::<_, String>(0),
            )
            .optional()
        })
    }

    pub fn put_cached_robots_txt(&self, origin: &str, robots_txt: &str) -> Result<()> {
        let key = origin.trim().to_ascii_lowercase();
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let exp_str = (now + Duration::seconds(ZCRAWL_ROBOTS_TTL_SECS as i64)).to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO web_robots_cache (origin, robots_txt, fetched_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![key, robots_txt, now_str, exp_str],
            )?;
            Ok(())
        })
    }

    pub fn prune_expired_web_research(&self) -> Result<(u64, u64)> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let queries = conn.execute(
                "DELETE FROM web_search_cache WHERE expires_at <= ?1",
                params![now_str],
            )? as u64;
            let mut stmt =
                conn.prepare("SELECT url FROM web_research_pages WHERE expires_at <= ?1")?;
            let expired: Vec<String> = stmt
                .query_map(params![now_str], |r| r.get::<_, String>(0))?
                .filter_map(std::result::Result::ok)
                .collect();
            let mut pages = 0u64;
            for u in expired {
                conn.execute("DELETE FROM web_research_fts WHERE url = ?1", params![u])?;
                pages += conn.execute(
                    "DELETE FROM web_research_pages WHERE url = ?1",
                    params![u],
                )? as u64;
            }
            Ok((queries, pages))
        })
    }

    pub fn web_research_cache_stats(&self) -> Result<WebResearchCacheStats> {
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let cached_queries: i64 =
                conn.query_row("SELECT COUNT(*) FROM web_search_cache", [], |r| r.get(0))?;
            let expired_queries: i64 = conn.query_row(
                "SELECT COUNT(*) FROM web_search_cache WHERE expires_at <= ?1",
                params![now_str],
                |r| r.get(0),
            )?;
            let cached_pages: i64 =
                conn.query_row("SELECT COUNT(*) FROM web_research_pages", [], |r| r.get(0))?;
            let expired_pages: i64 = conn.query_row(
                "SELECT COUNT(*) FROM web_research_pages WHERE expires_at <= ?1",
                params![now_str],
                |r| r.get(0),
            )?;
            let cached_chunks: i64 =
                conn.query_row("SELECT COUNT(*) FROM web_research_chunks", [], |r| r.get(0))?;
            Ok(WebResearchCacheStats {
                cached_queries: cached_queries.max(0) as u64,
                cached_pages: cached_pages.max(0) as u64,
                cached_chunks: cached_chunks.max(0) as u64,
                expired_queries: expired_queries.max(0) as u64,
                expired_pages: expired_pages.max(0) as u64,
            })
        })
    }
}
