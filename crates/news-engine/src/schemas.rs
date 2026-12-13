use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SourceReliability {
    Official,
    MajorWire,
    Syndicated,
    Unofficial,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContentAvailability {
    FullText,
    Excerpt,
    HeadlineOnly,
    LinkOnly,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventCategory {
    MonetaryPolicy,
    Inflation,
    Employment,
    Growth,
    Treasury,
    EquityIndex,
    Earnings,
    Geopolitical,
    Regulatory,
    SystemicRisk,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnalysisStatus {
    Pending,
    Analyzed,
    SkippedIrrelevant,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsItem {
    pub news_id: String,
    pub provider: String,
    pub publisher: String,
    pub headline: String,
    pub source_url: String,
    pub summary: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub first_observed_at: DateTime<Utc>,
    pub last_retrieved_at: DateTime<Utc>,
    pub symbols: Vec<String>,
    pub event_category: EventCategory,
    pub content_availability: ContentAvailability,
    pub reliability: SourceReliability,
    pub content_hash: String,
    pub duplicate_group_id: String,
    pub analysis_status: AnalysisStatus,
    pub spy_relevance_score: f64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScheduledStatus {
    Scheduled,
    Tentative,
    Postponed,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReleaseStatus {
    Upcoming,
    /// Scheduled time has passed; official publication not yet verified.
    PastScheduledUnverified,
    Released,
    Delayed,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EconomicEvent {
    pub event_id: String,
    pub name: String,
    pub official_url: String,
    pub scheduled_at: DateTime<Utc>,
    pub actual_released_at: Option<DateTime<Utc>>,
    pub category: EventCategory,
    pub scheduled_status: ScheduledStatus,
    pub release_status: ReleaseStatus,
    pub actual_value: Option<String>,
    pub previous_value: Option<String>,
    /// Only populated when a verified official source supplies consensus.
    pub consensus_value: Option<String>,
    pub revision_note: Option<String>,
    pub relevance: String,
    pub source_provenance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub provider: String,
    pub healthy: bool,
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub last_etag: Option<String>,
    pub last_modified: Option<String>,
    pub items_last_fetch: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceClassification {
    Supporting,
    Contradicting,
    MissingConfirmation,
    Contextual,
    Uncertainty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuredEvidence {
    pub evidence_id: String,
    pub evidence_type: String,
    pub source_reference: String,
    pub observed_at: Option<DateTime<Utc>>,
    pub available_at: DateTime<Utc>,
    pub statement: String,
    pub value: Option<f64>,
    pub reference_value: Option<f64>,
    pub units: Option<String>,
    pub comparison: Option<String>,
    pub classification: EvidenceClassification,
    pub relevance: String,
    pub data_quality: String,
}
