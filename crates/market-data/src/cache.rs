use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use optiondesk_core::{CandleSeries, DataState, ProviderHealth, Timeframe};
use parking_lot::RwLock;

use crate::MarketSnapshot;

#[derive(Debug, Clone)]
struct CacheEntry {
    snapshot: MarketSnapshot,
    stored_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct TfHealth {
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_exchange_update: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub healthy: bool,
}

#[derive(Debug, Default)]
pub struct MarketCache {
    inner: RwLock<HashMap<(String, String), CacheEntry>>,
    last_success: RwLock<Option<DateTime<Utc>>>,
    last_error: RwLock<Option<String>>,
    /// Per (symbol, timeframe) provider health.
    tf_health: RwLock<HashMap<(String, String), TfHealth>>,
    /// Wall-clock seconds after which DELAYED Yahoo data becomes STALE (age vs exchange ts).
    stale_after_secs: RwLock<f64>,
}

impl MarketCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn with_stale_after(self: &Arc<Self>, secs: f64) -> Arc<Self> {
        *self.stale_after_secs.write() = secs.max(60.0);
        Arc::clone(self)
    }

    pub fn set_stale_after(&self, secs: f64) {
        *self.stale_after_secs.write() = secs.max(60.0);
    }

    /// Return a snapshot with **dynamically recomputed** freshness vs wall clock.
    /// Does not invent candles. Preserves SIMULATED / HISTORICAL / UNAVAILABLE base types.
    pub fn get(&self, symbol: &str, timeframe: Timeframe) -> Option<MarketSnapshot> {
        let key = (symbol.to_ascii_uppercase(), timeframe.as_str().to_string());
        let entry = self.inner.read().get(&key)?.clone();
        Some(self.refresh_provenance(entry.snapshot, entry.stored_at, Utc::now()))
    }

    /// Raw cached snapshot without freshness rewrite (tests / internal).
    pub fn get_raw(&self, symbol: &str, timeframe: Timeframe) -> Option<MarketSnapshot> {
        let key = (symbol.to_ascii_uppercase(), timeframe.as_str().to_string());
        self.inner.read().get(&key).map(|e| e.snapshot.clone())
    }

    fn refresh_provenance(
        &self,
        mut snap: MarketSnapshot,
        stored_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> MarketSnapshot {
        let stale_after = *self.stale_after_secs.read();
        if stale_after <= 0.0 {
            // default if never configured
        }
        let stale_after = if stale_after <= 0.0 {
            900.0
        } else {
            stale_after
        };

        let exchange_ts = snap
            .provenance
            .exchange_timestamp
            .or(snap.quote.exchange_timestamp);

        // Age of exchange data vs now (not vs original retrieval alone)
        let exchange_age = exchange_ts.map(|ts| (now - ts).num_milliseconds() as f64 / 1000.0);
        // Age of last successful retrieval
        let retrieval_age = (now - snap.provenance.retrieved_at).num_milliseconds() as f64 / 1000.0;
        let cache_age = (now - stored_at).num_milliseconds() as f64 / 1000.0;

        // Latest completed candle age (open + bar length approximation from timeframe string)
        let candle_age = snap.candles.candles.last().map(|c| {
            let close_approx = c.time as f64
                + match snap.timeframe.as_str() {
                    "1m" => 60.0,
                    "5m" => 300.0,
                    "15m" => 900.0,
                    "30m" => 1800.0,
                    "1h" => 3600.0,
                    "1d" => 86400.0,
                    _ => 300.0,
                };
            now.timestamp() as f64 - close_approx
        });

        snap.provenance.data_age_seconds = exchange_age;

        let provider_error = self.last_error.read().clone();
        let had_error = provider_error.is_some();

        match snap.provenance.state {
            DataState::Simulated | DataState::Historical | DataState::Unavailable => {
                // Keep classification; annotate age only
            }
            DataState::Live => {
                // Yahoo must never stay LIVE — defensive
                snap.provenance.state = DataState::Delayed;
                snap.provenance.warnings.push(
                    "LIVE reclassified to DELAYED — free Yahoo feed is not verified real-time"
                        .into(),
                );
            }
            DataState::Delayed | DataState::Stale => {
                // Quote age for live/stale eligibility uses exchange timestamp only —
                // never substitute retrieval time for a missing exchange quote stamp.
                let quote_age_for_eligibility = exchange_age;
                if exchange_ts.is_none() {
                    let msg = "Exchange quote timestamp missing — retrieval time not used for live eligibility";
                    if !snap
                        .provenance
                        .warnings
                        .iter()
                        .any(|w| w.contains("Exchange quote timestamp missing"))
                    {
                        snap.provenance.warnings.push(msg.into());
                    }
                }
                let stale_by_quote = quote_age_for_eligibility
                    .map(|age| age > stale_after)
                    .unwrap_or(false);
                let stale_by_outage = had_error && cache_age > 120.0;
                let stale_by_retrieval_without_exchange =
                    exchange_ts.is_none() && retrieval_age > stale_after;
                if stale_by_quote || stale_by_outage || stale_by_retrieval_without_exchange {
                    if snap.provenance.state != DataState::Stale {
                        snap.provenance.warnings.push(format!(
                            "Cache freshness: exchange_age={:?}s retrieval_age={:.0}s cache_age={:.0}s stale_after={:.0}s",
                            exchange_age, retrieval_age, cache_age, stale_after
                        ));
                    }
                    snap.provenance.state = DataState::Stale;
                } else if !had_error {
                    snap.provenance.state = DataState::Delayed;
                }
            }
        }

        if had_error {
            snap.provenance.provider_health = ProviderHealth::Degraded;
            if let Some(err) = provider_error {
                let msg = format!("Provider last error retained in cache view: {err}");
                if !snap.provenance.warnings.iter().any(|w| w == &msg) {
                    snap.provenance.warnings.push(msg);
                }
            }
        }

        if let Some(ca) = candle_age {
            if ca.is_finite() && ca > stale_after * 2.0 {
                snap.provenance.warnings.push(format!(
                    "Latest candle age ~{:.0}s — expected after close or delayed feed",
                    ca
                ));
            }
        }

        // After regular session close, stale last-session prices are expected — label clearly
        if matches!(
            snap.status.session,
            optiondesk_core::MarketSession::Closed
                | optiondesk_core::MarketSession::Weekend
                | optiondesk_core::MarketSession::AfterHours
        ) {
            let note =
                "Market session not open — showing last available session prices (not a new quote)";
            if !snap
                .provenance
                .warnings
                .iter()
                .any(|w| w.contains("last available session"))
            {
                snap.provenance.warnings.push(note.into());
            }
        }

        snap.live_allowed = false;
        snap
    }

    pub fn put(&self, snapshot: MarketSnapshot) {
        let key = (
            snapshot.symbol.to_ascii_uppercase(),
            snapshot.timeframe.clone(),
        );
        let now = Utc::now();
        *self.last_success.write() = Some(now);
        *self.last_error.write() = None;
        {
            let mut h = self.tf_health.write();
            h.insert(
                key.clone(),
                TfHealth {
                    last_success_at: Some(now),
                    last_exchange_update: snapshot.provenance.exchange_timestamp,
                    last_error: None,
                    healthy: true,
                },
            );
        }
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
        let key = (series.symbol.to_ascii_uppercase(), series.timeframe.clone());
        if let Some(entry) = guard.get_mut(&key) {
            entry.snapshot.candles = series;
            entry.stored_at = Utc::now();
        }
    }

    pub fn mark_error(&self, err: impl Into<String>) {
        let msg = err.into();
        *self.last_error.write() = Some(msg.clone());
        // Mark all TF health degraded but keep snapshots
        let mut h = self.tf_health.write();
        for v in h.values_mut() {
            v.healthy = false;
            v.last_error = Some(msg.clone());
        }
    }

    pub fn mark_tf_error(&self, symbol: &str, timeframe: Timeframe, err: impl Into<String>) {
        let key = (symbol.to_ascii_uppercase(), timeframe.as_str().to_string());
        let msg = err.into();
        *self.last_error.write() = Some(msg.clone());
        let mut h = self.tf_health.write();
        let entry = h.entry(key).or_default();
        entry.healthy = false;
        entry.last_error = Some(msg);
    }

    pub fn last_successful_update(&self) -> Option<DateTime<Utc>> {
        *self.last_success.read()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.read().clone()
    }

    pub fn tf_health_snapshot(&self) -> HashMap<String, TfHealth> {
        self.tf_health
            .read()
            .iter()
            .map(|((sym, tf), h)| (format!("{sym}:{tf}"), h.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use optiondesk_core::{
        Candle, CandleSeries, DataProvenance, MarketSession, MarketStatus, UnderlyingQuote,
    };

    fn sample_snap(
        state: DataState,
        exchange: DateTime<Utc>,
        retrieved: DateTime<Utc>,
    ) -> MarketSnapshot {
        let provenance = DataProvenance {
            state,
            source: "yahoo".into(),
            exchange_timestamp: Some(exchange),
            retrieved_at: retrieved,
            data_age_seconds: Some((retrieved - exchange).num_seconds() as f64),
            known_feed_delay_seconds: Some(900.0),
            provider_health: ProviderHealth::Healthy,
            warnings: vec![],
        };
        MarketSnapshot {
            symbol: "SPY".into(),
            timeframe: "5m".into(),
            quote: UnderlyingQuote {
                symbol: "SPY".into(),
                price: Some(500.0),
                open: None,
                high: None,
                low: None,
                close: None,
                previous_close: None,
                change: None,
                change_percent: None,
                volume: None,
                exchange_timestamp: Some(exchange),
                provenance: provenance.clone(),
            },
            candles: CandleSeries {
                symbol: "SPY".into(),
                timeframe: "5m".into(),
                candles: vec![Candle {
                    time: exchange.timestamp() - 300,
                    open: 1.0,
                    high: 1.0,
                    low: 1.0,
                    close: 1.0,
                    volume: Some(1.0),
                    incomplete: false,
                }],
            },
            status: MarketStatus {
                symbol: "SPY".into(),
                session: MarketSession::Closed,
                is_open: false,
                timezone: "America/New_York".into(),
                as_of: retrieved,
                as_of_ny: "test".into(),
                next_regular_open_ny: None,
                notes: vec![],
            },
            provenance,
            previous_session_high: None,
            previous_session_low: None,
            live_allowed: false,
            reason: "test".into(),
            last_successful_update: Some(retrieved),
        }
    }

    #[test]
    fn delayed_becomes_stale_as_wall_clock_advances() {
        let cache = MarketCache::new();
        cache.set_stale_after(900.0);
        let retrieved = Utc.with_ymd_and_hms(2026, 12, 12, 21, 0, 0).unwrap();
        let exchange = retrieved - chrono::Duration::seconds(100);
        let snap = sample_snap(DataState::Delayed, exchange, retrieved);
        cache.put(snap);
        // Simulate reading much later without new put — use get_raw + refresh with future now
        let raw = cache.get_raw("SPY", Timeframe::M5).unwrap();
        let later = retrieved + chrono::Duration::seconds(10_000);
        let entry_stored = retrieved;
        let fresh = cache.refresh_provenance(raw, entry_stored, later);
        assert_eq!(fresh.provenance.state, DataState::Stale);
        assert!(fresh.provenance.data_age_seconds.unwrap() > 900.0);
    }

    #[test]
    fn provider_error_marks_degraded_but_keeps_candles() {
        let cache = MarketCache::new();
        cache.set_stale_after(900.0);
        let now = Utc.with_ymd_and_hms(2026, 12, 12, 18, 0, 0).unwrap();
        let snap = sample_snap(DataState::Delayed, now - chrono::Duration::seconds(60), now);
        let n = snap.candles.candles.len();
        cache.put(snap);
        cache.mark_error("yahoo timeout");
        let got = cache.get("SPY", Timeframe::M5).unwrap();
        assert_eq!(got.candles.candles.len(), n);
        assert_eq!(got.provenance.provider_health, ProviderHealth::Degraded);
    }
}
