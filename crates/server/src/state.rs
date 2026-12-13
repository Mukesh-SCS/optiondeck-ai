use std::sync::Arc;

use optiondesk_ai_providers::{AgentOrchestrator, SharedAiSettings};
use optiondesk_core::{AppConfig, Timeframe};
use optiondesk_market_data::{MarketCache, MarketPoller};
use optiondesk_news_engine::NewsIngestor;
use parking_lot::RwLock;

use crate::research::SharedResearch;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub cache: Arc<MarketCache>,
    pub poller: Arc<MarketPoller>,
    pub ai: Arc<AgentOrchestrator>,
    pub ai_settings: SharedAiSettings,
    pub symbol: Arc<RwLock<String>>,
    pub timeframe: Arc<RwLock<Timeframe>>,
    pub research: SharedResearch,
    pub news: Arc<NewsIngestor>,
}
