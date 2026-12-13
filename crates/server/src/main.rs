mod opening_range;
mod research;
mod risk;
mod routes;
mod state;
mod strategies;

use std::path::PathBuf;
use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use optiondesk_ai_providers::{AgentOrchestrator, OllamaProvider, SharedAiSettings};
use optiondesk_core::{AppConfig, Timeframe};
use optiondesk_market_data::{MarketCache, MarketPoller, SimulationProvider, YahooFinanceProvider};
use optiondesk_news_engine::{seed_economic_calendar, NewsIngestor, NewsStore};
use state::AppState;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing::{info, warn};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "info,optiondesk_server=debug,optiondesk_market_data=info".into()
            }),
        )
        .init();

    let config_path = PathBuf::from("configs/default.toml");
    let config = Arc::new(AppConfig::load_or_default(&config_path));

    let ai_settings = SharedAiSettings::load("data/ai_settings.json");
    // Ensure defaults match installed model
    ai_settings.update(|s| {
        if s.model.is_empty() {
            s.model = "qwen3:4b-instruct".into();
        }
        if s.base_url.is_empty() {
            s.base_url = config.ai.base_url.clone();
        }
        s.embedding_model = "embeddinggemma:latest".into();
    });

    let symbol = config.market_data.symbol.clone();
    let timeframe: Timeframe = config
        .market_data
        .default_timeframe
        .parse()
        .unwrap_or(Timeframe::M5);

    let cache = MarketCache::new();

    let provider: Arc<dyn optiondesk_market_data::MarketDataProvider> = if config
        .market_data
        .mode
        .eq_ignore_ascii_case("simulated")
        || std::env::var("MARKET_DATA_MODE").unwrap_or_default() == "simulated"
    {
        warn!("SIMULATED market data mode explicitly enabled");
        Arc::new(SimulationProvider)
    } else {
        match YahooFinanceProvider::new(
            config.market_data.request_timeout_seconds,
            config.market_data.stale_after_seconds,
        ) {
            Ok(y) => Arc::new(y),
            Err(e) => {
                warn!(error = %e, "failed to init Yahoo provider — refusing silent synthetic fallback");
                // Still start with Yahoo struct error path via Simulation only if forced
                panic!("Cannot start without market data provider: {e}");
            }
        }
    };

    let (poller, market_rx) = MarketPoller::new(
        provider.clone(),
        cache.clone(),
        symbol.clone(),
        timeframe,
        config.market_data.poll_interval_seconds,
    );
    let poller = Arc::new(poller);

    // Initial fetch (strategy M5 + supporting TFs)
    match poller.refresh_once().await {
        Ok(snap) => info!(
            candles = snap.candles.candles.len(),
            state = ?snap.provenance.state,
            price = ?snap.quote.price,
            "initial market snapshot loaded (canonical strategy TF=5m)"
        ),
        Err(e) => {
            warn!(error = %e, "initial market snapshot failed — chart will show UNAVAILABLE until recovery")
        }
    }
    poller.clone().spawn();

    let ollama = Arc::new(OllamaProvider::new(ai_settings.get().base_url.clone()));
    let ai = Arc::new(AgentOrchestrator::new(ollama, ai_settings.clone()));

    let research = Arc::new(
        research::ResearchEngine::new(
            PathBuf::from("skills"),
            PathBuf::from("data/research_signals.db"),
        )
        .unwrap_or_else(|e| {
            panic!("research engine required valid skills registry: {e}");
        }),
    );

    // Central research worker — evaluates once per M5 market update
    research::spawn_research_worker(research.clone(), cache.clone(), market_rx, symbol.clone());

    // Seed research from current M5 cache if available
    if let Some(snap) = cache.get(&symbol, Timeframe::M5) {
        let m1 = cache.get(&symbol, Timeframe::M1).map(|s| s.candles.candles);
        let quote_age = snap
            .quote
            .exchange_timestamp
            .or(Some(snap.provenance.retrieved_at))
            .map(|t| (chrono::Utc::now() - t).num_seconds());
        let _ = research.on_setup_feed_update(
            &symbol,
            &snap.candles.candles,
            m1,
            snap.provenance.state,
            snap.status.session,
            quote_age,
            None,
        );
    }

    let news_store = NewsStore::open("data/news.db").unwrap_or_else(|e| {
        panic!("news store required: {e}");
    });
    let _ = seed_economic_calendar(&news_store);
    let news = Arc::new(NewsIngestor::new(
        news_store,
        NewsIngestor::default_providers(),
    ));
    // Background news poll — does not block quantitative engine
    {
        let news_bg = news.clone();
        tokio::spawn(async move {
            // Initial fetch
            let _ = news_bg.refresh_all().await;
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(300));
            loop {
                tick.tick().await;
                let health = news_bg.refresh_all().await;
                let ok = health.iter().filter(|h| h.healthy).count();
                info!(ok, total = health.len(), "news providers refreshed");
            }
        });
    }

    let state = AppState {
        config: config.clone(),
        cache,
        poller,
        ai,
        ai_settings,
        symbol: Arc::new(parking_lot::RwLock::new(symbol)),
        timeframe: Arc::new(parking_lot::RwLock::new(timeframe)),
        research,
        news,
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/api/health", get(routes::health))
        .route("/api/market/snapshot", get(routes::market_snapshot))
        .route("/api/market/candles", get(routes::market_candles))
        .route("/api/market/status", get(routes::market_status))
        .route("/api/indicators", get(routes::indicators))
        .route("/api/strategies", get(routes::strategies_handler))
        .route("/api/signals/current", get(routes::signals_current))
        .route("/api/signals/history", get(routes::signals_history))
        .route("/api/signals/{id}", get(routes::signals_by_id))
        .route("/api/skills", get(routes::skills_list))
        .route("/api/skills/status", get(routes::skills_status))
        .route("/api/scanner/results", get(routes::scanner_results))
        .route("/api/market/regime", get(routes::market_regime))
        .route("/api/market/multi-timeframe", get(routes::market_mtf))
        .route("/api/trade-plans", get(routes::trade_plans))
        .route("/api/decision/current", get(routes::decision_current))
        .route("/api/risk/status", get(routes::risk_status))
        .route("/api/options/chain", get(routes::options_chain))
        .route("/api/ai/status", get(routes::ai_status))
        .route(
            "/api/ai/settings",
            get(routes::ai_settings_get).put(routes::ai_settings_put),
        )
        .route("/api/ai/test-connection", post(routes::ai_test_connection))
        .route("/api/ai/test-inference", post(routes::ai_test_inference))
        .route("/api/ai/analyze", post(routes::ai_analyze))
        .route("/api/risk/check", post(routes::risk_check))
        .route("/api/news", get(routes::news))
        .route("/api/news/status", get(routes::news_status))
        .route("/api/news/refresh", post(routes::news_refresh))
        .route("/api/news/{id}", get(routes::news_by_id))
        .route("/api/economic-calendar", get(routes::economic_calendar))
        .route(
            "/api/economic-calendar/upcoming",
            get(routes::economic_calendar_upcoming),
        )
        .route("/api/ai/agents", get(routes::ai_agents))
        .route(
            "/api/intelligence/current",
            get(routes::intelligence_current),
        )
        .route("/api/positions", get(routes::positions))
        .route("/api/journal", get(routes::journal))
        .route("/ws/market", get(routes::ws_market));

    let static_dir = PathBuf::from("apps/web/dist");
    let app = if static_dir.join("index.html").exists() {
        Router::new()
            .merge(api)
            .fallback_service(
                ServeDir::new(&static_dir)
                    .not_found_service(ServeFile::new(static_dir.join("index.html"))),
            )
            .layer(cors)
            .with_state(state)
    } else {
        // Dev: serve legacy index or API-only with a tiny redirect hint
        Router::new()
            .merge(api)
            .route(
                "/",
                get(|| async {
                    axum::response::Html(
                        r#"<!doctype html><html><body style="background:#0b1018;color:#e6edf6;font-family:system-ui;padding:2rem">
                        <h1>OptionDesk AI API</h1>
                        <p>Backend is running. Build the React app (<code>apps/web</code>) or open the Vite dev server.</p>
                        <p><a style="color:#8abaff" href="/api/market/snapshot">/api/market/snapshot</a> ·
                        <a style="color:#8abaff" href="/api/health">/api/health</a></p>
                        </body></html>"#,
                    )
                }),
            )
            .layer(cors)
            .with_state(state)
    };

    let bind = config.server.bind.clone();
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|e| panic!("bind {bind}: {e}"));
    info!("OptionDesk AI listening on http://{bind}");
    axum::serve(listener, app).await.expect("server");
}
