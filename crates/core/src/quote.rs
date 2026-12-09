use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::DataProvenance;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderlyingQuote {
    pub symbol: String,
    pub price: Option<f64>,
    pub open: Option<f64>,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub close: Option<f64>,
    pub previous_close: Option<f64>,
    pub change: Option<f64>,
    pub change_percent: Option<f64>,
    pub volume: Option<f64>,
    pub exchange_timestamp: Option<DateTime<Utc>>,
    pub provenance: DataProvenance,
}

impl UnderlyingQuote {
    pub fn unavailable(symbol: impl Into<String>, provenance: DataProvenance) -> Self {
        Self {
            symbol: symbol.into(),
            price: None,
            open: None,
            high: None,
            low: None,
            close: None,
            previous_close: None,
            change: None,
            change_percent: None,
            volume: None,
            exchange_timestamp: None,
            provenance,
        }
    }
}
