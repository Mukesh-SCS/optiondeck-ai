//! Market data providers, caching, and backend polling.

pub mod cache;
pub mod error;
pub mod poller;
pub mod provider;
pub mod simulation;
pub mod snapshot;
pub mod yahoo;

pub use cache::MarketCache;
pub use error::{MarketDataError, Result};
pub use poller::{MarketEvent, MarketPoller};
pub use provider::{MarketDataCapabilities, MarketDataProvider};
pub use simulation::SimulationProvider;
pub use snapshot::MarketSnapshot;
pub use yahoo::YahooFinanceProvider;
