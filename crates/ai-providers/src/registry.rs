//! Runtime AI provider registry with secure switching.

use std::sync::Arc;

use parking_lot::RwLock;
use tracing::{info, warn};

use crate::error::{AiError, Result};
use crate::gemini::GeminiProvider;
use crate::ollama::OllamaProvider;
use crate::provider::AiProvider;
use crate::secrets::{GeminiKeyStatus, SecretStore};
use crate::settings::SharedAiSettings;
use crate::stubs::OpenAiProvider;
use crate::types::AiConnectionStatus;

pub struct ProviderRegistry {
    settings: SharedAiSettings,
    secrets: SecretStore,
    ollama: RwLock<Arc<OllamaProvider>>,
    gemini: RwLock<Option<Arc<GeminiProvider>>>,
    openai: Arc<OpenAiProvider>,
    offline: Arc<OfflineProvider>,
}

impl ProviderRegistry {
    pub fn new(settings: SharedAiSettings, secrets: SecretStore) -> Self {
        let cfg = settings.get();
        let ollama = Arc::new(
            OllamaProvider::new(cfg.base_url.clone())
                .with_inference_defaults(cfg.context_window, cfg.max_output_tokens),
        );
        let gemini = secrets.load_gemini_api_key().map(|key| {
            Arc::new(
                GeminiProvider::new(key)
                    .with_preferred_model(cfg.gemini_model.clone())
                    .with_max_output_tokens(cfg.max_output_tokens.max(2048)),
            )
        });
        Self {
            settings,
            secrets,
            ollama: RwLock::new(ollama),
            gemini: RwLock::new(gemini),
            openai: Arc::new(OpenAiProvider),
            offline: Arc::new(OfflineProvider),
        }
    }

    pub fn secrets(&self) -> &SecretStore {
        &self.secrets
    }

    pub fn gemini_key_status(&self) -> GeminiKeyStatus {
        self.secrets.gemini_status()
    }

    pub fn refresh_ollama(&self) {
        let cfg = self.settings.get();
        *self.ollama.write() = Arc::new(
            OllamaProvider::new(cfg.base_url.clone())
                .with_inference_defaults(cfg.context_window, cfg.max_output_tokens),
        );
    }

    pub fn refresh_gemini(&self) -> Result<()> {
        let cfg = self.settings.get();
        match self.secrets.load_gemini_api_key() {
            Some(key) => {
                *self.gemini.write() = Some(Arc::new(
                    GeminiProvider::new(key)
                        .with_preferred_model(cfg.gemini_model.clone())
                        .with_max_output_tokens(cfg.max_output_tokens.max(2048)),
                ));
                Ok(())
            }
            None => {
                *self.gemini.write() = None;
                Err(AiError::NotConfigured(
                    "GEMINI_API_KEY not configured".into(),
                ))
            }
        }
    }

    pub fn store_gemini_key(&self, key: &str) -> Result<()> {
        self.secrets
            .store_gemini_api_key(key)
            .map_err(AiError::NotConfigured)?;
        self.refresh_gemini()?;
        Ok(())
    }

    pub fn clear_gemini_key(&self) -> Result<()> {
        self.secrets
            .clear_gemini_api_key()
            .map_err(AiError::NotConfigured)?;
        *self.gemini.write() = None;
        Ok(())
    }

    /// Active provider based on runtime settings.provider.
    pub fn active(&self) -> Arc<dyn AiProvider> {
        let provider = self.settings.get().provider.to_ascii_lowercase();
        match provider.as_str() {
            "gemini" => {
                if let Some(g) = self.gemini.read().clone() {
                    g as Arc<dyn AiProvider>
                } else if self.refresh_gemini().is_ok() {
                    match self.gemini.read().clone() {
                        Some(g) => g as Arc<dyn AiProvider>,
                        None => {
                            warn!("gemini refresh succeeded but client missing — offline");
                            self.offline.clone()
                        }
                    }
                } else {
                    warn!("gemini selected but not configured — using offline provider");
                    self.offline.clone()
                }
            }
            "openai" => self.openai.clone(),
            "offline" | "deterministic" => self.offline.clone(),
            _ => {
                // Default / ollama
                self.ollama.read().clone()
            }
        }
    }

    pub fn switch_provider(&self, name: &str) -> Result<String> {
        let name = name.trim().to_ascii_lowercase();
        match name.as_str() {
            "ollama" => {
                self.refresh_ollama();
                self.settings.update(|s| {
                    s.provider = "ollama".into();
                    if s.model.is_empty() || s.model.starts_with("gemini") {
                        s.model = "qwen3:4b-instruct".into();
                    }
                });
                info!("switched AI provider to ollama");
                Ok("ollama".into())
            }
            "gemini" => {
                self.refresh_gemini()?;
                self.settings.update(|s| {
                    s.provider = "gemini".into();
                    if s.gemini_model.is_empty()
                        || s.gemini_model == "gemini-flash-latest"
                        || s.gemini_model == "gemini-2.5-flash"
                    {
                        s.gemini_model = "gemini-flash-lite-latest".into();
                    }
                    s.model = s.gemini_model.clone();
                });
                info!("switched AI provider to gemini");
                Ok("gemini".into())
            }
            "offline" | "deterministic" => {
                self.settings.update(|s| {
                    s.provider = "offline".into();
                });
                info!("switched AI provider to offline");
                Ok("offline".into())
            }
            "openai" => Err(AiError::Disabled(
                "OpenAI provider is not implemented yet".into(),
            )),
            other => Err(AiError::NotConfigured(format!(
                "unknown provider '{other}'"
            ))),
        }
    }

    pub async fn connection_status_for(&self, provider: &str) -> Result<AiConnectionStatus> {
        let p = provider.trim().to_ascii_lowercase();
        match p.as_str() {
            "gemini" => {
                self.refresh_gemini().ok();
                // Clone under the lock, then drop the guard before awaiting.
                let client = self.gemini.read().clone();
                match client {
                    Some(g) => g.connection_status().await,
                    None => Ok(AiConnectionStatus {
                        provider: "gemini".into(),
                        connected: false,
                        base_url: "https://generativelanguage.googleapis.com/v1beta".into(),
                        active_model: self.settings.get().gemini_model,
                        embedding_model: String::new(),
                        models: vec![],
                        last_checked: chrono::Utc::now(),
                        message: "GEMINI_API_KEY not configured".into(),
                    }),
                }
            }
            "offline" | "deterministic" => self.offline.connection_status().await,
            "openai" => self.openai.connection_status().await,
            _ => {
                self.refresh_ollama();
                let ollama = self.ollama.read().clone();
                ollama.connection_status().await
            }
        }
    }
}

/// Deterministic offline provider — never calls a network LLM.
pub struct OfflineProvider;

#[async_trait::async_trait]
impl AiProvider for OfflineProvider {
    fn name(&self) -> &str {
        "offline"
    }

    async fn list_models(&self) -> Result<Vec<crate::types::ModelInfo>> {
        Ok(vec![crate::types::ModelInfo {
            name: "deterministic".into(),
            size: None,
            family: Some("offline".into()),
            parameter_size: None,
            quantization: None,
            capabilities: vec!["deterministic".into()],
            is_embedding: false,
        }])
    }

    async fn connection_status(&self) -> Result<AiConnectionStatus> {
        Ok(AiConnectionStatus {
            provider: "offline".into(),
            connected: true,
            base_url: "local://deterministic".into(),
            active_model: "deterministic".into(),
            embedding_model: String::new(),
            models: self.list_models().await.unwrap_or_default(),
            last_checked: chrono::Utc::now(),
            message: "Offline deterministic analysis available".into(),
        })
    }

    async fn generate_json(
        &self,
        _model: &str,
        _system: &str,
        _user: &str,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(serde_json::Value, u64)> {
        Err(AiError::Disabled(
            "offline provider does not generate LLM JSON".into(),
        ))
    }

    async fn analyze_agent(
        &self,
        _agent: &str,
        _model: &str,
        _context: &crate::types::MarketContextPayload,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(crate::types::AgentAnalysis, u64)> {
        Err(AiError::Disabled(
            "offline mode uses orchestrator deterministic summaries".into(),
        ))
    }

    async fn embed(&self, _model: &str, _text: &str) -> Result<Vec<f32>> {
        Err(AiError::Disabled(
            "offline provider has no embeddings".into(),
        ))
    }
}
