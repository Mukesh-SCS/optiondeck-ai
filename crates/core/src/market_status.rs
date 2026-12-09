use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MarketSession {
    PreMarket,
    Regular,
    AfterHours,
    Closed,
    Holiday,
    EarlyClose,
    Weekend,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketStatus {
    pub symbol: String,
    pub session: MarketSession,
    pub is_open: bool,
    pub timezone: String,
    pub as_of: DateTime<Utc>,
    pub as_of_ny: String,
    pub next_regular_open_ny: Option<String>,
    pub notes: Vec<String>,
}
