use serde::{Deserialize, Serialize};

use crate::Timeframe;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default)]
    pub market_data: MarketDataConfig,
    #[serde(default)]
    pub trading: TradingConfig,
    #[serde(default)]
    pub server: ServerConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub gemini_model: String,
    pub embedding_model: String,
    pub base_url: String,
    pub temperature: f32,
    pub timeout_seconds: u64,
    /// Overall wall-clock budget for a multi-agent analysis request.
    pub analysis_budget_seconds: u64,
    pub context_window: u32,
    pub max_output_tokens: u32,
    pub max_concurrent_requests: usize,
    pub automatic_analysis: bool,
    pub cache_ttl_seconds: u64,
    /// offline | fast | specialist | deep
    pub analysis_mode: String,
    pub cloud_opt_in: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: "ollama".into(),
            model: "qwen3:4b-instruct".into(),
            gemini_model: "gemini-flash-lite-latest".into(),
            embedding_model: "embeddinggemma:latest".into(),
            base_url: "http://127.0.0.1:11434".into(),
            temperature: 0.1,
            timeout_seconds: 45,
            analysis_budget_seconds: 90,
            context_window: 4096,
            max_output_tokens: 2048,
            max_concurrent_requests: 2,
            automatic_analysis: false,
            cache_ttl_seconds: 120,
            analysis_mode: "fast".into(),
            cloud_opt_in: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketDataConfig {
    pub provider: String,
    pub symbol: String,
    pub poll_interval_seconds: u64,
    pub default_timeframe: String,
    pub request_timeout_seconds: u64,
    pub stale_after_seconds: f64,
    pub mode: String,
}

impl Default for MarketDataConfig {
    fn default() -> Self {
        Self {
            provider: "yahoo".into(),
            symbol: "SPY".into(),
            poll_interval_seconds: 60,
            default_timeframe: Timeframe::M5.as_str().into(),
            request_timeout_seconds: 20,
            stale_after_seconds: 900.0,
            mode: "live_provider".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TradingConfig {
    pub mode: String,
    pub live_execution_enabled: bool,
}

impl Default for TradingConfig {
    fn default() -> Self {
        Self {
            mode: "research".into(),
            live_execution_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub bind: String,
    /// Comma-separated explicit browser origins (Vite / same-origin).
    pub cors_origins: String,
    /// Legacy single-origin field — merged into cors_origins when present.
    #[serde(default)]
    pub cors_origin: String,
    /// Require per-instance session token for mutating APIs and WebSockets.
    pub require_session_token: bool,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8080".into(),
            cors_origins: "http://127.0.0.1:5173,http://localhost:5173,http://127.0.0.1:8080,http://localhost:8080"
                .into(),
            cors_origin: String::new(),
            require_session_token: true,
        }
    }
}

impl ServerConfig {
    pub fn allowed_origins(&self) -> Vec<String> {
        let mut out = Vec::new();
        for part in self
            .cors_origins
            .split(',')
            .chain(std::iter::once(self.cors_origin.as_str()))
        {
            let t = part.trim();
            if !t.is_empty() && !out.iter().any(|x| x == t) {
                out.push(t.to_string());
            }
        }
        out
    }
}

impl AppConfig {
    pub fn load_or_default(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                eprintln!("config parse error ({e}); using defaults");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }
}
