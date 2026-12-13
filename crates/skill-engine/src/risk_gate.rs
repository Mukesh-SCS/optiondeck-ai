//! Server-controlled risk guardian. Ollama / frontend cannot override.

use chrono::{DateTime, Utc};
use optiondesk_core::{DataState, MarketSession};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskReasonCode {
    MarketSessionClosed,
    IncompleteCandle,
    QuoteStale,
    NegativeQuoteAge,
    ProviderUnavailable,
    OptionsDataMissing,
    ContractLiquidityUnavailable,
    InvalidMonetaryValue,
    MissingPremium,
    PositionExposureExceeded,
    SignalExpired,
    DuplicatePosition,
    TradingRestriction,
    DataQualityBlocked,
    LiveProvenanceRequired,
    HistoricalDataBlocked,
    DelayedDataBlocked,
    ExpiredContract,
    InvalidQuantity,
    InsufficientAffordability,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveEligibility {
    pub pass_research: bool,
    pub live_options_ok: bool,
    pub codes: Vec<RiskReasonCode>,
    pub reasons: Vec<String>,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct RiskInputs {
    pub session: MarketSession,
    pub candle_complete: bool,
    pub quote_age_secs: Option<i64>,
    pub max_quote_age_secs: i64,
    pub data_state: DataState,
    pub options_quotes_verified: bool,
    pub contract_liquid: bool,
    pub premium: Option<Decimal>,
    pub quantity: Option<i64>,
    pub account_affordability_ok: Option<bool>,
    pub contract_expired: bool,
    pub max_position_notional: Decimal,
    pub current_exposure: Decimal,
    pub signal_expired: bool,
    pub duplicate_position: bool,
    pub trading_restricted: bool,
    pub evaluation_clock: DateTime<Utc>,
}

pub fn evaluate_live_eligibility(input: &RiskInputs) -> LiveEligibility {
    let mut codes = Vec::new();
    let mut reasons = Vec::new();

    match input.session {
        MarketSession::Regular => {}
        other => {
            codes.push(RiskReasonCode::MarketSessionClosed);
            reasons.push(format!(
                "market session {other:?} — no live options eligibility"
            ));
        }
    }

    if !input.candle_complete {
        codes.push(RiskReasonCode::IncompleteCandle);
        reasons.push(
            "latest strategy candle incomplete — research may use prior completed bars".into(),
        );
    }

    match input.quote_age_secs {
        Some(age) if age < 0 => {
            codes.push(RiskReasonCode::NegativeQuoteAge);
            reasons.push(format!("negative quote age {age}s rejected"));
        }
        Some(age) if age > input.max_quote_age_secs => {
            codes.push(RiskReasonCode::QuoteStale);
            reasons.push(format!(
                "quote age {age}s exceeds max {}",
                input.max_quote_age_secs
            ));
        }
        None => {
            codes.push(RiskReasonCode::QuoteStale);
            reasons.push("quote age unknown / missing timestamp".into());
        }
        _ => {}
    }

    match input.data_state {
        DataState::Live => {}
        DataState::Delayed => {
            codes.push(RiskReasonCode::DelayedDataBlocked);
            reasons.push("delayed underlying quotes cannot authorize live recommendations".into());
        }
        DataState::Historical => {
            codes.push(RiskReasonCode::HistoricalDataBlocked);
            reasons.push("historical data blocks live eligibility".into());
        }
        DataState::Simulated => {
            codes.push(RiskReasonCode::DataQualityBlocked);
            reasons.push("simulated data blocks live options eligibility".into());
        }
        DataState::Stale => {
            // After-hours / aged Yahoo quotes are expected. STALE blocks LIVE eligibility
            // (via LiveProvenanceRequired) but must not be treated as a provider outage —
            // that would incorrectly force directional_state=BLOCKED and hide research.
            reasons.push(
                "data state Stale — live eligibility blocked; completed-bar research may continue"
                    .into(),
            );
        }
        DataState::Unavailable => {
            codes.push(RiskReasonCode::ProviderUnavailable);
            reasons.push("data state Unavailable — provider/feed unreachable".into());
        }
    }

    if input.data_state != DataState::Live {
        codes.push(RiskReasonCode::LiveProvenanceRequired);
        reasons.push("verified LIVE market provenance required for live eligibility".into());
    }

    if !input.options_quotes_verified {
        codes.push(RiskReasonCode::OptionsDataMissing);
        reasons.push("verified options quotes unavailable".into());
    }

    if !input.contract_liquid {
        codes.push(RiskReasonCode::ContractLiquidityUnavailable);
        reasons.push("contract liquidity not verified".into());
    }

    match input.premium {
        None => {
            codes.push(RiskReasonCode::MissingPremium);
            reasons.push("missing option premium".into());
        }
        Some(p) if p <= Decimal::ZERO => {
            codes.push(RiskReasonCode::InvalidMonetaryValue);
            reasons.push("premium must be positive Decimal".into());
        }
        _ => {}
    }

    if let Some(q) = input.quantity {
        if q <= 0 {
            codes.push(RiskReasonCode::InvalidQuantity);
            reasons.push("quantity must be positive".into());
        }
    }

    if input.contract_expired {
        codes.push(RiskReasonCode::ExpiredContract);
        reasons.push("contract expired".into());
    }

    if input.account_affordability_ok == Some(false) {
        codes.push(RiskReasonCode::InsufficientAffordability);
        reasons.push("insufficient account affordability".into());
    }

    if input.current_exposure > input.max_position_notional {
        codes.push(RiskReasonCode::PositionExposureExceeded);
        reasons.push("position exposure exceeds configured max".into());
    }

    if input.signal_expired {
        codes.push(RiskReasonCode::SignalExpired);
        reasons.push("signal expired".into());
    }

    if input.duplicate_position {
        codes.push(RiskReasonCode::DuplicatePosition);
        reasons.push("duplicate position blocked".into());
    }

    if input.trading_restricted {
        codes.push(RiskReasonCode::TradingRestriction);
        reasons.push("configured trading restriction active".into());
    }

    // Live options never OK unless every blocking code is absent AND data is LIVE
    let live_options_ok = codes.is_empty() && input.data_state == DataState::Live;

    // Research can proceed unless provider unavailable (incomplete latest candle alone is OK)
    let research_block = codes.iter().any(|c| {
        matches!(
            c,
            RiskReasonCode::ProviderUnavailable | RiskReasonCode::DataQualityBlocked
        )
    });

    LiveEligibility {
        pass_research: !research_block,
        live_options_ok,
        codes,
        reasons,
        checked_at: input.evaluation_clock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> RiskInputs {
        RiskInputs {
            session: MarketSession::Regular,
            candle_complete: true,
            quote_age_secs: Some(5),
            max_quote_age_secs: 60,
            data_state: DataState::Delayed,
            options_quotes_verified: false,
            contract_liquid: false,
            premium: None,
            quantity: None,
            account_affordability_ok: None,
            contract_expired: false,
            max_position_notional: Decimal::from(10000),
            current_exposure: Decimal::ZERO,
            signal_expired: false,
            duplicate_position: false,
            trading_restricted: false,
            evaluation_clock: Utc::now(),
        }
    }

    #[test]
    fn delayed_blocks_live() {
        let el = evaluate_live_eligibility(&base());
        assert!(!el.live_options_ok);
        assert!(el.codes.contains(&RiskReasonCode::DelayedDataBlocked));
    }

    #[test]
    fn negative_quote_age_rejected() {
        let mut i = base();
        i.quote_age_secs = Some(-3);
        let el = evaluate_live_eligibility(&i);
        assert!(el.codes.contains(&RiskReasonCode::NegativeQuoteAge));
        assert!(!el.live_options_ok);
    }

    #[test]
    fn missing_premium_blocks() {
        let mut i = base();
        i.data_state = DataState::Live;
        i.options_quotes_verified = true;
        i.contract_liquid = true;
        i.premium = None;
        let el = evaluate_live_eligibility(&i);
        assert!(el.codes.contains(&RiskReasonCode::MissingPremium));
        assert!(!el.live_options_ok);
    }

    #[test]
    fn stale_allows_research_but_blocks_live() {
        let mut i = base();
        i.session = MarketSession::Closed;
        i.data_state = DataState::Stale;
        i.quote_age_secs = Some(20_000);
        i.signal_expired = true;
        let el = evaluate_live_eligibility(&i);
        assert!(el.pass_research, "STALE must not set ProviderUnavailable");
        assert!(!el.codes.contains(&RiskReasonCode::ProviderUnavailable));
        assert!(!el.live_options_ok);
        assert!(el.codes.contains(&RiskReasonCode::LiveProvenanceRequired));
    }

    #[test]
    fn unavailable_blocks_research() {
        let mut i = base();
        i.data_state = DataState::Unavailable;
        let el = evaluate_live_eligibility(&i);
        assert!(!el.pass_research);
        assert!(el.codes.contains(&RiskReasonCode::ProviderUnavailable));
    }
}
