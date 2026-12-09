use async_trait::async_trait;
use optiondesk_core::{CandleSeries, MarketStatus, Timeframe, UnderlyingQuote};
use serde::{Deserialize, Serialize};

use crate::{MarketSnapshot, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketDataCapabilities {
    pub provider: String,
    pub historical_candles: bool,
    pub latest_quotes: bool,
    pub options_chain: bool,
    pub realtime_entitled: bool,
    pub typical_delay_seconds: Option<f64>,
    pub supported_timeframes: Vec<String>,
}

#[async_trait]
pub trait MarketDataProvider: Send + Sync {
    fn name(&self) -> &str;
    fn capabilities(&self) -> MarketDataCapabilities;

    async fn health(&self) -> Result<bool>;

    async fn candles(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        range: Option<&str>,
    ) -> Result<CandleSeries>;

    async fn quote(&self, symbol: &str) -> Result<UnderlyingQuote>;

    async fn market_status(&self, symbol: &str) -> Result<MarketStatus>;

    async fn snapshot(&self, symbol: &str, timeframe: Timeframe) -> Result<MarketSnapshot>;
}
