//! Shared domain types for OptionDesk AI.

pub mod candle;
pub mod config;
pub mod data_quality;
pub mod market_status;
pub mod quote;
pub mod session;
pub mod timeframe;

pub use candle::{Candle, CandleSeries};
pub use config::{AiConfig, AppConfig, MarketDataConfig, ServerConfig, TradingConfig};
pub use data_quality::{DataProvenance, DataState, ProviderHealth};
pub use market_status::{MarketSession, MarketStatus};
pub use quote::UnderlyingQuote;
pub use session::NySessionClock;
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
