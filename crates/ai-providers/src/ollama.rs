use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};
use tracing::warn;

use crate::error::{AiError, Result};
use crate::provider::AiProvider;
use crate::types::{AgentAnalysis, AiConnectionStatus, MarketContextPayload, ModelInfo};

pub struct OllamaProvider {
    client: reqwest::Client,
    base_url: String,
    num_ctx: u32,
    num_predict: u32,
    keep_alive: String,
}

impl OllamaProvider {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(90))
                .build()
                .expect("reqwest client"),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            num_ctx: 4096,
            num_predict: 512,
            keep_alive: "5m".into(),
        }
    }

    pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_inference_defaults(mut self, num_ctx: u32, num_predict: u32) -> Self {
        self.num_ctx = num_ctx.max(512);
        self.num_predict = num_predict.max(64);
        self
    }

    pub fn with_keep_alive(mut self, keep_alive: impl Into<String>) -> Self {
        self.keep_alive = keep_alive.into();
        self
    }

    fn extract_json(content: &str) -> Result<Value> {
        let trimmed = content.trim();
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return Ok(v);
        }
        // Models sometimes wrap JSON in markdown fences.
        if let Some(start) = trimmed.find('{') {
            if let Some(end) = trimmed.rfind('}') {
                if end > start {
                    if let Ok(v) = serde_json::from_str::<Value>(&trimmed[start..=end]) {
                        return Ok(v);
                    }
                }
            }
        }
        Err(AiError::InvalidResponse(
            "model did not return parseable JSON".into(),
        ))
    }
}

#[async_trait]
impl AiProvider for OllamaProvider {
    fn name(&self) -> &str {
        "ollama"
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let url = format!("{}/api/tags", self.base_url);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AiError::Http(format!("tags status {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        let models = body
            .get("models")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(models
            .into_iter()
            .filter_map(|m| {
                let name = m.get("name")?.as_str()?.to_string();
                let details = m.get("details").cloned().unwrap_or(Value::Null);
                let caps = m
                    .get("capabilities")
                    .and_then(|c| c.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let is_embedding = name.contains("embed")
                    || caps.iter().any(|c| c.eq_ignore_ascii_case("embedding"));
                Some(ModelInfo {
                    name,
                    size: m.get("size").and_then(|s| s.as_u64()),
                    family: details
                        .get("family")
                        .and_then(|f| f.as_str())
                        .map(|s| s.to_string()),
                    parameter_size: details
                        .get("parameter_size")
                        .and_then(|f| f.as_str())
                        .map(|s| s.to_string()),
                    quantization: details
                        .get("quantization_level")
                        .and_then(|f| f.as_str())
                        .map(|s| s.to_string()),
                    capabilities: caps,
                    is_embedding,
                })
            })
            .collect())
    }

    async fn connection_status(&self) -> Result<AiConnectionStatus> {
        match self.list_models().await {
            Ok(models) => Ok(AiConnectionStatus {
                provider: "ollama".into(),
                connected: true,
                base_url: self.base_url.clone(),
                active_model: "qwen3:4b-instruct".into(),
                embedding_model: "embeddinggemma:latest".into(),
                models,
                last_checked: Utc::now(),
                message: "Ollama reachable".into(),
            }),
            Err(e) => Ok(AiConnectionStatus {
                provider: "ollama".into(),
                connected: false,
                base_url: self.base_url.clone(),
                active_model: "qwen3:4b-instruct".into(),
                embedding_model: "embeddinggemma:latest".into(),
                models: vec![],
                last_checked: Utc::now(),
                message: e.to_string(),
            }),
        }
    }

    async fn generate_json(
        &self,
        model: &str,
        system: &str,
        user: &str,
        temperature: f32,
        timeout_secs: u64,
    ) -> Result<(Value, u64)> {
        if model.contains("embed") {
            return Err(AiError::InvalidResponse(
                "embedding models cannot be used for text generation".into(),
            ));
        }
        // Prefer /api/generate (verified locally) over /api/chat for structured JSON.
        let url = format!("{}/api/generate", self.base_url);
        let prompt =
            format!("{system}\n\nUSER CONTEXT:\n{user}\n\nRespond with a single JSON object only.");
        let payload = json!({
            "model": model,
            "prompt": prompt,
            "stream": false,
            "format": "json",
            "keep_alive": self.keep_alive,
            "options": {
                "temperature": temperature,
                "num_predict": self.num_predict,
                "num_ctx": self.num_ctx
            }
        });
        let started = Instant::now();
        let client = self
            .client
            .post(&url)
            .timeout(Duration::from_secs(timeout_secs))
            .json(&payload);
        let fut = client.send();
        let resp = tokio::time::timeout(Duration::from_secs(timeout_secs + 5), fut)
            .await
            .map_err(|_| AiError::Timeout(timeout_secs))?
            .map_err(|e| {
                if e.is_timeout() {
                    AiError::Timeout(timeout_secs)
                } else {
                    AiError::Http(e.to_string())
                }
            })?;
        if !resp.status().is_success() {
            return Err(AiError::Http(format!("generate status {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        let content = body
            .get("response")
            .and_then(|c| c.as_str())
            .or_else(|| body.pointer("/message/content").and_then(|c| c.as_str()))
            .ok_or_else(|| AiError::InvalidResponse("missing generate response".into()))?;
        let parsed = Self::extract_json(content)?;
        Ok((parsed, started.elapsed().as_millis() as u64))
    }

    async fn analyze_agent(
        &self,
        agent: &str,
        model: &str,
        context: &MarketContextPayload,
        temperature: f32,
        timeout_secs: u64,
    ) -> Result<(AgentAnalysis, u64)> {
        let system = format!(
            "You are the OptionDesk AI {agent} agent. Analyze ONLY the supplied validated market context. \
             Never invent prices, timestamps, news, or probabilities. Never recommend live brokerage orders. \
             If data_state is STALE, UNAVAILABLE, or SIMULATED, state that clearly. \
             CRITICAL: numerical_evidence contains Rust-computed comparisons. Quote those statements exactly. \
             Do NOT recompute indicator comparisons (e.g. never claim RSI is above 50 if numerical_evidence says below). \
             Put risk disclaimers in uncertainties, not contradictions. \
             Return JSON with keys: agent, market_bias (bullish|bearish|neutral|uncertain|mixed), evidence (string[]), \
             contradictions (string[]), uncertainties (string[]), data_timestamp (string|null), summary (string), \
             supporting_evidence_ids (string[]), status (string)."
        );
        let user =
            serde_json::to_string(context).map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        let (value, latency) = self
            .generate_json(model, &system, &user, temperature, timeout_secs)
            .await?;
        let mut analysis = AgentAnalysis::validate_schema(&value).map_err(AiError::Schema)?;
        if analysis.agent.is_empty() {
            analysis.agent = agent.to_string();
        }
        if analysis.data_timestamp.is_none() {
            analysis.data_timestamp = context.data_timestamp;
        }
        let (ev, contra, rejected) = crate::grounding::sanitize_agent_evidence(
            analysis.evidence,
            analysis.contradictions,
            &context.numerical_evidence,
        );
        analysis.evidence = ev;
        analysis.contradictions = contra;
        analysis.rejected_claims = rejected;
        if analysis.status.is_empty() {
            analysis.status = "completed".into();
        }
        if !analysis.rejected_claims.is_empty() {
            // Prefer deterministic summary when numerical grounding fails
            let det: String = context
                .numerical_evidence
                .iter()
                .map(|e| e.statement.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            if !det.is_empty() {
                analysis.summary = format!(
                    "Deterministic summary (AI numerical claims rejected): {det}. Original AI summary retained as uncertain."
                );
                analysis
                    .uncertainties
                    .push("One or more AI numerical claims failed grounding validation".into());
            }
        }
        analysis.supporting_evidence_ids.extend(
            context
                .numerical_evidence
                .iter()
                .map(|e| e.evidence_id.clone()),
        );
        Ok((analysis, latency))
    }

    async fn embed(&self, model: &str, text: &str) -> Result<Vec<f32>> {
        if !model.contains("embed") {
            warn!(%model, "embed called with non-embedding model");
        }
        let url = format!("{}/api/embeddings", self.base_url);
        let payload = json!({"model": model, "prompt": text});
        let resp = self
            .client
            .post(&url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(AiError::Http(format!("embed status {}", resp.status())));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        let emb = body
            .get("embedding")
            .and_then(|e| e.as_array())
            .ok_or_else(|| AiError::InvalidResponse("missing embedding".into()))?;
        Ok(emb
            .iter()
            .filter_map(|v| v.as_f64().map(|f| f as f32))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_raw() {
        let v = OllamaProvider::extract_json(r#"{"agent":"technical","summary":"ok","market_bias":"neutral","evidence":[],"contradictions":[],"uncertainties":[],"data_timestamp":null}"#).unwrap();
        assert_eq!(v["agent"], "technical");
    }

    #[test]
    fn extract_json_fenced() {
        let raw = "```json\n{\"agent\":\"technical\",\"summary\":\"ok\",\"market_bias\":\"neutral\",\"evidence\":[],\"contradictions\":[],\"uncertainties\":[],\"data_timestamp\":null}\n```";
        let v = OllamaProvider::extract_json(raw).unwrap();
        assert!(AgentAnalysis::validate_schema(&v).is_ok());
    }

    #[test]
    fn schema_requires_summary() {
        let v = json!({"agent":"x","market_bias":"neutral","evidence":[],"contradictions":[],"uncertainties":[],"data_timestamp":null,"summary":""});
        assert!(AgentAnalysis::validate_schema(&v).is_err());
    }
}
