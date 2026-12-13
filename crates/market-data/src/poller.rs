use std::sync::Arc;
use std::time::Duration;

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
    /// Default chart timeframe for clients that have not chosen one yet (does not drive strategy).
    chart_timeframe: RwLock<Timeframe>,
    interval: Duration,
    tx: broadcast::Sender<MarketEvent>,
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
                interval: Duration::from_secs(poll_interval_seconds.max(5)),
                tx,
            },
            rx,
        )
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MarketEvent> {
        self.tx.subscribe()
    }

    /// Chart-only preference. Never changes the canonical M5 strategy schedule.
    pub fn set_chart_timeframe(&self, tf: Timeframe) {
        *self.chart_timeframe.write() = tf;
    }

    pub fn chart_timeframe(&self) -> Timeframe {
        *self.chart_timeframe.read()
    }

    /// Deprecated alias — does **not** alter strategy feed.
    pub fn set_timeframe(&self, tf: Timeframe) {
        self.set_chart_timeframe(tf);
    }

    pub fn timeframe(&self) -> Timeframe {
        self.chart_timeframe()
    }

    pub fn strategy_timeframe() -> Timeframe {
        Timeframe::M5
    }

    async fn fetch_tf(&self, tf: Timeframe) -> Result<MarketSnapshot, crate::MarketDataError> {
        let mut snap = self.provider.snapshot(&self.symbol, tf).await?;
        snap.last_successful_update = Some(chrono::Utc::now());
        self.cache.put(snap.clone());
        let _ = self.tx.send(MarketEvent::Snapshot(snap.clone()));
        let _ = self
            .tx
            .send(MarketEvent::StatusChanged(snap.status.clone()));
        Ok(snap)
    }

    /// Refresh canonical strategy M5 plus supporting TFs and the current chart TF.
    pub async fn refresh_once(&self) -> Result<MarketSnapshot, crate::MarketDataError> {
        // Always refresh strategy feed first
        let strategy = match self.fetch_tf(Timeframe::M5).await {
            Ok(s) => s,
            Err(e) => {
                self.cache.mark_error(e.to_string());
                let _ = self.tx.send(MarketEvent::ProviderStatus {
                    provider: self.provider.name().into(),
                    healthy: false,
                    message: e.to_string(),
                });
                return Err(e);
            }
        };

        // Supporting strategy context (best-effort)
        for tf in [Timeframe::M1, Timeframe::M15, Timeframe::H1] {
            if let Err(e) = self.fetch_tf(tf).await {
                warn!(?tf, error = %e, "optional strategy TF refresh failed");
            }
        }

        // Chart TF if different from M5
        let chart = self.chart_timeframe();
        if chart != Timeframe::M5 {
            if let Err(e) = self.fetch_tf(chart).await {
                warn!(?chart, error = %e, "chart TF refresh failed");
            }
        }

        Ok(strategy)
    }

    /// On-demand chart refresh without changing strategy cadence.
    pub async fn refresh_chart(
        &self,
        tf: Timeframe,
    ) -> Result<MarketSnapshot, crate::MarketDataError> {
        self.set_chart_timeframe(tf);
        self.fetch_tf(tf).await
    }

    pub fn spawn(self: Arc<Self>) {
        tokio::spawn(async move {
            info!(
                provider = self.provider.name(),
                symbol = %self.symbol,
                interval_secs = self.interval.as_secs(),
                strategy_tf = %Timeframe::M5,
                "market poller started (strategy feed independent of chart TF)"
            );
            loop {
                if let Err(e) = self.refresh_once().await {
                    warn!(error = %e, "market poll failed — retaining last cache");
                }
                tokio::time::sleep(self.interval).await;
            }
        });
    }
}
