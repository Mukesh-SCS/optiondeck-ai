//! Deterministic numerical evidence and AI claim validation.
//! Ollama must explain these facts — never recompute comparisons.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ComparisonResult {
    Above,
    Below,
    Equal,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NumericalEvidence {
    pub evidence_id: String,
    pub name: String,
    pub value: Option<f64>,
    pub reference_value: Option<f64>,
    pub comparison: ComparisonResult,
    pub classification: String,
    pub indicator_timestamp: Option<DateTime<Utc>>,
    pub statement: String,
}

pub fn compare_f64(value: f64, reference: f64, eps: f64) -> ComparisonResult {
    if (value - reference).abs() <= eps {
        ComparisonResult::Equal
    } else if value > reference {
        ComparisonResult::Above
    } else {
        ComparisonResult::Below
    }
}

pub fn classify_rsi(value: f64) -> &'static str {
    if value >= 70.0 {
        "overbought_zone"
    } else if value <= 30.0 {
        "oversold_zone"
    } else if value > 50.0 {
        "above_midline"
    } else if value < 50.0 {
        "below_midline"
    } else {
        "at_midline"
    }
}

pub fn rsi_evidence(rsi: Option<f64>, ts: Option<DateTime<Utc>>) -> NumericalEvidence {
    let (comparison, classification, statement, value) = match rsi {
        Some(v) => {
            let c = compare_f64(v, 50.0, 1e-9);
            let class = classify_rsi(v).to_string();
            let stmt = match c {
                ComparisonResult::Above => {
                    format!("RSI14={v:.2} is above reference 50 (classification={class})")
                }
                ComparisonResult::Below => {
                    format!("RSI14={v:.2} is below reference 50 (classification={class})")
                }
                ComparisonResult::Equal => {
                    format!("RSI14={v:.2} equals reference 50 (classification={class})")
                }
                ComparisonResult::Unavailable => unreachable!(),
            };
            (c, class, stmt, Some(v))
        }
        None => (
            ComparisonResult::Unavailable,
            "unavailable".into(),
            "RSI14 unavailable — no comparison to 50".into(),
            None,
        ),
    };
    let evidence_id = {
        let raw = format!("rsi14|{:?}|{:?}", value, ts);
        format!("ev_{}", &hex::encode(Sha256::digest(raw.as_bytes()))[..12])
    };
    NumericalEvidence {
        evidence_id,
        name: "RSI14".into(),
        value,
        reference_value: Some(50.0),
        comparison,
        classification,
        indicator_timestamp: ts,
        statement,
    }
}

/// Reject AI evidence strings that contradict supplied numerical facts.
pub fn validate_numerical_claims(
    evidence_strings: &[String],
    facts: &[NumericalEvidence],
) -> Vec<String> {
    let mut rejected = Vec::new();
    for s in evidence_strings {
        let lower = s.to_lowercase();
        for fact in facts {
            if fact.name.eq_ignore_ascii_case("RSI14") {
                if let Some(v) = fact.value {
                    // Classic bug: claim RSI is above 50 when it is not.
                    if lower.contains("rsi")
                        && (lower.contains("above 50")
                            || lower.contains("above50")
                            || (lower.contains("above") && lower.contains("50")))
                        && matches!(
                            fact.comparison,
                            ComparisonResult::Below | ComparisonResult::Equal
                        )
                    {
                        rejected.push(format!(
                            "Rejected unsupported claim `{s}` — deterministic fact: RSI14={v:.2} is not above 50 ({})",
                            fact.statement
                        ));
                    }
                    if lower.contains("rsi")
                        && (lower.contains("below 50") || lower.contains("below50"))
                        && matches!(fact.comparison, ComparisonResult::Above)
                    {
                        rejected.push(format!(
                            "Rejected unsupported claim `{s}` — deterministic fact: {}",
                            fact.statement
                        ));
                    }
                }
            }
        }
    }
    rejected
}

pub fn sanitize_agent_evidence(
    evidence: Vec<String>,
    contradictions: Vec<String>,
    facts: &[NumericalEvidence],
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut keep = Vec::new();
    let mut rejected = Vec::new();
    for s in evidence {
        let bad = validate_numerical_claims(std::slice::from_ref(&s), facts);
        if bad.is_empty() {
            keep.push(s);
        } else {
            rejected.extend(bad);
        }
    }
    // Always include deterministic statements
    for f in facts {
        if !keep.iter().any(|e| e.contains(&f.statement)) {
            keep.push(f.statement.clone());
        }
    }
    (keep, contradictions, rejected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rsi_4989_is_below_50() {
        let ev = rsi_evidence(Some(49.89), None);
        assert_eq!(ev.comparison, ComparisonResult::Below);
        assert_eq!(ev.classification, "below_midline");
        let claims =
            vec!["rsi14 at 49.89, above 50 neutral, suggesting mild bullish momentum".into()];
        let rejected = validate_numerical_claims(&claims, &[ev]);
        assert_eq!(rejected.len(), 1);
    }

    #[test]
    fn rsi_55_above_ok() {
        let ev = rsi_evidence(Some(55.0), None);
        assert_eq!(ev.comparison, ComparisonResult::Above);
        let claims = vec!["rsi14 at 55.0 above 50".into()];
        assert!(validate_numerical_claims(&claims, &[ev]).is_empty());
    }
}
