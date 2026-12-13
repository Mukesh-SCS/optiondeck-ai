use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use optiondesk_core::Timeframe;
use parking_lot::RwLock;
use tokio::sync::broadcast;
use tracing::{info, warn};

use crate::cache::MarketCache;
use crate::provider::MarketDataProvider;
use crate::snapshot::MarketSnapshot;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", content = "payload")]
#[allow(clippy::large_enum_variant)]
pub enum MarketEvent {
    #[serde(rename = "market.snapshot")]
    Snapshot(MarketSnapshot),
    #[serde(rename = "provider.status.changed")]
    ProviderStatus {
        provider: String,
        healthy: bool,
        message: String,
    },
    #[serde(rename = "market.status.changed")]
    StatusChanged(optiondesk_core::MarketStatus),
}

/// Poller keeps a **strategy** feed (always M5) independent of per-client chart timeframe.
pub struct MarketPoller {
    provider: Arc<dyn MarketDataProvider>,
    cache: Arc<MarketCache>,
    symbol: String,
    /// Default chart timeframe hint only (REST without query). Not a global visual lock.
    chart_timeframe: RwLock<Timeframe>,
    /// Active chart TF subscriptions across connected clients.
    subscribed_chart_tfs: RwLock<HashSet<Timeframe>>,
    interval: Duration,
    tx: broadcast::Sender<MarketEvent>,
    last_m5_success_at: RwLock<Option<Instant>>,
    m5_interval_ms: RwLock<Option<u64>>,
}

impl MarketPoller {
    pub fn new(
        provider: Arc<dyn MarketDataProvider>,
        cache: Arc<MarketCache>,
        symbol: impl Into<String>,
        chart_timeframe: Timeframe,
        poll_interval_seconds: u64,
    ) -> (Self, broadcast::Receiver<MarketEvent>) {
        let (tx, rx) = broadcast::channel(64);
        (
            Self {
                provider,
                cache,
                symbol: symbol.into(),
                chart_timeframe: RwLock::new(chart_timeframe),
                subscribed_chart_tfs: RwLock::new(HashSet::new()),
                interval: Duration::from_secs(poll_interval_seconds.max(5)),
                tx,
                last_m5_success_at: RwLock::new(None),
                m5_interval_ms: RwLock::new(None),
            },
            rx,
        )
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MarketEvent> {
        self.tx.subscribe()
    }

    /// Register a client visual timeframe without replacing other clients' subscriptions.
    pub fn subscribe_chart_timeframe(&self, tf: Timeframe) {
        self.subscribed_chart_tfs.write().insert(tf);
        *self.chart_timeframe.write() = tf;
    }

    pub fn unsubscribe_chart_timeframe(&self, tf: Timeframe) {
        self.subscribed_chart_tfs.write().remove(&tf);
    }

    /// Chart-only preference for default REST. Never changes the canonical M5 strategy schedule.
    pub fn set_chart_timeframe(&self, tf: Timeframe) {
        self.subscribe_chart_timeframe(tf);
    }

    pub fn chart_timeframe(&self) -> Timeframe {
        *self.chart_timeframe.read()
    }

    pub fn set_timeframe(&self, tf: Timeframe) {
        self.set_chart_timeframe(tf);
    }

    pub fn timeframe(&self) -> Timeframe {
        self.chart_timeframe()
    }

    pub fn strategy_timeframe() -> Timeframe {
        Timeframe::M5
    }

    pub fn last_m5_interval_ms(&self) -> Option<u64> {
        *self.m5_interval_ms.read()
    }

    async fn fetch_tf(&self, tf: Timeframe) -> Result<MarketSnapshot, crate::MarketDataError> {
        let mut snap = self.provider.snapshot(&self.symbol, tf).await?;
        snap.last_successful_update = Some(chrono::Utc::now());
        self.cache.put(snap.clone());
        if tf == Timeframe::M5 {
            let now = Instant::now();
            if let Some(prev) = *self.last_m5_success_at.read() {
                *self.m5_interval_ms.write() = Some(now.duration_since(prev).as_millis() as u64);
            }
            *self.last_m5_success_at.write() = Some(now);
        }
        let _ = self.tx.send(MarketEvent::Snapshot(snap.clone()));
        let _ = self
            .tx
            .send(MarketEvent::StatusChanged(snap.status.clone()));
        Ok(snap)
    }

    /// Refresh canonical strategy M5 first, then supporting + subscribed chart TFs concurrently.
    pub async fn refresh_once(&self) -> Result<MarketSnapshot, crate::MarketDataError> {
        let strategy = match self.fetch_tf(Timeframe::M5).await {
            Ok(s) => {
                let _ = self.tx.send(MarketEvent::ProviderStatus {
                    provider: self.provider.name().into(),
                    healthy: true,
                    message: "M5 strategy feed refreshed".into(),
                });
                s
            }
            Err(e) => {
                self.cache.mark_error(e.to_string());
                self.cache
                    .mark_tf_error(&self.symbol, Timeframe::M5, e.to_string());
                let _ = self.tx.send(MarketEvent::ProviderStatus {
                    provider: self.provider.name().into(),
                    healthy: false,
                    message: e.to_string(),
                });
                return Err(e);
            }
        };

        let mut extras: HashSet<Timeframe> = [Timeframe::M1, Timeframe::M15, Timeframe::H1]
            .into_iter()
            .collect();
        {
            let subs = self.subscribed_chart_tfs.read();
            for tf in subs.iter() {
                extras.insert(*tf);
            }
            extras.insert(self.chart_timeframe());
        }
        extras.remove(&Timeframe::M5);

        // Bounded concurrency: join all optional TFs without serial sleep between them
        let mut handles = Vec::new();
        for tf in extras {
            let this_provider = self.provider.clone();
            let symbol = self.symbol.clone();
            let cache = self.cache.clone();
            let tx = self.tx.clone();
            handles.push(tokio::spawn(async move {
                match this_provider.snapshot(&symbol, tf).await {
                    Ok(mut snap) => {
                        snap.last_successful_update = Some(chrono::Utc::now());
                        cache.put(snap.clone());
                        let _ = tx.send(MarketEvent::Snapshot(snap));
                        Ok::<_, String>(tf)
                    }
                    Err(e) => {
                        cache.mark_tf_error(&symbol, tf, e.to_string());
                        Err(format!("{tf:?}: {e}"))
                    }
                }
            }));
        }
        for h in handles {
            match h.await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => warn!(error = %e, "optional TF refresh failed"),
                Err(e) => warn!(error = %e, "optional TF task join failed"),
            }
        }

        Ok(strategy)
    }

    /// On-demand chart refresh for one client TF without dropping other subscriptions.
    pub async fn refresh_chart(
        &self,
        tf: Timeframe,
    ) -> Result<MarketSnapshot, crate::MarketDataError> {
        self.subscribe_chart_timeframe(tf);
        self.fetch_tf(tf).await
    }

    pub fn spawn(self: Arc<Self>) {
        tokio::spawn(async move {
            info!(
                provider = self.provider.name(),
                symbol = %self.symbol,
                interval_secs = self.interval.as_secs(),
                strategy_tf = %Timeframe::M5,
                "market poller started (strategy feed independent of chart TF; concurrent supporting TFs)"
            );
            loop {
                let started = Instant::now();
                if let Err(e) = self.refresh_once().await {
                    warn!(error = %e, "market poll failed — retaining last cache with dynamic freshness");
                }
                let elapsed = started.elapsed();
                if let Some(remaining) = self.interval.checked_sub(elapsed) {
                    tokio::time::sleep(remaining).await;
                } else {
                    // Refresh took longer than interval — proceed immediately but log
                    warn!(
                        elapsed_ms = elapsed.as_millis() as u64,
                        target_ms = self.interval.as_millis() as u64,
                        "poll cycle exceeded target interval"
                    );
                }
            }
        });
    }
}
