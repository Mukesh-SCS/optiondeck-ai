//! Shared domain types for OptionDesk AI.

pub mod calendar;
pub mod candle;
pub mod config;
pub mod data_quality;
pub mod market_status;
pub mod quote;
pub mod session;
pub mod timeframe;

pub use calendar::{is_early_close, is_equity_holiday, is_trading_day, CALENDAR_VERSION};
pub use candle::{Candle, CandleSeries};
pub use config::{AiConfig, AppConfig, MarketDataConfig, ServerConfig, TradingConfig};
pub use data_quality::{DataProvenance, DataState, ProviderHealth};
pub use market_status::{MarketSession, MarketStatus};
pub use quote::UnderlyingQuote;
pub use session::{
    current_regular_session_candles, current_session_ohlc, is_regular_session_bar,
    next_regular_open, ny_date, previous_regular_session_hl, regular_session_key, NySessionClock,
};
pub use timeframe::Timeframe;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("{0}")]
    Message(String),
    #[error("invalid candle: {0}")]
    InvalidCandle(String),
    #[error("insufficient history: need {need}, have {have}")]
    InsufficientHistory { need: usize, have: usize },
}
