use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use optiondesk_core::{
    Candle, CandleSeries, DataProvenance, MarketStatus, NySessionClock, Timeframe, UnderlyingQuote,
};
use serde_json::Value;
use tracing::{debug, warn};

use crate::error::{MarketDataError, Result};
use crate::provider::{MarketDataCapabilities, MarketDataProvider};
use crate::snapshot::MarketSnapshot;

const HOSTS: &[&str] = &[
    "https://query2.finance.yahoo.com",
    "https://query1.finance.yahoo.com",
];
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) OptionDeskAI/0.1";

pub struct YahooFinanceProvider {
    client: reqwest::Client,
    stale_after_seconds: f64,
}

impl YahooFinanceProvider {
    pub fn new(timeout_secs: u64, stale_after_seconds: f64) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .user_agent(UA)
            .build()
            .map_err(|e| MarketDataError::Http(e.to_string()))?;
        Ok(Self {
            client,
            stale_after_seconds,
        })
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let mut last_err = String::from("no answer");
        for attempt in 0..2u32 {
            let mut saw_429 = false;
            for host in HOSTS {
                let url = format!("{host}{path}");
                match self.client.get(&url).send().await {
                    Ok(resp) => {
                        let status = resp.status();
                        let body = resp
                            .text()
                            .await
                            .map_err(|e| MarketDataError::Http(e.to_string()))?;
                        if status.as_u16() == 429 {
                            saw_429 = true;
                            last_err = "HTTP 429".into();
                            continue;
                        }
                        if status.is_server_error() {
                            last_err = format!("HTTP {status}");
                            continue;
                        }
                        if !status.is_success() {
                            if body.trim_start().starts_with('{') {
                                return serde_json::from_str(&body)
                                    .map_err(|e| MarketDataError::Parse(e.to_string()));
                            }
                            return Err(MarketDataError::Http(format!(
                                "HTTP {status} for {path}"
                            )));
                        }
                        return serde_json::from_str(&body)
                            .map_err(|e| MarketDataError::Parse(e.to_string()));
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        continue;
                    }
                }
            }
            if attempt == 0 && saw_429 {
                tokio::time::sleep(Duration::from_secs(2u64.pow(attempt + 1))).await;
                continue;
            }
            break;
        }
        Err(MarketDataError::Unavailable(format!(
            "Yahoo unavailable: {last_err}"
        )))
    }

    pub fn parse_chart(doc: &Value, symbol: &str, timeframe: Timeframe) -> Result<(CandleSeries, UnderlyingQuote, DataProvenance)> {
        let retrieved_at = Utc::now();
        let chart = doc
            .get("chart")
            .ok_or_else(|| MarketDataError::InvalidResponse("missing chart".into()))?;
        let result = chart
            .get("result")
            .and_then(|r| r.as_array())
            .and_then(|a| a.first())
            .ok_or_else(|| {
                let err = chart
                    .get("error")
                    .and_then(|e| e.get("description"))
                    .and_then(|d| d.as_str())
                    .unwrap_or("no data");
                MarketDataError::Unavailable(format!("no data for {symbol}: {err}"))
            })?;

        let meta = result.get("meta").cloned().unwrap_or(Value::Null);
        let timestamps = result
            .get("timestamp")
            .and_then(|t| t.as_array())
            .cloned()
            .unwrap_or_default();
        let quote_obj = result
            .get("indicators")
            .and_then(|i| i.get("quote"))
            .and_then(|q| q.as_array())
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);

        let opens = col(&quote_obj, "open");
        let highs = col(&quote_obj, "high");
        let lows = col(&quote_obj, "low");
        let closes = col(&quote_obj, "close");
        let volumes = col(&quote_obj, "volume");

        let interval_secs = timeframe.duration_secs();
        let now_secs = retrieved_at.timestamp();
        let mut warnings = Vec::new();
        let mut candles = Vec::with_capacity(timestamps.len());

        for (i, ts_v) in timestamps.iter().enumerate() {
            let Some(ts) = ts_v.as_i64() else {
                warnings.push(format!("non-integer timestamp at index {i}"));
                continue;
            };
            let (Some(o), Some(h), Some(l), Some(c)) = (
                opens.get(i).copied().flatten(),
                highs.get(i).copied().flatten(),
                lows.get(i).copied().flatten(),
                closes.get(i).copied().flatten(),
            ) else {
                // Missing OHLC — skip incomplete/null Yahoo bars
                continue;
            };
            let vol = volumes.get(i).copied().flatten();
            let incomplete = (now_secs - ts) < interval_secs;
            let candle = Candle {
                time: ts,
                open: o,
                high: h,
                low: l,
                close: c,
                volume: vol,
                incomplete,
            };
            if candle.validate().is_ok() {
                candles.push(candle);
            } else {
                warnings.push(format!("dropped invalid candle at {ts}"));
            }
        }

        let series = CandleSeries::new(symbol, timeframe.as_str(), candles).sanitize();

        let price = f64_field(&meta, "regularMarketPrice");
        let previous_close = f64_field(&meta, "previousClose")
            .or_else(|| f64_field(&meta, "chartPreviousClose"));
        let change = match (price, previous_close) {
            (Some(p), Some(pc)) => Some(p - pc),
            _ => None,
        };
        let change_percent = f64_field(&meta, "regularMarketChangePercent").or_else(|| {
            match (change, previous_close) {
                (Some(ch), Some(pc)) if pc != 0.0 => Some((ch / pc) * 100.0),
                _ => None,
            }
        });
        let exchange_timestamp = meta
            .get("regularMarketTime")
            .and_then(|v| v.as_i64())
            .and_then(|ts| DateTime::from_timestamp(ts, 0));

        let provenance =
            DataProvenance::classify_yahoo(retrieved_at, exchange_timestamp, 900.0, warnings);

        let quote = UnderlyingQuote {
            symbol: symbol.to_string(),
            price,
            open: series.candles.first().map(|c| c.open),
            high: f64_field(&meta, "regularMarketDayHigh")
                .or_else(|| series.candles.iter().map(|c| c.high).reduce(f64::max)),
            low: f64_field(&meta, "regularMarketDayLow")
                .or_else(|| series.candles.iter().map(|c| c.low).reduce(f64::min)),
            close: price.or_else(|| series.last().map(|c| c.close)),
            previous_close,
            change,
            change_percent,
            volume: f64_field(&meta, "regularMarketVolume"),
            exchange_timestamp,
            provenance: provenance.clone(),
        };

        Ok((series, quote, provenance))
    }

    fn chart_path(symbol: &str, timeframe: Timeframe, range: Option<&str>) -> String {
        let sym = symbol.to_ascii_uppercase().replace('.', "-");
        let rng = range.unwrap_or_else(|| timeframe.default_yahoo_range());
        format!(
            "/v8/finance/chart/{sym}?range={rng}&interval={}",
            timeframe.yahoo_interval()
        )
    }
}

fn col(obj: &Value, key: &str) -> Vec<Option<f64>> {
    obj.get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|v| {
                    if v.is_null() {
                        None
                    } else {
                        v.as_f64()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn f64_field(obj: &Value, key: &str) -> Option<f64> {
    obj.get(key).and_then(|v| v.as_f64())
}

fn previous_session_hl(series: &CandleSeries) -> (Option<f64>, Option<f64>) {
    // Best-effort: for intraday, use prior calendar day's bars if present.
    if series.candles.len() < 2 {
        return (None, None);
    }
    let last_day = series
        .last()
        .and_then(|c| c.open_time_utc())
        .map(|t| t.date_naive());
    let Some(last_day) = last_day else {
        return (None, None);
    };
    let prior: Vec<_> = series
        .candles
        .iter()
        .filter(|c| {
            c.open_time_utc()
                .map(|t| t.date_naive() < last_day)
                .unwrap_or(false)
        })
        .collect();
    if prior.is_empty() {
        return (None, None);
    }
    let day = prior.last().and_then(|c| c.open_time_utc()).map(|t| t.date_naive());
    let Some(day) = day else {
        return (None, None);
    };
    let day_bars: Vec<_> = prior
        .into_iter()
        .filter(|c| c.open_time_utc().map(|t| t.date_naive() == day).unwrap_or(false))
        .collect();
    let high = day_bars.iter().map(|c| c.high).reduce(f64::max);
    let low = day_bars.iter().map(|c| c.low).reduce(f64::min);
    (high, low)
}

#[async_trait]
impl MarketDataProvider for YahooFinanceProvider {
    fn name(&self) -> &str {
        "yahoo"
    }

    fn capabilities(&self) -> MarketDataCapabilities {
        MarketDataCapabilities {
            provider: "yahoo".into(),
            historical_candles: true,
            latest_quotes: true,
            options_chain: false,
            realtime_entitled: false,
            typical_delay_seconds: Some(900.0),
            supported_timeframes: Timeframe::all().iter().map(|t| t.as_str().into()).collect(),
        }
    }

    async fn health(&self) -> Result<bool> {
        match self
            .get_json("/v8/finance/chart/SPY?range=1d&interval=1d")
            .await
        {
            Ok(_) => Ok(true),
            Err(e) => {
                warn!(error = %e, "yahoo health check failed");
                Ok(false)
            }
        }
    }

    async fn candles(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        range: Option<&str>,
    ) -> Result<CandleSeries> {
        let path = Self::chart_path(symbol, timeframe, range);
        debug!(%path, "fetching yahoo candles");
        let doc = self.get_json(&path).await?;
        let (series, _, _) = Self::parse_chart(&doc, symbol, timeframe)?;
        Ok(series)
    }

    async fn quote(&self, symbol: &str) -> Result<UnderlyingQuote> {
        let path = Self::chart_path(symbol, Timeframe::M5, Some("1d"));
        let doc = self.get_json(&path).await?;
        let (_, quote, _) = Self::parse_chart(&doc, symbol, Timeframe::M5)?;
        Ok(quote)
    }

    async fn market_status(&self, symbol: &str) -> Result<MarketStatus> {
        Ok(NySessionClock::status(symbol, Utc::now()))
    }

    async fn snapshot(&self, symbol: &str, timeframe: Timeframe) -> Result<MarketSnapshot> {
        let path = Self::chart_path(symbol, timeframe, None);
        let doc = self.get_json(&path).await?;
        let (series, quote, provenance) = Self::parse_chart(&doc, symbol, timeframe)?;
        let status = self.market_status(symbol).await?;
        let (prev_h, prev_l) = previous_session_hl(&series);
        let mut provenance = provenance;
        if series.candles.is_empty() {
            provenance
                .warnings
                .push("Yahoo returned no usable candles".into());
        }
        // Re-evaluate staleness using configured threshold.
        if let Some(age) = provenance.data_age_seconds {
            if age > self.stale_after_seconds {
                provenance.state = optiondesk_core::DataState::Stale;
            }
        }

        Ok(MarketSnapshot {
            symbol: symbol.to_ascii_uppercase(),
            timeframe: timeframe.as_str().into(),
            quote,
            candles: series,
            status,
            provenance: provenance.clone(),
            previous_session_high: prev_h,
            previous_session_low: prev_l,
            live_allowed: false,
            reason: "Yahoo free data is delayed/unofficial; live options recommendations blocked"
                .into(),
            last_successful_update: Some(Utc::now()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_minimal_chart() {
        let doc = json!({
            "chart": {
                "result": [{
                    "meta": {
                        "symbol": "SPY",
                        "regularMarketPrice": 500.0,
                        "previousClose": 498.0,
                        "regularMarketTime": 1_700_000_000,
                        "regularMarketVolume": 1000.0
                    },
                    "timestamp": [1_700_000_000, 1_700_000_300],
                    "indicators": {
                        "quote": [{
                            "open": [499.0, 500.0],
                            "high": [501.0, 502.0],
                            "low": [498.0, 499.5],
                            "close": [500.0, 501.0],
                            "volume": [100.0, 110.0]
                        }]
                    }
                }],
                "error": null
            }
        });
        let (series, quote, prov) =
            YahooFinanceProvider::parse_chart(&doc, "SPY", Timeframe::M5).unwrap();
        assert_eq!(series.candles.len(), 2);
        assert_eq!(quote.price, Some(500.0));
        assert_ne!(prov.state, optiondesk_core::DataState::Live);
        assert_eq!(prov.source, "yahoo");
    }

    #[test]
    fn parse_skips_null_bars() {
        let doc = json!({
            "chart": {
                "result": [{
                    "meta": {"symbol": "SPY", "regularMarketPrice": 1.0, "regularMarketTime": 10},
                    "timestamp": [10, 20],
                    "indicators": {
                        "quote": [{
                            "open": [1.0, null],
                            "high": [1.1, null],
                            "low": [0.9, null],
                            "close": [1.05, null],
                            "volume": [1.0, null]
                        }]
                    }
                }]
            }
        });
        let (series, _, _) =
            YahooFinanceProvider::parse_chart(&doc, "SPY", Timeframe::M1).unwrap();
        assert_eq!(series.candles.len(), 1);
    }

    #[test]
    fn parse_fixture_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../data/fixtures/yahoo_spy_5m_1d.json"
        );
        let Ok(raw) = std::fs::read_to_string(path) else {
            // Fixture may be absent in some environments
            return;
        };
        let doc: Value = serde_json::from_str(&raw).unwrap();
        let (series, quote, prov) =
            YahooFinanceProvider::parse_chart(&doc, "SPY", Timeframe::M5).unwrap();
        assert!(!series.candles.is_empty());
        assert!(quote.price.is_some());
        assert_eq!(prov.source, "yahoo");
        assert_ne!(prov.state, optiondesk_core::DataState::Live);
    }
}
