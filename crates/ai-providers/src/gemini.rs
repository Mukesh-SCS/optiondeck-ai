//! Google Gemini Developer API provider (generativelanguage.googleapis.com).

use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};
use tracing::warn;

use crate::error::{AiError, Result};
use crate::provider::AiProvider;
use crate::types::{AgentAnalysis, AiConnectionStatus, MarketContextPayload, ModelInfo};

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

pub struct GeminiProvider {
    client: reqwest::Client,
    api_key: String,
    preferred_model: String,
    max_output_tokens: u32,
}

impl GeminiProvider {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(90))
                .build()
                .expect("reqwest client"),
            api_key: api_key.into(),
            // flash-lite avoids burning the output budget on hidden "thinking" tokens.
            preferred_model: "gemini-flash-lite-latest".into(),
            max_output_tokens: 2048,
        }
    }

    pub fn with_preferred_model(mut self, model: impl Into<String>) -> Self {
        self.preferred_model = model.into();
        self
    }

    pub fn with_max_output_tokens(mut self, tokens: u32) -> Self {
        self.max_output_tokens = tokens.max(256);
        self
    }

    pub fn api_key_configured(&self) -> bool {
        !self.api_key.trim().is_empty()
    }

    /// Flash / Pro thinking models spend output budget on hidden reasoning.
    /// Lite aliases reject `thinkingBudget` entirely (400 INVALID_ARGUMENT).
    fn should_disable_thinking(model: &str) -> bool {
        let m = model.trim().trim_start_matches("models/").to_ascii_lowercase();
        if m.contains("lite") {
            return false;
        }
        m.contains("flash") || m.contains("pro") || m.contains("thinking")
    }

    fn model_path(model: &str) -> String {
        let trimmed = model.trim().trim_start_matches("models/");
        format!("models/{trimmed}")
    }

    fn finish_reason(body: &Value) -> Option<&str> {
        body.pointer("/candidates/0/finishReason")
            .and_then(|v| v.as_str())
    }

    fn extract_text(body: &Value) -> Result<String> {
        if let Some(parts) = body
            .pointer("/candidates/0/content/parts")
            .and_then(|v| v.as_array())
        {
            let mut out = String::new();
            for part in parts {
                // Skip internal thought parts when present.
                if part.get("thought").and_then(|t| t.as_bool()) == Some(true) {
                    continue;
                }
                if let Some(t) = part.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
        if let Some(msg) = body.pointer("/error/message").and_then(|m| m.as_str()) {
            return Err(AiError::Http(msg.to_string()));
        }
        Err(AiError::InvalidResponse(
            "Gemini response missing candidate text".into(),
        ))
    }

    fn extract_json(content: &str) -> Result<Value> {
        let trimmed = content.trim();
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return Ok(v);
        }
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

    fn map_http_status(status: reqwest::StatusCode, body: &str) -> AiError {
        let snippet: String = body.chars().take(280).collect();
        match status.as_u16() {
            401 | 403 => AiError::NotConfigured(format!(
                "Gemini authentication/authorization failed ({status}): {snippet}"
            )),
            404 => AiError::Http(format!(
                "Gemini model or endpoint not found ({status}): {snippet}"
            )),
            429 => AiError::Http(format!("Gemini quota/rate limit ({status}): {snippet}")),
            400 => AiError::InvalidResponse(format!("Gemini bad request: {snippet}")),
            code if (500..600).contains(&code) => {
                AiError::Http(format!("Gemini server error ({status}): {snippet}"))
            }
            _ => AiError::Http(format!("Gemini HTTP {status}: {snippet}")),
        }
    }

    fn is_suitable_text_model(name: &str, methods: &[String]) -> bool {
        if !methods.iter().any(|m| m == "generateContent") {
            return false;
        }
        let lower = name.to_ascii_lowercase();
        // Exclude media/TTS/image/audio/specialized tools from the default selector.
        let blocked = [
            "tts",
            "image",
            "lyria",
            "transcribe",
            "computer-use",
            "robotics",
            "deep-research",
            "nano-banana",
            "embedding",
            "aqa",
        ];
        !blocked.iter().any(|b| lower.contains(b))
    }
}

#[async_trait]
impl AiProvider for GeminiProvider {
    fn name(&self) -> &str {
        "gemini"
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        if self.api_key.trim().is_empty() {
            return Err(AiError::NotConfigured(
                "GEMINI_API_KEY not configured".into(),
            ));
        }
        let url = format!("{GEMINI_API_BASE}/models?pageSize=100");
        let resp = self
            .client
            .get(&url)
            .header("x-goog-api-key", &self.api_key)
            .send()
            .await
            .map_err(|e| AiError::Http(e.to_string()))?;
        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Self::map_http_status(status, &body_text));
        }
        let body: Value = serde_json::from_str(&body_text)
            .map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        let models = body
            .get("models")
            .and_then(|m| m.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(models
            .into_iter()
            .filter_map(|m| {
                let full = m.get("name")?.as_str()?.to_string();
                let name = full.trim_start_matches("models/").to_string();
                let methods = m
                    .get("supportedGenerationMethods")
                    .and_then(|a| a.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if !Self::is_suitable_text_model(&name, &methods) {
                    return None;
                }
                Some(ModelInfo {
                    name,
                    size: None,
                    family: Some("gemini".into()),
                    parameter_size: m
                        .get("version")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    quantization: m
                        .get("displayName")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    capabilities: methods,
                    is_embedding: false,
                })
            })
            .collect())
    }

    async fn connection_status(&self) -> Result<AiConnectionStatus> {
        if self.api_key.trim().is_empty() {
            return Ok(AiConnectionStatus {
                provider: "gemini".into(),
                connected: false,
                base_url: GEMINI_API_BASE.into(),
                active_model: self.preferred_model.clone(),
                embedding_model: String::new(),
                models: vec![],
                last_checked: Utc::now(),
                message: "GEMINI_API_KEY not configured".into(),
            });
        }
        match self.list_models().await {
            Ok(models) => Ok(AiConnectionStatus {
                provider: "gemini".into(),
                connected: true,
                base_url: GEMINI_API_BASE.into(),
                active_model: self.preferred_model.clone(),
                embedding_model: String::new(),
                models,
                last_checked: Utc::now(),
                message: "Gemini reachable".into(),
            }),
            Err(e) => Ok(AiConnectionStatus {
                provider: "gemini".into(),
                connected: false,
                base_url: GEMINI_API_BASE.into(),
                active_model: self.preferred_model.clone(),
                embedding_model: String::new(),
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
        self.generate_json_inner(
            model,
            system,
            user,
            temperature,
            timeout_secs,
            Some(self.max_output_tokens),
            Self::should_disable_thinking(model),
        )
        .await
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
             Do NOT recompute indicator comparisons. Put risk disclaimers in uncertainties, not contradictions. \
             Return JSON with keys: agent, market_bias (bullish|bearish|neutral|uncertain|mixed), evidence (string[]), \
             contradictions (string[]), uncertainties (string[]), data_timestamp (string|null), summary (string), \
             supporting_evidence_ids (string[]), status (string)."
        );
        // Compact evidence — do not dump full candle history.
        let compact = json!({
            "symbol": context.symbol,
            "timeframe": context.timeframe,
            "price": context.price,
            "change_percent": context.change_percent,
            "data_state": context.data_state,
            "market_session": context.market_session,
            "ema9": context.ema9,
            "ema21": context.ema21,
            "rsi14": context.rsi14,
            "vwap": context.vwap,
            "regime": context.regime,
            "signals": context.signals,
            "numerical_evidence": context.numerical_evidence,
            "contradicting_facts": context.contradicting_facts,
            "missing_confirmation": context.missing_confirmation,
            "technical_evidence": context.technical_evidence,
            "news_evidence": context.news_evidence.iter().take(8).collect::<Vec<_>>(),
            "economic_evidence": context.economic_evidence.iter().take(6).collect::<Vec<_>>(),
            "risk_evidence": context.risk_evidence,
            "news_feed_note": context.news_feed_note,
            "data_timestamp": context.data_timestamp,
            "evidence_snapshot_id": context.evidence_snapshot_id,
        });
        let user =
            serde_json::to_string(&compact).map_err(|e| AiError::InvalidResponse(e.to_string()))?;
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

    async fn embed(&self, _model: &str, _text: &str) -> Result<Vec<f32>> {
        Err(AiError::NotConfigured(
            "Gemini embeddings are not used by OptionDesk; use Ollama embedding models".into(),
        ))
    }
}

impl GeminiProvider {
    async fn generate_json_inner(
        &self,
        model: &str,
        system: &str,
        user: &str,
        temperature: f32,
        timeout_secs: u64,
        max_output_tokens: Option<u32>,
        disable_thinking: bool,
    ) -> Result<(Value, u64)> {
        if self.api_key.trim().is_empty() {
            return Err(AiError::NotConfigured(
                "GEMINI_API_KEY not configured".into(),
            ));
        }
        let model_id = model.trim().trim_start_matches("models/");
        let url = format!(
            "{GEMINI_API_BASE}/{}:generateContent",
            Self::model_path(model_id)
        );
        // Thinking models (flash-latest) spend maxOutputTokens on hidden reasoning first.
        // Use a high ceiling and try thinkingBudget=0 so JSON is not truncated mid-object.
        let max_tokens = max_output_tokens
            .unwrap_or(self.max_output_tokens)
            .max(1024);
        let mut generation = json!({
            "temperature": temperature,
            "maxOutputTokens": max_tokens,
            "responseMimeType": "application/json"
        });
        if disable_thinking {
            generation["thinkingConfig"] = json!({ "thinkingBudget": 0 });
        }
        let payload = json!({
            "systemInstruction": {
                "parts": [{ "text": system }]
            },
            "contents": [{
                "role": "user",
                "parts": [{ "text": format!("{user}\n\nRespond with a single JSON object only.") }]
            }],
            "generationConfig": generation
        });
        let started = Instant::now();
        let fut = self
            .client
            .post(&url)
            .header("x-goog-api-key", &self.api_key)
            .timeout(Duration::from_secs(timeout_secs.max(5)))
            .json(&payload)
            .send();
        let resp = tokio::time::timeout(Duration::from_secs(timeout_secs.saturating_add(5)), fut)
            .await
            .map_err(|_| AiError::Timeout(timeout_secs))?
            .map_err(|e| {
                if e.is_timeout() {
                    AiError::Timeout(timeout_secs)
                } else {
                    AiError::Http(e.to_string())
                }
            })?;
        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            // Lite / some aliases reject thinkingConfig with a generic INVALID_ARGUMENT.
            if disable_thinking && status.as_u16() == 400 {
                warn!("Gemini rejected thinkingConfig — retrying without it");
                return Box::pin(self.generate_json_inner(
                    model,
                    system,
                    user,
                    temperature,
                    timeout_secs,
                    Some(max_tokens.saturating_mul(2).max(4096)),
                    false,
                ))
                .await;
            }
            return Err(Self::map_http_status(status, &body_text));
        }
        let body: Value = serde_json::from_str(&body_text)
            .map_err(|e| AiError::InvalidResponse(e.to_string()))?;
        if let Some(block) = body
            .get("promptFeedback")
            .and_then(|f| f.get("blockReason"))
        {
            warn!(?block, "Gemini prompt blocked");
            return Err(AiError::InvalidResponse(format!(
                "Gemini blocked prompt: {block}"
            )));
        }
        let content = Self::extract_text(&body)?;
        match Self::extract_json(&content) {
            Ok(parsed) => Ok((parsed, started.elapsed().as_millis() as u64)),
            Err(e) => {
                let reason = Self::finish_reason(&body).unwrap_or("");
                if reason.eq_ignore_ascii_case("MAX_TOKENS") && disable_thinking {
                    warn!(
                        content_len = content.len(),
                        "Gemini truncated JSON (MAX_TOKENS) — retrying with larger output budget"
                    );
                    return Box::pin(self.generate_json_inner(
                        model,
                        system,
                        user,
                        temperature,
                        timeout_secs,
                        Some(max_tokens.saturating_mul(2).max(4096)),
                        true,
                    ))
                    .await;
                }
                if reason.eq_ignore_ascii_case("MAX_TOKENS") {
                    return Err(AiError::InvalidResponse(
                        "Gemini hit MAX_TOKENS before finishing JSON (thinking used the output budget). Raise max output tokens or use gemini-flash-lite-latest.".into(),
                    ));
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_unsuitable_models() {
        let methods = vec!["generateContent".into()];
        assert!(GeminiProvider::is_suitable_text_model(
            "gemini-2.5-flash",
            &methods
        ));
        assert!(!GeminiProvider::is_suitable_text_model(
            "gemini-2.5-flash-preview-tts",
            &methods
        ));
        assert!(!GeminiProvider::is_suitable_text_model(
            "gemini-2.5-flash-image",
            &methods
        ));
    }

    #[test]
    fn thinking_budget_only_for_non_lite_flash() {
        assert!(!GeminiProvider::should_disable_thinking(
            "gemini-flash-lite-latest"
        ));
        assert!(!GeminiProvider::should_disable_thinking(
            "gemini-2.5-flash-lite"
        ));
        assert!(GeminiProvider::should_disable_thinking(
            "gemini-flash-latest"
        ));
        assert!(GeminiProvider::should_disable_thinking("gemini-2.5-flash"));
    }

    #[test]
    fn extract_json_from_fenced() {
        let raw = "```json\n{\"agent\":\"technical\",\"summary\":\"ok\",\"market_bias\":\"neutral\",\"evidence\":[],\"contradictions\":[],\"uncertainties\":[],\"data_timestamp\":null}\n```";
        let v = GeminiProvider::extract_json(raw).unwrap();
        assert!(AgentAnalysis::validate_schema(&v).is_ok());
    }
}
