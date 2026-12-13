use crate::schemas::EventCategory;

/// Deterministic SPY relevance scoring before any Ollama call.
pub fn score_spy_relevance(headline: &str, summary: Option<&str>) -> f64 {
    let text = format!("{} {}", headline, summary.unwrap_or("")).to_lowercase();
    let mut score = 0.0;
    for (kw, w) in SPY_KEYWORDS {
        if text.contains(kw) {
            score += w;
        }
    }
    score.min(1.0)
}

pub fn classify_category(headline: &str, summary: Option<&str>) -> EventCategory {
    let text = format!("{} {}", headline, summary.unwrap_or("")).to_lowercase();
    if contains_any(&text, &["fomc", "federal reserve", "interest rate", "fed "]) {
        return EventCategory::MonetaryPolicy;
    }
    if contains_any(&text, &["cpi", "ppi", "pce", "inflation"]) {
        return EventCategory::Inflation;
    }
    if contains_any(
        &text,
        &["payroll", "unemployment", "jobs report", "nonfarm"],
    ) {
        return EventCategory::Employment;
    }
    if contains_any(&text, &["gdp", "bea "]) {
        return EventCategory::Growth;
    }
    if contains_any(&text, &["treasury", "yield", "bond"]) {
        return EventCategory::Treasury;
    }
    if contains_any(
        &text,
        &["s&p", "spy", "equity", "stock market", "wall street"],
    ) {
        return EventCategory::EquityIndex;
    }
    if contains_any(&text, &["earnings", "eps", "guidance"]) {
        return EventCategory::Earnings;
    }
    if contains_any(&text, &["war", "sanction", "geopolit"]) {
        return EventCategory::Geopolitical;
    }
    if contains_any(&text, &["sec ", "regulation", "regulatory"]) {
        return EventCategory::Regulatory;
    }
    if contains_any(&text, &["bank ", "liquidity", "systemic", "credit crunch"]) {
        return EventCategory::SystemicRisk;
    }
    EventCategory::Other
}

pub fn tag_headline(headline: &str) -> Vec<String> {
    let text = headline.to_lowercase();
    let mut tags = Vec::new();
    for (tag, pats) in TAGS {
        if pats.iter().any(|p| text.contains(p)) {
            tags.push((*tag).into());
        }
    }
    tags
}

pub fn is_relevant(score: f64, min: f64) -> bool {
    score >= min
}

fn contains_any(text: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| text.contains(k))
}

const SPY_KEYWORDS: &[(&str, f64)] = &[
    ("federal reserve", 0.35),
    ("fomc", 0.4),
    ("interest rate", 0.3),
    ("inflation", 0.3),
    ("cpi", 0.35),
    ("ppi", 0.25),
    ("pce", 0.3),
    ("nonfarm", 0.35),
    ("payroll", 0.3),
    ("unemployment", 0.25),
    ("gdp", 0.25),
    ("treasury", 0.2),
    ("yield", 0.15),
    ("s&p", 0.3),
    ("s&p 500", 0.35),
    ("spy", 0.4),
    ("vix", 0.2),
    ("earnings", 0.1),
    ("recession", 0.25),
    ("geopolit", 0.15),
];

const TAGS: &[(&str, &[&str])] = &[
    ("macro", &["fed", "fomc", "inflation", "gdp", "payroll"]),
    ("earnings", &["earnings", "eps", "guidance"]),
    ("rates", &["rate", "yield", "treasury"]),
    ("equity", &["s&p", "spy", "stock"]),
    ("risk", &["war", "crisis", "default", "bankruptcy"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fomc_is_highly_relevant() {
        let s = score_spy_relevance("FOMC holds rates; inflation watch", None);
        assert!(s >= 0.5);
        assert!(matches!(
            classify_category("FOMC statement", None),
            EventCategory::MonetaryPolicy
        ));
    }

    #[test]
    fn random_sports_low() {
        let s = score_spy_relevance("Local sports team wins championship", None);
        assert!(s < 0.2);
    }
}
