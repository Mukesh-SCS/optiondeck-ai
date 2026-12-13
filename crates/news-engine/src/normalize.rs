use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use crate::relevance::{classify_category, score_spy_relevance, tag_headline};
use crate::rss::{parse_rfc2822_or_iso, RawFeedItem};
use crate::schemas::{AnalysisStatus, ContentAvailability, NewsItem, SourceReliability};

pub fn content_hash(headline: &str, link: &str, published: Option<&str>) -> String {
    let raw = format!(
        "{}|{}|{}",
        headline.trim().to_lowercase(),
        link.trim().to_lowercase(),
        published.unwrap_or("")
    );
    hex::encode(Sha256::digest(raw.as_bytes()))
}

pub fn duplicate_group_id(headline: &str) -> String {
    let norm: String = headline
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    hex::encode(Sha256::digest(norm.as_bytes()))[..16].to_string()
}

pub fn stable_news_id(provider: &str, hash: &str) -> String {
    let raw = format!("{provider}|{hash}");
    hex::encode(Sha256::digest(raw.as_bytes()))[..24].to_string()
}

pub fn normalize_item(
    provider: &str,
    publisher: &str,
    reliability: SourceReliability,
    raw: &RawFeedItem,
    now: DateTime<Utc>,
    symbols: &[String],
) -> NewsItem {
    let published = raw.published_raw.as_deref().and_then(parse_rfc2822_or_iso);
    let hash = content_hash(
        &raw.headline_or_title(),
        &raw.link,
        raw.published_raw.as_deref(),
    );
    let title = raw.headline_or_title();
    let summary = raw
        .description
        .as_ref()
        .map(|s| {
            let t = s.trim();
            if t.chars().count() > 800 {
                format!("{}…", t.chars().take(800).collect::<String>())
            } else {
                t.to_string()
            }
        })
        .filter(|s| !s.is_empty());
    let availability = if summary.is_some() {
        ContentAvailability::Excerpt
    } else if !raw.link.is_empty() {
        ContentAvailability::HeadlineOnly
    } else {
        ContentAvailability::Unavailable
    };
    let score = score_spy_relevance(&title, summary.as_deref());
    NewsItem {
        news_id: stable_news_id(provider, &hash),
        provider: provider.into(),
        publisher: publisher.into(),
        headline: title,
        source_url: raw.link.clone(),
        summary,
        published_at: published,
        first_observed_at: now,
        last_retrieved_at: now,
        symbols: symbols.to_vec(),
        event_category: classify_category(&raw.headline_or_title(), raw.description.as_deref()),
        content_availability: availability,
        reliability,
        content_hash: hash,
        duplicate_group_id: duplicate_group_id(&raw.headline_or_title()),
        analysis_status: AnalysisStatus::Pending,
        spy_relevance_score: score,
        tags: tag_headline(&raw.headline_or_title()),
    }
}

trait HeadlineExt {
    fn headline_or_title(&self) -> String;
}

impl HeadlineExt for RawFeedItem {
    fn headline_or_title(&self) -> String {
        if self.title.trim().is_empty() {
            self.guid.clone().unwrap_or_else(|| self.link.clone())
        } else {
            self.title.trim().to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_headline_same_duplicate_group() {
        let a = duplicate_group_id("Fed Holds Rates Steady");
        let b = duplicate_group_id("fed holds rates steady!!");
        assert_eq!(a, b);
    }

    #[test]
    fn different_providers_different_news_id_same_hash() {
        let h = content_hash("Hello", "http://x", None);
        assert_ne!(stable_news_id("fed", &h), stable_news_id("yahoo", &h));
    }
}
