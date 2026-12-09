use chrono::{DateTime, Utc};
use optiondesk_core::{
    CandleSeries, DataProvenance, MarketStatus, UnderlyingQuote,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub symbol: String,
    pub timeframe: String,
    pub quote: UnderlyingQuote,
    pub candles: CandleSeries,
    pub status: MarketStatus,
    pub provenance: DataProvenance,
    pub previous_session_high: Option<f64>,
    pub previous_session_low: Option<f64>,
    pub live_allowed: bool,
    pub reason: String,
    pub last_successful_update: Option<DateTime<Utc>>,
}
