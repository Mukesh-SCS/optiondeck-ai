use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionAlert {
    pub alert_id: String,
    pub dedupe_key: String,
    pub emitted_at: DateTime<Utc>,
    pub symbol: String,
    pub strategy: String,
    pub signal_id: Option<String>,
    pub trigger_timestamp: DateTime<Utc>,
    pub research_state: String,
    pub supporting_evidence: Vec<String>,
    pub invalidation_condition: Option<String>,
    pub data_quality: String,
    pub live_options_eligible: bool,
    pub title: String,
    pub body: String,
    pub severity: AlertSeverity,
    pub category: String,
    pub acknowledged: bool,
    /// Level-1 deterministic narration (never invented prices).
    pub explanation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_expires_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

impl CompanionAlert {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        category: &str,
        title: String,
        body: String,
        severity: AlertSeverity,
        symbol: &str,
        strategy: &str,
        signal_id: Option<String>,
        research_state: &str,
        evidence: Vec<String>,
        invalidation: Option<String>,
        data_quality: &str,
        live_options_eligible: bool,
        explanation: String,
    ) -> Self {
        let signal = signal_id.clone().unwrap_or_else(|| "none".into());
        let dedupe_key = format!("{category}:{signal}:{research_state}");
        Self {
            alert_id: Uuid::new_v4().to_string(),
            dedupe_key,
            emitted_at: Utc::now(),
            symbol: symbol.to_string(),
            strategy: strategy.to_string(),
            signal_id,
            trigger_timestamp: Utc::now(),
            research_state: research_state.to_string(),
            supporting_evidence: evidence,
            invalidation_condition: invalidation,
            data_quality: data_quality.to_string(),
            live_options_eligible,
            title,
            body,
            severity,
            category: category.to_string(),
            acknowledged: false,
            explanation,
            plan_expires_at: None,
            source_url: None,
        }
    }

    pub fn with_plan_expires_at(mut self, at: Option<DateTime<Utc>>) -> Self {
        self.plan_expires_at = at;
        self
    }

    pub fn with_source_url(mut self, url: Option<String>) -> Self {
        self.source_url = url.filter(|u| u.starts_with("https://"));
        self
    }
}

#[derive(Debug, Default)]
pub struct AlertStore {
    items: Vec<CompanionAlert>,
    last_by_dedupe: std::collections::HashMap<String, DateTime<Utc>>,
}

impl AlertStore {
    pub fn try_insert(&mut self, alert: CompanionAlert, cooldown_secs: u64) -> bool {
        if self.items.iter().any(|old| {
            old.dedupe_key == alert.dedupe_key
                && (alert.category == "news"
                    || (alert.signal_id.is_some() && old.body == alert.body)
                    || (!old.acknowledged && old.body == alert.body))
        }) {
            return false;
        }
        if let Some(prev) = self.last_by_dedupe.get(&alert.dedupe_key) {
            let age = (Utc::now() - *prev).num_seconds().max(0) as u64;
            if age < cooldown_secs {
                return false;
            }
        }
        self.last_by_dedupe
            .retain(|_, time| (Utc::now() - *time).num_seconds() < 1800.max(cooldown_secs as i64));
        self.last_by_dedupe
            .insert(alert.dedupe_key.clone(), alert.emitted_at);
        self.items.push(alert);
        if self.items.len() > 200 {
            let drain = self.items.len() - 200;
            self.items.drain(0..drain);
        }
        true
    }

    pub fn recent(&self, limit: usize) -> Vec<CompanionAlert> {
        self.items.iter().rev().take(limit).cloned().collect()
    }

    pub fn acknowledge(&mut self, alert_id: &str) -> bool {
        if let Some(a) = self.items.iter_mut().find(|a| a.alert_id == alert_id) {
            a.acknowledged = true;
            true
        } else {
            false
        }
    }
}
