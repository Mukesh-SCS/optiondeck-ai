use std::path::{Path, PathBuf};
use std::sync::Arc;

use optiondesk_core::AiConfig;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalysisMode {
    Offline,
    Fast,
    Specialist,
    Deep,
}

impl AnalysisMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "offline" | "deterministic" => Self::Offline,
            "specialist" => Self::Specialist,
            "deep" => Self::Deep,
            _ => Self::Fast,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Fast => "fast",
            Self::Specialist => "specialist",
            Self::Deep => "deep",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRuntimeSettings {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    pub embedding_model: String,
    pub base_url: String,
    pub temperature: f32,
    pub timeout_seconds: u64,
    #[serde(default = "default_budget")]
    pub analysis_budget_seconds: u64,
    pub context_window: u32,
    #[serde(default = "default_max_out")]
    pub max_output_tokens: u32,
    pub max_concurrent_requests: usize,
    pub automatic_analysis: bool,
    pub cache_ttl_seconds: u64,
    #[serde(default = "default_mode")]
    pub analysis_mode: String,
    #[serde(default)]
    pub cloud_opt_in: bool,
    #[serde(default)]
    pub keep_alive: String,
}

fn default_gemini_model() -> String {
    "gemini-flash-lite-latest".into()
}
fn default_budget() -> u64 {
    90
}
fn default_max_out() -> u32 {
    2048
}
fn default_mode() -> String {
    "fast".into()
}

impl From<&AiConfig> for AiRuntimeSettings {
    fn from(c: &AiConfig) -> Self {
        Self {
            enabled: c.enabled,
            provider: c.provider.clone(),
            model: c.model.clone(),
            gemini_model: c.gemini_model.clone(),
            embedding_model: c.embedding_model.clone(),
            base_url: c.base_url.clone(),
            temperature: c.temperature,
            timeout_seconds: c.timeout_seconds,
            analysis_budget_seconds: c.analysis_budget_seconds,
            context_window: c.context_window,
            max_output_tokens: c.max_output_tokens,
            max_concurrent_requests: c.max_concurrent_requests,
            automatic_analysis: c.automatic_analysis,
            cache_ttl_seconds: c.cache_ttl_seconds,
            analysis_mode: c.analysis_mode.clone(),
            cloud_opt_in: c.cloud_opt_in,
            keep_alive: "5m".into(),
        }
    }
}

impl Default for AiRuntimeSettings {
    fn default() -> Self {
        Self::from(&AiConfig::default())
    }
}

#[derive(Clone)]
pub struct SharedAiSettings {
    inner: Arc<RwLock<AiRuntimeSettings>>,
    path: PathBuf,
}

impl SharedAiSettings {
    pub fn load(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let settings = if path.exists() {
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default()
        } else {
            AiRuntimeSettings::default()
        };
        Self {
            inner: Arc::new(RwLock::new(settings)),
            path,
        }
    }

    pub fn get(&self) -> AiRuntimeSettings {
        self.inner.read().clone()
    }

    pub fn mode(&self) -> AnalysisMode {
        AnalysisMode::parse(&self.get().analysis_mode)
    }

    pub fn update<F>(&self, f: F) -> AiRuntimeSettings
    where
        F: FnOnce(&mut AiRuntimeSettings),
    {
        let mut guard = self.inner.write();
        f(&mut guard);
        // Enforce embedding model is never used for generation.
        if guard.model.contains("embed") {
            guard.model = "qwen3:4b-instruct".into();
        }
        if !guard.embedding_model.contains("embed") && guard.provider == "ollama" {
            guard.embedding_model = "embeddinggemma:latest".into();
        }
        if guard.timeout_seconds == 0 {
            guard.timeout_seconds = 45;
        }
        if guard.analysis_budget_seconds < guard.timeout_seconds {
            guard.analysis_budget_seconds = guard.timeout_seconds;
        }
        if guard.max_concurrent_requests == 0 {
            guard.max_concurrent_requests = 1;
        }
        if guard.max_output_tokens == 0 {
            guard.max_output_tokens = 2048;
        }
        if guard.context_window == 0 {
            guard.context_window = 4096;
        }
        let snapshot = guard.clone();
        drop(guard);
        let _ = self.persist(&snapshot);
        snapshot
    }

    pub fn persist(&self, settings: &AiRuntimeSettings) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".into());
        std::fs::write(&self.path, text)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
