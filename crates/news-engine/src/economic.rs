//! Official economic calendar adapters (scheduled events only — no invented consensus).

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;
use sha2::{Digest, Sha256};

use crate::schemas::{EconomicEvent, EventCategory, ReleaseStatus, ScheduledStatus};

/// Known FOMC meeting dates for the near term when scraped HTML is unavailable.
/// These are official calendar dates published by the Federal Reserve; update as Fed publishes.
/// Source: https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm
pub fn seed_known_fomc_2025_2026(now: DateTime<Utc>) -> Vec<EconomicEvent> {
    // Meeting start days (ET) — 2-day meetings use the decision day (second day) 14:00 ET.
    let decision_days = [
        (2025, 1, 29),
        (2025, 3, 19),
        (2025, 5, 7),
        (2025, 6, 18),
        (2025, 7, 30),
        (2025, 9, 17),
        (2025, 10, 29),
        (2025, 12, 10),
        (2026, 1, 28),
        (2026, 3, 18),
        (2026, 4, 29),
        (2026, 6, 17),
        (2026, 7, 29),
        (2026, 9, 16),
        (2026, 10, 28),
        (2026, 12, 9),
    ];
    decision_days
        .into_iter()
        .filter_map(|(y, m, d)| {
            let local = New_York.with_ymd_and_hms(y, m, d, 14, 0, 0).single()?;
            let scheduled = local.with_timezone(&Utc);
            if scheduled + Duration::days(1) < now - Duration::days(30) {
                return None;
            }
            let id = event_id("fomc", &scheduled);
            Some(EconomicEvent {
                event_id: id,
                name: "FOMC Interest Rate Decision".into(),
                official_url: "https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm"
                    .into(),
                scheduled_at: scheduled,
                actual_released_at: None,
                category: EventCategory::MonetaryPolicy,
                scheduled_status: ScheduledStatus::Scheduled,
                // Past scheduled time ≠ verified release. Do not mark Released without
                // confirming an official Fed publication timestamp.
                release_status: if scheduled <= now {
                    ReleaseStatus::PastScheduledUnverified
                } else {
                    ReleaseStatus::Upcoming
                },
                actual_value: None,
                previous_value: None,
                consensus_value: None, // never invent
                revision_note: Some(
                    "Seeded from official FOMC calendar dates; release not auto-verified".into(),
                ),
                relevance: "HIGH".into(),
                source_provenance: "federalreserve.gov/monetarypolicy/fomccalendars.htm".into(),
            })
        })
        .collect()
}

/// Parse a simplified BLS-like ICS VEVENT block for scheduled releases.
pub fn parse_ics_vevents(ics: &str, source_url: &str) -> Vec<EconomicEvent> {
    let mut out = Vec::new();
    let mut cur_summary = None::<String>;
    let mut cur_dtstart = None::<String>;
    let mut cur_uid = None::<String>;
    for line in ics.lines() {
        let line = line.trim();
        if line.starts_with("BEGIN:VEVENT") {
            cur_summary = None;
            cur_dtstart = None;
            cur_uid = None;
        } else if let Some(rest) = line.strip_prefix("SUMMARY:") {
            cur_summary = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("DTSTART") {
            // DTSTART:20260109T133000Z or DTSTART;VALUE=DATE:20260109
            let val = rest.split(':').next_back().unwrap_or("").to_string();
            cur_dtstart = Some(val);
        } else if let Some(rest) = line.strip_prefix("UID:") {
            cur_uid = Some(rest.to_string());
        } else if line == "END:VEVENT" {
            if let (Some(summary), Some(dt)) = (cur_summary.clone(), cur_dtstart.clone()) {
                if let Some(scheduled) = parse_ics_dt(&dt) {
                    let cat = categorize_release(&summary);
                    let id = cur_uid
                        .clone()
                        .map(|u| hex::encode(Sha256::digest(u.as_bytes()))[..20].to_string())
                        .unwrap_or_else(|| event_id("ics", &scheduled));
                    out.push(EconomicEvent {
                        event_id: id,
                        name: summary,
                        official_url: source_url.into(),
                        scheduled_at: scheduled,
                        actual_released_at: None,
                        category: cat,
                        scheduled_status: ScheduledStatus::Scheduled,
                        release_status: ReleaseStatus::Upcoming,
                        actual_value: None,
                        previous_value: None,
                        consensus_value: None,
                        revision_note: None,
                        relevance: "HIGH".into(),
                        source_provenance: source_url.into(),
                    });
                }
            }
        }
    }
    out
}

fn parse_ics_dt(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if s.len() == 8 {
        let d = NaiveDate::parse_from_str(s, "%Y%m%d").ok()?;
        // BLS often uses date-only; treat as 08:30 ET (typical release)
        let local = New_York
            .with_ymd_and_hms(d.year(), d.month(), d.day(), 8, 30, 0)
            .single()?;
        return Some(local.with_timezone(&Utc));
    }
    if s.ends_with('Z') && s.len() >= 15 {
        let naive = chrono::NaiveDateTime::parse_from_str(&s[..15], "%Y%m%dT%H%M%S").ok()?;
        return Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
    }
    None
}

fn categorize_release(name: &str) -> EventCategory {
    let t = name.to_lowercase();
    if t.contains("cpi") || t.contains("consumer price") || t.contains("ppi") || t.contains("pce") {
        EventCategory::Inflation
    } else if t.contains("employment") || t.contains("payroll") || t.contains("job") {
        EventCategory::Employment
    } else if t.contains("gdp") {
        EventCategory::Growth
    } else {
        EventCategory::Other
    }
}

fn event_id(prefix: &str, at: &DateTime<Utc>) -> String {
    let raw = format!("{prefix}|{}", at.to_rfc3339());
    hex::encode(Sha256::digest(raw.as_bytes()))[..20].to_string()
}

/// Hours until next HIGH relevance event (negative if none soon).
pub fn proximity_hours(
    events: &[EconomicEvent],
    now: DateTime<Utc>,
    window_h: i64,
) -> Option<(String, f64)> {
    events
        .iter()
        .filter(|e| e.relevance == "HIGH" && e.release_status == ReleaseStatus::Upcoming)
        .filter_map(|e| {
            let h = (e.scheduled_at - now).num_minutes() as f64 / 60.0;
            if h >= 0.0 && h <= window_h as f64 {
                Some((e.name.clone(), h))
            } else {
                None
            }
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ics_parse_cpi() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:cpi-1\nDTSTART:20260113T133000Z\nSUMMARY:Consumer Price Index\nEND:VEVENT\nEND:VCALENDAR\n";
        let ev = parse_ics_vevents(ics, "https://www.bls.gov/schedule/news_release/bls.ics");
        assert_eq!(ev.len(), 1);
        assert!(matches!(ev[0].category, EventCategory::Inflation));
        assert!(ev[0].consensus_value.is_none());
    }

    #[test]
    fn fomc_seed_nonempty() {
        let now = Utc::now();
        let ev = seed_known_fomc_2025_2026(now);
        assert!(!ev.is_empty());
    }
}
