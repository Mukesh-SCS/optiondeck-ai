use std::sync::Arc;
use std::time::Duration;

use optiondesk_core::Timeframe;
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

pub struct MarketPoller {
    provider: Arc<dyn MarketDataProvider>,
    cache: Arc<MarketCache>,
    symbol: String,
    timeframe: parking_lot::RwLock<Timeframe>,
    interval: Duration,
    tx: broadcast::Sender<MarketEvent>,
}

impl MarketPoller {
    pub fn new(
        provider: Arc<dyn MarketDataProvider>,
        cache: Arc<MarketCache>,
        symbol: impl Into<String>,
        timeframe: Timeframe,
        poll_interval_seconds: u64,
    ) -> (Self, broadcast::Receiver<MarketEvent>) {
        let (tx, rx) = broadcast::channel(64);
        (
            Self {
                provider,
                cache,
                symbol: symbol.into(),
                timeframe: parking_lot::RwLock::new(timeframe),
                interval: Duration::from_secs(poll_interval_seconds.max(5)),
                tx,
            },
            rx,
        )
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MarketEvent> {
        self.tx.subscribe()
    }

    pub fn set_timeframe(&self, tf: Timeframe) {
        *self.timeframe.write() = tf;
    }

    pub fn timeframe(&self) -> Timeframe {
        *self.timeframe.read()
    }

    pub async fn refresh_once(&self) -> Result<MarketSnapshot, crate::MarketDataError> {
        let tf = self.timeframe();
        match self.provider.snapshot(&self.symbol, tf).await {
            Ok(mut snap) => {
                snap.last_successful_update = Some(chrono::Utc::now());
                self.cache.put(snap.clone());
                let _ = self.tx.send(MarketEvent::Snapshot(snap.clone()));
                let _ = self
                    .tx
                    .send(MarketEvent::StatusChanged(snap.status.clone()));
                Ok(snap)
            }
            Err(e) => {
                self.cache.mark_error(e.to_string());
                let _ = self.tx.send(MarketEvent::ProviderStatus {
                    provider: self.provider.name().into(),
                    healthy: false,
                    message: e.to_string(),
                });
                Err(e)
            }
        }
    }

    pub fn spawn(self: Arc<Self>) {
        tokio::spawn(async move {
            info!(
                provider = self.provider.name(),
                symbol = %self.symbol,
                interval_secs = self.interval.as_secs(),
                "market poller started"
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
