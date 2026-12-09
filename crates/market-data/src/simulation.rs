use async_trait::async_trait;
use chrono::Utc;
use optiondesk_core::{
    Candle, CandleSeries, DataProvenance, MarketStatus, NySessionClock, Timeframe, UnderlyingQuote,
};

use crate::provider::{MarketDataCapabilities, MarketDataProvider};
use crate::snapshot::MarketSnapshot;
use crate::Result;

/// Explicit simulation / test fixture provider. Never used as silent fallback.
pub struct SimulationProvider;

impl SimulationProvider {
    pub fn demo_candles() -> Vec<Candle> {
        (0..90)
            .scan(600.0_f64, |p, i| {
                let open = *p;
                *p += 0.035 + (i as f64 * 0.73).sin() * 0.22;
                Some(Candle {
                    time: 1_733_150_100 + i * 60,
                    open,
                    high: open.max(*p) + 0.09,
                    low: open.min(*p) - 0.09,
                    close: *p,
                    volume: Some(1000.0 + i as f64 * 10.0),
                    incomplete: false,
                })
            })
            .collect()
    }
}

#[async_trait]
impl MarketDataProvider for SimulationProvider {
    fn name(&self) -> &str {
        "simulation"
    }

    fn capabilities(&self) -> MarketDataCapabilities {
        MarketDataCapabilities {
            provider: "simulation".into(),
            historical_candles: true,
            latest_quotes: true,
            options_chain: false,
            realtime_entitled: false,
            typical_delay_seconds: None,
            supported_timeframes: Timeframe::all().iter().map(|t| t.as_str().into()).collect(),
        }
    }

    async fn health(&self) -> Result<bool> {
        Ok(true)
    }

    async fn candles(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        _range: Option<&str>,
    ) -> Result<CandleSeries> {
        Ok(CandleSeries::new(symbol, timeframe.as_str(), Self::demo_candles()).sanitize())
    }

    async fn quote(&self, symbol: &str) -> Result<UnderlyingQuote> {
        let candles = Self::demo_candles();
        let last = candles.last().cloned().unwrap();
        let prev = candles
            .get(candles.len().saturating_sub(2))
            .map(|c| c.close);
        let provenance = DataProvenance::simulated(Utc::now());
        Ok(UnderlyingQuote {
            symbol: symbol.into(),
            price: Some(last.close),
            open: Some(candles[0].open),
            high: Some(candles.iter().map(|c| c.high).fold(f64::MIN, f64::max)),
            low: Some(candles.iter().map(|c| c.low).fold(f64::MAX, f64::min)),
            close: Some(last.close),
            previous_close: prev,
            change: prev.map(|p| last.close - p),
            change_percent: prev.map(|p| ((last.close - p) / p) * 100.0),
            volume: last.volume,
            exchange_timestamp: None,
            provenance,
        })
    }

    async fn market_status(&self, symbol: &str) -> Result<MarketStatus> {
        Ok(NySessionClock::status(symbol, Utc::now()))
    }

    async fn snapshot(&self, symbol: &str, timeframe: Timeframe) -> Result<MarketSnapshot> {
        let candles = self.candles(symbol, timeframe, None).await?;
        let quote = self.quote(symbol).await?;
        let status = self.market_status(symbol).await?;
        let provenance = DataProvenance::simulated(Utc::now());
        Ok(MarketSnapshot {
            symbol: symbol.into(),
            timeframe: timeframe.as_str().into(),
            quote,
            candles,
            status,
            provenance,
            previous_session_high: None,
            previous_session_low: None,
            live_allowed: false,
            reason: "SIMULATED mode — not verified market data".into(),
            last_successful_update: Some(Utc::now()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_ohlc_valid() {
        assert!(SimulationProvider::demo_candles()
            .iter()
            .all(|c| c.high >= c.open.max(c.close) && c.low <= c.open.min(c.close)));
    }
}
