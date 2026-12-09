use async_trait::async_trait;

use crate::error::{AiError, Result};
use crate::provider::AiProvider;
use crate::types::{AgentAnalysis, AiConnectionStatus, MarketContextPayload, ModelInfo};

/// Disabled until OPENAI_API_KEY is configured.
pub struct OpenAiProvider;

#[async_trait]
impl AiProvider for OpenAiProvider {
    fn name(&self) -> &str {
        "openai"
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        Err(AiError::NotConfigured(
            "OPENAI_API_KEY not set; OpenAI provider disabled".into(),
        ))
    }

    async fn connection_status(&self) -> Result<AiConnectionStatus> {
        Err(AiError::Disabled("openai".into()))
    }

    async fn generate_json(
        &self,
        _model: &str,
        _system: &str,
        _user: &str,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(serde_json::Value, u64)> {
        Err(AiError::Disabled("openai".into()))
    }

    async fn analyze_agent(
        &self,
        _agent: &str,
        _model: &str,
        _context: &MarketContextPayload,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(AgentAnalysis, u64)> {
        Err(AiError::Disabled("openai".into()))
    }

    async fn embed(&self, _model: &str, _text: &str) -> Result<Vec<f32>> {
        Err(AiError::Disabled("openai".into()))
    }
}

/// Disabled until GEMINI_API_KEY is configured.
pub struct GeminiProvider;

#[async_trait]
impl AiProvider for GeminiProvider {
    fn name(&self) -> &str {
        "gemini"
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        Err(AiError::NotConfigured(
            "GEMINI_API_KEY not set; Gemini provider disabled".into(),
        ))
    }

    async fn connection_status(&self) -> Result<AiConnectionStatus> {
        Err(AiError::Disabled("gemini".into()))
    }

    async fn generate_json(
        &self,
        _model: &str,
        _system: &str,
        _user: &str,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(serde_json::Value, u64)> {
        Err(AiError::Disabled("gemini".into()))
    }

    async fn analyze_agent(
        &self,
        _agent: &str,
        _model: &str,
        _context: &MarketContextPayload,
        _temperature: f32,
        _timeout_secs: u64,
    ) -> Result<(AgentAnalysis, u64)> {
        Err(AiError::Disabled("gemini".into()))
    }

    async fn embed(&self, _model: &str, _text: &str) -> Result<Vec<f32>> {
        Err(AiError::Disabled("gemini".into()))
    }
}
