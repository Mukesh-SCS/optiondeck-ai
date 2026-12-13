use optiondesk_ai_providers::*;
use serde_json::json;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{timeout, Duration};

async fn respond(mut socket: TcpStream, status: &str) {
    let mut buf = [0; 16384];
    let n = socket.read(&mut buf).await.unwrap();
    assert!(n > 0);
    let body = json!({"response":r#"{"agent":"mock","market_bias":"neutral","summary":"test"}"#});
    socket
        .write_all(
            format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.to_string().len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn specialists_overlap_then_supervisor_failure_returns() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let file = std::env::temp_dir().join(format!("optiondesk-test-{}.json", std::process::id()));
    let settings = SharedAiSettings::load(&file);
    settings.update(|cfg| {
        cfg.enabled = true;
        cfg.provider = "ollama".into();
        cfg.max_concurrent_requests = 2;
        cfg.base_url = format!("http://{}", listener.local_addr().unwrap());
    });
    let _ = std::fs::remove_file(file);
    let registry = Arc::new(ProviderRegistry::new(settings.clone(), SecretStore::new()));
    let ai = AgentOrchestrator::new(registry, settings);
    let ctx = serde_json::from_value(json!({
        "symbol":"SPY","timeframe":"5m","data_state":"DELAYED","market_session":"regular",
        "signals":["test"],"news_headlines":["fixture"],"provenance_warnings":[]
    }))
    .unwrap();
    let server = async {
        // Neither request receives a response until both connections are open.
        let (a, _) = listener.accept().await.unwrap();
        let (b, _) = listener.accept().await.unwrap();
        respond(a, "200 OK").await;
        respond(b, "200 OK").await;
        let (c, _) = listener.accept().await.unwrap();
        respond(c, "500 Internal Server Error").await;
    };
    let (bundle, _) = timeout(Duration::from_secs(5), async {
        tokio::join!(ai.analyze_with_mode(ctx, Some(AnalysisMode::Deep)), server)
    })
    .await
    .unwrap();
    assert!(bundle.ok);
    assert_eq!(bundle.agents.len(), 3);
    assert_eq!(bundle.agents[2].agent, "supervisor");
    assert_eq!(bundle.agents[2].status, "deterministic_fallback");
}
