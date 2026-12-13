//! Market news ingestion, economic calendar, and relevance filtering.

pub mod economic;
pub mod normalize;
pub mod provider;
pub mod relevance;
pub mod rss;
pub mod schemas;
pub mod storage;

pub use economic::{parse_ics_vevents, proximity_hours, seed_known_fomc_2025_2026};
pub use provider::{NewsIngestor, NewsProvider, RssHttpProvider};
pub use relevance::{classify_category, is_relevant, score_spy_relevance};
pub use rss::{parse_rfc2822_or_iso, parse_rss_or_atom};
pub use schemas::*;
pub use storage::NewsStore;

use chrono::Utc;

/// Seed official calendar events into the store (idempotent).
pub fn seed_economic_calendar(store: &NewsStore) -> Result<usize, storage::StorageError> {
    let now = Utc::now();
    let mut n = 0usize;
    for ev in seed_known_fomc_2025_2026(now) {
        store.upsert_economic_event(&ev)?;
        n += 1;
    }
    Ok(n)
}
