use chrono::{DateTime, Utc};
use optiondesk_core::DataState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Direction {
    Bullish,
    Bearish,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SetupLifecycle {
    Detected,
    Watching,
    ConfirmedResearch,
    PlanReady,
    Invalidated,
    Expired,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DirectionalState {
    WatchCall,
    WatchPut,
    Wait,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceClassification {
    #[default]
    Supporting,
    Contradicting,
    MissingConfirmation,
    Contextual,
    Uncertainty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub text: String,
    pub kind: String,
    #[serde(default)]
    pub classification: EvidenceClassification,
}

impl EvidenceItem {
    pub fn new(
        text: impl Into<String>,
        kind: impl Into<String>,
        classification: EvidenceClassification,
    ) -> Self {
        Self {
            text: text.into(),
            kind: kind.into(),
            classification,
        }
    }
}

/// Split flat evidence bags into decision buckets using explicit classification.
pub fn partition_evidence(
    items: impl IntoIterator<Item = EvidenceItem>,
    supporting: &mut Vec<EvidenceItem>,
    contradicting: &mut Vec<EvidenceItem>,
    missing_requirements: &mut Vec<String>,
) {
    for item in items {
        match item.classification {
            EvidenceClassification::Supporting => supporting.push(item),
            EvidenceClassification::Contextual => supporting.push(item),
            EvidenceClassification::MissingConfirmation => {
                missing_requirements.push(item.text.clone());
                contradicting.push(item);
            }
            EvidenceClassification::Contradicting | EvidenceClassification::Uncertainty => {
                contradicting.push(item);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceLevel {
    pub name: String,
    pub price: f64,
}

pub fn stable_signal_id(
    symbol: &str,
    strategy_id: &str,
    strategy_version: &str,
    session: &str,
    direction: Direction,
    trigger_ts: i64,
) -> String {
    use sha2::{Digest, Sha256};
    let raw =
        format!("{symbol}|{strategy_id}|{strategy_version}|{session}|{direction:?}|{trigger_ts}");
    let hash = Sha256::digest(raw.as_bytes());
    hex::encode(&hash[..16])
}

pub fn session_id_from_candle(ts: i64) -> String {
    optiondesk_core::regular_session_key(ts).unwrap_or_else(|| "NO_SESSION".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedAt {
    pub wall_clock: DateTime<Utc>,
    pub evaluation_clock: DateTime<Utc>,
    pub data_state: DataState,
}
