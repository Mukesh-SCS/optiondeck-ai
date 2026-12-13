use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub name: String,
    pub size: Option<u64>,
    pub family: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub capabilities: Vec<String>,
    pub is_embedding: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConnectionStatus {
    pub provider: String,
    pub connected: bool,
    pub base_url: String,
    pub active_model: String,
    pub embedding_model: String,
    pub models: Vec<ModelInfo>,
    pub last_checked: DateTime<Utc>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceMetrics {
    pub model: String,
    pub latency_ms: u64,
    pub cached: bool,
    pub completed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentAnalysis {
    pub agent: String,
    pub market_bias: String,
    pub evidence: Vec<String>,
    pub contradictions: Vec<String>,
    pub uncertainties: Vec<String>,
    pub data_timestamp: Option<DateTime<Utc>>,
    pub summary: String,
    #[serde(default)]
    pub rejected_claims: Vec<String>,
    #[serde(default)]
    pub supporting_evidence_ids: Vec<String>,
    #[serde(default)]
    pub status: String,
}

impl AgentAnalysis {
    pub fn validate_schema(value: &serde_json::Value) -> Result<Self, String> {
        let agent = value
            .get("agent")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "missing agent".to_string())?
            .to_string();
        let market_bias = value
            .get("market_bias")
            .and_then(|v| v.as_str())
            .unwrap_or("neutral")
            .to_string();
        let evidence = string_list(value.get("evidence"));
        let contradictions = string_list(value.get("contradictions"));
        let uncertainties = string_list(value.get("uncertainties"));
        let data_timestamp = value.get("data_timestamp").and_then(|v| {
            if v.is_null() {
                None
            } else {
                serde_json::from_value(v.clone()).ok()
            }
        });
        let summary = value
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if summary.is_empty() {
            return Err("summary must be non-empty".into());
        }
        Ok(Self {
            agent,
            market_bias,
            evidence,
            contradictions,
            uncertainties,
            data_timestamp,
            summary,
            rejected_claims: string_list(value.get("rejected_claims")),
            supporting_evidence_ids: string_list(value.get("supporting_evidence_ids")),
            status: value
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("completed")
                .to_string(),
        })
    }
}

fn string_list(v: Option<&serde_json::Value>) -> Vec<String> {
    v.and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|i| i.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisBundle {
    pub ok: bool,
    pub model: String,
    pub provider: String,
    pub latency_ms: u64,
    pub analyzed_at: DateTime<Utc>,
    pub agents: Vec<AgentAnalysis>,
    pub decision: String,
    pub error: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
}

/// Per-role analysis progress for live UI (never implies a completed generative result).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProgressEvent {
    pub run_id: String,
    pub role: String,
    /// queued | running | completed | fallback | skipped | timed_out
    pub status: String,
    pub detail: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsEvidenceItem {
    pub news_id: String,
    pub publisher: String,
    pub headline: String,
    pub source_url: String,
    pub published_at: Option<DateTime<Utc>>,
    pub first_observed_at: Option<DateTime<Utc>>,
    pub spy_relevance_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomicEvidenceItem {
    pub event_id: String,
    pub name: String,
    pub scheduled_at: DateTime<Utc>,
    pub release_status: String,
    pub scheduled_status: String,
    pub official_url: String,
    pub relevance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AgentTriggerFlags {
    pub technical: bool,
    pub news: bool,
    #[serde(rename = "macro")]
    pub macro_agent: bool,
    pub risk: bool,
    pub supervisor: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketContextPayload {
    pub symbol: String,
    /// Canonical strategy timeframe (always 5m for research/AI) — not the visual chart TF.
    pub timeframe: String,
    pub price: Option<f64>,
    pub change_percent: Option<f64>,
    pub data_state: String,
    pub market_session: String,
    pub ema9: Option<f64>,
    pub ema21: Option<f64>,
    pub rsi14: Option<f64>,
    pub vwap: Option<f64>,
    pub regime: Option<String>,
    pub signals: Vec<String>,
    /// Compact headline strings for prompts (derived from news_evidence).
    pub news_headlines: Vec<String>,
    pub provenance_warnings: Vec<String>,
    pub data_timestamp: Option<DateTime<Utc>>,
    /// Deterministic numerical facts — AI must cite, not recompute.
    #[serde(default)]
    pub numerical_evidence: Vec<crate::grounding::NumericalEvidence>,
    #[serde(default)]
    pub contradicting_facts: Vec<String>,
    #[serde(default)]
    pub missing_confirmation: Vec<String>,
    /// Immutable evidence snapshot id for this analysis request.
    #[serde(default)]
    pub evidence_snapshot_id: String,
    #[serde(default)]
    pub completed_candle_timestamp: Option<i64>,
    #[serde(default)]
    pub canonical_strategy_timeframe: String,
    #[serde(default)]
    pub system_instructions: String,
    #[serde(default)]
    pub skill_guidance: String,
    #[serde(default)]
    pub technical_evidence: Vec<String>,
    #[serde(default)]
    pub news_evidence: Vec<NewsEvidenceItem>,
    #[serde(default)]
    pub economic_evidence: Vec<EconomicEvidenceItem>,
    #[serde(default)]
    pub risk_evidence: Vec<String>,
    #[serde(default)]
    pub news_feed_note: String,
    #[serde(default)]
    pub triggers: AgentTriggerFlags,
}
