use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionMemory {
    pub resting_x: f64,
    pub resting_y: f64,
    pub recent_alert_ids: Vec<String>,
    pub dismissed_alert_ids: Vec<String>,
    pub daily_summaries: Vec<String>,
}

impl Default for CompanionMemory {
    fn default() -> Self {
        Self {
            resting_x: 0.82,
            resting_y: 0.78,
            recent_alert_ids: Vec::new(),
            dismissed_alert_ids: Vec::new(),
            daily_summaries: Vec::new(),
        }
    }
}

impl CompanionMemory {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn persist(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into());
        std::fs::write(path, text)
    }
}
