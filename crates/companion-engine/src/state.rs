use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::alerts::CompanionAlert;

/// Visual / locomotion animation — independent of market intelligence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PhysicalAnimState {
    #[default]
    Idle,
    Blinking,
    WalkingLeft,
    WalkingRight,
    Running,
    Jumping,
    Sitting,
    Sleeping,
    WakingUp,
    LookingAround,
    InspectingChart,
    Thinking,
    ReadingNews,
    Pointing,
    Warning,
    Greeting,
    Dragged,
}

/// Market-facing companion intelligence — driven only by real backend events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MarketIntelState {
    #[default]
    MarketMonitoring,
    MarketClosed,
    Analyzing,
    WatchCall,
    WatchPut,
    ConfirmedResearch,
    WaitingForConfirmation,
    ExitMonitoring,
    InvalidationWarning,
    EconomicEventWarning,
    RiskBlocked,
    DataStale,
    ProviderOffline,
    Sleeping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionStatus {
    pub physical: PhysicalAnimState,
    pub market_intel: MarketIntelState,
    pub bubble: Option<String>,
    pub last_signal_id: Option<String>,
    pub last_event_at: Option<DateTime<Utc>>,
    pub provider_label: String,
    pub data_quality: String,
}

impl Default for CompanionStatus {
    fn default() -> Self {
        Self {
            physical: PhysicalAnimState::Idle,
            market_intel: MarketIntelState::MarketMonitoring,
            bubble: Some("Dash is standing by.".into()),
            last_signal_id: None,
            last_event_at: None,
            provider_label: "offline".into(),
            data_quality: "unknown".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionSnapshot {
    pub enabled: bool,
    pub pet_name: String,
    pub physical: PhysicalAnimState,
    pub market_intel: MarketIntelState,
    pub bubble: Option<String>,
    pub last_signal_id: Option<String>,
    pub last_event_at: Option<DateTime<Utc>>,
    pub provider_label: String,
    pub data_quality: String,
    pub alerts: Vec<CompanionAlert>,
    pub resting_x: f64,
    pub resting_y: f64,
    pub size_scale: f64,
    pub reduced_motion: bool,
    pub display_mode: String,
}
