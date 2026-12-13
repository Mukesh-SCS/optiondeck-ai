//! Secure loading of AI provider credentials.
//!
//! Sources (in order):
//! 1. Process environment variables
//! 2. Optional local `.env` file (development only; never bundled)
//! 3. Windows Credential Manager / keyring (installed desktop)

use std::path::{Path, PathBuf};

use tracing::{debug, info, warn};

const GEMINI_ENV: &str = "GEMINI_API_KEY";
const SERVICE: &str = "optiondesk-ai";
const GEMINI_ACCOUNT: &str = "gemini-api-key";

#[derive(Debug, Clone, Default)]
pub struct SecretStore {
    /// Candidate `.env` search roots (repo / data dir). Never logged with contents.
    env_file_candidates: Vec<PathBuf>,
}

impl SecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_env_candidates(mut self, paths: impl IntoIterator<Item = PathBuf>) -> Self {
        self.env_file_candidates.extend(paths);
        self
    }

    /// Masked presence indicator for frontend — never returns the raw key.
    pub fn gemini_status(&self) -> GeminiKeyStatus {
        match self.load_gemini_api_key() {
            Some(key) if !key.is_empty() => GeminiKeyStatus {
                configured: true,
                source: self.gemini_source_label(),
                masked: mask_key(&key),
            },
            _ => GeminiKeyStatus {
                configured: false,
                source: "none".into(),
                masked: String::new(),
            },
        }
    }

    fn gemini_source_label(&self) -> String {
        if std::env::var(GEMINI_ENV)
            .ok()
            .filter(|s| !s.is_empty())
            .is_some()
        {
            return "environment".into();
        }
        if self.read_dotenv_key(GEMINI_ENV).is_some() {
            return "dotenv".into();
        }
        if keyring_get(GEMINI_ACCOUNT)
            .ok()
            .filter(|s| !s.is_empty())
            .is_some()
        {
            return "credential_manager".into();
        }
        "none".into()
    }

    pub fn load_gemini_api_key(&self) -> Option<String> {
        if let Ok(v) = std::env::var(GEMINI_ENV) {
            let t = v.trim().to_string();
            if !t.is_empty() {
                return Some(t);
            }
        }
        if let Some(v) = self.read_dotenv_key(GEMINI_ENV) {
            return Some(v);
        }
        match keyring_get(GEMINI_ACCOUNT) {
            Ok(v) if !v.trim().is_empty() => Some(v.trim().to_string()),
            Ok(_) => None,
            Err(e) => {
                debug!(error = %e, "credential manager read skipped");
                None
            }
        }
    }

    /// Persist Gemini key to OS credential store. Does not write into `.env`.
    pub fn store_gemini_api_key(&self, key: &str) -> Result<(), String> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Err("API key must not be empty".into());
        }
        keyring_set(GEMINI_ACCOUNT, trimmed)?;
        // Prefer process env for the current session without logging.
        std::env::set_var(GEMINI_ENV, trimmed);
        info!("Gemini API key stored in OS credential manager");
        Ok(())
    }

    pub fn clear_gemini_api_key(&self) -> Result<(), String> {
        let _ = keyring_delete(GEMINI_ACCOUNT);
        std::env::remove_var(GEMINI_ENV);
        info!("Gemini API key cleared from process env and credential manager");
        Ok(())
    }

    fn read_dotenv_key(&self, name: &str) -> Option<String> {
        for path in &self.env_file_candidates {
            if let Some(v) = parse_dotenv_value(path, name) {
                return Some(v);
            }
        }
        // Common development locations relative to cwd.
        for rel in [".env", "../.env", "../../.env"] {
            if let Some(v) = parse_dotenv_value(Path::new(rel), name) {
                return Some(v);
            }
        }
        None
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GeminiKeyStatus {
    pub configured: bool,
    pub source: String,
    pub masked: String,
}

pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "****".into();
    }
    let prefix: String = chars.iter().take(3).collect();
    let suffix: String = chars.iter().rev().take(4).rev().collect();
    format!("{prefix}…{suffix}")
}

fn parse_dotenv_value(path: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let rest = line.strip_prefix(name)?;
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('=')?;
        let mut val = rest.trim().to_string();
        if (val.starts_with('"') && val.ends_with('"'))
            || (val.starts_with('\'') && val.ends_with('\''))
        {
            val = val[1..val.len() - 1].to_string();
        }
        if !val.is_empty() {
            return Some(val);
        }
    }
    None
}

fn keyring_get(account: &str) -> Result<String, String> {
    let entry = keyring::Entry::new(SERVICE, account).map_err(|e| e.to_string())?;
    entry.get_password().map_err(|e| e.to_string())
}

fn keyring_set(account: &str, secret: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, account).map_err(|e| e.to_string())?;
    entry.set_password(secret).map_err(|e| e.to_string())
}

fn keyring_delete(account: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, account).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => {
            warn!(error = %e, "credential delete warning");
            Err(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_does_not_leak_full_key() {
        let sample = "AIzaSyDummyTestKeyValue1234567890ABCD";
        let masked = mask_key(sample);
        assert!(masked.contains('…'));
        assert!(!masked.contains("DummyTestKeyValue"));
        assert!(masked.len() < 20);
    }
}
