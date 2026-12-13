#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod startup;

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tracing::{error, info};

use startup::{BackendState, StartupStatus};

#[derive(Clone)]
struct AppCtx {
    status: Arc<Mutex<StartupStatus>>,
    backend: Arc<Mutex<Option<BackendState>>>,
    data_dir: PathBuf,
}

#[derive(Serialize)]
struct Diagnostics {
    version: String,
    git_sha: String,
    backend_url: Option<String>,
    data_dir: String,
    ollama_url: String,
    status: StartupStatus,
}

#[tauri::command]
fn get_startup_status(ctx: State<'_, AppCtx>) -> StartupStatus {
    ctx.status.lock().clone()
}

#[tauri::command]
fn get_backend_url(ctx: State<'_, AppCtx>) -> Option<String> {
    ctx.backend
        .lock()
        .as_ref()
        .map(|b| format!("http://{}", b.addr))
}

#[tauri::command]
fn get_diagnostics(ctx: State<'_, AppCtx>) -> Diagnostics {
    Diagnostics {
        version: env!("CARGO_PKG_VERSION").into(),
        git_sha: option_env!("OPTIONDESK_GIT_SHA")
            .unwrap_or("unknown")
            .into(),
        backend_url: ctx
            .backend
            .lock()
            .as_ref()
            .map(|b| format!("http://{}", b.addr)),
        data_dir: ctx.data_dir.display().to_string(),
        ollama_url: "http://127.0.0.1:11434".into(),
        status: ctx.status.lock().clone(),
    }
}

#[tauri::command]
fn open_data_dir(app: AppHandle, ctx: State<'_, AppCtx>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = ctx.data_dir.clone();
    app.opener()
        .open_path(path.display().to_string(), None::<String>)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn open_logs_dir(app: AppHandle, ctx: State<'_, AppCtx>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let logs = ctx.data_dir.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    app.opener()
        .open_path(logs.display().to_string(), None::<String>)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("app_data_dir: {e}"))?;
            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(data_dir.join("logs"))?;

            // Console + daily rotating file logs under AppData/logs
            if let Ok(guard) = optiondesk_server::init_file_logging(&data_dir) {
                app.manage(guard);
            }

            let status = Arc::new(Mutex::new(StartupStatus::booting()));
            let backend = Arc::new(Mutex::new(None));
            let ctx = AppCtx {
                status: status.clone(),
                backend: backend.clone(),
                data_dir: data_dir.clone(),
            };
            app.manage(ctx);

            let handle = app.handle().clone();
            let resource_dir = app
                .path()
                .resource_dir()
                .unwrap_or_else(|_| PathBuf::from("."));

            tauri::async_runtime::spawn(async move {
                match startup::boot_backend(handle.clone(), resource_dir, data_dir, status, backend)
                    .await
                {
                    Ok(url) => {
                        info!(%url, "backend ready — navigating main window");
                        if let Some(win) = handle.get_webview_window("main") {
                            let _ = win.eval(format!(
                                "window.location.replace({})",
                                serde_json::to_string(&url).unwrap_or_else(|_| "\"/\"".into())
                            ));
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    Err(e) => {
                        error!(error = %e, "desktop startup failed");
                        if let Some(win) = handle.get_webview_window("main") {
                            let html = startup::failure_html(&e);
                            let data_url = format!(
                                "data:text/html;charset=utf-8,{}",
                                urlencoding_minimal(&html)
                            );
                            let _ = win.eval(format!(
                                "window.location.replace({})",
                                serde_json::to_string(&data_url).unwrap_or_default()
                            ));
                            let _ = win.show();
                        }
                    }
                }
            });

            // Show splash immediately while backend boots
            if let Some(win) = app.get_webview_window("main") {
                let splash = startup::splash_html();
                let data_url = format!(
                    "data:text/html;charset=utf-8,{}",
                    urlencoding_minimal(&splash)
                );
                let _ = win.eval(format!(
                    "window.location.replace({})",
                    serde_json::to_string(&data_url).unwrap_or_default()
                ));
                let _ = win.show();
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if let Some(ctx) = window.try_state::<AppCtx>() {
                    if let Some(backend) = ctx.backend.lock().take() {
                        info!("shutting down managed backend");
                        let startup::BackendState {
                            shutdown_tx, _lock, ..
                        } = backend;
                        let _ = shutdown_tx.send(());
                        // InstanceLock drops here — OS releases exclusive lock
                        drop(_lock);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_startup_status,
            get_backend_url,
            get_diagnostics,
            open_data_dir,
            open_logs_dir
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("OptionDesk AI failed to start: {e}");
            std::process::exit(1);
        });
}

fn urlencoding_minimal(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            ' ' => "%20".into(),
            '"' => "%22".into(),
            '#' => "%23".into(),
            '%' => "%25".into(),
            '&' => "%26".into(),
            '\'' => "%27".into(),
            '+' => "%2B".into(),
            '<' => "%3C".into(),
            '>' => "%3E".into(),
            '\n' => "%0A".into(),
            '\r' => "%0D".into(),
            c if c.is_ascii_alphanumeric() || "-_.~".contains(c) => c.to_string(),
            c => format!("%{:02X}", c as u8),
        })
        .collect()
}
