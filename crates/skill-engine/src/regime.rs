//! Deterministic multi-factor market regime classifier (versioned rules).

use optiondesk_core::Candle;
use optiondesk_indicators::{atr, ema, session_vwap};
use serde::{Deserialize, Serialize};

use crate::schemas::{EvidenceClassification, EvidenceItem};

pub const REGIME_RULES_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MarketRegime {
    BullishTrend,
    BearishTrend,
    Sideways,
    HighVolatility,
    InsufficientData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeReport {
    pub regime: MarketRegime,
    pub rules_version: String,
    pub evidence: Vec<EvidenceItem>,
    pub scores: RegimeScores,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RegimeScores {
    pub ema_alignment: i32,
    pub structure: i32,
    pub vwap_bias: i32,
    pub volatility: i32,
    pub persistence: i32,
}

pub fn classify_regime_detailed(candles: &[Candle]) -> RegimeReport {
    if candles.len() < 30 {
        return RegimeReport {
            regime: MarketRegime::InsufficientData,
            rules_version: REGIME_RULES_VERSION.into(),
            evidence: vec![EvidenceItem::new(
                format!("need >=30 candles, have {}", candles.len()),
                "data",
                EvidenceClassification::MissingConfirmation,
            )],
            scores: RegimeScores::default(),
        };
    }

    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let Some(e9) = ema(&closes, 9) else {
        return insufficient("ema9 unavailable");
    };
    let Some(e21) = ema(&closes, 21) else {
        return insufficient("ema21 unavailable");
    };
    let Some(e9_prev) = ema(&closes[..closes.len() - 3], 9) else {
        return insufficient("ema9 slope unavailable");
    };
    let Some(a) = atr(candles, 14) else {
        return insufficient("atr unavailable");
    };
    let price = *closes.last().unwrap();
    let vwap = session_vwap(candles);

    let mut scores = RegimeScores::default();
    let mut evidence = Vec::new();

    // EMA alignment + slope
    if e9 > e21 * 1.0005 && e9 > e9_prev {
        scores.ema_alignment = 2;
        evidence.push(ev(
            &format!("EMA9 {e9:.2} > EMA21 {e21:.2} with rising slope"),
            "ema",
            EvidenceClassification::Supporting,
        ));
    } else if e9 < e21 * 0.9995 && e9 < e9_prev {
        scores.ema_alignment = -2;
        evidence.push(ev(
            &format!("EMA9 {e9:.2} < EMA21 {e21:.2} with falling slope"),
            "ema",
            EvidenceClassification::Supporting,
        ));
    } else {
        evidence.push(ev(
            "EMA alignment mixed / flat",
            "ema",
            EvidenceClassification::Uncertainty,
        ));
    }

    // Market structure HH/HL or LH/LL
    let (hh_hl, lh_ll) = structure_bias(candles, 20);
    if hh_hl {
        scores.structure = 2;
        evidence.push(ev(
            "higher highs and higher lows in lookback",
            "structure",
            EvidenceClassification::Supporting,
        ));
    } else if lh_ll {
        scores.structure = -2;
        evidence.push(ev(
            "lower highs and lower lows in lookback",
            "structure",
            EvidenceClassification::Supporting,
        ));
    } else {
        evidence.push(ev(
            "no clear HH/HL or LH/LL structure",
            "structure",
            EvidenceClassification::Contextual,
        ));
    }

    // VWAP positioning (one factor, not sole)
    if let Some(v) = vwap {
        if price > v * 1.0005 {
            scores.vwap_bias = 1;
            evidence.push(ev(
                &format!("price {price:.2} above session VWAP {v:.2}"),
                "vwap",
                EvidenceClassification::Supporting,
            ));
        } else if price < v * 0.9995 {
            scores.vwap_bias = -1;
            evidence.push(ev(
                &format!("price {price:.2} below session VWAP {v:.2}"),
                "vwap",
                EvidenceClassification::Supporting,
            ));
        }
    }

    // Volatility
    let atr_pct = if price > 0.0 { a / price } else { 0.0 };
    if atr_pct > 0.012 {
        scores.volatility = 3;
        evidence.push(ev(
            &format!("ATR/price {atr_pct:.4} > 1.2% → high volatility"),
            "atr",
            EvidenceClassification::Contextual,
        ));
    } else {
        evidence.push(ev(
            &format!("ATR/price {atr_pct:.4}"),
            "atr",
            EvidenceClassification::Contextual,
        ));
    }

    // Directional persistence (last 8 closes)
    let ups = candles[candles.len() - 8..]
        .windows(2)
        .filter(|w| w[1].close > w[0].close)
        .count();
    if ups >= 6 {
        scores.persistence = 1;
        evidence.push(ev(
            "6+/7 up closes (persistence)",
            "persist",
            EvidenceClassification::Supporting,
        ));
    } else if ups <= 1 {
        scores.persistence = -1;
        evidence.push(ev(
            "<=1/7 up closes (persistence)",
            "persist",
            EvidenceClassification::Supporting,
        ));
    }

    let bull = scores.ema_alignment + scores.structure + scores.vwap_bias + scores.persistence;
    let bear = -bull;

    let regime = if scores.volatility >= 3 && bull.abs() < 3 {
        MarketRegime::HighVolatility
    } else if bull >= 3 {
        MarketRegime::BullishTrend
    } else if bear >= 3 {
        MarketRegime::BearishTrend
    } else {
        MarketRegime::Sideways
    };

    evidence.push(ev(
        &format!("composite bull_score={bull} (rules {REGIME_RULES_VERSION})"),
        "score",
        EvidenceClassification::Contextual,
    ));

    RegimeReport {
        regime,
        rules_version: REGIME_RULES_VERSION.into(),
        evidence,
        scores,
    }
}

fn insufficient(msg: &str) -> RegimeReport {
    RegimeReport {
        regime: MarketRegime::InsufficientData,
        rules_version: REGIME_RULES_VERSION.into(),
        evidence: vec![ev(msg, "data", EvidenceClassification::MissingConfirmation)],
        scores: RegimeScores::default(),
    }
}

fn ev(text: &str, kind: &str, classification: EvidenceClassification) -> EvidenceItem {
    EvidenceItem::new(text, kind, classification)
}

fn structure_bias(candles: &[Candle], lookback: usize) -> (bool, bool) {
    if candles.len() < lookback {
        return (false, false);
    }
    let w = &candles[candles.len() - lookback..];
    let mid = lookback / 2;
    let first_high = w[..mid]
        .iter()
        .map(|c| c.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let second_high = w[mid..]
        .iter()
        .map(|c| c.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let first_low = w[..mid].iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
    let second_low = w[mid..].iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
    let hh_hl = second_high > first_high && second_low > first_low;
    let lh_ll = second_high < first_high && second_low < first_low;
    (hh_hl, lh_ll)
}
