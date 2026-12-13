//! Minimal RSS 2.0 / Atom item extraction without fabricating content.

use chrono::{DateTime, NaiveDateTime, Utc};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RssError {
    #[error("empty feed body")]
    Empty,
    #[error("xml parse: {0}")]
    Xml(String),
    #[error("no channel/items found")]
    NoItems,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RawFeedItem {
    pub title: String,
    pub link: String,
    pub description: Option<String>,
    pub published_raw: Option<String>,
    pub guid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedFeed {
    pub title: Option<String>,
    pub items: Vec<RawFeedItem>,
}

pub fn parse_rss_or_atom(xml: &str) -> Result<ParsedFeed, RssError> {
    if xml.trim().is_empty() {
        return Err(RssError::Empty);
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut feed_title = None;
    let mut items = Vec::new();
    let mut buf = Vec::new();

    let mut in_item = false;
    let mut in_channel_title = false;
    let mut cur = RawFeedItem {
        title: String::new(),
        link: String::new(),
        description: None,
        published_raw: None,
        guid: None,
    };
    let mut field: Option<&'static str> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "item" | "entry" => {
                        in_item = true;
                        cur = RawFeedItem {
                            title: String::new(),
                            link: String::new(),
                            description: None,
                            published_raw: None,
                            guid: None,
                        };
                    }
                    "title" if !in_item => in_channel_title = true,
                    "title" if in_item => field = Some("title"),
                    "link" if in_item => {
                        // Atom: <link href="..."/>
                        if let Some(href) = e.attributes().find_map(|a| {
                            let a = a.ok()?;
                            if a.key.as_ref() == b"href" {
                                Some(String::from_utf8_lossy(&a.value).to_string())
                            } else {
                                None
                            }
                        }) {
                            if cur.link.is_empty() {
                                cur.link = href;
                            }
                        } else {
                            field = Some("link");
                        }
                    }
                    "description" | "summary" | "content" if in_item => field = Some("description"),
                    "pubDate" | "published" | "updated" if in_item => field = Some("published"),
                    "guid" | "id" if in_item => field = Some("guid"),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_item && name == "link" {
                    if let Some(href) = e.attributes().find_map(|a| {
                        let a = a.ok()?;
                        if a.key.as_ref() == b"href" {
                            Some(String::from_utf8_lossy(&a.value).to_string())
                        } else {
                            None
                        }
                    }) {
                        if cur.link.is_empty() {
                            cur.link = href;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                let text = t.unescape().unwrap_or_default().to_string();
                if in_channel_title && feed_title.is_none() {
                    feed_title = Some(text.clone());
                    in_channel_title = false;
                }
                if let Some(f) = field {
                    match f {
                        "title" => cur.title.push_str(&text),
                        "link" => cur.link.push_str(&text),
                        "description" => {
                            cur.description =
                                Some(cur.description.clone().unwrap_or_default() + &text);
                        }
                        "published" => cur.published_raw = Some(text),
                        "guid" => cur.guid = Some(text),
                        _ => {}
                    }
                }
            }
            Ok(Event::CData(t)) => {
                let text = String::from_utf8_lossy(&t).to_string();
                if let Some(f) = field {
                    match f {
                        "title" => cur.title.push_str(&text),
                        "link" => cur.link.push_str(&text),
                        "description" => {
                            cur.description =
                                Some(cur.description.clone().unwrap_or_default() + &text);
                        }
                        "published" => cur.published_raw = Some(text),
                        "guid" => cur.guid = Some(text),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "item" | "entry" => {
                        if !cur.title.is_empty() || !cur.link.is_empty() {
                            items.push(cur.clone());
                        }
                        in_item = false;
                        field = None;
                    }
                    "title" | "link" | "description" | "summary" | "content" | "pubDate"
                    | "published" | "updated" | "guid" | "id" => {
                        field = None;
                        in_channel_title = false;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(RssError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    if items.is_empty() {
        return Err(RssError::NoItems);
    }
    Ok(ParsedFeed {
        title: feed_title,
        items,
    })
}

pub fn parse_rfc2822_or_iso(raw: &str) -> Option<DateTime<Utc>> {
    let s = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    // Common ICS / feed: 20261208T133000Z
    if s.len() >= 15 && s.ends_with('Z') {
        if let Ok(naive) = NaiveDateTime::parse_from_str(&s[..15], "%Y%m%dT%H%M%S") {
            return Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fed_like_rss() {
        let xml = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel>
        <title>FRB Monetary</title>
        <item>
          <title>Federal Reserve issues FOMC statement</title>
          <link>https://www.federalreserve.gov/newsevents/pressreleases/monetary20250101a.htm</link>
          <description><![CDATA[The Federal Reserve]]></description>
          <pubDate>Wed, 01 Jan 2025 14:00:00 GMT</pubDate>
          <guid>monetary20250101a</guid>
        </item>
        </channel></rss>"#;
        let feed = parse_rss_or_atom(xml).unwrap();
        assert_eq!(feed.items.len(), 1);
        assert!(feed.items[0].title.contains("FOMC"));
        assert!(parse_rfc2822_or_iso(feed.items[0].published_raw.as_deref().unwrap()).is_some());
    }

    #[test]
    fn rejects_empty() {
        assert!(matches!(parse_rss_or_atom("  "), Err(RssError::Empty)));
    }

    #[test]
    fn rejects_garbage_without_items() {
        let xml = r#"<?xml version="1.0"?><rss><channel><title>x</title></channel></rss>"#;
        assert!(matches!(parse_rss_or_atom(xml), Err(RssError::NoItems)));
    }
}
