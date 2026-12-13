use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use optiondesk_server::{serve, InstanceLock, ServerPaths};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize)]
pub struct StartupStatus {
    pub phase: String,
    pub detail: String,
    pub ok: bool,
    pub error: Option<String>,
    pub steps: Vec<StartupStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StartupStep {
    pub id: String,
    pub label: String,
    pub state: String,
    pub detail: String,
}

impl StartupStatus {
    pub fn booting() -> Self {
        Self {
            phase: "booting".into(),
            detail: "Starting OptionDesk AI…".into(),
            ok: true,
            error: None,
            steps: default_steps(),
        }
    }
}

fn default_steps() -> Vec<StartupStep> {
    [
        ("data_dir", "Application data directory"),
        ("config", "Load configuration"),
        ("lock", "Single-instance lock"),
        ("resources", "Bundle skills and configs"),
        ("sqlite", "SQLite databases"),
        ("backend", "Start Rust research backend"),
        ("health", "Backend health check"),
        ("ollama", "Detect Ollama (optional)"),
        ("ui", "Load trading terminal"),
    ]
    .into_iter()
    .map(|(id, label)| StartupStep {
        id: id.into(),
        label: label.into(),
        state: "pending".into(),
        detail: String::new(),
    })
    .collect()
}

pub struct BackendState {
    pub addr: std::net::SocketAddr,
    pub shutdown_tx: oneshot::Sender<()>,
    #[allow(dead_code)]
    pub _lock: InstanceLock,
}

fn set_step(status: &Arc<Mutex<StartupStatus>>, id: &str, state: &str, detail: &str) {
    let mut s = status.lock();
    if let Some(step) = s.steps.iter_mut().find(|x| x.id == id) {
        step.state = state.into();
        step.detail = detail.into();
    }
    s.phase = id.into();
    s.detail = detail.into();
}

fn fail(status: &Arc<Mutex<StartupStatus>>, msg: impl Into<String>) {
    let msg = msg.into();
    let mut s = status.lock();
    s.ok = false;
    s.error = Some(msg.clone());
    s.phase = "failed".into();
    s.detail = msg;
}

pub async fn boot_backend(
    app: AppHandle,
    resource_dir: PathBuf,
    data_dir: PathBuf,
    status: Arc<Mutex<StartupStatus>>,
    backend_slot: Arc<Mutex<Option<BackendState>>>,
) -> Result<String, String> {
    set_step(
        &status,
        "data_dir",
        "ok",
        &format!("{}", data_dir.display()),
    );
    let _ = app.emit("startup", status.lock().clone());

    // Prefer bundled resources; fall back to repo-relative paths for `tauri dev`.
    let skills_dir = first_existing(&[
        resource_dir.join("resources").join("skills"),
        resource_dir.join("skills"),
        PathBuf::from("skills"),
        PathBuf::from("../../../skills"),
    ])
    .ok_or_else(|| {
        "Bundled SKILL.md resources not found. Reinstall or run from a complete build.".to_string()
    })?;

    let config_path = first_existing(&[
        resource_dir
            .join("resources")
            .join("configs")
            .join("default.toml"),
        resource_dir.join("configs").join("default.toml"),
        PathBuf::from("configs/default.toml"),
        PathBuf::from("../../../configs/default.toml"),
    ])
    .unwrap_or_else(|| data_dir.join("default.toml"));

    if !config_path.exists() {
        // Write a minimal default if missing
        let _ = std::fs::write(
            data_dir.join("default.toml"),
            include_str!("../../../../configs/default.toml"),
        );
    }
    let config_path = if config_path.exists() {
        config_path
    } else {
        data_dir.join("default.toml")
    };

    set_step(
        &status,
        "config",
        "ok",
        &format!("{}", config_path.display()),
    );
    set_step(
        &status,
        "resources",
        "ok",
        &format!("skills={}", skills_dir.display()),
    );
    let _ = app.emit("startup", status.lock().clone());

    let lock = match InstanceLock::acquire(&data_dir) {
        Ok(f) => {
            set_step(
                &status,
                "lock",
                "ok",
                "process-owned exclusive lock acquired (auto-released on crash)",
            );
            f
        }
        Err(e) => {
            fail(&status, e.clone());
            return Err(e);
        }
    };

    set_step(
        &status,
        "sqlite",
        "running",
        "Opening research/news databases under app data",
    );
    let _ = app.emit("startup", status.lock().clone());

    let static_dir = first_existing(&[
        resource_dir.join("resources").join("web"),
        resource_dir.join("web"),
        PathBuf::from("apps/desktop/src-tauri/resources/web"),
        PathBuf::from("apps/web/dist"),
        PathBuf::from("../../web/dist"),
    ]);

    // Dev mode: frontendDist / Vite may host UI; still start API-only if dist missing.
    let paths = ServerPaths {
        config_path,
        data_dir: data_dir.clone(),
        skills_dir,
        static_dir,
        bind: "127.0.0.1:0".into(),
    };

    set_step(
        &status,
        "backend",
        "running",
        "Binding loopback research server",
    );
    let _ = app.emit("startup", status.lock().clone());

    let running = match serve(paths).await {
        Ok(r) => r,
        Err(e) => {
            fail(&status, e.clone());
            return Err(e);
        }
    };

    set_step(
        &status,
        "backend",
        "ok",
        &format!("listening on {}", running.addr),
    );
    set_step(&status, "sqlite", "ok", "migrations applied via stores");
    let _ = app.emit("startup", status.lock().clone());

    let health_url = format!("http://{}/api/health", running.addr);
    wait_for_health(&health_url, &status, &app).await?;

    // Ollama is optional
    let ollama_ok = detect_ollama().await;
    set_step(
        &status,
        "ollama",
        if ollama_ok { "ok" } else { "warn" },
        if ollama_ok {
            "Ollama reachable at http://127.0.0.1:11434 — model qwen3:4b-instruct expected"
        } else {
            "Ollama unavailable — charts, strategies and risk continue; AI explanations disabled until Ollama starts"
        },
    );
    let _ = app.emit("startup", status.lock().clone());

    set_step(&status, "health", "ok", "backend healthy");
    set_step(&status, "ui", "ok", "loading terminal");
    {
        let mut s = status.lock();
        s.phase = "ready".into();
        s.detail = format!("Ready at {}", health_url);
        s.ok = true;
    }
    let _ = app.emit("startup", status.lock().clone());

    let url = format!(
        "http://{}/?desk_token={}",
        running.addr,
        urlencoding_token(&running.session_token)
    );
    *backend_slot.lock() = Some(BackendState {
        addr: running.addr,
        shutdown_tx: running.shutdown_tx,
        _lock: lock,
    });

    // Detach join handle — shutdown is via oneshot
    tokio::spawn(async move {
        let _ = running.join.await;
        info!("backend task ended");
    });

    Ok(url)
}

async fn wait_for_health(
    url: &str,
    status: &Arc<Mutex<StartupStatus>>,
    app: &AppHandle,
) -> Result<(), String> {
    set_step(status, "health", "running", url);
    let _ = app.emit("startup", status.lock().clone());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    for attempt in 1..=40 {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => return Ok(()),
            Ok(resp) => warn!(attempt, status = %resp.status(), "health not ready"),
            Err(e) => warn!(attempt, error = %e, "health poll failed"),
        }
        set_step(
            status,
            "health",
            "running",
            &format!("waiting for backend ({attempt}/40)"),
        );
        let _ = app.emit("startup", status.lock().clone());
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let msg = format!("Backend health check failed for {url}");
    fail(status, msg.clone());
    Err(msg)
}

async fn detect_ollama() -> bool {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    client
        .get("http://127.0.0.1:11434/api/tags")
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.exists()).cloned()
}

fn urlencoding_token(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            c => format!("%{:02X}", c as u32),
        })
        .collect()
}

pub fn splash_html() -> String {
    r#"<!doctype html>
<html><head><meta charset="utf-8"/><title>OptionDesk AI</title>
<style>
  html,body{margin:0;height:100%;background:#0b1018;color:#e6edf6;font-family:Segoe UI,system-ui,sans-serif}
  .wrap{display:flex;flex-direction:column;align-items:center;justify-content:center;height:100%;gap:12px}
  h1{font-size:28px;letter-spacing:.04em;margin:0;font-weight:650}
  p{opacity:.75;margin:0;max-width:36rem;text-align:center;line-height:1.45}
  .bar{width:220px;height:3px;background:#1c2636;border-radius:2px;overflow:hidden;margin-top:8px}
  .bar>i{display:block;height:100%;width:40%;background:#8abaff;animation:slide 1.2s ease-in-out infinite}
  @keyframes slide{0%{transform:translateX(-100%)}100%{transform:translateX(280%)}}
</style></head>
<body><div class="wrap">
  <h1>OptionDesk AI</h1>
  <p>Initializing local research backend, SQLite stores, and market data connections…</p>
  <div class="bar"><i></i></div>
  <p style="font-size:12px;opacity:.55">Ollama is optional. Charts and deterministic strategies start without it.</p>
</div></body></html>"#
        .into()
}

pub fn failure_html(error: &str) -> String {
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"/><title>OptionDesk AI — Startup Failed</title>
<style>
  html,body{{margin:0;height:100%;background:#140c0c;color:#f3d9d9;font-family:Segoe UI,system-ui,sans-serif}}
  .wrap{{max-width:44rem;margin:10vh auto;padding:2rem}}
  h1{{margin:0 0 1rem}}
  pre{{white-space:pre-wrap;background:#1c1010;padding:1rem;border:1px solid #5a2a2a;border-radius:6px}}
  li{{margin:.35rem 0}}
</style></head>
<body><div class="wrap">
  <h1>OptionDesk AI failed to start</h1>
  <p>The managed Rust backend did not become healthy. No blank window — here is the diagnostic:</p>
  <pre>{}</pre>
  <ul>
    <li>Ensure no other OptionDesk AI instance is already running.</li>
    <li>WebView2 runtime is required on Windows 11 (usually preinstalled).</li>
    <li>Ollama is optional and is not required for this error.</li>
    <li>Check the application data directory logs after restart.</li>
  </ul>
</div></body></html>"#,
        html_escape(error)
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
