use std::path::{Path, PathBuf};
use std::sync::Arc;

use optiondesk_core::AiConfig;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRuntimeSettings {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub embedding_model: String,
    pub base_url: String,
    pub temperature: f32,
    pub timeout_seconds: u64,
    pub context_window: u32,
    pub max_concurrent_requests: usize,
    pub automatic_analysis: bool,
    pub cache_ttl_seconds: u64,
}

impl From<&AiConfig> for AiRuntimeSettings {
    fn from(c: &AiConfig) -> Self {
        Self {
            enabled: c.enabled,
            provider: c.provider.clone(),
            model: c.model.clone(),
            embedding_model: c.embedding_model.clone(),
            base_url: c.base_url.clone(),
            temperature: c.temperature,
            timeout_seconds: c.timeout_seconds,
            context_window: c.context_window,
            max_concurrent_requests: c.max_concurrent_requests,
            automatic_analysis: c.automatic_analysis,
            cache_ttl_seconds: c.cache_ttl_seconds,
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

    pub fn update<F>(&self, f: F) -> AiRuntimeSettings
    where
        F: FnOnce(&mut AiRuntimeSettings),
    {
        let mut guard = self.inner.write();
        f(&mut *guard);
        // Enforce embedding model is never used for generation.
        if guard.model.contains("embed") {
            guard.model = "qwen3:4b-instruct".into();
        }
        if !guard.embedding_model.contains("embed") {
            guard.embedding_model = "embeddinggemma:latest".into();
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
