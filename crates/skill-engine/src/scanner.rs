//! Technical setup scanner using completed candles and session-aware indicators.
//! Ported concepts from day-trader-skill trader-scanner (ORB close confirmation) — MIT.

use chrono::{DateTime, Utc};
use optiondesk_core::{regular_session_key, Candle, DataState};
use optiondesk_indicators::{atr, ema_series, session_vwap, session_vwap_series};
use serde::{Deserialize, Serialize};

use crate::clocks::{candle_close_ts, completed_candles_only};
use crate::opening_range::{
    evaluate_opening_range, OpeningRangeConfig, OrbDirection, OrbLifecycle,
};
use crate::schemas::{
    session_id_from_candle, stable_signal_id, Direction, EvidenceClassification, EvidenceItem,
    PriceLevel, SetupLifecycle,
};

pub use crate::clocks::completed_candles_only as filter_completed_candles;

pub const STRATEGY_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerConfig {
    pub symbol: String,
    pub or_minutes: u32,
    pub bar_minutes: u32,
    /// Require volume > average of prior N bars when Some.
    pub volume_confirm_lookback: Option<usize>,
}

impl Default for ScannerConfig {
    fn default() -> Self {
        Self {
            symbol: "SPY".into(),
            or_minutes: 15,
            bar_minutes: 5,
            volume_confirm_lookback: Some(20),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupState {
    Detected,
    Developing,
    Confirmed,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanHit {
    pub strategy_id: String,
    pub strategy_version: String,
    pub symbol: String,
    pub trading_session: String,
    pub direction: Direction,
    pub setup_state: SetupState,
    pub lifecycle: SetupLifecycle,
    pub trigger_candle_time: i64,
    pub trigger_close: f64,
    pub supporting_evidence: Vec<EvidenceItem>,
    pub contradicting_evidence: Vec<EvidenceItem>,
    pub price_levels: Vec<PriceLevel>,
    pub volume_confirmed: Option<bool>,
    pub data_provenance: DataState,
    pub invalidation_condition: String,
    pub expiration_condition: String,
    pub signal_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub symbol: String,
    pub evaluated_at: DateTime<Utc>,
    pub data_timestamp: Option<DateTime<Utc>>,
    pub hits: Vec<ScanHit>,
    pub deferred_strategies: Vec<String>,
}

pub fn scan_market(
    candles: &[Candle],
    cfg: &ScannerConfig,
    data_state: DataState,
    evaluation_clock: DateTime<Utc>,
) -> ScanResult {
    let data_ts = candles
        .last()
        .and_then(|c| DateTime::from_timestamp(c.time, 0));

    let completed = completed_candles_only(candles, cfg.bar_minutes, evaluation_clock);
    let session = completed
        .last()
        .and_then(|c| regular_session_key(c.time))
        .unwrap_or_else(|| "NO_SESSION".into());

    let mut hits = Vec::new();
    hits.extend(scan_orb(&completed, cfg, &session, data_state));
    hits.extend(scan_vwap(&completed, cfg, &session, data_state));
    hits.extend(scan_ema_pullback(&completed, cfg, &session, data_state));
    hits.extend(scan_support_resistance(
        &completed, cfg, &session, data_state,
    ));
    hits.extend(scan_breakout_retest(&completed, cfg, &session, data_state));
    hits.extend(scan_momentum(&completed, cfg, &session, data_state));
    hits.extend(scan_failed_breakout(&completed, cfg, &session, data_state));

    ScanResult {
        symbol: cfg.symbol.clone(),
        evaluated_at: evaluation_clock,
        data_timestamp: data_ts,
        hits,
        deferred_strategies: vec![
            "bull_flag_daily (requires daily spark universe — M2-C+)".into(),
            "oversold_bounce_daily (deferred)".into(),
            "multi_symbol_universe_scan (SPY-only in M2-B)".into(),
        ],
    }
}

fn volume_ok(candles: &[Candle], lookback: Option<usize>) -> Option<bool> {
    let lb = lookback?;
    if candles.len() < lb + 1 {
        return None;
    }
    let last = candles.last()?.volume?;
    let vols: Vec<f64> = candles[candles.len() - lb - 1..candles.len() - 1]
        .iter()
        .filter_map(|c| c.volume)
        .collect();
    if vols.len() < lb {
        return None;
    }
    let avg: f64 = vols.iter().sum::<f64>() / lb as f64;
    if avg <= 0.0 {
        return None;
    }
    Some(last >= avg)
}

fn evidence(text: &str, kind: &str) -> EvidenceItem {
    EvidenceItem::new(text, kind, EvidenceClassification::Supporting)
}

fn contradicting_evidence(text: &str, kind: &str) -> EvidenceItem {
    EvidenceItem::new(text, kind, EvidenceClassification::Contradicting)
}

#[allow(clippy::too_many_arguments)]
fn make_hit(
    strategy_id: &str,
    cfg: &ScannerConfig,
    _session: &str,
    direction: Direction,
    setup_state: SetupState,
    trigger: &Candle,
    supporting: Vec<EvidenceItem>,
    mut contradicting: Vec<EvidenceItem>,
    levels: Vec<PriceLevel>,
    volume_confirmed: Option<bool>,
    data_state: DataState,
    invalidation: &str,
    expiration: &str,
) -> ScanHit {
    let lifecycle = match setup_state {
        SetupState::Confirmed => SetupLifecycle::ConfirmedResearch,
        SetupState::Developing | SetupState::Detected => SetupLifecycle::Watching,
        SetupState::Rejected => SetupLifecycle::Invalidated,
    };
    let trigger_close_ts = candle_close_ts(trigger, cfg.bar_minutes);
    let trading_session = session_id_from_candle(trigger.time);
    let signal_id = stable_signal_id(
        &cfg.symbol,
        strategy_id,
        STRATEGY_VERSION,
        &trading_session,
        direction,
        trigger_close_ts,
    );
    if volume_confirmed == Some(false) {
        contradicting.push(contradicting_evidence(
            "volume below lookback average (unconfirmed)",
            "volume",
        ));
    } else if volume_confirmed.is_none() && cfg.volume_confirm_lookback.is_some() {
        contradicting.push(EvidenceItem::new(
            "volume confirmation unavailable",
            "volume",
            EvidenceClassification::MissingConfirmation,
        ));
    }
    ScanHit {
        strategy_id: strategy_id.into(),
        strategy_version: STRATEGY_VERSION.into(),
        symbol: cfg.symbol.clone(),
        trading_session,
        direction,
        setup_state,
        lifecycle,
        trigger_candle_time: trigger_close_ts,
        trigger_close: trigger.close,
        supporting_evidence: supporting,
        contradicting_evidence: contradicting,
        price_levels: levels,
        volume_confirmed,
        data_provenance: data_state,
        invalidation_condition: invalidation.into(),
        expiration_condition: expiration.into(),
        signal_id,
    }
}

fn scan_orb(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let orb_cfg = OpeningRangeConfig {
        or_minutes: cfg.or_minutes,
        bar_minutes: cfg.bar_minutes,
        min_rvol: None,
    };
    let r = evaluate_opening_range(candles, &orb_cfg);
    let mut out = Vec::new();
    if !matches!(
        r.lifecycle,
        OrbLifecycle::Triggered | OrbLifecycle::AlreadyTriggered
    ) {
        return out;
    }
    let direction = match r.direction {
        Some(OrbDirection::Bullish) => Direction::Bullish,
        Some(OrbDirection::Bearish) => Direction::Bearish,
        None => return out,
    };
    // opening_range reports trigger_timestamp as candle *close* time
    let close_ts = r.trigger_timestamp.map(|t| t.timestamp()).unwrap_or(0);
    let open_ts = close_ts - (cfg.bar_minutes as i64) * 60;
    let Some(trigger) = candles
        .iter()
        .find(|c| c.time == open_ts || c.time == close_ts)
    else {
        return out;
    };
    let strategy_id = if direction == Direction::Bullish {
        "opening_range_breakout"
    } else {
        "opening_range_breakdown"
    };
    let mut supporting: Vec<_> = r.evidence.iter().map(|e| evidence(e, "orb")).collect();
    supporting.push(evidence(
        "Trigger requires completed candle close beyond OR (wick-only ignored)",
        "rule",
    ));
    let contradicting: Vec<_> = r
        .contradictions
        .iter()
        .map(|e| evidence(e, "orb"))
        .collect();
    let levels = vec![
        PriceLevel {
            name: "or_high".into(),
            price: r.or_high.unwrap_or(0.0),
        },
        PriceLevel {
            name: "or_low".into(),
            price: r.or_low.unwrap_or(0.0),
        },
    ];
    let inv = if direction == Direction::Bullish {
        format!("close back below OR high {}", r.or_high.unwrap_or(0.0))
    } else {
        format!("close back above OR low {}", r.or_low.unwrap_or(0.0))
    };
    out.push(make_hit(
        strategy_id,
        cfg,
        session,
        direction,
        SetupState::Confirmed,
        trigger,
        supporting,
        contradicting,
        levels,
        volume_ok(candles, cfg.volume_confirm_lookback),
        data_state,
        &inv,
        "expires at regular session close",
    ));
    out
}

/// VWAP reclaim / rejection — requires prior position relative to VWAP then a reclaim/reject close.
/// Price merely above VWAP is NOT a breakout.
fn scan_vwap(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    if candles.len() < 5 {
        return out;
    }
    let series = session_vwap_series(candles);
    let n = candles.len();
    let Some(vwap_now) = series[n - 1] else {
        return out;
    };
    let Some(vwap_prev) = series[n - 2] else {
        return out;
    };
    let cur = &candles[n - 1];
    let prev = &candles[n - 2];
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);

    // Reclaim: was below VWAP, closes above
    if prev.close < vwap_prev && cur.close > vwap_now {
        out.push(make_hit(
            "vwap_reclaim",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "prior close {:.2} < VWAP {:.2}; trigger close {:.2} > VWAP {:.2}",
                    prev.close, vwap_prev, cur.close, vwap_now
                ),
                "vwap",
            )],
            vec![],
            vec![PriceLevel {
                name: "session_vwap".into(),
                price: vwap_now,
            }],
            vol,
            data_state,
            &format!("close back below session VWAP {vwap_now:.2}"),
            "expires at regular session close",
        ));
    }

    // Rejection: was above VWAP, closes below
    if prev.close > vwap_prev && cur.close < vwap_now {
        out.push(make_hit(
            "vwap_rejection",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "prior close {:.2} > VWAP {:.2}; trigger close {:.2} < VWAP {:.2}",
                    prev.close, vwap_prev, cur.close, vwap_now
                ),
                "vwap",
            )],
            vec![],
            vec![PriceLevel {
                name: "session_vwap".into(),
                price: vwap_now,
            }],
            vol,
            data_state,
            &format!("close back above session VWAP {vwap_now:.2}"),
            "expires at regular session close",
        ));
    }

    // Document condition-only (not a setup) when merely above/below
    if out.is_empty() {
        if let Some(v) = session_vwap(candles) {
            let _ = v; // positioning alone is market condition, not a hit
        }
    }
    out
}

/// EMA pullback: trend via EMA9>EMA21 with slope, pullback into EMA zone, then resume close.
fn scan_ema_pullback(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    if candles.len() < 30 {
        return out;
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let e9 = ema_series(&closes, 9);
    let e21 = ema_series(&closes, 21);
    let n = candles.len();
    let (Some(e9c), Some(e21c), Some(e9p), Some(_e21p)) =
        (e9[n - 1], e21[n - 1], e9[n - 3], e21[n - 3])
    else {
        return out;
    };
    let cur = &candles[n - 1];
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);

    let bullish_trend = e9c > e21c && e9c > e9p;
    let bearish_trend = e9c < e21c && e9c < e9p;
    // Pullback: a recent bar touched between EMAs / near EMA21, then resume
    let touched_zone = candles[n.saturating_sub(6)..n - 1].iter().any(|c| {
        let lo = e9c.min(e21c);
        let hi = e9c.max(e21c);
        c.low <= hi && c.high >= lo
    });

    if bullish_trend && touched_zone && cur.close > e9c && cur.close > candles[n - 2].high {
        out.push(make_hit(
            "ema_bullish_pullback",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![
                evidence(
                    &format!("EMA9 {e9c:.2} > EMA21 {e21c:.2} with rising EMA9; pullback into EMA zone then close {:.2} resumed above prior high", cur.close),
                    "ema",
                ),
            ],
            vec![evidence(
                "EMA9>EMA21 alone is NOT a CALL entry — pullback+resume required",
                "rule",
            )],
            vec![
                PriceLevel {
                    name: "ema9".into(),
                    price: e9c,
                },
                PriceLevel {
                    name: "ema21".into(),
                    price: e21c,
                },
            ],
            vol,
            data_state,
            &format!("close below EMA21 {e21c:.2}"),
            "expires after 12 bars without progress or session close",
        ));
    }

    if bearish_trend && touched_zone && cur.close < e9c && cur.close < candles[n - 2].low {
        out.push(make_hit(
            "ema_bearish_pullback",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![
                evidence(
                    &format!("EMA9 {e9c:.2} < EMA21 {e21c:.2} with falling EMA9; pullback into EMA zone then close {:.2} resumed below prior low", cur.close),
                    "ema",
                ),
            ],
            vec![evidence(
                "EMA9<EMA21 alone is NOT a PUT entry — pullback+resume required",
                "rule",
            )],
            vec![
                PriceLevel {
                    name: "ema9".into(),
                    price: e9c,
                },
                PriceLevel {
                    name: "ema21".into(),
                    price: e21c,
                },
            ],
            vol,
            data_state,
            &format!("close above EMA21 {e21c:.2}"),
            "expires after 12 bars without progress or session close",
        ));
    }
    out
}

fn swing_levels(candles: &[Candle], lookback: usize) -> (Option<f64>, Option<f64>) {
    if candles.len() < lookback + 2 {
        return (None, None);
    }
    let window = &candles[candles.len() - lookback - 1..candles.len() - 1];
    let high = window
        .iter()
        .map(|c| c.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let low = window.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
    (
        if high.is_finite() { Some(high) } else { None },
        if low.is_finite() { Some(low) } else { None },
    )
}

fn scan_support_resistance(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    let (Some(res), Some(sup)) = swing_levels(candles, 20) else {
        return out;
    };
    let cur = candles.last().unwrap();
    let prev = &candles[candles.len() - 2];
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);

    // Resistance breakout: close above prior swing high after prior close was below
    if prev.close <= res && cur.close > res {
        out.push(make_hit(
            "resistance_breakout",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!("close {:.2} broke above resistance {res:.2}", cur.close),
                "sr",
            )],
            vec![],
            vec![PriceLevel {
                name: "resistance".into(),
                price: res,
            }],
            vol,
            data_state,
            &format!("close back below {res:.2}"),
            "expires at session close",
        ));
    }
    // Support breakdown
    if prev.close >= sup && cur.close < sup {
        out.push(make_hit(
            "support_breakout",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!("close {:.2} broke below support {sup:.2}", cur.close),
                "sr",
            )],
            vec![],
            vec![PriceLevel {
                name: "support".into(),
                price: sup,
            }],
            vol,
            data_state,
            &format!("close back above {sup:.2}"),
            "expires at session close",
        ));
    }
    out
}

fn scan_breakout_retest(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    if candles.len() < 25 {
        return out;
    }
    let (Some(res), Some(sup)) = swing_levels(candles, 20) else {
        return out;
    };
    let n = candles.len();
    let cur = &candles[n - 1];
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);

    // Bullish: earlier close above res, then retest near res, then bounce close
    let broke = candles[n.saturating_sub(10)..n - 2]
        .iter()
        .any(|c| c.close > res);
    let retested = candles[n.saturating_sub(6)..n - 1]
        .iter()
        .any(|c| c.low <= res * 1.001 && c.close >= res * 0.998);
    if broke && retested && cur.close > res && cur.close > candles[n - 2].close {
        out.push(make_hit(
            "breakout_retest",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "broke resistance {res:.2}, retested, resumed higher close {:.2}",
                    cur.close
                ),
                "retest",
            )],
            vec![],
            vec![PriceLevel {
                name: "breakout_level".into(),
                price: res,
            }],
            vol,
            data_state,
            &format!("close below retest level {res:.2}"),
            "expires at session close",
        ));
    }

    let broke_dn = candles[n.saturating_sub(10)..n - 2]
        .iter()
        .any(|c| c.close < sup);
    let retested_dn = candles[n.saturating_sub(6)..n - 1]
        .iter()
        .any(|c| c.high >= sup * 0.999 && c.close <= sup * 1.002);
    if broke_dn && retested_dn && cur.close < sup && cur.close < candles[n - 2].close {
        out.push(make_hit(
            "breakout_retest",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "broke support {sup:.2}, retested, resumed lower close {:.2}",
                    cur.close
                ),
                "retest",
            )],
            vec![],
            vec![PriceLevel {
                name: "breakdown_level".into(),
                price: sup,
            }],
            vol,
            data_state,
            &format!("close above retest level {sup:.2}"),
            "expires at session close",
        ));
    }
    out
}

fn scan_momentum(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    if candles.len() < 15 {
        return out;
    }
    let Some(a) = atr(candles, 14) else {
        return out;
    };
    let n = candles.len();
    let cur = &candles[n - 1];
    let body = (cur.close - cur.open).abs();
    if body < a * 0.8 {
        return out;
    }
    let dir_up = cur.close > cur.open && candles[n - 3..n - 1].iter().all(|c| c.close > c.open);
    let dir_dn = cur.close < cur.open && candles[n - 3..n - 1].iter().all(|c| c.close < c.open);
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);
    if dir_up {
        out.push(make_hit(
            "momentum_continuation",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!("3 consecutive up closes with body {body:.2} >= 0.8*ATR {a:.2}"),
                "momentum",
            )],
            vec![],
            vec![],
            vol,
            data_state,
            "close below prior 3-bar low",
            "expires after 6 bars",
        ));
    }
    if dir_dn {
        out.push(make_hit(
            "momentum_continuation",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!("3 consecutive down closes with body {body:.2} >= 0.8*ATR {a:.2}"),
                "momentum",
            )],
            vec![],
            vec![],
            vol,
            data_state,
            "close above prior 3-bar high",
            "expires after 6 bars",
        ));
    }
    out
}

fn scan_failed_breakout(
    candles: &[Candle],
    cfg: &ScannerConfig,
    session: &str,
    data_state: DataState,
) -> Vec<ScanHit> {
    let mut out = Vec::new();
    let (Some(res), Some(sup)) = swing_levels(candles, 20) else {
        return out;
    };
    let n = candles.len();
    if n < 4 {
        return out;
    }
    let cur = &candles[n - 1];
    let mid = &candles[n - 2];
    let vol = volume_ok(candles, cfg.volume_confirm_lookback);

    // Failed upside: wick/close above res then close back below
    if mid.high > res && mid.close <= res && cur.close < res && cur.close < mid.low {
        out.push(make_hit(
            "failed_breakout",
            cfg,
            session,
            Direction::Bearish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "failed break above {res:.2}; close {:.2} reclaimed below",
                    cur.close
                ),
                "failed",
            )],
            vec![],
            vec![PriceLevel {
                name: "failed_level".into(),
                price: res,
            }],
            vol,
            data_state,
            &format!("close back above {res:.2}"),
            "expires at session close",
        ));
    }
    if mid.low < sup && mid.close >= sup && cur.close > sup && cur.close > mid.high {
        out.push(make_hit(
            "failed_breakout",
            cfg,
            session,
            Direction::Bullish,
            SetupState::Confirmed,
            cur,
            vec![evidence(
                &format!(
                    "failed break below {sup:.2}; close {:.2} reclaimed above",
                    cur.close
                ),
                "failed",
            )],
            vec![],
            vec![PriceLevel {
                name: "failed_level".into(),
                price: sup,
            }],
            vol,
            data_state,
            &format!("close back below {sup:.2}"),
            "expires at session close",
        ));
    }
    out
}

/// Explicit rejection helper for wick-only OR probes (used in tests).
pub fn is_wick_only_breakout(candle: &Candle, level: f64, bullish: bool) -> bool {
    if bullish {
        candle.high > level && candle.close <= level
    } else {
        candle.low < level && candle.close >= level
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use optiondesk_core::Candle;

    fn c(t: i64, o: f64, h: f64, l: f64, cl: f64, v: f64) -> Candle {
        Candle {
            time: t,
            open: o,
            high: h,
            low: l,
            close: cl,
            volume: Some(v),
            incomplete: false,
        }
    }

    #[test]
    fn wick_only_is_not_confirmed_breakout() {
        let candle = c(1, 100.0, 101.5, 99.5, 100.2, 1e6);
        assert!(is_wick_only_breakout(&candle, 101.0, true));
        assert!(!is_wick_only_breakout(&candle, 100.0, true));
    }

    #[test]
    fn incomplete_candle_excluded() {
        let mut candles = vec![
            c(0, 1.0, 1.0, 1.0, 1.0, 1.0),
            c(300, 1.0, 1.0, 1.0, 1.0, 1.0),
        ];
        candles[0].incomplete = true;
        // bar@300 closes at 600
        let eval = DateTime::from_timestamp(601, 0).unwrap();
        let done = completed_candles_only(&candles, 5, eval);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].time, 300);
        let eval_mid = DateTime::from_timestamp(200, 0).unwrap();
        assert!(completed_candles_only(&candles, 5, eval_mid).is_empty());
    }
}
