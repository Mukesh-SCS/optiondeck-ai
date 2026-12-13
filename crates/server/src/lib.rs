//! OptionDesk AI server library — shared by the CLI binary and the desktop shell.

pub mod companion;
pub mod forward_log;
pub mod paper;
pub mod instance_lock;
pub mod opening_range;
pub mod research;
pub mod risk;
pub mod routes;
pub mod security;
pub mod state;
pub mod strategies;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::middleware;
use axum::routing::{get, post};
use axum::Router;
use optiondesk_ai_providers::{AgentOrchestrator, ProviderRegistry, SecretStore, SharedAiSettings};
use optiondesk_core::{AppConfig, Timeframe};
use optiondesk_market_data::{MarketCache, MarketPoller, SimulationProvider, YahooFinanceProvider};
use optiondesk_news_engine::{seed_economic_calendar, NewsIngestor, NewsStore};
use state::AppState;
use tokio::sync::oneshot;
use tower_http::services::{ServeDir, ServeFile};
use tracing::{info, warn};
use uuid::Uuid;

pub use instance_lock::InstanceLock;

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
    pub session_token: String,
    pub shutdown_tx: oneshot::Sender<()>,
    pub join: tokio::task::JoinHandle<()>,
}

/// Install file logging under `{data_dir}/logs` with daily rotation.
pub fn init_file_logging(
    data_dir: &std::path::Path,
) -> Result<tracing_appender::non_blocking::WorkerGuard, String> {
    let log_dir = data_dir.join("logs");
    std::fs::create_dir_all(&log_dir).map_err(|e| e.to_string())?;
    let file_appender = tracing_appender::rolling::daily(&log_dir, "optiondesk.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        "info,optiondesk_server=debug,optiondesk_market_data=info,optiondesk_desktop=debug".into()
    });
    let _ = tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(non_blocking)
                .with_ansi(false),
        )
        .try_init();
    Ok(guard)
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
        if s.gemini_model.is_empty()
            || s.gemini_model == "gemini-flash-latest"
            || s.gemini_model == "gemini-2.5-flash"
        {
            // Prefer lite for structured JSON — flash-latest burns output tokens on thinking.
            s.gemini_model = "gemini-flash-lite-latest".into();
        }
        if s.max_output_tokens < 1024 {
            s.max_output_tokens = 2048;
        }
        if s.base_url.is_empty() {
            s.base_url = config.ai.base_url.clone();
        }
        if s.embedding_model.is_empty() {
            s.embedding_model = "embeddinggemma:latest".into();
        }
        if s.analysis_mode.is_empty() {
            s.analysis_mode = "fast".into();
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

    let secrets = SecretStore::new().with_env_candidates([
        paths.data_dir.join(".env"),
        PathBuf::from(".env"),
        std::env::current_dir().unwrap_or_default().join(".env"),
    ]);
    let registry = Arc::new(ProviderRegistry::new(ai_settings.clone(), secrets));
    let ai = Arc::new(AgentOrchestrator::new(registry, ai_settings.clone()));

    let research_db = paths.data_dir.join("research_signals.db");
    let research = Arc::new(
        research::ResearchEngine::new(paths.skills_dir.clone(), research_db)
            .map_err(|e| format!("research engine required valid skills registry: {e}"))?,
    );

    let forward_log = Arc::new(forward_log::ForwardTestLog::open(&paths.data_dir));
    research::spawn_research_worker(
        research.clone(),
        cache.clone(),
        market_rx,
        symbol.clone(),
        forward_log.clone(),
    );

    let companion = companion::open_companion(&paths.data_dir);
    companion::spawn_companion_worker(
        companion.clone(),
        research.clone(),
        poller.subscribe(),
    );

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
        let dash = companion.clone();
        tokio::spawn(async move {

            let mut tick = tokio::time::interval(std::time::Duration::from_secs(300));
            loop {
                tick.tick().await;
                let health = news_bg.refresh_all().await;
                companion::publish_news(&dash, &news_bg);
                let ok = health.iter().filter(|h| h.healthy).count();
                info!(ok, total = health.len(), "news providers refreshed");
            }
        });
    }

    let session_token = Uuid::new_v4().to_string();
    let _ = std::fs::write(
        paths.data_dir.join(".session_token"),
        format!("{session_token}\n"),
    );
    // Dynamically allow this server's origin once bound — added after bind below.
    let mut allowed = config.server.allowed_origins();
    let forward_log_state = forward_log.clone();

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
        companion,
        data_dir: paths.data_dir.clone(),
        session_token: Arc::new(session_token.clone()),
        allowed_origins: Arc::new(allowed.clone()),
        require_session_token: config.server.require_session_token,
        forward_log: forward_log_state,
    };

    let api = Router::new()
        .route("/api/health", get(routes::health))
        .route("/api/session/bootstrap", get(routes::session_bootstrap))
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
        .route("/api/ai/provider", post(routes::ai_provider_switch))
        .route(
            "/api/ai/secrets/gemini",
            get(routes::ai_gemini_secret_status)
                .put(routes::ai_gemini_secret_put)
                .delete(routes::ai_gemini_secret_delete),
        )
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
        .route(
            "/api/workspace",
            get(routes::workspace_get).put(routes::workspace_put),
        )
        .route("/api/forward-test/status", get(routes::forward_test_status))
        .route("/api/diagnostics", get(routes::diagnostics))
        .route("/api/storage/clear-cache", post(routes::storage_clear_cache))
        .route("/api/companion/status", get(routes::companion_status))
        .route("/api/companion/alerts", get(routes::companion_alerts))
        .route(
            "/api/companion/settings",
            get(routes::companion_settings_get).put(routes::companion_settings_put),
        )
        .route("/api/companion/chat", post(routes::companion_chat))
        .route("/api/companion/analyze", post(routes::companion_analyze))
        .route(
            "/api/companion/alerts/acknowledge",
            post(routes::companion_alert_ack),
        )
        .route(
            "/api/companion/history/clear",
            post(routes::companion_history_clear),
        )
        .route(
            "/api/companion/position/reset",
            post(routes::companion_position_reset),
        )
        .route("/ws/market", get(routes::ws_market));

    let bind = config.server.bind.clone();
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("local_addr: {e}"))?;

    // Same-origin for the bound port + ephemeral desktop origin
    let bound_origin = format!("http://{}:{}", addr.ip(), addr.port());
    if !allowed.iter().any(|o| o == &bound_origin) {
        allowed.push(bound_origin.clone());
    }
    // Rebuild state with final origins
    let mut state = state;
    state.allowed_origins = Arc::new(allowed.clone());
    let cors = security::cors_layer(&allowed);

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
            .layer(middleware::from_fn_with_state(
                state.clone(),
                security::session_guard,
            ))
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
            .layer(middleware::from_fn_with_state(
                state.clone(),
                security::session_guard,
            ))
            .layer(cors)
            .with_state(state)
    };

    info!(%addr, %bound_origin, "OptionDesk AI listening (loopback CORS + session token)");
    forward_log.append(
        "server.started",
        serde_json::json!({ "addr": addr.to_string(), "bound_origin": bound_origin }),
    );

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
        session_token,
        shutdown_tx,
        join,
    })
}

/// Blocking convenience for the CLI binary: serve until Ctrl-C / process exit.
pub async fn run_until_ctrl_c(paths: ServerPaths) -> Result<(), String> {
    let _lock = InstanceLock::acquire(&paths.data_dir)?;
    let running = serve(paths).await?;
    info!(
        "OptionDesk AI ready at http://{} (session token written to data/.session_token)",
        running.addr
    );
    tokio::signal::ctrl_c()
        .await
        .map_err(|e| format!("ctrl_c: {e}"))?;
    let _ = running.shutdown_tx.send(());
    let _ = running.join.await;
    Ok(())
}
