use std::path::PathBuf;

use optiondesk_server::{run_until_ctrl_c, ServerPaths};
use tracing::info;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "info,optiondesk_server=debug,optiondesk_market_data=info".into()
            }),
        )
        .init();

    let paths = ServerPaths {
        config_path: PathBuf::from(
            std::env::var("OPTIONDESK_CONFIG").unwrap_or_else(|_| "configs/default.toml".into()),
        ),
        data_dir: PathBuf::from(
            std::env::var("OPTIONDESK_DATA_DIR").unwrap_or_else(|_| "data".into()),
        ),
        skills_dir: PathBuf::from(
            std::env::var("OPTIONDESK_SKILLS_DIR").unwrap_or_else(|_| "skills".into()),
        ),
        static_dir: Some(PathBuf::from(
            std::env::var("OPTIONDESK_STATIC_DIR").unwrap_or_else(|_| "apps/web/dist".into()),
        )),
        bind: std::env::var("OPTIONDESK_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into()),
    };

    info!(?paths, "starting OptionDesk AI server");
    if let Err(e) = run_until_ctrl_c(paths).await {
        eprintln!("fatal: {e}");
        std::process::exit(1);
    }
}
