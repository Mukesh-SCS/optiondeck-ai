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
    ProviderUnavailable,
    OptionsDataMissing,
    ContractLiquidityUnavailable,
    InvalidMonetaryValue,
    PositionExposureExceeded,
    SignalExpired,
    DuplicatePosition,
    TradingRestriction,
    DataQualityBlocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveEligibility {
    /// Underlying research may proceed.
    pub pass_research: bool,
    /// Live contract-specific recommendations allowed.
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
        reasons.push("incomplete candle cannot confirm setups".into());
    }

    if let Some(age) = input.quote_age_secs {
        if age > input.max_quote_age_secs {
            codes.push(RiskReasonCode::QuoteStale);
            reasons.push(format!(
                "quote age {age}s exceeds max {}",
                input.max_quote_age_secs
            ));
        }
    } else {
        codes.push(RiskReasonCode::QuoteStale);
        reasons.push("quote age unknown".into());
    }

    match input.data_state {
        DataState::Unavailable | DataState::Stale => {
            codes.push(RiskReasonCode::ProviderUnavailable);
            reasons.push(format!("data state {:?}", input.data_state));
        }
        DataState::Simulated => {
            codes.push(RiskReasonCode::DataQualityBlocked);
            reasons.push("simulated data blocks live options eligibility".into());
        }
        _ => {}
    }

    if !input.options_quotes_verified {
        codes.push(RiskReasonCode::OptionsDataMissing);
        reasons.push("verified options quotes unavailable".into());
    }

    if !input.contract_liquid {
        codes.push(RiskReasonCode::ContractLiquidityUnavailable);
        reasons.push("contract liquidity not verified".into());
    }

    if let Some(p) = input.premium {
        if p <= Decimal::ZERO {
            codes.push(RiskReasonCode::InvalidMonetaryValue);
            reasons.push("premium must be positive Decimal".into());
        }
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

    let live_blocking = [
        RiskReasonCode::OptionsDataMissing,
        RiskReasonCode::ContractLiquidityUnavailable,
        RiskReasonCode::InvalidMonetaryValue,
        RiskReasonCode::ProviderUnavailable,
        RiskReasonCode::DataQualityBlocked,
        RiskReasonCode::MarketSessionClosed,
        RiskReasonCode::QuoteStale,
        RiskReasonCode::PositionExposureExceeded,
        RiskReasonCode::DuplicatePosition,
        RiskReasonCode::TradingRestriction,
        RiskReasonCode::SignalExpired,
        RiskReasonCode::IncompleteCandle,
    ];

    let live_options_ok = codes.iter().all(|c| !live_blocking.contains(c));

    // Research can proceed unless provider unavailable / incomplete candle for confirmation path
    let research_block = codes.iter().any(|c| {
        matches!(
            c,
            RiskReasonCode::ProviderUnavailable | RiskReasonCode::IncompleteCandle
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

    #[test]
    fn missing_options_blocks_live() {
        let el = evaluate_live_eligibility(&RiskInputs {
            session: MarketSession::Regular,
            candle_complete: true,
            quote_age_secs: Some(5),
            max_quote_age_secs: 60,
            data_state: DataState::Delayed,
            options_quotes_verified: false,
            contract_liquid: false,
            premium: None,
            max_position_notional: Decimal::from(10000),
            current_exposure: Decimal::ZERO,
            signal_expired: false,
            duplicate_position: false,
            trading_restricted: false,
            evaluation_clock: Utc::now(),
        });
        assert!(!el.live_options_ok);
        assert!(el.pass_research);
        assert!(el.codes.contains(&RiskReasonCode::OptionsDataMissing));
    }

    #[test]
    fn invalid_premium_rejected() {
        let el = evaluate_live_eligibility(&RiskInputs {
            session: MarketSession::Regular,
            candle_complete: true,
            quote_age_secs: Some(1),
            max_quote_age_secs: 60,
            data_state: DataState::Live,
            options_quotes_verified: true,
            contract_liquid: true,
            premium: Some(Decimal::ZERO),
            max_position_notional: Decimal::from(10000),
            current_exposure: Decimal::ZERO,
            signal_expired: false,
            duplicate_position: false,
            trading_restricted: false,
            evaluation_clock: Utc::now(),
        });
        assert!(el.codes.contains(&RiskReasonCode::InvalidMonetaryValue));
        assert!(!el.live_options_ok);
    }
}
