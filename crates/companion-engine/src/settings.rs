use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionSettings {
    pub enabled: bool,
    pub pet_name: String,
    /// in_app | floating
    pub display_mode: String,
    pub pet_size: f64,
    pub animation_speed: f64,
    pub movement_frequency: f64,
    pub always_on_top: bool,
    pub click_through: bool,
    pub reduced_motion: bool,
    pub automatic_monitoring: bool,
    pub premarket_monitoring: bool,
    pub sleep_when_market_closes: bool,
    pub call_research_alerts: bool,
    pub put_research_alerts: bool,
    pub exit_invalidation_alerts: bool,
    pub risk_alerts: bool,
    pub news_alerts: bool,
    pub economic_event_alerts: bool,
    pub notification_sounds: bool,
    pub text_to_speech: bool,
    pub alert_cooldown_seconds: u64,
    /// inherit | offline | fast | detailed
    pub analysis_mode: String,
    pub max_cloud_requests_per_hour: u32,
}

impl Default for CompanionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            pet_name: "Dash".into(),
            display_mode: "in_app".into(),
            pet_size: 1.0,
            animation_speed: 1.0,
            movement_frequency: 0.4,
            always_on_top: false,
            click_through: false,
            reduced_motion: false,
            automatic_monitoring: true,
            premarket_monitoring: false,
            sleep_when_market_closes: true,
            call_research_alerts: true,
            put_research_alerts: true,
            exit_invalidation_alerts: true,
            risk_alerts: true,
            news_alerts: true,
            economic_event_alerts: true,
            notification_sounds: false,
            text_to_speech: false,
            alert_cooldown_seconds: 120,
            analysis_mode: "inherit".into(),
            max_cloud_requests_per_hour: 30,
        }
    }
}

#[derive(Clone)]
pub struct SharedCompanionSettings {
    path: PathBuf,
    inner: Arc<RwLock<CompanionSettings>>,
}

impl SharedCompanionSettings {
    pub fn load(path: &Path) -> Self {
        let settings = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            inner: Arc::new(RwLock::new(settings)),
        }
    }

    pub fn get(&self) -> CompanionSettings {
        self.inner.read().clone()
    }

    pub fn replace(&self, next: CompanionSettings) -> Result<CompanionSettings, String> {
        let mut next = next;
        if next.pet_name.trim().is_empty() {
            next.pet_name = "Dash".into();
        }
        next.pet_size = next.pet_size.clamp(0.6, 1.8);
        next.animation_speed = next.animation_speed.clamp(0.5, 2.0);
        next.movement_frequency = next.movement_frequency.clamp(0.0, 1.0);
        if next.alert_cooldown_seconds < 15 {
            next.alert_cooldown_seconds = 15;
        }
        *self.inner.write() = next.clone();
        self.persist(&next).map_err(|e| e.to_string())?;
        Ok(next)
    }

    fn persist(&self, settings: &CompanionSettings) -> std::io::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(settings).unwrap_or_else(|_| "{}".into());
        std::fs::write(&self.path, text)
    }
}
