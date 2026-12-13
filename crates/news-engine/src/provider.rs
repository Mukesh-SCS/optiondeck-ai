use async_trait::async_trait;
use chrono::Utc;
use std::time::Duration;
use tracing::{info, warn};

use crate::normalize::normalize_item;
use crate::rss::parse_rss_or_atom;
use crate::schemas::{NewsItem, ProviderHealth, SourceReliability};
use crate::storage::NewsStore;

#[async_trait]
pub trait NewsProvider: Send + Sync {
    fn id(&self) -> &str;
    fn publisher(&self) -> &str;
    fn reliability(&self) -> SourceReliability;
    async fn fetch(&self) -> Result<FetchResult, String>;
}

pub struct FetchResult {
    pub body: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub struct RssHttpProvider {
    pub id: String,
    pub publisher: String,
    pub url: String,
    pub reliability: SourceReliability,
    pub symbols: Vec<String>,
    client: reqwest::Client,
    etag: parking_lot::Mutex<Option<String>>,
    last_modified: parking_lot::Mutex<Option<String>>,
}

impl RssHttpProvider {
    pub fn new(
        id: impl Into<String>,
        publisher: impl Into<String>,
        url: impl Into<String>,
        reliability: SourceReliability,
        symbols: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            publisher: publisher.into(),
            url: url.into(),
            reliability,
            symbols,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(25))
                .user_agent("OptionDeskAI/0.1 (+local research; respectful polling)")
                .build()
                .expect("client"),
            etag: parking_lot::Mutex::new(None),
            last_modified: parking_lot::Mutex::new(None),
        }
    }
}

#[async_trait]
impl NewsProvider for RssHttpProvider {
    fn id(&self) -> &str {
        &self.id
    }
    fn publisher(&self) -> &str {
        &self.publisher
    }
    fn reliability(&self) -> SourceReliability {
        self.reliability
    }
    async fn fetch(&self) -> Result<FetchResult, String> {
        let mut req = self.client.get(&self.url);
        if let Some(e) = self.etag.lock().clone() {
            req = req.header("If-None-Match", e);
        }
        if let Some(m) = self.last_modified.lock().clone() {
            req = req.header("If-Modified-Since", m);
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchResult {
                body: String::new(),
                etag: self.etag.lock().clone(),
                last_modified: self.last_modified.lock().clone(),
            });
        }
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let etag = resp
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let last_modified = resp
            .headers()
            .get("last-modified")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        if let Some(e) = etag.clone() {
            *self.etag.lock() = Some(e);
        }
        if let Some(m) = last_modified.clone() {
            *self.last_modified.lock() = Some(m);
        }
        let body = resp.text().await.map_err(|e| e.to_string())?;
        Ok(FetchResult {
            body,
            etag,
            last_modified,
        })
    }
}

pub struct NewsIngestor {
    providers: Vec<Box<dyn NewsProvider>>,
    store: NewsStore,
}

impl NewsIngestor {
    pub fn new(store: NewsStore, providers: Vec<Box<dyn NewsProvider>>) -> Self {
        Self { providers, store }
    }

    pub fn store(&self) -> &NewsStore {
        &self.store
    }

    pub fn default_providers() -> Vec<Box<dyn NewsProvider>> {
        vec![
            Box::new(RssHttpProvider::new(
                "fed_monetary",
                "Federal Reserve Board",
                "https://www.federalreserve.gov/feeds/press_monetary.xml",
                SourceReliability::Official,
                vec!["SPY".into()],
            )),
            Box::new(RssHttpProvider::new(
                "fed_all",
                "Federal Reserve Board",
                "https://www.federalreserve.gov/feeds/press_all.xml",
                SourceReliability::Official,
                vec!["SPY".into()],
            )),
            Box::new(RssHttpProvider::new(
                "yahoo_spy",
                "Yahoo Finance",
                "https://feeds.finance.yahoo.com/rss/2.0/headline?s=SPY&region=US&lang=en-US",
                SourceReliability::Unofficial,
                vec!["SPY".into()],
            )),
        ]
    }

    pub async fn refresh_all(&self) -> Vec<ProviderHealth> {
        let mut health = Vec::new();
        let now = Utc::now();
        for p in &self.providers {
            match p.fetch().await {
                Ok(fetch) => {
                    if fetch.body.is_empty() {
                        let _ = self.store.record_source(
                            p.id(),
                            true,
                            None,
                            fetch.etag.as_deref(),
                            fetch.last_modified.as_deref(),
                            0,
                            now,
                        );
                        health.push(ProviderHealth {
                            provider: p.id().into(),
                            healthy: true,
                            last_success_at: Some(now),
                            last_error: None,
                            last_etag: fetch.etag,
                            last_modified: fetch.last_modified,
                            items_last_fetch: 0,
                        });
                        continue;
                    }
                    match parse_rss_or_atom(&fetch.body) {
                        Ok(feed) => {
                            let mut n_new = 0usize;
                            for raw in &feed.items {
                                let item = normalize_item(
                                    p.id(),
                                    p.publisher(),
                                    p.reliability(),
                                    raw,
                                    now,
                                    &[], // filled below for yahoo
                                );
                                let mut item = item;
                                item.symbols = vec!["SPY".into()];
                                match self.store.upsert_news(&item) {
                                    Ok(true) => n_new += 1,
                                    Ok(false) => {}
                                    Err(e) => warn!(error=%e, "news upsert failed"),
                                }
                            }
                            info!(
                                provider = p.id(),
                                items = feed.items.len(),
                                n_new,
                                "news ingested"
                            );
                            let _ = self.store.record_source(
                                p.id(),
                                true,
                                None,
                                fetch.etag.as_deref(),
                                fetch.last_modified.as_deref(),
                                feed.items.len(),
                                now,
                            );
                            health.push(ProviderHealth {
                                provider: p.id().into(),
                                healthy: true,
                                last_success_at: Some(now),
                                last_error: None,
                                last_etag: fetch.etag,
                                last_modified: fetch.last_modified,
                                items_last_fetch: feed.items.len(),
                            });
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            let _ = self.store.record_source(
                                p.id(),
                                false,
                                Some(&msg),
                                None,
                                None,
                                0,
                                now,
                            );
                            health.push(ProviderHealth {
                                provider: p.id().into(),
                                healthy: false,
                                last_success_at: None,
                                last_error: Some(msg),
                                last_etag: None,
                                last_modified: None,
                                items_last_fetch: 0,
                            });
                        }
                    }
                }
                Err(e) => {
                    let _ = self
                        .store
                        .record_source(p.id(), false, Some(&e), None, None, 0, now);
                    health.push(ProviderHealth {
                        provider: p.id().into(),
                        healthy: false,
                        last_success_at: None,
                        last_error: Some(e),
                        last_etag: None,
                        last_modified: None,
                        items_last_fetch: 0,
                    });
                }
            }
        }
        health
    }

    pub fn ingest_xml_fixture(
        &self,
        provider: &str,
        publisher: &str,
        reliability: SourceReliability,
        xml: &str,
    ) -> Result<Vec<NewsItem>, String> {
        let feed = parse_rss_or_atom(xml).map_err(|e| e.to_string())?;
        let now = Utc::now();
        let mut out = Vec::new();
        for raw in &feed.items {
            let item = normalize_item(provider, publisher, reliability, raw, now, &["SPY".into()]);
            let _ = self.store.upsert_news(&item);
            out.push(item);
        }
        Ok(out)
    }
}
