use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Explicit provenance / freshness classification for market data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DataState {
    Live,
    Delayed,
    Historical,
    Simulated,
    Stale,
    Unavailable,
}

impl DataState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "LIVE",
            Self::Delayed => "DELAYED",
            Self::Historical => "HISTORICAL",
            Self::Simulated => "SIMULATED",
            Self::Stale => "STALE",
            Self::Unavailable => "UNAVAILABLE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProviderHealth {
    Healthy,
    Degraded,
    Unreachable,
    Unknown,
}

/// Metadata attached to every market snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataProvenance {
    pub state: DataState,
    pub source: String,
    pub exchange_timestamp: Option<DateTime<Utc>>,
    pub retrieved_at: DateTime<Utc>,
    /// Age of the exchange (or last known) timestamp relative to retrieval, in seconds.
    pub data_age_seconds: Option<f64>,
    /// Provider-advertised feed delay in seconds, when known.
    pub known_feed_delay_seconds: Option<f64>,
    pub provider_health: ProviderHealth,
    pub warnings: Vec<String>,
}

impl DataProvenance {
    pub fn simulated(retrieved_at: DateTime<Utc>) -> Self {
        Self {
            state: DataState::Simulated,
            source: "simulation".into(),
            exchange_timestamp: None,
            retrieved_at,
            data_age_seconds: None,
            known_feed_delay_seconds: None,
            provider_health: ProviderHealth::Healthy,
            warnings: vec!["Synthetic fixture data — not market data".into()],
        }
    }

    pub fn unavailable(
        source: impl Into<String>,
        retrieved_at: DateTime<Utc>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            state: DataState::Unavailable,
            source: source.into(),
            exchange_timestamp: None,
            retrieved_at,
            data_age_seconds: None,
            known_feed_delay_seconds: None,
            provider_health: ProviderHealth::Unreachable,
            warnings: vec![reason.into()],
        }
    }

    /// Classify Yahoo-style chart data. Yahoo free endpoints are delayed; never claim LIVE.
    pub fn classify_yahoo(
        retrieved_at: DateTime<Utc>,
        exchange_timestamp: Option<DateTime<Utc>>,
        stale_after_secs: f64,
        extra_warnings: Vec<String>,
    ) -> Self {
        let mut warnings = extra_warnings;
        warnings.push(
            "Yahoo Finance free chart endpoints are unofficial and typically delayed; not labeled LIVE"
                .into(),
        );

        let data_age_seconds =
            exchange_timestamp.map(|ts| (retrieved_at - ts).num_milliseconds() as f64 / 1000.0);

        let state = match data_age_seconds {
            None => {
                warnings.push("Missing exchange timestamp".into());
                DataState::Delayed
            }
            Some(age) if age.is_finite() && age > stale_after_secs => DataState::Stale,
            Some(_) => DataState::Delayed,
        };

        Self {
            state,
            source: "yahoo".into(),
            exchange_timestamp,
            retrieved_at,
            data_age_seconds,
            // Yahoo free delayed quotes are commonly ~15 minutes for US equities.
            known_feed_delay_seconds: Some(900.0),
            provider_health: ProviderHealth::Healthy,
            warnings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn yahoo_never_live() {
        let now = Utc.with_ymd_and_hms(2026, 3, 8, 18, 0, 0).unwrap();
        let ex = now - chrono::Duration::seconds(30);
        let p = DataProvenance::classify_yahoo(now, Some(ex), 900.0, vec![]);
        assert_ne!(p.state, DataState::Live);
        assert_eq!(p.state, DataState::Delayed);
    }

    #[test]
    fn stale_when_old() {
        let now = Utc.with_ymd_and_hms(2026, 3, 8, 18, 0, 0).unwrap();
        let ex = now - chrono::Duration::seconds(3_600);
        let p = DataProvenance::classify_yahoo(now, Some(ex), 900.0, vec![]);
        assert_eq!(p.state, DataState::Stale);
    }
}
