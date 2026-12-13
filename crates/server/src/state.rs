use std::path::PathBuf;
use std::sync::Arc;

use optiondesk_ai_providers::{AgentOrchestrator, SharedAiSettings};
use optiondesk_companion_engine::SharedCompanion;
use optiondesk_core::{AppConfig, Timeframe};
use optiondesk_market_data::{MarketCache, MarketPoller};
use optiondesk_news_engine::NewsIngestor;
use parking_lot::RwLock;

use crate::forward_log::ForwardTestLog;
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
    pub companion: SharedCompanion,
    pub data_dir: PathBuf,
    pub session_token: Arc<String>,
    pub allowed_origins: Arc<Vec<String>>,
    pub require_session_token: bool,
    pub forward_log: Arc<ForwardTestLog>,
}
