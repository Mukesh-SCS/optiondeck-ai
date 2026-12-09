use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use optiondesk_core::{CandleSeries, Timeframe};
use parking_lot::RwLock;

use crate::MarketSnapshot;

#[derive(Debug, Clone)]
struct CacheEntry {
    snapshot: MarketSnapshot,
    stored_at: DateTime<Utc>,
}

#[derive(Debug, Default)]
pub struct MarketCache {
    inner: RwLock<HashMap<(String, String), CacheEntry>>,
    last_success: RwLock<Option<DateTime<Utc>>>,
    last_error: RwLock<Option<String>>,
}

impl MarketCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn get(&self, symbol: &str, timeframe: Timeframe) -> Option<MarketSnapshot> {
        let key = (symbol.to_ascii_uppercase(), timeframe.as_str().to_string());
        self.inner.read().get(&key).map(|e| e.snapshot.clone())
    }

    pub fn put(&self, snapshot: MarketSnapshot) {
        let key = (
            snapshot.symbol.to_ascii_uppercase(),
            snapshot.timeframe.clone(),
        );
        let now = Utc::now();
        *self.last_success.write() = Some(now);
        *self.last_error.write() = None;
        self.inner.write().insert(
            key,
            CacheEntry {
                snapshot,
                stored_at: now,
            },
        );
    }

    pub fn put_series(&self, series: CandleSeries) {
        let mut guard = self.inner.write();
        let key = (
            series.symbol.to_ascii_uppercase(),
            series.timeframe.clone(),
        );
        if let Some(entry) = guard.get_mut(&key) {
            entry.snapshot.candles = series;
            entry.stored_at = Utc::now();
        }
    }

    pub fn mark_error(&self, err: impl Into<String>) {
        *self.last_error.write() = Some(err.into());
    }

    pub fn last_successful_update(&self) -> Option<DateTime<Utc>> {
        *self.last_success.read()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.read().clone()
    }
}
