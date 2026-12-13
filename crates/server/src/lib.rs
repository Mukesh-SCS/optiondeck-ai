//! OptionDesk AI server library — shared by the CLI binary and the desktop shell.

pub mod opening_range;
pub mod research;
pub mod risk;
pub mod routes;
pub mod state;
pub mod strategies;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use optiondesk_ai_providers::{AgentOrchestrator, OllamaProvider, SharedAiSettings};
use optiondesk_core::{AppConfig, Timeframe};
use optiondesk_market_data::{MarketCache, MarketPoller, SimulationProvider, YahooFinanceProvider};
use optiondesk_news_engine::{seed_economic_calendar, NewsIngestor, NewsStore};
use state::AppState;
use tokio::sync::oneshot;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ServerPaths {
    pub config_path: PathBuf,
    pub data_dir: PathBuf,
    pub skills_dir: PathBuf,
    pub static_dir: Option<PathBuf>,
    /// Bind address; use `127.0.0.1:0` for an ephemeral loopback port.
    pub bind: String,
}

impl Default for ServerPaths {
    fn default() -> Self {
        Self {
            config_path: PathBuf::from("configs/default.toml"),
            data_dir: PathBuf::from("data"),
            skills_dir: PathBuf::from("skills"),
            static_dir: Some(PathBuf::from("apps/web/dist")),
            bind: "127.0.0.1:8080".into(),
        }
    }
}

pub struct RunningServer {
    pub addr: SocketAddr,
    pub shutdown_tx: oneshot::Sender<()>,
    pub join: tokio::task::JoinHandle<()>,
}

/// Best-effort single-instance marker. Callers should hold the returned file until exit.
pub fn acquire_instance_lock(data_dir: &Path) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let exclusive = data_dir.join("optiondesk.instance");
    let lock_path = data_dir.join("optiondesk.lock");
    match std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&exclusive)
    {
        Ok(f) => {
            let _ = std::fs::write(&lock_path, format!("{}\n", std::process::id()));
            Ok(f)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let age_secs = std::fs::metadata(&exclusive)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.elapsed().ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if age_secs > 86_400 {
                let _ = std::fs::remove_file(&exclusive);
                let f = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&exclusive)
                    .map_err(|e2| format!("instance lock busy after stale cleanup: {e2}"))?;
                let _ = std::fs::write(&lock_path, format!("{}\n", std::process::id()));
                return Ok(f);
            }
            Err(format!(
                "Another OptionDesk AI instance appears to be running (lock {exclusive:?})"
            ))
        }
        Err(e) => Err(format!("instance lock failed: {e}")),
    }
}

pub fn release_instance_lock(data_dir: &Path) {
    let _ = std::fs::remove_file(data_dir.join("optiondesk.instance"));
    let _ = std::fs::remove_file(data_dir.join("optiondesk.lock"));
}

/// Build and serve the OptionDesk API (+ optional static UI) until shutdown.
pub async fn serve(paths: ServerPaths) -> Result<RunningServer, String> {
    std::fs::create_dir_all(&paths.data_dir).map_err(|e| e.to_string())?;

    let mut config_owned = AppConfig::load_or_default(&paths.config_path);
    config_owned.server.bind = paths.bind.clone();
    let config = Arc::new(config_owned);

    let ai_settings_path = paths.data_dir.join("ai_settings.json");
    let ai_settings = SharedAiSettings::load(&ai_settings_path);
    ai_settings.update(|s| {
        if s.model.is_empty() {
            s.model = "qwen3:4b-instruct".into();
        }
        if s.base_url.is_empty() {
            s.base_url = config.ai.base_url.clone();
        }
        if s.embedding_model.is_empty() {
            s.embedding_model = "embeddinggemma:latest".into();
        }
    });

    let symbol = config.market_data.symbol.clone();
    let timeframe: Timeframe = config
        .market_data
        .default_timeframe
        .parse()
        .unwrap_or(Timeframe::M5);

    let cache = MarketCache::new();
    cache.set_stale_after(config.market_data.stale_after_seconds);

    let provider: Arc<dyn optiondesk_market_data::MarketDataProvider> =
        if config.market_data.mode.eq_ignore_ascii_case("simulated")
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
                    return Err(format!("Cannot start without market data provider: {e}"));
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

    let research_db = paths.data_dir.join("research_signals.db");
    let research = Arc::new(
        research::ResearchEngine::new(paths.skills_dir.clone(), research_db)
            .map_err(|e| format!("research engine required valid skills registry: {e}"))?,
    );

    research::spawn_research_worker(research.clone(), cache.clone(), market_rx, symbol.clone());

    if let Some(snap) = cache.get(&symbol, Timeframe::M5) {
        let m1 = cache.get(&symbol, Timeframe::M1).map(|s| s.candles.candles);
        let quote_age = snap
            .quote
            .exchange_timestamp
            .or(snap.provenance.exchange_timestamp)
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

    let news_db = paths.data_dir.join("news.db");
    let news_store = NewsStore::open(&news_db).map_err(|e| format!("news store required: {e}"))?;
    let _ = seed_economic_calendar(&news_store);
    let news = Arc::new(NewsIngestor::new(
        news_store,
        NewsIngestor::default_providers(),
    ));
    {
        let news_bg = news.clone();
        tokio::spawn(async move {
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

    let static_dir = paths
        .static_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("apps/web/dist"));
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
        Router::new()
            .merge(api)
            .route(
                "/",
                get(|| async {
                    axum::response::Html(
                        r#"<!doctype html><html><body style="background:#0b1018;color:#e6edf6;font-family:system-ui;padding:2rem">
                        <h1>OptionDesk AI API</h1>
                        <p>Backend is running. Frontend bundle not found beside the server.</p>
                        <p><a style="color:#8abaff" href="/api/health">/api/health</a></p>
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
        .map_err(|e| format!("bind {bind}: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?;
    info!("OptionDesk AI listening on http://{addr}");

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let join = tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async {
            let _ = shutdown_rx.await;
            info!("server shutdown requested");
        });
        if let Err(e) = serve.await {
            warn!(error = %e, "server exited with error");
        }
    });

    Ok(RunningServer {
        addr,
        shutdown_tx,
        join,
    })
}

/// Blocking convenience for the CLI binary: serve until Ctrl-C / process exit.
pub async fn run_until_ctrl_c(paths: ServerPaths) -> Result<(), String> {
    let running = serve(paths).await?;
    info!("OptionDesk AI ready at http://{}", running.addr);
    tokio::signal::ctrl_c()
        .await
        .map_err(|e| format!("ctrl_c: {e}"))?;
    let _ = running.shutdown_tx.send(());
    let _ = running.join.await;
    Ok(())
}
