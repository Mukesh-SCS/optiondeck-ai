use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionEventKind {
    StateChanged,
    AlertCreated,
    AlertAcknowledged,
    AnalysisStarted,
    AnalysisCompleted,
    MessageCreated,
    ProviderChanged,
    SessionSummary,
    SettingsChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionBusEvent {
    pub kind: CompanionEventKind,
    pub payload: serde_json::Value,
}

/// Canonical research/market inputs the companion may observe (not invent).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedResearchEvent {
    pub event_type: String,
    pub signal_id: Option<String>,
    pub from_state: Option<String>,
    pub to_state: Option<String>,
    pub directional_state: Option<String>,
    pub market_regime: Option<String>,
    pub live_options_ok: Option<bool>,
    pub risk_reasons: Vec<String>,
    pub note: Option<String>,
    pub symbol: String,
    pub strategy: Option<String>,
    pub data_state: Option<String>,
    pub session: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservedMarketHealth {
    pub provider_healthy: bool,
    pub data_state: String,
    pub session: String,
    pub symbol: String,
}
