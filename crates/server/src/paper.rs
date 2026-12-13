//! Paper-trading position fixtures (research only).
//!
//! Live contract alerts remain disabled until `options_quotes_verified` is true from a
//! verified options feed. This module never flips that flag.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperQuote {
    pub bid: f64,
    pub ask: f64,
    pub quoted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperPosition {
    pub position_id: String,
    pub symbol: String,
    pub expiry: String,
    pub strike: f64,
    /// CALL | PUT
    pub side: String,
    pub quantity: i32,
    pub entry_premium: f64,
    pub opened_at: DateTime<Utc>,
    pub quote: Option<PaperQuote>,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperPositionsResponse {
    pub ok: bool,
    pub positions: Vec<PaperPosition>,
    pub options_quotes_verified: bool,
    pub live_contract_alerts_enabled: bool,
    pub note: String,
}

impl Default for PaperPositionsResponse {
    fn default() -> Self {
        Self {
            ok: true,
            positions: vec![],
            // Hard-coded false — never set true here.
            options_quotes_verified: false,
            live_contract_alerts_enabled: false,
            note: "Paper ledger scaffold only. Live CALL/PUT contract alerts stay disabled until a verified options feed and matching positions exist.".into(),
        }
    }
}

/// Validate a paper fixture before it can be stored. Missing fields reject the fixture.
pub fn validate_paper_fixture(p: &PaperPosition) -> Result<(), String> {
    if p.symbol.trim().is_empty() {
        return Err("symbol required".into());
    }
    if p.expiry.trim().is_empty() {
        return Err("expiry required".into());
    }
    if p.strike <= 0.0 {
        return Err("strike must be positive".into());
    }
    let side = p.side.to_ascii_uppercase();
    if side != "CALL" && side != "PUT" {
        return Err("side must be CALL or PUT".into());
    }
    if p.quantity == 0 {
        return Err("quantity required".into());
    }
    if p.entry_premium < 0.0 {
        return Err("entry_premium cannot be negative".into());
    }
    if let Some(q) = &p.quote {
        if q.bid < 0.0 || q.ask < 0.0 || q.ask < q.bid {
            return Err("quote bid/ask invalid".into());
        }
    }
    Ok(())
}

/// Exit alerts require a matching recorded position and a fresh quote. SPY spot is never a premium.
pub fn may_emit_paper_exit_alert(
    position: &PaperPosition,
    options_quotes_verified: bool,
) -> Result<(), String> {
    if !options_quotes_verified {
        return Err("options_quotes_verified is false — suppress contract exit alert".into());
    }
    let Some(q) = &position.quote else {
        return Err("missing timestamped bid/ask — suppress alert".into());
    };
    let age = (Utc::now() - q.quoted_at).num_seconds();
    if age < 0 || age > 120 {
        return Err("quote stale or future-dated — suppress alert".into());
    }
    if (q.ask - q.bid) / q.ask.max(0.01) > 0.5 {
        return Err("liquidity check failed — wide spread".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_enables_live_contract_alerts_by_default() {
        let r = PaperPositionsResponse::default();
        assert!(!r.options_quotes_verified);
        assert!(!r.live_contract_alerts_enabled);
    }

    #[test]
    fn rejects_incomplete_fixture() {
        let p = PaperPosition {
            position_id: "p1".into(),
            symbol: "".into(),
            expiry: "".into(),
            strike: 0.0,
            side: "CALL".into(),
            quantity: 1,
            entry_premium: 1.0,
            opened_at: Utc::now(),
            quote: None,
            simulated: true,
        };
        assert!(validate_paper_fixture(&p).is_err());
    }

    #[test]
    fn exit_alert_suppressed_without_verified_feed() {
        let p = PaperPosition {
            position_id: "p1".into(),
            symbol: "SPY".into(),
            expiry: "2026-06-20".into(),
            strike: 500.0,
            side: "CALL".into(),
            quantity: 1,
            entry_premium: 1.25,
            opened_at: Utc::now(),
            quote: Some(PaperQuote {
                bid: 1.2,
                ask: 1.3,
                quoted_at: Utc::now(),
            }),
            simulated: true,
        };
        assert!(may_emit_paper_exit_alert(&p, false).is_err());
    }
}
