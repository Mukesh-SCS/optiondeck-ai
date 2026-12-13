use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::schemas::{
    AnalysisStatus, ContentAvailability, EconomicEvent, EventCategory, NewsItem, ReleaseStatus,
    ScheduledStatus, SourceReliability,
};

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serde: {0}")]
    Serde(String),
}

pub struct NewsStore {
    path: PathBuf,
}

impl NewsStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let store = Self { path };
        store.migrate()?;
        Ok(store)
    }

    fn conn(&self) -> Result<Connection, StorageError> {
        Ok(Connection::open(&self.path)?)
    }

    pub fn migrate(&self) -> Result<(), StorageError> {
        let c = self.conn()?;
        c.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS news_items (
              news_id TEXT PRIMARY KEY,
              provider TEXT NOT NULL,
              publisher TEXT NOT NULL,
              headline TEXT NOT NULL,
              source_url TEXT NOT NULL,
              summary TEXT,
              published_at TEXT,
              first_observed_at TEXT NOT NULL,
              last_retrieved_at TEXT NOT NULL,
              symbols_json TEXT NOT NULL,
              event_category TEXT NOT NULL,
              content_availability TEXT NOT NULL,
              reliability TEXT NOT NULL,
              content_hash TEXT NOT NULL,
              duplicate_group_id TEXT NOT NULL,
              analysis_status TEXT NOT NULL,
              spy_relevance_score REAL NOT NULL,
              tags_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_news_published ON news_items(published_at);
            CREATE INDEX IF NOT EXISTS idx_news_dup ON news_items(duplicate_group_id);
            CREATE INDEX IF NOT EXISTS idx_news_score ON news_items(spy_relevance_score);

            CREATE TABLE IF NOT EXISTS economic_events (
              event_id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              official_url TEXT NOT NULL,
              scheduled_at TEXT NOT NULL,
              actual_released_at TEXT,
              category TEXT NOT NULL,
              scheduled_status TEXT NOT NULL,
              release_status TEXT NOT NULL,
              actual_value TEXT,
              previous_value TEXT,
              consensus_value TEXT,
              revision_note TEXT,
              relevance TEXT NOT NULL,
              source_provenance TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_econ_sched ON economic_events(scheduled_at);

            CREATE TABLE IF NOT EXISTS news_sources (
              provider TEXT PRIMARY KEY,
              last_success_at TEXT,
              last_error TEXT,
              last_etag TEXT,
              last_modified TEXT,
              items_last_fetch INTEGER NOT NULL DEFAULT 0
            );
            "#,
        )?;
        Ok(())
    }

    /// Idempotent upsert. Preserves immutable first_observed_at.
    pub fn upsert_news(&self, item: &NewsItem) -> Result<bool, StorageError> {
        let c = self.conn()?;
        let existing: Option<String> = c
            .query_row(
                "SELECT first_observed_at FROM news_items WHERE news_id=?1",
                params![item.news_id],
                |r| r.get(0),
            )
            .optional()?;
        let is_new = existing.is_none();
        let first = existing.unwrap_or_else(|| item.first_observed_at.to_rfc3339());
        c.execute(
            r#"INSERT INTO news_items (
                news_id, provider, publisher, headline, source_url, summary,
                published_at, first_observed_at, last_retrieved_at, symbols_json,
                event_category, content_availability, reliability, content_hash,
                duplicate_group_id, analysis_status, spy_relevance_score, tags_json
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
            ON CONFLICT(news_id) DO UPDATE SET
                last_retrieved_at=excluded.last_retrieved_at,
                summary=COALESCE(excluded.summary, news_items.summary),
                spy_relevance_score=excluded.spy_relevance_score,
                tags_json=excluded.tags_json
            "#,
            params![
                item.news_id,
                item.provider,
                item.publisher,
                item.headline,
                item.source_url,
                item.summary,
                item.published_at.map(|t| t.to_rfc3339()),
                first,
                item.last_retrieved_at.to_rfc3339(),
                serde_json::to_string(&item.symbols).unwrap_or_else(|_| "[]".into()),
                format!("{:?}", item.event_category),
                format!("{:?}", item.content_availability),
                format!("{:?}", item.reliability),
                item.content_hash,
                item.duplicate_group_id,
                format!("{:?}", item.analysis_status),
                item.spy_relevance_score,
                serde_json::to_string(&item.tags).unwrap_or_else(|_| "[]".into()),
            ],
        )?;
        Ok(is_new)
    }

    pub fn list_news(&self, limit: usize, min_score: f64) -> Result<Vec<NewsItem>, StorageError> {
        let c = self.conn()?;
        let mut stmt = c.prepare(
            r#"SELECT news_id, provider, publisher, headline, source_url, summary,
                      published_at, first_observed_at, last_retrieved_at, symbols_json,
                      event_category, content_availability, reliability, content_hash,
                      duplicate_group_id, analysis_status, spy_relevance_score, tags_json
               FROM news_items
               WHERE spy_relevance_score >= ?1
               ORDER BY COALESCE(published_at, first_observed_at) DESC
               LIMIT ?2"#,
        )?;
        let rows = stmt.query_map(params![min_score, limit as i64], row_to_news)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_news(&self, id: &str) -> Result<Option<NewsItem>, StorageError> {
        let c = self.conn()?;
        c.query_row(
            r#"SELECT news_id, provider, publisher, headline, source_url, summary,
                      published_at, first_observed_at, last_retrieved_at, symbols_json,
                      event_category, content_availability, reliability, content_hash,
                      duplicate_group_id, analysis_status, spy_relevance_score, tags_json
               FROM news_items WHERE news_id=?1"#,
            params![id],
            row_to_news,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn upsert_economic_event(&self, ev: &EconomicEvent) -> Result<(), StorageError> {
        let c = self.conn()?;
        c.execute(
            r#"INSERT INTO economic_events (
                event_id, name, official_url, scheduled_at, actual_released_at, category,
                scheduled_status, release_status, actual_value, previous_value, consensus_value,
                revision_note, relevance, source_provenance
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
            ON CONFLICT(event_id) DO UPDATE SET
                scheduled_at=excluded.scheduled_at,
                actual_released_at=excluded.actual_released_at,
                scheduled_status=excluded.scheduled_status,
                release_status=excluded.release_status,
                actual_value=excluded.actual_value,
                previous_value=excluded.previous_value,
                consensus_value=excluded.consensus_value,
                revision_note=excluded.revision_note
            "#,
            params![
                ev.event_id,
                ev.name,
                ev.official_url,
                ev.scheduled_at.to_rfc3339(),
                ev.actual_released_at.map(|t| t.to_rfc3339()),
                format!("{:?}", ev.category),
                format!("{:?}", ev.scheduled_status),
                format!("{:?}", ev.release_status),
                ev.actual_value,
                ev.previous_value,
                ev.consensus_value,
                ev.revision_note,
                ev.relevance,
                ev.source_provenance,
            ],
        )?;
        Ok(())
    }

    pub fn upcoming_events(
        &self,
        now: DateTime<Utc>,
        limit: usize,
    ) -> Result<Vec<EconomicEvent>, StorageError> {
        let c = self.conn()?;
        let mut stmt = c.prepare(
            r#"SELECT event_id, name, official_url, scheduled_at, actual_released_at, category,
                      scheduled_status, release_status, actual_value, previous_value, consensus_value,
                      revision_note, relevance, source_provenance
               FROM economic_events
               WHERE scheduled_at >= ?1
               ORDER BY scheduled_at ASC LIMIT ?2"#,
        )?;
        let rows = stmt.query_map(params![now.to_rfc3339(), limit as i64], row_to_econ)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_source(
        &self,
        provider: &str,
        ok: bool,
        err: Option<&str>,
        etag: Option<&str>,
        last_mod: Option<&str>,
        count: usize,
        at: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let c = self.conn()?;
        if ok {
            c.execute(
                r#"INSERT INTO news_sources (provider, last_success_at, last_error, last_etag, last_modified, items_last_fetch)
                   VALUES (?1,?2,NULL,?3,?4,?5)
                   ON CONFLICT(provider) DO UPDATE SET
                     last_success_at=excluded.last_success_at,
                     last_error=NULL,
                     last_etag=excluded.last_etag,
                     last_modified=excluded.last_modified,
                     items_last_fetch=excluded.items_last_fetch"#,
                params![provider, at.to_rfc3339(), etag, last_mod, count as i64],
            )?;
        } else {
            c.execute(
                r#"INSERT INTO news_sources (provider, last_success_at, last_error, last_etag, last_modified, items_last_fetch)
                   VALUES (?1,NULL,?2,NULL,NULL,0)
                   ON CONFLICT(provider) DO UPDATE SET last_error=excluded.last_error"#,
                params![provider, err.unwrap_or("error")],
            )?;
        }
        Ok(())
    }
}

fn parse_dt(s: Option<String>) -> Option<DateTime<Utc>> {
    s.and_then(|x| DateTime::parse_from_rfc3339(&x).ok())
        .map(|d| d.with_timezone(&Utc))
}

fn row_to_news(r: &rusqlite::Row<'_>) -> rusqlite::Result<NewsItem> {
    Ok(NewsItem {
        news_id: r.get(0)?,
        provider: r.get(1)?,
        publisher: r.get(2)?,
        headline: r.get(3)?,
        source_url: r.get(4)?,
        summary: r.get(5)?,
        published_at: parse_dt(r.get(6)?),
        first_observed_at: parse_dt(r.get(7)?).unwrap_or_else(Utc::now),
        last_retrieved_at: parse_dt(r.get(8)?).unwrap_or_else(Utc::now),
        symbols: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
        event_category: parse_cat(&r.get::<_, String>(10)?),
        content_availability: parse_avail(&r.get::<_, String>(11)?),
        reliability: parse_rel(&r.get::<_, String>(12)?),
        content_hash: r.get(13)?,
        duplicate_group_id: r.get(14)?,
        analysis_status: parse_analysis(&r.get::<_, String>(15)?),
        spy_relevance_score: r.get(16)?,
        tags: serde_json::from_str(&r.get::<_, String>(17)?).unwrap_or_default(),
    })
}

fn row_to_econ(r: &rusqlite::Row<'_>) -> rusqlite::Result<EconomicEvent> {
    Ok(EconomicEvent {
        event_id: r.get(0)?,
        name: r.get(1)?,
        official_url: r.get(2)?,
        scheduled_at: parse_dt(r.get(3)?).unwrap_or_else(Utc::now),
        actual_released_at: parse_dt(r.get(4)?),
        category: parse_cat(&r.get::<_, String>(5)?),
        scheduled_status: parse_sched(&r.get::<_, String>(6)?),
        release_status: parse_rel_status(&r.get::<_, String>(7)?),
        actual_value: r.get(8)?,
        previous_value: r.get(9)?,
        consensus_value: r.get(10)?,
        revision_note: r.get(11)?,
        relevance: r.get(12)?,
        source_provenance: r.get(13)?,
    })
}

fn parse_cat(s: &str) -> EventCategory {
    match s {
        "MonetaryPolicy" => EventCategory::MonetaryPolicy,
        "Inflation" => EventCategory::Inflation,
        "Employment" => EventCategory::Employment,
        "Growth" => EventCategory::Growth,
        "Treasury" => EventCategory::Treasury,
        "EquityIndex" => EventCategory::EquityIndex,
        "Earnings" => EventCategory::Earnings,
        "Geopolitical" => EventCategory::Geopolitical,
        "Regulatory" => EventCategory::Regulatory,
        "SystemicRisk" => EventCategory::SystemicRisk,
        _ => EventCategory::Other,
    }
}
fn parse_avail(s: &str) -> ContentAvailability {
    match s {
        "FullText" => ContentAvailability::FullText,
        "Excerpt" => ContentAvailability::Excerpt,
        "LinkOnly" => ContentAvailability::LinkOnly,
        "Unavailable" => ContentAvailability::Unavailable,
        _ => ContentAvailability::HeadlineOnly,
    }
}
fn parse_rel(s: &str) -> SourceReliability {
    match s {
        "Official" => SourceReliability::Official,
        "MajorWire" => SourceReliability::MajorWire,
        "Syndicated" => SourceReliability::Syndicated,
        "Unofficial" => SourceReliability::Unofficial,
        _ => SourceReliability::Unknown,
    }
}
fn parse_analysis(s: &str) -> AnalysisStatus {
    match s {
        "Analyzed" => AnalysisStatus::Analyzed,
        "SkippedIrrelevant" => AnalysisStatus::SkippedIrrelevant,
        "Failed" => AnalysisStatus::Failed,
        _ => AnalysisStatus::Pending,
    }
}
fn parse_sched(s: &str) -> ScheduledStatus {
    match s {
        "Tentative" => ScheduledStatus::Tentative,
        "Postponed" => ScheduledStatus::Postponed,
        "Cancelled" => ScheduledStatus::Cancelled,
        "Unknown" => ScheduledStatus::Unknown,
        _ => ScheduledStatus::Scheduled,
    }
}
fn parse_rel_status(s: &str) -> ReleaseStatus {
    match s {
        "Released" => ReleaseStatus::Released,
        "Delayed" => ReleaseStatus::Delayed,
        "Unavailable" => ReleaseStatus::Unavailable,
        "PastScheduledUnverified" | "PAST_SCHEDULED_UNVERIFIED" => {
            ReleaseStatus::PastScheduledUnverified
        }
        _ => ReleaseStatus::Upcoming,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schemas::*;

    #[test]
    fn upsert_preserves_first_observed() {
        let dir = tempfile::tempdir().unwrap();
        let store = NewsStore::open(dir.path().join("n.db")).unwrap();
        let t0 = Utc::now();
        let mut item = NewsItem {
            news_id: "abc".into(),
            provider: "fed".into(),
            publisher: "Federal Reserve".into(),
            headline: "Test".into(),
            source_url: "https://example.com".into(),
            summary: None,
            published_at: Some(t0),
            first_observed_at: t0,
            last_retrieved_at: t0,
            symbols: vec!["SPY".into()],
            event_category: EventCategory::MonetaryPolicy,
            content_availability: ContentAvailability::HeadlineOnly,
            reliability: SourceReliability::Official,
            content_hash: "h".into(),
            duplicate_group_id: "d".into(),
            analysis_status: AnalysisStatus::Pending,
            spy_relevance_score: 0.8,
            tags: vec![],
        };
        assert!(store.upsert_news(&item).unwrap());
        item.last_retrieved_at = t0 + chrono::Duration::hours(1);
        item.summary = Some("later".into());
        assert!(!store.upsert_news(&item).unwrap());
        let got = store.get_news("abc").unwrap().unwrap();
        assert_eq!(got.first_observed_at, t0);
        assert_eq!(got.summary.as_deref(), Some("later"));
    }
}
