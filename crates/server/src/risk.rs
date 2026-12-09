//! Deterministic risk guardian — independent of Ollama.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskRequest {
    pub account_balance: f64,
    pub premium_per_share: f64,
    pub contracts: u32,
    pub max_premium_exposure: f64,
    pub max_open_positions: u32,
    pub open_positions: u32,
    pub daily_realized_pnl: f64,
    pub daily_loss_limit: f64,
    pub bid_ask_spread: Option<f64>,
    pub max_spread: Option<f64>,
    pub quote_age_seconds: Option<f64>,
    pub max_quote_age_seconds: Option<f64>,
    pub options_quotes_available: bool,
    pub market_session_open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskDecision {
    pub approved: bool,
    pub reasons: Vec<String>,
    pub max_loss_premium: f64,
    pub side_note: String,
}

pub fn evaluate(req: &RiskRequest) -> RiskDecision {
    let mut reasons = Vec::new();
    let multiplier = 100.0;
    let max_loss = req.premium_per_share * multiplier * req.contracts as f64;

    if !req.options_quotes_available {
        reasons.push("Options quotes unavailable — live recommendations blocked".into());
    }
    if !req.market_session_open {
        reasons.push("Market session not open for new research entries".into());
    }
    if req.premium_per_share < 0.0 || !req.premium_per_share.is_finite() {
        reasons.push("Invalid premium".into());
    }
    if req.contracts == 0 {
        reasons.push("Contracts must be >= 1".into());
    }
    if max_loss > req.max_premium_exposure {
        reasons.push(format!(
            "Premium exposure ${max_loss:.2} exceeds max ${:.2}",
            req.max_premium_exposure
        ));
    }
    if max_loss > req.account_balance {
        reasons.push("Insufficient account balance for full premium risk".into());
    }
    if req.open_positions >= req.max_open_positions {
        reasons.push("Open position limit reached".into());
    }
    if req.daily_realized_pnl <= -req.daily_loss_limit.abs() {
        reasons.push("Daily loss limit reached".into());
    }
    if let (Some(spread), Some(max_s)) = (req.bid_ask_spread, req.max_spread) {
        if spread > max_s {
            reasons.push(format!("Bid-ask spread {spread:.2} exceeds max {max_s:.2}"));
        }
    }
    if let (Some(age), Some(max_age)) = (req.quote_age_seconds, req.max_quote_age_seconds) {
        if age > max_age {
            reasons.push(format!("Quote age {age:.0}s exceeds max {max_age:.0}s"));
        }
    }

    RiskDecision {
        approved: reasons.is_empty(),
        reasons,
        max_loss_premium: max_loss,
        side_note:
            "Long options: max loss is full premium paid (plus fees). Stop-loss is not guaranteed."
                .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_without_options_quotes() {
        let d = evaluate(&RiskRequest {
            account_balance: 10_000.0,
            premium_per_share: 1.0,
            contracts: 1,
            max_premium_exposure: 500.0,
            max_open_positions: 3,
            open_positions: 0,
            daily_realized_pnl: 0.0,
            daily_loss_limit: 200.0,
            bid_ask_spread: None,
            max_spread: None,
            quote_age_seconds: None,
            max_quote_age_seconds: None,
            options_quotes_available: false,
            market_session_open: true,
        });
        assert!(!d.approved);
        assert!(d.reasons.iter().any(|r| r.contains("Options quotes")));
    }

    #[test]
    fn approves_when_limits_ok_and_quotes_present() {
        let d = evaluate(&RiskRequest {
            account_balance: 10_000.0,
            premium_per_share: 1.0,
            contracts: 1,
            max_premium_exposure: 500.0,
            max_open_positions: 3,
            open_positions: 0,
            daily_realized_pnl: 0.0,
            daily_loss_limit: 200.0,
            bid_ask_spread: Some(0.05),
            max_spread: Some(0.20),
            quote_age_seconds: Some(5.0),
            max_quote_age_seconds: Some(30.0),
            options_quotes_available: true,
            market_session_open: true,
        });
        assert!(d.approved);
        assert_eq!(d.max_loss_premium, 100.0);
    }
}
