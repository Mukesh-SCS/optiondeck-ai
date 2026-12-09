use async_trait::async_trait;

use crate::types::{AiConnectionStatus, AgentAnalysis, MarketContextPayload, ModelInfo};
use crate::Result;

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn name(&self) -> &str;

    async fn list_models(&self) -> Result<Vec<ModelInfo>>;

    async fn connection_status(&self) -> Result<AiConnectionStatus>;

    async fn generate_json(
        &self,
        model: &str,
        system: &str,
        user: &str,
        temperature: f32,
        timeout_secs: u64,
    ) -> Result<(serde_json::Value, u64)>;

    async fn analyze_agent(
        &self,
        agent: &str,
        model: &str,
        context: &MarketContextPayload,
        temperature: f32,
        timeout_secs: u64,
    ) -> Result<(AgentAnalysis, u64)>;

    async fn embed(&self, model: &str, text: &str) -> Result<Vec<f32>>;
}
